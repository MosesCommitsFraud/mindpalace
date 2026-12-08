//! Drag & drop (lib/dnd.ts): entries onto topics / "Unsortiert" / folder sections, topics onto topics.
//! The ghost is a small chip with the entry's or topic's name that follows the pointer.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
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

/// Makes `el` draggable as an entry.
pub fn drag_entry(el: Stateful<Div>, id: &str, title: &str, task: bool) -> Stateful<Div> {
    el.on_drag(DraggedEntry { id: id.to_string(), title: title.to_string(), task }, |d, _, _, cx| {
        cx.new(|_| Ghost { icon: if d.task { "square-check" } else { "lightbulb" }, label: d.title.clone() })
    })
}

/// Makes `el` draggable as a topic.
pub fn drag_topic(el: Stateful<Div>, id: &str, name: &str) -> Stateful<Div> {
    el.on_drag(DraggedTopic { id: id.to_string(), name: name.to_string() }, |d, _, _, cx| cx.new(|_| Ghost { icon: "folder", label: d.name.clone() }))
}

impl Workspace {
    /// `el` accepts entries (moved into `topic`, None = Unsortiert) and, with `topics`, topics (moved under it).
    pub fn drop_target(&self, el: Stateful<Div>, topic: Option<String>, topics: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.tokens().clone();
        let ring = a(t.foreground, 0.35);
        let bg = a(t.foreground, 0.06);
        let te = topic.clone();
        let mut el = el
            .drag_over::<DraggedEntry>(move |s, _, _, _| s.bg(bg).border_color(ring))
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
