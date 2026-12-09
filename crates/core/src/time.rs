//! Local-time helpers.
use chrono::{Datelike, Local};

pub const WEEKDAYS: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];

/// "2026-12-08"
pub fn local_date_stamp() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// "Dienstag"
pub fn weekday_today() -> &'static str {
    WEEKDAYS[Local::now().weekday().num_days_from_monday() as usize]
}

pub fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

/// Intl de-DE short month names ("Dez.", "März", "Juni").
const MONTHS: [&str; 12] = ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."];
/// Intl de-DE short weekdays, Monday first.
const WEEKDAYS_SHORT: [&str; 7] = ["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."];

fn parse_iso(iso: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()
}

/// Days from today to an ISO date (negative = past).
pub fn days_until(iso: &str) -> Option<i64> {
    Some((parse_iso(iso)? - Local::now().date_naive()).num_days())
}

/// `toLocaleString("de-DE", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })` = "7. Dez., 23:13".
pub fn format_date_time(ms: i64) -> String {
    use chrono::{TimeZone, Timelike};
    let Some(t) = Local.timestamp_millis_opt(ms).single() else { return String::new() };
    format!("{}. {}, {:02}:{:02}", t.day(), MONTHS[t.month0() as usize], t.hour(), t.minute())
}

/// "11. Dez."
pub fn format_day_month(d: chrono::NaiveDate) -> String {
    format!("{}. {}", d.day(), MONTHS[d.month0() as usize])
}

/// model.ts formatDue: heute / morgen / gestern / "3 T. überfällig" / "Fr., 11. Dez." (within a week) / "11. Dez.".
pub fn format_due(iso: &str) -> String {
    let (Some(date), Some(d)) = (parse_iso(iso), days_until(iso)) else { return iso.to_string() };
    match d {
        0 => "heute".into(),
        1 => "morgen".into(),
        -1 => "gestern".into(),
        d if d < 0 => format!("{} T. überfällig", -d),
        d if d < 7 => format!("{}, {}", WEEKDAYS_SHORT[date.weekday().num_days_from_monday() as usize], format_day_month(date)),
        _ => format_day_month(date),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_dates() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(format_day_month(d), "11. Dez.");
        let today = Local::now().date_naive();
        let iso = |n: i64| (today + chrono::Duration::days(n)).format("%Y-%m-%d").to_string();
        assert_eq!(format_due(&iso(0)), "heute");
        assert_eq!(format_due(&iso(1)), "morgen");
        assert_eq!(format_due(&iso(-3)), "3 T. überfällig");
        assert!(format_due(&iso(3)).contains(", "));
    }
}

/// `toLocaleDateString("de-DE", { day: "numeric", month: "short", year: "numeric" })` = "8. Dez. 2026".
pub fn format_date(ms: i64) -> String {
    use chrono::TimeZone;
    let Some(t) = Local.timestamp_millis_opt(ms).single() else { return String::new() };
    format!("{}. {} {}", t.day(), MONTHS[t.month0() as usize], t.year())
}

const WD_SHORT: [&str; 7] = ["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."];
const MON_SHORT: [&str; 12] = ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."];
const MON_LONG: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

/// DatePicker.tsx label: "Mo., 7. Dez." (with the year when it is not this year), optionally ", 09:00".
pub fn picker_label(date: chrono::NaiveDate, time: Option<&str>) -> String {
    use chrono::Datelike;
    let this_year = chrono::Local::now().year();
    let mut s = format!("{}, {}. {}", WD_SHORT[date.weekday().num_days_from_monday() as usize], date.day(), MON_SHORT[date.month0() as usize]);
    if date.year() != this_year {
        s += &format!(" {}", date.year());
    }
    if let Some(t) = time {
        s += &format!(", {t}");
    }
    s
}

pub fn weekday_short(date: chrono::NaiveDate) -> &'static str {
    use chrono::Datelike;
    WD_SHORT[date.weekday().num_days_from_monday() as usize]
}

/// "Dezember 2026".
pub fn month_label(year: i32, month0: u32) -> String {
    format!("{} {year}", MON_LONG[month0.min(11) as usize])
}

/// 6×7 days starting on the Monday on/before the 1st of the month (DatePicker.tsx monthGrid).
pub fn month_grid(year: i32, month0: u32) -> Vec<chrono::NaiveDate> {
    use chrono::Datelike;
    let first = chrono::NaiveDate::from_ymd_opt(year, month0 + 1, 1).unwrap_or_default();
    let start = first - chrono::Duration::days(first.weekday().num_days_from_monday() as i64);
    (0..42).map(|i| start + chrono::Duration::days(i)).collect()
}

/// "YYYY-MM-DDTHH:MM" (local) for a timestamp, and back.
pub fn to_local_input(ms: i64) -> String {
    use chrono::{Local, TimeZone};
    Local.timestamp_millis_opt(ms).single().map(|t| t.format("%Y-%m-%dT%H:%M").to_string()).unwrap_or_default()
}

pub fn from_local_input(v: &str) -> Option<i64> {
    use chrono::{Local, NaiveDateTime, TimeZone};
    let dt = NaiveDateTime::parse_from_str(v, "%Y-%m-%dT%H:%M").ok()?;
    Local.from_local_datetime(&dt).single().map(|t| t.timestamp_millis())
}
