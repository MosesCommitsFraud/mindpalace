//! Drag & drop (lib/dnd.ts): entries onto topics / "Unsortiert" / folder sections, topics onto topics.
//! The ghost is a small chip with the entry's or topic's name that follows the pointer.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

#[derive(Clone)]
pub struct DraggedEntry {
    pub id: String,
    pub title: String,
    pub task: bool,
}

#[derive(Clone)]
pub struct DraggedTopic {
    pub id: String,
    pub name: String,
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

/// What the dragged entry row shows: a translucent copy of the row at its width.
pub struct RowGhost {
    title: String,
    preview: String,
    task: bool,
    done: bool,
    priority: u8,
    due: Option<String>,
    assignee: Option<(String, Hsla, Hsla)>,
    width: f32,
}

impl Render for RowGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.tokens().clone();
        div()
            .w(px(self.width))
            .opacity(0.82)
            .font_family("Funnel Sans")
            .child(
                surface_card(&t)
                    .shadow(modal_shadow(&t))
                    .px_4()
                    .py_3()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(self.task, |d| d.child(checkbox(self.done, self.priority == 4, 0.875, cx)))
                            .when(self.task && self.priority > 0, |d| d.child(priority_icon(self.priority, 14.875, cx)))
                            .when(!self.task, |d| d.child(lucide("lightbulb").size_4().text_color(t.muted_foreground)))
                            .child(div().min_w_0().flex_1().truncate().t_sm().medium().text_color(t.foreground).child(self.title.clone()))
                            .when_some(self.due.clone(), |d, due| d.child(div().mono().t_px(12., 16.).text_color(t.muted_foreground).child(due)))
                            .when_some(self.assignee.clone(), |d, (code, bg, fg)| {
                                d.child(div().flex().h_5().items_center().rounded(px(4.)).px_1p5().mono().text_size(px(10.5)).bg(bg).text_color(fg).child(code))
                            }),
                    )
                    .when(!self.preview.is_empty(), |d| d.child(div().pl(px(24.)).truncate().t_px(13., 19.5).text_color(t.muted_foreground).child(self.preview.clone()))),
            )
    }
}

/// Makes `el` draggable as an entry; the drag shows the whole row, translucent, at `width`.
pub fn drag_entry(el: Stateful<Div>, e: &mindpalace_core::model::Entry, width: f32, data: &mindpalace_core::model::MindpalaceData) -> Stateful<Div> {
    let preview = if e.body.is_empty() { e.bullets.first().cloned().unwrap_or_default() } else { e.body.clone() };
    let due = e.due.as_deref().filter(|_| !e.done).map(mindpalace_core::time::format_due);
    let ghost = (e.title.clone(), preview, e.is_task(), e.done, e.priority, due, e.assignee.clone().filter(|_| e.is_task()));
    let _ = data; // the tint depends only on the code
    el.on_drag(DraggedEntry { id: e.id.clone(), title: e.title.clone(), task: e.is_task() }, move |_, _, _, cx| {
        ENTRY_DRAG.store(true, std::sync::atomic::Ordering::Relaxed);
        let (title, preview, task, done, priority, due, code) = ghost.clone();
        let t = cx.tokens().clone();
        let assignee = code.map(|c| {
            let (bg, fg) = crate::entries::assignee_tint(&c, &mindpalace_core::model::MindpalaceData::default(), &t);
            (c, bg, fg)
        });
        cx.new(|_| RowGhost { title, preview, task, done, priority, due, assignee, width: width.max(280.) })
    })
}

/// Makes `el` draggable as a topic.
pub fn drag_topic(el: Stateful<Div>, id: &str, name: &str) -> Stateful<Div> {
    el.on_drag(DraggedTopic { id: id.to_string(), name: name.to_string() }, |d, _, _, cx| {
        ENTRY_DRAG.store(false, std::sync::atomic::Ordering::Relaxed);
        cx.new(|_| Ghost { icon: "folder", label: d.name.clone() })
    })
}

impl Workspace {
    /// The page topic's own entries as a drop area (MainView DirectDrop); without own entries it only appears
    /// while an entry is dragged: "Direkt in „X“ ablegen".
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
            .when(dragging, |d| d.child(drop_field(group.clone(), &t)))
            .map(|d| match body {
                Some(b) => d.child(b),
                None => d.child(drop_label(group.clone(), format!("DIREKT IN „{}“ ABLEGEN", name.to_uppercase()), 72., &t)),
            });
        Some(self.drop_area(el, Some(topic.to_string()), cx).into_any_element())
    }

    /// A large drop area (folder section, the page's own entries): accepts entries without filling itself; its dot
    /// frame (`drop_field`) shows where to drop.
    pub fn drop_area(&self, el: Stateful<Div>, topic: Option<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.on_drop(cx.listener(move |ws, d: &DraggedEntry, _, cx| ws.move_entry(&d.id, topic.as_deref(), cx)))
    }

    /// `el` accepts entries (moved into `topic`, None = Unsortiert) and, with `topics`, topics (moved under it).
    pub fn drop_target(&self, el: Stateful<Div>, topic: Option<String>, topics: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.tokens().clone();
        let ring = a(t.foreground, 0.35);
        let bg = a(t.foreground, 0.06);
        let te = topic.clone();
        let mut el = el
            .drag_over::<DraggedEntry>(move |s, _, _, _| s.bg(bg))
            .on_drop(cx.listener(move |ws, d: &DraggedEntry, _, cx| ws.move_entry(&d.id, te.as_deref(), cx)));
        if topics {
            let tt = topic.clone();
            el = el.drag_over::<DraggedTopic>(move |s, _, _, _| s.bg(bg).border_color(ring)).on_drop(cx.listener(move |ws, d: &DraggedTopic, _, cx| {
                if Some(d.id.as_str()) != tt.as_deref() {
                    ws.move_topic(&d.id, tt.as_deref(), cx);
                }
            }));
        }
        el
    }
}

/// While an entry is dragged: a faint dot matrix with a dashed rim behind a drop area (`group` = the drop area's
/// group name); under the pointer the dots light up (bigger, with a soft halo) and the rim turns solid.
pub fn drop_field(group: SharedString, t: &crate::theme::Tokens) -> impl IntoElement {
    // only a frame of dots, the inside stays empty (user, 2026-12-08); under the pointer the frame lights up
    let fg = t.foreground;
    let glow = a(fg, if t.dark { 0.5 } else { 0.25 });
    div()
        .absolute()
        .inset_0()
        .child(crate::dotscope::dot_frame(a(fg, 0.28), 2., 6., 12., None))
        .child(
            div()
                .absolute()
                .inset_0()
                .opacity(0.)
                // GPUI applies group drag styles only to elements with a hitbox: an empty drag_over makes one
                .drag_over::<DraggedEntry>(|s, _, _, _| s)
                .group_drag_over::<DraggedEntry>(group, |s| s.opacity(1.))
                .child(crate::dotscope::dot_frame(a(fg, 0.85), 2.6, 6., 12., Some(glow))),
        )
}

/// While an entry is dragged: a tall slot at the end of a drop area, "IN „X“ ABLEGEN", lit under the pointer.
pub fn drop_slot(group: SharedString, name: &str, t: &crate::theme::Tokens) -> impl IntoElement {
    drop_label(group, format!("IN „{}“ ABLEGEN", name.to_uppercase()), 64., t)
}

/// A centred label on a small plate of the page colour, so it stays readable over the lit dots.
fn drop_label(group: SharedString, text: String, height: f32, t: &crate::theme::Tokens) -> impl IntoElement {
    let fg = t.foreground;
    div().flex().h(px(height)).items_center().justify_center().child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(6.))
            .bg(t.background)
            .px_2p5()
            .py_1()
            .mono()
            .t_px(11.5, 16.)
            .text_color(a(fg, 0.5))
            // GPUI applies group drag styles only to elements with a hitbox: an empty drag_over makes one
            .drag_over::<DraggedEntry>(|s, _, _, _| s)
            .group_drag_over::<DraggedEntry>(group, move |s| s.text_color(fg))
            .child(lucide("arrow-down-to-line").size_3p5())
            .child(text),
    )
}
