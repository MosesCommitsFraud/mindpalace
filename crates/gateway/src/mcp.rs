//! The operator's tools over MCP (stdio, one JSON message per line). No notes and no questions pass through here.

use crate::config::Config;
use crate::server::{invite, team_code, utc};
use crate::store::Store;
use anyhow::Result;
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// What this process has to do with answering the devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Running {
    /// Another process does it, or none.
    Elsewhere = 0,
    /// Connects to the relay; takes up to 20 seconds.
    Starting = 1,
    Here = 2,
    /// Only for the command line: nobody answers.
    No = 3,
}

#[derive(Clone)]
pub struct State(Arc<AtomicU8>);

impl State {
    pub fn new(r: Running) -> Self {
        Self(Arc::new(AtomicU8::new(r as u8)))
    }
    pub fn set(&self, r: Running) {
        self.0.store(r as u8, Ordering::Relaxed);
    }
    fn text(&self) -> &'static str {
        match self.0.load(Ordering::Relaxed) {
            1 => "Running: starting, ready in a few seconds",
            2 => "Running: yes",
            3 => "Running: no",
            _ => "Running: another process uses the same data folder and answers the devices; this one takes over when it ends",
        }
    }
}

pub struct Tools {
    pub config: Config,
    pub store: Arc<Store>,
    pub running: State,
}

/// A PNG of the code, large enough for a phone camera.
fn qr_png(text: &str) -> Result<Vec<u8>> {
    const PX: usize = 6;
    const EDGE: usize = 4;
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L)?;
    let (n, dark) = (code.width(), code.to_colors());
    let size = (n + 2 * EDGE) * PX;
    let mut img = vec![255u8; size * size];
    for (i, _) in dark.iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark) {
        let (x, y) = ((i % n + EDGE) * PX, (i / n + EDGE) * PX);
        for row in y..y + PX {
            img[row * size + x..row * size + x + PX].fill(0);
        }
    }
    let mut out = vec![];
    let mut enc = png::Encoder::new(&mut out, size as u32, size as u32);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header()?;
    w.write_image_data(&img)?;
    w.finish()?;
    Ok(out)
}

fn picture(code: &str) -> Result<Value> {
    let png = base64::engine::general_purpose::STANDARD.encode(qr_png(code)?);
    Ok(json!({ "type": "image", "data": png, "mimeType": "image/png" }))
}

/// A number or a number as text: some platforms send every input as text. Missing or empty is the default.
pub fn number(args: &Value, name: &str, default: i64) -> Result<i64> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(default),
        Some(Value::String(s)) => s.trim().parse().map_err(|_| anyhow::anyhow!("{name} must be a whole number, not \"{s}\"")),
        Some(v) => v.as_i64().ok_or_else(|| anyhow::anyhow!("{name} must be a whole number, not {v}")),
    }
}

impl Tools {
    fn list(&self) -> Value {
        let none = json!({ "type": "object", "properties": {}, "additionalProperties": false });
        let mut t = vec![
            json!({ "name": "gateway_status", "description": "Shows whether the Mindpalace gateway is running, whether the AI server and the speech model can be reached and which setting is missing.",
                "inputSchema": none, "annotations": { "readOnlyHint": true } }),
            json!({ "name": "list_devices", "description": "Lists the devices paired with the gateway.", "inputSchema": none, "annotations": { "readOnlyHint": true } }),
        ];
        if self.config.admin_tools {
            t.push(json!({ "name": "create_invitation", "description": "Creates a code that lets the first device of a person use this gateway. Valid once, for one hour. Only for the operator; whoever has the code gets in.",
                "inputSchema": none, "annotations": { "readOnlyHint": false, "destructiveHint": false } }));
            t.push(json!({ "name": "create_team_code", "description": "Creates one code for several people. Everyone who enters it in Mindpalace gets a separate, private palace and can use the AI of this gateway. The code is shown only this once. Only for the operator; whoever has the code gets in.",
                "inputSchema": { "type": "object", "properties": {
                    "days": { "type": "string", "description": "How many days the code is valid, 1 to 365. Default: 30" },
                    "people": { "type": "string", "description": "How many people can use it, 1 to 1000. Default: 20" },
                    "label": { "type": "string", "description": "A name to recognize the code by. Default: Team" } }, "additionalProperties": false },
                "annotations": { "readOnlyHint": false, "destructiveHint": false } }));
            t.push(json!({ "name": "list_team_codes", "description": "Lists the team codes with their id, how often they were used and when they expire. The codes themselves are not stored.",
                "inputSchema": none, "annotations": { "readOnlyHint": true } }));
            t.push(json!({ "name": "revoke_team_code", "description": "Withdraws a team code: nobody else gets in with it. Devices that are paired already stay. Only for the operator.",
                "inputSchema": { "type": "object", "properties": { "code": { "type": "string", "description": "Id from list_team_codes" } }, "required": ["code"], "additionalProperties": false },
                "annotations": { "readOnlyHint": false, "destructiveHint": true } }));
            t.push(json!({ "name": "revoke_device", "description": "Removes a device from the gateway. It keeps the data it already has. Only for the operator.",
                "inputSchema": { "type": "object", "properties": { "device": { "type": "string", "description": "Id from list_devices; the first 6 characters are enough if they are unambiguous" } }, "required": ["device"], "additionalProperties": false },
                "annotations": { "readOnlyHint": false, "destructiveHint": true } }));
        }
        json!({ "tools": t })
    }

    pub async fn status(&self) -> Result<String> {
        let devices = self.store.all_devices()?;
        let mut out = vec![format!("Mindpalace gateway {}", env!("CARGO_PKG_VERSION"))];
        out.push(self.running.text().into());
        out.push(format!("Paired devices: {}", devices.iter().filter(|d| !d.waiting).count()));
        if self.config.has_ai() {
            match self.config.ai.models().await {
                Ok(m) if self.config.ai.model.is_empty() => out.push(format!("AI: reachable, uses {}", m.first().map_or("no model", |m| m))),
                Ok(m) if m.contains(&self.config.ai.model) => out.push(format!("AI: reachable, uses {}", self.config.ai.model)),
                Ok(m) => out.push(format!("AI: reachable, but it does not have the model {} (AI_MODEL). Available: {}", self.config.ai.model, m.join(", "))),
                Err(e) => out.push(format!("AI: {e}")),
            }
        } else {
            out.push("AI: not set up, only sync is available. Missing setting: AI_BASE_URL".into());
        }
        let d = &self.config.dictation;
        out.push(if self.config.has_dictation() {
            match d.models().await {
                Ok(m) if d.model.is_empty() => format!("Dictation: reachable, uses {}", m.first().map_or("no model", |m| m)),
                Ok(m) if m.contains(&d.model) => format!("Dictation: reachable, uses {}", d.model),
                Ok(m) => format!("Dictation: reachable, but it does not have the model {} (DICTATION_MODEL). Available: {}", d.model, m.join(", ")),
                Err(e) => format!("Dictation: {e}"),
            }
        } else {
            "Dictation: not set up. Setting: DICTATION_BASE_URL".into()
        });
        Ok(out.join("\n"))
    }

    pub fn devices(&self) -> Result<String> {
        let d = self.store.all_devices()?;
        if d.is_empty() {
            return Ok("No devices yet. create_invitation makes a code for the first one.".into());
        }
        Ok(d.iter()
            .map(|d| format!("{}  {}  added {}  last seen {}{}", &d.id[..d.id.len().min(12)], d.name, utc(d.added), utc(d.seen), if d.waiting { "  (waits for approval on a paired device)" } else { "" }))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    pub fn team_codes(&self) -> Result<String> {
        let l = self.store.team_codes()?;
        if l.is_empty() {
            return Ok("No team codes yet. create_team_code makes one.".into());
        }
        let state = |t: &crate::store::TeamCode| if t.expires < crate::store::now() { "  (expired)" } else if t.used >= t.people { "  (used up)" } else { "" };
        Ok(l.iter().map(|t| format!("{}  {}  used {} of {}  valid until {}{}", t.id, t.label, t.used, t.people, utc(t.expires), state(t))).collect::<Vec<_>>().join("\n"))
    }

    async fn call(&self, name: &str, args: &Value) -> Result<Vec<Value>> {
        let text = |t: String| json!({ "type": "text", "text": t });
        Ok(match name {
            "gateway_status" => vec![text(self.status().await?)],
            "list_devices" => vec![text(self.devices()?)],
            "create_invitation" if self.config.admin_tools => {
                let (t, secs) = invite(&self.store)?;
                let code = t.to_text();
                vec![text(format!("Open Mindpalace on the first device, go to Mehr › Geräte (More › Devices) and scan or paste this code. Valid once, for {} minutes.\n\n{code}", secs / 60)), picture(&code)?]
            }
            "create_team_code" if self.config.admin_tools => {
                let label = args.get("label").and_then(Value::as_str).unwrap_or("");
                let (t, info) = team_code(&self.store, label, number(args, "people", 20)?, number(args, "days", 30)?)?;
                let code = t.to_text();
                vec![
                    text(format!(
                        "Team code \"{}\" for {} people, valid until {}. Everyone opens Mindpalace, goes to Mehr › Geräte (More › Devices) and scans or pastes it. Each person gets a palace of their own. Further devices of the same person are added on their first device, not with this code.\n\nThis code is not shown again. To withdraw it: revoke_team_code {}\n\n{code}",
                        info.label, info.people, utc(info.expires), info.id
                    )),
                    picture(&code)?,
                ]
            }
            "list_team_codes" if self.config.admin_tools => vec![text(self.team_codes()?)],
            "revoke_team_code" if self.config.admin_tools => {
                let id = args.get("code").and_then(Value::as_str).unwrap_or("");
                if !self.store.revoke_team_code(id)? {
                    anyhow::bail!("there is no team code {id}; list_team_codes shows the ids");
                }
                vec![text("Withdrawn. Devices that are paired already stay.".into())]
            }
            "revoke_device" if self.config.admin_tools => {
                let id = args.get("device").and_then(Value::as_str).unwrap_or("");
                match self.store.remove(id.trim())? {
                    Some(d) => vec![text(format!("Removed {}.", d.name))],
                    None => anyhow::bail!("there is no device {id}"),
                }
            }
            _ => anyhow::bail!("unknown tool {name}"),
        })
    }

    /// The answer to one message; None for notifications.
    pub async fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").filter(|i| !i.is_null())?;
        let params = msg.get("params").unwrap_or(&Value::Null);
        let result = match msg.get("method").and_then(Value::as_str) {
            Some("initialize") => {
                let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
                let v = if VERSIONS.contains(&asked) { asked } else { VERSIONS[0] };
                json!({ "protocolVersion": v, "capabilities": { "tools": {} }, "serverInfo": { "name": "mindpalace-gateway", "version": env!("CARGO_PKG_VERSION") } })
            }
            Some("ping") => json!({}),
            Some("tools/list") => self.list(),
            Some("tools/call") => match self.call(params.get("name").and_then(Value::as_str).unwrap_or(""), params.get("arguments").unwrap_or(&Value::Null)).await {
                Ok(c) => json!({ "content": c }),
                Err(e) => json!({ "content": [{ "type": "text", "text": format!("{e:#}") }], "isError": true }),
            },
            // an answer to a question this server never asks
            None => return None,
            Some(m) => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("unknown method {m}") } })),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    /// Serves until the other side closes the input.
    pub async fn run(&self) -> Result<()> {
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        let mut out = tokio::io::stdout();
        while let Some(line) = lines.next_line().await? {
            if line.trim().is_empty() {
                continue;
            }
            let answer = match serde_json::from_str::<Value>(&line) {
                Ok(m) => self.handle(&m).await,
                Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
            };
            if let Some(a) = answer {
                out.write_all(format!("{a}\n").as_bytes()).await?;
                out.flush().await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn speaks_mcp_and_hides_admin_tools() {
        let store = Arc::new(Store::in_memory().unwrap());
        let mut t = Tools { config: Config { admin_tools: true, ..Default::default() }, store, running: State::new(Running::Here) };
        let ask = |m: &str, p: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": m, "params": p });
        assert_eq!(t.handle(&ask("initialize", json!({ "protocolVersion": "2025-06-18" }))).await.unwrap()["result"]["protocolVersion"], "2025-06-18");
        assert!(t.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await.is_none());
        assert_eq!(t.handle(&ask("tools/list", json!({}))).await.unwrap()["result"]["tools"].as_array().unwrap().len(), 7);
        let s = t.handle(&ask("tools/call", json!({ "name": "gateway_status" }))).await.unwrap();
        assert!(s["result"]["content"][0]["text"].as_str().unwrap().contains("AI_BASE_URL"));
        // team codes: numbers may arrive as text
        t.store.set_meta("address", &json!({ "id": mindpalace_link::net::device_id(&[7; 32]), "reach": "Public", "relay": null, "addrs": [] }).to_string()).unwrap();
        let s = t.handle(&ask("tools/call", json!({ "name": "create_team_code", "arguments": { "days": "7", "people": 3, "label": "" } }))).await.unwrap();
        let text = s["result"]["content"][0]["text"].as_str().unwrap();
        assert!(mindpalace_link::Ticket::parse(text).is_some_and(|t| t.key.is_none()), "{text}");
        let l = t.team_codes().unwrap();
        assert!(l.contains("Team  used 0 of 3"), "{l}");
        let s = t.handle(&ask("tools/call", json!({ "name": "create_team_code", "arguments": { "days": "bald" } }))).await.unwrap();
        assert_eq!(s["result"]["isError"], true);
        let id = l.split(' ').next().unwrap();
        assert!(t.handle(&ask("tools/call", json!({ "name": "revoke_team_code", "arguments": { "code": id } }))).await.unwrap()["result"].get("isError").is_none());
        t.config.admin_tools = false;
        assert_eq!(t.handle(&ask("tools/list", json!({}))).await.unwrap()["result"]["tools"].as_array().unwrap().len(), 2);
        assert_eq!(t.handle(&ask("tools/call", json!({ "name": "create_team_code" }))).await.unwrap()["result"]["isError"], true);
        assert_eq!(t.handle(&ask("resources/list", json!({}))).await.unwrap()["error"]["code"], -32601);
        assert!(qr_png(&"A".repeat(400)).unwrap().starts_with(b"\x89PNG"));
    }
}
