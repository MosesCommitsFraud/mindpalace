//! Main view (port of MainView.tsx): page header, composer (Capture.tsx), details card, entry list.

use crate::state::{Derived, Filter, Selection};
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
    let count = |f: Filter| list.iter().filter(|e| f.matches(e)).count();
    Stats {
        open: count(Filter::Open),
        urgent: count(Filter::Urgent),
        thoughts: count(Filter::Thoughts),
        done: count(Filter::Done),
        due_soon: count(Filter::DueSoon),
        overdue: count(Filter::Overdue),
    }
}

/// The composer's send arrow (db/composer.tsx), optically centered.
pub const SEND_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14" fill="none"><path d="M7 12.25V3.25M7 3.25L3 7.25M7 3.25L11 7.25" stroke="#000" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

impl Workspace {
    /// derive.ts `baseEntries` for the current selection (no search yet).
    pub fn base_entries<'a>(&'a self, d: &Derived) -> Vec<&'a Entry> {
        let active = self.data.entries.iter().filter(|e| d.is_active(e));
        let q = self.search.trim();
        if !q.is_empty() {
            return if self.search_archive {
                self.data.entries.iter().filter(|e| crate::history::matches_search(e, q)).collect()
            } else {
                active.filter(|e| crate::history::matches_search(e, q)).collect()
            };
        }
        let list: Vec<&Entry> = match &self.selection {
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
        };
        // "Ansehen" on the stale hint
        if self.hints.stale_only { list.into_iter().filter(|e| self.is_stale(e)).collect() } else { list }
    }

    pub fn render_main(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let d = Derived::new(&self.data);
        let base = self.base_entries(&d);
        let searching = !self.search.trim().is_empty();
        let trash = !searching && matches!(self.selection, Selection::Trash);
        let st = stats(&base);
        // MainView.tsx: two columns from 1040px main width (details card as aside), "wide" from 1480px.
        let rem = crate::REM;
        let two_col = self.main_width >= 1040. && !trash;
        let wide = two_col && self.main_width >= 1480.;
        let pad = if wide { 2.5 * rem } else { 1.5 * rem };
        let inner = self.main_width - 2. * pad;
        let gap = if wide { 2.5 * rem } else { 2. * rem };
        let aside_w = if wide { (inner * 0.26).clamp(24. * rem, 32. * rem) } else { (inner * 0.28).clamp(20. * rem, 25. * rem) };
        let page_w = if two_col { (inner - gap - aside_w).min(if wide { 84. } else { 64. } * rem) } else { inner.min(80. * rem) };
        self.page_width.set(page_w);
        self.row_width.set(page_w - 2.);
        // each page glides in when the selection changes
        let page_key = SharedString::from(format!("page-{:?}-{}", self.selection, searching));
        self.main_rows.begin(&page_key, self.viewport.1);
        let show_capture = !searching && !matches!(self.selection, Selection::Trash | Selection::Archive(_));
        if !searching && matches!(self.selection, Selection::People) {
            let people = crate::ui::enter(div().w_full().px_6().pt_4().pb_16().child(self.render_people(cx)), "page-people", 260, 10.);
            return self.main_rows.scroll(div().id("main-scroll").flex_1().min_h_0().overflow_y_scroll().child(people));
        }
        let column = div()
            .flex()
            .flex_col()
            .min_w_0()
            .flex_1()
            .gap_6()
            .max_w(px(page_w))
            .child(self.page_header(&d, cx))
            .when_some(self.load_error.clone(), |d, e| d.child(div().t_sm().text_color(t.destructive_foreground).child(e)))
            .when_some(self.devices_notice(), |d, text| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .t_sm()
                        .text_color(t.destructive_foreground)
                        .child(div().min_w_0().flex_1().child(text))
                        .child(button("devices-notice", BtnVariant::Outline, BtnSize::Sm, cx).child(tr!("Ansehen", "View")).on_click(cx.listener(|ws, _, _, cx| ws.open_devices(cx)))),
                )
            })
            .when(show_capture, |el| el.child(div().flex().flex_col().child(self.capture(window, cx)).children(self.render_mention(window, cx))))
            .when(!two_col && !trash, |el| el.child(self.details_card(st, cx)))
            .when(!trash, |el| el.children(self.render_hints(&base, cx)).child(self.render_entries(&base, &d, cx)))
            .when(trash, |el| el.child(self.render_trash(cx)))
            .when(!two_col, |el| el.children(self.resource_panel(&d, cx)));
        let scroll = div()
            .id("main-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .w_full()
                    .px(px(pad))
                    .pt_4()
                    .pb_16()
                    .gap(px(gap))
                    .when(two_col, |d| d.items_start())
                    .when(wide, |d| d.justify_center())
                    .child(crate::ui::enter(column, page_key.clone(), 260, 10.))
                    .when(two_col, |layout| {
                        layout.child(crate::ui::enter(
                            div().w(px(aside_w)).flex_shrink_0().flex().flex_col().gap_4().child(self.details_panel(st, cx)).children(self.resource_panel(&d, cx)),
                            SharedString::from(format!("{page_key}-aside")),
                            320,
                            14.,
                        ))
                    }),
            );
        let scroll = self.main_rows.scroll(scroll);
        // MINDPALACE_DEBUG_SCOPE=1: Hex's recording plate floating over the main view (the dictation bubble to be).
        if std::env::var_os("MINDPALACE_DEBUG_SCOPE").is_some() {
            return div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(scroll)
                .child(div().absolute().left_0().right_0().bottom_6().flex().justify_center().child(crate::dotscope::bubble(1.5)))
                .into_any_element();
        }
        scroll
    }

    fn page_header(&self, d: &Derived, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let searching = !self.search.trim().is_empty();
        let (icon, icon_color, title): (String, Hsla, String) = if searching {
            ("search".into(), t.muted_foreground, trf!("Suche: „{}“", "Search: “{}”", self.search.trim()))
        } else {
            match &self.selection {
            Selection::Topic(id) => {
                let topic = self.data.topic(id);
                let hue = topic_hue(Derived::root_of(&self.data, id));
                (topic_icon_name(topic.and_then(|t| t.icon.as_deref()), false), icon_tint(hue, &t), topic.map(|t| t.name.clone()).unwrap_or_default())
            }
            Selection::Archive(None) => ("archive".into(), t.muted_foreground, tr!("Archiv", "Archive").into()),
            Selection::Archive(Some(id)) => ("archive".into(), t.muted_foreground, self.data.topic(id).map(|t| t.name.clone()).unwrap_or_default()),
            Selection::Trash => ("trash".into(), t.muted_foreground, tr!("Papierkorb", "Trash").into()),
            Selection::Unsorted => ("inbox".into(), t.muted_foreground, tr!("Unsortiert", "Unsorted").into()),
            Selection::People => ("users".into(), t.muted_foreground, tr!("Bearbeiter", "Assignees").into()),
            Selection::All => ("layers".into(), t.muted_foreground, tr!("Alle Einträge", "All entries").into()),
            }
        };
        let summarize = !searching && matches!(self.selection, Selection::All | Selection::Topic(_) | Selection::Unsorted);
        let is_topic = matches!(self.selection, Selection::Topic(_));
        let label = trf!("{} zusammenfassen", "Summarize {}", self.with_ai());
        // a meta line under the title only where it says something: the parent of a subtopic, the hits of a search
        let meta = if searching {
            let n = self.base_entries(d).len();
            Some(trf!("{n} Treffer", "{n} matches"))
        } else {
            match &self.selection {
                Selection::Topic(id) => self.data.topic(id).and_then(|t| t.parent_id.clone()).map(|p| self.data.topic_path(&p)),
                _ => None,
            }
        };
        div()
            .flex()
            .min_h_9()
            .min_w_0()
            .items_center()
            .gap_2p5()
            .child(page_title(
                {
                    let _ = icon_color;
                    crate::dotscope::icon_matrix(&icon, format!("{:?}-{searching}", self.selection), &t)
                },
                &title,
                meta,
                &t,
            ))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .when(summarize, |d| {
                        // label only from @2xl/page (42rem); narrower pages show the icon alone
                        let full = self.page_width.get() >= 42. * crate::REM;
                        d.child(
                            button("summarize", BtnVariant::Outline, if full { BtnSize::Sm } else { BtnSize::IconSm }, cx)
                                .tip(if is_topic { tr!("Fasst das Thema mit allen Unterthemen zusammen", "Summarizes the topic with all its subtopics") } else { tr!("Fasst die Einträge dieser Ansicht zusammen", "Summarizes the entries in this view") })
                                .map(|b| if self.summarizing.is_some() { b.child(crate::dotscope::working("summarizing", &t)) } else { b.child(provider_icon(&self.settings).size_4()) })
                                .when(full, |b| b.child(if self.summarizing.is_some() { tr!("Fasse zusammen …", "Summarizing …").to_string() } else { label }))
                                .on_click(cx.listener(|this, _, _, cx| this.summarize(cx))),
                        )
                    })
                    .when(matches!(self.selection, Selection::Trash) && !self.data.trash.is_empty(), |d| {
                        let red = t.destructive_foreground;
                        d.child(button("empty-trash", BtnVariant::Outline, BtnSize::Sm, cx).text_color(red).child(tr!("Papierkorb leeren", "Empty trash")).on_click(cx.listener(|this, _, _, cx| this.empty_trash(cx))))
                    })
                    .when(is_topic, |d| {
                        let id = match &self.selection {
                            Selection::Topic(id) => id.clone(),
                            _ => String::new(),
                        };
                        d.child(self.topic_menu("topic-menu", &id, button("topic-menu-b", BtnVariant::GhostMuted, BtnSize::IconSm, cx).tip(tr!("Einstellungen des Themas", "Topic settings")).child(lucide("ellipsis").size_4()), cx))
                    }),
            )
    }

    /// AiIcon.tsx useAiName: "Claude", "Codex", "Lokales Modell".
    pub fn ai_label(&self) -> String {
        match self.settings.active_provider() {
            "codex" => "Codex".into(),
            "gateway" => mindpalace_core::model_icons::family_name(&self.team_model()).map(str::to_string).unwrap_or_else(|| tr!("Team-KI", "Team AI").into()),
            "local" => {
                let model = self.settings.local_model().to_string();
                let model = if model.is_empty() { self.local_caps.first().map(|c| c.id.clone()).unwrap_or_default() } else { model };
                mindpalace_core::model_icons::family_name(&model).map(str::to_string).unwrap_or_else(|| tr!("Lokales Modell", "Local model").into())
            }
            _ => "Claude".into(),
        }
    }

    /// "Mit … " in correct German: a name as is ("Mit Qwen"), the generic local model in the dative.
    pub fn with_ai(&self) -> String {
        match self.ai_label().as_str() {
            name if name == tr!("Lokales Modell", "Local model") => tr!("Mit lokalem Modell", "with the local model").into(),
            name => trf!("Mit {name}", "with {name}"),
        }
    }

    fn capture(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let focused = self.composer.read(cx).focus_handle(cx).is_focused(window);
        let empty = self.composer.read(cx).value().trim().is_empty();
        // MINDPALACE_DEBUG_BUSY=1 shows the pending state without asking the AI (screenshots)
        let busy = matches!(self.formulating, Formulating::Running) || std::env::var_os("MINDPALACE_DEBUG_BUSY").is_some();
        // raised card; focus adds a faint foreground glow (Hex's lit-edge feel) instead of a coloured ring
        let outline = if focused { a(t.foreground, if t.dark { 0.22 } else { 0.2 }) } else { t.border };
        let surface = t.card;
        let show_labels = self.page_width.get() >= 32. * crate::REM;
        let select = |id: &'static str, icon: &str, label: &str, cx: &App| {
            // ComposerSelect: h-7 px-2 gap-1.5, medium text-sm in foreground/80, faint border and fill, icons 3.5
            let tk = cx.tokens();
            let (hover_bg, hover_fg, hover_border) = (tk.accent, tk.foreground, tk.border);
            div()
                .id(id)
                .flex()
                .h_7()
                .min_w_0()
                .max_w(rems(13.))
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
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg).border_color(hover_border))
                .child(lucide(icon).size_3p5().flex_shrink_0().text_color(tk.muted_foreground))
                .when(show_labels, |d| d.child(div().min_w_0().truncate().child(label.to_string())))
                .child(lucide("chevron-down").size_3p5().flex_shrink_0().text_color(a(tk.foreground, 0.7)))
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .relative()
                    .w_full()
                    .rounded(px(12.))
                    .bg(surface)
                    .border_1()
                    .border_color(outline)
                    .shadow(if focused {
                        vec![
                            BoxShadow { color: t.plate_edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
                            BoxShadow { color: a(t.foreground, if t.dark { 0.10 } else { 0.06 }), offset: point(px(0.), px(0.)), blur_radius: px(14.), spread_radius: px(0.), inset: false },
                            BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.3 } else { 0.05 }), offset: point(px(0.), px(4.)), blur_radius: px(12.), spread_radius: px(-4.), inset: false },
                        ]
                    } else {
                        vec![
                            BoxShadow { color: t.plate_edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
                            BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.0 } else { 0.04 }), offset: point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.), inset: false },
                        ]
                    })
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
                                    .relative()
                                    .child(self.mention_marks(&self.composer, cx))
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
                                .when(!empty && !busy && show_labels, |d| {
                                    d.child(div().flex().items_center().gap_1p5().pl_2().t_xs().text_color(t.muted_foreground).child(kbd("Enter", &t)).child(tr!("ausformulieren", "to write it up")))
                                })
                                .child(
                                    div()
                                        .flex()
                                        .min_w_0()
                                        .flex_1()
                                        .items_center()
                                        .justify_end()
                                        .gap_0p5()
                                        .child({
                                            let mut topics: Vec<(String, String)> = self.data.topics.iter().filter(|t| !t.archived).map(|t| (t.id.clone(), self.data.topic_path(&t.id))).collect();
                                            topics.sort_by_cached_key(|(_, p)| mindpalace_core::markdown::de_key(p));
                                            let label = self.topic_choice.as_deref().map(|id| self.data.topic_path(id)).unwrap_or_else(|| tr!("Thema automatisch", "Automatic topic").into());
                                            let mut opts = vec![crate::select::SelectOption::new("auto", tr!("Thema automatisch", "Automatic topic")).icon(|| lucide("folder-search"))];
                                            opts.extend(topics.into_iter().map(|(id, p)| crate::select::SelectOption::new(id, p).icon(|| lucide("folder"))));
                                            crate::select::select(
                                                "topic-choice-p",
                                                select("topic-choice", if self.topic_choice.is_none() { "folder-search" } else { "folder" }, &label, cx),
                                                rems(18.),
                                                opts,
                                                self.topic_choice.as_deref().unwrap_or("auto"),
                                                |ws, v, _| ws.topic_choice = (v != "auto").then(|| v.to_string()),
                                                cx,
                                            )
                                        })
                                        .child({
                                            use mindpalace_core::model::EntryKind;
                                            let (icon, label) = match self.kind_choice {
                                                Some(EntryKind::Aufgabe) => ("square-check", tr!("Aufgabe", "Task")),
                                                Some(EntryKind::Gedanke) => ("lightbulb", tr!("Gedanke", "Thought")),
                                                None => ("shapes", tr!("Art automatisch", "Automatic type")),
                                            };
                                            let cur = match self.kind_choice {
                                                Some(EntryKind::Aufgabe) => "aufgabe",
                                                Some(EntryKind::Gedanke) => "gedanke",
                                                None => "auto",
                                            };
                                            crate::select::select(
                                                "kind-choice-p",
                                                select("kind-choice", icon, label, cx),
                                                rems(12.),
                                                vec![
                                                    crate::select::SelectOption::new("auto", tr!("Art automatisch", "Automatic type")).icon(|| lucide("shapes")),
                                                    crate::select::SelectOption::new("aufgabe", tr!("Aufgabe", "Task")).icon(|| lucide("square-check")),
                                                    crate::select::SelectOption::new("gedanke", tr!("Gedanke", "Thought")).icon(|| lucide("lightbulb")),
                                                ],
                                                cur,
                                                |ws, v, _| {
                                                    ws.kind_choice = match v {
                                                        "aufgabe" => Some(EntryKind::Aufgabe),
                                                        "gedanke" => Some(EntryKind::Gedanke),
                                                        _ => None,
                                                    }
                                                },
                                                cx,
                                            )
                                        }),
                                )
                                .child(self.mic_button(crate::dictation::Owner::Composer, "mic", cx))
                                .child({
                                    let enabled = !empty && !busy;
                                    let (bg, fg) = if enabled { (t.primary, t.primary_foreground) } else { (a(t.foreground, 0.08), a(t.muted_foreground, 0.8)) };
                                    let hover = a(t.primary, 0.86);
                                    let glow = a(t.foreground, if t.dark { 0.35 } else { 0.18 });
                                    let btn = div()
                                        .id("send")
                                        .flex()
                                        .size(px(30.))
                                        .flex_shrink_0()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(8.))
                                        .bg(bg)
                                        .when(enabled, |d| {
                                            // a soft halo like a lit Hex dot
                                            d.cursor_pointer()
                                                .hover(move |s| s.bg(hover))
                                                .shadow(vec![BoxShadow { color: glow, offset: point(px(0.), px(0.)), blur_radius: px(10.), spread_radius: px(-2.), inset: false }])
                                        })
                                        .map(|d| {
                                            // while the AI formulates, Hex's dots work inside the send button
                                            if busy {
                                                d.bg(a(t.foreground, if t.dark { 0.06 } else { 0.05 })).child(crate::dotscope::working_mini("formulating", &t))
                                            } else {
                                                d.child(gpui_kit::component::Icon::empty().data(SEND_SVG).size(px(14.)).text_color(fg))
                                            }
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| this.formulate(window, cx)));
                                    if enabled {
                                        // lights up once when it becomes available
                                        btn.with_animation("send-on", Animation::new(crate::ui::anim_ms(220)).with_easing(ease_out_quint()), |el, d| el.opacity(0.4 + 0.6 * d)).into_any_element()
                                    } else {
                                        btn.into_any_element()
                                    }
                                }),
                        ),
                    ),
            )
            .when_some(self.proposals(cx), |d, p| d.child(p))
    }

    /// The formulated proposals below the composer: one compact card per entry, then Verwerfen / Speichern.
    fn proposals(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = cx.tokens().clone();
        match &self.formulating {
            Formulating::Failed(e) => Some(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .rounded_xl()
                    .border_1()
                    .border_color(a(t.destructive, 0.25))
                    .bg(over(a(t.destructive, 0.06), t.background))
                    .px_3()
                    .py_2p5()
                    .t_sm()
                    .child(lucide("triangle-alert").size_4().mt_0p5().flex_shrink_0().text_color(t.destructive))
                    .child(div().min_w_0().flex_1().child(e.clone()))
                    .child(button("err-close", BtnVariant::GhostMuted, BtnSize::IconXs, cx).tip(tr!("Schließen", "Close")).child(lucide("x").size_3p5()).on_click(cx.listener(|this, _, _, cx| this.discard_drafts(cx))))
                    .into_any_element(),
            ),
            Formulating::Done { .. } => self.render_draft_forms(cx),
            _ => None,
        }
    }

    /// Stat rows of the details card: (icon, value, label, red, the filter a click sets).
    /// "Überfällig" is only there when something is.
    fn stat_rows(st: Stats) -> Vec<(&'static str, usize, &'static str, bool, Filter)> {
        let mut rows = vec![
            ("circle-dot", st.open, tr!("Offene Aufgaben", "Open tasks"), false, Filter::Open),
            ("!urgent", st.urgent, tr!("Dringend", "Urgent"), st.urgent > 0, Filter::Urgent),
            ("calendar-clock", st.due_soon, tr!("Fällig in 7 Tagen", "Due within 7 days"), false, Filter::DueSoon),
            ("lightbulb", st.thoughts, tr!("Gedanken", "Thoughts"), false, Filter::Thoughts),
            ("circle-check", st.done, tr!("Erledigt", "Done"), false, Filter::Done),
        ];
        if st.overdue > 0 {
            rows.insert(2, ("calendar-clock", st.overdue, tr!("Überfällig", "Overdue"), true, Filter::Overdue));
        }
        rows
    }

    /// A click on a stat row lists what it counts; a click on the active one shows everything again.
    fn toggle_filter(&mut self, f: Filter, cx: &mut Context<Self>) {
        self.filter = if self.filter == f { Filter::All } else { f };
        cx.notify();
    }

    fn stat_icon(icon: &str, red: bool, t: &crate::theme::Tokens, cx: &App) -> AnyElement {
        if icon == "!urgent" {
            // UrgentStatIcon: the priority mark, grey while nothing is urgent
            let base = priority_icon(4, 16., cx);
            return if red { base } else { div().opacity(0.6).child(div().child(crate::ui::priority_mark_grey(16., t))).into_any_element() };
        }
        lucide(icon).size_4().flex_shrink_0().text_color(if red { t.destructive } else { t.muted_foreground }).into_any_element()
    }

    /// "Fortschritt · 1 von 2 Aufgaben · 50 %" above a full-width line (TopicProgress).
    fn progress_block(st: Stats, t: &crate::theme::Tokens) -> Div {
        let tasks = st.open + st.done;
        let complete = st.done >= tasks;
        let pct = (st.done as f32 / tasks.max(1) as f32 * 100.).round() as usize;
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
                    .when(complete, |d| d.child(caps(tr!("Alles erledigt", "All done"), t)))
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .mono()
                            .t_px(11.5, 16.)
                            .text_color(t.faint)
                            .child(trf!("{}/{} Aufgaben", "{}/{} tasks", st.done, tasks))
                            .when(!complete, |d| d.child(div().t_px(13., 16.).text_color(t.foreground).child(format!("{pct}%")))),
                    ),
            )
            .when(!complete, |d| {
                d.child(crate::dotscope::strip("progress-main", st.done as f32 / tasks.max(1) as f32, 2, 4.0, &t))
            })
    }

    fn summary_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        /// The stored summary text (ai::summary_text): a prose block, then "- who | YYYY-MM-DD | what" tasks.
        /// Older summaries carried "Wer · Wann · Was" / "Festgehalten" headers and "- fact" lines: the headers
        /// are dropped and the facts join the prose.
        fn summary_body(text: &str, t: &crate::theme::Tokens) -> Div {
            let mut prose: Vec<String> = vec![];
            let mut tasks: Vec<(String, String, String)> = vec![];
            for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "Wer · Wann · Was" && *l != "Festgehalten") {
                match line.strip_prefix("- ").map(|rest| rest.split(" | ").map(str::trim).collect::<Vec<_>>()) {
                    Some(p) if p.len() == 3 => tasks.push((p[0].to_string(), p[1].to_string(), p[2].to_string())),
                    Some(p) => prose.push(p.join(" | ")),
                    None => prose.push(line.to_string()),
                }
            }
            let mut col = div().flex().flex_col().gap_2p5().px(r(0.625)).pt_1().pb_2().t_px(13., 19.5).text_color(a(t.foreground, 0.86));
            if !prose.is_empty() {
                col = col.child(div().child(prose.join(" ")));
            }
            if !tasks.is_empty() {
                col = col.child(div().flex().flex_col().gap_1().children(tasks.into_iter().map(|(who, when, what)| {
                    // "bis morgen", "bis 18. Dez."; past dates read as they are ("gestern", "3 T. überfällig")
                    let due = match mindpalace_core::time::days_until(&when) {
                        None => String::new(),
                        Some(d) if d < 0 => mindpalace_core::time::format_due(&when),
                        Some(_) => trf!("bis {}", "by {}", mindpalace_core::time::format_due(&when)),
                    };
                    let anon = who.is_empty();
                    div()
                        .flex()
                        .gap_2()
                        .items_baseline()
                        .when(!anon, |d| {
                            d.child(div().flex_shrink_0().mono().t_px(12., 16.).text_color(t.muted_foreground).child(who))
                                .child(div().flex_shrink_0().text_color(t.faint).child("→"))
                        })
                        .when(anon, |d| d.child(div().flex_shrink_0().text_color(t.faint).child("–")))
                        .child(div().min_w_0().flex_1().flex().flex_wrap().items_baseline().gap_x_2().child(div().child(what)).when(!due.is_empty(), |d| {
                            d.child(div().flex_shrink_0().mono().t_px(12., 16.).text_color(t.faint).child(due))
                        }))
                })));
            }
            col
        }
        let t = cx.tokens().clone();
        if !self.search.trim().is_empty() {
            return None;
        }
        let s = match &self.selection {
            Selection::Topic(id) => self.data.topic(id).and_then(|t| t.summary.clone()),
            Selection::All => self.data.view_summaries.get("all").cloned(),
            Selection::Unsorted => self.data.view_summaries.get("unsorted").cloned(),
            _ => None,
        }?;
        let row_hover = if t.dark { hsla(0., 0., 1., 0.08) } else { hsla(0., 0., 0., 0.035) };
        let open_key = format!("sum:{}", self.summary_key().unwrap_or_default());
        let open = self.ui.group_open.contains(&open_key);
        let toggle_key = open_key.clone();
        Some(
            div().p_1p5().flex().flex_col().child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id("summary-row")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let k = toggle_key.clone();
                                note_toggle(&k);
                                this.update_ui(|u| {
                                    if !u.group_open.remove(&k) {
                                        u.group_open.insert(k);
                                    }
                                }, cx);
                            }))
                            .flex()
                            .flex_1()
                            .h_8()
                            .min_w_0()
                            .items_center()
                            .gap_2p5()
                            .rounded_lg()
                            .px(r(0.625))
                            .t_px(13., 19.5)
                            .text_color(a(t.foreground, 0.86))
                            .cursor_pointer()
                            .hover(move |s| s.bg(row_hover))
                            .child(lucide("file-text").size_4().flex_shrink_0().text_color(t.faint))
                            .child(div().min_w_0().flex_1().truncate().child(tr!("Zusammenfassung", "Summary")))
                            .child(div().mono().t_px(12., 16.).text_color(t.faint).child(time::format_date_time(s.at)))
                            .child(turning_chevron(lucide("chevron-down").size_4().flex_shrink_0().text_color(t.muted_foreground), &open_key, open)),
                    )
                    .child({
                        use crate::select::MenuEntry;
                        let copy = s.text.clone();
                        crate::select::menu(
                            "summary-menu-p",
                            button("summary-menu", BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("ellipsis").size(btn_icon_size(BtnSize::IconXs))),
                            vec![
                                MenuEntry::item("refresh-cw", tr!("Neu zusammenfassen", "Summarize again"), |ws, cx| ws.summarize(cx)),
                                MenuEntry::item("copy", tr!("Kopieren", "Copy"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
                                MenuEntry::Separator,
                                MenuEntry::item("trash", tr!("Entfernen", "Remove"), |ws, cx| ws.remove_summary(cx)).destructive(),
                            ],
                            rems(13.),
                            cx,
                        )
                    }),
            )
            .when(open, |d| d.child(reveal_part(summary_body(&s.text, &t), &open_key, "body"))),
        )
    }

    /// DetailsCard inline (single column): stats grid; narrow (< @2xl/stats) shows icon + number only.
    fn details_card(&self, st: Stats, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let tasks = st.open + st.done;
        let line = a(t.border, 0.8);
        let wide = self.page_width.get() >= 42. * crate::REM;
        let summary = self.summary_row(cx);
        let cells: Vec<AnyElement> = Self::stat_rows(st)
            .into_iter()
            .enumerate()
            .map(|(i, (icon, value, label, red, filter))| {
                let on = self.filter == filter;
                let hover = a(t.foreground, if t.dark { 0.03 } else { 0.025 });
                let lit = a(t.foreground, if t.dark { 0.07 } else { 0.05 });
                let cell = div().id(("stat", i)).flex().flex_1().min_w_0().cursor_pointer().hover(move |s| s.bg(hover)).when(i > 0, |d| d.border_l_1().border_color(line))
                    .when(on, |d| d.bg(lit))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_filter(filter, cx)));
                if wide {
                    // shares of the width by label length, so six cells fit without cutting one
                    cell.flex_auto()
                        .flex_col()
                        .items_start()
                        .gap_0p5()
                        .px_3()
                        .py_3()
                        .gap_1()
                        .child(div().mono().t_px(22., 26.).text_color(if red { t.destructive } else if value == 0 { t.faint } else { t.foreground }).child(value.to_string()))
                        .child(div().max_w_full().truncate().t_xs().text_color(t.muted_foreground).child(label))
                        .into_any_element()
                } else {
                    cell.items_center()
                        .justify_center()
                        .gap_1p5()
                        .px_2()
                        .py_2p5()
                        .child(Self::stat_icon(icon, red, &t, cx))
                        .child(div().mono().t_base().text_color(if red { t.destructive } else { t.foreground }).child(value.to_string()))
                        .into_any_element()
                }
            })
            .collect();
        surface_card(&t)
            .when(tasks > 0, |el| el.child(div().border_b_1().border_color(line).map(|d| if wide { d.px_4() } else { d.px_3() }).py(r(0.625)).child(Self::progress_block(st, &t))))
            .child(div().flex().children(cells))
            .when_some(summary, |el, s| el.child(div().border_t_1().border_color(line).child(s)))
    }

    /// DetailsCard as the aside of the two-column layout (DETAILS_CARD + DETAILS_ROW).
    fn details_panel(&self, st: Stats, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let tasks = st.open + st.done;
        let line = a(t.border, 0.65);
        let row_hover = if t.dark { hsla(0., 0., 1., 0.08) } else { hsla(0., 0., 0., 0.035) };
        let summary = self.summary_row(cx);
        surface_card(&t)
            .when(tasks > 0, |el| el.child(div().border_b_1().border_color(line).px_4().pt(r(0.875)).pb_3().child(Self::progress_block(st, &t))))
            .child(div().flex().flex_col().p_1p5().children(Self::stat_rows(st).into_iter().enumerate().map(|(i, (icon, value, label, red, filter))| {
                let on = self.filter == filter;
                div()
                    .id(("stat-row", i))
                    .flex()
                    .h_8()
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_2p5()
                    .rounded_lg()
                    .px(r(0.625))
                    .t_px(13., 19.5)
                    .text_color(if on { t.foreground } else { t.muted_foreground })
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .when(on, |d| d.bg(row_hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_filter(filter, cx)))
                    .child(Self::stat_icon(icon, red, &t, cx))
                    .child(div().min_w_0().flex_1().truncate().child(label))
                    .child(div().mono().text_color(if red { t.destructive } else if value == 0 { t.faint } else { t.foreground }).child(value.to_string()))
            })))
            .when_some(summary, |el, s| el.child(div().border_t_1().border_color(line).child(s)))
    }
}
