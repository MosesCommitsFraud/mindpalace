//! Reminder helpers (port of src/shared/reminders.ts): snooze choices and labels.

use chrono::{Datelike, Duration, Local, NaiveTime, TimeZone, Timelike};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// "Später" choices on the native notification.
pub const NOTIFICATION_SNOOZE: [&str; 3] = ["In 10 Min.", "In 1 Std.", "Morgen 9:00"];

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
        ("In 10 Min.".to_string(), now + 10 * MINUTE),
        ("In 1 Std.".to_string(), now + HOUR),
        ("In 3 Std.".to_string(), now + 3 * HOUR),
        ("Heute 18:00".to_string(), at(today, 18, 0)),
        ("Morgen 9:00".to_string(), at(tomorrow, 9, 0)),
        ("Montag 9:00".to_string(), at(monday, 9, 0)),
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
        return format!("heute {clock}");
    }
    if t.date_naive() == n.date_naive() + Duration::days(1) {
        return format!("morgen {clock}");
    }
    const WD: [&str; 7] = ["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."];
    let date = crate::time::format_day_month(t.date_naive());
    let year = if t.year() != n.year() { format!(" {}", t.year()) } else { String::new() };
    format!("{}, {date}{year}, {clock}", WD[t.weekday().num_days_from_monday() as usize])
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
