//! MentionMenu.tsx: "@" in the note composer opens a drawer below it to pick (or create) a person or a topic.
//! In "Fragen" the same drawer opens above the chat composer: a person goes in as "@CODE", a topic as its name,
//! an entry is attached to the question as context.
//! Typing narrows the list; ↑/↓ and Enter pick, Tab switches the tabs, Escape closes.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{Position, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::{ops, people};

const MAX_ITEMS: usize = 8;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum MentionKind {
    #[default]
    All,
    Topic,
    Person,
    /// Entries (chat only).
    Entry,
}

/// The text field the drawer belongs to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MentionField {
    /// Note composer on a page.
    Composer,
    /// "Fragen" composer.
    Chat,
}

#[derive(Clone)]
enum Item {
    Person { code: String, new: bool },
    Topic { id: String, label: String },
    NewTopic(String),
    Entry { id: String, title: String, task: bool, place: String },
}

/// "@query" right before the caret: (byte index of "@", query).
fn token_at(text: &str, caret: usize) -> Option<(usize, String)> {
    let before = text.get(..caret.min(text.len()))?;
    let at = before.rfind('@')?;
    let query = &before[at + 1..];
    if query.chars().count() > 40 || query.contains(char::is_whitespace) || query.contains('@') {
        return None;
    }
    if at > 0 && !before[..at].ends_with(char::is_whitespace) {
        return None;
    }
    Some((at, query.to_string()))
}

/// Tab order of the drawer: the chat has an extra "Einträge" tab.
fn kinds(field: MentionField) -> &'static [MentionKind] {
    match field {
        MentionField::Composer => &[MentionKind::All, MentionKind::Topic, MentionKind::Person],
        MentionField::Chat => &[MentionKind::All, MentionKind::Topic, MentionKind::Person, MentionKind::Entry],
    }
}

impl Workspace {
    fn mention_state(&self, field: MentionField) -> &Entity<TextareaState> {
        match field {
            MentionField::Composer => &self.composer,
            MentionField::Chat => &self.chat_composer,
        }
    }

    /// The open token in a composer (only while that composer has the keyboard).
    fn mention_token(&self, window: &Window, cx: &App) -> Option<(MentionField, usize, String)> {
        let fields: &[MentionField] = if self.chat_open { &[MentionField::Chat] } else { &[MentionField::Composer] };
        fields.iter().find_map(|f| {
            let state = self.mention_state(*f).read(cx);
            if !state.focus_handle(cx).is_focused(window) {
                return None;
            }
            let tok = token_at(&state.value(), state.cursor())?;
            (self.mention_dismissed != Some(tok.0)).then_some((*f, tok.0, tok.1))
        })
    }

    fn mention_items(&self, field: MentionField, query: &str) -> Vec<Item> {
        let q = query.to_lowercase();
        let chat = field == MentionField::Chat;
        let kind = if !chat && self.mention_kind == MentionKind::Entry { MentionKind::All } else { self.mention_kind };
        let keys = |c: &str| {
            let mut k = vec![c.to_lowercase()];
            if let Some(i) = self.data.assignee_info.get(c) {
                k.push(i.name.to_lowercase());
                k.extend(i.aliases.iter().map(|a| a.to_lowercase()));
            }
            if self.data.me.as_deref() == Some(c) {
                k.push("ich".into());
            }
            k
        };
        let mut people: Vec<&String> = self.data.assignees.iter().filter(|c| q.is_empty() || keys(c).iter().any(|k| k.contains(&q))).collect();
        people.sort_by_key(|c| (!keys(c).iter().any(|k| k.starts_with(&q)), c.to_string()));
        let mut topics: Vec<(String, String, String)> = self
            .data
            .topics
            .iter()
            .filter(|t| !t.archived)
            .map(|t| (t.id.clone(), t.name.clone(), self.data.topic_path(&t.id)))
            .filter(|(_, _, l)| q.is_empty() || l.to_lowercase().contains(&q))
            .collect();
        topics.sort_by_key(|(_, n, l)| (!n.to_lowercase().starts_with(&q), mindpalace_core::markdown::de_key(l)));
        let people = people.into_iter().map(|c| Item::Person { code: c.clone(), new: false });
        let topics = topics.into_iter().map(|(id, _, label)| Item::Topic { id, label });
        let mut out: Vec<Item> = vec![];
        if chat {
            // a few of each in "Alle", so entries show up without typing
            let entries = self.mention_entries(&q);
            let all = kind == MentionKind::All;
            if matches!(kind, MentionKind::All | MentionKind::Person) {
                out.extend(people.take(if all { 3 } else { MAX_ITEMS }));
            }
            if matches!(kind, MentionKind::All | MentionKind::Topic) {
                out.extend(topics.take(if all { 3 } else { MAX_ITEMS }));
            }
            if matches!(kind, MentionKind::All | MentionKind::Entry) {
                let room = MAX_ITEMS.saturating_sub(out.len());
                out.extend(entries.into_iter().take(room));
            }
            out.truncate(MAX_ITEMS);
            return out;
        }
        if kind != MentionKind::Topic {
            out.extend(people);
        }
        if kind != MentionKind::Person {
            out.extend(topics);
        }
        out.truncate(MAX_ITEMS);
        let raw = query.trim();
        if !raw.is_empty() {
            let known = self.data.assignees.iter().any(|a| keys(a).iter().any(|k| *k == raw.to_lowercase() || k.split_whitespace().next() == Some(&raw.to_lowercase())));
            if kind != MentionKind::Topic && people::clean_code(raw).is_ok() && !known {
                out.push(Item::Person { code: raw.to_uppercase(), new: true });
            }
            if kind != MentionKind::Person && !self.data.topics.iter().any(|t| t.name.to_lowercase() == raw.to_lowercase()) {
                out.push(Item::NewTopic(raw.to_string()));
            }
        }
        out
    }

    /// Entries for the chat drawer: title matches first, most recently edited first; archive only when the chat
    /// searches it; entries already attached are left out.
    fn mention_entries(&self, q: &str) -> Vec<Item> {
        let mut hits: Vec<&mindpalace_core::model::Entry> = self
            .data
            .entries
            .iter()
            .filter(|e| (self.chat_ui.include_archive || !e.archived) && !self.chat_ui.attached.contains(&e.id))
            .filter(|e| q.is_empty() || e.title.to_lowercase().contains(q))
            .collect();
        hits.sort_by_key(|e| (!e.title.to_lowercase().starts_with(q), std::cmp::Reverse(e.updated_at)));
        hits.into_iter()
            .take(MAX_ITEMS)
            .map(|e| Item::Entry {
                id: e.id.clone(),
                title: e.title.clone(),
                task: e.is_task(),
                place: e.topic_id.as_deref().and_then(|t| self.data.topic(t)).map(|t| t.name.clone()).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into()),
            })
            .collect()
    }

    /// Replaces "@query" with `replacement` and puts the caret after it.
    fn replace_token(&mut self, field: MentionField, start: usize, replacement: &str, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.mention_state(field).clone();
        let (text, caret) = {
            let s = state.read(cx);
            (s.value().to_string(), s.cursor())
        };
        let end = caret.min(text.len());
        let after = text[end..].strip_prefix(' ').unwrap_or(&text[end..]);
        let insert = if replacement.is_empty() { String::new() } else { format!("{replacement} ") };
        let next = format!("{}{insert}{after}", &text[..start]);
        let pos = start + insert.len();
        let head = &next[..pos];
        let line = head.matches('\n').count() as u32;
        let character = head.rsplit('\n').next().unwrap_or("").encode_utf16().count() as u32;
        state.update(cx, |s, cx| {
            s.set_value(next, window, cx);
            s.set_cursor_position(Position { line, character }, window, cx);
        });
        self.mention_index = 0;
    }

    fn pick_mention(&mut self, field: MentionField, it: Item, start: usize, window: &mut Window, cx: &mut Context<Self>) {
        match it {
            Item::Person { code, new } => {
                if new {
                    let c = code.clone();
                    self.commit(trf!("Bearbeiter {code} angelegt", "Added assignee {code}"), move |d| people::add_assignee(d, &c), cx);
                }
                self.replace_token(field, start, &format!("@{code}"), window, cx);
            }
            // in the chat a topic goes into the question by name
            Item::Topic { id, label } if field == MentionField::Chat => {
                let name = self.data.topic(&id).map(|t| t.name.clone()).unwrap_or(label);
                self.replace_token(field, start, &trf!("„{name}“", "“{name}”"), window, cx);
            }
            // a topic picked with @ becomes the composer's topic; the "@…" text goes away
            Item::Topic { id, .. } => {
                self.topic_choice = Some(id);
                self.replace_token(field, start, "", window, cx);
            }
            Item::NewTopic(name) => {
                let mut id = String::new();
                let n = name.clone();
                self.commit(trf!("Thema „{name}“ angelegt", "Added topic “{name}”"), |d| id = ops::create_topic(d, &n, None), cx);
                self.topic_choice = Some(id);
                self.replace_token(field, start, "", window, cx);
            }
            // an entry is attached to the next question (chat.ts attachEntry)
            Item::Entry { id, .. } => {
                if !self.chat_ui.attached.contains(&id) {
                    self.chat_ui.attached.push(id);
                }
                self.replace_token(field, start, "", window, cx);
            }
        }
        cx.notify();
    }

    /// Root key handler: true when the drawer used the key.
    pub fn mention_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((field, start, query)) = self.mention_token(window, cx) else { return false };
        let items = self.mention_items(field, &query);
        let n = items.len().max(1);
        let sel = self.mention_index.min(n - 1);
        let m = &ks.modifiers;
        let cycle = |k: MentionKind, dir: i32| {
            let order = kinds(field);
            let i = order.iter().position(|x| *x == k).unwrap_or(0) as i32;
            order[(i + dir).rem_euclid(order.len() as i32) as usize]
        };
        match ks.key.as_str() {
            "down" | "up" => self.mention_index = (sel as i32 + if ks.key == "down" { 1 } else { -1 }).rem_euclid(n as i32) as usize,
            "tab" => {
                self.mention_kind = cycle(self.mention_kind, if m.shift { -1 } else { 1 });
                self.mention_index = 0;
            }
            "left" | "right" if m.control => {
                self.mention_kind = cycle(self.mention_kind, if ks.key == "right" { 1 } else { -1 });
                self.mention_index = 0;
            }
            "escape" => self.mention_dismissed = Some(start),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Enter in a composer (the textarea has already inserted the newline): picks the highlighted row.
    pub fn mention_enter(&mut self, field: MentionField, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = self.mention_state(field).clone();
        let (text, caret) = {
            let s = state.read(cx);
            (s.value().to_string(), s.cursor())
        };
        if caret == 0 || text.as_bytes().get(caret - 1) != Some(&b'\n') {
            return false;
        }
        let Some((start, query)) = token_at(&text, caret - 1) else { return false };
        if self.mention_dismissed == Some(start) {
            return false;
        }
        let items = self.mention_items(field, &query);
        let Some(it) = items.get(self.mention_index.min(items.len().saturating_sub(1))).cloned() else { return false };
        // drop the newline again, then replace "@query"
        let without = format!("{}{}", &text[..caret - 1], &text[caret..]);
        let line = without[..caret - 1].matches('\n').count() as u32;
        let character = without[..caret - 1].rsplit('\n').next().unwrap_or("").encode_utf16().count() as u32;
        state.update(cx, |s, cx| {
            s.set_value(without, window, cx);
            s.set_cursor_position(Position { line, character }, window, cx);
        });
        self.pick_mention(field, it, start, window, cx);
        true
    }

    /// The drawer below the note composer.
    pub fn render_mention(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (field, start, query) = self.mention_token(window, cx).filter(|(f, ..)| *f == MentionField::Composer)?;
        Some(slide(self.mention_drawer(field, start, &query, cx), false, start).into_any_element())
    }

    /// The drawer above the chat composer (it sits at the bottom of the window).
    pub fn render_chat_mention(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (field, start, query) = self.mention_token(window, cx).filter(|(f, ..)| *f == MentionField::Chat)?;
        Some(div().absolute().left_0().right_0().bottom_full().child(slide(self.mention_drawer(field, start, &query, cx), true, start)).into_any_element())
    }

    fn mention_drawer(&self, field: MentionField, start: usize, query: &str, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let items = self.mention_items(field, query);
        let sel = self.mention_index.min(items.len().saturating_sub(1));
        let hover = t.accent;
        let kind = if field == MentionField::Composer && self.mention_kind == MentionKind::Entry { MentionKind::All } else { self.mention_kind };
        let tab = |k: MentionKind, label: &'static str, cx: &mut Context<Self>| {
            let on = kind == k;
            div()
                .id(label)
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .cursor_pointer()
                .mono()
                .t_px(11.5, 15.)
                .text_color(if on { t.foreground } else { t.faint })
                .when(on, |d| d.bg(t.accent))
                .child(label.to_uppercase())
                .on_click(cx.listener(move |ws, _, _, cx| {
                    ws.mention_kind = k;
                    ws.mention_index = 0;
                    cx.notify();
                }))
        };
        let rows: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                let (icon, label, desc) = match it {
                    Item::Person { code, new: true } => ("plus", format!("@{code}"), tr!("Als Bearbeiter anlegen", "Add as assignee").to_string()),
                    Item::Person { code, .. } => ("user-round", format!("@{code}"), self.data.assignee_info.get(code).map(|x| x.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| tr!("Bearbeiter", "Assignee").into())),
                    Item::Topic { label, .. } => ("folder", label.clone(), tr!("Thema", "Topic").into()),
                    Item::NewTopic(name) => ("plus", name.clone(), tr!("Als neues Thema anlegen", "Add as new topic").into()),
                    Item::Entry { title, task, place, .. } => (if *task { "square-check" } else { "lightbulb" }, title.clone(), place.clone()),
                };
                let item = it.clone();
                div()
                    .id(("mention", i))
                    .flex()
                    .h_8()
                    .items_center()
                    .gap_2p5()
                    .px_2p5()
                    .rounded_control()
                    .cursor_pointer()
                    .t_sm()
                    .when(i == sel, |d| d.bg(hover))
                    .hover(move |s| s.bg(hover))
                    .child(lucide(icon).size_4().flex_shrink_0().text_color(t.muted_foreground))
                    .child(div().min_w_0().truncate().medium().child(label))
                    .child(div().ml_auto().flex_shrink_0().max_w(rems(12.)).truncate().t_xs().text_color(t.muted_foreground).child(desc))
                    .on_click(cx.listener(move |ws, _, w, cx| ws.pick_mention(field, item.clone(), start, w, cx)))
                    .into_any_element()
            })
            .collect();
        let empty = match (kind, field) {
            (MentionKind::Person, MentionField::Chat) => tr!("Keine passenden Bearbeiter.", "No matching assignees."),
            (MentionKind::Topic, MentionField::Chat) => tr!("Keine passenden Themen.", "No matching topics."),
            (MentionKind::Entry, _) => tr!("Keine passenden Einträge.", "No matching entries."),
            (_, MentionField::Chat) => tr!("Nichts gefunden.", "Nothing found."),
            (MentionKind::Person, _) => tr!("Noch keine Bearbeiter. Tippe ein Kürzel, um einen anzulegen.", "No assignees yet. Type initials to create one."),
            (MentionKind::Topic, _) => tr!("Noch keine Themen. Tippe einen Namen, um eines anzulegen.", "No topics yet. Type a name to create one."),
            (MentionKind::All, _) => tr!("Tippe einen Namen oder ein Kürzel.", "Type a name or initials."),
        };
        let up = field == MentionField::Chat;
        div()
            .flex()
            .flex_col()
            .gap_1()
            .mx_3()
            .map(|d| if up { d.mb(px(-1.)).rounded_t_xl().border_b_0() } else { d.mt(px(-1.)).rounded_b_xl().border_t_0() })
            .border_1()
            .border_color(t.border)
            .bg(t.popover)
            .p_1p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_1()
                    .pb_1()
                    .child(tab(MentionKind::All, tr!("Alle", "All"), cx))
                    .child(tab(MentionKind::Topic, tr!("Themen", "Topics"), cx))
                    .child(tab(MentionKind::Person, tr!("Bearbeiter", "Assignee"), cx))
                    .when(field == MentionField::Chat, |d| d.child(tab(MentionKind::Entry, tr!("Einträge", "Entries"), cx)))
                    .child(div().ml_auto().t_xs().text_color(t.muted_foreground).child(if up { tr!("Tab wechselt, Enter fügt hinzu", "Tab switches, Enter adds") } else { tr!("Tab wechselt, Enter wählt", "Tab switches, Enter selects") })),
            )
            .when(rows.is_empty(), |d| d.child(div().px_2().pt_1().pb_2().t_xs().text_color(t.muted_foreground).child(empty)))
            .children(rows)
    }
}

/// The drawer slides out from under (or, in the chat, above) its composer.
fn slide(el: Div, up: bool, start: usize) -> impl IntoElement {
    // keyed by where the @ was typed, so every new drawer plays its entrance (also in the chat)
    el.with_animation(
        SharedString::from(format!("mention-{}-{start}", if up { "up" } else { "in" })),
        Animation::new(crate::ui::anim_ms(220)).with_easing(ease_out_quint()),
        move |el, d| el.opacity(d).relative().top(px(if up { 10. } else { -10. } * (1. - d))),
    )
}

/// Mention tokens in `text` as (byte range, tint, ink): "@CODE" of a known person in the person's colour, „Topic“
/// names of existing topics in a neutral tint.
pub fn mention_ranges(text: &str, data: &mindpalace_core::model::MindpalaceData, t: &crate::theme::Tokens) -> Vec<(std::ops::Range<usize>, Hsla, Hsla)> {
    let mut out = vec![];
    let u16_at = |byte: usize| byte;
    let bytes: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < bytes.len() {
        let (b, c) = bytes[i];
        let prev_ok = i == 0 || bytes[i - 1].1.is_whitespace() || matches!(bytes[i - 1].1, '(' | '„' | '"');
        if c == '@' && prev_ok {
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].1.is_alphanumeric() || matches!(bytes[j].1, '_' | '-')) {
                j += 1;
            }
            let end = bytes.get(j).map_or(text.len(), |x| x.0);
            let code = &text[b + 1..end];
            if !code.is_empty() && data.assignees.iter().any(|a| a.eq_ignore_ascii_case(code)) {
                let (bg, fg) = crate::entries::assignee_tint(&code.to_uppercase(), data, t);
                out.push((u16_at(b)..u16_at(end), bg, fg));
            }
            i = j;
            continue;
        }
        if c == '„' {
            if let Some(k) = bytes[i + 1..].iter().position(|x| x.1 == '“') {
                let j = i + 1 + k;
                let name = &text[bytes[i + 1].0.min(bytes[j].0)..bytes[j].0];
                if data.topics.iter().any(|tp| tp.name == name) {
                    let end = bytes[j].0 + '“'.len_utf8();
                    out.push((u16_at(b)..u16_at(end), a(t.foreground, if t.dark { 0.14 } else { 0.08 }), t.foreground));
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

impl Workspace {
    /// Tinted backgrounds behind the mention tokens of a composer (painted under its text): the field's own text
    /// layout gives the token rectangles, so they follow wrapping and scrolling.
    pub fn mention_marks(&self, state: &Entity<TextareaState>, cx: &App) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let text = state.read(cx).value().to_string();
        // the field's geometry speaks UTF-16
        let u16_at = |byte: usize| text[..byte].encode_utf16().count();
        let ranges: Vec<(std::ops::Range<usize>, Hsla)> = mention_ranges(&text, &self.data, &t).into_iter().map(|(r, bg, _)| (u16_at(r.start)..u16_at(r.end), bg)).collect();
        let state = state.clone();
        canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                if ranges.is_empty() {
                    return;
                }
                let rects: Vec<(Bounds<Pixels>, Hsla)> = state.update(cx, |st, cx| {
                    let Some(b) = st.text_bounds() else { return vec![] };
                    ranges.iter().filter_map(|(r, c)| st.bounds_for_range(r.clone(), b, window, cx).map(|rb| (rb, *c))).collect()
                });
                for (rb, c) in rects {
                    // the IME rect spans the whole line height; pad a little sideways, inset vertically
                    let r = Bounds::from_corners(point(rb.origin.x - px(2.), rb.origin.y + px(2.)), point(rb.origin.x + rb.size.width + px(2.), rb.origin.y + rb.size.height - px(1.)));
                    window.paint_quad(fill(r, c).corner_radii(px(4.)));
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

#[cfg(test)]
mod tests {
    #[::core::prelude::v1::test]
    fn mention_tokens_only_for_known_people() {
        let mut d = mindpalace_core::model::MindpalaceData::default();
        d.assignees = vec!["MH".into()];
        let t = crate::theme::Tokens::dark();
        let text = "Frag @mh und @xy, mail@mh";
        let r = super::mention_ranges(text, &d, &t);
        assert_eq!(r.len(), 1);
        assert_eq!(&text[r[0].0.clone()], "@mh");
    }

    #[::core::prelude::v1::test]
    fn token_needs_whitespace_before_at() {
        assert_eq!(super::token_at("Hallo @ms", 9), Some((6, "ms".into())));
        assert_eq!(super::token_at("@", 1), Some((0, String::new())));
        assert_eq!(super::token_at("mail@x", 6), None);
        assert_eq!(super::token_at("@ms weiter", 10), None);
    }

    #[::core::prelude::v1::test]
    fn chat_has_an_entries_tab() {
        use super::*;
        assert!(kinds(MentionField::Chat).contains(&MentionKind::Entry));
        assert!(!kinds(MentionField::Composer).contains(&MentionKind::Entry));
    }
}
