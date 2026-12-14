//! Small blocking HTTP client (ureq) for status probes, release lookups and the local model server.
//! Every call has its own timeout; callers run on background threads. Non-2xx answers are not errors here:
//! the caller sees the status and decides (mirrors `fetch`, which also resolves on HTTP errors).

use std::io::Read;
use std::time::{Duration, Instant};

/// Bodies larger than this are cut off (protects against endless responses).
const MAX_BODY: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    /// MIME type without parameters, lower case ("" when missing).
    pub content_type: String,
    pub body: Vec<u8>,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// No answer within the timeout.
    Timeout,
    /// Connection refused, DNS failure, TLS error … with a short cause text.
    Transport(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::Timeout => f.write_str(tr!("Zeitüberschreitung", "Timed out")),
            HttpError::Transport(m) => f.write_str(m),
        }
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(timeout).try_proxy_from_env(true).redirects(10).build()
}

fn finish(result: Result<ureq::Response, ureq::Error>, started: Instant, timeout: Duration) -> Result<Response, HttpError> {
    let resp = match result {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(t)) => return Err(transport_error(&t, started, timeout)),
    };
    let status = resp.status();
    let content_type = resp.content_type().trim().to_ascii_lowercase();
    let mut body = Vec::new();
    if let Err(e) = resp.into_reader().take(MAX_BODY).read_to_end(&mut body) {
        return Err(if is_timeout_io(&e) || started.elapsed() >= timeout { HttpError::Timeout } else { HttpError::Transport(e.to_string()) });
    }
    Ok(Response { status, content_type, body })
}

fn is_timeout_io(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock)
}

fn transport_error(t: &ureq::Transport, started: Instant, timeout: Duration) -> HttpError {
    let io = std::error::Error::source(t).and_then(|s| s.downcast_ref::<std::io::Error>());
    if io.is_some_and(is_timeout_io) || started.elapsed() + Duration::from_millis(50) >= timeout {
        return HttpError::Timeout;
    }
    let cause = match io {
        Some(e) => e.to_string(),
        None => t.message().map(str::to_string).unwrap_or_else(|| t.kind().to_string()),
    };
    HttpError::Transport(cause)
}

fn with_headers(mut req: ureq::Request, headers: &[(&str, &str)]) -> ureq::Request {
    for (k, v) in headers {
        req = req.set(k, v);
    }
    req
}

pub fn get(url: &str, headers: &[(&str, &str)], timeout: Duration) -> Result<Response, HttpError> {
    let started = Instant::now();
    let req = with_headers(agent(timeout).get(url), headers);
    finish(req.call(), started, timeout)
}

/// POST with a JSON body (`Content-Type: application/json` is set by the caller's headers or here).
pub fn post_json(url: &str, headers: &[(&str, &str)], body: &str, timeout: Duration) -> Result<Response, HttpError> {
    let started = Instant::now();
    let mut req = with_headers(agent(timeout).post(url), headers);
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
        req = req.set("Content-Type", "application/json");
    }
    finish(req.send_string(body), started, timeout)
}

/// `encodeURIComponent`: everything except A-Z a-z 0-9 - _ . ! ~ * ' ( ) is percent-encoded (UTF-8).
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_encode_uri_component() {
        assert_eq!(encode_uri_component("Qwen 4/ä?x=1"), "Qwen%204%2F%C3%A4%3Fx%3D1");
        assert_eq!(encode_uri_component("a-b_c.d!~*'()"), "a-b_c.d!~*'()");
    }
}
