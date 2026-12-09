//! What the local model server tells about each model, measured instead of hard-coded (port of
//! electron/localCaps.ts, itself a port of Talos' probe_efforts / model_icons):
//! - reasoning-effort levels: which `reasoning_effort` values change the rendered prompt (vLLM /tokenize),
//! - the brand icon: model name / vLLM root first (model_icons), else the Hugging Face organisation behind it
//!   and, without an icon for that, its profile picture.
//!
//! Caches live in <userData>/model-caps (efforts.json, hf-orgs.json, avatars/), same files as the Electron app.

use crate::http::{self, HttpError, encode_uri_component};
use crate::local_model::{LocalProvider, LocalSettingsExt, auth_headers, header_refs, model_list, normalize_base_url};
use crate::model_icons::{local_icon_key, org_keys, pick_icon_key};
use crate::provider_status::now_ms;
use crate::settings::{Settings, user_data_dir};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

/// Names effort levels go by, faster → more thorough. Which ones a model honours is measured.
pub const EFFORT_VOCABULARY: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];
/// A value no template knows: a validating template rejects it, a lenient one renders it like its default.
pub const EFFORT_SENTINEL: &str = "talos-probe-no-such-level";

const CONCLUSIVE_TTL_MS: i64 = 3_600_000;
const RETRY_TTL_MS: i64 = 60_000;
const HF_MISS_TTL_MS: i64 = 86_400_000;
const HF: &str = "https://huggingface.co";
const MAX_IMAGE_BYTES: usize = 256 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const HF_TIMEOUT: Duration = Duration::from_secs(8);

/// <userData>/model-caps
pub fn cache_dir() -> PathBuf {
    user_data_dir().join("model-caps")
}

/* ------------------------------------------------------------------ */
/* Small helpers                                                       */
/* ------------------------------------------------------------------ */

/// "http://h:8000/v1" → "http://h:8000"; vLLM serves /tokenize there.
pub fn api_root(base: &str) -> String {
    let b = base.trim_end_matches('/');
    b.strip_suffix("/v1").unwrap_or(b).to_string()
}

fn read_json_file(file: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// JSON.stringify(value, null, 1), best effort (cache only).
fn write_json_file(file: &Path, value: &impl Serialize) {
    let mut buf = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, serde_json::ser::PrettyFormatter::with_indent(b" "));
    if value.serialize(&mut ser).is_ok() {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, buf);
    }
}

/* ------------------------------------------------------------------ */
/* Served models                                                       */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedModel {
    pub id: String,
    /// vLLM's served path, e.g. "/models/Qwen4-35B-A3B-NVFP4".
    pub root: Option<String>,
    pub owned_by: Option<String>,
}

/// Models of a /models answer with vLLM's `root` and `owned_by`.
pub fn parse_served_models(body: &Value) -> Vec<ServedModel> {
    let mut out: Vec<ServedModel> = vec![];
    for m in model_list(body).map(Vec::as_slice).unwrap_or(&[]) {
        let (id, root, owned_by) = match m {
            Value::String(s) => (s.clone(), None, None),
            _ => (
                m.get("id").and_then(Value::as_str).or_else(|| m.get("name").and_then(Value::as_str)).unwrap_or("").to_string(),
                m.get("root").and_then(Value::as_str).filter(|r| !r.is_empty()).map(String::from),
                m.get("owned_by").and_then(Value::as_str).map(String::from),
            ),
        };
        if id.trim().is_empty() || out.iter().any(|x| x.id == id) {
            continue;
        }
        out.push(ServedModel { id, root, owned_by });
    }
    out
}

/// GET {baseUrl}/models. Err only when the server is unreachable; a non-2xx answer gives an empty list.
pub fn served_models(p: &LocalProvider, timeout: Duration) -> Result<Vec<ServedModel>, HttpError> {
    let base = normalize_base_url(&p.base_url);
    if base.is_empty() {
        return Ok(vec![]);
    }
    let h = auth_headers(&p.api_key, true);
    let res = http::get(&format!("{base}/models"), &header_refs(&h), timeout)?;
    if !res.ok() {
        return Ok(vec![]);
    }
    Ok(res.json().map(|b| parse_served_models(&b)).unwrap_or_default())
}

/* ------------------------------------------------------------------ */
/* Effort probe                                                        */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffortProbe {
    pub efforts: Vec<String>,
    #[serde(rename = "default")]
    pub default: Option<String>,
    pub conclusive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Rendered {
    Ok(String),
    Rejected,
    Error,
}

fn render(p: &LocalProvider, base: &str, model: &str, kwargs: Value, use_tokenize: bool, timeout: Duration) -> Rendered {
    let messages = json!([{ "role": "user", "content": "hi" }]);
    let (url, payload) = if use_tokenize {
        (format!("{}/tokenize", api_root(base)), json!({ "model": model, "messages": messages, "add_generation_prompt": true, "chat_template_kwargs": kwargs }))
    } else {
        (format!("{base}/chat/completions"), json!({ "model": model, "messages": messages, "max_tokens": 1, "chat_template_kwargs": kwargs }))
    };
    let h = auth_headers(&p.api_key, true);
    let Ok(res) = http::post_json(&url, &header_refs(&h), &payload.to_string(), timeout) else { return Rendered::Error };
    if res.status == 400 || res.status == 422 {
        return Rendered::Rejected;
    }
    if !res.ok() {
        return Rendered::Error;
    }
    let body = res.json();
    if use_tokenize {
        return match body.as_ref().and_then(|b| b.get("tokens")).filter(|t| t.is_array()) {
            Some(t) => Rendered::Ok(t.to_string()),
            None => Rendered::Error,
        };
    }
    match body.as_ref().and_then(|b| b.pointer("/usage/prompt_tokens")).and_then(Value::as_f64) {
        Some(n) => Rendered::Ok(js_number(n)),
        None => Rendered::Error,
    }
}

fn js_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { n.to_string() }
}

/// The decision of probe_efforts from the rendered prompts (pure, testable).
/// The template rejects the sentinel → every accepted level is real; it renders the sentinel → a level is real
/// when it renders differently. The level rendering exactly like "no value" is the default. Fewer than two
/// levels → none.
fn decide_efforts(baseline: &str, sentinel: &Rendered, rendered: &[(&str, Rendered)], use_tokenize: bool) -> EffortProbe {
    let conclusive = rendered.iter().all(|(_, r)| *r != Rendered::Error);
    let value = |lv: &str| match rendered.iter().find(|(l, _)| *l == lv).map(|(_, r)| r) {
        Some(Rendered::Ok(v)) => Some(v.as_str()),
        _ => None,
    };
    let mut valid: Vec<&str> = rendered
        .iter()
        .filter_map(|(lv, r)| match r {
            Rendered::Ok(v) if *sentinel == Rendered::Rejected || !matches!(sentinel, Rendered::Ok(s) if s == v) => Some(*lv),
            _ => None,
        })
        .collect();
    if use_tokenize {
        // Two names with the same token ids are one level; keep the later name.
        let snapshot = valid.clone();
        valid.retain(|lv| {
            let v = value(lv);
            snapshot.iter().rev().find(|other| value(other) == v) == Some(lv)
        });
    }
    let mut def = valid.iter().find(|lv| value(lv) == Some(baseline)).map(|s| s.to_string());
    if valid.len() < 2 {
        valid.clear();
        def = None;
    }
    EffortProbe { efforts: valid.into_iter().map(String::from).collect(), default: def, conclusive }
}

/// Which `reasoning_effort` values change the rendered prompt (Talos probe_efforts). Falls back from vLLM's
/// /tokenize to one-token chat completions when /tokenize is not there.
pub fn probe_efforts(p: &LocalProvider, model: &str, use_tokenize: Option<bool>, timeout: Option<Duration>) -> EffortProbe {
    let base = normalize_base_url(&p.base_url);
    if base.is_empty() {
        return EffortProbe::default();
    }
    let use_tokenize = use_tokenize.unwrap_or(true);
    let timeout = timeout.unwrap_or(PROBE_TIMEOUT);
    let r = |kwargs: Value| render(p, &base, model, kwargs, use_tokenize, timeout);

    let Rendered::Ok(baseline) = r(json!({})) else {
        // /tokenize can be missing (not vLLM, or behind a proxy): try the completion path once.
        return if use_tokenize { probe_efforts(p, model, Some(false), Some(timeout)) } else { EffortProbe::default() };
    };
    let sentinel = r(json!({ "reasoning_effort": EFFORT_SENTINEL }));
    if sentinel == Rendered::Error {
        return EffortProbe::default();
    }
    let rendered: Vec<(&str, Rendered)> = EFFORT_VOCABULARY.iter().map(|lv| (*lv, r(json!({ "reasoning_effort": lv })))).collect();
    decide_efforts(&baseline, &sentinel, &rendered, use_tokenize)
}

/* Measured efforts per (server, model), kept in memory and on disk. */

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffortEntry {
    #[serde(flatten)]
    pub probe: EffortProbe,
    /// Unix milliseconds of the measurement.
    pub at: i64,
}

/// Parses efforts.json ({"<base>|<model>": {efforts, default, conclusive, at}}); broken entries are skipped.
pub fn parse_efforts_cache(text: &str) -> BTreeMap<String, EffortEntry> {
    let Ok(Value::Object(m)) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return BTreeMap::new() };
    m.into_iter()
        .filter_map(|(k, v)| {
            let at = v.get("at").and_then(Value::as_f64)? as i64;
            let probe = EffortProbe {
                efforts: v.get("efforts")?.as_array()?.iter().filter_map(|e| e.as_str().map(String::from)).collect(),
                default: v.get("default").and_then(Value::as_str).map(String::from),
                conclusive: v.get("conclusive").and_then(Value::as_bool).unwrap_or(false),
            };
            Some((k, EffortEntry { probe, at }))
        })
        .collect()
}

/// Only conclusive measurements go to disk.
pub fn efforts_cache_to_disk(cache: &BTreeMap<String, EffortEntry>) -> BTreeMap<&String, &EffortEntry> {
    cache.iter().filter(|(_, v)| v.probe.conclusive).collect()
}

pub fn effort_key(base: &str, model: &str) -> String {
    format!("{base}|{model}")
}

/// Still valid: 1 h for a conclusive measurement, 1 min otherwise.
pub fn is_fresh(e: &EffortEntry, now_ms: i64) -> bool {
    now_ms - e.at < if e.probe.conclusive { CONCLUSIVE_TTL_MS } else { RETRY_TTL_MS }
}

struct EffortState {
    cache: Option<BTreeMap<String, EffortEntry>>,
    pending: HashSet<String>,
}

fn effort_state() -> &'static (Mutex<EffortState>, Condvar) {
    static S: OnceLock<(Mutex<EffortState>, Condvar)> = OnceLock::new();
    S.get_or_init(|| (Mutex::new(EffortState { cache: None, pending: HashSet::new() }), Condvar::new()))
}

fn efforts_file() -> PathBuf {
    cache_dir().join("efforts.json")
}

fn cache_of(st: &mut EffortState) -> &mut BTreeMap<String, EffortEntry> {
    st.cache.get_or_insert_with(|| std::fs::read_to_string(efforts_file()).map(|t| parse_efforts_cache(&t)).unwrap_or_default())
}

/// Measures (or returns the cached measurement of) one model's effort levels. Concurrent calls share one probe.
pub fn measured_efforts(p: &LocalProvider, model: &str, refresh: bool, use_tokenize: Option<bool>) -> EffortProbe {
    let base = normalize_base_url(&p.base_url);
    let key = effort_key(&base, model);
    let (lock, cv) = effort_state();
    {
        let mut st = lock.lock().unwrap();
        if !refresh
            && let Some(hit) = cache_of(&mut st).get(&key).filter(|e| is_fresh(e, now_ms()))
        {
            return hit.probe.clone();
        }
        if st.pending.contains(&key) {
            // Another thread is measuring this model: wait for its result.
            while st.pending.contains(&key) {
                st = cv.wait(st).unwrap();
            }
            return cache_of(&mut st).get(&key).map(|e| e.probe.clone()).unwrap_or_default();
        }
        st.pending.insert(key.clone());
    }
    let res = probe_efforts(p, model, use_tokenize, None);
    let mut st = lock.lock().unwrap();
    let cache = cache_of(&mut st);
    cache.insert(key.clone(), EffortEntry { probe: res.clone(), at: now_ms() });
    write_json_file(&efforts_file(), &efforts_cache_to_disk(cache));
    st.pending.remove(&key);
    cv.notify_all();
    res
}

/// Levels for the request path without waiting on the server: the last measurement (even a stale one), and a
/// background measurement when there is none or it is old.
pub fn known_efforts(p: &LocalProvider, model: &str) -> Option<EffortProbe> {
    let base = normalize_base_url(&p.base_url);
    if base.is_empty() || model.is_empty() {
        return None;
    }
    let hit = {
        let mut st = effort_state().0.lock().unwrap();
        cache_of(&mut st).get(&effort_key(&base, model)).cloned()
    };
    if !hit.as_ref().is_some_and(|e| is_fresh(e, now_ms())) {
        let (p, model) = (p.clone(), model.to_string());
        std::thread::spawn(move || {
            measured_efforts(&p, &model, false, None);
        });
    }
    hit.map(|e| e.probe)
}

/// The chat_template_kwargs a request carries for `level`: only a level measured for this model.
pub fn effort_kwargs(probe: Option<&EffortProbe>, level: &str) -> Option<Value> {
    let probe = probe?;
    (!level.is_empty() && probe.efforts.iter().any(|e| e == level)).then(|| json!({ "reasoning_effort": level }))
}

/* ------------------------------------------------------------------ */
/* Hugging Face organisation and avatar                                */
/* ------------------------------------------------------------------ */

/// /^[A-Za-z0-9][A-Za-z0-9._-]{0,95}$/
pub fn is_hf_name(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 96 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct OrgEntry {
    org: Option<String>,
    checked: i64,
}

fn org_cache() -> &'static Mutex<Option<BTreeMap<String, OrgEntry>>> {
    static C: OnceLock<Mutex<Option<BTreeMap<String, OrgEntry>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

fn orgs_file() -> PathBuf {
    cache_dir().join("hf-orgs.json")
}

fn load_orgs() -> BTreeMap<String, OrgEntry> {
    let Some(Value::Object(m)) = read_json_file(&orgs_file()) else { return BTreeMap::new() };
    m.into_iter()
        .filter_map(|(k, v)| Some((k, OrgEntry { org: v.get("org").and_then(Value::as_str).map(String::from), checked: v.get("checked")?.as_f64()? as i64 })))
        .collect()
}

fn hf_json(path_and_query: &str) -> Option<Value> {
    let res = http::get(&format!("{HF}{path_and_query}"), &[("Accept", "application/json")], HF_TIMEOUT).ok()?;
    if res.ok() { res.json() } else { None }
}

/// The organisation of a repo's base model (cardData.base_model), else its author.
fn base_model_org(repo: &str) -> Option<String> {
    let path: Vec<String> = repo.split('/').map(encode_uri_component).collect();
    let info = hf_json(&format!("/api/models/{}", path.join("/")))?;
    let mut b = info.pointer("/cardData/base_model").cloned();
    if let Some(Value::Array(a)) = &b {
        b = a.first().cloned();
    }
    if let Some(s) = b.as_ref().and_then(Value::as_str)
        && s.contains('/')
    {
        return s.split('/').next().map(String::from);
    }
    info.get("author").and_then(Value::as_str).map(String::from)
}

/// The org directly in an "Org/Model" name, without the network.
pub fn direct_hf_org(name: &str) -> Option<String> {
    let clean = name.trim().trim_end_matches('/');
    let parts: Vec<&str> = clean.split('/').collect();
    (parts.len() == 2 && !clean.starts_with('/') && parts.iter().all(|x| is_hf_name(x))).then(|| parts[0].to_string())
}

/// The Hugging Face organisation for a model name or path: "Qwen/Qwen4" directly, otherwise one search
/// (cached in hf-orgs.json; a miss is retried after a day).
pub fn lookup_hf_org(name: &str) -> Option<String> {
    if let Some(org) = direct_hf_org(name) {
        return Some(org);
    }
    let clean = name.trim().trim_end_matches('/');
    let term = clean.rsplit('/').next().unwrap_or("");
    if term.is_empty() {
        return None;
    }
    let lkey = term.to_lowercase();
    {
        let mut c = org_cache().lock().unwrap();
        let cache = c.get_or_insert_with(load_orgs);
        if let Some(hit) = cache.get(&lkey)
            && (hit.org.is_some() || now_ms() - hit.checked < HF_MISS_TTL_MS)
        {
            return hit.org.clone();
        }
    }
    let mut org = None;
    let results = hf_json(&format!("/api/models?search={}&sort=downloads&direction=-1&limit=1", encode_uri_component(term)));
    let first = results.as_ref().and_then(Value::as_array).and_then(|a| a.first());
    let repo = first.and_then(|f| f.get("id").and_then(Value::as_str).or_else(|| f.get("modelId").and_then(Value::as_str)));
    if let Some(repo) = repo.filter(|r| r.contains('/')) {
        org = base_model_org(repo).or_else(|| repo.split('/').next().map(String::from));
    }
    let mut c = org_cache().lock().unwrap();
    let cache = c.get_or_insert_with(load_orgs);
    cache.insert(lkey, OrgEntry { org: org.clone(), checked: now_ms() });
    write_json_file(&orgs_file(), cache);
    org
}

fn image_ext(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/svg+xml" => Some("svg"),
        _ => None,
    }
}

fn ext_mime(ext: &str) -> Option<&'static str> {
    match ext {
        "png" => Some("image/png"),
        "jpg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

/// /<script|javascript:|\son[a-z]+\s*=/i — SVGs with scripts or event handlers are refused.
pub fn svg_is_unsafe(svg: &str) -> bool {
    let l = svg.to_ascii_lowercase();
    if l.contains("<script") || l.contains("javascript:") {
        return true;
    }
    let b = l.as_bytes();
    for i in 0..b.len() {
        if !b[i].is_ascii_whitespace() || !l[i + 1..].starts_with("on") {
            continue;
        }
        let mut j = i + 3;
        if j > b.len() || !b.get(j).is_some_and(u8::is_ascii_lowercase) {
            continue;
        }
        while j < b.len() && b[j].is_ascii_lowercase() {
            j += 1;
        }
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if b.get(j) == Some(&b'=') {
            return true;
        }
    }
    false
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The organisation's Hugging Face profile picture as a data URL, downloaded once into model-caps/avatars.
pub fn hf_avatar(org: &str) -> Option<String> {
    if !is_hf_name(org) {
        return None;
    }
    let dir = cache_dir().join("avatars");
    let prefix = format!("{org}.");
    if let Ok(rd) = std::fs::read_dir(&dir)
        && let Some(existing) = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).find(|f| f.starts_with(&prefix))
        && let Some(mime) = ext_mime(&existing[prefix.len()..])
        && let Ok(bytes) = std::fs::read(dir.join(&existing))
    {
        return Some(data_url(mime, &bytes));
    }
    for kind in ["organizations", "users"] {
        let Some(info) = hf_json(&format!("/api/{kind}/{}/avatar", encode_uri_component(org))) else { continue };
        let u = info.get("avatarUrl").and_then(Value::as_str).unwrap_or("");
        let Ok(parsed) = url::Url::parse(u) else { continue };
        let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
        if !u.starts_with("https://") || !host.ends_with("huggingface.co") {
            continue;
        }
        let Ok(img) = http::get(u, &[], HF_TIMEOUT) else { continue };
        let Some(ext) = image_ext(&img.content_type) else { continue };
        if !img.ok() || img.body.is_empty() || img.body.len() > MAX_IMAGE_BYTES {
            continue;
        }
        if ext == "svg" && svg_is_unsafe(&String::from_utf8_lossy(&img.body)) {
            continue;
        }
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{org}.{ext}")), &img.body);
        return Some(data_url(&img.content_type, &img.body));
    }
    None
}

/* ------------------------------------------------------------------ */
/* Everything per model                                                */
/* ------------------------------------------------------------------ */

/// Mirrors `LocalModelCaps` of src/shared/api.ts (serialized camelCase).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelCaps {
    pub id: String,
    pub root: Option<String>,
    /// Hugging Face organisation, looked up only when the name alone gives no icon.
    pub org: Option<String>,
    /// Brand icon key (model-icons/<key>.svg) from name, root, org or host; None = none.
    pub icon_key: Option<String>,
    /// The organisation's profile picture when the icon set has no mark for it.
    pub avatar_data_url: Option<String>,
    /// Measured `reasoning_effort` levels, faster → more thorough; [] = none / not measurable.
    pub efforts: Vec<String>,
    /// The level the model uses without a value.
    pub effort_default: Option<String>,
}

fn icon_info(available: &BTreeSet<String>, m: &ServedModel) -> (Option<String>, Option<String>) {
    if local_icon_key(available, &m.id, m.root.as_deref()).is_some() {
        return (None, None);
    }
    for name in [m.root.as_deref(), Some(m.id.as_str())].into_iter().flatten() {
        let Some(org) = lookup_hf_org(name) else { continue };
        if org_keys(&org).iter().any(|k| available.contains(k)) {
            return (Some(org), None);
        }
        if let Some(avatar) = hf_avatar(&org) {
            return (Some(org), Some(avatar));
        }
    }
    (None, None)
}

/// Icon and effort levels of every model the server lists (plus the configured model when it is not listed).
/// `available_keys` = keys of the shipped brand icons. Blocking; models are probed in parallel.
pub fn local_model_caps(settings: &Settings, api_key: &str, available_keys: &BTreeSet<String>, refresh: bool) -> Vec<LocalModelCaps> {
    local_model_caps_for(&settings.local_provider(api_key), available_keys, refresh)
}

pub fn local_model_caps_for(p: &LocalProvider, available: &BTreeSet<String>, refresh: bool) -> Vec<LocalModelCaps> {
    if normalize_base_url(&p.base_url).is_empty() {
        return vec![];
    }
    let Ok(mut models) = served_models(p, Duration::from_secs(5)) else { return vec![] };
    if !p.model.is_empty() && !models.iter().any(|m| m.id == p.model) {
        models.insert(0, ServedModel { id: p.model.clone(), root: None, owned_by: None });
    }
    let vllm = models.iter().any(|m| m.owned_by.as_deref().unwrap_or("").eq_ignore_ascii_case("vllm"));
    std::thread::scope(|s| {
        let jobs: Vec<_> = models
            .iter()
            .map(|m| {
                s.spawn(move || {
                    let (icon, eff) = std::thread::scope(|s2| {
                        let eff = s2.spawn(|| measured_efforts(p, &m.id, refresh, vllm.then_some(true)));
                        let icon = icon_info(available, m);
                        (icon, eff.join().unwrap_or_default())
                    });
                    let (org, avatar) = icon;
                    let icon_key = pick_icon_key(available, &m.id, m.root.as_deref(), org.as_deref(), Some(&p.base_url));
                    LocalModelCaps {
                        id: m.id.clone(),
                        root: m.root.clone(),
                        org,
                        avatar_data_url: if icon_key.is_some() { None } else { avatar },
                        icon_key,
                        efforts: eff.efforts,
                        effort_default: eff.default,
                    }
                })
            })
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> Rendered {
        Rendered::Ok(s.into())
    }

    #[test]
    fn api_root_strips_v1() {
        assert_eq!(api_root("http://h:8000/v1"), "http://h:8000");
        assert_eq!(api_root("http://h:8000/v1/"), "http://h:8000");
        assert_eq!(api_root("http://h:8000/api"), "http://h:8000/api");
    }

    #[test]
    fn effort_decision_with_rejected_sentinel() {
        let rendered = vec![
            ("minimal", Rendered::Rejected),
            ("low", ok("[1]")),
            ("medium", ok("[2]")),
            ("high", ok("[3]")),
            ("xhigh", Rendered::Rejected),
            ("max", Rendered::Rejected),
        ];
        let p = decide_efforts("[2]", &Rendered::Rejected, &rendered, true);
        assert_eq!(p.efforts, vec!["low", "medium", "high"]);
        assert_eq!(p.default.as_deref(), Some("medium"));
        assert!(p.conclusive);
    }

    #[test]
    fn effort_decision_with_lenient_template() {
        // Sentinel renders like the default; "medium" == default render → dropped; "high"/"max" same tokens → keep "max".
        let rendered = vec![
            ("minimal", ok("[0]")),
            ("low", ok("[1]")),
            ("medium", ok("[2]")),
            ("high", ok("[3]")),
            ("xhigh", Rendered::Error),
            ("max", ok("[3]")),
        ];
        let p = decide_efforts("[2]", &ok("[2]"), &rendered, true);
        assert_eq!(p.efforts, vec!["minimal", "low", "max"]);
        assert_eq!(p.default, None);
        assert!(!p.conclusive);
        // Fewer than two levels → none.
        let one = vec![("low", ok("[1]")), ("medium", ok("[2]"))];
        assert_eq!(decide_efforts("[2]", &ok("[2]"), &one, false).efforts, Vec::<String>::new());
    }

    #[test]
    fn efforts_cache_round_trip() {
        let text = r#"{
 "http://h:8000/v1|qwen": {
  "efforts": ["low", "medium", "high"],
  "default": "medium",
  "conclusive": true,
  "at": 1765000000000
 },
 "http://h:8000/v1|other": {"efforts": [], "default": null, "conclusive": false, "at": 5},
 "kaputt": {"efforts": "x"}
}"#;
        let c = parse_efforts_cache(text);
        assert_eq!(c.len(), 2);
        let e = &c["http://h:8000/v1|qwen"];
        assert_eq!(e.probe.default.as_deref(), Some("medium"));
        assert_eq!(e.at, 1_765_000_000_000);
        assert!(is_fresh(e, e.at + CONCLUSIVE_TTL_MS - 1));
        assert!(!is_fresh(e, e.at + CONCLUSIVE_TTL_MS));
        assert!(!is_fresh(&c["http://h:8000/v1|other"], 5 + RETRY_TTL_MS));
        let disk = serde_json::to_value(efforts_cache_to_disk(&c)).unwrap();
        assert_eq!(disk.as_object().unwrap().len(), 1);
        assert_eq!(disk["http://h:8000/v1|qwen"], serde_json::json!({"efforts": ["low", "medium", "high"], "default": "medium", "conclusive": true, "at": 1765000000000i64}));
        assert!(parse_efforts_cache("kein json").is_empty());
    }

    #[test]
    fn effort_kwargs_only_for_measured_levels() {
        let p = EffortProbe { efforts: vec!["low".into(), "high".into()], default: None, conclusive: true };
        assert_eq!(effort_kwargs(Some(&p), "high"), Some(json!({"reasoning_effort": "high"})));
        assert_eq!(effort_kwargs(Some(&p), "max"), None);
        assert_eq!(effort_kwargs(None, "high"), None);
        assert_eq!(effort_kwargs(Some(&p), ""), None);
    }

    #[test]
    fn served_models_and_orgs() {
        let v = json!({"object": "list", "data": [{"id": "qwen", "root": "/models/Qwen4-35B", "owned_by": "vllm"}, {"id": "qwen"}, {"id": "x", "root": ""}]});
        let m = parse_served_models(&v);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].root.as_deref(), Some("/models/Qwen4-35B"));
        assert_eq!(m[1].root, None);
        assert_eq!(direct_hf_org("Qwen/Qwen4-35B").as_deref(), Some("Qwen"));
        assert_eq!(direct_hf_org("/models/Qwen4"), None);
        assert_eq!(direct_hf_org("qwen4"), None);
        assert!(is_hf_name("deepseek-ai"));
        assert!(!is_hf_name("-x"));
        assert!(!is_hf_name("a b"));
    }

    #[test]
    fn svg_safety() {
        assert!(svg_is_unsafe("<svg><SCRIPT>x</script></svg>"));
        assert!(svg_is_unsafe("<svg onload = \"x\">"));
        assert!(svg_is_unsafe("<a href='javascript:x'>"));
        assert!(!svg_is_unsafe("<svg viewBox=\"0 0 1 1\"><path d=\"M0\"/></svg>"));
        assert!(svg_is_unsafe("<svg one=\"1\">")); // like the regex: " one=" matches
    }

    #[test]
    fn caps_serialize_camel_case() {
        let c = LocalModelCaps { id: "q".into(), root: None, org: None, icon_key: Some("qwen".into()), avatar_data_url: None, efforts: vec![], effort_default: None };
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["iconKey"], "qwen");
        assert!(v["avatarDataUrl"].is_null());
    }
}
