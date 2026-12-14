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

/// Intl de-DE short month names ("Dez.", "März", "Juni") / English ones.
fn month_short(month0: u32) -> &'static str {
    tr!(["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."], ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"])[month0.min(11) as usize]
}

fn parse_iso(iso: &str) -> Option<chrono::NaiveDate> {
    // the stored form without the general parser: lists ask for every entry on every frame
    if let [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] = *iso.as_bytes()
        && [y1, y2, y3, y4, m1, m2, d1, d2].iter().all(u8::is_ascii_digit)
    {
        let n = |digits: &[u8]| digits.iter().fold(0, |n, c| n * 10 + (c - b'0') as u32);
        return chrono::NaiveDate::from_ymd_opt(n(&[y1, y2, y3, y4]) as i32, n(&[m1, m2]), n(&[d1, d2]));
    }
    chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()
}

/// Today's local date, asked from Windows at most twice a second (the time zone lookup is slow).
fn today() -> chrono::NaiveDate {
    thread_local! {
        static TODAY: std::cell::Cell<Option<(std::time::Instant, chrono::NaiveDate)>> = const { std::cell::Cell::new(None) };
    }
    if let Some((at, day)) = TODAY.get()
        && at.elapsed() < std::time::Duration::from_millis(500)
    {
        return day;
    }
    let day = Local::now().date_naive();
    TODAY.set(Some((std::time::Instant::now(), day)));
    day
}

/// Days from today to an ISO date (negative = past).
pub fn days_until(iso: &str) -> Option<i64> {
    Some((parse_iso(iso)? - today()).num_days())
}

/// `toLocaleString("de-DE", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })` = "7. Dez., 23:13".
pub fn format_date_time(ms: i64) -> String {
    use chrono::{TimeZone, Timelike};
    let Some(t) = Local.timestamp_millis_opt(ms).single() else { return String::new() };
    format!("{}, {:02}:{:02}", format_day_month(t.date_naive()), t.hour(), t.minute())
}

/// "11. Dez." / "11 Dec"
pub fn format_day_month(d: chrono::NaiveDate) -> String {
    trf!("{}. {}", "{} {}", d.day(), month_short(d.month0()))
}

/// model.ts formatDue: heute / morgen / gestern / "3 T. überfällig" / "Fr., 11. Dez." (within a week) / "11. Dez.".
pub fn format_due(iso: &str) -> String {
    let (Some(date), Some(d)) = (parse_iso(iso), days_until(iso)) else { return iso.to_string() };
    match d {
        0 => tr!("heute", "today").into(),
        1 => tr!("morgen", "tomorrow").into(),
        -1 => tr!("gestern", "yesterday").into(),
        d if d < 0 => trf!("{} T. überfällig", "{}d overdue", -d),
        d if d < 7 => format!("{}, {}", weekday_short(date), format_day_month(date)),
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
    format!("{} {}", format_day_month(t.date_naive()), t.year())
}

/// DatePicker.tsx label: "Mo., 7. Dez." (with the year when it is not this year), optionally ", 09:00".
pub fn picker_label(date: chrono::NaiveDate, time: Option<&str>) -> String {
    use chrono::Datelike;
    let this_year = chrono::Local::now().year();
    let mut s = format!("{}, {}", weekday_short(date), format_day_month(date));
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
    tr!(["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."], ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"])[date.weekday().num_days_from_monday() as usize]
}

/// "Dezember 2026".
pub fn month_label(year: i32, month0: u32) -> String {
    let names = tr!(
        ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
    );
    format!("{} {year}", names[month0.min(11) as usize])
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
