//! Everything that asks a model: notes, questions, summaries, steps, structure, merging.

use crate::keep::{AiRoute, AiSettings, Note, Proposal};
use crate::palace::{Palace, PalaceError, runtime};
use mindpalace_link::ai::{AiServer, is_safe_address};
use mindpalace_link::{LinkError, proto::ErrorCode};
use mindpalace_palace::ai::{self, Formulated};
use mindpalace_palace::chat::{self, Question};
use mindpalace_palace::hints::{self, MergeAiResult};
use mindpalace_palace::model::{Subtask, TopicSummary, uid};
use mindpalace_palace::time::{Captured, now_ms};
use mindpalace_palace::{capture, llm, search};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// The small model on the device has room for about 4000 tokens, question and answer together.
const APPLE_TOKENS: usize = 2800;
const TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ServerCheck {
    pub models: Vec<String>,
    /// The model that answered.
    pub model: String,
    /// False: works, but only with the schema in the prompt.
    pub structured: bool,
}

/// `later`: a pause or another network may help; otherwise the answer itself was unusable.
struct Failed {
    text: String,
    later: bool,
}

impl From<Failed> for PalaceError {
    fn from(f: Failed) -> Self {
        PalaceError::new(f.text)
    }
}

impl From<LinkError> for Failed {
    fn from(e: LinkError) -> Self {
        Failed { later: matches!(e, LinkError::Offline(_)) || e.code() == Some(ErrorCode::Ai), text: e.to_string() }
    }
}

const AI_KEY: &str = "ai-key";

fn server_of(s: &AiSettings, key: Option<Vec<u8>>) -> AiServer {
    AiServer { base_url: s.address.clone(), api_key: key.and_then(|k| String::from_utf8(k).ok()).unwrap_or_default(), model: s.model.clone(), schema_in_prompt: s.schema_in_prompt, ..Default::default() }
}

fn checked_address(address: &str) -> Result<(), PalaceError> {
    let base = llm::normalize_base_url(address);
    if base.is_empty() {
        return Err(PalaceError::new(tr!("Das ist keine gültige Adresse.", "This is not a valid address.")));
    }
    if !is_safe_address(&base) {
        return Err(PalaceError::new(tr!(
            "Öffentliche Adressen nur mit https://. Unverschlüsselt geht es nur im eigenen Netz.",
            "Public addresses only with https://. Unencrypted connections are for your own network only."
        )));
    }
    Ok(())
}

#[uniffi::export(async_runtime = "tokio")]
impl Palace {
    /// Whether an answer can be expected: a way is chosen, agreed to and complete.
    pub fn ai_ready(&self) -> bool {
        let i = self.lock();
        let s = &i.phone.ai;
        let agreed = s.recipient().is_none_or(|r| i.phone.agreed.contains(&r));
        match s.route {
            AiRoute::Off => false,
            AiRoute::Apple => {
                drop(i);
                self.apple.unavailable().is_none()
            }
            AiRoute::Server => agreed && !s.address.is_empty(),
            AiRoute::Gateway => agreed && i.phone.pairing.gateway.is_some() && i.phone.pairing.waiting.is_none(),
        }
    }

    /// `agreed`: the user has just confirmed that notes go to this recipient. `key`: None leaves it as it is, an
    /// empty one deletes it.
    pub fn set_ai(&self, settings: AiSettings, key: Option<String>, agreed: bool) -> Result<(), PalaceError> {
        if settings.route == AiRoute::Server {
            checked_address(&settings.address)?;
        }
        if let Some(k) = key {
            let k = k.trim();
            if !self.secrets.write(AI_KEY.into(), (!k.is_empty()).then(|| k.as_bytes().to_vec())) {
                return Err(PalaceError::new(tr!("Der API-Schlüssel lässt sich nicht im Schlüsselbund speichern.", "The API key can't be stored in the keychain.")));
            }
        }
        {
            let mut i = self.lock();
            if let (true, Some(r)) = (agreed, settings.recipient())
                && !i.phone.agreed.contains(&r)
            {
                i.phone.agreed.push(r);
            }
            i.phone.ai = settings;
        }
        self.after_change();
        self.work_on_notes();
        Ok(())
    }

    /// Whether the user still has to agree before notes go this way.
    pub fn needs_consent(&self, settings: AiSettings) -> bool {
        settings.recipient().is_some_and(|r| !self.lock().phone.agreed.contains(&r))
    }

    pub fn revoke_consent(&self) {
        {
            let mut i = self.lock();
            i.phone.agreed.clear();
            i.phone.ai.route = AiRoute::Off;
        }
        self.after_change();
    }

    pub fn has_ai_key(&self) -> bool {
        self.secrets.read(AI_KEY.into()).is_some()
    }

    /// Tries an address before it is saved: connection, model, and an answer in the needed form. Sends no notes.
    pub async fn check_server(&self, settings: AiSettings, key: Option<String>) -> Result<ServerCheck, PalaceError> {
        checked_address(&settings.address)?;
        let key = key.filter(|k| !k.is_empty()).map(String::into_bytes).or_else(|| self.secrets.read(AI_KEY.into()));
        let s = server_of(&settings, key);
        runtime()
            .spawn(async move {
                let models = s.models().await?;
                let schema = json!({ "type": "object", "properties": { "title": { "type": "string" } }, "required": ["title"], "additionalProperties": false });
                let a = s.ask("check", "Gib den Titel „Test“ zurück. / Return the title “Test”.", &schema, None, Duration::from_secs(90)).await?;
                Ok(ServerCheck { models, model: a.model, structured: a.structured })
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()))
            .map_err(PalaceError::new)
    }

    /// The models the gateway offers; the first is its default.
    pub async fn gateway_models(&self) -> Result<Vec<String>, PalaceError> {
        let link = self.link().await?;
        let (ready, default, mut models) = runtime().spawn(async move { link.ai_info().await }).await.map_err(|e| PalaceError::new(e.to_string()))??;
        if !ready {
            return Err(PalaceError::new(tr!("Am Gateway ist keine KI eingerichtet.", "No AI is set up at the gateway.")));
        }
        if !default.is_empty() {
            models.retain(|m| *m != default);
            models.insert(0, default);
        }
        Ok(models)
    }

    /// Whether speech can be turned into text: the paired gateway has a model for it.
    pub fn dictation_ready(&self) -> bool {
        let p = &self.lock().phone.pairing;
        p.dictation && p.gateway.is_some() && p.waiting.is_none()
    }

    /// Turns a recording (WAV) into text. It goes to the model at the gateway and is stored nowhere.
    pub async fn transcribe(&self, audio: Vec<u8>, language: Option<String>) -> Result<String, PalaceError> {
        let link = self.link().await?;
        // dropped together with this call, so that giving up reaches the gateway
        let text = working(async move { link.transcribe(audio, language.as_deref()).await }).await.map_err(|e| PalaceError::new(e.to_string()))??;
        Ok(text)
    }

    /// Asks a question about the whole palace. The answer appears in the state.
    pub async fn ask(&self, question: String, archive: bool) -> Result<(), PalaceError> {
        let q = question.trim().to_string();
        if q.is_empty() {
            return Ok(());
        }
        let (prompt, asked) = {
            let mut i = self.lock();
            if i.answering {
                return Ok(());
            }
            let small = i.phone.ai.route == AiRoute::Apple;
            let old = i.phone.chat.as_ref().and_then(|id| i.chats.chats.iter().find(|c| &c.id == id)).cloned();
            let history: Vec<(String, String)> =
                old.iter().flat_map(|c| &c.messages).filter(|m| m.error != Some(true)).map(|m| (m.role.clone(), m.text.clone())).collect();
            let history = if small { vec![] } else { history };
            let archive = archive || chat::mentions_archive(&q);
            let prompt = chat::question_prompt(&i.data, &Question { text: &q, history: &history, include_archive: archive, pinned: &[], max_tokens: small.then_some(1400) });
            let thread = chat::with_question(old.as_ref(), &q, archive, vec![], None);
            let id = thread.id.clone();
            i.phone.chat = Some(id.clone());
            i.chats.chats.retain(|c| c.id != id);
            i.chats.chats.insert(0, thread);
            i.answering = true;
            (prompt, id)
        };
        self.after_change();
        let started = Instant::now();
        let at = now_ms();
        // dropping the request ends it at the AI as well
        let res = tokio::select! {
            r = self.ask_model("chat", prompt, chat::chat_schema()) => Some(r),
            _ = self.stop_answer.notified() => None,
        };
        {
            let mut i = self.lock();
            let msg = res.map(|r| match r {
                Ok((v, model)) => chat::answer_message(&i.data, &v, "local".into(), Some(model), started.elapsed().as_millis() as i64),
                Err(f) => chat::error_message(f.text, at),
            });
            i.answering = false;
            if let Some(c) = i.chats.chats.iter_mut().find(|c| c.id == asked) {
                c.updated_at = now_ms();
                c.messages.extend(msg);
            }
        }
        self.after_change();
        Ok(())
    }

    /// Gives up on the answer under way. The question stays.
    pub fn stop_answer(&self) {
        self.stop_answer.notify_waiters();
    }

    /// Asks the last question of the open chat once more, in place of what came after it.
    pub async fn ask_again(&self, archive: bool) -> Result<(), PalaceError> {
        let question = {
            let mut i = self.lock();
            let i = &mut *i;
            if i.answering {
                return Ok(());
            }
            let Some(c) = i.phone.chat.as_ref().and_then(|id| i.chats.chats.iter_mut().find(|c| &c.id == id)) else { return Ok(()) };
            let Some(at) = c.messages.iter().rposition(|m| m.role == "user") else { return Ok(()) };
            let q = c.messages[at].text.clone();
            c.messages.truncate(at);
            q
        };
        self.ask(question, archive).await
    }

    /// Keeps an answer as a thought, with the question as its title. Returns the entry.
    pub fn keep_answer(&self, message: String) -> Option<String> {
        let (title, body) = {
            let i = self.lock();
            let c = i.chats.chats.iter().find(|c| c.messages.iter().any(|m| m.id == message))?;
            let m = c.messages.iter().find(|m| m.id == message)?;
            let title = |id: &str| i.data.entries.iter().find(|e| e.id == id).map(|e| e.title.clone());
            (chat::title_from(&chat::question_for(c, &message)), chat::markdown_to_plain(&m.text, title))
        };
        self.capture(crate::view::Capture { title, body, is_task: Some(false), ..Default::default() }).ok()?
    }

    /// Shows an earlier chat, or an empty one.
    pub fn open_chat(&self, id: Option<String>) {
        self.lock().phone.chat = id;
        self.after_change();
    }

    pub fn delete_chat(&self, id: String) {
        {
            let mut i = self.lock();
            i.chats.chats.retain(|c| c.id != id);
            if i.phone.chat.as_ref() == Some(&id) {
                i.phone.chat = None;
            }
        }
        self.after_change();
    }

    /// Writes the summary of a topic into it.
    pub async fn summarize_topic(&self, topic: String) -> Result<(), PalaceError> {
        let prompt = ai::build_summary_prompt(&self.lock().data, &topic);
        let (v, _) = self.ask_model("summary", prompt, ai::summary_schema()).await?;
        let text = ai::summary_text(&v);
        if text.trim().is_empty() {
            return Err(PalaceError::new(tr!("Die KI hat keine Zusammenfassung geliefert.", "The AI returned no summary.")));
        }
        self.commit(tr!("Zusammengefasst", "Summarized"), None, |d| {
            if let Some(t) = d.topics.iter_mut().find(|t| t.id == topic) {
                t.summary = Some(TopicSummary { text, at: now_ms() });
            }
        });
        Ok(())
    }

    /// Adds steps to a task. Returns how many.
    pub async fn suggest_steps(&self, id: String) -> Result<u32, PalaceError> {
        let Some((e, path)) = self.entry_and_path(&id) else { return Ok(0) };
        let (v, _) = self.ask_model("steps", ai::build_steps_prompt(&e, &path), ai::steps_schema()).await?;
        let steps = hints::new_steps(&v, &e);
        let n = steps.len() as u32;
        self.commit(tr!("Schritte ergänzt", "Steps added"), None, |d| {
            if let Some(e) = d.entries.iter_mut().find(|e| e.id == id) {
                e.subtasks.extend(steps.into_iter().map(|text| Subtask { id: uid(), text, done: false }));
                e.updated_at = now_ms();
            }
        });
        Ok(n)
    }

    /// Turns a long thought into a title, the core and its points.
    pub async fn structure(&self, id: String) -> Result<(), PalaceError> {
        let Some((e, path)) = self.entry_and_path(&id) else { return Ok(()) };
        let (v, _) = self.ask_model("structure", ai::build_structure_prompt(&e, &path), ai::structure_schema()).await?;
        let r = serde_json::from_value(v).map_err(|e| unreadable(e).text).map_err(PalaceError::new)?;
        self.commit(tr!("Strukturiert", "Structured"), None, |d| {
            // edited meanwhile: the user's version wins
            if let Some(x) = d.entries.iter_mut().find(|x| x.id == id && x.updated_at == e.updated_at) {
                hints::apply_structure(x, &r, now_ms());
            }
        });
        Ok(())
    }

    /// Makes one entry of two; the AI words it if there is one. The other goes to the trash.
    pub async fn merge_entries(&self, a: String, b: String) -> Result<(), PalaceError> {
        let Some(((x, path), (y, _))) = self.entry_and_path(&a).zip(self.entry_and_path(&b)) else { return Ok(()) };
        let (target, source) = hints::merge_order(&x, &y);
        let worded: Option<MergeAiResult> = if self.ai_ready() {
            let (v, _) = self.ask_model("merge", ai::build_merge_prompt(target, source, &path), ai::merge_schema()).await?;
            serde_json::from_value(v).ok()
        } else {
            None
        };
        let merged = hints::merge_patch(target, source, worded.as_ref(), now_ms());
        self.commit(tr!("Zusammengeführt", "Merged"), None, |d| {
            let same = |e: &mindpalace_palace::model::Entry| d.entries.iter().any(|x| x.id == e.id && x.updated_at == e.updated_at);
            if same(target) && same(source) {
                hints::apply_merge(d, merged, &source.id, now_ms());
            }
        });
        Ok(())
    }

    /// Works through the notes that still wait for the AI: after capturing, when the app opens, when the network
    /// comes back.
    pub fn work_on_notes(&self) {
        if self.lock().phone.notes.is_empty() {
            return;
        }
        let this = self.this.clone();
        runtime().spawn(async move {
            let Some(p) = this.upgrade() else { return };
            // whoever is at it takes the new ones along
            let Ok(_one) = p.queue.try_lock() else { return };
            let mut tried = vec![];
            while p.ai_ready() {
                let Some(n) = p.lock().phone.notes.iter().find(|n| !tried.contains(&n.entry)).cloned() else { break };
                tried.push(n.entry.clone());
                p.lock().working = Some(n.entry.clone());
                p.observer.changed();
                let later = p.write_up(&n).await;
                p.lock().working = None;
                p.after_change();
                if later {
                    break;
                }
            }
        });
    }
}

/// Runs on the core's own threads and ends with whoever waits for it.
async fn working<T: Send + 'static>(f: impl Future<Output = T> + Send + 'static) -> Result<T, tokio::task::JoinError> {
    struct Ends<T>(tokio::task::JoinHandle<T>);
    impl<T> Drop for Ends<T> {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let mut w = Ends(runtime().spawn(f));
    (&mut w.0).await
}

fn unreadable(e: impl std::fmt::Display) -> Failed {
    Failed { text: trf!("Antwort der KI unlesbar: {e}", "Couldn't read the AI's answer: {e}"), later: false }
}

impl Palace {
    fn entry_and_path(&self, id: &str) -> Option<(mindpalace_palace::model::Entry, String)> {
        let i = self.lock();
        let e = i.data.entries.iter().find(|e| e.id == id)?.clone();
        let path = e.topic_id.as_deref().map(|t| i.data.topic_path(t)).unwrap_or_default();
        Some((e, path))
    }

    /// The answer and the model that gave it.
    async fn ask_model(&self, task: &'static str, prompt: String, schema: Value) -> Result<(Value, String), Failed> {
        if !self.ai_ready() {
            return Err(Failed { text: tr!("Es ist keine KI eingerichtet.", "No AI is set up.").into(), later: true });
        }
        let s = self.lock().phone.ai.clone();
        match s.route {
            AiRoute::Off => unreachable!("checked above"),
            AiRoute::Apple => {
                if search::estimate_tokens(&prompt) > APPLE_TOKENS {
                    return Err(Failed { text: tr!("Das ist zu viel Text für das Modell auf dem iPhone. Ein eigener Server schafft mehr.", "This is too much text for the model on the iPhone. A server of your own can take more.").into(), later: false });
                }
                let text = self.apple.ask(prompt, schema.to_string()).await.map_err(|e| Failed { text: e.to_string(), later: false })?;
                Ok((llm::extract_json(&text).map_err(unreadable)?, "Apple".into()))
            }
            AiRoute::Server => {
                let server = server_of(&s, self.secrets.read(AI_KEY.into()));
                let a = working(async move { server.ask(task, &prompt, &schema, None, TIMEOUT).await }).await.map_err(unreadable)?.map_err(|text| Failed { text, later: true })?;
                Ok((a.data, a.model))
            }
            AiRoute::Gateway => {
                let link = self.link().await.map_err(|e| Failed { text: e.to_string(), later: true })?;
                let model = Some(s.gateway_model).filter(|m| !m.is_empty());
                let (json, used) = working(async move { link.ai(task, &prompt, &schema.to_string(), model.as_deref()).await }).await.map_err(unreadable)??;
                Ok((serde_json::from_str(&json).map_err(unreadable)?, used.unwrap_or_default()))
            }
        }
    }

    /// Returns whether it is worth stopping here and trying again later.
    async fn write_up(&self, n: &Note) -> bool {
        let untouched = |p: &Palace| p.lock().data.entries.iter().any(|e| e.id == n.entry && e.updated_at == n.saved_at && !e.archived);
        let drop_note = |p: &Palace| p.lock().phone.notes.retain(|x| x.entry != n.entry);
        if !untouched(self) {
            drop_note(self);
            return false;
        }
        let captured = Captured::new(n.captured_ms, n.utc_offset).unwrap_or_else(Captured::now);
        let prompt = ai::build_formulate_prompt(&n.text, &self.lock().data, n.chosen.topic.as_deref(), captured);
        let answer = self.ask_model("formulate", prompt, ai::formulate_schema()).await;
        let answer = answer.and_then(|(v, _)| serde_json::from_value::<Formulated>(v).map_err(unreadable));
        let drafts = answer.and_then(|a| {
            let mut d = capture::formulated_drafts(&self.lock().data, a, &n.text, n.chosen.wanted_kind(), n.chosen.topic.as_deref());
            if d.is_empty() {
                return Err(Failed { text: tr!("Die KI hat keinen Eintrag geliefert.", "The AI returned no entry.").into(), later: false });
            }
            n.chosen.over(&mut d[0]);
            Ok(d)
        });
        let drafts = match drafts {
            Ok(d) => d,
            Err(f) => {
                if let Some(x) = self.lock().phone.notes.iter_mut().find(|x| x.entry == n.entry) {
                    x.error = Some(f.text);
                }
                return f.later;
            }
        };
        drop_note(self);
        // edited, moved or deleted in the meantime: the user's version wins
        if !untouched(self) {
            return false;
        }
        let Some(before) = self.lock().data.entries.iter().find(|e| e.id == n.entry).cloned() else { return false };
        let time = self.lock().reminder_time();
        let (added, new_topics) = self.commit(tr!("Ausformuliert", "Written up"), None, |d| {
            let known: HashSet<String> = d.topics.iter().map(|t| t.id.clone()).collect();
            let added = capture::apply_drafts(d, &n.entry, drafts, &n.text, &time);
            if let Some(e) = d.entries.iter_mut().find(|e| e.id == n.entry) {
                if n.chosen.topic.is_some() {
                    e.topic_id = n.chosen.topic.clone();
                }
                if n.chosen.remind_at.is_some() {
                    e.remind_at = n.chosen.remind_at;
                }
                if let Some(p) = n.chosen.priority {
                    e.priority = p;
                    e.urgent = p == 4;
                }
            }
            (added, d.topics.iter().filter(|t| !known.contains(&t.id)).map(|t| t.id.clone()).collect())
        });
        let mut i = self.lock();
        i.phone.proposals.retain(|p| p.entry != n.entry);
        i.phone.proposals.push(Proposal { entry: n.entry.clone(), before, added, new_topics });
        false
    }
}
