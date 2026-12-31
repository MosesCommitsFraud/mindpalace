//! Asking an OpenAI-compatible server: a language model, or a model that turns speech into text.

use mindpalace_palace::llm::{self, ResponseFormatMode};
use base64::Engine;
use serde_json::Value;
use std::net::IpAddr;
use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiServer {
    pub base_url: String,
    pub api_key: String,
    /// Empty = the first one the server names, for speech the first one that can listen.
    pub model: String,
    /// Puts the schema into the prompt right away, for servers that drop `response_format` without saying so.
    pub schema_in_prompt: bool,
    /// Certificates (PEM) to trust besides the well-known ones, for a server with one from its own company or network.
    pub ca_cert: String,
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
    match host.parse() {
        Ok(ip) => is_own_network(ip),
        Err(_) => !host.is_empty() && (!host.contains('.') || [".local", ".lan", ".home", ".internal", ".home.arpa", ".ts.net"].iter().any(|s| host.ends_with(s))),
    }
}

fn is_own_network(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            // 100.64/10: addresses of a VPN such as Tailscale
            ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// The certificates in a PEM text. Forms with a single line swallow the line breaks, so they are not needed.
fn certificates(pem: &str) -> Option<Vec<reqwest::Certificate>> {
    let certs = pem.split("-----BEGIN CERTIFICATE-----").skip(1).map(|c| {
        // some forms write a line break as \n
        let text: String = c.split("-----END").next()?.replace("\\n", "").split_whitespace().collect();
        reqwest::Certificate::from_der(&base64::engine::general_purpose::STANDARD.decode(text).ok()?).ok()
    });
    certs.collect::<Option<Vec<_>>>().filter(|c| !c.is_empty())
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

    /// Whether requests go there unencrypted.
    pub fn is_plain(&self) -> bool {
        self.base().is_ok_and(|b| b.starts_with("http://"))
    }

    /// Unencrypted requests stay in one's own network: what an address says is not enough, where it leads counts.
    async fn client(&self, base: &str, timeout: Duration) -> Result<reqwest::Client, String> {
        crate::net::init_tls();
        let mut b = reqwest::Client::builder().timeout(timeout).connect_timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none());
        if !self.ca_cert.trim().is_empty() {
            let own = certificates(&self.ca_cert).ok_or_else(|| tr!("Das eigene Zertifikat ist nicht lesbar. Es muss mit -----BEGIN CERTIFICATE----- beginnen.", "The certificate of your own cannot be read. It has to start with -----BEGIN CERTIFICATE-----.").to_string())?;
            b = b.tls_certs_merge(own);
        }
        if !is_safe_address(base) {
            let url = reqwest::Url::parse(base).map_err(|e| e.to_string())?;
            let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_string();
            let addrs: Vec<_> = tokio::net::lookup_host((host.as_str(), url.port_or_known_default().unwrap_or(80))).await.map_err(|e| trf!("{base} ist nicht erreichbar ({e}).", "{base} can't be reached ({e})."))?.collect();
            if url.scheme() != "http" || !addrs.iter().all(|a| is_own_network(a.ip())) {
                return Err(trf!("{base} liegt außerhalb deines Netzes und wäre unverschlüsselt. Bitte eine Adresse mit https:// eintragen.", "{base} is outside of your network and would be unencrypted. Please set an address with https://."));
            }
            // exactly the ones just looked at
            b = b.resolve_to_addrs(&host, &addrs);
        }
        b.build().map_err(|e| cause(&e))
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
        let (status, text) = self.send(self.client(&base, Duration::from_secs(20)).await?.get(format!("{base}/models")), &base).await?;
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
        let http = self.client(&base, timeout).await?;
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

    /// The models to try for speech. The set one, as long as the server has it: the model behind an address may be
    /// swapped. Otherwise all it names, because a list does not say which of them can listen.
    async fn speech_models(&self) -> Result<Vec<String>, String> {
        match self.models().await {
            Ok(m) if !self.model.is_empty() && m.contains(&self.model) => Ok(vec![self.model.clone()]),
            Ok(m) if !m.is_empty() => Ok(m),
            Ok(_) if self.model.is_empty() => Err(tr!("Der KI-Server meldet keine Modelle.", "The AI server reports no models.").into()),
            Err(e) if self.model.is_empty() => Err(e),
            // has no list, but maybe the model
            _ => Ok(vec![self.model.clone()]),
        }
    }

    /// Sends a recording (WAV) to `/audio/transcriptions` and returns the text and the model it is from.
    pub async fn transcribe(&self, audio: &[u8], language: Option<&str>, timeout: Duration) -> Result<(String, String), String> {
        let base = self.base()?;
        let http = self.client(&base, timeout).await?;
        let mut refused = None;
        for model in self.speech_models().await? {
            let mut fields = vec![("model", model.as_str()), ("response_format", "json"), ("temperature", "0")];
            fields.extend(language.map(|l| ("language", l)));
            let (kind, body) = form(&fields, audio);
            let (status, text) = self.send(http.post(format!("{base}/audio/transcriptions")).header("content-type", kind).body(body), &base).await?;
            let e = match status {
                200 => return spoken(&text).map(|t| (t, model)).ok_or_else(|| tr!("Das Sprachmodell hat keinen Text geliefert.", "The speech model returned no text.").into()),
                404 => trf!("Unter {base} gibt es kein Sprachmodell „{model}“ (HTTP 404).", "There is no speech model “{model}” at {base} (HTTP 404)."),
                413 => return Err(tr!("Die Aufnahme ist zu lang für das Sprachmodell.", "The recording is too long for the speech model.").into()),
                _ => trf!("Das Sprachmodell meldet HTTP {status}: {}", "The speech model reports HTTP {status}: {}", llm::error_detail(&text)),
            };
            // maybe this one cannot listen, but the next one can
            if !matches!(status, 400 | 404 | 422) {
                return Err(e);
            }
            refused.get_or_insert(e);
        }
        Err(refused.unwrap_or_default())
    }
}

/// A multipart form with a recording as its file, and its content type.
fn form(fields: &[(&str, &str)], audio: &[u8]) -> (String, Vec<u8>) {
    // must not occur in the content; nobody can put this one into a recording by chance
    const EDGE: &str = "----mindpalace-dictation-7f3a9c";
    let mut body = Vec::with_capacity(audio.len() + 1024);
    for (name, value) in fields {
        body.extend_from_slice(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    }
    body.extend_from_slice(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"diktat.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
    body.extend_from_slice(audio);
    body.extend_from_slice(format!("\r\n--{EDGE}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={EDGE}"), body)
}

/// The text of an answer: `text` (OpenAI), `transcript`, or the bare text.
fn spoken(answer: &str) -> Option<String> {
    let answer = answer.trim();
    if !answer.starts_with('{') {
        return Some(answer.into());
    }
    let v: Value = serde_json::from_str(answer).ok()?;
    ["text", "transcript"].iter().find_map(|k| v.get(k)?.as_str()).map(|t| t.trim().into())
}

/// A second of silence, to try a speech model with.
pub fn silence() -> Vec<u8> {
    const RATE: u32 = 16_000;
    let size = RATE * 2;
    let mut wav = Vec::with_capacity(size as usize + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    for x in [1u16, 1] {
        wav.extend_from_slice(&x.to_le_bytes());
    }
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&size.to_le_bytes());
    for x in [2u16, 16] {
        wav.extend_from_slice(&x.to_le_bytes());
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&size.to_le_bytes());
    wav.resize(size as usize + 44, 0);
    wav
}

/// Whether the required fields of the outermost object are there.
fn fits(v: &Value, schema: &Value) -> bool {
    schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).all(|k| v.get(k).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_of_a_recording() {
        assert_eq!(spoken(r#"{"text":" Milch kaufen. ","usage":{}}"#).as_deref(), Some("Milch kaufen."));
        assert_eq!(spoken(r#"{"transcript":""}"#).as_deref(), Some(""));
        assert_eq!(spoken("Milch\n").as_deref(), Some("Milch"));
        assert_eq!(spoken(r#"{"error":"x"}"#), None);
        assert_eq!(silence().len(), 32_044);
    }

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
