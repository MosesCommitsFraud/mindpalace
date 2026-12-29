//! "Fragen" on the PC: asking a provider and chats.json. Prompt, evaluation and the Markdown parser are in
//! `mindpalace-palace`.

use crate::model::{ChatMessage, ChatsFile, MindpalaceData};
use crate::providers::Task;
use crate::settings::Settings;
use std::path::Path;

pub use mindpalace_palace::chat::*;

/// storage.ts saveChats: chats.json next to mindpalace.json.
pub fn save_chats(dir: &Path, chats: &ChatsFile) -> anyhow::Result<()> {
    crate::storage::write_atomic(&dir.join(crate::storage::CHATS_FILE), &chats_to_json(chats)?)
}

pub struct AskInput<'a> {
    pub question: &'a str,
    /// Earlier turns of the chat (errors left out).
    pub history: Vec<(String, String)>,
    pub include_archive: bool,
    /// Entries attached to the chat (kept in focus for follow-ups).
    pub pinned: Vec<String>,
    /// Provider picked in the composer; None = the active one.
    pub provider: Option<String>,
    /// Model and level picked in the composer (empty = the provider's settings).
    pub pick: crate::model_catalog::Pick,
}

/// chat.ts ask, minus the state handling: retrieval, prompt, provider call → the assistant message (an error
/// message on failure).
pub fn answer(s: &Settings, data: &MindpalaceData, input: &AskInput) -> ChatMessage {
    let prompt = question_prompt(data, &Question { text: input.question, history: &input.history, include_archive: input.include_archive, pinned: &input.pinned, max_tokens: None });
    let now = crate::time::now_ms();
    match crate::run_ai::run_ai_pick(s, input.provider.as_deref(), Some(&input.pick), Task::Chat, &prompt, &chat_schema()) {
        Ok(run) => answer_message(data, &run.data, run.provider, run.model, run.duration_ms as i64),
        Err(e) => error_message(e, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::uid;

    #[test]
    fn chats_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mp-chats-{}", uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = with_question(None, "Was ist offen?", false, vec![], None);
        save_chats(&dir, &ChatsFile { chats: vec![c.clone()], ..Default::default() }).unwrap();
        let text = std::fs::read_to_string(dir.join("chats.json")).unwrap();
        assert!(text.starts_with("{\n \"version\": 1,"));
        let back = crate::storage::load_chats(&dir);
        assert_eq!(back.chats[0].title, "Was ist offen?");
        assert_eq!(back.chats[0].messages[0].role, "user");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_chat_gets_lost_on_the_way_to_the_disk() {
        let dir = std::env::temp_dir().join(format!("mindpalace-chats-{}", crate::model::uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let chats = ChatsFile { chats: (0..60).map(|i| crate::model::ChatThread { id: format!("c{i}"), ..Default::default() }).collect(), ..Default::default() };
        save_chats(&dir, &chats).unwrap();
        assert_eq!(crate::storage::load_chats(&dir).chats.len(), 60);
        std::fs::remove_dir_all(&dir).ok();
    }
}
