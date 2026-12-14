//! Managed CLI installs (port of electron/cliManager.ts): <tools>/<cli>/<version>/… plus <tools>/<cli>/active.json
//! {version}. Claude Code comes as a single exe from Anthropic's release bucket (sha256 from its manifest), Codex
//! as a tar.gz from OpenAI's release channel (sha256 from the asset digest). Blocking; run on a background thread.

use crate::proc::{self, RunOptions};
use crate::provider_status::{
    CLAUDE_RELEASES, CodexRelease, claude_platform_key, clear_resolution_cache, codex_arch_triple, compare_versions, fetch_claude_latest, fetch_codex_release,
    latest_version, managed_exe_relative, provider_label, read_active_version,
};
use crate::settings::Settings;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Resolving,
    Downloading,
    Verifying,
    Extracting,
    Done,
    Error,
}

/// CliInstallProgress.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub id: String,
    pub phase: Phase,
    pub percent: u32,
    pub version: Option<String>,
    pub message: Option<String>,
}

impl Progress {
    /// Still running (not done, not failed).
    pub fn busy(&self) -> bool {
        !matches!(self.phase, Phase::Done | Phase::Error)
    }

    /// Short German status text for the UI.
    pub fn label(&self) -> String {
        match self.phase {
            Phase::Resolving => tr!("Suche Version …", "Finding version …").into(),
            Phase::Downloading => trf!("Lade herunter … {} %", "Downloading … {}%", self.percent),
            Phase::Verifying => tr!("Prüfe …", "Checking …").into(),
            Phase::Extracting => tr!("Entpacke …", "Unpacking …").into(),
            Phase::Done => self.message.clone().unwrap_or_else(|| tr!("Installiert.", "Installed.").into()),
            Phase::Error => self.message.clone().unwrap_or_else(|| tr!("Fehlgeschlagen.", "Failed.").into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Exe,
    TarGz,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size: Option<u64>,
    pub kind: Kind,
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// The Claude Code release manifest → the artifact for this platform.
pub fn claude_artifact_from_manifest(version: &str, manifest: &Value, key: &str) -> Result<Artifact, String> {
    let entry = manifest.get("platforms").and_then(|p| p.get(key));
    let checksum = entry.and_then(|e| e.get("checksum")).and_then(Value::as_str).unwrap_or("");
    if !is_sha256(checksum) {
        return Err(trf!("Keine Prüfsumme für {key} im Manifest", "No checksum for {key} in the manifest"));
    }
    let binary = entry.and_then(|e| e.get("binary")).and_then(Value::as_str).filter(|b| !b.is_empty()).unwrap_or("claude.exe");
    Ok(Artifact {
        version: version.to_string(),
        url: format!("{CLAUDE_RELEASES}/{version}/{key}/{binary}"),
        sha256: checksum.to_lowercase(),
        size: entry.and_then(|e| e.get("size")).and_then(Value::as_u64),
        kind: Kind::Exe,
    })
}

/// The Codex release → the package for this architecture.
pub fn codex_artifact_from_release(rel: &CodexRelease, triple: &str) -> Result<Artifact, String> {
    let name = format!("codex-package-{triple}.tar.gz");
    let asset = rel.assets.iter().find(|a| a.name == name).ok_or_else(|| trf!("Paket {name} nicht im Release {}", "Package {name} is not in release {}", rel.version))?;
    let digest = asset.digest.as_deref().unwrap_or("");
    let sha = digest
        .strip_prefix("sha256:")
        .or_else(|| digest.strip_prefix("SHA256:"))
        .filter(|s| is_sha256(s))
        .ok_or_else(|| trf!("Keine Prüfsumme für {name}", "No checksum for {name}"))?;
    Ok(Artifact { version: rel.version.clone(), url: asset.browser_download_url.clone(), sha256: sha.to_lowercase(), size: None, kind: Kind::TarGz })
}

pub fn resolve_claude_artifact() -> Result<Artifact, String> {
    let version = fetch_claude_latest()?;
    let res = crate::http::get(&format!("{CLAUDE_RELEASES}/{version}/manifest.json"), &[], Duration::from_secs(15)).map_err(|e| e.to_string())?;
    if !res.ok() {
        return Err(trf!("Manifest nicht abrufbar (HTTP {})", "Could not fetch the manifest (HTTP {})", res.status));
    }
    claude_artifact_from_manifest(&version, &res.json().unwrap_or(Value::Null), claude_platform_key())
}

pub fn resolve_codex_artifact() -> Result<Artifact, String> {
    codex_artifact_from_release(&fetch_codex_release()?, codex_arch_triple())
}

/// Streams the artifact into `dest`, hashing on the way. Returns the sha256 (hex).
fn download(a: &Artifact, dest: &Path, on: &mut dyn FnMut(u32)) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(120))
        .try_proxy_from_env(true)
        .redirects(10)
        .build();
    let resp = match agent.get(&a.url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) => return Err(trf!("Download fehlgeschlagen (HTTP {code})", "Download failed (HTTP {code})")),
        Err(e) => return Err(trf!("Download fehlgeschlagen: {e}", "Download failed: {e}")),
    };
    let total = a.size.or_else(|| resp.header("content-length").and_then(|v| v.parse().ok())).unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let (mut received, mut last_pct, mut last_emit) = (0u64, u32::MAX, Instant::now() - Duration::from_secs(1));
    loop {
        let n = reader.read(&mut buf).map_err(|e| trf!("Download abgebrochen: {e}", "Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        received += n as u64;
        let pct = if total > 0 { ((received * 100 / total) as u32).min(99) } else { 0 };
        if pct != last_pct && last_emit.elapsed() > Duration::from_millis(200) {
            last_pct = pct;
            last_emit = Instant::now();
            on(pct);
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    if let Some(size) = a.size
        && received != size
    {
        return Err(trf!("Unvollständiger Download ({received} von {size} Bytes)", "Incomplete download ({received} of {size} bytes)"));
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn rmrf(p: &Path) {
    for _ in 0..3 {
        let r = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
        if r.is_ok() || !p.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Removes version folders except `keep`, plus leftover downloads / temp folders.
pub fn cleanup(dir: &Path, keep: &[&str]) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name == "active.json" || keep.contains(&name.as_str()) {
            continue;
        }
        rmrf(&e.path());
    }
}

/// Atomically points active.json at `version`.
pub fn write_active(dir: &Path, version: &str) -> Result<(), String> {
    let tmp = dir.join("active.json.tmp");
    std::fs::write(&tmp, serde_json::json!({ "version": version }).to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("active.json")).map_err(|e| e.to_string())
}

fn tar_exe() -> PathBuf {
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let p = Path::new(&sys).join("System32").join("tar.exe");
    if p.exists() { p } else { PathBuf::from("tar") }
}

fn tail(r: &proc::RunResult) -> String {
    let s = if r.stderr.trim().is_empty() { r.error.clone().unwrap_or_default() } else { r.stderr.clone() };
    let t = s.trim();
    let n = t.chars().count();
    if n > 300 { t.chars().skip(n - 300).collect() } else { t.to_string() }
}

/// Unpacks the verified download into `target` and checks that the new binary starts.
fn unpack_and_check(a: &Artifact, id: &str, dir: &Path, part: &Path, target: &Path, on: &mut dyn FnMut(Phase, u32)) -> Result<(), String> {
    let exe = target.join(managed_exe_relative(id));
    match a.kind {
        Kind::Exe => std::fs::rename(part, &exe).map_err(|e| e.to_string())?,
        Kind::TarGz => {
            on(Phase::Extracting, 0);
            let args = vec!["-xzf".to_string(), part.display().to_string(), "-C".to_string(), target.display().to_string()];
            let r = proc::run(&tar_exe(), &args, RunOptions { cwd: Some(dir), timeout: Duration::from_secs(600), ..Default::default() });
            rmrf(part);
            if r.code != Some(0) {
                return Err(trf!("Entpacken fehlgeschlagen: {}", "Unpacking failed: {}", tail(&r)));
            }
        }
    }
    if !exe.exists() {
        return Err(trf!("{} fehlt im Paket", "{} is missing from the package", managed_exe_relative(id).display()));
    }
    on(Phase::Verifying, 50);
    let tmp = std::env::temp_dir();
    let r = proc::run(&exe, &["--version".to_string()], RunOptions { cwd: Some(&tmp), timeout: Duration::from_secs(60), ..Default::default() });
    if r.code != Some(0) && r.stdout.trim().is_empty() {
        return Err(trf!("Neue Version startet nicht: {}", "The new version won't start: {}", tail(&r)));
    }
    Ok(())
}

/// Downloads, verifies, unpacks and activates `a` into `<tools>/<id>/<version>`.
pub fn install_artifact(tools: &Path, id: &str, a: &Artifact, on: &mut dyn FnMut(Progress)) -> Result<String, String> {
    let label = provider_label(id);
    let mk = |phase: Phase, percent: u32, message: Option<String>| Progress { id: id.to_string(), phase, percent, version: Some(a.version.clone()), message };
    let dir = tools.join(id);
    let previous = read_active_version(tools, id);
    let target = dir.join(&a.version);
    let exe = target.join(managed_exe_relative(id));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if previous.as_deref() == Some(a.version.as_str()) && exe.exists() {
        on(mk(Phase::Done, 100, Some(trf!("{label} {} ist bereits aktuell.", "{label} {} is already up to date.", a.version))));
        return Ok(a.version.clone());
    }
    let part = dir.join(format!(".download-{}-{}.part", a.version, std::process::id()));
    on(mk(Phase::Downloading, 0, None));
    let digest = match download(a, &part, &mut |pct| on(mk(Phase::Downloading, pct, None))) {
        Ok(d) => d,
        Err(e) => {
            rmrf(&part);
            return Err(e);
        }
    };
    on(mk(Phase::Verifying, 0, None));
    if digest != a.sha256 {
        rmrf(&part);
        return Err(tr!("Prüfsumme stimmt nicht – Download verworfen.", "The checksum does not match, download discarded.").into());
    }
    // unpack straight into the version folder (not active yet: active.json is the switch)
    if target.exists() {
        rmrf(&target);
    }
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    if let Err(e) = unpack_and_check(a, id, &dir, &part, &target, &mut |phase, pct| on(mk(phase, pct, None))) {
        rmrf(&target);
        rmrf(&part);
        return Err(e);
    }
    write_active(&dir, &a.version)?;
    clear_resolution_cache();
    // keep the new and one previous version
    let mut keep = vec![a.version.as_str()];
    if let Some(prev) = previous.as_deref().filter(|p| *p != a.version) {
        keep.push(prev);
    }
    cleanup(&dir, &keep);
    on(mk(Phase::Done, 100, Some(trf!("{label} {} installiert.", "{label} {} installed.", a.version))));
    Ok(a.version.clone())
}

fn running() -> &'static Mutex<HashSet<String>> {
    static R: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

pub fn is_installing(id: &str) -> bool {
    running().lock().unwrap().contains(id)
}

/// Downloads, verifies and activates the latest CLI. A second call while one runs for the same CLI is refused.
pub fn install_cli(tools: &Path, id: &str, on: &mut dyn FnMut(Progress)) -> Result<String, String> {
    if !running().lock().unwrap().insert(id.to_string()) {
        return Err(trf!("{} wird bereits installiert.", "{} is already being installed.", provider_label(id)));
    }
    on(Progress { id: id.to_string(), phase: Phase::Resolving, percent: 0, version: None, message: None });
    let resolved = if id == "claude" { resolve_claude_artifact() } else { resolve_codex_artifact() };
    let result = resolved.and_then(|a| install_artifact(tools, id, &a, on));
    running().lock().unwrap().remove(id);
    if let Err(e) = &result {
        on(Progress { id: id.to_string(), phase: Phase::Error, percent: 0, version: None, message: Some(e.clone()) });
    }
    result
}

/// True when a managed CLI is older than `latest`.
pub fn needs_update(active: Option<&str>, latest: Option<&str>) -> bool {
    matches!((active, latest), (Some(a), Some(l)) if compare_versions(l, a) == Ordering::Greater)
}

/// Silent background update of managed CLIs (only those Mindpalace installed itself, no custom binary pinned).
pub fn auto_update_managed(settings: &Settings, tools: &Path, on: &mut dyn FnMut(Progress)) {
    for id in ["claude", "codex"] {
        if !settings.provider(id).binary_path.trim().is_empty() {
            continue;
        }
        let active = read_active_version(tools, id);
        if active.is_none() {
            continue;
        }
        let latest = latest_version(id, true);
        if needs_update(active.as_deref(), latest.as_deref()) {
            let _ = install_cli(tools, id, on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider_status::CodexAsset;

    #[test]
    fn claude_manifest_to_artifact() {
        let sha = "AB".repeat(32);
        let m = serde_json::json!({ "platforms": { "win32-x64": { "binary": "claude.exe", "checksum": sha, "size": 123 } } });
        let a = claude_artifact_from_manifest("2.1.3", &m, "win32-x64").unwrap();
        assert_eq!(a.url, format!("{CLAUDE_RELEASES}/2.1.3/win32-x64/claude.exe"));
        assert_eq!(a.sha256, "ab".repeat(32));
        assert_eq!(a.size, Some(123));
        assert!(claude_artifact_from_manifest("2.1.3", &m, "win32-arm64").unwrap_err().contains("win32-arm64"));
        let bad = serde_json::json!({ "platforms": { "win32-x64": { "checksum": "xyz" } } });
        assert!(claude_artifact_from_manifest("2.1.3", &bad, "win32-x64").is_err());
    }

    #[test]
    fn codex_release_to_artifact() {
        let sha = "0f".repeat(32);
        let rel = CodexRelease {
            version: "0.48.0".into(),
            assets: vec![CodexAsset {
                name: "codex-package-x86_64-pc-windows-msvc.tar.gz".into(),
                digest: Some(format!("sha256:{sha}")),
                browser_download_url: "https://x/y.tar.gz".into(),
            }],
        };
        let a = codex_artifact_from_release(&rel, "x86_64-pc-windows-msvc").unwrap();
        assert_eq!((a.kind, a.sha256.as_str(), a.url.as_str()), (Kind::TarGz, sha.as_str(), "https://x/y.tar.gz"));
        assert!(codex_artifact_from_release(&rel, "aarch64-pc-windows-msvc").is_err());
    }

    #[test]
    fn active_switch_and_cleanup() {
        let dir = std::env::temp_dir().join(format!("mp-cli-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for v in ["1.0.0", "1.1.0", "1.2.0"] {
            std::fs::create_dir_all(dir.join(v)).unwrap();
        }
        std::fs::write(dir.join(".download-x.part"), "x").unwrap();
        write_active(&dir, "1.2.0").unwrap();
        cleanup(&dir, &["1.2.0", "1.1.0"]);
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names, vec!["1.1.0", "1.2.0", "active.json"]);
        assert!(std::fs::read_to_string(dir.join("active.json")).unwrap().contains("1.2.0"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_only_when_newer() {
        assert!(needs_update(Some("1.2.3"), Some("1.10.0")));
        assert!(!needs_update(Some("1.2.3"), Some("1.2.3")));
        assert!(!needs_update(None, Some("2.0.0")));
        assert!(!needs_update(Some("1.0.0"), None));
    }
}
