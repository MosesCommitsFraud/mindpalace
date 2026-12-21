//! Capture.tsx "Vorschlag": the AI's proposals stay an editable form until "Speichern" — kind, topic (also a
//! new path the AI suggested), title, description, sub-items / bullets, due, recurrence, priority, assignee,
//! remove a draft, "Neu formulieren".

use crate::datepicker::date_picker;
use crate::select::{SelectOption, select};
use crate::settings_view::select_trigger;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::{Formulating, Workspace};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::capture::{self, Draft};
use mindpalace_core::model::EntryKind;
use mindpalace_core::reminders;

pub struct DraftForm {
    pub key: usize,
    pub kind: EntryKind,
    pub topic_path: String,
    pub due: String,
    pub priority: u8,
    pub assignees: Vec<String>,
    pub recurrence: String,
    pub title: Entity<InputState>,
    pub body: Entity<TextareaState>,
    pub bullets: Entity<TextareaState>,
    pub subtasks: Entity<TextareaState>,
}

static NEXT_KEY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

impl DraftForm {
    pub fn new(d: Draft, window: &mut Window, cx: &mut App) -> Self {
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Titel (Pflicht)", "Title (required)")));
        let body = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder(tr!("Beschreibung", "Description")));
        let bullets = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder(tr!("Stichpunkte, einer pro Zeile", "Bullet points, one per line")));
        let subtasks = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder(tr!("Unteraufgaben, eine pro Zeile", "Subtasks, one per line")));
        title.update(cx, |s, cx| s.set_value(d.title.clone(), window, cx));
        body.update(cx, |s, cx| s.set_value(d.body.clone(), window, cx));
        bullets.update(cx, |s, cx| s.set_value(d.bullets.join("\n"), window, cx));
        subtasks.update(cx, |s, cx| s.set_value(d.subtasks.join("\n"), window, cx));
        Self {
            key: NEXT_KEY.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            kind: d.kind,
            topic_path: d.topic_path,
            due: d.due,
            priority: if d.priority > 0 { d.priority.min(4) } else if d.urgent { 4 } else { 0 },
            assignees: d.assignees,
            recurrence: reminders::recurrence_to_string(d.recurrence.as_ref()),
            title,
            body,
            bullets,
            subtasks,
        }
    }

    fn lines(area: &Entity<TextareaState>, cx: &App) -> Vec<String> {
        area.read(cx).value().lines().map(|b| b.trim().trim_start_matches(['-', '•', '*']).trim().to_string()).filter(|b| !b.is_empty()).collect()
    }

    pub fn title_ok(&self, cx: &App) -> bool {
        !self.title.read(cx).value().trim().is_empty()
    }

    pub fn to_draft(&self, cx: &App) -> Draft {
        let task = self.kind == EntryKind::Aufgabe;
        Draft {
            kind: self.kind,
            title: self.title.read(cx).value().trim().to_string(),
            body: self.body.read(cx).value().trim().to_string(),
            bullets: if task { vec![] } else { Self::lines(&self.bullets, cx) },
            topic_path: self.topic_path.trim().to_string(),
            due: if task { self.due.clone() } else { String::new() },
            urgent: task && self.priority == 4,
            subtasks: if task { Self::lines(&self.subtasks, cx) } else { vec![] },
            assignees: if task { self.assignees.clone() } else { vec![] },
            recurrence: if task { capture::parse_recurrence(&self.recurrence) } else { None },
            priority: if task { self.priority } else { 0 },
        }
    }
}

impl Workspace {
    /// Formulating::Done arrives without a window (background task): the forms are built on the next render.
    pub fn sync_draft_forms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Formulating::Done { drafts, forms, .. } = &mut self.formulating
            && !drafts.is_empty()
        {
            forms.extend(drafts.drain(..).map(|d| DraftForm::new(d, window, cx)));
            self.drafts_invalid = false;
        }
    }

    fn draft_mut(&mut self, key: usize) -> Option<&mut DraftForm> {
        if self.shared.as_ref().is_some_and(|f| f.key == key) {
            return self.shared.as_mut();
        }
        match &mut self.formulating {
            Formulating::Done { forms, .. } => forms.iter_mut().find(|f| f.key == key),
            _ => None,
        }
    }

    fn remove_draft(&mut self, key: usize, cx: &mut Context<Self>) {
        if self.shared.as_ref().is_some_and(|f| f.key == key) {
            self.shared = None;
            cx.notify();
            return;
        }
        if let Formulating::Done { forms, active, .. } = &mut self.formulating {
            forms.retain(|f| f.key != key);
            if forms.is_empty() {
                self.discard_drafts(cx);
                return;
            }
            *active = (*active).min(forms.len() - 1);
        }
        cx.notify();
    }

    /// The proposal card below the composer (Capture.tsx drafts).
    pub fn render_draft_forms(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Formulating::Done { forms, active, provider, model, secs, .. } = &self.formulating else { return None };
        let form = forms.get(*active)?;
        let t = cx.tokens().clone();
        let n = forms.len();
        let meta = if provider.is_empty() {
            String::new()
        } else {
            format!("{}  {:.1} s", model.clone().unwrap_or_else(|| mindpalace_core::run_ai::provider_label(&self.settings, provider)), secs)
        };
        let mut topics: Vec<String> = self.data.topics.iter().filter(|t| !t.archived).map(|t| self.data.topic_path(&t.id)).collect();
        topics.sort_by_key(|p| mindpalace_core::markdown::de_key(p));

        let page = *active + 1;
        let nav = |icon: &'static str, tip: &'static str, forward: bool, cx: &mut Context<Self>| {
            button(icon, BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                .tip(tip)
                .child(lucide(icon).size_4())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Formulating::Done { active, forms, .. } = &mut this.formulating {
                        let count = forms.len();
                        if count > 1 {
                            *active = (*active + if forward { 1 } else { count - 1 }) % count;
                            cx.notify();
                        }
                    }
                }))
        };
        Some(
            div()
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(10.))
                .border_1()
                .border_color(t.border)
                .bg(t.card)
                .shadow(plate_shadow(&t))
                .when(n > 1, |d| d.child(
                    div().flex().items_center().justify_center().gap_2().py_2()
                        .border_b_1().border_color(a(t.border, 0.5))
                        .child(nav("chevron-left", tr!("Vorheriger Vorschlag", "Previous suggestion"), false, cx))
                        .child(div().t_sm().medium().child(trf!("Vorschlag {page} von {n}", "Suggestion {page} of {n}")))
                        .child(nav("chevron-right", tr!("Nächster Vorschlag", "Next suggestion"), true, cx))
                ))
                .when(n > 1, |d| d.child(self.render_draft_list(forms, *active, cx)))
                .child(self.render_draft_form(form, &topics, cx))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2p5()
                        .border_t_1()
                        .border_color(a(t.border, 0.5))
                        .child(div().flex_1().mono().t_px(11.5, 16.).text_color(t.faint).child(meta))
                        .when(n > 1, |d| {
                            let key = form.key;
                            d.child(
                                button("drafts-save-one", BtnVariant::Outline, BtnSize::Sm, cx)
                                    .tip(tr!("Nur diesen Vorschlag speichern, die anderen bleiben offen", "Save only this suggestion, the others stay open"))
                                    .child(lucide("check").size_3p5())
                                    .child(tr!("Diesen speichern", "Save this one"))
                                    .on_click(cx.listener(move |this, _, window, cx| this.accept_draft(key, window, cx))),
                            )
                        })
                        .child(button("drafts-discard", BtnVariant::Ghost, BtnSize::Sm, cx).child(if n > 1 { tr!("Alle verwerfen", "Discard all") } else { tr!("Verwerfen", "Discard") }).on_click(cx.listener(|this, _, _, cx| this.discard_drafts(cx))))
                        .when(self.import_source.is_none(), |d| {
                            d.child(
                                button("drafts-again", BtnVariant::Ghost, BtnSize::Sm, cx)
                                    .child(lucide("refresh-cw").size_3p5())
                                    .child(tr!("Neu formulieren", "Rewrite"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.formulating = Formulating::Idle;
                                        this.formulate(window, cx);
                                    })),
                            )
                        })
                        .child(
                            button("drafts-save", BtnVariant::Primary, BtnSize::Sm, cx)
                                .child(lucide("check").size_4())
                                .child(if n == 1 { tr!("Speichern", "Save").to_string() } else { trf!("{n} speichern", "Save {n}") })
                                .on_click(cx.listener(|this, _, window, cx| this.accept_drafts(window, cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// All proposals at a glance: click one to check it in the form below, save or drop each on its own.
    fn render_draft_list(&self, forms: &[DraftForm], active: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let mut list = div().flex().flex_col().gap_0p5().px_2().py_1p5().border_b_1().border_color(a(t.border, 0.5));
        for (i, f) in forms.iter().enumerate() {
            let key = f.key;
            let on = i == active;
            let title = f.title.read(cx).value().trim().to_string();
            let task = f.kind == EntryKind::Aufgabe;
            let path = f.topic_path.trim().to_string();
            let hover = t.accent;
            list = list.child(
                div()
                    .id(("dr-row", key))
                    .flex()
                    .min_w_0()
                    .h_8()
                    .items_center()
                    .gap_2()
                    .pl_2()
                    .pr_1()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.accent))
                    .when(!on, |d| d.hover(move |s| s.bg(hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Formulating::Done { active, forms, .. } = &mut this.formulating
                            && let Some(i) = forms.iter().position(|f| f.key == key)
                        {
                            *active = i;
                            cx.notify();
                        }
                    }))
                    .child(lucide(if task { "square-check" } else { "lightbulb" }).size_3p5().flex_shrink_0().text_color(t.muted_foreground))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .t_sm()
                            .when(on, |d| d.medium())
                            .when(title.is_empty(), |d| d.text_color(t.faint))
                            .child(if title.is_empty() { tr!("(ohne Titel)", "(no title)").to_string() } else { title }),
                    )
                    .when(task && !f.assignees.is_empty(), |d| d.child(div().flex().flex_shrink_0().gap_1().children(f.assignees.iter().map(|c| crate::entries::assignee_pill(c, &self.data, &t)))))
                    .when(!path.is_empty(), |d| d.child(div().max_w(rems(12.)).flex_shrink_0().truncate().t_xs().text_color(t.muted_foreground).child(path)))
                    .child(
                        button(("dr-row-save", key), BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                            .tip(tr!("Diesen Vorschlag speichern", "Save this suggestion"))
                            .child(lucide("check").size_3p5())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.accept_draft(key, window, cx);
                            })),
                    )
                    .child(
                        button(("dr-row-drop", key), BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                            .tip(tr!("Diesen Vorschlag verwerfen", "Discard this suggestion"))
                            .child(lucide("x").size_3p5())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_draft(key, cx);
                            })),
                    ),
            );
        }
        list.into_any_element()
    }

    pub(crate) fn render_draft_form(&self, f: &DraftForm, topics: &[String], cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let key = f.key;
        let task = f.kind == EntryKind::Aufgabe;

        let kind_sel = select(
            ("dr-kind", key),
            select_trigger(("dr-kind-t", key), None, if task { tr!("Aufgabe", "Task").into() } else { tr!("Gedanke", "Thought").into() }, rems(8.), cx),
            rems(8.),
            vec![SelectOption::new("aufgabe", tr!("Aufgabe", "Task")), SelectOption::new("gedanke", tr!("Gedanke", "Thought"))],
            if task { "aufgabe" } else { "gedanke" },
            move |ws, v, cx| {
                if let Some(f) = ws.draft_mut(key) {
                    f.kind = if v == "aufgabe" { EntryKind::Aufgabe } else { EntryKind::Gedanke };
                }
                cx.notify();
            },
            cx,
        );

        // the AI may propose a folder that does not exist yet: it stays pickable, marked "neu"
        let path = f.topic_path.trim().to_string();
        let known = path.is_empty() || capture::find_topic_by_path(&self.data, &path).is_some();
        let mut opts = vec![SelectOption::new("", tr!("Unsortiert", "Unsorted")).icon(|| lucide("inbox"))];
        if !known {
            opts.push(SelectOption::new(path.clone(), trf!("{path} (neu)", "{path} (new)")).icon(|| lucide("folder-plus")));
        }
        opts.extend(topics.iter().map(|p| SelectOption::new(p.clone(), p.clone()).icon(|| lucide("folder"))));
        let topic_label = if path.is_empty() { tr!("Unsortiert", "Unsorted").to_string() } else if known { path.clone() } else { trf!("{path} (neu)", "{path} (new)") };
        let topic_sel = select(
            ("dr-topic", key),
            select_trigger(("dr-topic-t", key), Some(lucide(if path.is_empty() { "inbox" } else if known { "folder" } else { "folder-plus" })), topic_label, rems(16.), cx),
            rems(18.),
            opts,
            &path,
            move |ws, v, cx| {
                if let Some(f) = ws.draft_mut(key) {
                    f.topic_path = v.to_string();
                }
                cx.notify();
            },
            cx,
        );

        let due_picker = date_picker(
            &format!("dr-due-{key}"),
            &f.due.clone(),
            false,
            tr!("Kein Termin", "No due date"),
            rems(10.),
            move |ws, v, cx| {
                if let Some(f) = ws.draft_mut(key) {
                    f.due = v;
                }
                cx.notify();
            },
            self,
            cx,
        );
        let rec_opts = reminders::recurrence_options(&f.recurrence);
        let rec_label = rec_opts.iter().find(|(v, _)| *v == f.recurrence).map(|(_, l)| l.clone()).unwrap_or_default();
        let rec_sel = select(
            ("dr-rec", key),
            select_trigger(("dr-rec-t", key), Some(lucide("repeat")), rec_label, rems(11.), cx),
            rems(11.),
            rec_opts.into_iter().map(|(v, l)| SelectOption::new(v, l)).collect(),
            &f.recurrence.clone(),
            move |ws, v, cx| {
                if let Some(f) = ws.draft_mut(key) {
                    f.recurrence = v.to_string();
                }
                cx.notify();
            },
            cx,
        );
        let prio_sel = select(
            ("dr-prio", key),
            select_trigger(("dr-prio-t", key), Some(lucide("signal")), crate::ui::priority_label(f.priority).to_string(), rems(10.), cx),
            rems(10.),
            (0..5).map(|p| SelectOption::new(p.to_string(), crate::ui::priority_label(p as u8)).glyph(move |t| crate::ui::priority_glyph(p as u8, 13., t))).collect(),
            &f.priority.to_string(),
            move |ws, v, cx| {
                if let Some(f) = ws.draft_mut(key) {
                    f.priority = v.parse().unwrap_or(0);
                }
                cx.notify();
            },
            cx,
        );
        let chips = self.assignee_chips(format!("dr-as-{key}"), &f.assignees, move |ws, codes| {
            if let Some(f) = ws.draft_mut(key) {
                f.assignees = codes;
            }
        }, cx);

        let bad_title = self.drafts_invalid && !f.title_ok(cx);
        let field_bg = if t.dark { a(t.foreground, 0.035) } else { t.card };
        let field = div().rounded_control().border_1().border_color(if bad_title { t.destructive } else { t.border }).bg(field_bg).px_3().py_1p5();
        let area = |el: AnyElement| div().flex_1().min_w(rems(14.)).rounded_control().border_1().border_color(t.border).bg(field_bg).pl(px(4.)).pr_1().py_0p5().child(el);

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .px_4()
            .py_3p5()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(kind_sel)
                    .child(topic_sel)
                    .child(div().flex_1())
                    .child(
                        button(("dr-remove", key), BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                            .tip(tr!("Diesen Vorschlag entfernen", "Remove this suggestion"))
                            .child(lucide("trash-2").size_3p5())
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_draft(key, cx))),
                    ),
            )
            .child(field.child(Input::new(&f.title).appearance(false).px_0().t_base().medium()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(area(Textarea::new(&f.body).appearance(false).into_any_element()))
                    .when(task, |d| d.child(area(Textarea::new(&f.subtasks).appearance(false).into_any_element())))
                    .when(!task, |d| d.child(area(Textarea::new(&f.bullets).appearance(false).into_any_element()))),
            )
            .when(task, |d| d.child(div().flex().flex_wrap().items_center().gap_2().child(due_picker).child(rec_sel).child(prio_sel)))
            .when(task, |d| d.child(div().flex().min_w_0().items_center().gap_2().child(div().flex_shrink_0().child(caps(tr!("Bearbeiter", "Assignee"), &t))).child(chips)))
            .into_any_element()
    }
}
