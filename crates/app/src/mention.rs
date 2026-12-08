//! MentionMenu.tsx: "@" in the note composer opens a drawer below it to pick (or create) a person or a topic.
//! Typing narrows the list; ↑/↓ and Enter pick, Tab switches "Alle / Themen / Bearbeiter", Escape closes.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::Position;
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
}

#[derive(Clone)]
enum Item {
    Person { code: String, new: bool },
    Topic { id: String, label: String },
    NewTopic(String),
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

impl Workspace {
    /// The open token in the composer (only while the composer has the keyboard).
    fn mention_token(&self, window: &Window, cx: &App) -> Option<(usize, String)> {
        let state = self.composer.read(cx);
        if !state.focus_handle(cx).is_focused(window) {
            return None;
        }
        let tok = token_at(&state.value(), state.cursor())?;
        (self.mention_dismissed != Some(tok.0)).then_some(tok)
    }

    fn mention_items(&self, query: &str) -> Vec<Item> {
        let q = query.to_lowercase();
        let keys = |c: &str| {
            let mut k = vec![c.to_lowercase()];
            if let Some(i) = self.data.assignee_info.get(c) {
                k.push(i.name.to_lowercase());
                k.extend(i.aliases.iter().map(|a| a.to_lowercase()));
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
        let mut out = vec![];
        if self.mention_kind != MentionKind::Topic {
            out.extend(people.into_iter().map(|c| Item::Person { code: c.clone(), new: false }));
        }
        if self.mention_kind != MentionKind::Person {
            out.extend(topics.into_iter().map(|(id, _, label)| Item::Topic { id, label }));
        }
        out.truncate(MAX_ITEMS);
        let raw = query.trim();
        if !raw.is_empty() {
            let known = self.data.assignees.iter().any(|a| keys(a).iter().any(|k| *k == raw.to_lowercase() || k.split_whitespace().next() == Some(&raw.to_lowercase())));
            if self.mention_kind != MentionKind::Topic && people::clean_code(raw).is_ok() && !known {
                out.push(Item::Person { code: raw.to_uppercase(), new: true });
            }
            if self.mention_kind != MentionKind::Person && !self.data.topics.iter().any(|t| t.name.to_lowercase() == raw.to_lowercase()) {
                out.push(Item::NewTopic(raw.to_string()));
            }
        }
        out
    }

    /// Replaces "@query" with `replacement` and puts the caret after it.
    fn replace_token(&mut self, start: usize, replacement: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, caret) = {
            let s = self.composer.read(cx);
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
        self.composer.update(cx, |s, cx| {
            s.set_value(next, window, cx);
            s.set_cursor_position(Position { line, character }, window, cx);
        });
        self.mention_index = 0;
    }

    fn pick_mention(&mut self, it: Item, start: usize, window: &mut Window, cx: &mut Context<Self>) {
        match it {
            Item::Person { code, new } => {
                if new {
                    let c = code.clone();
                    self.commit(format!("Bearbeiter {code} angelegt"), move |d| people::add_assignee(d, &c), cx);
                }
                self.replace_token(start, &format!("@{code}"), window, cx);
            }
            // a topic picked with @ becomes the composer's topic; the "@…" text goes away
            Item::Topic { id, .. } => {
                self.topic_choice = Some(id);
                self.replace_token(start, "", window, cx);
            }
            Item::NewTopic(name) => {
                let mut id = String::new();
                let n = name.clone();
                self.commit(format!("Thema „{name}“ angelegt"), |d| id = ops::create_topic(d, &n, None), cx);
                self.topic_choice = Some(id);
                self.replace_token(start, "", window, cx);
            }
        }
        cx.notify();
    }

    /// Root key handler: true when the drawer used the key.
    pub fn mention_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((start, query)) = self.mention_token(window, cx) else { return false };
        let items = self.mention_items(&query);
        let n = items.len().max(1);
        let sel = self.mention_index.min(n - 1);
        let m = &ks.modifiers;
        let cycle = |k: MentionKind, dir: i32| {
            let order = [MentionKind::All, MentionKind::Topic, MentionKind::Person];
            let i = order.iter().position(|x| *x == k).unwrap_or(0) as i32;
            order[(i + dir).rem_euclid(3) as usize]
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

    /// Enter in the composer (the textarea has already inserted the newline): picks the highlighted row.
    pub fn mention_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (text, caret) = {
            let s = self.composer.read(cx);
            (s.value().to_string(), s.cursor())
        };
        if caret == 0 || text.as_bytes().get(caret - 1) != Some(&b'\n') {
            return false;
        }
        let Some((start, query)) = token_at(&text, caret - 1) else { return false };
        if self.mention_dismissed == Some(start) {
            return false;
        }
        let items = self.mention_items(&query);
        let Some(it) = items.get(self.mention_index.min(items.len().saturating_sub(1))).cloned() else { return false };
        // drop the newline again, then replace "@query"
        let without = format!("{}{}", &text[..caret - 1], &text[caret..]);
        let line = without[..caret - 1].matches('\n').count() as u32;
        let character = without[..caret - 1].rsplit('\n').next().unwrap_or("").encode_utf16().count() as u32;
        self.composer.update(cx, |s, cx| {
            s.set_value(without, window, cx);
            s.set_cursor_position(Position { line, character }, window, cx);
        });
        self.pick_mention(it, start, window, cx);
        true
    }

    /// The drawer below the composer.
    pub fn render_mention(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (start, query) = self.mention_token(window, cx)?;
        let t = cx.tokens().clone();
        let items = self.mention_items(&query);
        let sel = self.mention_index.min(items.len().saturating_sub(1));
        let hover = t.accent;
        let tab = |k: MentionKind, label: &'static str, cx: &mut Context<Self>| {
            let on = self.mention_kind == k;
            div()
                .id(label)
                .px_2()
                .py_0p5()
                .rounded_md()
                .cursor_pointer()
                .t_xs()
                .medium()
                .text_color(if on { t.foreground } else { t.muted_foreground })
                .when(on, |d| d.bg(t.accent))
                .child(label)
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
                    Item::Person { code, new: true } => ("plus", format!("@{code}"), "Als Bearbeiter anlegen".to_string()),
                    Item::Person { code, .. } => ("user-round", format!("@{code}"), self.data.assignee_info.get(code).map(|x| x.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Bearbeiter".into())),
                    Item::Topic { label, .. } => ("folder", label.clone(), "Thema".into()),
                    Item::NewTopic(name) => ("plus", name.clone(), "Als neues Thema anlegen".into()),
                };
                let item = it.clone();
                div()
                    .id(("mention", i))
                    .flex()
                    .h_8()
                    .items_center()
                    .gap_2p5()
                    .px_2p5()
                    .rounded_md()
                    .cursor_pointer()
                    .t_sm()
                    .when(i == sel, |d| d.bg(hover))
                    .hover(move |s| s.bg(hover))
                    .child(lucide(icon).size_4().flex_shrink_0().text_color(t.muted_foreground))
                    .child(div().min_w_0().truncate().medium().child(label))
                    .child(div().ml_auto().flex_shrink_0().t_xs().text_color(t.muted_foreground).child(desc))
                    .on_click(cx.listener(move |ws, _, w, cx| ws.pick_mention(item.clone(), start, w, cx)))
                    .into_any_element()
            })
            .collect();
        let empty = match self.mention_kind {
            MentionKind::Person => "Noch keine Bearbeiter. Tippe ein Kürzel, um einen anzulegen.",
            MentionKind::Topic => "Noch keine Themen. Tippe einen Namen, um eines anzulegen.",
            MentionKind::All => "Tippe einen Namen oder ein Kürzel.",
        };
        Some(
            slide_down(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .mx_3()
                    .mt(px(-1.))
                    .rounded_b_xl()
                    .border_1()
                    .border_t_0()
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
                            .child(tab(MentionKind::All, "Alle", cx))
                            .child(tab(MentionKind::Topic, "Themen", cx))
                            .child(tab(MentionKind::Person, "Bearbeiter", cx))
                            .child(div().ml_auto().t_xs().text_color(t.muted_foreground).child("Tab wechselt, Enter wählt")),
                    )
                    .when(rows.is_empty(), |d| d.child(div().px_2().pt_1().pb_2().t_xs().text_color(t.muted_foreground).child(empty)))
                    .children(rows),
            )
            .into_any_element(),
        )
    }
}

/// The drawer slides out from under the composer.
fn slide_down(el: Div) -> impl IntoElement {
    el.with_animation("mention-in", Animation::new(std::time::Duration::from_millis(140)).with_easing(ease_out_quint()), |el, d| el.opacity(d).mt(px(-8. * (1. - d))))
}

#[cfg(test)]
mod tests {
    #[::core::prelude::v1::test]
    fn token_needs_whitespace_before_at() {
        assert_eq!(super::token_at("Hallo @ms", 9), Some((6, "ms".into())));
        assert_eq!(super::token_at("@", 1), Some((0, String::new())));
        assert_eq!(super::token_at("mail@x", 6), None);
        assert_eq!(super::token_at("@ms weiter", 10), None);
    }
}
