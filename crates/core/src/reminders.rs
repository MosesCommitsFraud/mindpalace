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
