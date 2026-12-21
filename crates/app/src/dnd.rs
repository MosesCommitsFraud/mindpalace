//! Drag & drop (lib/dnd.ts): entries onto topics / "Unsortiert" / folder sections, topics onto topics.
//! Entries can also be reordered: over a row of the same kind a 2px line shows where the entry lands (Linear).
//! The ghost is a compact card (entries) or chip (topics) that follows the pointer and names the destination
//! folder; the drop area under the pointer only gets a soft tint with room around its content.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone)]
pub struct DraggedEntry {
    pub id: String,
}

#[derive(Clone)]
pub struct DraggedTopic {
    pub id: String,
    pub name: String,
}

/// Where a subtask row is shown. The same subtask can be in the list, in the sidebar and in the palette.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SubtaskPlace {
    List,
    Sidebar,
    Editor,
    Palette,
}

/// A subtask, dragged within its task.
#[derive(Clone)]
pub struct DraggedSubtask {
    pub entry: String,
    pub id: String,
    pub text: String,
    pub place: SubtaskPlace,
}

pub struct Ghost {
    icon: &'static str,
    label: String,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.tokens().clone();
        div()
            .flex()
            .max_w(rems(20.))
            .items_center()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(t.border)
            .bg(t.popover)
            .px_2p5()
            .py_1p5()
            .t_sm()
            .medium()
            .text_color(t.foreground)
            .font_family("Funnel Sans")
            .shadow(vec![BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.5 } else { 0.15 }), offset: point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(-6.), inset: false }])
            .child(lucide(self.icon).size_3p5().text_color(t.muted_foreground))
            .child(div().truncate().child(self.label.clone()))
    }
}

static ENTRY_DRAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// An entry (not a topic) is being dragged: drop areas show themselves.
pub fn entry_drag_active(cx: &App) -> bool {
    cx.has_active_drag() && ENTRY_DRAG.load(std::sync::atomic::Ordering::Relaxed)
}

/// What is going on during an entry drag; read while rendering (rows, ghost), written by drag-move listeners.
#[derive(Default)]
struct DragState {
    /// the dragged entry: id, topic, task?, done?
    entry: Option<(String, Option<String>, bool, bool)>,
    /// the row the pointer is over (same kind as the dragged entry) and whether the entry goes before it
    row: Option<(String, bool)>,
    /// the destination the pointer is over: (key of the area, topic, label); rows win over areas
    row_dest: Option<(String, Option<String>, String)>,
    area_dest: Option<(String, Option<String>, String)>,
    /// topic drags in the sidebar: the topic row under the pointer and where the dragged topic would go
    topic: Option<(String, TopicZone)>,
    /// subtask drags: the dragged subtask, and the row under the pointer with whether it goes before it
    sub: Option<(SubtaskPlace, String)>,
    sub_row: Option<(SubtaskPlace, String, bool)>,
}

/// Where a dragged topic lands relative to the topic row under the pointer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TopicZone {
    Before,
    Into,
    After,
}

/// During a topic drag: the zone shown on the sidebar row `id` (line above / below, or the row lit for "into").
pub fn topic_hint(id: &str, cx: &App) -> Option<TopicZone> {
    if !cx.has_active_drag() || ENTRY_DRAG.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    with_state(|s| s.topic.as_ref().filter(|t| t.0 == id).map(|t| t.1))
}

/// The 2px insertion line, `inset` from the left edge, above (`before`) or below the row it is a child of.
pub fn insert_line(before: bool, inset: Pixels, t: &crate::theme::Tokens) -> impl IntoElement {
    let line = div().absolute().left(inset).right(px(2.)).h(px(2.)).rounded_full().bg(t.foreground);
    if before { line.top(px(-1.)) } else { line.bottom(px(-1.)) }
}

static STATE: std::sync::Mutex<Option<DragState>> = std::sync::Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut DragState) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(DragState::default))
}

/// The id of the entry being dragged right now, if any.
pub fn dragged_entry_id(cx: &App) -> Option<String> {
    if !entry_drag_active(cx) {
        return None;
    }
    with_state(|s| s.entry.as_ref().map(|e| e.0.clone()))
}

/// Where the line goes: `Some(true)` above the row `key` ("main:<id>" / "side:<id>"), `Some(false)` below it.
fn drop_line(id: &str, cx: &App) -> Option<bool> {
    if !entry_drag_active(cx) {
        return None;
    }
    with_state(|s| s.row.as_ref().filter(|r| r.0 == id).map(|r| r.1))
}

/// The pointer is over this entry's row (in the main list, "main", or the sidebar, "side") while an entry is dragged.
pub fn is_row_target(place: &str, id: &str) -> bool {
    with_state(|s| s.row_dest.as_ref().is_some_and(|d| d.0.strip_prefix(place).and_then(|r| r.strip_prefix(':')) == Some(id)))
}

/// The folder the dragged entry would land in, when it is not its current one.
fn destination() -> Option<String> {
    with_state(|s| {
        let from = s.entry.as_ref().map(|e| e.1.clone())?;
        let (_, topic, label) = s.row_dest.as_ref().or(s.area_dest.as_ref())?;
        (*topic != from).then(|| label.clone())
    })
}

/// Clears row hint and destinations (after a drop).
pub fn reset_hints() {
    with_state(|s| {
        s.row = None;
        s.row_dest = None;
        s.area_dest = None;
        s.topic = None;
        s.sub = None;
        s.sub_row = None;
    });
}

/// What the dragged entry shows: a compact, opaque one-line card (icon, title, due, assignee) and, once the
/// pointer is over another folder, that folder's name.
pub struct EntryGhost {
    title: String,
    task: bool,
    done: bool,
    priority: u8,
    due: Option<String>,
    assignee: Option<(String, Hsla, Hsla)>,
}

impl Render for EntryGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.tokens().clone();
        let dest = destination();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_1()
            .font_family("Funnel Sans")
            .child(
                div()
                    .flex()
                    .w(px(340.))
                    .h(px(38.))
                    .items_center()
                    .gap_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(t.border)
                    .bg(t.popover)
                    .px_3()
                    .shadow(modal_shadow(&t))
                    .when(self.task, |d| d.child(checkbox(self.done, self.priority == 4, 0.8125, cx)))
                    .when(self.task && self.priority > 0, |d| d.child(priority_icon(self.priority, 13.5, cx)))
                    .when(!self.task, |d| d.child(lucide("lightbulb").size_3p5().text_color(t.muted_foreground)))
                    .child(div().min_w_0().flex_1().truncate().t_sm().medium().text_color(t.foreground).child(self.title.clone()))
                    .when_some(self.due.clone(), |d, due| d.child(div().flex_shrink_0().mono().t_px(11.5, 16.).text_color(t.muted_foreground).child(due)))
                    .when_some(self.assignee.clone(), |d, (code, bg, fg)| {
                        d.child(div().flex().flex_shrink_0().h_5().items_center().rounded(px(4.)).px_1p5().mono().text_size(px(10.5)).bg(bg).text_color(fg).child(code))
                    }),
            )
            .when_some(dest, |d, name| {
                d.child(
                    div()
                        .ml_3()
                        .flex()
                        .max_w(px(316.))
                        .h(px(22.))
                        .items_center()
                        .gap_1()
                        .rounded(px(6.))
                        .bg(t.primary)
                        .px_2()
                        .t_px(11.5, 16.)
                        .medium()
                        .text_color(t.primary_foreground)
                        .shadow(modal_shadow(&t))
                        .child(lucide("corner-down-right").size_3().flex_shrink_0())
                        .child(div().truncate().child(trf!("Nach „{name}“", "Move to “{name}”"))),
                )
            })
    }
}

/// Makes `el` draggable as an entry; the drag shows a compact card of the entry.
pub fn drag_entry(el: Stateful<Div>, e: &mindpalace_core::model::Entry) -> Stateful<Div> {
    let due = e.due.as_deref().filter(|_| !e.done).map(mindpalace_core::time::format_due);
    let ghost = (e.title.clone(), e.is_task(), e.done, e.priority, due, e.assignee.clone().filter(|_| e.is_task()).map(|c| if e.who().len() > 1 { format!("{c} +{}", e.who().len() - 1) } else { c }));
    let meta = (e.id.clone(), e.topic_id.clone(), e.is_task(), e.done);
    el.on_drag(DraggedEntry { id: e.id.clone() }, move |_, _, _, cx| {
        ENTRY_DRAG.store(true, std::sync::atomic::Ordering::Relaxed);
        with_state(|s| *s = DragState { entry: Some(meta.clone()), ..Default::default() });
        let (title, task, done, priority, due, code) = ghost.clone();
        let t = cx.tokens().clone();
        let assignee = code.map(|c| {
            let (bg, fg) = crate::entries::assignee_tint(c.split(' ').next().unwrap_or(&c), &mindpalace_core::model::MindpalaceData::default(), &t);
            (c, bg, fg)
        });
        cx.new(|_| EntryGhost { title, task, done, priority, due, assignee })
    })
}

/// Makes `el` draggable as a topic.
pub fn drag_topic(el: Stateful<Div>, id: &str, name: &str) -> Stateful<Div> {
    el.on_drag(DraggedTopic { id: id.to_string(), name: name.to_string() }, |d, _, _, cx| {
        ENTRY_DRAG.store(false, std::sync::atomic::Ordering::Relaxed);
        with_state(|s| *s = DragState::default());
        cx.new(|_| Ghost { icon: "folder", label: d.name.clone() })
    })
}

/// Makes `el` (a subtask row, or its grip in the editor) draggable.
pub fn drag_subtask(el: Stateful<Div>, sub: DraggedSubtask) -> Stateful<Div> {
    el.on_drag(sub, |d, _, _, cx| {
        ENTRY_DRAG.store(false, std::sync::atomic::Ordering::Relaxed);
        with_state(|s| *s = DragState { sub: Some((d.place, d.id.clone())), ..Default::default() });
        cx.new(|_| Ghost { icon: "corner-down-right", label: d.text.clone() })
    })
}

impl Workspace {
    /// A subtask row as a drop target for the other subtasks of the same task: a line shows where the dragged one
    /// goes (upper half: before, lower half: after), the dragged one is dimmed. `inset` is the width of
    /// the row's grip, left of the line.
    pub fn subtask_target(&self, el: Stateful<Div>, entry: &str, sub: &str, place: SubtaskPlace, inset: Pixels, cx: &mut Context<Self>) -> Stateful<Div> {
        let (dragged, line) = if cx.has_active_drag() {
            with_state(|s| (s.sub.as_ref().is_some_and(|d| d.0 == place && d.1 == sub), s.sub_row.as_ref().filter(|r| r.0 == place && r.1 == sub).map(|r| r.2)))
        } else {
            (false, None)
        };
        let t = cx.tokens().clone();
        let (entry, sid, anchor) = (entry.to_string(), sub.to_string(), sub.to_string());
        el.relative()
            .when(dragged, |d| d.opacity(0.4))
            .when_some(line, |d, before| d.child(insert_line(before, inset, &t)))
            .on_drag_move::<DraggedSubtask>(cx.listener(move |_, ev: &DragMoveEvent<DraggedSubtask>, _, cx| {
                let pos = ev.event.position;
                let d = ev.drag(cx);
                let over = ev.bounds.contains(&pos) && d.entry == entry && d.place == place && d.id != sid;
                let before = pos.y < ev.bounds.center().y;
                let changed = with_state(|s| {
                    let mine = s.sub_row.as_ref().is_some_and(|r| r.0 == place && r.1 == sid);
                    let next = if over { Some((place, sid.clone(), before)) } else if mine { None } else { s.sub_row.clone() };
                    std::mem::replace(&mut s.sub_row, next.clone()) != next
                });
                if changed {
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(move |ws, d: &DraggedSubtask, window, cx| {
                let line = with_state(|s| s.sub_row.clone().filter(|r| r.0 == place && r.1 == anchor));
                reset_hints();
                if let Some((_, _, before)) = line {
                    ws.drop_subtask(d, &anchor, before, window, cx);
                }
                cx.notify();
            }))
    }

    fn topic_label(&self, topic: Option<&str>) -> String {
        topic.and_then(|t| self.data.topic(t)).map(|x| x.name.clone()).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into())
    }

    /// Tracks the pointer over `el` during an entry drag: it names `topic` as the destination while hovered.
    fn track_area(&self, el: Stateful<Div>, key: String, topic: Option<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = self.topic_label(topic.as_deref());
        el.on_drag_move::<DraggedEntry>(cx.listener(move |_, ev: &DragMoveEvent<DraggedEntry>, _, cx| {
            let inside = ev.bounds.contains(&ev.event.position);
            let changed = with_state(|s| {
                let mine = s.area_dest.as_ref().is_some_and(|a| a.0 == key);
                if inside && !mine {
                    s.area_dest = Some((key.clone(), topic.clone(), label.clone()));
                    true
                } else if !inside && mine {
                    s.area_dest = None;
                    true
                } else {
                    false
                }
            });
            if changed {
                cx.notify();
            }
        }))
    }

    /// An entry row as a drop target for reordering: over a row of the same kind a line shows where the dragged
    /// entry goes (upper half: before, lower half: after); the drop moves it into the row's folder at that spot.
    /// `line_inset` indents the line (sidebar rows by their depth).
    pub fn reorder_target(&self, el: Stateful<Div>, e: &mindpalace_core::model::Entry, sidebar: bool, line_inset: Pixels, cx: &mut Context<Self>) -> Stateful<Div> {
        use crate::state::Selection;
        if !sidebar && !matches!(self.selection, Selection::All | Selection::Topic(_) | Selection::Unsorted) {
            return el;
        }
        let (eid, topic, task, done) = (e.id.clone(), e.topic_id.clone(), e.is_task(), e.done);
        // the same entry can be in the main list and in the sidebar: hints are keyed per place, so the line only
        // shows where the pointer is
        let rid = format!("{}:{}", if sidebar { "side" } else { "main" }, e.id);
        let label = self.topic_label(topic.as_deref());
        let el = if let Some(before) = drop_line(&rid, cx) {
            let t = cx.tokens().clone();
            el.relative().child(insert_line(before, line_inset, &t))
        } else {
            el
        };
        let drop_topic = topic.clone();
        let (anchor, key) = (eid.clone(), rid.clone());
        el.on_drag_move::<DraggedEntry>(cx.listener(move |_, ev: &DragMoveEvent<DraggedEntry>, _, cx| {
            let pos = ev.event.position;
            let inside = ev.bounds.contains(&pos);
            let before = pos.y < ev.bounds.center().y;
            let changed = with_state(|s| {
                let old = (s.row.clone(), s.row_dest.as_ref().map(|d| d.0.clone()));
                let same_kind = s.entry.as_ref().is_some_and(|d| d.2 == task && !d.3 && !done && d.0 != eid);
                let mine = s.row_dest.as_ref().is_some_and(|d| d.0 == rid);
                if inside {
                    s.row = same_kind.then(|| (rid.clone(), before));
                    s.row_dest = Some((rid.clone(), topic.clone(), label.clone()));
                } else if mine {
                    s.row = None;
                    s.row_dest = None;
                }
                old != (s.row.clone(), s.row_dest.as_ref().map(|d| d.0.clone()))
            });
            if changed {
                cx.notify();
            }
        }))
        .on_drop(cx.listener(move |ws, d: &DraggedEntry, _, cx| {
            let line = with_state(|s| s.row.clone().filter(|r| r.0 == key));
            reset_hints();
            match line {
                Some((_, before)) => ws.place_entry(&d.id, drop_topic.as_deref(), &anchor, before, cx),
                None => ws.move_entry(&d.id, drop_topic.as_deref(), cx),
            }
        }))
    }

    /// Drops `id` before / after `anchor` (in `topic`). A sort other than "Eigene Reihenfolge" switches to it,
    /// keeping the order the list showed until now.
    pub fn place_entry(&mut self, id: &str, topic: Option<&str>, anchor: &str, before: bool, cx: &mut Context<Self>) {
        let Some(e) = self.data.entries.iter().find(|e| e.id == id) else { return };
        let task = e.is_task();
        let sort = if task { self.ui.task_sort.clone() } else { self.ui.thought_sort.clone() };
        let switch = sort != "custom";
        let mut label = if e.topic_id.as_deref() == topic {
            tr!("Reihenfolge geändert", "Order changed").to_string()
        } else {
            trf!("„{}“ nach {} verschoben", "Moved “{}” to {}", e.title, topic.map(|t| self.data.topic_path(t)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into()))
        };
        if switch {
            label.push_str(tr!(" · Sortierung: Eigene Reihenfolge", " · Sorting: custom order"));
        }
        let (id, topic, anchor) = (id.to_string(), topic.map(str::to_string), anchor.to_string());
        self.commit_toast(label, move |d| {
            if switch {
                seed_order(d, task, &sort);
            }
            mindpalace_core::ops::place_entry(d, &id, topic.as_deref(), &anchor, before);
        }, cx);
        if switch {
            self.update_ui(|u| if task { u.task_sort = "custom".into() } else { u.thought_sort = "custom".into() }, cx);
        }
    }

    /// The page topic's own entries as a drop area (MainView DirectDrop); without own entries it only appears
    /// while an entry is dragged, as a quiet placeholder "In „X“ ablegen".
    pub fn direct_drop(&self, topic: &str, body: Option<AnyElement>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dragging = entry_drag_active(cx);
        if body.is_none() && !dragging {
            return None;
        }
        let t = cx.tokens().clone();
        let group = SharedString::from(format!("direct-{topic}"));
        let name = self.data.topic(topic).map(|x| x.name.clone()).unwrap_or_default();
        let el = div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .flex()
            .flex_col()
            .p(px(5.))
            .m(px(-5.))
            .rounded(px(12.))
            .when(dragging, |d| d.child(drop_highlight(group.clone(), &t)))
            .map(|d| match body {
                Some(b) => d.child(b),
                None => d.child(drop_placeholder(group.clone(), trf!("In „{name}“ ablegen", "Put into “{name}”"), &t)),
            });
        Some(self.drop_area(el, Some(topic.to_string()), cx).into_any_element())
    }

    /// A large drop area (folder section, the page's own entries): accepts entries; `drop_highlight` tints it
    /// only while the pointer is over it, and the ghost names the folder.
    pub fn drop_area(&self, el: Stateful<Div>, topic: Option<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = format!("area-{}", topic.as_deref().unwrap_or("-"));
        let el = self.track_area(el, key, topic.clone(), cx);
        el.on_drop(cx.listener(move |ws, d: &DraggedEntry, _, cx| {
            reset_hints();
            ws.move_entry(&d.id, topic.as_deref(), cx)
        }))
    }

    /// `el` accepts entries (moved into `topic`, None = Unsortiert) and, with `topics`, topics (moved under it).
    pub fn drop_target(&self, el: Stateful<Div>, topic: Option<String>, topics: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.tokens().clone();
        let (bg, ring) = sidebar_drop_colors(&t);
        let te = topic.clone();
        let key = format!("side-{}", topic.as_deref().unwrap_or("-"));
        let el = self.track_area(el, key, topic.clone(), cx);
        let mut el = el.drag_over::<DraggedEntry>(move |s, _, _, _| s.bg(bg).border_color(ring)).on_drop(cx.listener(move |ws, d: &DraggedEntry, _, cx| {
            reset_hints();
            ws.move_entry(&d.id, te.as_deref(), cx)
        }));
        if topics && let Some(tid) = topic.clone() {
            // upper quarter: before, lower quarter: after (same parent), middle: into
            let hid = tid.clone();
            el = el
                .on_drag_move::<DraggedTopic>(cx.listener(move |_, ev: &DragMoveEvent<DraggedTopic>, _, cx| {
                    let pos = ev.event.position;
                    let inside = ev.bounds.contains(&pos);
                    let dragged = ev.drag(cx).id.clone();
                    let f = (pos.y - ev.bounds.origin.y) / ev.bounds.size.height;
                    let zone = if f < 0.25 { TopicZone::Before } else if f > 0.75 { TopicZone::After } else { TopicZone::Into };
                    let changed = with_state(|s| {
                        let old = s.topic.clone();
                        let mine = s.topic.as_ref().is_some_and(|t| t.0 == hid);
                        if inside && dragged != hid {
                            s.topic = Some((hid.clone(), zone));
                        } else if mine || (inside && dragged == hid) {
                            s.topic = None;
                        }
                        old.as_ref().map(|t| (&t.0, t.1)) != s.topic.as_ref().map(|t| (&t.0, t.1))
                    });
                    if changed {
                        cx.notify();
                    }
                }))
                .on_drop(cx.listener(move |ws, d: &DraggedTopic, _, cx| {
                    let zone = with_state(|s| s.topic.take().filter(|t| t.0 == tid).map(|t| t.1));
                    if d.id == tid {
                        return;
                    }
                    match zone {
                        Some(z @ (TopicZone::Before | TopicZone::After)) => {
                            let parent = ws.data.topic(&tid).and_then(|t| t.parent_id.clone());
                            ws.place_topic(&d.id, parent.as_deref(), &tid, z == TopicZone::Before, cx);
                        }
                        _ => ws.move_topic(&d.id, Some(&tid), cx),
                    }
                }));
        }
        el
    }
}

impl Workspace {
    /// Drops topic `id` before / after its new sibling `anchor` under `parent`.
    pub fn place_topic(&mut self, id: &str, parent: Option<&str>, anchor: &str, before: bool, cx: &mut Context<Self>) {
        let mut probe = self.data.clone();
        match mindpalace_core::ops::place_topic(&mut probe, id, parent, anchor, before) {
            Err(e) if e.is_empty() => {}
            Err(e) => self.show_toast(e, crate::history::ToastKind::Plain, cx),
            Ok(()) => {
                let same = self.data.topic(id).is_some_and(|t| t.parent_id.as_deref() == parent);
                let name = self.data.topic(id).map(|t| t.name.clone()).unwrap_or_default();
                let label = if same {
                    tr!("Reihenfolge geändert", "Order changed").to_string()
                } else {
                    trf!("„{name}“ nach {} verschoben", "Moved “{name}” to {}", parent.map(|p| self.data.topic_path(p)).unwrap_or_else(|| tr!("oberste Ebene", "top level").into()))
                };
                let (id, parent, anchor) = (id.to_string(), parent.map(str::to_string), anchor.to_string());
                self.commit_toast(label, move |d| {
                    mindpalace_core::ops::place_topic(d, &id, parent.as_deref(), &anchor, before).ok();
                }, cx);
            }
        }
    }
}

/// Before the first manual reorder: numbers all open tasks (or all thoughts) in the order the current sort shows
/// them, so switching to "Eigene Reihenfolge" changes nothing on screen.
fn seed_order(d: &mut mindpalace_core::model::MindpalaceData, task: bool, sort: &str) {
    let mut idx: Vec<usize> = (0..d.entries.len()).filter(|&i| d.entries[i].is_task() == task && !(task && d.entries[i].done)).collect();
    idx.sort_by(|&a, &b| {
        let (x, y) = (&d.entries[a], &d.entries[b]);
        let head = if task { y.urgent.cmp(&x.urgent).then(y.priority.cmp(&x.priority)) } else { y.pinned.cmp(&x.pinned) };
        head.then_with(|| crate::state::base_compare(sort, x, y))
    });
    for (n, i) in idx.into_iter().enumerate() {
        d.entries[i].order = n as f64;
    }
}

/// Background and hairline of a sidebar row while something is dragged over it.
pub fn sidebar_drop_colors(t: &crate::theme::Tokens) -> (Hsla, Hsla) {
    (a(t.foreground, if t.dark { 0.09 } else { 0.06 }), a(t.foreground, if t.dark { 0.4 } else { 0.32 }))
}

/// While an entry is dragged: an invisible layer behind a drop area (`group` = the drop area's group name) that,
/// only under the pointer, turns into a soft tint reaching well beyond the content (no rim, no frame).
pub fn drop_highlight(group: SharedString, t: &crate::theme::Tokens) -> impl IntoElement {
    let bg = a(t.foreground, if t.dark { 0.05 } else { 0.035 });
    div()
        .absolute()
        .top(px(-8.))
        .bottom(px(-8.))
        .left(px(-12.))
        .right(px(-12.))
        .rounded(px(16.))
        .bg(bg)
        .opacity(0.)
        // GPUI applies group drag styles only to elements with a hitbox: an empty drag_over makes one
        .drag_over::<DraggedEntry>(|s, _, _, _| s)
        .group_drag_over::<DraggedEntry>(group, |s| s.opacity(1.))
}

/// The empty drop area of a topic page without own entries: a quiet dashed outline with a muted hint.
fn drop_placeholder(group: SharedString, text: String, t: &crate::theme::Tokens) -> impl IntoElement {
    let fg = t.foreground;
    div()
        .flex()
        .h(px(52.))
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(10.))
        .border_1()
        .border_dashed()
        .border_color(a(fg, 0.16))
        .t_sm()
        .text_color(t.muted_foreground)
        .drag_over::<DraggedEntry>(|s, _, _, _| s)
        .group_drag_over::<DraggedEntry>(group, move |s| s.text_color(fg).border_color(transparent_black()))
        .child(lucide("arrow-down-to-line").size_3p5())
        .child(text)
}
