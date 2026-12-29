//! Asking an OpenAI-compatible server.

use mindpalace_palace::llm::{self, ResponseFormatMode};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiServer {
    pub base_url: String,
    pub api_key: String,
    /// Empty = the first one the server names.
    pub model: String,
    /// Puts the schema into the prompt right away, for servers that drop `response_format` without saying so.
    pub schema_in_prompt: bool,
}

pub struct AiAnswer {
    pub data: Value,
    pub model: String,
    /// False when the server only answered properly with the schema in the prompt.
    pub structured: bool,
}

/// Unencrypted HTTP is only acceptable inside one's own network.
pub fn is_safe_address(base: &str) -> bool {
    if base.starts_with("https://") {
        return true;
    }
    let Some(rest) = base.strip_prefix("http://") else { return false };
    let host = rest.split('/').next().unwrap_or("").rsplit_once('@').map_or(rest.split('/').next().unwrap_or(""), |x| x.1);
    let host = if let Some(v6) = host.strip_prefix('[') { v6.split(']').next().unwrap_or("") } else { host.rsplit_once(':').map_or(host, |x| x.0) };
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            // 100.64/10: addresses of a VPN such as Tailscale
            ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => !host.is_empty() && (!host.contains('.') || [".local", ".lan", ".home", ".internal", ".home.arpa", ".ts.net"].iter().any(|s| host.ends_with(s))),
    }
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    crate::net::init_tls();
    reqwest::Client::builder().timeout(timeout).connect_timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())
}

fn cause(e: &reqwest::Error) -> String {
    let mut e: &dyn std::error::Error = e;
    while let Some(s) = e.source() {
        e = s;
    }
    e.to_string()
}

impl AiServer {
    fn base(&self) -> Result<String, String> {
        let base = llm::normalize_base_url(&self.base_url);
        if base.is_empty() { Err(tr!("Keine gültige Adresse des KI-Servers eingestellt.", "No valid address of the AI server set.").into()) } else { Ok(base) }
    }

    async fn send(&self, req: reqwest::RequestBuilder, base: &str) -> Result<(u16, String), String> {
        let req = if self.api_key.is_empty() { req } else { req.bearer_auth(&self.api_key) };
        let fail = |e: reqwest::Error| {
            if e.is_timeout() {
                tr!("Der KI-Server hat nicht rechtzeitig geantwortet.", "The AI server did not answer in time.").to_string()
            } else {
                trf!("{base} ist nicht erreichbar ({}).", "{base} can't be reached ({}).", cause(&e))
            }
        };
        let mut res = req.send().await.map_err(fail)?;
        let status = res.status().as_u16();
        let mut body = vec![];
        while let Some(c) = res.chunk().await.map_err(fail)? {
            body.extend_from_slice(&c);
            if body.len() > 8 * 1024 * 1024 {
                return Err(tr!("Die Antwort des KI-Servers ist zu groß.", "The AI server's answer is too large.").into());
            }
        }
        match status {
            401 | 403 => Err(trf!("Der KI-Server lehnt den API-Schlüssel ab (HTTP {status}).", "The AI server rejects the API key (HTTP {status}).")),
            _ => Ok((status, String::from_utf8_lossy(&body).into_owned())),
        }
    }

    pub async fn models(&self) -> Result<Vec<String>, String> {
        let base = self.base()?;
        let (status, text) = self.send(client(Duration::from_secs(20))?.get(format!("{base}/models")), &base).await?;
        if status != 200 {
            return Err(trf!("Der KI-Server meldet HTTP {status}: {}", "The AI server reports HTTP {status}: {}", llm::error_detail(&text)));
        }
        serde_json::from_str(&text)
            .ok()
            .and_then(|v| llm::parse_model_ids(&v))
            .ok_or_else(|| tr!("Unter der Adresse antwortet kein KI-Server.", "There is no AI server at this address.").into())
    }

    pub async fn ask(&self, task: &str, prompt: &str, schema: &Value, model: Option<&str>, timeout: Duration) -> Result<AiAnswer, String> {
        let base = self.base()?;
        let mut model = model.filter(|m| !m.is_empty()).unwrap_or(&self.model).to_string();
        if model.is_empty() {
            model = self.models().await?.into_iter().next().ok_or_else(|| tr!("Der KI-Server meldet keine Modelle.", "The AI server reports no models.").to_string())?;
        }
        let http = client(timeout)?;
        let url = format!("{base}/chat/completions");
        let modes: &[ResponseFormatMode] = if self.schema_in_prompt { &[ResponseFormatMode::None] } else { &[ResponseFormatMode::JsonSchema, ResponseFormatMode::JsonObject, ResponseFormatMode::None] };
        let mut last = String::new();
        for mode in modes {
            let body = llm::build_chat_body(&model, prompt, schema, task, *mode, None);
            let (status, text) = self.send(http.post(&url).json(&body), &base).await?;
            match status {
                200 => {}
                // does not know this way of asking for a format: the next, simpler one
                400 | 422 => {
                    last = llm::error_detail(&text);
                    continue;
                }
                404 => return Err(trf!("Der KI-Server kennt das Modell „{model}“ oder die Adresse nicht (HTTP 404).", "The AI server does not know the model “{model}” or the address (HTTP 404).")),
                _ => return Err(trf!("Der KI-Server meldet HTTP {status}: {}", "The AI server reports HTTP {status}: {}", llm::error_detail(&text))),
            }
            let answer = serde_json::from_str::<Value>(&text).ok();
            let content = answer.as_ref().and_then(llm::completion_text).unwrap_or_default();
            let used = answer.as_ref().and_then(|a| a.get("model")).and_then(Value::as_str).unwrap_or(&model).to_string();
            match llm::parse_local_answer(&content) {
                Ok(data) if fits(&data, schema) => return Ok(AiAnswer { data, model: used, structured: *mode == ResponseFormatMode::JsonSchema }),
                // took the format without an error and then ignored it
                _ => last = tr!("die Antwort hat nicht das verlangte Format", "the answer does not have the requested format").into(),
            }
        }
        Err(trf!("Der KI-Server hat keine brauchbare Antwort gegeben ({last}).", "The AI server gave no usable answer ({last})."))
    }
}

/// Whether the required fields of the outermost object are there.
fn fits(v: &Value, schema: &Value) -> bool {
    schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).all(|k| v.get(k).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_http_only_at_home() {
        for ok in ["https://api.example.com/v1", "http://192.168.1.5:8000/v1", "http://ki-server:8000/v1", "http://box.local/v1", "http://[::1]:80/v1", "http://127.0.0.1/v1", "http://100.101.1.2/v1"] {
            assert!(is_safe_address(ok), "{ok}");
        }
        for bad in ["http://api.example.com/v1", "http://8.8.8.8/v1", "http://192.168.1.5.example.com/v1", "ftp://x", "", "http://box.local@evil.example/v1", "http://100.200.1.1/v1"] {
            assert!(!is_safe_address(bad), "{bad}");
        }
    }
}
