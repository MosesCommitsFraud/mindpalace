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

/// Makes `el` draggable as an entry.
pub fn drag_entry(el: Stateful<Div>, id: &str, title: &str, task: bool) -> Stateful<Div> {
    el.on_drag(DraggedEntry { id: id.to_string(), title: title.to_string(), task }, |d, _, _, cx| {
        ENTRY_DRAG.store(true, std::sync::atomic::Ordering::Relaxed);
        cx.new(|_| Ghost { icon: if d.task { "square-check" } else { "lightbulb" }, label: d.title.clone() })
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
            .p(px(8.))
            .m(px(-8.))
            .rounded(px(14.))
            .when(dragging, |d| d.child(drop_field(group.clone(), &t)))
            .map(|d| match body {
                Some(b) => d.child(b),
                None => d.child(drop_label(group.clone(), format!("DIREKT IN „{}“ ABLEGEN", name.to_uppercase()), 72., &t)),
            });
        Some(self.drop_target(el, Some(topic.to_string()), false, cx).into_any_element())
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
    let fg = t.foreground;
    let rim = a(fg, 0.55);
    div()
        .absolute()
        .inset_0()
        .rounded(px(14.))
        .overflow_hidden()
        .border_1()
        .border_dashed()
        .border_color(a(fg, 0.22))
        // GPUI applies group drag styles only to elements with a hitbox: an empty drag_over makes one
        .drag_over::<DraggedEntry>(|s, _, _, _| s)
        .group_drag_over::<DraggedEntry>(group.clone(), move |s| s.border_color(rim))
        .child(crate::dotscope::dot_field(a(fg, 0.16), 1.6, 8., 0.))
        .child(
            div()
                .absolute()
                .inset_0()
                .opacity(0.)
                // GPUI applies group drag styles only to elements with a hitbox: an empty drag_over makes one
                .drag_over::<DraggedEntry>(|s, _, _, _| s)
                .group_drag_over::<DraggedEntry>(group, |s| s.opacity(1.))
                .child(crate::dotscope::dot_field(a(fg, 0.5), 2.4, 8., 0.22)),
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
