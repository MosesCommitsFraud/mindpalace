//! Asks a "Fragen" question from the command line (for testing retrieval + providers without the UI):
//! `MINDPALACE_USER_DATA=… cargo run -p mindpalace-core --example chat_ask -- [provider] "Frage"`.

use mindpalace_core::{chat, settings::Settings, storage};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let question = args.pop().unwrap_or_else(|| "Was ist offen?".into());
    let provider = args.pop();
    let s = Settings::load();
    let dir = s.data_dir().expect("no data folder");
    let data = storage::load(&dir).expect("load").unwrap_or_default();
    let started = std::time::Instant::now();
    let m = chat::answer(&s, &data, &chat::AskInput { question: &question, history: vec![], include_archive: false, pinned: vec![], provider, pick: Default::default() });
    println!("error={:?} provider={:?} model={:?} {:?}\n{}\ncitations={:?}", m.error, m.provider, m.model, started.elapsed(), m.text, m.citations);
}
