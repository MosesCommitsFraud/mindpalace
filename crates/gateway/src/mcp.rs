//! The operator's tools over MCP (stdio, one JSON message per line). No notes and no questions pass through here.

use crate::admin::{self, Settings};
use crate::config::Config;
use crate::server::{invite, log, team_code, team_code_again, utc};
use crate::store::Store;
use anyhow::{Result, bail};
use base64::Engine;
use mindpalace_link::ai::AiServer;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The administration page (MCP Apps): a platform shows it in a frame of its own and passes its tool calls on.
const PAGE: &str = include_str!("admin.html");
const PAGE_URI: &str = "ui://mindpalace-gateway/admin";
const PAGE_TYPE: &str = "text/html;profile=mcp-app";
/// More rows than anybody looks at; the totals count everything.
const MAX_ROWS: usize = 5000;
/// How long `gateway_status` waits for the AI and the speech model.
const PATIENCE: Duration = Duration::from_secs(6);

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
    fn word(&self) -> &'static str {
        match self.0.load(Ordering::Relaxed) {
            1 => "starting",
            2 => "yes",
            3 => "no",
            _ => "elsewhere",
        }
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

/// Missing stays as it is, null or an empty text goes back to the preset.
fn change<T>(args: &Value, name: &str, field: &mut Option<T>, to: impl Fn(i64) -> Option<T>) -> Result<()> {
    if let Some(v) = args.get(name) {
        *field = if v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) {
            None
        } else {
            Some(to(number(args, name, 0)?).ok_or_else(|| anyhow::anyhow!("{name} must not be negative"))?)
        };
    }
    Ok(())
}

fn text_of<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    args.get(name).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| anyhow::anyhow!("{name} is missing"))
}

/// A list of ids, or one text with commas between them.
fn ids(args: &Value, name: &str) -> Result<Vec<String>> {
    let l: Vec<String> = match args.get(name) {
        Some(Value::Array(l)) => l.iter().filter_map(Value::as_str).map(Into::into).collect(),
        Some(Value::String(s)) => s.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    };
    if l.is_empty() {
        bail!("{name} is missing");
    }
    Ok(l)
}

pub fn until(expires: i64) -> String {
    if expires >= admin::NEVER { "without end".into() } else { format!("until {}", utc(expires)) }
}

fn size(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// What a tool answers: text for people, and the same as data for the page.
struct Answer {
    content: Vec<Value>,
    data: Option<Value>,
}

impl Answer {
    fn text(t: impl Into<String>) -> Self {
        Self { content: vec![json!({ "type": "text", "text": t.into() })], data: None }
    }
    fn code(mut self, code: &str) -> Result<Self> {
        self.content.push(picture(code)?);
        Ok(self)
    }
    fn data(mut self, d: Value) -> Self {
        self.data = Some(d);
        self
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
            t.push(json!({ "name": "create_team_code", "description": "Creates one code for several people. Everyone who enters it in Mindpalace gets a separate, private palace and can use the AI of this gateway. show_team_code shows it again. Only for the operator; whoever has the code gets in.",
                "inputSchema": { "type": "object", "properties": {
                    "days": { "type": "string", "description": "How many days the code is valid, up to 3650; 0 = without end. Default: 365" },
                    "people": { "type": "string", "description": "How many people can use it, 1 to 1000. Default: 20" },
                    "label": { "type": "string", "description": "A name to recognize the code by. Default: Team" } }, "additionalProperties": false },
                "annotations": { "readOnlyHint": false, "destructiveHint": false } }));
            let person = json!({ "type": "string", "description": "Id from storage_overview" });
            let files = json!({ "type": "string", "description": "Ids from list_files, with commas between them" });
            let tool = |name: &str, text: &str, props: Value, required: &[&str], destructive: bool| {
                json!({ "name": name, "description": text, "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
                    "annotations": { "readOnlyHint": false, "destructiveHint": destructive } })
            };
            // the page belongs to this tool; platforms that know MCP Apps open it from here
            t.push(json!({ "name": "storage_overview", "title": "Mindpalace", "description": "Shows how much room each person takes, their devices, the team codes and the settings. Contents and names of files are encrypted and cannot be shown.",
                "inputSchema": none, "annotations": { "readOnlyHint": true }, "_meta": { "ui": { "resourceUri": PAGE_URI } } }));
            t.push(json!({ "name": "list_files", "description": "Lists stored files with size, kind and date, the largest first. Names and contents are encrypted.",
                "inputSchema": { "type": "object", "properties": { "person": { "type": "string", "description": "Id from storage_overview. Empty = everybody" } }, "additionalProperties": false },
                "annotations": { "readOnlyHint": true } }));
            t.push(tool("delete_files", "Deletes files from the gateway. They stay on devices that have them and are not uploaded again. If a phone has freed its own copy, the file is lost for good.", json!({ "person": person, "files": files }), &["person", "files"], true));
            t.push(tool("allow_files", "Lets devices upload files again that were deleted with delete_files.", json!({ "person": person, "files": files }), &["person", "files"], false));
            t.push(tool("set_person", "Notes a name for a person or sets a storage limit of their own.",
                json!({ "person": person, "label": { "type": "string", "description": "How you call this person" }, "limit_mb": { "type": "string", "description": "Storage limit in MB. Empty = the one for everybody" } }), &["person"], false));
            t.push(tool("delete_person", "Deletes everything of a person from the gateway: entries, files and devices. What is on their devices stays there, but they have to pair again.", json!({ "person": person }), &["person"], true));
            t.push(tool("update_team_code", "Changes a team code that is already in use. The code itself stays the same.",
                json!({ "code": { "type": "string", "description": "Id from list_team_codes" }, "label": { "type": "string", "description": "New name" }, "people": { "type": "string", "description": "How many people can use it, 1 to 1000" }, "days": { "type": "string", "description": "Valid for so many days from today, up to 3650; 0 = without end" } }), &["code"], false));
            t.push(tool("update_settings", "Changes the settings of the gateway. They apply at once. An empty value goes back to the preset.",
                json!({ "storage_limit_mb": { "type": "string", "description": "Storage per person in MB" }, "max_devices": { "type": "string", "description": "Devices per person" }, "ai_per_hour": { "type": "string", "description": "Requests to the AI per device and hour" },
                    "team_days": { "type": "string", "description": "Days a new team code is valid, 0 = without end" }, "team_people": { "type": "string", "description": "People a new team code is for" } }), &[], false));
            t.push(tool("compact_storage", "Gives the room of deleted data back to the disk. Devices wait for a moment.", json!({}), &[], false));
            t.push(json!({ "name": "list_team_codes", "description": "Lists the team codes with their id, how often they were used and when they expire. show_team_code shows a code itself.",
                "inputSchema": none, "annotations": { "readOnlyHint": true } }));
            t.push(json!({ "name": "show_team_code", "description": "Shows a team code again, to pass it on to more people. Only for the operator; whoever has the code gets in.",
                "inputSchema": { "type": "object", "properties": { "code": { "type": "string", "description": "Id from list_team_codes" } }, "required": ["code"], "additionalProperties": false },
                "annotations": { "readOnlyHint": true } }));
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
        let (a, d) = (&self.config.ai, &self.config.dictation);
        // Platforms ask one question after the other: a server that is away must not hold up the page.
        let ask = async |s: &AiServer, wanted: bool| match wanted {
            true => tokio::time::timeout(PATIENCE, s.models()).await.unwrap_or_else(|_| Err(format!("no answer within {} seconds", PATIENCE.as_secs()))),
            false => Ok(vec![]),
        };
        let (ai, dictation) = tokio::join!(ask(a, self.config.has_ai()), ask(d, self.config.has_dictation()));
        out.push(if self.config.has_ai() {
            match ai {
                Ok(m) if a.model.is_empty() => format!("AI: reachable, uses {}", m.first().map_or("no model", |m| m)),
                Ok(m) if m.contains(&a.model) => format!("AI: reachable, uses {}", a.model),
                Ok(m) => format!("AI: reachable, but it does not have the model {} (AI_MODEL). Available: {}", a.model, m.join(", ")),
                Err(e) => format!("AI: {e}"),
            }
        } else {
            "AI: not set up, only sync is available. Missing setting: AI_BASE_URL".into()
        });
        out.push(if self.config.has_dictation() {
            match dictation {
                Ok(m) if m.contains(&d.model) => format!("Dictation: reachable, uses {}", d.model),
                Ok(m) if m.is_empty() => "Dictation: reachable, but the server names no model".into(),
                // the first of them that can listen
                Ok(m) => format!("Dictation: reachable, uses {}", m.join(" / ")),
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
        Ok(l.iter().map(|t| format!("{}  {}  used {} of {}  valid {}{}", t.id, t.label, t.used, t.people, until(t.expires), state(t))).collect::<Vec<_>>().join("\n"))
    }

    fn overview(&self) -> Result<Answer> {
        let (people, set, disk, files) = (self.store.people()?, self.store.settings()?, self.store.disk()?, self.store.files_of(None)?);
        let mut kinds: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
        for f in files.iter().filter(|f| f.state != "removed") {
            let k = kinds.entry(f.group).or_default();
            *k = (k.0 + f.size, k.1 + 1);
        }
        let (entries, stored) = (people.iter().map(|p| p.entries).sum::<u64>(), people.iter().map(|p| p.files).sum::<u64>());
        let preset = self.config.storage_limit / (1024 * 1024);
        let mut text = vec![format!("Database: {} ({} free inside). Entries: {}, files: {}", size(disk.size), size(disk.free), size(entries), size(stored))];
        text.extend(people.iter().map(|p| {
            let names = p.devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ");
            let of = p.limit_mb.or(set.storage_limit_mb).unwrap_or(preset);
            format!("{}  {}  devices: {names}  {} of {of} MB, {} files", p.id, p.called(), size(p.entries + p.files), p.file_count)
        }));
        Ok(Answer::text(text.join("\n")).data(json!({
            "version": env!("CARGO_PKG_VERSION"), "running": self.running.word(), "now": crate::store::now(), "disk": disk,
            "entries": entries, "files": stored, "file_count": files.iter().filter(|f| f.state != "removed").count(), "partial_count": files.iter().filter(|f| f.state == "partial").count(),
            "kinds": kinds.iter().map(|(g, (size, count))| json!({ "group": g, "size": size, "count": count })).collect::<Vec<_>>(),
            "people": people, "settings": set,
            "presets": { "storage_limit_mb": preset, "max_devices": admin::MAX_DEVICES, "ai_per_hour": admin::AI_PER_HOUR, "team_days": admin::TEAM_DAYS, "team_people": admin::TEAM_PEOPLE },
            "team_codes": self.store.team_codes()?.iter().map(|t| json!({ "id": t.id, "label": t.label, "people": t.people, "used": t.used, "created": t.created, "kept": t.kept,
                "expires": if t.expires >= admin::NEVER { None } else { Some(t.expires) } })).collect::<Vec<_>>(),
        })))
    }

    async fn call(&self, name: &str, args: &Value) -> Result<Answer> {
        Ok(match name {
            "gateway_status" => {
                let s = self.status().await?;
                let of = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").to_string();
                let d = json!({ "running": self.running.word(), "ai": of("AI: "), "dictation": of("Dictation: "), "ai_plain": self.config.ai.is_plain(), "dictation_plain": self.config.dictation.is_plain() });
                Answer::text(s).data(d)
            }
            "list_devices" => Answer::text(self.devices()?),
            "storage_overview" if self.config.admin_tools => self.overview()?,
            "list_files" if self.config.admin_tools => {
                let person = args.get("person").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty());
                let mut l = self.store.files_of(person)?;
                let total = l.len();
                l.truncate(MAX_ROWS);
                let text = l.iter().map(|f| format!("{}  {}  {}  {}  {}", f.id, if f.kind.is_empty() { "?" } else { &f.kind }, size(f.size), utc(f.added), f.state)).collect::<Vec<_>>().join("\n");
                Answer::text(if l.is_empty() { "No files.".into() } else { text }).data(json!({ "files": l, "total": total }))
            }
            "delete_files" if self.config.admin_tools => {
                let l = ids(args, "files")?;
                let freed = self.store.delete_files(text_of(args, "person")?, &l)?;
                log(format_args!("operator deleted {} files, {}", l.len(), size(freed)));
                Answer::text(format!("Deleted. {} are free again.", size(freed)))
            }
            "allow_files" if self.config.admin_tools => {
                self.store.allow_files(text_of(args, "person")?, &ids(args, "files")?)?;
                Answer::text("Devices that still have these files upload them at the next exchange.")
            }
            "set_person" if self.config.admin_tools => {
                let mut limit = None;
                change(args, "limit_mb", &mut limit, |n| u64::try_from(n).ok())?;
                self.store.set_person(text_of(args, "person")?, args.get("label").and_then(Value::as_str), args.get("limit_mb").map(|_| limit))?;
                Answer::text("Saved.")
            }
            "delete_person" if self.config.admin_tools => {
                self.store.delete_person(text_of(args, "person")?)?;
                log(format_args!("operator deleted a person"));
                Answer::text("Deleted. The devices keep what they have.")
            }
            "update_team_code" if self.config.admin_tools => {
                let (mut people, mut days) = (None, None);
                change(args, "people", &mut people, Some)?;
                change(args, "days", &mut days, Some)?;
                self.store.set_team_code(text_of(args, "code")?, args.get("label").and_then(Value::as_str), people, days)?;
                Answer::text("Saved.")
            }
            "update_settings" if self.config.admin_tools => {
                let mut s: Settings = self.store.settings()?;
                change(args, "storage_limit_mb", &mut s.storage_limit_mb, |n| u64::try_from(n).ok())?;
                change(args, "max_devices", &mut s.max_devices, Some)?;
                change(args, "ai_per_hour", &mut s.ai_per_hour, |n| usize::try_from(n).ok())?;
                change(args, "team_days", &mut s.team_days, Some)?;
                change(args, "team_people", &mut s.team_people, Some)?;
                self.store.set_settings(&s)?;
                Answer::text("Saved.")
            }
            "compact_storage" if self.config.admin_tools => {
                let d = self.store.compact()?;
                Answer::text(format!("The database now takes {}.", size(d.size)))
            }
            "create_invitation" if self.config.admin_tools => {
                let (t, secs) = invite(&self.store)?;
                let code = t.to_text();
                Answer::text(format!("Open Mindpalace on the first device, go to Mehr › Geräte (More › Devices) and scan or paste this code. Valid once, for {} minutes.\n\n{code}", secs / 60))
                    .code(&code)?
                    .data(json!({ "code": code, "minutes": secs / 60 }))
            }
            "create_team_code" if self.config.admin_tools => {
                let set = self.store.settings()?;
                let label = args.get("label").and_then(Value::as_str).unwrap_or("");
                let (t, info) = team_code(&self.store, label, number(args, "people", set.team_people.unwrap_or(admin::TEAM_PEOPLE))?, number(args, "days", set.team_days.unwrap_or(admin::TEAM_DAYS))?)?;
                let code = t.to_text();
                Answer::text(format!(
                        "Team code \"{}\" for {} people, valid {}. Everyone opens Mindpalace, goes to Mehr › Geräte (More › Devices) and scans or pastes it. Each person gets a palace of their own. Further devices of the same person are added on their first device, not with this code.\n\nTo show it again: show_team_code {}. To withdraw it: revoke_team_code {}\n\n{code}",
                        info.label, info.people, until(info.expires), info.id, info.id
                    ))
                    .code(&code)?
                    .data(json!({ "code": code, "id": info.id }))
            }
            "show_team_code" if self.config.admin_tools => {
                let (t, info) = team_code_again(&self.store, text_of(args, "code")?)?;
                let code = t.to_text();
                Answer::text(format!("Team code \"{}\", used {} of {}, valid {}.\n\n{code}", info.label, info.used, info.people, until(info.expires))).code(&code)?.data(json!({ "code": code, "id": info.id }))
            }
            "list_team_codes" if self.config.admin_tools => Answer::text(self.team_codes()?),
            "revoke_team_code" if self.config.admin_tools => {
                let id = args.get("code").and_then(Value::as_str).unwrap_or("");
                if !self.store.revoke_team_code(id)? {
                    anyhow::bail!("there is no team code {id}; list_team_codes shows the ids");
                }
                Answer::text("Withdrawn. Devices that are paired already stay.")
            }
            "revoke_device" if self.config.admin_tools => {
                let id = args.get("device").and_then(Value::as_str).unwrap_or("");
                match self.store.remove(id.trim())? {
                    Some(d) => {
                        log(format_args!("operator removed the device {}", &d.id[..d.id.len().min(10)]));
                        Answer::text(format!("Removed {}.", d.name))
                    }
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
                json!({ "protocolVersion": v, "capabilities": { "tools": {}, "resources": {} }, "serverInfo": { "name": "mindpalace-gateway", "version": env!("CARGO_PKG_VERSION") } })
            }
            Some("ping") => json!({}),
            Some("tools/list") => self.list(),
            Some("tools/call") => match self.call(params.get("name").and_then(Value::as_str).unwrap_or(""), params.get("arguments").unwrap_or(&Value::Null)).await {
                Ok(a) => match a.data {
                    Some(d) => json!({ "content": a.content, "structuredContent": d }),
                    None => json!({ "content": a.content }),
                },
                Err(e) => json!({ "content": [{ "type": "text", "text": format!("{e:#}") }], "isError": true }),
            },
            Some("resources/list") => json!({ "resources": if self.config.admin_tools { vec![json!({ "uri": PAGE_URI, "name": "Mindpalace", "mimeType": PAGE_TYPE })] } else { vec![] } }),
            Some("resources/read") if self.config.admin_tools && params.get("uri").and_then(Value::as_str) == Some(PAGE_URI) => {
                json!({ "contents": [{ "uri": PAGE_URI, "mimeType": PAGE_TYPE, "text": PAGE, "_meta": { "ui": { "prefersBorder": false } } }] })
            }
            Some("resources/read") => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32002, "message": "Resource not found" } })),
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

    /// Every step the page takes, with the arguments as it sends them.
    #[tokio::test]
    async fn the_page_can_manage_everything() {
        const P: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAA";
        let store = Arc::new(Store::in_memory().unwrap());
        store.set_meta("address", &json!({ "id": mindpalace_link::net::device_id(&[7; 32]), "reach": "Public", "relay": null, "addrs": [] }).to_string()).unwrap();
        let (c, _) = store.team_code("Team", 5, 0).unwrap();
        store.redeem("a", &c, P, "iPhone A").unwrap();
        store.put_part("a", "f1", 0, 1, b"abc", Some("pdf"), 99).unwrap();
        store.put_part("a", "f2", 0, 1, b"abcd", None, 99).unwrap();
        let t = Tools { config: Config { admin_tools: true, storage_limit: 2048 * 1024 * 1024, ..Default::default() }, store, running: State::new(Running::Here) };
        let ask = |m: &str, p: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": m, "params": p });
        let tools = t.list();
        let page = tools["tools"].as_array().unwrap().iter().find_map(|t| t["_meta"]["ui"]["resourceUri"].as_str()).unwrap().to_string();
        let r = t.handle(&ask("resources/read", json!({ "uri": page }))).await.unwrap();
        assert_eq!(r["result"]["contents"][0]["mimeType"], PAGE_TYPE);
        let html = r["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(html.starts_with("<!DOCTYPE html>") && !html.contains("http://") && !html.contains("https://"), "the page loads nothing");
        // the page calls no tool that does not exist
        for name in html.split("call('").skip(1).map(|s| s.split('\'').next().unwrap()) {
            assert!(tools["tools"].as_array().unwrap().iter().any(|t| t["name"] == name), "{name}");
        }

        let call = async |name: &str, args: Value| {
            let r = t.handle(&ask("tools/call", json!({ "name": name, "arguments": args }))).await.unwrap()["result"].clone();
            assert!(r.get("isError").is_none(), "{name}: {r}");
            r["structuredContent"].clone()
        };
        let o = call("storage_overview", json!({})).await;
        assert_eq!((o["files"].as_u64(), o["file_count"].as_u64(), o["presets"]["storage_limit_mb"].as_u64()), (Some(7), Some(2), Some(2048)));
        assert_eq!(o["kinds"], json!([{ "group": "", "size": 4, "count": 1 }, { "group": "document", "size": 3, "count": 1 }]));
        assert_eq!((o["people"][0]["via"].as_str(), &o["team_codes"][0]["expires"]), (Some("Team"), &Value::Null));
        call("delete_files", json!({ "person": P, "files": ["f1"] })).await;
        let f = call("list_files", json!({ "person": "" })).await;
        assert_eq!((f["total"].as_u64(), f["files"][1]["state"].as_str()), (Some(2), Some("removed")));
        call("allow_files", json!({ "person": P, "files": ["f1"] })).await;
        call("set_person", json!({ "person": P, "label": "Anna", "limit_mb": 10 })).await;
        call("set_person", json!({ "person": P, "limit_mb": null })).await;
        call("update_settings", json!({ "storage_limit_mb": "500", "team_days": 0 })).await;
        call("update_settings", json!({ "max_devices": 3, "team_days": null })).await;
        let o = call("storage_overview", json!({})).await;
        assert_eq!((o["people"][0]["label"].as_str(), &o["people"][0]["limit_mb"]), (Some("Anna"), &Value::Null));
        assert_eq!(o["settings"], json!({ "storage_limit_mb": 500, "max_devices": 3, "ai_per_hour": null, "team_days": null, "team_people": null }));
        let c = call("create_team_code", json!({ "label": "Neu", "people": 3, "days": 0 })).await;
        assert!(mindpalace_link::Ticket::parse(c["code"].as_str().unwrap()).is_some());
        call("update_team_code", json!({ "code": c["id"], "days": 30 })).await;
        assert_eq!(call("show_team_code", json!({ "code": c["id"] })).await, c);
        assert_eq!(call("storage_overview", json!({})).await["team_codes"][1]["kept"], true);
        assert!(call("create_invitation", json!({})).await["code"].is_string());
        call("compact_storage", json!({})).await;
        call("delete_person", json!({ "person": P })).await;
        assert_eq!(call("storage_overview", json!({})).await["people"], json!([]));
        let r = t.handle(&ask("tools/call", json!({ "name": "delete_files", "arguments": { "person": P } }))).await.unwrap();
        assert_eq!(r["result"]["isError"], true);
    }

    #[tokio::test]
    async fn speaks_mcp_and_hides_admin_tools() {
        let store = Arc::new(Store::in_memory().unwrap());
        let mut t = Tools { config: Config { admin_tools: true, ..Default::default() }, store, running: State::new(Running::Here) };
        let ask = |m: &str, p: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": m, "params": p });
        assert_eq!(t.handle(&ask("initialize", json!({ "protocolVersion": "2025-06-18" }))).await.unwrap()["result"]["protocolVersion"], "2025-06-18");
        assert!(t.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await.is_none());
        assert_eq!(t.handle(&ask("tools/list", json!({}))).await.unwrap()["result"]["tools"].as_array().unwrap().len(), 17);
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
        // without the operator's tools there is no page either
        assert_eq!(t.handle(&ask("resources/list", json!({}))).await.unwrap()["result"]["resources"], json!([]));
        assert_eq!(t.handle(&ask("resources/read", json!({ "uri": PAGE_URI }))).await.unwrap()["error"]["code"], -32002);
        assert_eq!(t.handle(&ask("prompts/list", json!({}))).await.unwrap()["error"]["code"], -32601);
        assert!(qr_png(&"A".repeat(400)).unwrap().starts_with(b"\x89PNG"));
    }
}
