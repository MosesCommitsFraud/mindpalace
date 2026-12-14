//! App updates from GitHub Releases, compatible with the Electron builds' feed (electron-updater, GitHub
//! provider): every release carries `Mindpalace-Setup-<version>.exe` and `latest.yml` (version, files[url,
//! sha512, size], path, sha512, releaseDate). Electron 0.1.x installs read the same files, so one release feeds
//! both. The installer is started with `--updated /S --force-run`, exactly like electron-updater's
//! `quitAndInstall(true, true)`.

use sha2::{Digest, Sha512};
use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const OWNER: &str = "MosesCommitsFraud";
pub const REPO: &str = "mindpalace";
const UA: &str = "Mindpalace-Updater";

/// A semantic version "1.2.3" or "1.2.3-beta.1" (leading "v" allowed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('v');
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, p.split('.').map(str::to_string).collect()),
            None => (s, vec![]),
        };
        let mut it = core.split('.');
        let v = Version { major: it.next()?.parse().ok()?, minor: it.next()?.parse().ok()?, patch: it.next()?.parse().ok()?, pre };
        if it.next().is_some() || v.pre.iter().any(|p| p.is_empty()) {
            return None;
        }
        Some(v)
    }

    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Semver precedence: a pre-release sorts below its release; identifiers compare numerically when both are
/// numbers, numbers sort below text.
impl Ord for Version {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(o.major, o.minor, o.patch)).then_with(|| match (self.pre.is_empty(), o.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(&o.pre) {
                    let c = match (a.parse::<u64>(), b.parse::<u64>()) {
                        (Ok(x), Ok(y)) => x.cmp(&y),
                        (Ok(_), Err(_)) => Ordering::Less,
                        (Err(_), Ok(_)) => Ordering::Greater,
                        (Err(_), Err(_)) => a.cmp(b),
                    };
                    if c != Ordering::Equal {
                        return c;
                    }
                }
                self.pre.len().cmp(&o.pre.len())
            }
        })
    }
}

/// The parts of electron-builder's `latest.yml` the updater needs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LatestYml {
    pub version: String,
    /// The installer file name (`path`, or the first `files[].url`).
    pub path: String,
    /// Base64 SHA-512 of the installer.
    pub sha512: String,
    pub size: Option<u64>,
    pub release_date: Option<String>,
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && ((v.starts_with('\'') && v.ends_with('\'')) || (v.starts_with('"') && v.ends_with('"'))) {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

/// Parses the small YAML subset electron-builder writes. Top-level `path`/`sha512` win; otherwise the first
/// `files` entry is used.
pub fn parse_latest_yml(text: &str) -> Option<LatestYml> {
    let mut out = LatestYml::default();
    let (mut file_url, mut file_sha, mut file_size) = (None::<String>, None::<String>, None::<u64>);
    let mut in_files = false;
    let mut first_file_done = false;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ') || line.starts_with('-');
        let l = line.trim().trim_start_matches("- ").trim();
        let Some((k, v)) = l.split_once(':') else { continue };
        let (k, v) = (k.trim(), unquote(v));
        if !indented {
            in_files = k == "files";
            match k {
                "version" => out.version = v,
                "path" => out.path = v,
                "sha512" => out.sha512 = v,
                "releaseDate" => out.release_date = Some(v),
                _ => {}
            }
        } else if in_files && !first_file_done {
            if line.trim_start().starts_with("- ") && file_url.is_some() {
                first_file_done = true;
                continue;
            }
            match k {
                "url" => file_url = Some(v),
                "sha512" => file_sha = Some(v),
                "size" => file_size = v.parse().ok(),
                _ => {}
            }
        }
    }
    if out.path.is_empty() {
        out.path = file_url.clone().unwrap_or_default();
    }
    if out.sha512.is_empty() {
        out.sha512 = file_sha.clone().unwrap_or_default();
    }
    if file_url.as_deref() == Some(out.path.as_str()) || file_url.is_none() {
        out.size = file_size;
    }
    (!out.version.is_empty() && !out.path.is_empty() && !out.sha512.is_empty()).then_some(out)
}

/// Writes `latest.yml` the way electron-builder does (used by the release build script's tests).
pub fn write_latest_yml(version: &str, file: &str, sha512: &str, size: u64, release_date: &str) -> String {
    format!("version: {version}\nfiles:\n  - url: {file}\n    sha512: {sha512}\n    size: {size}\npath: {file}\nsha512: {sha512}\nreleaseDate: '{release_date}'\n")
}

/// Base64 SHA-512 of a file (latest.yml's checksum format).
pub fn sha512_base64(path: &Path) -> std::io::Result<String> {
    use base64::Engine as _;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha512::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(h.finalize()))
}

/// A newer version found on GitHub.
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub version: String,
    pub notes: Option<String>,
    pub release_date: Option<String>,
    pub url: String,
    pub file_name: String,
    pub sha512: String,
    pub size: Option<u64>,
}

fn api_get(url: &str) -> Result<serde_json::Value, String> {
    let r = crate::http::get(url, &[("User-Agent", UA), ("Accept", "application/vnd.github+json")], Duration::from_secs(20)).map_err(|e| friendly(&e.to_string()))?;
    match r.status {
        200 => r.json().ok_or_else(|| tr!("Antwort von GitHub unlesbar.", "GitHub's response could not be read.").into()),
        404 => Err(tr!("Kein veröffentlichtes Update gefunden.", "No published update found.").into()),
        403 | 429 => Err(tr!("GitHub-Limit erreicht, später erneut versuchen.", "GitHub's request limit is reached. Try again later.").into()),
        s => Err(trf!("GitHub antwortete mit {s}.", "GitHub responded with {s}.")),
    }
}

fn friendly(msg: &str) -> String {
    let l = msg.to_lowercase();
    if l.contains("dns") || l.contains("connect") || l.contains(&tr!("Zeitüberschreitung", "Timed out").to_lowercase()) || l.contains("timed out") || l.contains("resolve") {
        tr!("Keine Verbindung zum Update-Server.", "Couldn't reach the update server.").into()
    } else {
        msg.lines().next().unwrap_or(msg).chars().take(300).collect()
    }
}

/// Picks the release to update to: stable = newest non-prerelease, beta = newest including prereleases
/// (electron-updater allowPrerelease). Drafts are ignored.
pub fn pick_release(releases: &[serde_json::Value], beta: bool) -> Option<&serde_json::Value> {
    releases
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter(|r| beta || !r["prerelease"].as_bool().unwrap_or(false))
        .filter_map(|r| Version::parse(r["tag_name"].as_str()?).map(|v| (v, r)))
        .filter(|(v, _)| beta || !v.is_prerelease())
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r)
}

/// Looks for a release newer than `current`. Ok(None) = up to date.
pub fn check(current: &str, beta: bool) -> Result<Option<Update>, String> {
    let cur = Version::parse(current).ok_or_else(|| trf!("Eigene Version „{current}“ unlesbar.", "The installed version “{current}” could not be recognized."))?;
    let list = api_get(&format!("https://api.github.com/repos/{OWNER}/{REPO}/releases?per_page=30"))?;
    let releases = list.as_array().cloned().unwrap_or_default();
    let Some(rel) = pick_release(&releases, beta) else { return Ok(None) };
    let tag = rel["tag_name"].as_str().unwrap_or_default();
    let Some(v) = Version::parse(tag) else { return Ok(None) };
    if v <= cur {
        return Ok(None);
    }
    let assets = rel["assets"].as_array().cloned().unwrap_or_default();
    let asset_url = |name: &str| assets.iter().find(|a| a["name"].as_str() == Some(name)).and_then(|a| a["browser_download_url"].as_str()).map(str::to_string);
    let yml_url = asset_url("latest.yml").ok_or(tr!("latest.yml fehlt im Release.", "latest.yml is missing from the release."))?;
    let yml = crate::http::get(&yml_url, &[("User-Agent", UA)], Duration::from_secs(20)).map_err(|e| friendly(&e.to_string()))?;
    if !yml.ok() {
        return Err(trf!("latest.yml nicht ladbar ({}).", "latest.yml could not be loaded ({}).", yml.status));
    }
    let info = parse_latest_yml(&yml.text()).ok_or(tr!("latest.yml unlesbar.", "latest.yml could not be read."))?;
    let url = asset_url(&info.path).ok_or_else(|| trf!("{} fehlt im Release.", "{} is missing from the release.", info.path))?;
    Ok(Some(Update {
        version: info.version,
        notes: rel["body"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        release_date: info.release_date.or_else(|| rel["published_at"].as_str().map(str::to_string)),
        url,
        file_name: info.path,
        sha512: info.sha512,
        size: info.size,
    }))
}

/// Where downloads go: next to Electron's updater cache (`%LOCALAPPDATA%\mindpalace-updater\pending`).
pub fn cache_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("mindpalace-updater").join("pending")
}

/// Downloads the installer, verifying size and SHA-512. `progress(done, total)`; returns the file path.
/// An already downloaded, valid file is reused.
pub fn download(u: &Update, dir: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> Result<PathBuf, String> {
    use base64::Engine as _;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = Path::new(&u.file_name).file_name().and_then(|n| n.to_str()).filter(|n| n.to_lowercase().ends_with(".exe")).ok_or(tr!("Ungültiger Dateiname im Update.", "Invalid file name in the update."))?;
    let dest = dir.join(name);
    if dest.exists() && sha512_base64(&dest).ok().as_deref() == Some(u.sha512.as_str()) {
        return Ok(dest);
    }
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).try_proxy_from_env(true).redirects(10).build();
    let resp = agent.get(&u.url).set("User-Agent", UA).call().map_err(|e| friendly(&e.to_string()))?;
    let total = resp.header("Content-Length").and_then(|s| s.parse().ok()).or(u.size);
    let part = dir.join(format!("{name}.part"));
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut h = Sha512::new();
    let mut reader = resp.into_reader();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| friendly(&e.to_string()))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        progress(done, total);
    }
    f.flush().map_err(|e| e.to_string())?;
    drop(f);
    let got = base64::engine::general_purpose::STANDARD.encode(h.finalize());
    if got != u.sha512 || u.size.is_some_and(|s| s != done) {
        let _ = std::fs::remove_file(&part);
        return Err(tr!("Prüfsumme des Updates stimmt nicht, Download verworfen.", "The update's checksum does not match, download discarded.").into());
    }
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// Starts the installer silently; it waits for this process to end, replaces the files and starts the app
/// again (`--force-run`). The caller quits right after.
pub fn launch_installer(installer: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new(installer);
    cmd.args(["--updated", "/S", "--force-run"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: outlives the app
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    cmd.spawn().map(|_| ()).map_err(|e| trf!("Installer ließ sich nicht starten: {e}", "The installer could not be started: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_like_semver() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.2.0") > v("0.1.4"));
        assert!(v("v0.2.0") > v("0.2.0-beta.2"));
        assert!(v("0.2.0-beta.10") > v("0.2.0-beta.2"));
        assert!(v("0.2.0-beta.1") > v("0.2.0-alpha.9"));
        assert!(v("0.2.0-beta") < v("0.2.0-beta.1"));
        assert!(v("0.10.0") > v("0.9.9"));
        assert_eq!(v("1.2.3+build"), v("1.2.3"));
        assert!(Version::parse("0.2").is_none() && Version::parse("x").is_none() && Version::parse("1.2.3-").is_none());
    }

    #[test]
    fn parses_electron_builder_latest_yml() {
        let y = "version: 0.1.4\nfiles:\n  - url: Mindpalace-Setup-0.1.4.exe\n    sha512: abc==\n    size: 123456\npath: Mindpalace-Setup-0.1.4.exe\nsha512: abc==\nreleaseDate: '2026-12-07T21:00:00.000Z'\n";
        let l = parse_latest_yml(y).unwrap();
        assert_eq!(l.version, "0.1.4");
        assert_eq!(l.path, "Mindpalace-Setup-0.1.4.exe");
        assert_eq!(l.sha512, "abc==");
        assert_eq!(l.size, Some(123456));
        assert_eq!(l.release_date.as_deref(), Some("2026-12-07T21:00:00.000Z"));
        // files only (no top-level path/sha512)
        let l = parse_latest_yml("version: 0.2.0\nfiles:\n  - url: A.exe\n    sha512: x\n    size: 5\n  - url: B.exe\n    sha512: y\n").unwrap();
        assert_eq!((l.path.as_str(), l.sha512.as_str(), l.size), ("A.exe", "x", Some(5)));
        assert!(parse_latest_yml("version: 1.0.0\n").is_none());
        // round trip with the writer
        let w = write_latest_yml("0.2.0", "Mindpalace-Setup-0.2.0.exe", "q+/=", 42, "2026-12-08T00:00:00.000Z");
        let l = parse_latest_yml(&w).unwrap();
        assert_eq!((l.version.as_str(), l.sha512.as_str(), l.size), ("0.2.0", "q+/=", Some(42)));
    }

    #[test]
    fn picks_stable_or_beta() {
        let r = |tag: &str, pre: bool, draft: bool| serde_json::json!({ "tag_name": tag, "prerelease": pre, "draft": draft });
        let list = vec![r("v0.1.4", false, false), r("v0.3.0-beta.1", true, false), r("v0.2.0", false, false), r("v0.4.0", false, true)];
        assert_eq!(pick_release(&list, false).unwrap()["tag_name"], "v0.2.0");
        assert_eq!(pick_release(&list, true).unwrap()["tag_name"], "v0.3.0-beta.1");
    }

    #[test]
    fn sha512_matches_known_value() {
        let p = std::env::temp_dir().join("mp-updater-sha-test.bin");
        std::fs::write(&p, b"abc").unwrap();
        // sha512("abc") in base64
        assert_eq!(sha512_base64(&p).unwrap(), "3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw==");
        let _ = std::fs::remove_file(p);
    }
}
