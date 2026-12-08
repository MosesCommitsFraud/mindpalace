//! Main view (port of MainView.tsx): page header, composer (Capture.tsx), details card, entry list.

use crate::state::{Derived, Selection};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::{Formulating, Workspace};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::Entry;
use mindpalace_core::time;

/// derive.ts `stats`.
#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub open: usize,
    pub urgent: usize,
    pub thoughts: usize,
    pub done: usize,
    pub due_soon: usize,
    pub overdue: usize,
}

pub fn stats(list: &[&Entry]) -> Stats {
    let mut s = Stats::default();
    for e in list {
        if !e.is_task() {
            s.thoughts += 1;
        } else if e.done {
            s.done += 1;
        } else {
            s.open += 1;
            if e.urgent || e.priority == 4 {
                s.urgent += 1;
            }
            if let Some(d) = e.due.as_deref().and_then(time::days_until) {
                if d < 0 {
                    s.overdue += 1;
                } else if d < 7 {
                    s.due_soon += 1;
                }
            }
        }
    }
    s
}

/// The composer's send arrow (db/composer.tsx), optically centered.
pub const SEND_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14" fill="none"><path d="M7 12.25V3.25M7 3.25L3 7.25M7 3.25L11 7.25" stroke="#000" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

impl Workspace {
    /// derive.ts `baseEntries` for the current selection (no search yet).
    pub fn base_entries<'a>(&'a self, d: &Derived) -> Vec<&'a Entry> {
        let active = self.data.entries.iter().filter(|e| d.is_active(e));
        match &self.selection {
            Selection::All => active.collect(),
            Selection::Topic(id) => {
                let ids = self.data.subtree_ids(id);
                active.filter(|e| e.topic_id.as_ref().is_some_and(|t| ids.contains(t))).collect()
            }
            Selection::Unsorted => active.filter(|e| e.topic_id.is_none()).collect(),
            Selection::People => active.filter(|e| e.is_task()).collect(),
            Selection::Archive(topic) => {
                let ids = topic.as_deref().map(|t| self.data.subtree_ids(t));
                self.data
                    .entries
                    .iter()
                    .filter(|e| e.archived || e.topic_id.as_ref().is_some_and(|t| d.archived_topics.contains(t)))
                    .filter(|e| ids.as_ref().is_none_or(|ids| e.topic_id.as_ref().is_some_and(|t| ids.contains(t))))
                    .collect()
            }
            Selection::Trash => vec![],
        }
    }

    pub fn render_main(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let d = Derived::new(&self.data);
        let base = self.base_entries(&d);
        let st = stats(&base);
        // page content: px-6 on both sides, at most 80rem; rows sit inside a card with a 1px border
        let content = (self.main_width - 2. * 1.5 * crate::REM).min(80. * crate::REM);
        self.row_width.set(content - 2.);
        let show_capture = !matches!(self.selection, Selection::Trash | Selection::Archive(_));
        if matches!(self.selection, Selection::People) {
            return div()
                .id("main-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(div().w_full().px_6().pt_4().pb_16().child(self.render_people(cx)))
                .into_any_element();
        }
        div()
            .id("main-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .w_full()
                    .px_6()
                    .pt_4()
                    .pb_16()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .gap_6()
                            .max_w(rems(80.))
                            .child(self.page_header(&d, cx))
                            .when_some(self.load_error.clone(), |d, e| d.child(div().t_sm().text_color(t.destructive_foreground).child(e)))
                            .when(show_capture, |el| el.child(self.capture(cx)))
                            .when(!matches!(self.selection, Selection::Trash), |el| el.child(self.details_card(st, cx)))
                            .when(!matches!(self.selection, Selection::Trash), |el| el.child(self.render_entries(&base, &d, cx)))
                            .when(matches!(self.selection, Selection::Trash), |el| el.child(self.render_trash(cx))),
                    ),
            )
            .into_any_element()
    }

    fn page_header(&self, _d: &Derived, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let (icon, icon_color, title): (String, Hsla, String) = match &self.selection {
            Selection::Topic(id) => {
                let topic = self.data.topic(id);
                let hue = topic_hue(Derived::root_of(&self.data, id));
                (topic_icon_name(topic.and_then(|t| t.icon.as_deref()), false), icon_tint(hue, &t), topic.map(|t| t.name.clone()).unwrap_or_default())
            }
            Selection::Archive(None) => ("archive".into(), t.muted_foreground, "Archiv".into()),
            Selection::Archive(Some(id)) => ("archive".into(), t.muted_foreground, self.data.topic(id).map(|t| t.name.clone()).unwrap_or_default()),
            Selection::Trash => ("trash".into(), t.muted_foreground, "Papierkorb".into()),
            Selection::Unsorted => ("inbox".into(), t.muted_foreground, "Unsortiert".into()),
            Selection::People => ("users".into(), t.muted_foreground, "Bearbeiter".into()),
            Selection::All => ("layers".into(), t.muted_foreground, "Alle Einträge".into()),
        };
        let summarize = matches!(self.selection, Selection::All | Selection::Topic(_) | Selection::Unsorted);
        let is_topic = matches!(self.selection, Selection::Topic(_));
        let label = format!("Mit {} zusammenfassen", self.ai_label());
        div()
            .flex()
            .min_h_9()
            .min_w_0()
            .items_center()
            .gap_2p5()
            .child(div().flex().flex_shrink_0().items_center().child(lucide(&icon).size_5().text_color(icon_color)))
            .child(div().min_w_0().truncate().t_xl().semibold().text_color(t.foreground).child(title))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .when(summarize, |d| d.child(button("summarize", BtnVariant::Outline, BtnSize::Sm, cx).child(provider_icon(&self.settings).size_4()).child(label)))
                    .when(matches!(self.selection, Selection::Trash) && !self.data.trash.is_empty(), |d| {
                        let red = t.destructive_foreground;
                        d.child(button("empty-trash", BtnVariant::Outline, BtnSize::Sm, cx).text_color(red).child("Papierkorb leeren"))
                    })
                    .when(is_topic, |d| {
                        d.child(button("topic-settings", BtnVariant::GhostMuted, BtnSize::IconSm, cx).child(lucide("settings-2").size_4()))
                            .child(button("topic-menu", BtnVariant::GhostMuted, BtnSize::IconSm, cx).child(lucide("ellipsis").size_4()))
                    }),
            )
    }

    /// AiIcon.tsx useAiName: "Claude", "Codex", "Lokales Modell".
    pub fn ai_label(&self) -> String {
        match self.settings.active_provider() {
            "codex" => "Codex".into(),
            "local" => "Lokales Modell".into(),
            _ => "Claude".into(),
        }
    }

    fn capture(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let empty = self.composer.read(cx).value().trim().is_empty();
        let busy = matches!(self.formulating, Formulating::Running);
        let outline = if t.dark { a(gpui_kit::white(), 0.05) } else { hsla(0., 0., 0., 0.08) };
        // --chat-composer-glass-surface: card (dark: --surface-raised = card) at --glass-opacity 80%.
        let surface = over(a(t.card, 0.8), t.background);
        let select = |id: &'static str, icon: &str, label: &str, cx: &App| {
            let tk = cx.tokens();
            let hover_border = tk.border;
            div()
                .id(id)
                .flex()
                .h_7()
                .min_w_0()
                .flex_shrink_0()
                .cursor_pointer()
                .items_center()
                .gap_1p5()
                .px_2()
                .rounded_control()
                .border_1()
                .border_color(a(tk.border, 0.6))
                .bg(a(tk.muted, 0.4))
                .t_sm()
                .medium()
                .text_color(a(tk.foreground, 0.8))
                .hover(move |s| s.border_color(hover_border))
                .child(lucide(icon).size_3p5().text_color(tk.muted_foreground))
                .child(div().min_w_0().truncate().child(label.to_string()))
                .child(lucide("chevron-down").size_3p5().text_color(a(tk.foreground, 0.7)))
        };
        let preview = match &self.formulating {
            Formulating::Idle | Formulating::Running => None,
            Formulating::Failed(e) => Some(e.clone()),
            Formulating::Done { result, model, secs } => Some(format!(
                "{}: {} ({:.1} s)",
                model.clone().unwrap_or_default(),
                result.entries.iter().map(|e| e.title.clone()).collect::<Vec<_>>().join(" · "),
                secs
            )),
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .relative()
                    .w_full()
                    .rounded_2xl()
                    .bg(surface)
                    .border_1()
                    .border_color(outline)
                    .shadow_xs5()
                    .child(
                        // Body px-4 pt-4 pb-2 around a textarea with leading-relaxed (1.625) and 2 rows minimum. The kit
                        // editor has 8/2px padding and a 1.25rem line height, so the box around it makes up the rest.
                        div()
                            .px(r(1.) - px(1. + 8.))
                            .pt(r(1.) - px(1. + 2.) + r(0.875 * (1.625 - 1.25) / 2.))
                            .pb(r(0.5))
                            .child(
                                div()
                                    .min_h(r(0.875 * 1.625 * 2.) - r(0.875 * (1.625 - 1.25) / 2.) + px(2.))
                                    .child(Textarea::new(&self.composer).appearance(false).with_size(Size::Size(px(crate::REM)))),
                            ),
                    )
                    .child(
                        div().flex().min_w_0().items_center().px(r(0.5) - px(1.)).pb(r(0.5) - px(1.)).child(
                            div()
                                .flex()
                                .min_w_0()
                                .flex_1()
                                .items_center()
                                .justify_end()
                                .gap_2()
                                .child(
                                    div()
                                        .flex()
                                        .min_w_0()
                                        .flex_1()
                                        .items_center()
                                        .justify_end()
                                        .gap_0p5()
                                        .child(select("topic-choice", "folder", "Thema automatisch", cx))
                                        .child(select("kind-choice", "shapes", "Art automatisch", cx)),
                                )
                                .child(
                                    button("mic", BtnVariant::GhostMuted, BtnSize::IconSm, cx).child(lucide("mic").size_4()),
                                )
                                .child({
                                    let enabled = !empty && !busy;
                                    let (bg, fg) = if enabled { (t.primary, t.primary_foreground) } else { (a(t.foreground, 0.12), t.muted_foreground) };
                                    div()
                                        .id("send")
                                        .flex()
                                        .size_8()
                                        .flex_shrink_0()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(bg)
                                        .when(enabled, |d| d.cursor_pointer().shadow_xs5())
                                        .child(gpui_kit::component::Icon::empty().data(SEND_SVG).size(px(14.)).text_color(fg))
                                        .on_click(cx.listener(|this, _, window, cx| this.formulate(window, cx)))
                                }),
                        ),
                    ),
            )
            .when(busy, |d| d.child(div().t_sm().text_color(t.muted_foreground).child(format!("{} formuliert …", self.ai_label()))))
            .when_some(preview, |d, p| d.child(div().t_sm().text_color(t.muted_foreground).child(p)))
    }

    fn details_card(&self, st: Stats, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let tasks = st.open + st.done;
        let line = a(t.border, 0.5);
        let rows: [(usize, &str, bool); 5] = [
            (st.open, "Offene Aufgaben", false),
            (st.urgent, "Dringend", st.urgent > 0),
            if st.overdue > 0 { (st.overdue, "Überfällig", true) } else { (st.due_soon, "Fällig in 7 Tagen", false) },
            (st.thoughts, "Gedanken", false),
            (st.done, "Erledigt", false),
        ];
        let summary = match &self.selection {
            Selection::Topic(id) => self.data.topic(id).and_then(|t| t.summary.clone()),
            Selection::All => self.data.view_summaries.get("all").cloned(),
            Selection::Unsorted => self.data.view_summaries.get("unsorted").cloned(),
            _ => None,
        };
        let row_hover = if t.dark { hsla(0., 0., 1., 0.08) } else { hsla(0., 0., 0., 0.035) };
        div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_xl()
            .border_1()
            .border_color(a(t.border, 0.6))
            .bg(over(a(t.card, 0.4), t.background))
            .shadow_xs5()
            .when(tasks > 0, |el| {
                let complete = st.done >= tasks;
                let pct = (st.done as f32 / tasks as f32 * 100.).round() as usize;
                el.child(
                    div().border_b_1().border_color(line).px_4().py(r(0.625)).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .w_full()
                                    .items_center()
                                    .gap_2()
                                    .t_px(13., 19.5)
                                    .child(div().medium().text_color(a(t.foreground, 0.8)).child(if complete { "Alles erledigt" } else { "Fortschritt" }))
                                    .child(
                                        div()
                                            .ml_auto()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .text_color(t.muted_foreground)
                                            .child(format!("{} von {} Aufgaben", st.done, tasks))
                                            .when(!complete, |d| d.child(div().medium().text_color(a(t.foreground, 0.8)).child(format!("{pct} %")))),
                                    ),
                            )
                            .when(!complete, |d| {
                                d.child(
                                    div()
                                        .h_1p5()
                                        .w_full()
                                        .overflow_hidden()
                                        .rounded_full()
                                        .bg(a(t.foreground, 0.1))
                                        .child(div().h_full().rounded_full().bg(t.primary).w(relative(st.done as f32 / tasks as f32))),
                                )
                            }),
                    ),
                )
            })
            .child(div().flex().children(rows.into_iter().enumerate().map(|(i, (value, label, red))| {
                let hover = a(t.accent, 0.4);
                div()
                    .id(("stat", i))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .gap_0p5()
                    .px_4()
                    .py_3()
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .when(i > 0, |d| d.border_l_1().border_color(line))
                    .child(div().t_lg().semibold().text_color(if red { t.destructive } else { t.foreground }).child(value.to_string()))
                    .child(div().max_w_full().truncate().t_xs().text_color(t.muted_foreground).child(label))
            })))
            .when_some(summary, |el, s| {
                el.child(
                    div().border_t_1().border_color(line).p_1p5().child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .id("summary-row")
                                    .flex()
                                    .flex_1()
                                    .h_8()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2p5()
                                    .rounded_lg()
                                    .px(r(0.625))
                                    .t_px(13., 19.5)
                                    .medium()
                                    .text_color(a(t.foreground, 0.8))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .child(lucide("file-text").size_4().flex_shrink_0().text_color(t.muted_foreground))
                                    .child(div().min_w_0().flex_1().truncate().child("Zusammenfassung"))
                                    .child(div().t_xs().font_weight(FontWeight::NORMAL).text_color(t.muted_foreground).child(time::format_date_time(s.at)))
                                    .child(lucide("chevron-right").size_4().flex_shrink_0().text_color(t.muted_foreground)),
                            )
                            .child(button("summary-menu", BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("ellipsis").size(btn_icon_size(BtnSize::IconXs)))),
                    ),
                )
            })
    }
}
