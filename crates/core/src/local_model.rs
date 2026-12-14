//! "Lokales Modell": an OpenAI-compatible server (the team's vLLM "Talos", Ollama, LM Studio …).
//! Port of electron/localModel.ts (model list, status, chat completions with structured output).

use crate::http::{self, HttpError};
use crate::local_caps;
use crate::provider_status::{ProviderAuth, ProviderStatus, now_ms};
use crate::providers::{AiOk, Task};
use crate::settings::Settings;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub const LOCAL_AI_TIMEOUT: Duration = Duration::from_secs(120);
pub const LOCAL_STATUS_TIMEOUT: Duration = Duration::from_secs(5);

/* ------------------------------------------------------------------ */
/* Settings                                                            */
/* ------------------------------------------------------------------ */

/// settings.providers.local as the TS `LocalProviderSettings` (without iconDataUrl).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LocalProvider {
    pub enabled: bool,
    pub base_url: String,
    /// "" = none (label falls back to "Lokales Modell").
    pub display_name: String,
    /// Model id from GET /models; "" = first listed.
    pub model: String,
    /// Optional bearer token.
    pub api_key: String,
    pub effort_quick: String,
    pub effort_default: String,
}

impl LocalProvider {
    /// The display name, else "Lokales Modell" (providerLabel(settings, "local")).
    pub fn label(&self) -> String {
        if self.display_name.trim().is_empty() { tr!("Lokales Modell", "Local model").into() } else { self.display_name.trim().to_string() }
    }

    /// The reasoning level configured for this task (pickModel(...).effort).
    pub fn effort_for(&self, task: Task) -> &str {
        if is_quick(task) { &self.effort_quick } else { &self.effort_default }
    }
}

/// Local provider settings from the existing getters. `providers.local.apiKey` has no getter yet, so it is passed in.
pub trait LocalSettingsExt {
    fn local_provider(&self, api_key: &str) -> LocalProvider;
}

impl LocalSettingsExt for Settings {
    fn local_provider(&self, api_key: &str) -> LocalProvider {
        let p = self.provider("local");
        LocalProvider {
            enabled: p.enabled,
            base_url: self.local_base_url().to_string(),
            display_name: self.local_display_name(),
            model: self.local_model().to_string(),
            api_key: api_key.to_string(),
            effort_quick: p.effort_quick,
            effort_default: p.effort_default,
        }
    }
}

fn is_quick(task: Task) -> bool {
    matches!(task, Task::Formulate | Task::Steps | Task::Chat | Task::Merge)
}

/// AiTask string of the TS side ("formulate", "steps", …).
pub fn task_name(task: Task) -> &'static str {
    match task {
        Task::Formulate => "formulate",
        Task::Steps => "steps",
        Task::Summarize => "summarize",
        Task::Structure => "structure",
        Task::Chat => "chat",
        Task::Merge => "merge",
    }
}

/* ------------------------------------------------------------------ */
/* Base URL and HTTP                                                   */
/* ------------------------------------------------------------------ */

/// Trims, adds http:// when the scheme is missing and "/v1" when the URL has no path. "" when unusable.
pub fn normalize_base_url(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return String::new();
    }
    let has_scheme = s.find("://").is_some_and(|i| {
        let scheme = &s[..i];
        scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if !has_scheme {
        s = format!("http://{s}");
    }
    let Ok(u) = url::Url::parse(&s) else { return String::new() };
    if u.scheme() != "http" && u.scheme() != "https" {
        return String::new();
    }
    let mut p = u.path().trim_end_matches('/').to_string();
    if p.is_empty() {
        p = "/v1".into();
    }
    format!("{}{p}", u.origin().ascii_serialization())
}

pub(crate) fn auth_headers(api_key: &str, json: bool) -> Vec<(&'static str, String)> {
    let mut h = vec![("Accept", "application/json".to_string())];
    if json {
        h.push(("Content-Type", "application/json".to_string()));
    }
    if !api_key.is_empty() {
        h.push(("Authorization", format!("Bearer {api_key}")));
    }
    h
}

pub(crate) fn header_refs<'a>(h: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    h.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

/// The model list of a /models answer: `data` (OpenAI) or `models` (Ollama-style).
pub(crate) fn model_list(body: &Value) -> Option<&Vec<Value>> {
    body.get("data").and_then(Value::as_array).or_else(|| body.get("models").and_then(Value::as_array))
}

/// Ids of a /models answer, unique, in server order. None = no model list in the body.
pub fn parse_model_ids(body: &Value) -> Option<Vec<String>> {
    let list = model_list(body)?;
    let mut ids: Vec<String> = vec![];
    for m in list {
        let id = match m {
            Value::String(s) => Some(s.as_str()),
            _ => m.get("id").and_then(Value::as_str).or_else(|| m.get("name").and_then(Value::as_str)),
        };
        if let Some(id) = id.filter(|s| !s.trim().is_empty())
            && !ids.iter().any(|x| x == id)
        {
            ids.push(id.to_string());
        }
    }
    Some(ids)
}

/// Model ids from GET {baseUrl}/models. German error message on failure.
pub fn fetch_local_models(p: &LocalProvider, timeout: Duration) -> Result<Vec<String>, String> {
    let base = normalize_base_url(&p.base_url);
    if base.is_empty() {
        return Err(tr!("Keine Server-URL eingestellt.", "No server URL set.").into());
    }
    let h = auth_headers(&p.api_key, false);
    let res = match http::get(&format!("{base}/models"), &header_refs(&h), timeout) {
        Ok(r) => r,
        Err(HttpError::Timeout) => return Err(trf!("Keine Antwort von {base} innerhalb von {} Sekunden.", "No response from {base} within {} seconds.", timeout.as_secs_f64().round() as u64)),
        Err(HttpError::Transport(cause)) => return Err(trf!("{base} ist nicht erreichbar ({cause}).", "{base} can't be reached ({cause}).")),
    };
    if res.status == 401 || res.status == 403 {
        return Err(trf!("API-Schlüssel abgelehnt (HTTP {}).", "API key rejected (HTTP {}).", res.status));
    }
    if !res.ok() {
        return Err(trf!("{base}/models antwortet mit HTTP {}.", "{base}/models responded with HTTP {}.", res.status));
    }
    let Some(body) = res.json() else {
        return Err(trf!("{base}/models liefert kein JSON – ist das ein OpenAI-kompatibler Server?", "{base}/models does not return JSON. Is this an OpenAI-compatible server?"));
    };
    parse_model_ids(&body).ok_or_else(|| trf!("{base}/models liefert keine Modellliste.", "{base}/models does not return a list of models."))
}

/* ------------------------------------------------------------------ */
/* Status                                                              */
/* ------------------------------------------------------------------ */

/// "1 Modell" / "3 Modelle" and the hint for an empty list or a configured model the server does not serve.
pub fn models_summary(models: &[String], configured: &str) -> (String, Option<String>) {
    let n = models.len();
    let message = if n == 0 {
        Some(tr!("Der Server meldet keine Modelle.", "The server reports no models.").to_string())
    } else if !configured.is_empty() && !models.iter().any(|m| m == configured) {
        Some(trf!("Das eingestellte Modell „{configured}“ ist auf dem Server nicht verfügbar.", "The selected model “{configured}” is not available on the server."))
    } else {
        None
    };
    (format!("{n} {}", if n == 1 { tr!("Modell", "model") } else { tr!("Modelle", "models") }), message)
}

/// Status of the local server; `installed` = reachable. Blocking (up to LOCAL_STATUS_TIMEOUT).
pub fn local_status(settings: &Settings, api_key: &str) -> ProviderStatus {
    local_status_for(&settings.local_provider(api_key))
}

pub fn local_status_for(p: &LocalProvider) -> ProviderStatus {
    let base = normalize_base_url(&p.base_url);
    let mut status = ProviderStatus {
        id: "local".into(),
        label: p.label(),
        enabled: p.enabled,
        installed: false,
        binary_path: (!base.is_empty()).then(|| base.clone()),
        source: None,
        version: None,
        latest_version: None,
        update_available: false,
        auth: ProviderAuth::unknown(),
        message: None,
        checked_at: now_ms(),
    };
    if base.is_empty() {
        status.message = Some(if p.base_url.trim().is_empty() { tr!("Keine Server-URL eingestellt.", "No server URL set.") } else { tr!("Ungültige Server-URL.", "Invalid server URL.") }.into());
        return status;
    }
    match fetch_local_models(p, LOCAL_STATUS_TIMEOUT) {
        Ok(models) => {
            let (version, message) = models_summary(&models, &p.model);
            status.installed = true;
            status.version = Some(version);
            status.message = message;
        }
        Err(e) => status.message = Some(e),
    }
    status
}

/* ------------------------------------------------------------------ */
/* Chat completions with structured output                             */
/* ------------------------------------------------------------------ */

pub const LOCAL_SYSTEM_RULES: &str = "Du bist ein Assistent in der Notiz-App Mindpalace. Antworte ausschließlich mit einem einzigen JSON-Objekt, \
das exakt dem vorgegebenen JSON-Schema entspricht. Kein Text davor oder danach, keine Markdown-Codeblöcke.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseFormatMode {
    JsonSchema,
    JsonObject,
    None,
}

/// Request body for one attempt. json_schema asks for strict structured output; the fallbacks put the schema into the prompt.
pub fn build_chat_body(model: &str, prompt: &str, schema: &Value, task: &str, mode: ResponseFormatMode, template_kwargs: Option<&Value>) -> Value {
    let system = if mode == ResponseFormatMode::JsonSchema { LOCAL_SYSTEM_RULES.to_string() } else { format!("{LOCAL_SYSTEM_RULES}\n\nJSON-Schema:\n{schema}") };
    let mut body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": prompt },
        ],
        "temperature": 0.2,
        "stream": false,
    });
    // e.g. { reasoning_effort: "high" }: only levels measured for this model (local_caps).
    if let Some(k) = template_kwargs.filter(|k| k.as_object().is_some_and(|o| !o.is_empty())) {
        body["chat_template_kwargs"] = k.clone();
    }
    match mode {
        ResponseFormatMode::JsonSchema => {
            let name = format!("mindpalace_{}", if task.is_empty() { "answer" } else { task });
            body["response_format"] = json!({ "type": "json_schema", "json_schema": { "name": name, "schema": schema, "strict": true } });
        }
        ResponseFormatMode::JsonObject => body["response_format"] = json!({ "type": "json_object" }),
        ResponseFormatMode::None => {}
    }
    body
}

fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    hay.get(from..)?.to_ascii_lowercase().find(needle).map(|i| i + from)
}

/// Drops reasoning blocks (<think>…</think>) some local models put before the answer.
pub fn strip_reasoning(text: &str) -> String {
    // 1. every complete <think>…</think> block
    let mut out = String::new();
    let mut pos = 0;
    while let Some(open) = find_ci(text, "<think>", pos) {
        match find_ci(text, "</think>", open + 7) {
            Some(close) => {
                out.push_str(&text[pos..open]);
                pos = close + 8;
            }
            None => break,
        }
    }
    out.push_str(&text[pos..]);
    // 2. everything up to a dangling </think> (template opened the block in the prompt)
    if let Some(close) = find_ci(&out, "</think>", 0) {
        out = out[close + 8..].to_string();
    }
    out.trim().to_string()
}

/// The assistant text of a chat completion response (string or content-part array).
pub fn completion_text(body: &Value) -> Option<String> {
    let content = body.get("choices")?.get(0)?.get("message")?.get("content")?;
    match content {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => {
            let t: String = parts.iter().map(|c| c.as_str().or_else(|| c.get("text").and_then(Value::as_str)).unwrap_or("")).collect();
            (!t.is_empty()).then_some(t)
        }
        _ => None,
    }
}

fn find_balanced_end(s: &[u8], start: usize) -> Option<usize> {
    let mut stack: Vec<u8> = vec![];
    let (mut in_string, mut escaped) = (false, false);
    for (i, &c) in s.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                in_string = false;
            }
            continue;
        }
        match c {
            b'"' => in_string = true,
            b'{' => stack.push(b'}'),
            b'[' => stack.push(b']'),
            b'}' | b']' => {
                if stack.pop() != Some(c) {
                    return None;
                }
                if stack.is_empty() {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Parses text as JSON, or the first fenced ```json block / first balanced JSON object or array (helpers.ts extractJson).
pub fn extract_json(text: &str) -> Result<Value, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err(tr!("Leere Antwort", "Empty response").into());
    }
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        return Ok(v);
    }
    // ```json … ``` fences
    let mut rest = t;
    while let Some(open) = rest.find("```") {
        let after = &rest[open + 3..];
        let Some(close) = after.find("```") else { break };
        let mut inner = &after[..close];
        inner = inner.strip_prefix("json").or_else(|| inner.strip_prefix("JSON")).unwrap_or(inner);
        if let Ok(v) = serde_json::from_str::<Value>(inner.trim()) {
            return Ok(v);
        }
        rest = &after[close + 3..];
    }
    let b = t.as_bytes();
    for start in 0..b.len() {
        if b[start] != b'{' && b[start] != b'[' {
            continue;
        }
        if let Some(end) = find_balanced_end(b, start)
            && let Ok(v) = serde_json::from_str::<Value>(&t[start..=end])
        {
            return Ok(v);
        }
    }
    Err(tr!("Keine JSON-Antwort gefunden", "No JSON found in the response").into())
}

/// Parses the answer: plain JSON, fenced or the first balanced JSON object in surrounding text.
pub fn parse_local_answer(text: &str) -> Result<Value, String> {
    extract_json(&strip_reasoning(text))
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// The server's error message from an error body (JSON `error`/`message`/`detail`, else the text).
pub fn error_detail(text: &str) -> String {
    if let Ok(j) = serde_json::from_str::<Value>(text) {
        let m = match j.get("error") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(e) if e.get("message").is_some_and(|m| !m.is_null()) => Some(json_text(&e["message"])),
            _ => j.get("message").filter(|m| !m.is_null()).map(json_text).or_else(|| j.get("detail").and_then(Value::as_str).map(String::from)),
        };
        if let Some(m) = m.filter(|m| !m.is_empty()) {
            return cut(&m, 400);
        }
    }
    cut(text.trim(), 400)
}

fn json_text(v: &Value) -> String {
    v.as_str().map(String::from).unwrap_or_else(|| v.to_string())
}

#[derive(Debug, Clone)]
pub struct LocalRequest<'a> {
    pub task: Task,
    pub prompt: &'a str,
    pub schema: &'a Value,
    /// The chat's model choice; None = configured model (or the first served).
    pub model: Option<&'a str>,
    /// The chat's reasoning level; None = configured level for the task.
    pub effort: Option<&'a str>,
    /// Whole run (all fallback attempts); None = LOCAL_AI_TIMEOUT.
    pub timeout: Option<Duration>,
}

/// One structured request against {baseUrl}/chat/completions. Tries response_format json_schema, then
/// json_object, then none (schema in the prompt) when the server rejects the format with 400/422.
pub fn run_local(settings: &Settings, api_key: &str, req: &LocalRequest) -> Result<AiOk, String> {
    run_local_with(&settings.local_provider(api_key), req)
}

pub fn run_local_with(p: &LocalProvider, req: &LocalRequest) -> Result<AiOk, String> {
    let label = p.label();
    let base = normalize_base_url(&p.base_url);
    if base.is_empty() {
        return Err(trf!("{label}: Keine gültige Server-URL eingestellt.", "{label}: no valid server URL set."));
    }
    let timeout = req.timeout.unwrap_or(LOCAL_AI_TIMEOUT);
    let started = Instant::now();

    let mut model = req.model.filter(|m| !m.is_empty()).unwrap_or(&p.model).to_string();
    if model.is_empty() {
        model = fetch_local_models(p, LOCAL_STATUS_TIMEOUT).map_err(|e| format!("{label}: {e}"))?.into_iter().next().unwrap_or_default();
        if model.is_empty() {
            return Err(trf!("{label}: Der Server meldet keine Modelle.", "{label}: the server reports no models."));
        }
    }

    // Reasoning effort: the chat's choice, else the configured level, sent only when the model measurably has it.
    let level = req.effort.filter(|e| !e.is_empty()).unwrap_or(p.effort_for(req.task));
    let kwargs = if level.is_empty() { None } else { local_caps::effort_kwargs(local_caps::known_efforts(p, &model).as_ref(), level) };

    let h = auth_headers(&p.api_key, true);
    let url = format!("{base}/chat/completions");
    let mut last_error = String::new();
    for mode in [ResponseFormatMode::JsonSchema, ResponseFormatMode::JsonObject, ResponseFormatMode::None] {
        let remaining = timeout.saturating_sub(started.elapsed());
        let body = build_chat_body(&model, req.prompt, req.schema, task_name(req.task), mode, kwargs.as_ref());
        let res = match (remaining.is_zero(), http::post_json(&url, &header_refs(&h), &body.to_string(), remaining)) {
            (true, _) | (_, Err(HttpError::Timeout)) => return Err(trf!("{label} hat nicht innerhalb von {} Sekunden geantwortet.", "{label} did not respond within {} seconds.", timeout.as_secs_f64().round() as u64)),
            (_, Err(HttpError::Transport(cause))) => return Err(trf!("{label}: {base} ist nicht erreichbar ({cause}).", "{label}: {base} can't be reached ({cause}).")),
            (_, Ok(r)) => r,
        };
        let text = res.text();
        match res.status {
            400 | 422 => {
                // The server does not support this response_format: try the next, simpler one.
                last_error = format!("HTTP {}: {}", res.status, error_detail(&text));
                continue;
            }
            401 | 403 => return Err(trf!("{label}: API-Schlüssel abgelehnt (HTTP {}).", "{label}: API key rejected (HTTP {}).", res.status)),
            404 => return Err(trf!("{label}: {base}/chat/completions nicht gefunden (HTTP 404) – stimmt die Server-URL bzw. das Modell „{model}“?", "{label}: {base}/chat/completions not found (HTTP 404). Please check the server URL and the model “{model}”.")),
            _ if !res.ok() => {
                let detail = if text.trim().is_empty() { ".".to_string() } else { format!(": {}", error_detail(&text)) };
                return Err(trf!("{label} ist fehlgeschlagen (HTTP {}){detail}", "{label} failed (HTTP {}){detail}", res.status));
            }
            _ => {}
        }
        let Ok(body) = serde_json::from_str::<Value>(&text) else { return Err(trf!("{label} lieferte keine gültige Antwort.", "{label} did not return a valid response.")) };
        let content = completion_text(&body).filter(|c| !c.trim().is_empty()).ok_or_else(|| trf!("{label} lieferte eine leere Antwort.", "{label} returned an empty response."))?;
        let data = parse_local_answer(&content).map_err(|_| trf!("{label} lieferte kein gültiges JSON.", "{label} did not return valid JSON."))?;
        let used_model = body.get("model").and_then(Value::as_str).map(String::from).unwrap_or(model);
        return Ok(AiOk { data, model: Some(used_model), duration: started.elapsed() });
    }
    Err(trf!("{label} hat die Anfrage abgelehnt ({last_error}).", "{label} rejected the request ({last_error})."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_base_urls() {
        assert_eq!(normalize_base_url("  10.0.0.5:8000 "), "http://10.0.0.5:8000/v1");
        assert_eq!(normalize_base_url("http://h:8000/"), "http://h:8000/v1");
        assert_eq!(normalize_base_url("https://api.example.com/v1/"), "https://api.example.com/v1");
        assert_eq!(normalize_base_url("http://h:8000/api/v1//"), "http://h:8000/api/v1");
        assert_eq!(normalize_base_url("http://localhost:80"), "http://localhost/v1");
        assert_eq!(normalize_base_url("HTTP://Host:11434"), "http://host:11434/v1");
        assert_eq!(normalize_base_url("ftp://h"), "");
        assert_eq!(normalize_base_url("http://"), "");
        assert_eq!(normalize_base_url(""), "");
    }

    #[test]
    fn status_message_composition() {
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(models_summary(&ids(&["a"]), ""), ("1 Modell".to_string(), None));
        assert_eq!(models_summary(&ids(&["a", "b"]), "b"), ("2 Modelle".to_string(), None));
        assert_eq!(models_summary(&[], "").1.unwrap(), "Der Server meldet keine Modelle.");
        assert_eq!(models_summary(&ids(&["a"]), "x").1.unwrap(), "Das eingestellte Modell „x“ ist auf dem Server nicht verfügbar.");
        let none = local_status_for(&LocalProvider::default());
        assert_eq!(none.message.as_deref(), Some("Keine Server-URL eingestellt."));
        assert_eq!(none.label, "Lokales Modell");
        let bad = local_status_for(&LocalProvider { base_url: "ftp://x".into(), display_name: "Talos".into(), ..Default::default() });
        assert_eq!(bad.message.as_deref(), Some("Ungültige Server-URL."));
        assert_eq!(bad.label, "Talos");
        assert!(!bad.installed);
    }

    #[test]
    fn parses_model_lists() {
        let v = serde_json::json!({"data": [{"id": "qwen"}, {"id": "qwen"}, "llama", {"name": "x"}, {"id": " "}]});
        assert_eq!(parse_model_ids(&v).unwrap(), vec!["qwen", "llama", "x"]);
        assert_eq!(parse_model_ids(&serde_json::json!({"models": []})).unwrap(), Vec::<String>::new());
        assert!(parse_model_ids(&serde_json::json!({"x": 1})).is_none());
    }

    #[test]
    fn builds_chat_bodies() {
        let schema = serde_json::json!({"type": "object"});
        let kw = serde_json::json!({"reasoning_effort": "high"});
        let b = build_chat_body("m", "hallo", &schema, "chat", ResponseFormatMode::JsonSchema, Some(&kw));
        assert_eq!(b["response_format"]["json_schema"]["name"], "mindpalace_chat");
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        assert_eq!(b["chat_template_kwargs"]["reasoning_effort"], "high");
        assert_eq!(b["messages"][0]["content"], LOCAL_SYSTEM_RULES);
        let b = build_chat_body("m", "hallo", &schema, "", ResponseFormatMode::None, Some(&serde_json::json!({})));
        assert!(b.get("response_format").is_none());
        assert!(b.get("chat_template_kwargs").is_none());
        assert!(b["messages"][0]["content"].as_str().unwrap().ends_with("JSON-Schema:\n{\"type\":\"object\"}"));
        let b = build_chat_body("m", "p", &schema, "steps", ResponseFormatMode::JsonObject, None);
        assert_eq!(b["response_format"]["type"], "json_object");
    }

    #[test]
    fn parses_answers() {
        assert_eq!(strip_reasoning("<think>hmm</think> {\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_reasoning("nachgedacht</THINK>\n{}"), "{}");
        assert_eq!(parse_local_answer("<think>x</think>Hier: ```json\n{\"a\": [1]}\n``` fertig").unwrap(), serde_json::json!({"a": [1]}));
        assert_eq!(parse_local_answer("Antwort: {\"a\": \"}\"} danke").unwrap(), serde_json::json!({"a": "}"}));
        assert!(parse_local_answer("nichts").is_err());
        let body = serde_json::json!({"choices": [{"message": {"content": [{"type": "text", "text": "{\"a\""}, ":1}"]}}]});
        assert_eq!(completion_text(&body).as_deref(), Some("{\"a\":1}"));
        assert_eq!(completion_text(&serde_json::json!({"choices": []})), None);
    }

    #[test]
    fn error_details() {
        assert_eq!(error_detail(r#"{"error":{"message":"bad format"}}"#), "bad format");
        assert_eq!(error_detail(r#"{"error":"nope"}"#), "nope");
        assert_eq!(error_detail(r#"{"detail":"x"}"#), "x");
        assert_eq!(error_detail("  plain  "), "plain");
    }
}
