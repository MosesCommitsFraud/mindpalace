//! Talking to an OpenAI-compatible server (vLLM, Ollama, LM Studio …): request bodies and the reading of answers.
//! No transport in here: the PC sends them with ureq, the iPhone and the gateway with their own client.

use serde_json::{Value, json};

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

/// The model list of a /models answer: `data` (OpenAI) or `models` (Ollama-style).
pub fn model_list(body: &Value) -> Option<&Vec<Value>> {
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

