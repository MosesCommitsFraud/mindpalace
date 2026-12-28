//! The operator's tools over MCP (stdio, one JSON message per line). No notes and no questions pass through here.

use crate::config::Config;
use crate::server::{invite, utc};
use crate::store::Store;
use anyhow::Result;
use base64::Engine;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub struct Tools {
    pub config: Config,
    pub store: Arc<Store>,
    /// Whether this process is the one that answers the devices.
    pub serving: Arc<AtomicBool>,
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

impl Tools {
    fn list(&self) -> Value {
        let none = json!({ "type": "object", "properties": {}, "additionalProperties": false });
        let mut t = vec![
            json!({ "name": "gateway_status", "description": "Shows whether the Mindpalace gateway is running, whether the AI server can be reached and which setting is missing.",
                "inputSchema": none, "annotations": { "readOnlyHint": true } }),
            json!({ "name": "list_devices", "description": "Lists the devices paired with the gateway.", "inputSchema": none, "annotations": { "readOnlyHint": true } }),
        ];
        if self.config.admin_tools {
            t.push(json!({ "name": "create_invitation", "description": "Creates a code that lets the first device of a person use this gateway. Valid once, for one hour. Only for the operator; whoever has the code gets in.",
                "inputSchema": none, "annotations": { "readOnlyHint": false, "destructiveHint": false } }));
            t.push(json!({ "name": "revoke_device", "description": "Removes a device from the gateway. It keeps the data it already has. Only for the operator.",
                "inputSchema": { "type": "object", "properties": { "device": { "type": "string", "description": "Id from list_devices; the first 6 characters are enough if they are unambiguous" } }, "required": ["device"], "additionalProperties": false },
                "annotations": { "readOnlyHint": false, "destructiveHint": true } }));
        }
        json!({ "tools": t })
    }

    pub async fn status(&self) -> Result<String> {
        let devices = self.store.all_devices()?;
        let mut out = vec![format!("Mindpalace gateway {}", env!("CARGO_PKG_VERSION"))];
        out.push(if self.serving.load(Ordering::Relaxed) { "Running: yes".into() } else { "Running: another process uses the same data folder and answers the devices; this one takes over when it ends".to_string() });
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

    async fn call(&self, name: &str, args: &Value) -> Result<Vec<Value>> {
        let text = |t: String| json!({ "type": "text", "text": t });
        Ok(match name {
            "gateway_status" => vec![text(self.status().await?)],
            "list_devices" => vec![text(self.devices()?)],
            "create_invitation" if self.config.admin_tools => {
                let (t, secs) = invite(&self.store)?;
                let code = t.to_text();
                let png = base64::engine::general_purpose::STANDARD.encode(qr_png(&code)?);
                vec![
                    text(format!("Open Mindpalace on the first device, go to Mehr › Geräte (More › Devices) and scan or paste this code. Valid once, for {} minutes.\n\n{code}", secs / 60)),
                    json!({ "type": "image", "data": png, "mimeType": "image/png" }),
                ]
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
        let mut t = Tools { config: Config { admin_tools: true, ..Default::default() }, store, serving: Arc::new(AtomicBool::new(true)) };
        let ask = |m: &str, p: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": m, "params": p });
        assert_eq!(t.handle(&ask("initialize", json!({ "protocolVersion": "2025-06-18" }))).await.unwrap()["result"]["protocolVersion"], "2025-06-18");
        assert!(t.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await.is_none());
        assert_eq!(t.handle(&ask("tools/list", json!({}))).await.unwrap()["result"]["tools"].as_array().unwrap().len(), 4);
        let s = t.handle(&ask("tools/call", json!({ "name": "gateway_status" }))).await.unwrap();
        assert!(s["result"]["content"][0]["text"].as_str().unwrap().contains("AI_BASE_URL"));
        t.config.admin_tools = false;
        assert_eq!(t.handle(&ask("tools/list", json!({}))).await.unwrap()["result"]["tools"].as_array().unwrap().len(), 2);
        assert_eq!(t.handle(&ask("tools/call", json!({ "name": "create_invitation" }))).await.unwrap()["result"]["isError"], true);
        assert_eq!(t.handle(&ask("resources/list", json!({}))).await.unwrap()["error"]["code"], -32601);
        assert!(qr_png(&"A".repeat(400)).unwrap().starts_with(b"\x89PNG"));
    }
}
