//! The server engine (electron/dictation.ts serverTranscribe, dictationCore.ts): an OpenAI-compatible
//! `/audio/transcriptions` endpoint, e.g. vLLM with Cohere Transcribe.

use std::time::Duration;

/// "server:8000/v1/" → "http://server:8000/v1"; strips a pasted "/audio/transcriptions" or "/models".
pub fn normalize_base_url(raw: &str) -> Result<String, String> {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return Err(tr!("Keine Server-Adresse eingetragen.", "No server address entered.").into());
    }
    if !s.contains("://") {
        s = format!("http://{s}");
    }
    let u = url::Url::parse(&s).map_err(|_| tr!("Die Server-Adresse ist ungültig.", "The server address is not valid.").to_string())?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return Err(tr!("Die Server-Adresse muss mit http:// oder https:// beginnen.", "The server address must start with http:// or https://.").into());
    }
    let mut p = u.path().trim_end_matches('/').to_string();
    for suffix in ["/audio/transcriptions", "/models"] {
        if p.to_lowercase().ends_with(suffix) {
            p.truncate(p.len() - suffix.len());
        }
    }
    let host = u.host_str().unwrap_or("");
    let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
    Ok(format!("{}://{host}{port}{p}", u.scheme()))
}

/// Text of a transcription response: OpenAI {text}, {transcript}, or plain text.
pub fn parse_response(body: &str, content_type: &str) -> Result<String, String> {
    let t = body.trim();
    if content_type.contains("json") || t.starts_with('{') {
        let v: serde_json::Value = serde_json::from_str(t).map_err(|_| tr!("Der Server lieferte kein gültiges JSON.", "The server did not return valid JSON.").to_string())?;
        for k in ["text", "transcript"] {
            if let Some(s) = v.get(k).and_then(|x| x.as_str()) {
                return Ok(s.trim().to_string());
            }
        }
        return Err(tr!("Die Antwort des Servers enthält keinen Text.", "The server's response contains no text.").into());
    }
    Ok(t.to_string())
}

fn http_error_text(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|j| {
            j.pointer("/error/message").or_else(|| j.get("error")).or_else(|| j.get("message")).or_else(|| j.get("detail")).and_then(|x| x.as_str()).map(str::to_string)
        })
        .unwrap_or_else(|| body.trim().chars().take(200).collect());
    let head = match status {
        401 | 403 => tr!("Zugriff verweigert – API-Schlüssel prüfen", "Access denied, check the API key").to_string(),
        404 => tr!("Endpunkt nicht gefunden – Adresse prüfen (meist endet sie auf /v1)", "Endpoint not found, check the address (it usually ends in /v1)").to_string(),
        413 => tr!("Die Aufnahme ist zu groß für den Server", "The recording is too large for the server").to_string(),
        s => trf!("Server-Fehler (HTTP {s})", "Server error (HTTP {s})"),
    };
    if detail.is_empty() { head } else { format!("{head}: {detail}") }
}

/// Sends a WAV to `<base>/audio/transcriptions` (multipart) and returns the text.
pub fn transcribe(base_url: &str, model: &str, language: &str, api_key: &str, wav: &[u8]) -> Result<String, String> {
    let base = normalize_base_url(base_url)?;
    let model = if model.trim().is_empty() { "cohere-transcribe" } else { model.trim() };
    let boundary = "----mindpalace-dictation-7f3a9c";
    let mut fields: Vec<(&str, String)> = vec![("model", model.to_string())];
    if !language.is_empty() && language != "auto" {
        fields.push(("language", language.to_string()));
    }
    fields.push(("response_format", "json".into()));
    fields.push(("temperature", "0".into()));
    let mut body = Vec::with_capacity(wav.len() + 1024);
    for (k, v) in &fields {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"diktat.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut req = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build()
        .post(&format!("{base}/audio/transcriptions"))
        .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .set("Accept", "application/json");
    if !api_key.is_empty() {
        req = req.set("Authorization", &format!("Bearer {api_key}"));
    }
    match req.send_bytes(&body) {
        Ok(res) => {
            let ct = res.content_type().to_string();
            let text = res.into_string().map_err(|e| e.to_string())?;
            parse_response(&text, &ct)
        }
        Err(ureq::Error::Status(code, res)) => Err(http_error_text(code, &res.into_string().unwrap_or_default())),
        Err(e) => Err(trf!("{base} ist nicht erreichbar: {e}", "{base} can't be reached: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_and_responses() {
        assert_eq!(normalize_base_url("server:8000/v1/").unwrap(), "http://server:8000/v1");
        assert_eq!(normalize_base_url("https://x.example/v1/audio/transcriptions").unwrap(), "https://x.example/v1");
        assert!(normalize_base_url("").is_err());
        assert!(normalize_base_url("ftp://x").is_err());
        assert_eq!(parse_response("{\"text\": \" Hallo \"}", "application/json").unwrap(), "Hallo");
        assert_eq!(parse_response("Hallo", "text/plain").unwrap(), "Hallo");
        assert!(parse_response("{\"x\":1}", "").is_err());
        assert!(http_error_text(401, "{\"error\":{\"message\":\"bad key\"}}").ends_with("bad key"));
    }
}
