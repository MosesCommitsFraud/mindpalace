//! Which reminders this PC has already shown (`reminders.json`). The schedule and the labels are in
//! `mindpalace-palace`.

pub use mindpalace_palace::reminders::*;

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
