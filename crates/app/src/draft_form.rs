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

const PRIORITY: [&str; 5] = ["Keine Priorität", "Niedrig", "Mittel", "Hoch", "Dringend"];

pub struct DraftForm {
    pub key: usize,
    pub kind: EntryKind,
    pub topic_path: String,
    pub due: String,
    pub priority: u8,
    pub assignee: String,
    pub recurrence: String,
    pub title: Entity<InputState>,
    pub body: Entity<TextareaState>,
    pub bullets: Entity<TextareaState>,
    pub subtasks: Entity<TextareaState>,
}

static NEXT_KEY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

impl DraftForm {
    pub fn new(d: Draft, window: &mut Window, cx: &mut App) -> Self {
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Titel (Pflicht)"));
        let body = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder("Beschreibung"));
        let bullets = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder("Stichpunkte, einer pro Zeile"));
        let subtasks = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 10).placeholder("Unteraufgaben, eine pro Zeile"));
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
            assignee: d.assignee,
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
            assignee: if task { self.assignee.clone() } else { String::new() },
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
        match &mut self.formulating {
            Formulating::Done { forms, .. } => forms.iter_mut().find(|f| f.key == key),
            _ => None,
        }
    }

    fn remove_draft(&mut self, key: usize, cx: &mut Context<Self>) {
        if let Formulating::Done { forms, .. } = &mut self.formulating {
            forms.retain(|f| f.key != key);
            if forms.is_empty() {
                self.discard_drafts(cx);
                return;
            }
        }
        cx.notify();
    }

    /// The proposal card below the composer (Capture.tsx drafts).
    pub fn render_draft_forms(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Formulating::Done { forms, provider, model, secs, .. } = &self.formulating else { return None };
        if forms.is_empty() {
            return None;
        }
        let t = cx.tokens().clone();
        let n = forms.len();
        let meta = if provider.is_empty() {
            String::new()
        } else {
            format!("{}  {:.1} s", model.clone().unwrap_or_else(|| mindpalace_core::run_ai::provider_label(&self.settings, provider)), secs)
        };
        let mut topics: Vec<String> = self.data.topics.iter().filter(|t| !t.archived).map(|t| self.data.topic_path(&t.id)).collect();
        topics.sort_by_key(|p| mindpalace_core::markdown::de_key(p));

        let rows: Vec<AnyElement> = forms.iter().enumerate().map(|(i, f)| self.render_draft_form(i, f, &topics, cx)).collect();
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
                .child(
                    div()
                        .flex()
                        .h_10()
                        .items_center()
                        .gap_2()
                        .pl_4()
                        .pr_2()
                        .border_b_1()
                        .border_color(a(t.border, 0.5))
                        .child(div().t_sm().medium().child("Vorschlag"))
                        .child(div().t_xs().text_color(t.muted_foreground).child(if n == 1 { "1 Eintrag".to_string() } else { format!("{n} Einträge") }))
                        .child(div().flex_1())
                        .child(button("drafts-close", BtnVariant::GhostMuted, BtnSize::IconXs, cx).tip("Verwerfen").child(lucide("x").size_3p5()).on_click(cx.listener(|this, _, _, cx| this.discard_drafts(cx)))),
                )
                .children(rows)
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
                        .when(self.import_source.is_none(), |d| {
                            d.child(
                                button("drafts-again", BtnVariant::Ghost, BtnSize::Sm, cx)
                                    .child(lucide("refresh-cw").size_3p5())
                                    .child("Neu formulieren")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.formulating = Formulating::Idle;
                                        this.formulate(window, cx);
                                    })),
                            )
                        })
                        .child(
                            button("drafts-save", BtnVariant::Primary, BtnSize::Sm, cx)
                                .child(lucide("check").size_4())
                                .child(if n == 1 { "Speichern".to_string() } else { format!("{n} speichern") })
                                .on_click(cx.listener(|this, _, window, cx| this.accept_drafts(window, cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_draft_form(&self, i: usize, f: &DraftForm, topics: &[String], cx: &mut Context<Self>) -> AnyElement {
        let t = cx.tokens().clone();
        let key = f.key;
        let task = f.kind == EntryKind::Aufgabe;

        let kind_sel = select(
            ("dr-kind", key),
            select_trigger(("dr-kind-t", key), None, if task { "Aufgabe".into() } else { "Gedanke".into() }, rems(8.), cx),
            rems(8.),
            vec![SelectOption::new("aufgabe", "Aufgabe"), SelectOption::new("gedanke", "Gedanke")],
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
        let mut opts = vec![SelectOption::new("", "Unsortiert").icon(|| lucide("inbox"))];
        if !known {
            opts.push(SelectOption::new(path.clone(), format!("{path} (neu)")).icon(|| lucide("folder-plus")));
        }
        opts.extend(topics.iter().map(|p| SelectOption::new(p.clone(), p.clone()).icon(|| lucide("folder"))));
        let topic_label = if path.is_empty() { "Unsortiert".to_string() } else if known { path.clone() } else { format!("{path} (neu)") };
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
            "Kein Termin",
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
            select_trigger(("dr-prio-t", key), Some(lucide("signal")), PRIORITY[f.priority.min(4) as usize].to_string(), rems(10.), cx),
            rems(10.),
            (0..5).map(|p| SelectOption::new(p.to_string(), PRIORITY[p]).glyph(move |t| if p == 4 { crate::ui::dot_level(3, 3, 13., t.destructive, t).into_any_element() } else { crate::ui::dot_level(p, 3, 13., t.foreground, t).into_any_element() })).collect(),
            &f.priority.to_string(),
            move |ws, v, cx| {
                if let Some(f) = ws.draft_mut(key) {
                    f.priority = v.parse().unwrap_or(0);
                }
                cx.notify();
            },
            cx,
        );
        let chips = self.assignee_chips(format!("dr-as-{key}"), &f.assignee, move |ws, code| {
            if let Some(f) = ws.draft_mut(key) {
                f.assignee = code;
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
            .when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.5)))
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
                            .tip("Entfernen")
                            .child(lucide("x").size_3p5())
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
            .when(task, |d| d.child(div().flex().min_w_0().items_center().gap_2().child(div().flex_shrink_0().child(caps("Bearbeiter", &t))).child(chips)))
            .into_any_element()
    }
}
