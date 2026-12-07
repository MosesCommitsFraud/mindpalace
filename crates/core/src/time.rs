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
