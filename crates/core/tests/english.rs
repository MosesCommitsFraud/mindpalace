//! The language is one value for the whole process, so English gets a test binary of its own (one test: no races).

use mindpalace_core::i18n::{Lang, decimal, set_lang};
use mindpalace_core::settings::Settings;
use mindpalace_core::{ai, time, usage_limits};

#[test]
fn speaks_english() {
    let mut s = Settings::default();
    s.set("/language", serde_json::json!("en"));
    assert_eq!(s.language(), Lang::En);
    set_lang(s.language());

    assert_eq!(decimal(1.5), "1.5");
    assert_eq!(time::format_day_month(chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap()), "3 Dec");
    assert!(ai::output_language().contains("Englisch"), "the AI writes in the app's language");
    assert!(!usage_limits::empty_text().contains("Keine"));
    let chat = mindpalace_core::chat::build_chat_prompt("What is open?", "", &[], false, &Default::default());
    assert!(chat.contains("Englisch") && !chat.contains("{language}"));

    set_lang(Lang::De);
    assert_eq!(decimal(1.5), "1,5");
}
