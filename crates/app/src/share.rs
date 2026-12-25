//! Self-contained links. Only the visible content travels, never local IDs, people or original notes.
use crate::history::ToastKind;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use gpui_kit::*;
use mindpalace_core::capture::{Draft, add_drafts};
use mindpalace_core::model::{Entry, EntryKind};
use serde::{Deserialize, Serialize};
use std::io::Write;

const PREFIX: &str = "mindpalace://entry/v1/";
const MAX_LINK: usize = 8000;
const MAX_JSON: usize = 65536;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SharedEntry {
    kind: EntryKind,
    title: String,
    body: String,
    items: Vec<String>,
    due: String,
    priority: u8,
}

fn encode(e: &Entry) -> Option<String> {
    let task = e.is_task();
    let data = SharedEntry {
        kind: e.kind,
        title: e.title.clone(),
        body: e.body.clone(),
        items: if task {
            e.subtasks.iter().map(|s| s.text.clone()).collect()
        } else {
            e.bullets.clone()
        },
        due: if task { e.due.clone().unwrap_or_default() } else { String::new() },
        priority: if task { e.priority.min(4) } else { 0 },
    };
    let bytes = serde_json::to_vec(&data).ok()?;
    if bytes.len() > MAX_JSON {
        return None;
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(&bytes).ok()?;
    let link = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(z.finish().ok()?));
    (link.len() <= MAX_LINK).then_some(link)
}

/// Mail clients may enclose links in angle brackets or append punctuation.
pub fn clipboard_link(text: &str) -> Option<&str> {
    let start = text.find("mindpalace:")?;
    let link = text[start..].split_whitespace().next()?;
    Some(link.trim_end_matches(['>', ')', ']', '.', ',', ';', '!', '"', '”']))
}

fn decode(link: &str) -> Option<Draft> {
    if link.len() > MAX_LINK {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(link.strip_prefix(PREFIX)?).ok()?;
    let mut json = Vec::with_capacity(MAX_JSON + 1);
    let mut z = Decompress::new(true);
    if z.decompress_vec(&bytes, &mut json, FlushDecompress::Finish).ok()? != Status::StreamEnd
        || z.total_in() != bytes.len() as u64
        || json.len() > MAX_JSON
    {
        return None;
    }
    let data: SharedEntry = serde_json::from_slice(&json).ok()?;
    if data.title.trim().is_empty()
        || data.priority > 4
        || (!data.due.is_empty() && (data.due.len() != 10 || chrono::NaiveDate::parse_from_str(&data.due, "%Y-%m-%d").is_err()))
    {
        return None;
    }
    let (bullets, subtasks) = match data.kind {
        EntryKind::Aufgabe => (vec![], data.items),
        EntryKind::Gedanke => (data.items, vec![]),
    };
    Some(Draft {
        kind: data.kind,
        title: data.title,
        body: data.body,
        bullets,
        subtasks,
        topic_path: String::new(),
        due: data.due,
        priority: data.priority,
        urgent: data.priority == 4,
        assignees: vec![],
        recurrence: None,
    })
}

impl Workspace {
    pub fn copy_link(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(entry) = self.data.entries.iter().find(|e| e.id == id) else {
            return;
        };
        let message = if let Some(link) = encode(entry) {
            cx.write_to_clipboard(ClipboardItem::new_string(link));
            tr!(
                "Link kopiert. Alle mit dem Link können den Eintrag lesen.",
                "Link copied. Anyone with the link can read the entry."
            )
        } else {
            tr!("Eintrag zu groß für einen Link.", "Entry too large for a link.")
        };
        self.show_toast(message, ToastKind::Plain, cx);
    }

    pub fn receive_link(&mut self, link: &str, cx: &mut Context<Self>) {
        let Some(mut draft) = decode(link) else {
            self.show_toast(
                tr!(
                    "Mindpalace-Link ungültig oder unvollständig.",
                    "Invalid or incomplete Mindpalace link."
                ),
                ToastKind::Plain,
                cx,
            );
            return;
        };
        if let Some(id) = self.selected_topic() {
            draft.topic_path = self.data.topic_path(id);
        }
        self.incoming.push_back(draft);
        cx.notify();
    }

    pub fn render_shared(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.shared.as_ref()?;
        let t = cx.tokens().clone();
        let mut topics: Vec<_> = self
            .data
            .topics
            .iter()
            .filter(|t| !t.archived)
            .map(|t| self.data.topic_path(&t.id))
            .collect();
        topics.sort_by_key(|p| mindpalace_core::markdown::de_key(p));
        let card = div()
            .id("shared-entry")
            .occlude()
            .flex()
            .flex_col()
            .w(rems(42.))
            .max_w(relative(0.94))
            .max_h(relative(0.9))
            .rounded(px(12.))
            .border_1()
            .border_color(modal_border(&t))
            .bg(t.popover)
            .shadow(modal_shadow(&t))
            .child(
                div()
                    .px_4()
                    .pt_4()
                    .t_base()
                    .semibold()
                    .child(tr!("Geteilter Eintrag", "Shared entry")),
            )
            .child(
                div()
                    .id("share-scroll")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.render_draft_form(form, &topics, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .p_3()
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        button("share-cancel", BtnVariant::Ghost, BtnSize::Sm, cx)
                            .child(tr!("Abbrechen", "Cancel"))
                            .on_click(cx.listener(|ws, _, window, cx| {
                                ws.shared = None;
                                window.focus(&ws.focus, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        button("share-add", BtnVariant::Primary, BtnSize::Sm, cx)
                            .child(lucide("plus").size_4())
                            .child(tr!("Hinzufügen", "Add"))
                            .on_click(cx.listener(|ws, _, window, cx| {
                                let Some(form) = ws.shared.as_ref() else { return };
                                if !form.title_ok(cx) {
                                    form.title.update(cx, |s, cx| s.focus(window, cx));
                                    return;
                                }
                                let draft = form.to_draft(cx);
                                let time = ws.settings.default_reminder_time().to_string();
                                ws.shared = None;
                                window.focus(&ws.focus, cx);
                                ws.commit_toast(
                                    trf!("„{}“ hinzugefügt", "Added “{}”", draft.title),
                                    move |d| {
                                        add_drafts(d, &[draft], "", &time);
                                    },
                                    cx,
                                );
                            })),
                    ),
            );
        Some(
            div()
                .id("share-overlay")
                .occlude()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0., 0., 0., if t.dark { 0.45 } else { 0.18 }))
                .child(card)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, EntryKind, MAX_JSON, MAX_LINK, PREFIX, add_drafts, clipboard_link, decode, encode};
    use mindpalace_core::model::{MindpalaceData, Subtask};

    #[test]
    fn task_is_an_independent_open_copy() {
        let entry = Entry {
            id: "local".into(),
            title: "Prüfen 🔍".into(),
            kind: EntryKind::Aufgabe,
            body: "A & B\nhttps://example.org".into(),
            priority: 3,
            due: Some("2027-01-27".into()),
            subtasks: vec![Subtask {
                id: "old".into(),
                text: "Test".into(),
                done: true,
            }],
            done: true,
            original: "Private".into(),
            assignee: Some("TB".into()),
            topic_id: Some("private".into()),
            ..Default::default()
        };
        let link = encode(&entry).unwrap();
        let mut clean = entry.clone();
        clean.original.clear();
        clean.set_who(Vec::<String>::new());
        clean.topic_id = None;
        clean.id.clear();
        assert_eq!(encode(&clean).unwrap(), link);
        let draft = decode(&link).unwrap();
        assert!(draft.topic_path.is_empty());
        let mut data = MindpalaceData::default();
        add_drafts(&mut data, &[draft], "", "");
        let copy = &data.entries[0];
        assert_eq!(copy.title, entry.title);
        assert_eq!(copy.body, entry.body);
        assert_eq!(copy.due, entry.due);
        assert_eq!(copy.priority, 3);
        assert_ne!(copy.id, entry.id);
        assert_ne!(copy.subtasks[0].id, "old");
        assert_eq!(copy.subtasks[0].text, "Test");
        assert!(!copy.done && !copy.subtasks[0].done && copy.assignee.is_none());
    }

    #[test]
    fn thought_and_invalid_links() {
        let mut e = Entry {
            title: "Idea".into(),
            bullets: vec!["one".into(), "two".into()],
            ..Default::default()
        };
        let link = encode(&e).unwrap();
        assert_eq!(clipboard_link(&format!("Mail: <{link}>. More")), Some(link.as_str()));
        assert_eq!(clipboard_link("https://example.org"), None);
        assert_eq!(decode(&link).unwrap().bullets, e.bullets);
        assert!(decode(&link[..link.len() - 2]).is_none());
        assert!(decode(&link.replace("/v1/", "/v2/")).is_none());
        assert!(decode(&format!("{PREFIX}!!!")).is_none());
        assert!(decode(&format!("{PREFIX}{}", "a".repeat(MAX_LINK))).is_none());
        e.body = "x".repeat(MAX_JSON);
        assert!(encode(&e).is_none());

        // A short link may expand far beyond the maximum permitted size.
        use base64::Engine;
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&vec![b'x'; MAX_JSON * 4]).unwrap();
        let compressed = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(z.finish().unwrap());
        assert!(decode(&format!("{PREFIX}{compressed}")).is_none());
    }
}
