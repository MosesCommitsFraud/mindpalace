//! CLI discovery (custom → managed → system), version / auth probes, latest published versions, login window.
//! Port of electron/providers.ts (+ parseVersion/compareVersions/plan labels/decodeJwtPayload from helpers.ts).
//! The ProviderStatus shape mirrors `ProviderStatus` in src/shared/api.ts (serialized camelCase).

use crate::http;
use crate::proc::{self, RunOptions};
use crate::settings::{Settings, user_data_dir};
use base64::Engine as _;
use serde::Serialize;
use serde_json::{Map, Value};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const CLAUDE_RELEASES: &str = "https://downloads.claude.ai/claude-code-releases";
pub const CODEX_CHANNEL: &str = "https://releases.openai.com/codex/channels/latest";

const LATEST_TTL: Duration = Duration::from_secs(60 * 60);
const LATEST_RETRY_TTL: Duration = Duration::from_secs(5 * 60);
const SYSTEM_CACHE_TTL: Duration = Duration::from_secs(60);
const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(8);
const RELEASE_TIMEOUT: Duration = Duration::from_secs(8);

/* ------------------------------------------------------------------ */
/* Status shape                                                        */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BinarySource {
    /// Installed by Mindpalace into its tools folder.
    Managed,
    /// Found on PATH or a well-known location.
    System,
    /// settings.providers.<id>.binaryPath
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthStatus {
    Authenticated,
    Unauthenticated,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderAuth {
    pub status: AuthStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
}

impl ProviderAuth {
    pub fn unauthenticated() -> Self {
        Self { status: AuthStatus::Unauthenticated, account: None, plan: None }
    }
    pub fn unknown() -> Self {
        Self { status: AuthStatus::Unknown, account: None, plan: None }
    }
    fn api_key() -> Self {
        Self { status: AuthStatus::Authenticated, account: None, plan: Some(tr!("API-Key", "API key").into()) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    /// "claude" | "codex" | "local"
    pub id: String,
    /// "Claude Code" | "Codex" | the local display name
    pub label: String,
    pub enabled: bool,
    pub installed: bool,
    pub binary_path: Option<String>,
    pub source: Option<BinarySource>,
    pub version: Option<String>,
    /// Latest known published version (cached), for the "Update" button.
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub auth: ProviderAuth,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Unix milliseconds.
    pub checked_at: i64,
}

/// PROVIDER_LABELS of helpers.ts.
pub fn provider_label(id: &str) -> &'static str {
    match id {
        "claude" => "Claude Code",
        "codex" => "Codex",
        _ => tr!("Lokales Modell", "Local model"),
    }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/* ------------------------------------------------------------------ */
/* Versions (helpers.ts)                                               */
/* ------------------------------------------------------------------ */

/// First `\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?` in the text.
pub fn parse_version(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let digits = |mut i: usize| {
        let s = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        (i > s).then_some(i)
    };
    let dot = |i: usize| (i < b.len() && b[i] == b'.').then_some(i + 1);
    for start in 0..b.len() {
        let end = digits(start).and_then(dot).and_then(digits).and_then(dot).and_then(digits);
        let Some(mut end) = end else { continue };
        let pre = |c: u8| c.is_ascii_alphanumeric() || c == b'.' || c == b'-';
        if end + 1 < b.len() && b[end] == b'-' && pre(b[end + 1]) {
            end += 1;
            while end < b.len() && pre(b[end]) {
                end += 1;
            }
        }
        return Some(text[start..end].to_string());
    }
    None
}

fn split_pre(v: &str) -> (Vec<u64>, Option<&str>) {
    let (core, pre) = match v.find('-') {
        Some(i) => (&v[..i], Some(&v[i + 1..])),
        None => (v, None),
    };
    (core.split('.').map(|n| n.parse::<u64>().unwrap_or(u64::MAX)).collect(), pre)
}

/// Semver comparison (major.minor.patch, prerelease lower than release). Unparsable < parsable.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (pa, pb) = (parse_version(a), parse_version(b));
    let (pa, pb) = match (pa, pb) {
        (Some(a), Some(b)) => (a, b),
        (a, b) => return a.is_some().cmp(&b.is_some()),
    };
    let (ca, prea) = split_pre(&pa);
    let (cb, preb) = split_pre(&pb);
    for i in 0..3 {
        let o = ca.get(i).unwrap_or(&0).cmp(cb.get(i).unwrap_or(&0));
        if o != Ordering::Equal {
            return o;
        }
    }
    let (prea, preb) = match (prea, preb) {
        (None, None) => return Ordering::Equal,
        (None, Some(_)) => return Ordering::Greater,
        (Some(_), None) => return Ordering::Less,
        (Some(a), Some(b)) => (a, b),
    };
    let xa: Vec<&str> = prea.split('.').collect();
    let xb: Vec<&str> = preb.split('.').collect();
    let num = |s: &str| (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())).then(|| s.parse::<u64>().unwrap_or(u64::MAX));
    for i in 0..xa.len().max(xb.len()) {
        let (Some(sa), Some(sb)) = (xa.get(i), xb.get(i)) else {
            return if xa.get(i).is_none() { Ordering::Less } else { Ordering::Greater };
        };
        match (num(sa), num(sb)) {
            (Some(na), Some(nb)) if na != nb => return na.cmp(&nb),
            (Some(_), Some(_)) => {}
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) if sa != sb => return sa.cmp(sb),
            (None, None) => {}
        }
    }
    Ordering::Equal
}

/* ------------------------------------------------------------------ */
/* Auth helpers (helpers.ts)                                           */
/* ------------------------------------------------------------------ */

/// The JSON object in a JWT's payload segment (no signature check).
pub fn decode_jwt_payload(token: Option<&str>) -> Option<Map<String, Value>> {
    let token = token?;
    let payload = token.split('.').nth(1)?;
    let b64: String = payload.chars().map(|c| if c == '-' { '+' } else if c == '_' { '/' } else { c }).filter(|c| *c != '=').collect();
    let engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    );
    let bytes = engine.decode(b64.as_bytes()).ok()?;
    match serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

fn title_case(s: &str) -> String {
    s.split(|c: char| c == '_' || c == '-' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut cs = w.chars();
            let first = cs.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
            first + &cs.as_str().to_lowercase()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "max" → "Claude Max", "team_premium" → "Claude Team Premium".
pub fn claude_plan_label(subscription_type: Option<&str>) -> Option<String> {
    subscription_type.filter(|s| !s.trim().is_empty()).map(|s| format!("Claude {}", title_case(s)))
}

/// "plus" → "ChatGPT Plus".
pub fn codex_plan_label(plan_type: Option<&str>) -> Option<String> {
    plan_type.filter(|s| !s.trim().is_empty()).map(|s| format!("ChatGPT {}", title_case(s)))
}

/* ------------------------------------------------------------------ */
/* Managed tools layout                                                */
/* ------------------------------------------------------------------ */

/// <userData>/tools (ctx.toolsDir in the Electron app).
pub fn tools_dir() -> PathBuf {
    user_data_dir().join("tools")
}

pub fn managed_exe_relative(id: &str) -> PathBuf {
    if id == "claude" { PathBuf::from("claude.exe") } else { Path::new("bin").join("codex.exe") }
}

/// <tools>/<id>/active.json {version}.
pub fn read_active_version(tools: &Path, id: &str) -> Option<String> {
    let text = std::fs::read_to_string(tools.join(id).join("active.json")).ok()?;
    let j: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    j.get("version").and_then(Value::as_str).filter(|v| !v.is_empty()).map(String::from)
}

pub fn managed_binary(tools: &Path, id: &str) -> Option<PathBuf> {
    let v = read_active_version(tools, id)?;
    let p = tools.join(id).join(v).join(managed_exe_relative(id));
    p.exists().then_some(p)
}

/* ------------------------------------------------------------------ */
/* Resolution                                                          */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBinary {
    pub path: PathBuf,
    pub source: BinarySource,
}

fn well_known_paths(id: &str) -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData").join("Roaming"));
    if id == "claude" {
        return vec![home.join(".local").join("bin").join("claude.exe"), appdata.join("npm").join("claude.cmd")];
    }
    let mut out = vec![];
    let dir = home.join(".devbench").join("tools").join("codex");
    if let Ok(t) = std::fs::read_to_string(dir.join("active.json"))
        && let Ok(j) = serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}'))
        && let Some(v) = j.get("version").and_then(Value::as_str)
    {
        out.push(dir.join(v).join("bin").join("codex.exe"));
    }
    out.push(appdata.join("npm").join("codex.cmd"));
    out
}

fn rank_candidate(p: &Path) -> u8 {
    match p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("exe") => 0,
        Some("cmd") | Some("bat") => 1,
        _ if cfg!(windows) => 9, // extension-less files are not runnable on Windows
        _ => 0,
    }
}

type SystemCache = Mutex<HashMap<String, (Instant, Option<PathBuf>)>>;

fn system_cache() -> &'static SystemCache {
    static C: OnceLock<SystemCache> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn find_system_binary(id: &str) -> Option<PathBuf> {
    if let Some((at, p)) = system_cache().lock().unwrap().get(id)
        && at.elapsed() < SYSTEM_CACHE_TTL
    {
        return p.clone();
    }
    let mut found: Vec<PathBuf> = proc::which_all(id).into_iter().filter(|p| rank_candidate(p) < 9).collect();
    found.sort_by_key(|p| rank_candidate(p));
    let result = found.into_iter().next().or_else(|| well_known_paths(id).into_iter().find(|p| p.exists()));
    system_cache().lock().unwrap().insert(id.to_string(), (Instant::now(), result.clone()));
    result
}

/// Forgets the cached PATH lookups (after an install or a settings change).
pub fn clear_resolution_cache() {
    system_cache().lock().unwrap().clear();
}

/// Custom path (must exist, no fallback) → managed install → PATH / well-known locations.
pub fn resolve_binary_in(custom_path: &str, tools: &Path, id: &str) -> Option<ResolvedBinary> {
    let custom = custom_path.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        return p.exists().then_some(ResolvedBinary { path: p, source: BinarySource::Custom });
    }
    if let Some(p) = managed_binary(tools, id) {
        return Some(ResolvedBinary { path: p, source: BinarySource::Managed });
    }
    find_system_binary(id).map(|p| ResolvedBinary { path: p, source: BinarySource::System })
}

/// `resolveBinary` of providers.ts with the managed tools folder under the user data dir.
pub fn resolve_binary_full(settings: &Settings, id: &str) -> Option<ResolvedBinary> {
    resolve_binary_in(&settings.provider(id).binary_path, &tools_dir(), id)
}

/// Environment for spawning a CLI: drops nested-session markers and applies CODEX_HOME (`codex_home_setting` =
/// settings.providers.codex.homePath).
pub fn cli_env(id: &str, codex_home_setting: &str) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> =
        std::env::vars().filter(|(k, _)| !matches!(k.as_str(), "ELECTRON_RUN_AS_NODE" | "CLAUDECODE" | "CLAUDE_CODE_ENTRYPOINT")).collect();
    let home = codex_home_setting.trim();
    if id == "codex" && !home.is_empty() {
        env.retain(|(k, _)| !k.eq_ignore_ascii_case("CODEX_HOME"));
        env.push(("CODEX_HOME".into(), home.into()));
    }
    env
}

/* ------------------------------------------------------------------ */
/* Probes                                                              */
/* ------------------------------------------------------------------ */

/// `<bin> --version` → "2.1.3" (stdout first, then stderr).
pub fn probe_version(id: &str, bin: &Path, codex_home_setting: &str) -> Option<String> {
    let tmp = std::env::temp_dir();
    let r = proc::run(bin, &["--version".to_string()], RunOptions { input: None, cwd: Some(&tmp), env: cli_env(id, codex_home_setting), timeout: VERSION_PROBE_TIMEOUT });
    parse_version(&r.stdout).or_else(|| parse_version(&r.stderr))
}

fn read_json(file: &Path) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(file).ok()?;
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

fn str_field<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).and_then(Value::as_str)
}

/// CLAUDE_CONFIG_DIR or ~/.claude.
pub fn claude_config_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".claude"))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClaudeCredentials {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    /// Unix milliseconds.
    pub expires_at: Option<f64>,
    pub subscription_type: Option<String>,
}

/// `claudeAiOauth` of a parsed .credentials.json.
pub fn parse_claude_credentials(j: &Map<String, Value>) -> Option<ClaudeCredentials> {
    let o = j.get("claudeAiOauth").and_then(Value::as_object)?;
    Some(ClaudeCredentials {
        access_token: str_field(o, "accessToken").map(String::from),
        refresh_token: str_field(o, "refreshToken").map(String::from),
        expires_at: o.get("expiresAt").and_then(Value::as_f64),
        subscription_type: str_field(o, "subscriptionType").map(String::from),
    })
}

pub fn read_claude_credentials() -> Option<ClaudeCredentials> {
    parse_claude_credentials(&read_json(&claude_config_dir().join(".credentials.json"))?)
}

/// Auth from Claude's credentials, the ~/.claude.json profile and whether ANTHROPIC_API_KEY is set.
pub fn claude_auth_from(creds: Option<&ClaudeCredentials>, profile: Option<&Map<String, Value>>, now_ms: i64, api_key_env: bool) -> ProviderAuth {
    if let Some(c) = creds
        && c.access_token.as_deref().is_some_and(|t| !t.is_empty())
        && (c.refresh_token.as_deref().is_some_and(|t| !t.is_empty()) || c.expires_at.unwrap_or(0.0) > now_ms as f64)
    {
        let account = profile.and_then(|p| p.get("oauthAccount")).and_then(Value::as_object).and_then(|o| str_field(o, "emailAddress")).map(String::from);
        return ProviderAuth { status: AuthStatus::Authenticated, account, plan: claude_plan_label(c.subscription_type.as_deref()) };
    }
    if api_key_env {
        return ProviderAuth::api_key();
    }
    ProviderAuth::unauthenticated()
}

fn env_set(k: &str) -> bool {
    std::env::var_os(k).is_some_and(|v| !v.is_empty())
}

pub fn claude_auth() -> ProviderAuth {
    let creds = read_claude_credentials();
    let profile = read_json(&dirs::home_dir().unwrap_or_default().join(".claude.json"));
    claude_auth_from(creds.as_ref(), profile.as_ref(), now_ms(), env_set("ANTHROPIC_API_KEY"))
}

/// settings.providers.codex.homePath, else CODEX_HOME, else ~/.codex.
pub fn codex_home(codex_home_setting: &str) -> PathBuf {
    let s = codex_home_setting.trim();
    if !s.is_empty() {
        return PathBuf::from(s);
    }
    std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".codex"))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CodexAuth {
    pub access_token: Option<String>,
    pub account_id: Option<String>,
    pub api_key: Option<String>,
    pub email: Option<String>,
    pub plan_type: Option<String>,
}

/// Parsed auth.json of Codex, including the claims of its id_token.
pub fn parse_codex_auth(j: &Map<String, Value>) -> CodexAuth {
    let empty = Map::new();
    let tokens = j.get("tokens").and_then(Value::as_object).unwrap_or(&empty);
    let claims = decode_jwt_payload(str_field(tokens, "id_token")).unwrap_or_default();
    let auth_claim = claims.get("https://api.openai.com/auth").and_then(Value::as_object).unwrap_or(&empty);
    let non_empty = |v: Option<&str>| v.filter(|s| !s.is_empty()).map(String::from);
    CodexAuth {
        access_token: non_empty(str_field(tokens, "access_token")),
        account_id: non_empty(str_field(tokens, "account_id")).or_else(|| non_empty(str_field(auth_claim, "chatgpt_account_id"))),
        api_key: non_empty(str_field(j, "OPENAI_API_KEY")),
        email: str_field(&claims, "email").map(String::from),
        plan_type: str_field(auth_claim, "chatgpt_plan_type").map(String::from),
    }
}

pub fn read_codex_auth(codex_home_setting: &str) -> Option<CodexAuth> {
    read_json(&codex_home(codex_home_setting).join("auth.json")).map(|j| parse_codex_auth(&j))
}

pub fn codex_auth_from(a: Option<&CodexAuth>, api_key_env: bool) -> ProviderAuth {
    if let Some(a) = a
        && (a.access_token.is_some() || a.api_key.is_some())
    {
        let plan = if a.access_token.is_some() { codex_plan_label(a.plan_type.as_deref()) } else { Some(tr!("API-Key", "API key").into()) };
        return ProviderAuth { status: AuthStatus::Authenticated, account: a.email.clone().filter(|e| !e.is_empty()), plan };
    }
    if api_key_env {
        return ProviderAuth::api_key();
    }
    ProviderAuth::unauthenticated()
}

pub fn codex_auth_status(codex_home_setting: &str) -> ProviderAuth {
    codex_auth_from(read_codex_auth(codex_home_setting).as_ref(), env_set("OPENAI_API_KEY"))
}

/* ------------------------------------------------------------------ */
/* Latest published versions                                           */
/* ------------------------------------------------------------------ */

pub fn codex_arch_triple() -> &'static str {
    if cfg!(target_arch = "aarch64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
}

pub fn claude_platform_key() -> &'static str {
    if cfg!(target_arch = "aarch64") { "win32-arm64" } else { "win32-x64" }
}

/// GET {CLAUDE_RELEASES}/stable → "2.1.3".
pub fn fetch_claude_latest() -> Result<String, String> {
    let res = http::get(&format!("{CLAUDE_RELEASES}/stable"), &[], RELEASE_TIMEOUT).map_err(|e| e.to_string())?;
    if !res.ok() {
        return Err(format!("HTTP {}", res.status));
    }
    parse_version(res.text().trim()).ok_or_else(|| tr!("Unerwartete Versionsangabe", "Unexpected version").into())
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodexAsset {
    pub name: String,
    pub digest: Option<String>,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodexRelease {
    pub version: String,
    pub assets: Vec<CodexAsset>,
}

/// GitHub-style release JSON {tag_name, assets[]} of the Codex channel.
pub fn parse_codex_release(j: &Value) -> Result<CodexRelease, String> {
    let version = parse_version(j.get("tag_name").and_then(Value::as_str).unwrap_or(""));
    let (Some(version), Some(assets)) = (version, j.get("assets").and_then(Value::as_array)) else {
        return Err(tr!("Unerwartete Release-Angaben", "Unexpected release data").into());
    };
    let assets = assets
        .iter()
        .filter_map(|a| {
            Some(CodexAsset {
                name: a.get("name")?.as_str()?.to_string(),
                digest: a.get("digest").and_then(Value::as_str).map(String::from),
                browser_download_url: a.get("browser_download_url").and_then(Value::as_str).unwrap_or("").to_string(),
            })
        })
        .collect();
    Ok(CodexRelease { version, assets })
}

pub fn fetch_codex_release() -> Result<CodexRelease, String> {
    let res = http::get(CODEX_CHANNEL, &[("Accept", "application/json")], RELEASE_TIMEOUT).map_err(|e| e.to_string())?;
    if !res.ok() {
        return Err(format!("HTTP {}", res.status));
    }
    parse_codex_release(&res.json().ok_or(tr!("Unerwartete Release-Angaben", "Unexpected release data"))?)
}

type LatestCache = Mutex<HashMap<String, (Instant, Option<String>)>>;

fn latest_cache() -> &'static LatestCache {
    static C: OnceLock<LatestCache> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Latest published version, cached 1 h (5 min after a failed lookup; a failure keeps the last known version).
pub fn latest_version(id: &str, force: bool) -> Option<String> {
    let cached = latest_cache().lock().unwrap().get(id).cloned();
    if !force
        && let Some((at, v)) = &cached
        && at.elapsed() < if v.is_some() { LATEST_TTL } else { LATEST_RETRY_TTL }
    {
        return v.clone();
    }
    let fetched = if id == "claude" { fetch_claude_latest() } else { fetch_codex_release().map(|r| r.version) };
    let version = fetched.ok().or_else(|| cached.and_then(|(_, v)| v));
    latest_cache().lock().unwrap().insert(id.to_string(), (Instant::now(), version.clone()));
    version
}

/* ------------------------------------------------------------------ */
/* Status                                                              */
/* ------------------------------------------------------------------ */

/// The hint under a CLI provider (none when it was found and starts).
pub fn status_message(id: &str, custom_path: &str, resolved: bool, version: bool) -> Option<String> {
    let label = provider_label(id);
    if !resolved && !custom_path.trim().is_empty() {
        Some(trf!("Der eingestellte Pfad existiert nicht: {custom_path}", "The path in Settings does not exist: {custom_path}"))
    } else if !resolved {
        Some(trf!("{label} wurde nicht gefunden.", "{label} was not found."))
    } else if !version {
        Some(trf!("{label} wurde gefunden, startet aber nicht richtig.", "{label} was found but does not start properly."))
    } else {
        None
    }
}

/// Status of "claude" or "codex": binary, version, latest version, sign-in. Blocking (runs `--version`, may
/// fetch the latest version); call on a background thread. `codex_home_setting` = providers.codex.homePath.
pub fn provider_status(settings: &Settings, id: &str, codex_home_setting: &str) -> ProviderStatus {
    let p = settings.provider(id);
    let (resolved, latest) = std::thread::scope(|s| {
        let latest = s.spawn(|| latest_version(id, false));
        let resolved = resolve_binary_full(settings, id);
        (resolved, latest.join().unwrap_or(None))
    });
    let version = resolved.as_ref().and_then(|r| probe_version(id, &r.path, codex_home_setting));
    let auth = if id == "claude" { claude_auth() } else { codex_auth_status(codex_home_setting) };
    let update_available = matches!((&version, &latest), (Some(v), Some(l)) if compare_versions(l, v) == Ordering::Greater);
    ProviderStatus {
        id: id.to_string(),
        label: provider_label(id).to_string(),
        enabled: p.enabled,
        installed: resolved.is_some(),
        binary_path: resolved.as_ref().map(|r| r.path.to_string_lossy().into_owned()),
        source: resolved.as_ref().map(|r| r.source),
        message: status_message(id, &p.binary_path, resolved.is_some(), version.is_some()),
        version,
        latest_version: latest,
        update_available,
        auth,
        checked_at: now_ms(),
    }
}

/// Claude, Codex and the local server, probed in parallel.
pub fn all_provider_status(settings: &Settings, codex_home_setting: &str, local_api_key: &str) -> Vec<ProviderStatus> {
    std::thread::scope(|s| {
        let claude = s.spawn(|| provider_status(settings, "claude", codex_home_setting));
        let codex = s.spawn(|| provider_status(settings, "codex", codex_home_setting));
        let local = crate::local_model::local_status(settings, local_api_key);
        vec![claude.join().expect("claude status"), codex.join().expect("codex status"), local]
    })
}

/* ------------------------------------------------------------------ */
/* Login                                                               */
/* ------------------------------------------------------------------ */

/// Opens a new console window running the CLI (`claude`, or `codex login`) so the user can sign in.
pub fn open_login(settings: &Settings, id: &str, codex_home_setting: &str) -> Result<(), String> {
    let resolved = resolve_binary_full(settings, id).ok_or_else(|| trf!("{} wurde nicht gefunden.", "{} was not found.", provider_label(id)))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let title = if id == "claude" { "Claude Code Login" } else { "Codex Login" };
        let path = resolved.path.to_string_lossy();
        let inner = if id == "claude" { format!("\"\"{path}\"\"") } else { format!("\"\"{path}\" login\"") };
        let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "C:\\Windows\\System32\\cmd.exe".into());
        let mut cmd = std::process::Command::new(comspec);
        cmd.raw_arg("/d")
            .raw_arg("/c")
            .raw_arg(format!("start \"{title}\" cmd /k {inner}"))
            .env_clear()
            .envs(cli_env(id, codex_home_setting))
            .current_dir(dirs::home_dir().unwrap_or_default())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(DETACHED_PROCESS);
        cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (resolved, codex_home_setting);
        Err(tr!("Nur unter Windows unterstützt.", "Only supported on Windows.").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("2.1.3 (Claude Code)").as_deref(), Some("2.1.3"));
        assert_eq!(parse_version("codex-cli 0.46.0-alpha.3\n").as_deref(), Some("0.46.0-alpha.3"));
        assert_eq!(parse_version("rust-v0.47.0").as_deref(), Some("0.47.0"));
        assert_eq!(parse_version("v1.2 und 10.20.30-"), Some("10.20.30".into()));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn compares_versions_like_semver() {
        use Ordering::*;
        assert_eq!(compare_versions("2.1.10", "2.1.9"), Greater);
        assert_eq!(compare_versions("1.0.0", "1.0.0"), Equal);
        assert_eq!(compare_versions("1.0.0-beta", "1.0.0"), Less);
        assert_eq!(compare_versions("1.0.0", "1.0.0-rc.1"), Greater);
        assert_eq!(compare_versions("1.0.0-alpha.2", "1.0.0-alpha.10"), Less);
        assert_eq!(compare_versions("1.0.0-alpha", "1.0.0-alpha.1"), Less);
        assert_eq!(compare_versions("1.0.0-1", "1.0.0-alpha"), Less);
        assert_eq!(compare_versions("1.0.0-beta", "1.0.0-alpha"), Greater);
        assert_eq!(compare_versions("x", "1.0.0"), Less);
        assert_eq!(compare_versions("x", "y"), Equal);
    }

    #[test]
    fn plan_labels() {
        assert_eq!(claude_plan_label(Some("max")).as_deref(), Some("Claude Max"));
        assert_eq!(claude_plan_label(Some("team_premium")).as_deref(), Some("Claude Team Premium"));
        assert_eq!(codex_plan_label(Some("PLUS")).as_deref(), Some("ChatGPT Plus"));
        assert_eq!(codex_plan_label(Some("  ")), None);
        assert_eq!(claude_plan_label(None), None);
    }

    fn jwt(payload: &Value) -> String {
        let b = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string());
        format!("eyJhbGciOiJub25lIn0.{b}.sig")
    }

    #[test]
    fn decodes_jwt_payload() {
        let claims = json!({"email": "a@b.de", "https://api.openai.com/auth": {"chatgpt_plan_type": "pro", "chatgpt_account_id": "acc-1"}, "x": "ü??>"});
        let m = decode_jwt_payload(Some(&jwt(&claims))).unwrap();
        assert_eq!(m["email"], "a@b.de");
        assert_eq!(m["x"], "ü??>");
        assert!(decode_jwt_payload(Some("kein-jwt")).is_none());
        assert!(decode_jwt_payload(Some("a.!!!.c")).is_none());
        assert!(decode_jwt_payload(None).is_none());
    }

    #[test]
    fn codex_auth_from_auth_json() {
        let claims = json!({"email": "a@b.de", "https://api.openai.com/auth": {"chatgpt_plan_type": "plus", "chatgpt_account_id": "acc-1"}});
        let j = json!({"tokens": {"id_token": jwt(&claims), "access_token": "tok"}, "OPENAI_API_KEY": null});
        let a = parse_codex_auth(j.as_object().unwrap());
        assert_eq!(a.account_id.as_deref(), Some("acc-1"));
        assert_eq!(a.plan_type.as_deref(), Some("plus"));
        let auth = codex_auth_from(Some(&a), false);
        assert_eq!(auth, ProviderAuth { status: AuthStatus::Authenticated, account: Some("a@b.de".into()), plan: Some("ChatGPT Plus".into()) });
        let key_only = parse_codex_auth(json!({"OPENAI_API_KEY": "sk-1"}).as_object().unwrap());
        assert_eq!(codex_auth_from(Some(&key_only), false).plan.as_deref(), Some("API-Key"));
        assert_eq!(codex_auth_from(None, false).status, AuthStatus::Unauthenticated);
        assert_eq!(codex_auth_from(None, true).plan.as_deref(), Some("API-Key"));
    }

    #[test]
    fn claude_auth_from_credentials() {
        let creds = parse_claude_credentials(json!({"claudeAiOauth": {"accessToken": "a", "refreshToken": "r", "subscriptionType": "pro"}}).as_object().unwrap()).unwrap();
        let profile = json!({"oauthAccount": {"emailAddress": "m@x.de"}});
        let auth = claude_auth_from(Some(&creds), profile.as_object(), 0, false);
        assert_eq!(auth, ProviderAuth { status: AuthStatus::Authenticated, account: Some("m@x.de".into()), plan: Some("Claude Pro".into()) });
        let expired = ClaudeCredentials { access_token: Some("a".into()), expires_at: Some(1000.0), ..Default::default() };
        assert_eq!(claude_auth_from(Some(&expired), None, 2000, false).status, AuthStatus::Unauthenticated);
        assert_eq!(claude_auth_from(Some(&expired), None, 500, false).status, AuthStatus::Authenticated);
        assert_eq!(claude_auth_from(None, None, 0, true).plan.as_deref(), Some("API-Key"));
    }

    #[test]
    fn status_messages() {
        assert_eq!(status_message("claude", "C:\\x.exe", false, false).unwrap(), "Der eingestellte Pfad existiert nicht: C:\\x.exe");
        assert_eq!(status_message("codex", "", false, false).unwrap(), "Codex wurde nicht gefunden.");
        assert_eq!(status_message("claude", "", true, false).unwrap(), "Claude Code wurde gefunden, startet aber nicht richtig.");
        assert_eq!(status_message("claude", "", true, true), None);
    }

    #[test]
    fn managed_binary_layout() {
        let dir = std::env::temp_dir().join(format!("mp-tools-{}", std::process::id()));
        let exe = dir.join("codex").join("0.47.0").join("bin");
        std::fs::create_dir_all(&exe).unwrap();
        assert_eq!(managed_binary(&dir, "codex"), None);
        std::fs::write(dir.join("codex").join("active.json"), r#"{"version":"0.47.0"}"#).unwrap();
        assert_eq!(read_active_version(&dir, "codex").as_deref(), Some("0.47.0"));
        assert_eq!(managed_binary(&dir, "codex"), None); // exe missing
        std::fs::write(exe.join("codex.exe"), b"").unwrap();
        assert_eq!(managed_binary(&dir, "codex"), Some(exe.join("codex.exe")));
        let r = resolve_binary_in("", &dir, "codex").unwrap();
        assert_eq!(r.source, BinarySource::Managed);
        assert_eq!(resolve_binary_in("C:\\gibt\\es\\nicht.exe", &dir, "codex"), None);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn parses_codex_release() {
        let r = parse_codex_release(&json!({"tag_name": "rust-v0.47.0", "assets": [{"name": "a.tar.gz", "digest": "sha256:ab", "browser_download_url": "https://x"}]})).unwrap();
        assert_eq!(r.version, "0.47.0");
        assert_eq!(r.assets[0].digest.as_deref(), Some("sha256:ab"));
        assert!(parse_codex_release(&json!({"tag_name": "x"})).is_err());
    }

    #[test]
    fn status_serializes_like_the_typescript_shape() {
        let s = ProviderStatus {
            id: "claude".into(),
            label: "Claude Code".into(),
            enabled: true,
            installed: true,
            binary_path: Some("C:\\claude.exe".into()),
            source: Some(BinarySource::Managed),
            version: Some("2.1.3".into()),
            latest_version: None,
            update_available: false,
            auth: ProviderAuth::unknown(),
            message: None,
            checked_at: 1,
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["binaryPath"], "C:\\claude.exe");
        assert_eq!(v["source"], "managed");
        assert_eq!(v["auth"], json!({"status": "unknown"}));
        assert!(v.get("message").is_none());
    }
}

