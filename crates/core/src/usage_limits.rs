//! Subscription usage limits (Settings › Nutzung › Limits), ported from electron/usage.ts and the
//! response mappers in electron/helpers.ts (`mapClaudeUsage`, `mapCodexUsage`, `codexWindowLabel`).
//! Same endpoints as DevBench; tokens are only sent to the provider, never logged. The local model
//! has no subscription limits and is never listed.
//!
//! The second half holds the pure presentation logic of the renderer
//! (src/renderer/components/usage/usageLimitMath.ts, usageLocale.ts and UsageLimits.tsx) so a native
//! UI renders the identical German text.

use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, Datelike, Local, NaiveDateTime, SecondsFormat, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::{self, HttpError};
use crate::provider_status::{
    claude_plan_label, codex_plan_label, now_ms, probe_version, read_claude_credentials, read_codex_auth, resolve_binary_full,
    ClaudeCredentials, CodexAuth,
};
use crate::settings::Settings;

pub const CLAUDE_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
pub const CODEX_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
/// fetchWithTimeout(…, 10_000) in usage.ts.
pub const USAGE_TIMEOUT: Duration = Duration::from_secs(10);
/// User-Agent version when `claude --version` cannot be probed.
pub const FALLBACK_CLAUDE_VERSION: &str = "2.1.332";

/* ------------------------------------------------------------------ */
/* Types (src/shared/api.ts)                                           */
/* ------------------------------------------------------------------ */

/// One limit window: "Session (5 Std.)", "Woche", "Woche · Opus" …
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub label: String,
    /// 0..100, one decimal.
    pub used_percent: f64,
    /// ISO timestamp (`toISOString` format, e.g. "2026-12-08T14:30:00.000Z"), serialized as null when unknown.
    pub resets_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UsageReason {
    Unauthenticated,
    Unsupported,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsage {
    /// "claude" | "codex".
    pub id: String,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    pub windows: Vec<UsageWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<UsageReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub checked_at: i64,
}

impl ProviderUsage {
    fn ok(id: &str, windows: Vec<UsageWindow>, plan: Option<String>) -> Self {
        ProviderUsage { id: id.into(), available: true, plan, windows, reason: None, message: None, checked_at: now_ms() }
    }

    fn unavailable(id: &str, reason: UsageReason, message: &str, plan: Option<String>) -> Self {
        ProviderUsage { id: id.into(), available: false, plan, windows: Vec::new(), reason: Some(reason), message: Some(message.into()), checked_at: now_ms() }
    }

    /// `failed()` of usage.ts.
    fn failed(id: &str, message: &str, plan: Option<String>) -> Self {
        Self::unavailable(id, UsageReason::Failed, message, plan)
    }
}

/* ------------------------------------------------------------------ */
/* Messages                                                            */
/* ------------------------------------------------------------------ */

pub fn msg_claude_api_key() -> &'static str {
    tr!("Mit API-Key gibt es keine Abo-Limits.", "There are no plan limits with an API key.")
}
pub fn msg_claude_not_logged_in() -> &'static str {
    tr!("Nicht bei Claude angemeldet.", "Not signed in to Claude.")
}
pub fn msg_claude_token_expired() -> &'static str {
    tr!("Token abgelaufen – Claude Code einmal starten", "Token expired, start Claude Code once")
}
pub fn msg_codex_api_key() -> &'static str {
    tr!("Nutzungslimits gibt es nur bei Anmeldung mit ChatGPT.", "Usage limits are only available when signed in with ChatGPT.")
}
pub fn msg_codex_not_logged_in() -> &'static str {
    tr!("Nicht bei Codex angemeldet.", "Not signed in to Codex.")
}
pub fn msg_codex_expired() -> &'static str {
    tr!("Anmeldung abgelaufen – bitte Codex neu anmelden.", "Sign-in expired, please sign in to Codex again.")
}

/// `httpError` of usage.ts.
pub fn http_error_text(status: u16) -> String {
    match status {
        401 | 403 => trf!("Anmeldung abgelehnt (HTTP {status}).", "Sign-in rejected (HTTP {status})."),
        429 => tr!("Zu viele Anfragen – später erneut versuchen.", "Too many requests, try again later.").into(),
        _ => trf!("Abruf fehlgeschlagen (HTTP {status}).", "Could not load the limits (HTTP {status})."),
    }
}

/// `errorText` of usage.ts: timeouts get their own text, everything else (transport, bad JSON) is generic.
pub fn error_text(e: Option<&HttpError>) -> &'static str {
    match e {
        Some(HttpError::Timeout) => tr!("Zeitüberschreitung beim Abruf.", "Loading the limits timed out."),
        _ => tr!("Abruf fehlgeschlagen.", "Could not load the limits."),
    }
}

/* ------------------------------------------------------------------ */
/* Response mapping (helpers.ts)                                       */
/* ------------------------------------------------------------------ */

/// JS `Math.round` (halves toward +∞).
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|n| n.is_finite())
}

/// `clampPercent`: 0..100 with one decimal; non-numbers become 0.
pub fn clamp_percent(v: Option<&Value>) -> f64 {
    let n = finite(v).unwrap_or(0.0);
    (js_round(n * 10.0) / 10.0).clamp(0.0, 100.0)
}

fn iso_from_ms(ms: f64) -> Option<String> {
    let dt = DateTime::<Utc>::from_timestamp_millis(ms as i64)?;
    Some(dt.to_rfc3339_opts(SecondsFormat::Millis, true))
}

/// Parses an ISO-ish timestamp like `Date.parse` (RFC 3339; without offset = local time). Returns epoch ms.
pub fn parse_timestamp_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp_millis());
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(s, fmt) {
            return Local.from_local_datetime(&n).earliest().map(|d| d.timestamp_millis());
        }
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        // Date-only forms are UTC in JS.
        return Some(d.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis());
    }
    None
}

/// `toIso`: numbers are epoch seconds (< 1e12) or ms, strings are parsed; result is `toISOString()`.
pub fn to_iso(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Number(_) => {
            let n = finite(v)?;
            iso_from_ms(if n < 1e12 { n * 1000.0 } else { n })
        }
        Value::String(s) if !s.trim().is_empty() => iso_from_ms(parse_timestamp_ms(s)? as f64),
        _ => None,
    }
}

/// Maps the JSON of https://api.anthropic.com/api/oauth/usage to windows (`mapClaudeUsage`).
pub fn map_claude_usage(json: &Value) -> Vec<UsageWindow> {
    let Some(j) = json.as_object() else { return Vec::new() };
    let mut windows = Vec::new();
    let add = |windows: &mut Vec<UsageWindow>, label: String, w: Option<&Value>, minutes: i64| {
        let Some(w) = w.and_then(Value::as_object) else { return };
        if !w.get("utilization").is_some_and(Value::is_number) {
            return;
        }
        windows.push(UsageWindow { label, used_percent: clamp_percent(w.get("utilization")), resets_at: to_iso(w.get("resets_at")), window_minutes: Some(minutes) });
    };
    add(&mut windows, tr!("Session (5 Std.)", "Session (5 h)").into(), j.get("five_hour"), 300);
    add(&mut windows, tr!("Woche", "Week").into(), j.get("seven_day"), 10080);
    let mut scoped: Vec<String> = Vec::new();
    if let Some(limits) = j.get("limits").and_then(Value::as_array) {
        for l in limits.iter().filter_map(Value::as_object) {
            if l.get("kind").and_then(Value::as_str) != Some("weekly_scoped") || !l.get("percent").is_some_and(Value::is_number) {
                continue;
            }
            let model = l
                .get("scope")
                .and_then(Value::as_object)
                .and_then(|s| s.get("model"))
                .and_then(Value::as_object)
                .and_then(|m| m.get("display_name"))
                .and_then(Value::as_str);
            let Some(model) = model else { continue };
            scoped.push(model.to_lowercase());
            windows.push(UsageWindow {
                label: trf!("Woche · {model}", "Week · {model}"),
                used_percent: clamp_percent(l.get("percent")),
                resets_at: to_iso(l.get("resets_at")),
                window_minutes: Some(10080),
            });
        }
    }
    for (key, name) in [("seven_day_opus", "Opus"), ("seven_day_sonnet", "Sonnet")] {
        if !scoped.contains(&name.to_lowercase()) {
            add(&mut windows, trf!("Woche · {name}", "Week · {name}"), j.get(key), 10080);
        }
    }
    windows
}

/// `codexWindowLabel`: label for a Codex window of `seconds` length.
pub fn codex_window_label(seconds: Option<f64>) -> String {
    let Some(s) = seconds.filter(|s| *s != 0.0 && s.is_finite()) else { return "Limit".into() };
    if s <= 5.0 * 3600.0 {
        return tr!("Session (5 Std.)", "Session (5 h)").into();
    }
    if (s - 7.0 * 86400.0).abs() <= 12.0 * 3600.0 {
        return tr!("Woche", "Week").into();
    }
    trf!("{} Std.", "{} h", js_round(s / 3600.0) as i64)
}

/// Maps the JSON of https://chatgpt.com/backend-api/wham/usage to windows + plan type (`mapCodexUsage`).
pub fn map_codex_usage(json: &Value) -> (Vec<UsageWindow>, Option<String>) {
    let Some(j) = json.as_object() else { return (Vec::new(), None) };
    let rl = j.get("rate_limit").and_then(Value::as_object);
    let mut windows = Vec::new();
    for key in ["primary_window", "secondary_window"] {
        let Some(w) = rl.and_then(|r| r.get(key)).and_then(Value::as_object) else { continue };
        if !w.get("used_percent").is_some_and(Value::is_number) {
            continue;
        }
        let secs = w.get("limit_window_seconds").and_then(Value::as_f64);
        windows.push(UsageWindow {
            label: codex_window_label(secs),
            used_percent: clamp_percent(w.get("used_percent")),
            resets_at: to_iso(w.get("reset_at")),
            window_minutes: secs.filter(|s| *s != 0.0 && !s.is_nan()).map(|s| js_round(s / 60.0) as i64),
        });
    }
    (windows, j.get("plan_type").and_then(Value::as_str).map(String::from))
}

/* ------------------------------------------------------------------ */
/* Fetching                                                            */
/* ------------------------------------------------------------------ */

static CLAUDE_UA_VERSION: Mutex<Option<String>> = Mutex::new(None);

/// Version for the `claude-code/<v>` User-Agent: probed once via `claude --version` and cached for the
/// process lifetime (only on success), else the fallback.
fn claude_user_agent_version(settings: &Settings) -> String {
    if let Some(v) = CLAUDE_UA_VERSION.lock().ok().and_then(|g| g.clone()) {
        return v;
    }
    let probed = resolve_binary_full(settings, "claude").and_then(|bin| probe_version("claude", &bin.path, settings.codex_home()));
    match probed {
        Some(v) => {
            if let Ok(mut g) = CLAUDE_UA_VERSION.lock() {
                *g = Some(v.clone());
            }
            v
        }
        None => FALLBACK_CLAUDE_VERSION.into(),
    }
}

fn env_set(k: &str) -> bool {
    std::env::var_os(k).is_some_and(|v| !v.is_empty())
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|t| !t.is_empty())
}

/// Result of the pre-flight check on local credentials: either a final answer or the token to send.
enum Preflight<'a> {
    Done(ProviderUsage),
    Fetch(&'a str),
}

/// Decides from Claude's credentials whether to call the API (pure part of `claudeUsage`).
fn claude_preflight(creds: Option<&ClaudeCredentials>, now: i64, api_key_env: bool) -> Preflight<'_> {
    let plan = claude_plan_label(creds.and_then(|c| c.subscription_type.as_deref()));
    let Some((c, token)) = creds.and_then(|c| non_empty(&c.access_token).map(|t| (c, t))) else {
        return Preflight::Done(if api_key_env {
            ProviderUsage::unavailable("claude", UsageReason::Unsupported, msg_claude_api_key(), None)
        } else {
            ProviderUsage::unavailable("claude", UsageReason::Unauthenticated, msg_claude_not_logged_in(), None)
        });
    };
    if c.expires_at.is_some_and(|e| e != 0.0 && e < now as f64) {
        return Preflight::Done(ProviderUsage::unavailable("claude", UsageReason::Unauthenticated, msg_claude_token_expired(), plan));
    }
    Preflight::Fetch(token)
}

/// Turns the HTTP answer of the Claude usage endpoint into a [`ProviderUsage`].
pub fn claude_usage_from_response(result: Result<http::Response, HttpError>, plan: Option<String>) -> ProviderUsage {
    match result {
        Err(e) => ProviderUsage::failed("claude", error_text(Some(&e)), plan),
        Ok(res) if res.status == 401 => ProviderUsage::unavailable("claude", UsageReason::Unauthenticated, msg_claude_token_expired(), plan),
        Ok(res) if !res.ok() => ProviderUsage::failed("claude", &http_error_text(res.status), plan),
        Ok(res) => match res.json() {
            Some(j) => ProviderUsage::ok("claude", map_claude_usage(&j), plan),
            None => ProviderUsage::failed("claude", error_text(None), plan),
        },
    }
}

/// Claude Code's 5-hour and weekly windows (incl. per-model weekly windows). No token refresh: an expired
/// token asks the user to start Claude Code once, exactly like usage.ts.
pub fn claude_usage(settings: &Settings) -> ProviderUsage {
    let creds = read_claude_credentials();
    let token = match claude_preflight(creds.as_ref(), now_ms(), env_set("ANTHROPIC_API_KEY")) {
        Preflight::Done(u) => return u,
        Preflight::Fetch(t) => t.to_string(),
    };
    let plan = claude_plan_label(creds.as_ref().and_then(|c| c.subscription_type.as_deref()));
    let auth = format!("Bearer {token}");
    let ua = format!("claude-code/{}", claude_user_agent_version(settings));
    let headers = [("Authorization", auth.as_str()), ("anthropic-beta", "oauth-2025-04-20"), ("User-Agent", ua.as_str()), ("Accept", "application/json")];
    claude_usage_from_response(http::get(CLAUDE_USAGE_URL, &headers, USAGE_TIMEOUT), plan)
}

fn codex_preflight(auth: Option<&CodexAuth>, api_key_env: bool) -> Preflight<'_> {
    match auth.and_then(|a| non_empty(&a.access_token)) {
        Some(t) => Preflight::Fetch(t),
        None if auth.is_some_and(|a| non_empty(&a.api_key).is_some()) || api_key_env => {
            Preflight::Done(ProviderUsage::unavailable("codex", UsageReason::Unsupported, msg_codex_api_key(), None))
        }
        None => Preflight::Done(ProviderUsage::unavailable("codex", UsageReason::Unauthenticated, msg_codex_not_logged_in(), None)),
    }
}

/// Turns the HTTP answer of the Codex usage endpoint into a [`ProviderUsage`]; the plan from the response
/// wins over the one from the id token.
pub fn codex_usage_from_response(result: Result<http::Response, HttpError>, token_plan: Option<String>) -> ProviderUsage {
    match result {
        Err(e) => ProviderUsage::failed("codex", error_text(Some(&e)), token_plan),
        Ok(res) if res.status == 401 => ProviderUsage::unavailable("codex", UsageReason::Unauthenticated, msg_codex_expired(), token_plan),
        Ok(res) if !res.ok() => ProviderUsage::failed("codex", &http_error_text(res.status), token_plan),
        Ok(res) => match res.json() {
            Some(j) => {
                let (windows, plan_type) = map_codex_usage(&j);
                let plan = codex_plan_label(plan_type.as_deref()).or(token_plan);
                ProviderUsage::ok("codex", windows, plan)
            }
            None => ProviderUsage::failed("codex", error_text(None), token_plan),
        },
    }
}

/// Codex (ChatGPT login) rate-limit windows.
pub fn codex_usage(settings: &Settings) -> ProviderUsage {
    let auth = read_codex_auth(settings.codex_home());
    let token = match codex_preflight(auth.as_ref(), env_set("OPENAI_API_KEY")) {
        Preflight::Done(u) => return u,
        Preflight::Fetch(t) => t.to_string(),
    };
    let auth = auth.unwrap_or_default();
    let token_plan = codex_plan_label(auth.plan_type.as_deref());
    let bearer = format!("Bearer {token}");
    let mut headers = vec![("Authorization", bearer.as_str()), ("OpenAI-Beta", "codex-1"), ("Originator", "Codex Desktop"), ("Accept", "application/json")];
    if let Some(id) = non_empty(&auth.account_id) {
        headers.push(("Chatgpt-Account-Id", id));
    }
    codex_usage_from_response(http::get(CODEX_USAGE_URL, &headers, USAGE_TIMEOUT), token_plan)
}

/// `allUsage`: Claude and Codex fetched in parallel, in that order. Blocking (≤ ~10 s + version probe);
/// call from a background thread.
pub fn all_usage(settings: &Settings) -> Vec<ProviderUsage> {
    std::thread::scope(|s| {
        let claude = s.spawn(|| claude_usage(settings));
        let codex = codex_usage(settings);
        vec![claude.join().unwrap_or_else(|_| ProviderUsage::failed("claude", error_text(None), None)), codex]
    })
}

/* ------------------------------------------------------------------ */
/* Presentation (usageLimitMath.ts, usageLocale.ts, UsageLimits.tsx)   */
/* ------------------------------------------------------------------ */

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Display order of the limits page (`PROVIDER_ORDER`).
pub const PROVIDER_ORDER: [&str; 2] = ["codex", "claude"];
/// Refresh button label on the limits view.
pub fn refresh_label() -> &'static str {
    tr!("Limits aktualisieren", "Refresh limits")
}
/// Shown when nothing at all is listed.
pub fn empty_text() -> &'static str {
    tr!("Kein Anbieter meldet Abo-Limits.", "No provider reports plan limits.")
}
/// Tooltip line explaining the pace tick.
pub fn pace_hint() -> &'static str {
    tr!("Die Linie zeigt, wo gleichmäßiger Verbrauch stünde.", "The line marks where even usage would be.")
}

/// `PROVIDER_PRESENTATION[id].label`.
pub fn usage_provider_label(id: &str) -> &'static str {
    match id {
        "claude" => "Claude Code",
        "codex" => "Codex",
        _ => "",
    }
}

/// `PROVIDER_PRESENTATION[id].color` (Codex uses the CSS variable `--contrast-foreground`; None here).
pub fn usage_provider_color(id: &str) -> Option<&'static str> {
    (id == "claude").then_some("#d97757")
}

/// `remainingPercent`: whole percent left, 0..100.
pub fn remaining_percent(w: &UsageWindow) -> i64 {
    js_round(100.0 - w.used_percent.clamp(0.0, 100.0)) as i64
}

fn reset_millis(w: &UsageWindow) -> Option<i64> {
    w.resets_at.as_deref().and_then(parse_timestamp_ms)
}

/// `elapsedShare`: 0..1 of the window that has passed; None without reset time or window length.
pub fn elapsed_share(w: &UsageWindow, now_ms: i64) -> Option<f64> {
    let resets_at = reset_millis(w)?;
    let length = (w.window_minutes? * MINUTE) as f64;
    if length <= 0.0 {
        return None;
    }
    Some(((length - (resets_at - now_ms) as f64) / length).clamp(0.0, 1.0))
}

/// `paceRemainingPercent`: percent of the time window left (position of the pace tick on the bar).
pub fn pace_remaining_percent(w: &UsageWindow, now_ms: i64) -> Option<i64> {
    elapsed_share(w, now_ms).map(|e| js_round((1.0 - e) * 100.0) as i64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LimitPace {
    Ahead,
    On,
    Under,
}

impl LimitPace {
    /// Tooltip / aria label of the pace icon (TrendingUp / Gauge / TrendingDown).
    pub fn label(self) -> &'static str {
        match self {
            LimitPace::Ahead => tr!("Über dem Tempo: Verbrauch schneller, als das Zeitfenster vergeht", "Ahead of pace: at this rate the limit runs out before it resets"),
            LimitPace::On => tr!("Im Tempo des Zeitfensters", "On pace with the time window"),
            LimitPace::Under => tr!("Unter dem Tempo: Reserve für den Rest des Zeitfensters", "Below pace: plenty left until the reset"),
        }
    }
}

/// `paceOf`: usage more than 5 points ahead of / behind elapsed time.
pub fn pace_of(w: &UsageWindow, now_ms: i64) -> Option<LimitPace> {
    let gap = w.used_percent - elapsed_share(w, now_ms)? * 100.0;
    Some(if gap > 5.0 {
        LimitPace::Ahead
    } else if gap < -5.0 {
        LimitPace::Under
    } else {
        LimitPace::On
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetCountdown {
    Now,
    Momentarily,
    In(i64),
}

pub fn reset_countdown(w: &UsageWindow, now_ms: i64) -> Option<ResetCountdown> {
    let at = reset_millis(w)?;
    Some(if at <= now_ms {
        ResetCountdown::Now
    } else if at - now_ms < MINUTE {
        ResetCountdown::Momentarily
    } else {
        ResetCountdown::In(at - now_ms)
    })
}

/// `formatDuration`: "2 T. 5 Std." / "3 Std. 12 Min." / "12 Min.".
pub fn format_duration(ms: i64) -> String {
    let r = ms.max(0);
    let (days, hours, minutes) = (r / DAY, (r % DAY) / HOUR, (r % HOUR) / MINUTE);
    if days > 0 {
        trf!("{days} T. {hours} Std.", "{days} d {hours} h")
    } else if hours > 0 {
        trf!("{hours} Std. {minutes} Min.", "{hours} h {minutes} min")
    } else {
        trf!("{minutes} Min.", "{minutes} min")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResetStyle {
    /// "Reset in 3 Std. 12 Min."
    #[default]
    Full,
    /// "in 3 Std. 12 Min."
    In,
    /// "↻ 3 Std. 12 Min."
    Refill,
}

/// `formatResetsIn`. Past resets: "wird jetzt zurückgesetzt", under a minute: "Wird gleich zurückgesetzt".
pub fn format_resets_in(w: &UsageWindow, now_ms: i64, style: ResetStyle) -> Option<String> {
    Some(match reset_countdown(w, now_ms)? {
        ResetCountdown::Now => tr!("wird jetzt zurückgesetzt", "resetting now").into(),
        ResetCountdown::Momentarily => tr!("Wird gleich zurückgesetzt", "Resets any moment").into(),
        ResetCountdown::In(ms) => {
            let d = format_duration(ms);
            match style {
                ResetStyle::Full => trf!("Reset in {d}", "Resets in {d}"),
                ResetStyle::In => format!("in {d}"),
                ResetStyle::Refill => format!("↻ {d}"),
            }
        }
    })
}

/// `formatUpcomingTimestamp` in `tz`: same day "14:30", next day "morgen um 14:30", else "8.12. 14:30"
/// (with year "8.12.2027 14:30" when not this year). "" for an unparsable timestamp.
pub fn format_upcoming_timestamp_in<Tz: TimeZone>(iso: &str, now_ms: i64, tz: &Tz) -> String {
    let (Some(at), Some(now)) = (parse_timestamp_ms(iso), DateTime::<Utc>::from_timestamp_millis(now_ms)) else { return String::new() };
    let Some(date) = DateTime::<Utc>::from_timestamp_millis(at) else { return String::new() };
    let (date, now) = (date.with_timezone(tz), now.with_timezone(tz));
    let time = format!("{:02}:{:02}", date.hour(), date.minute());
    let day_diff = date.date_naive().num_days_from_ce() - now.date_naive().num_days_from_ce();
    match day_diff {
        0 => time,
        1 => trf!("morgen um {time}", "tomorrow at {time}"),
        _ if date.year() == now.year() => trf!("{}.{}. {time}", "{}/{} {time}", date.day(), date.month()),
        _ => trf!("{}.{}.{} {time}", "{}/{}/{} {time}", date.day(), date.month(), date.year()),
    }
}

/// [`format_upcoming_timestamp_in`] in the local time zone.
pub fn format_upcoming_timestamp(iso: &str, now_ms: i64) -> String {
    format_upcoming_timestamp_in(iso, now_ms, &Local)
}

/// Text of the big figure on a window card: "87%" followed by "übrig".
pub fn remaining_figure(w: &UsageWindow) -> String {
    format!("{}%", remaining_percent(w))
}

/// Compact list cell: "87 % übrig".
pub fn remaining_text(w: &UsageWindow) -> String {
    trf!("{} % übrig", "{}% left", remaining_percent(w))
}

/// Tooltip lines of a window bar (`WindowBar` label): first line, optional pace hint, optional reset line.
pub fn window_bar_tooltip(w: &UsageWindow, now_ms: i64, tz: &impl TimeZone) -> Vec<String> {
    let remaining = remaining_percent(w);
    let time_left = pace_remaining_percent(w, now_ms);
    let mut lines = vec![match time_left {
        Some(t) => trf!("{remaining} % übrig · {t} % des Zeitfensters übrig", "{remaining}% left · {t}% of the time window left"),
        None => trf!("{remaining} % übrig", "{remaining}% left"),
    }];
    if time_left.is_some() {
        lines.push(pace_hint().into());
    }
    if let Some(at) = w.resets_at.as_deref().map(|r| format_upcoming_timestamp_in(r, now_ms, tz)).filter(|s| !s.is_empty()) {
        lines.push(match format_resets_in(w, now_ms, ResetStyle::Full) {
            Some(r) => trf!("Reset {at} · {r}", "Resets {at} · {r}"),
            None => trf!("Reset {at}", "Resets {at}"),
        });
    }
    lines
}

/// Accessible summary of a window bar: "Woche: 87 % übrig, 40 % des Zeitfensters übrig, Reset in 4 T. 2 Std.".
pub fn window_bar_summary(w: &UsageWindow, now_ms: i64) -> String {
    let mut parts = vec![trf!("{}: {} % übrig", "{}: {}% left", w.label, remaining_percent(w))];
    parts.extend(pace_remaining_percent(w, now_ms).map(|t| trf!("{t} % des Zeitfensters übrig", "{t}% of the time window left")));
    parts.extend(format_resets_in(w, now_ms, ResetStyle::Full));
    parts.join(", ")
}

/// Accessible label of a pool segment: "Claude Code: 87 % übrig, Reset in …, 40 % des Zeitfensters übrig".
pub fn segment_label(provider_label: &str, w: &UsageWindow, now_ms: i64) -> String {
    let mut parts = vec![trf!("{provider_label}: {} % übrig", "{provider_label}: {}% left", remaining_percent(w))];
    parts.extend(format_resets_in(w, now_ms, ResetStyle::Full));
    parts.extend(pace_remaining_percent(w, now_ms).map(|t| trf!("{t} % des Zeitfensters übrig", "{t}% of the time window left")));
    parts.join(", ")
}

/// Rows of the segment popover (label, value): Plan?, "Angemeldet" = "Dieser Computer", "Übrig" = "87 %",
/// "Reset" = "morgen um 14:30 · in 20 Std. 3 Min."?, "Soll-Tempo" = "40 % übrig bis jetzt"?.
pub fn segment_popover_rows(plan: Option<&str>, w: &UsageWindow, now_ms: i64, tz: &impl TimeZone) -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    if let Some(p) = plan.filter(|p| !p.is_empty()) {
        rows.push(("Plan", p.to_string()));
    }
    rows.push((tr!("Angemeldet", "Signed in"), tr!("Dieser Computer", "This computer").to_string()));
    rows.push((tr!("Übrig", "Left"), format!("{} %", remaining_percent(w))));
    if let Some(r) = w.resets_at.as_deref() {
        let mut v = format_upcoming_timestamp_in(r, now_ms, tz);
        if let Some(i) = format_resets_in(w, now_ms, ResetStyle::In) {
            v.push_str(&format!(" · {i}"));
        }
        rows.push(("Reset", v));
    }
    if let Some(t) = pace_remaining_percent(w, now_ms) {
        rows.push((tr!("Soll-Tempo", "Target pace"), trf!("{t} % übrig bis jetzt", "{t}% should be left by now")));
    }
    rows
}

/// `usageUnavailableText`.
pub fn usage_unavailable_text(u: &ProviderUsage) -> String {
    match u.reason {
        Some(UsageReason::Unauthenticated) => u.message.clone().unwrap_or_else(|| tr!("Nicht angemeldet. Unter „Provider“ anmelden.", "Not signed in. Sign in under “Providers”.").into()),
        Some(UsageReason::Unsupported) => tr!("Für diese Anmeldung (z. B. API-Schlüssel) gibt es keine Limit-Anzeige.", "Limits are not available for this kind of sign-in (e.g. an API key).").into(),
        _ => u.message.clone().unwrap_or_else(|| tr!("Nutzung konnte nicht gelesen werden.", "Usage could not be read.").into()),
    }
}

/// Sorts by [`PROVIDER_ORDER`] (Codex first) and drops hidden providers (`UsageLimitsSection`).
pub fn visible_usage<'a>(usage: &'a [ProviderUsage], hidden: &[&str]) -> Vec<&'a ProviderUsage> {
    let order = |id: &str| PROVIDER_ORDER.iter().position(|p| *p == id).map_or(-1, |i| i as i64);
    let mut v: Vec<_> = usage.iter().filter(|u| !hidden.contains(&u.id.as_str())).collect();
    v.sort_by_key(|u| order(&u.id));
    v
}

/// Providers shown as window sections (available with at least one window).
pub fn pools(usage: &[&ProviderUsage]) -> Vec<usize> {
    usage.iter().enumerate().filter(|(_, u)| u.available && !u.windows.is_empty()).map(|(i, _)| i).collect()
}

/// Warning lines below the sections: "Codex: Keine Limits gemeldet." / "Claude Code: Nicht bei Claude angemeldet.".
pub fn limit_notices(usage: &[&ProviderUsage]) -> Vec<String> {
    usage
        .iter()
        .filter(|u| !u.available || u.windows.is_empty())
        .map(|u| {
            let label = usage_provider_label(&u.id);
            if u.available { trf!("{label}: Keine Limits gemeldet.", "{label}: no limits reported.") } else { format!("{label}: {}", usage_unavailable_text(u)) }
        })
        .collect()
}

/* ------------------------------------------------------------------ */
/* Tests                                                               */
/* ------------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    fn resp(status: u16, body: &str) -> Result<http::Response, HttpError> {
        Ok(http::Response { status, content_type: "application/json".into(), body: body.as_bytes().to_vec() })
    }

    fn ms(iso: &str) -> i64 {
        parse_timestamp_ms(iso).unwrap()
    }

    fn win(used: f64, resets: Option<&str>, minutes: Option<i64>) -> UsageWindow {
        UsageWindow { label: "Woche".into(), used_percent: used, resets_at: resets.map(String::from), window_minutes: minutes }
    }

    #[test]
    fn maps_claude_usage_with_scoped_limits() {
        let j = json!({
            "five_hour": { "utilization": 42.36, "resets_at": "2026-12-08T15:00:00+00:00" },
            "seven_day": { "utilization": 12, "resets_at": "2026-12-12T08:00:00.123456Z" },
            "seven_day_opus": { "utilization": 99.0, "resets_at": null },
            "seven_day_sonnet": { "utilization": 150.0, "resets_at": 1796000000 },
            "limits": [
                { "kind": "weekly_scoped", "percent": 30.04, "resets_at": "2026-12-12T08:00:00Z", "scope": { "model": { "display_name": "Opus" } } },
                { "kind": "weekly_scoped", "percent": 10, "scope": {} },
                { "kind": "other", "percent": 1 }
            ]
        });
        let w = map_claude_usage(&j);
        let labels: Vec<_> = w.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["Session (5 Std.)", "Woche", "Woche · Opus", "Woche · Sonnet"]);
        assert_eq!(w[0].used_percent, 42.4);
        assert_eq!(w[0].resets_at.as_deref(), Some("2026-12-08T15:00:00.000Z"));
        assert_eq!(w[0].window_minutes, Some(300));
        assert_eq!(w[1].resets_at.as_deref(), Some("2026-12-12T08:00:00.123Z"));
        assert_eq!(w[2].used_percent, 30.0);
        assert_eq!(w[3].used_percent, 100.0);
        assert_eq!(w[3].resets_at.as_deref(), Some("2026-11-30T00:53:20.000Z"));
        assert!(map_claude_usage(&json!([])).is_empty());
        assert!(map_claude_usage(&json!({ "five_hour": { "utilization": "5" } })).is_empty());
    }

    #[test]
    fn maps_codex_usage() {
        let j = json!({
            "plan_type": "plus",
            "rate_limit": {
                "primary_window": { "used_percent": 7, "limit_window_seconds": 18000, "reset_at": 1796000000000_i64 },
                "secondary_window": { "used_percent": 55.55, "limit_window_seconds": 604800, "reset_at": 1796000000 }
            }
        });
        let (w, plan) = map_codex_usage(&j);
        assert_eq!(plan.as_deref(), Some("plus"));
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].label.as_str(), w[0].window_minutes), ("Session (5 Std.)", Some(300)));
        assert_eq!(w[0].resets_at.as_deref(), Some("2026-11-30T00:53:20.000Z"));
        assert_eq!((w[1].label.as_str(), w[1].used_percent, w[1].window_minutes), ("Woche", 55.6, Some(10080)));
        let (w, plan) = map_codex_usage(&json!({ "rate_limit": { "primary_window": { "used_percent": 1 } } }));
        assert_eq!((w[0].label.as_str(), w[0].window_minutes, plan), ("Limit", None, None));
    }

    #[test]
    fn codex_labels() {
        assert_eq!(codex_window_label(None), "Limit");
        assert_eq!(codex_window_label(Some(0.0)), "Limit");
        assert_eq!(codex_window_label(Some(3600.0)), "Session (5 Std.)");
        assert_eq!(codex_window_label(Some(7.0 * 86400.0 + 3600.0)), "Woche");
        assert_eq!(codex_window_label(Some(86400.0)), "24 Std.");
    }

    #[test]
    fn serializes_like_ts() {
        let u = ProviderUsage::ok("claude", vec![win(12.5, None, Some(300))], Some("Claude Max".into()));
        let v = serde_json::to_value(&u).unwrap();
        assert_eq!(v["windows"][0], json!({ "label": "Woche", "usedPercent": 12.5, "resetsAt": null, "windowMinutes": 300 }));
        assert_eq!(v["plan"], "Claude Max");
        assert!(v.get("reason").is_none() && v.get("message").is_none() && v["checkedAt"].is_i64());
        let f = serde_json::to_value(ProviderUsage::failed("codex", "x", None)).unwrap();
        assert_eq!((f["reason"].as_str(), f["available"].as_bool()), (Some("failed"), Some(false)));
    }

    #[test]
    fn claude_preflight_cases() {
        let done = |p: Preflight| match p {
            Preflight::Done(u) => (u.reason, u.message, u.plan),
            Preflight::Fetch(_) => panic!("expected done"),
        };
        assert_eq!(done(claude_preflight(None, 0, false)), (Some(UsageReason::Unauthenticated), Some(msg_claude_not_logged_in().into()), None));
        assert_eq!(done(claude_preflight(None, 0, true)), (Some(UsageReason::Unsupported), Some(msg_claude_api_key().into()), None));
        let c = ClaudeCredentials { access_token: Some("t".into()), refresh_token: None, expires_at: Some(10.0), subscription_type: Some("max".into()) };
        assert_eq!(done(claude_preflight(Some(&c), 20, false)), (Some(UsageReason::Unauthenticated), Some(msg_claude_token_expired().into()), Some("Claude Max".into())));
        assert!(matches!(claude_preflight(Some(&c), 5, false), Preflight::Fetch("t")));
    }

    #[test]
    fn codex_preflight_cases() {
        let reason = |p: Preflight| match p {
            Preflight::Done(u) => u.message.unwrap(),
            Preflight::Fetch(t) => t.to_string(),
        };
        assert_eq!(reason(codex_preflight(None, false)), msg_codex_not_logged_in());
        assert_eq!(reason(codex_preflight(None, true)), msg_codex_api_key());
        let a = CodexAuth { api_key: Some("sk".into()), ..Default::default() };
        assert_eq!(reason(codex_preflight(Some(&a), false)), msg_codex_api_key());
        let a = CodexAuth { access_token: Some("tok".into()), ..Default::default() };
        assert_eq!(reason(codex_preflight(Some(&a), false)), "tok");
    }

    #[test]
    fn response_handling() {
        let u = claude_usage_from_response(resp(401, ""), Some("Claude Pro".into()));
        assert_eq!((u.reason, u.message.as_deref(), u.plan.as_deref()), (Some(UsageReason::Unauthenticated), Some(msg_claude_token_expired()), Some("Claude Pro")));
        assert_eq!(claude_usage_from_response(resp(403, ""), None).message.as_deref(), Some("Anmeldung abgelehnt (HTTP 403)."));
        assert_eq!(claude_usage_from_response(resp(429, ""), None).message.as_deref(), Some("Zu viele Anfragen – später erneut versuchen."));
        assert_eq!(claude_usage_from_response(resp(500, ""), None).message.as_deref(), Some("Abruf fehlgeschlagen (HTTP 500)."));
        assert_eq!(claude_usage_from_response(resp(200, "nope"), None).message.as_deref(), Some("Abruf fehlgeschlagen."));
        assert_eq!(claude_usage_from_response(Err(HttpError::Timeout), None).message.as_deref(), Some("Zeitüberschreitung beim Abruf."));
        assert_eq!(codex_usage_from_response(Err(HttpError::Transport("dns".into())), None).message.as_deref(), Some("Abruf fehlgeschlagen."));
        assert_eq!(codex_usage_from_response(resp(401, ""), None).message.as_deref(), Some(msg_codex_expired()));
        let ok = codex_usage_from_response(resp(200, r#"{"plan_type":"pro","rate_limit":{}}"#), Some("ChatGPT Plus".into()));
        assert!(ok.available && ok.windows.is_empty());
        assert_eq!(ok.plan.as_deref(), Some("ChatGPT Pro"));
        let ok = codex_usage_from_response(resp(200, "{}"), Some("ChatGPT Plus".into()));
        assert_eq!(ok.plan.as_deref(), Some("ChatGPT Plus"));
    }

    #[test]
    fn limit_math() {
        let now = ms("2026-12-08T12:00:00Z");
        // 5 h window resetting in 2 h: 60 % elapsed, 40 % of the window left.
        let w = win(80.4, Some("2026-12-08T14:00:00Z"), Some(300));
        assert_eq!(remaining_percent(&w), 20);
        assert_eq!(elapsed_share(&w, now), Some(0.6));
        assert_eq!(pace_remaining_percent(&w, now), Some(40));
        assert_eq!(pace_of(&w, now), Some(LimitPace::Ahead));
        assert_eq!(pace_of(&win(63.0, w.resets_at.as_deref(), Some(300)), now), Some(LimitPace::On));
        assert_eq!(pace_of(&win(10.0, w.resets_at.as_deref(), Some(300)), now), Some(LimitPace::Under));
        assert_eq!(pace_of(&win(10.0, w.resets_at.as_deref(), None), now), None);
        assert_eq!(remaining_percent(&win(0.5, None, None)), 100);
        assert_eq!(remaining_percent(&win(120.0, None, None)), 0);
    }

    #[test]
    fn reset_texts() {
        let now = ms("2026-12-08T12:00:00Z");
        let w = |iso: &str| win(0.0, Some(iso), None);
        assert_eq!(format_resets_in(&w("2026-12-08T11:00:00Z"), now, ResetStyle::Full).as_deref(), Some("wird jetzt zurückgesetzt"));
        assert_eq!(format_resets_in(&w("2026-12-08T12:00:30Z"), now, ResetStyle::Full).as_deref(), Some("Wird gleich zurückgesetzt"));
        assert_eq!(format_resets_in(&w("2026-12-08T15:12:59Z"), now, ResetStyle::Full).as_deref(), Some("Reset in 3 Std. 12 Min."));
        assert_eq!(format_resets_in(&w("2026-12-10T17:00:00Z"), now, ResetStyle::In).as_deref(), Some("in 2 T. 5 Std."));
        assert_eq!(format_resets_in(&w("2026-12-08T12:12:00Z"), now, ResetStyle::Refill).as_deref(), Some("↻ 12 Min."));
        assert_eq!(format_resets_in(&win(0.0, None, None), now, ResetStyle::Full), None);
    }

    #[test]
    fn upcoming_timestamps() {
        let tz = FixedOffset::east_opt(3600).unwrap();
        let now = ms("2026-12-08T12:00:00Z");
        assert_eq!(format_upcoming_timestamp_in("2026-12-08T13:30:00Z", now, &tz), "14:30");
        assert_eq!(format_upcoming_timestamp_in("2026-12-08T23:05:00Z", now, &tz), "morgen um 00:05");
        assert_eq!(format_upcoming_timestamp_in("2026-12-12T08:00:00Z", now, &tz), "12.12. 09:00");
        assert_eq!(format_upcoming_timestamp_in("2027-01-02T08:00:00Z", now, &tz), "2.1.2027 09:00");
        assert_eq!(format_upcoming_timestamp_in("kaputt", now, &tz), "");
    }

    #[test]
    fn bar_and_popover_texts() {
        let tz = FixedOffset::east_opt(3600).unwrap();
        let now = ms("2026-12-08T12:00:00Z");
        let mut w = win(80.0, Some("2026-12-08T14:00:00Z"), Some(300));
        w.label = "Session (5 Std.)".into();
        assert_eq!(window_bar_summary(&w, now), "Session (5 Std.): 20 % übrig, 40 % des Zeitfensters übrig, Reset in 2 Std. 0 Min.");
        assert_eq!(segment_label("Claude Code", &w, now), "Claude Code: 20 % übrig, Reset in 2 Std. 0 Min., 40 % des Zeitfensters übrig");
        assert_eq!(
            window_bar_tooltip(&w, now, &tz),
            ["20 % übrig · 40 % des Zeitfensters übrig", pace_hint(), "Reset 15:00 · Reset in 2 Std. 0 Min."]
        );
        assert_eq!(
            segment_popover_rows(Some("Claude Max"), &w, now, &tz),
            [
                ("Plan", "Claude Max".to_string()),
                ("Angemeldet", "Dieser Computer".into()),
                ("Übrig", "20 %".into()),
                ("Reset", "15:00 · in 2 Std. 0 Min.".into()),
                ("Soll-Tempo", "40 % übrig bis jetzt".into()),
            ]
        );
        assert_eq!(remaining_text(&w), "20 % übrig");
        assert_eq!(remaining_figure(&w), "20%");
        assert_eq!(window_bar_tooltip(&win(10.0, None, None), now, &tz), ["90 % übrig"]);
    }

    #[test]
    fn notices_and_order() {
        let claude = ProviderUsage::unavailable("claude", UsageReason::Unauthenticated, msg_claude_not_logged_in(), None);
        let codex = ProviderUsage::ok("codex", vec![], None);
        let all = [claude.clone(), codex];
        let visible = visible_usage(&all, &[]);
        assert_eq!(visible.iter().map(|u| u.id.as_str()).collect::<Vec<_>>(), ["codex", "claude"]);
        assert!(pools(&visible).is_empty());
        assert_eq!(limit_notices(&visible), ["Codex: Keine Limits gemeldet.", "Claude Code: Nicht bei Claude angemeldet."]);
        assert_eq!(visible_usage(&all, &["codex"]).len(), 1);
        let mut u = claude;
        u.reason = Some(UsageReason::Unsupported);
        assert_eq!(usage_unavailable_text(&u), "Für diese Anmeldung (z. B. API-Schlüssel) gibt es keine Limit-Anzeige.");
        u.reason = Some(UsageReason::Failed);
        u.message = None;
        assert_eq!(usage_unavailable_text(&u), "Nutzung konnte nicht gelesen werden.");
    }
}
