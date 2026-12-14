//! A Linear-style command palette: a centred field with a filtered list. Used for "Thema ändern …",
//! "Verknüpfen …", "Unteraufgabe" and Ctrl+K (jump to a topic, view or entry).

use crate::state::Selection;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::ops;
use std::rc::Rc;

#[derive(Clone, PartialEq)]
pub enum Palette {
    /// Ctrl+K: topics, views and entries.
    Jump,
    MoveEntry(String),
    LinkEntry(String),
    AddSubtask(String),
    /// Pick the icon of a topic.
    IconPick(String),
}

type Action = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

pub struct Item {
    icon: &'static str,
    label: String,
    detail: Option<String>,
    checked: bool,
    action: Action,
}

fn item(icon: &'static str, label: impl Into<String>, action: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static) -> Item {
    Item { icon, label: label.into(), detail: None, checked: false, action: Rc::new(action) }
}

fn matches(q: &str, hay: &str) -> bool {
    let hay = mindpalace_core::markdown::de_key(hay);
    mindpalace_core::markdown::de_key(q).split_whitespace().all(|w| hay.contains(w))
}

impl Workspace {
    pub fn open_palette(&mut self, p: Palette, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = match &p {
            Palette::Jump => tr!("Springe zu Thema, Ansicht oder Eintrag …", "Jump to a topic, view or entry …"),
            Palette::MoveEntry(_) => tr!("Thema suchen …", "Search topics …"),
            Palette::LinkEntry(_) => tr!("Eintrag suchen …", "Search entries …"),
            Palette::AddSubtask(_) => tr!("Neue Unteraufgabe, Enter fügt hinzu", "New subtask, Enter adds it"),
            Palette::IconPick(_) => tr!("Symbol suchen, z. B. Geld, Auto, Haus …", "Search icons, e.g. money, car, house …"),
        };
        self.palette = Some(p);
        self.palette_index = 0;
        self.palette_input.update(cx, |s, cx| {
            s.set_placeholder(placeholder, window, cx);
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn palette_items(&self, q: &str) -> Vec<Item> {
        let Some(p) = &self.palette else { return vec![] };
        let mut topics: Vec<(String, String)> = self.data.topics.iter().filter(|t| !t.archived).map(|t| (t.id.clone(), self.data.topic_path(&t.id))).collect();
        topics.sort_by_key(|(_, p)| mindpalace_core::markdown::de_key(p));
        let mut out = vec![];
        match p {
            Palette::Jump => {
                for (label, icon, sel) in [
                    (tr!("Alle Einträge", "All entries"), "layers", Selection::All),
                    (tr!("Unsortiert", "Unsorted"), "inbox", Selection::Unsorted),
                    (tr!("Bearbeiter", "Assignees"), "circle-user-round", Selection::People),
                    (tr!("Archiv", "Archive"), "archive", Selection::Archive(None)),
                    (tr!("Papierkorb", "Trash"), "trash", Selection::Trash),
                ] {
                    if matches(q, label) {
                        out.push(item(icon, label, move |ws, w, cx| {
                            ws.close_palette(w, cx);
                            ws.select(sel.clone(), cx);
                        }));
                    }
                }
                for (id, path) in topics.iter().filter(|(_, p)| matches(q, p)) {
                    let id = id.clone();
                    out.push(item("folder", path.clone(), move |ws, w, cx| {
                        ws.close_palette(w, cx);
                        ws.ui.tree_open.insert(id.clone());
                        ws.select(Selection::Topic(id.clone()), cx);
                    }));
                }
                if !q.trim().is_empty() {
                    for e in self.data.entries.iter().filter(|e| !e.archived && crate::history::matches_search(e, q)).take(30) {
                        let (eid, tid) = (e.id.clone(), e.topic_id.clone());
                        let mut it = item(if e.is_task() { "square-check" } else { "lightbulb" }, e.title.clone(), move |ws, w, cx| {
                            ws.close_palette(w, cx);
                            ws.select(tid.clone().map(Selection::Topic).unwrap_or(Selection::Unsorted), cx);
                            ws.expanded.insert(eid.clone());
                        });
                        it.detail = Some(e.topic_id.as_deref().map(|t| self.data.topic_path(t)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into()));
                        out.push(it);
                    }
                }
            }
            Palette::MoveEntry(eid) => {
                let cur = self.data.entries.iter().find(|e| &e.id == eid).and_then(|e| e.topic_id.clone());
                if matches(q, tr!("Unsortiert", "Unsorted")) {
                    let eid = eid.clone();
                    let mut it = item("inbox", tr!("Unsortiert", "Unsorted"), move |ws, w, cx| {
                        ws.close_palette(w, cx);
                        ws.move_entry(&eid, None, cx);
                    });
                    it.checked = cur.is_none();
                    out.push(it);
                }
                for (id, path) in topics.iter().filter(|(_, p)| matches(q, p)) {
                    let (eid, tid) = (eid.clone(), id.clone());
                    let mut it = item("folder", path.clone(), move |ws, w, cx| {
                        ws.close_palette(w, cx);
                        ws.move_entry(&eid, Some(&tid), cx);
                    });
                    it.checked = cur.as_deref() == Some(id.as_str());
                    out.push(it);
                }
            }
            Palette::LinkEntry(eid) => {
                let linked = self.data.entries.iter().find(|e| &e.id == eid).map(|e| e.links.clone()).unwrap_or_default();
                for e in self.data.entries.iter().filter(|e| &e.id != eid && !e.archived && (q.trim().is_empty() || crate::history::matches_search(e, q))).take(40) {
                    let (a, b) = (eid.clone(), e.id.clone());
                    let on = linked.contains(&e.id);
                    let mut it = item(if e.is_task() { "square-check" } else { "lightbulb" }, e.title.clone(), move |ws, w, cx| {
                        ws.close_palette(w, cx);
                        if on { ws.unlink_entries(&a, &b, cx) } else { ws.link_entries(&a, &b, cx) }
                    });
                    it.detail = Some(e.topic_id.as_deref().map(|t| self.data.topic_path(t)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into()));
                    it.checked = on;
                    out.push(it);
                }
            }
            Palette::IconPick(_) => {}
            // shows the task's subtasks themselves (subtasks.rs subtask_list)
            Palette::AddSubtask(_) => {}
        }
        out
    }

    /// Enter in the palette field.
    pub fn palette_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.palette_input.read(cx).value().to_string();
        if let Some(Palette::IconPick(tid)) = self.palette.clone() {
            if let Some(first) = mindpalace_core::icons::search_icons(&q).first() {
                self.set_topic_icon(&tid, Some(first), cx);
                self.close_palette(window, cx);
            }
            return;
        }
        if let Some(Palette::AddSubtask(eid)) = self.palette.clone() {
            let text = q.trim().to_string();
            if !text.is_empty() {
                self.commit(trf!("Unteraufgabe „{text}“", "Subtask “{text}”"), |d| ops::add_subtask(d, &eid, &text), cx);
                self.palette_input.update(cx, |s, cx| s.set_value("", window, cx));
            }
            return;
        }
        let items = self.palette_items(&q);
        if let Some(it) = items.get(self.palette_index.min(items.len().saturating_sub(1))) {
            let f = it.action.clone();
            f(self, window, cx);
        }
    }

    pub fn palette_move(&mut self, delta: i32, cx: &mut Context<Self>) {
        let q = self.palette_input.read(cx).value().to_string();
        let n = self.palette_items(&q).len() as i32;
        if n > 0 {
            self.palette_index = (self.palette_index as i32 + delta).rem_euclid(n) as usize;
            cx.notify();
        }
    }

    pub fn render_palette(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette.as_ref()?;
        let t = cx.tokens().clone();
        let q = self.palette_input.read(cx).value().to_string();
        let items = self.palette_items(&q);
        let sel = self.palette_index.min(items.len().saturating_sub(1));
        let title = match p {
            Palette::Jump => None,
            Palette::MoveEntry(id) | Palette::LinkEntry(id) | Palette::AddSubtask(id) => self.data.entries.iter().find(|e| &e.id == id).map(|e| e.title.clone()),
            Palette::IconPick(id) => self.data.topic(id).map(|t| t.name.clone()),
        };
        let verb = match p {
            Palette::Jump => "",
            Palette::MoveEntry(_) => tr!("Thema ändern", "Change topic"),
            Palette::LinkEntry(_) => tr!("Verknüpfen", "Link"),
            Palette::AddSubtask(_) => tr!("Unteraufgaben", "Subtasks"),
            Palette::IconPick(_) => tr!("Symbol", "Icon"),
        };
        let hover = t.accent;
        let list = div().id("palette-list").flex().flex_col().max_h(rems(24.)).overflow_y_scroll().p_1().children(items.into_iter().enumerate().map(|(i, it)| {
            let f = it.action.clone();
            div()
                .id(("pal", i))
                .flex()
                .min_h(px(34.))
                .items_center()
                .gap_2p5()
                .px_2p5()
                .rounded_control()
                .cursor_pointer()
                .t_sm()
                .when(i == sel, |d| d.bg(hover))
                .hover(move |s| s.bg(hover))
                .child(lucide(it.icon).size_4().flex_shrink_0().text_color(t.muted_foreground))
                .child(div().min_w_0().flex_1().truncate().child(it.label))
                .when_some(it.detail, |d, x| d.child(div().flex_shrink_0().max_w(rems(14.)).truncate().t_xs().text_color(t.muted_foreground).child(x)))
                .when(it.checked, |d| d.child(lucide("check").size_4().flex_shrink_0()))
                .on_click(cx.listener(move |ws, _, w, cx| f(ws, w, cx)))
        }));
        let card = div()
            .id("palette")
            .occlude()
            .flex()
            .flex_col()
            .w(rems(36.))
            .max_w(relative(0.9))
            .overflow_hidden()
            .rounded(px(12.))
            .border_1()
            .border_color(modal_border(&t))
            .bg(t.popover)
            .shadow(modal_shadow(&t))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when_some(title, |d, title| {
                d.child(div().flex().items_center().gap_1p5().px_4().pt_3().t_xs().text_color(t.muted_foreground).child(verb).child("·").child(div().truncate().child(title)))
            })
            .child(
                div()
                    .flex()
                    .h_12()
                    .items_center()
                    .gap_2p5()
                    .px_4()
                    .border_b_1()
                    .border_color(t.border)
                    .child(lucide(if matches!(p, Palette::AddSubtask(_)) { "plus" } else { "search" }).size_4().text_color(t.muted_foreground))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.palette_input).appearance(false).px_0().t_base())),
            )
            .map(|d| match p {
                Palette::IconPick(tid) => d.child(self.icon_grid(tid, &q, cx)),
                Palette::AddSubtask(eid) => match self.data.entries.iter().find(|e| &e.id == eid && !e.subtasks.is_empty()) {
                    Some(e) => d.child(
                        div().id("palette-subtasks").max_h(rems(24.)).overflow_y_scroll().child(div().pl(px(20.)).pr_3().py_2().child(self.subtask_list(e, crate::dnd::SubtaskPlace::Palette, cx))),
                    ),
                    None => d,
                },
                _ => d.child(list),
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(t.border)
                    .t_xs()
                    .text_color(t.muted_foreground)
                    .map(|d| match p {
                        Palette::AddSubtask(_) => d.child(div().flex().items_center().gap_1().child(kbd(tr!("Ziehen", "Drag"), &t)).child(tr!("verschieben", "to move"))),
                        _ => d.child(div().flex().items_center().gap_1().child(kbd("↑", &t)).child(kbd("↓", &t)).child(tr!("auswählen", "select"))),
                    })
                    .child(div().flex().items_center().gap_1().child(kbd("Enter", &t)).child(if matches!(p, Palette::AddSubtask(_)) { tr!("hinzufügen", "add") } else { tr!("öffnen", "open") }))
                    .child(div().ml_auto().flex().items_center().gap_1().child(kbd("Esc", &t)).child(tr!("schließen", "close"))),
            );
        Some(
            div()
                .id("palette-dim")
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(relative(0.14))
                .bg(hsla(0., 0., 0., if t.dark { 0.45 } else { 0.18 }))
                .on_mouse_down(MouseButton::Left, cx.listener(|ws, _, w, cx| ws.close_palette(w, cx)))
                .child(pop_in(card, "palette-pop", 36., 0.9))
                .into_any_element(),
        )
    }

    pub fn move_entry(&mut self, id: &str, topic: Option<&str>, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        if e.topic_id.as_deref() == topic {
            return;
        }
        let target = topic.map(|t| self.data.topic_path(t)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into());
        let label = trf!("„{}“ nach {target} verschoben", "Moved “{}” to {target}", e.title);
        let (id, topic) = (id.to_string(), topic.map(str::to_string));
        self.commit_toast(label, move |d| ops::move_entry(d, &id, topic.as_deref()), cx);
    }

    pub fn link_entries(&mut self, a: &str, b: &str, cx: &mut Context<Self>) {
        let title = |id: &str| self.data.entries.iter().find(|e| e.id == id).map(|e| e.title.clone()).unwrap_or_default();
        let label = trf!("„{}“ mit „{}“ verknüpft", "Linked “{}” with “{}”", title(a), title(b));
        let (a, b) = (a.to_string(), b.to_string());
        self.commit_toast(label, move |d| ops::link_entries(d, &a, &b), cx);
    }

    pub fn unlink_entries(&mut self, a: &str, b: &str, cx: &mut Context<Self>) {
        let (a, b) = (a.to_string(), b.to_string());
        self.commit_toast(tr!("Verknüpfung entfernt", "Link removed"), move |d| ops::unlink_entries(d, &a, &b), cx);
    }
}
