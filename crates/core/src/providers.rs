//! AI providers backed by CLIs (Claude Code, Codex): finding the binary and running a structured request.
//! Port of electron/providers.ts + electron/ai.ts. Not yet ported: managed installs (Mindpalace's own tools
//! folder), Codex, the local OpenAI-compatible server, fallback provider, usage limits.

use crate::proc::{self, RunOptions, RunResult};
use crate::settings::Settings;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const AI_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Formulate,
    Steps,
    Summarize,
    Structure,
    Chat,
    Merge,
}

impl Task {
    /// The name the gateway knows the task by.
    pub fn name(self) -> &'static str {
        match self {
            Task::Formulate => "formulate",
            Task::Steps => "steps",
            Task::Summarize => "summary",
            Task::Structure => "structure",
            Task::Chat => "chat",
            Task::Merge => "merge",
        }
    }

    /// Interactive tasks use the "quick" model.
    fn quick(self) -> bool {
        matches!(self, Task::Formulate | Task::Steps | Task::Chat | Task::Merge)
    }
}

#[derive(Debug, Clone)]
pub struct AiOk {
    pub data: Value,
    pub model: Option<String>,
    pub duration: Duration,
}

fn rank(p: &std::path::Path) -> u8 {
    match p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("exe") => 0,
        Some("cmd") | Some("bat") => 1,
        _ if cfg!(windows) => 9, // extension-less files are not runnable on Windows
        _ => 0,
    }
}

fn well_known(id: &str) -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    let appdata = dirs::config_dir().unwrap_or_else(|| home.join("AppData").join("Roaming"));
    match id {
        "claude" => vec![home.join(".local").join("bin").join("claude.exe"), appdata.join("npm").join("claude.cmd")],
        _ => {
            let mut v = vec![];
            let dir = home.join(".devbench").join("tools").join("codex");
            if let Ok(t) = std::fs::read_to_string(dir.join("active.json"))
                && let Ok(j) = serde_json::from_str::<Value>(&t)
                && let Some(ver) = j.get("version").and_then(Value::as_str)
            {
                v.push(dir.join(ver).join("bin").join("codex.exe"));
            }
            v.push(appdata.join("npm").join("codex.cmd"));
            v
        }
    }
}

pub fn resolve_binary(settings: &Settings, id: &str) -> Option<PathBuf> {
    let custom = settings.provider(id).binary_path.trim().to_string();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        return p.exists().then_some(p);
    }
    let mut found: Vec<PathBuf> = proc::which_all(id).into_iter().filter(|p| rank(p) < 9).collect();
    found.sort_by_key(|p| rank(p));
    found.into_iter().next().or_else(|| well_known(id).into_iter().find(|p| p.exists()))
}

/// Environment for a CLI: drop markers of a surrounding Claude Code session so the child doesn't think it is nested.
fn cli_env() -> Vec<(String, String)> {
    std::env::vars().filter(|(k, _)| !matches!(k.as_str(), "ELECTRON_RUN_AS_NODE" | "CLAUDECODE" | "CLAUDE_CODE_ENTRYPOINT")).collect()
}

// Shared with Electron. Unsupported restrictions must fail the invocation, never retry with fewer flags.
#[derive(serde::Deserialize)]
pub(crate) struct CliPolicy {
    pub claude: Vec<String>,
    pub codex: Vec<String>,
}

pub(crate) fn cli_policy() -> CliPolicy {
    serde_json::from_str(include_str!("cli_policy.json")).expect("invalid bundled CLI policy")
}

pub(crate) fn work_dir() -> Result<tempfile::TempDir, String> {
    tempfile::Builder::new().prefix("mindpalace-ai-").tempdir().map_err(|e| e.to_string())
}

pub fn claude_args(schema: &str, model: &str, effort: &str) -> Vec<String> {
    claude_args_with(schema, model, effort, "")
}

/// `claude_args` plus a --settings JSON (Ultracode, as DevBench passes it).
pub fn claude_args_with(schema: &str, model: &str, effort: &str, settings_json: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-p", "--output-format", "json", "--json-schema", schema]
        .into_iter()
        .map(String::from)
        .collect();
    a.extend(cli_policy().claude);
    if !model.is_empty() {
        a.extend(["--model".into(), model.into()]);
    }
    if !effort.is_empty() {
        a.extend(["--effort".into(), effort.chars().filter(|c| c.is_ascii_alphabetic() || *c == '_' || *c == '-').collect()]);
    }
    if !settings_json.is_empty() {
        a.extend(["--settings".into(), settings_json.into()]);
    }
    a
}

fn tail(s: &str) -> String {
    let lines: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(4)..].join("\n").chars().take(600).collect()
}

fn failure(label: &str, r: &RunResult) -> String {
    if r.timed_out {
        return trf!("{label} hat nicht innerhalb von {} Sekunden geantwortet.", "{label} did not respond within {} seconds.", AI_TIMEOUT.as_secs());
    }
    if let Some(e) = &r.error {
        return trf!("{label} konnte nicht gestartet werden: {e}", "{label} could not be started: {e}");
    }
    let detail = if tail(&r.stderr).is_empty() { tail(&r.stdout) } else { tail(&r.stderr) };
    let lower = detail.to_lowercase();
    if ["not logged in", "login", "unauthorized", "401", "invalid api key", "authentication"].iter().any(|k| lower.contains(k)) {
        return trf!("{label} ist nicht angemeldet. Bitte in den Einstellungen anmelden.\n{detail}", "{label} is not signed in. Please sign in under Settings.\n{detail}");
    }
    let code = r.code.map(|c| c.to_string()).unwrap_or_else(|| "?".into());
    if detail.is_empty() { trf!("{label} ist fehlgeschlagen (Exit-Code {code}).", "{label} failed (exit code {code}).") } else { trf!("{label} ist fehlgeschlagen (Exit-Code {code}): {detail}", "{label} failed (exit code {code}): {detail}") }
}

/// Parses `claude -p --output-format json`: the envelope's structured_output (or JSON in `result`).
pub fn parse_claude_output(stdout: &str) -> Result<(Value, Option<String>), String> {
    let envelope = serde_json::from_str::<Value>(stdout.trim()).ok().filter(Value::is_object).or_else(|| {
        stdout.lines().rev().find_map(|l| serde_json::from_str::<Value>(l).ok().filter(|v| v.get("type").and_then(Value::as_str) == Some("result")))
    });
    let Some(env) = envelope else { return Err(tr!("Claude Code lieferte keine auswertbare Antwort.", "Claude Code did not return a usable response.").into()) };
    let model = env.get("modelUsage").and_then(Value::as_object).and_then(|m| m.keys().next().cloned());
    let is_error = env.get("is_error").and_then(Value::as_bool) == Some(true)
        || env.get("subtype").and_then(Value::as_str).is_some_and(|s| s.starts_with("error"));
    if is_error {
        let msg = env.get("result").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| {
            env.get("subtype").and_then(Value::as_str).unwrap_or(tr!("Fehler", "Error")).to_string()
        });
        return Err(format!("Claude Code: {msg}"));
    }
    if let Some(v) = env.get("structured_output").filter(|v| !v.is_null()) {
        return Ok((v.clone(), model));
    }
    if let Some(text) = env.get("result").and_then(Value::as_str) {
        // fenced or bare JSON in the text answer
        let t = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
        if let (Some(a), Some(b)) = (t.find('{'), t.rfind('}'))
            && let Ok(v) = serde_json::from_str::<Value>(&t[a..=b])
        {
            return Ok((v, model));
        }
    }
    Err(tr!("Claude Code lieferte keine auswertbare Antwort.", "Claude Code did not return a usable response.").into())
}

pub fn run_claude(settings: &Settings, task: Task, prompt: &str, schema: &Value) -> Result<AiOk, String> {
    run_claude_pick(settings, task, prompt, schema, None)
}

/// `run_claude` with the chat's model and level (ai.ts runClaude with modelOverride + claudeInvocation).
pub fn run_claude_pick(settings: &Settings, task: Task, prompt: &str, schema: &Value, pick: Option<&crate::model_catalog::Pick>) -> Result<AiOk, String> {
    let bin = resolve_binary(settings, "claude").ok_or(tr!("Claude Code wurde nicht gefunden.", "Claude Code was not found."))?;
    let p = settings.provider("claude");
    let (model, effort) = if task.quick() { (p.model_quick, p.effort_quick) } else { (p.model_default, p.effort_default) };
    let pick = pick.cloned().unwrap_or_default();
    let model = if pick.model.is_empty() { model } else { crate::model_catalog::clean_model(&pick.model) };
    let inv = crate::model_catalog::claude_invocation(&pick.effort, &model, &effort);
    let model = inv.model.clone();
    let input = format!("{}{prompt}", inv.prompt_prefix);
    let cwd = work_dir()?;
    let started = Instant::now();
    let r = proc::run(
        &bin,
        &claude_args_with(&schema.to_string(), &inv.model, &inv.effort, &inv.settings),
        RunOptions { input: Some(&input), cwd: Some(cwd.path()), env: cli_env(), timeout: AI_TIMEOUT },
    );
    let duration = started.elapsed();
    if r.timed_out || r.error.is_some() {
        return Err(failure("Claude Code", &r));
    }
    match parse_claude_output(&r.stdout) {
        Ok((data, used)) => Ok(AiOk { data, model: used.or((!model.is_empty()).then_some(model)), duration }),
        Err(e) if !r.stdout.trim().is_empty() && !e.starts_with(tr!("Claude Code lieferte keine", "Claude Code did not return a usable")) => Err(e),
        Err(_) => Err(failure("Claude Code", &r)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_restrictions_are_mandatory() {
        let claude = claude_args("{}", "opus", "high");
        let codex = cli_policy().codex;
        for flag in ["--safe-mode", "--restricted", "--disable-slash-commands", "--strict-mcp-config"] {
            assert!(claude.iter().any(|a| a == flag));
        }
        assert!(claude.windows(2).any(|w| w == ["--tools", ""]));
        assert!(claude.windows(2).any(|w| w == ["--permission-mode", "dontAsk"]));
        for flag in ["--ignore-user-config", "--ignore-rules", "--no-subagents", "--strict-config"] {
            assert!(codex.iter().any(|a| a == flag));
        }
        for feature in ["shell_tool", "unified_exec", "apps", "plugins", "hooks", "browser_use", "computer_use", "view_image", "image_generation", "multi_agent", "multi_agent_v2"] {
            assert!(codex.windows(2).any(|w| w == ["--disable", feature]), "{feature}");
        }
        for setting in ["approval_policy=never", "web_search=disabled", "mcp_servers={}", "project_doc_max_bytes=0"] {
            assert!(codex.windows(2).any(|w| w == ["-c", setting]));
        }
        assert!(codex.windows(2).any(|w| w == ["--sandbox", "read-only"]));
    }

    #[test]
    fn parses_structured_output() {
        let (v, m) = parse_claude_output(r#"{"type":"result","is_error":false,"structured_output":{"entries":[]},"modelUsage":{"claude-haiku-4-5":{}}}"#).unwrap();
        assert_eq!(v["entries"], serde_json::json!([]));
        assert_eq!(m.as_deref(), Some("claude-haiku-4-5"));
        assert!(parse_claude_output(r#"{"type":"result","is_error":true,"result":"kaputt"}"#).unwrap_err().contains("kaputt"));
    }
}
