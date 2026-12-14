//! Reminder helpers (port of src/shared/reminders.ts): snooze choices and labels.

use chrono::{Datelike, Duration, Local, NaiveTime, TimeZone, Timelike};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// "Später" choices on the native notification.
pub fn notification_snooze() -> [&'static str; 3] {
    tr!([tr!("In 10 Min.", "In 10 min"), tr!("In 1 Std.", "In 1 h"), tr!("Morgen 9:00", "Tomorrow 9:00")], ["In 10 min", "In 1 h", "Tomorrow 9:00"])
}

fn at(date: chrono::NaiveDate, h: u32, m: u32) -> i64 {
    Local.from_local_datetime(&date.and_time(NaiveTime::from_hms_opt(h, m, 0).unwrap())).single().map(|t| t.timestamp_millis()).unwrap_or(0)
}

/// Snooze choices of an entry's reminder menu (labels, earliest first), past ones dropped.
pub fn snooze_options(now: i64) -> Vec<(String, i64)> {
    let today = Local.timestamp_millis_opt(now).single().map(|t| t.date_naive()).unwrap_or_default();
    let tomorrow = today + Duration::days(1);
    let mut monday = today + Duration::days(1);
    while monday.weekday() != chrono::Weekday::Mon {
        monday += Duration::days(1);
    }
    let mut raw = vec![
        (tr!("In 10 Min.", "In 10 min").to_string(), now + 10 * MINUTE),
        (tr!("In 1 Std.", "In 1 h").to_string(), now + HOUR),
        (tr!("In 3 Std.", "In 3 h").to_string(), now + 3 * HOUR),
        (tr!("Heute 18:00", "Today 18:00").to_string(), at(today, 18, 0)),
        (tr!("Morgen 9:00", "Tomorrow 9:00").to_string(), at(tomorrow, 9, 0)),
        (tr!("Montag 9:00", "Monday 9:00").to_string(), at(monday, 9, 0)),
    ];
    raw.retain(|(_, until)| *until > now + MINUTE);
    let mut seen = std::collections::BTreeSet::new();
    raw.retain(|(_, until)| seen.insert(*until));
    raw.sort_by_key(|(_, until)| *until);
    raw
}

/// "heute 9:00", "morgen 9:00", "Mo., 8. Dez., 9:00"
pub fn format_reminder(ts: i64, now: i64) -> String {
    let (Some(t), Some(n)) = (Local.timestamp_millis_opt(ts).single(), Local.timestamp_millis_opt(now).single()) else { return String::new() };
    let clock = format!("{}:{:02}", t.hour(), t.minute());
    if t.date_naive() == n.date_naive() {
        return trf!("heute {clock}", "today {clock}");
    }
    if t.date_naive() == n.date_naive() + Duration::days(1) {
        return trf!("morgen {clock}", "tomorrow {clock}");
    }
    let date = crate::time::format_day_month(t.date_naive());
    let year = if t.year() != n.year() { format!(" {}", t.year()) } else { String::new() };
    format!("{}, {date}{year}, {clock}", crate::time::weekday_short(t.date_naive()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snooze_is_sorted_and_future() {
        let now = Local::now().timestamp_millis();
        let o = snooze_options(now);
        assert!(o.windows(2).all(|w| w[0].1 < w[1].1));
        assert!(o.iter().all(|(_, u)| *u > now));
        assert_eq!(o[0].0, "In 10 Min.");
        assert!(format_reminder(now + 60_000, now).starts_with("heute ") || format_reminder(now + 60_000, now).starts_with("morgen "));
    }
}

/* ---------------- recurrence (reminders.ts nextOccurrence / shiftReminder) ---------------- */

use chrono::NaiveDate;

fn parse(iso: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()
}

fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn add_months(d: NaiveDate, months: u32, anchor_day: u32) -> NaiveDate {
    let total = d.year() * 12 + d.month0() as i32 + months as i32;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    let first_next = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) }.unwrap();
    let last = (first_next - Duration::days(1)).day();
    NaiveDate::from_ymd_opt(y, m, anchor_day.min(last)).unwrap()
}

fn step(d: NaiveDate, kind: &str, n: u32, anchor_day: u32) -> NaiveDate {
    let n = n.max(1);
    match kind {
        "daily" => d + Duration::days(n as i64),
        "weekly" => d + Duration::days(7 * n as i64),
        "monthly" => add_months(d, n, anchor_day),
        _ => {
            // weekdays
            let mut next = d + Duration::days(1);
            while matches!(next.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
                next += Duration::days(1);
            }
            next
        }
    }
}

/// Due date of the next occurrence after completing a task due on `due` (None = today); always after `today`.
pub fn next_occurrence(due: Option<&str>, kind: &str, interval: Option<u32>, today: &str) -> String {
    let today_d = parse(today).unwrap_or_else(|| Local::now().date_naive());
    let base = due.and_then(parse).unwrap_or(today_d);
    let anchor = base.day();
    let mut next = step(base, kind, interval.unwrap_or(1), anchor);
    let mut i = 0;
    while next <= today_d && i < 5000 {
        next = step(next, kind, interval.unwrap_or(1), anchor);
        i += 1;
    }
    iso(next)
}

fn date_at(iso_date: &str, hhmm: &str) -> Option<i64> {
    let d = parse(iso_date)?;
    let mut it = hhmm.split(':');
    let h = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    Some(at(d, h, m))
}

/// Default reminder for a task due on `due` at `time` ("HH:MM"); None when off or already past.
pub fn default_remind_at(due: Option<&str>, time: &str, now: i64) -> Option<i64> {
    let t = date_at(due?, time)?;
    (t > now).then_some(t)
}

/// Reminder for the next occurrence: keeps the old reminder's time of day and offset to the due date.
pub fn shift_reminder(remind_at: Option<i64>, old_due: Option<&str>, new_due: &str, default_time: &str, now: i64) -> Option<i64> {
    if let Some(r) = remind_at {
        let rt = Local.timestamp_millis_opt(r).single()?;
        let offset = old_due.and_then(parse).map(|o| (rt.date_naive() - o).num_days()).unwrap_or(0);
        let day = parse(new_due)? + Duration::days(offset);
        let t = at(day, rt.hour(), rt.minute());
        return if t > now { Some(t) } else { default_remind_at(Some(new_due), default_time, now) };
    }
    default_remind_at(Some(new_due), default_time, now)
}

#[cfg(test)]
mod recurrence_tests {
    use super::*;

    #[test]
    fn next_occurrences() {
        assert_eq!(next_occurrence(Some("2026-12-07"), "daily", None, "2026-12-07"), "2026-12-08");
        assert_eq!(next_occurrence(Some("2026-01-31"), "monthly", None, "2026-01-31"), "2026-02-28");
        assert_eq!(next_occurrence(Some("2026-12-04"), "weekdays", None, "2026-12-04"), "2026-12-07");
        assert_eq!(next_occurrence(Some("2026-11-01"), "weekly", Some(2), "2026-12-08"), "2026-12-13");
    }
}

/// reminders.ts recurrenceToString: "weekly:2", "daily", "" for none.
pub fn recurrence_to_string(r: Option<&crate::model::Recurrence>) -> String {
    match r {
        None => String::new(),
        Some(r) => match r.interval {
            Some(n) if n > 1 => format!("{}:{n}", r.kind),
            _ => r.kind.clone(),
        },
    }
}

/// reminders.ts recurrenceLabel.
pub fn recurrence_label(r: Option<&crate::model::Recurrence>) -> String {
    let Some(r) = r else { return "Nicht wiederholen".into() };
    let n = r.interval.unwrap_or(1);
    match r.kind.as_str() {
        "daily" if n > 1 => format!("Alle {n} Tage"),
        "daily" => "Täglich".into(),
        "weekdays" => "Werktags (Mo–Fr)".into(),
        "weekly" if n > 1 => format!("Alle {n} Wochen"),
        "weekly" => "Wöchentlich".into(),
        "monthly" if n > 1 => format!("Alle {n} Monate"),
        "monthly" => "Monatlich".into(),
        k => k.to_string(),
    }
}

/// EntryRow.tsx recurrenceOptions: (value, label); keeps an unusual current value selectable.
pub fn recurrence_options(current: &str) -> Vec<(String, String)> {
    let mut all: Vec<String> = ["", "daily", "weekdays", "weekly", "weekly:2", "monthly", "monthly:3"].iter().map(|s| s.to_string()).collect();
    if !current.is_empty() && !all.iter().any(|v| v == current) {
        all.push(current.to_string());
    }
    all.into_iter()
        .map(|v| {
            let label = if v.is_empty() { "Nicht wiederholen".to_string() } else { recurrence_label(crate::capture::parse_recurrence(&v).as_ref()) };
            (v, label)
        })
        .collect()
}

/* ---------------- scheduling (reminders.ts selectDueReminders, electron/reminders.ts) ---------------- */

const DAY_MS: i64 = 24 * HOUR;
/// Reminders older than this when first seen (app was off for a week) are marked shown without a notification.
pub const MAX_LATE_MS: i64 = 7 * DAY_MS;

/// One scheduled reminder (api.ts ReminderItem).
#[derive(Debug, Clone, PartialEq)]
pub struct ReminderItem {
    pub entry_id: String,
    pub topic_id: Option<String>,
    pub at: i64,
    pub title: String,
    pub body: String,
}

pub fn reminder_key(entry_id: &str, at: i64) -> String {
    format!("{entry_id}@{at}")
}

/// Reminders.tsx buildSchedule: entries with a reminder that still matters (not archived, tasks not done).
pub fn build_schedule(data: &crate::model::MindpalaceData) -> Vec<ReminderItem> {
    let idx = crate::markdown::TopicIndex::new(&data.topics);
    data.entries
        .iter()
        .filter(|e| e.remind_at.is_some() && !e.archived && !(e.is_task() && e.done))
        .map(|e| {
            let due = e.due.as_deref().and_then(parse).map(|d| format!("fällig {}", crate::time::picker_label(d, None))).unwrap_or_default();
            let rec = e.recurrence.as_ref().map(|r| recurrence_label(Some(r))).unwrap_or_default();
            let path = idx.path_label(e.topic_id.as_deref());
            ReminderItem {
                entry_id: e.id.clone(),
                topic_id: e.topic_id.clone(),
                at: e.remind_at.unwrap_or(0),
                title: if e.title.is_empty() { "Erinnerung".into() } else { e.title.chars().take(200).collect() },
                body: [path, due, rec].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"),
            }
        })
        .collect()
}

/// Picks the reminders to show now: due and not shown before. Missed ones within `max_late` are caught up;
/// older ones come back as `silent` (to be marked shown without a notification).
pub fn select_due_reminders(items: &[ReminderItem], fired: &std::collections::HashMap<String, i64>, now: i64, max_late: i64) -> (Vec<ReminderItem>, Vec<ReminderItem>) {
    let mut sorted: Vec<&ReminderItem> = items.iter().collect();
    sorted.sort_by_key(|i| i.at);
    let mut seen = std::collections::HashSet::new();
    let (mut fire, mut silent) = (vec![], vec![]);
    for it in sorted {
        let key = reminder_key(&it.entry_id, it.at);
        if it.at > now || fired.contains_key(&key) || !seen.insert(key) {
            continue;
        }
        if now - it.at > max_late { silent.push(it.clone()) } else { fire.push(it.clone()) }
    }
    (fire, silent)
}

/// Drops "shown" markers older than 60 days.
pub fn prune_fired(fired: &mut std::collections::HashMap<String, i64>, now: i64) {
    fired.retain(|_, at| now - *at < 60 * DAY_MS);
}

/// "Später" choice on the notification → time (index into `notification_snooze`).
pub fn notification_snooze_until(index: usize, now: i64) -> i64 {
    match index {
        1 => now + HOUR,
        2 => {
            let today = Local.timestamp_millis_opt(now).single().map(|t| t.date_naive()).unwrap_or_default();
            at(today + Duration::days(1), 9, 0)
        }
        _ => now + 10 * MINUTE,
    }
}

/// %APPDATA%\Mindpalace\reminders.json {"fired": {key: shownAt}}, shared with the Electron app.
pub fn load_fired() -> std::collections::HashMap<String, i64> {
    let path = crate::settings::user_data_dir().join("reminders.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("fired").cloned())
        .and_then(|f| serde_json::from_value(f).ok())
        .unwrap_or_default()
}

pub fn save_fired(fired: &mut std::collections::HashMap<String, i64>, now: i64) {
    prune_fired(fired, now);
    let dir = crate::settings::user_data_dir();
    let tmp = dir.join("reminders.json.tmp");
    let json = serde_json::json!({ "fired": fired }).to_string();
    if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join("reminders.json"));
    }
}

#[cfg(test)]
mod schedule_tests {
    use super::*;

    fn item(id: &str, at: i64) -> ReminderItem {
        ReminderItem { entry_id: id.into(), topic_id: None, at, title: id.into(), body: String::new() }
    }

    #[test]
    fn due_reminders_fire_once_and_old_ones_go_silent() {
        let now = 10 * DAY_MS;
        let items = vec![item("a", now - 1000), item("b", now + 1000), item("c", now - 8 * DAY_MS), item("a", now - 1000)];
        let mut fired = std::collections::HashMap::new();
        let (fire, silent) = select_due_reminders(&items, &fired, now, MAX_LATE_MS);
        assert_eq!(fire.iter().map(|i| i.entry_id.as_str()).collect::<Vec<_>>(), vec!["a"]);
        assert_eq!(silent.len(), 1);
        fired.insert(reminder_key("a", now - 1000), now);
        let (fire, _) = select_due_reminders(&items, &fired, now, MAX_LATE_MS);
        assert!(fire.is_empty());
        assert_eq!(notification_snooze_until(1, now), now + HOUR);
    }
}
