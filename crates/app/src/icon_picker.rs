//! IconPicker.tsx: every Lucide icon in a searchable grid (German words too), shown in the command palette.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::{icons, ops};

const COLS: usize = 10;
const MAX: usize = 160;

impl Workspace {
    pub fn set_topic_icon(&mut self, topic: &str, icon: Option<&str>, cx: &mut Context<Self>) {
        let (t, i) = (topic.to_string(), icon.map(str::to_string));
        self.commit(if icon.is_some() { tr!("Symbol geändert", "Icon changed") } else { tr!("Symbol entfernt", "Icon removed") }, move |d| ops::set_topic_icon(d, &t, i.as_deref()), cx);
    }

    /// The grid below the palette field.
    pub fn icon_grid(&self, topic: &str, q: &str, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let current = self.data.topic(topic).and_then(|x| x.icon.clone());
        let hits = icons::search_icons(q);
        let total = hits.len();
        let hover = t.accent;
        let cell = |id: SharedString, icon: &str, selected: bool| {
            div()
                .id(id)
                .flex()
                .size_9()
                .items_center()
                .justify_center()
                .rounded_md()
                .cursor_pointer()
                .text_color(if selected { t.primary_foreground } else { t.foreground })
                .when(selected, |d| d.bg(t.primary))
                .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                .child(lucide(icon).size_4())
        };
        let mut grid = div().grid().grid_cols(COLS as u16).gap_1().p_2();
        let tid = topic.to_string();
        grid = grid.child(cell("icon-none".into(), "ban", current.is_none()).on_click(cx.listener(move |ws, _, w, cx| {
            ws.set_topic_icon(&tid, None, cx);
            ws.close_palette(w, cx);
        })));
        for name in hits.into_iter().take(MAX) {
            let tid = topic.to_string();
            let n = name.to_string();
            grid = grid.child(cell(SharedString::from(format!("icon-{name}")), name, current.as_deref() == Some(name)).on_click(cx.listener(move |ws, _, w, cx| {
                ws.set_topic_icon(&tid, Some(&n), cx);
                ws.close_palette(w, cx);
            })));
        }
        div()
            .id("icon-grid")
            .flex()
            .flex_col()
            .max_h(rems(22.))
            .overflow_y_scroll()
            .child(grid)
            .when(total > MAX, |d| d.child(div().px_4().pb_3().t_xs().text_color(t.muted_foreground).child(trf!("{} weitere – genauer suchen", "{} more, refine your search", total - MAX))))
            .when(total == 0, |d| d.child(div().px_4().py_6().t_sm().text_color(t.muted_foreground).child(tr!("Kein Symbol gefunden.", "No icon found."))))
            .into_any_element()
    }
}
