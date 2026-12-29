//! EntryRow.tsx EntryEditor: the row turns into a form (kind, folder, title, body / bullets, subtasks, due,
//! priority, assignee, reminder, recurrence). Ctrl+Enter saves, Escape cancels.

use crate::datepicker::date_picker;
use crate::select::{SelectOption, select};
use crate::settings_view::select_trigger;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::{Entry, EntryKind, Subtask};
use mindpalace_core::{capture, reminders, time};

pub struct EditDraft {
    pub id: String,
    pub kind: EntryKind,
    pub topic: Option<String>,
    pub due: String,
    pub priority: u8,
    pub assignees: Vec<String>,
    pub remind: String,
    pub recurrence: String,
    pub title: Entity<InputState>,
    pub body: Entity<TextareaState>,
    pub bullets: Entity<TextareaState>,
    pub subtasks: Vec<crate::subtasks::SubtaskDraft>,
    /// The entry when the editor opened.
    pub opened: Entry,
}

impl Workspace {
    /// AssigneeChips: "Ohne" plus every person as a pill that toggles them (several at once), picked ones in
    /// the person's colour. `on_pick` gets the new list.
    pub fn assignee_chips(&self, prefix: String, current: &[String], on_pick: impl Fn(&mut Workspace, Vec<String>) + Clone + 'static, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let mut codes = self.data.assignees.clone();
        for c in current {
            if !codes.contains(c) {
                codes.push(c.clone());
            }
        }
        let mut row = div().flex().flex_wrap().items_center().gap_1();
        for (i, code) in std::iter::once(String::new()).chain(codes).enumerate() {
            let on = if code.is_empty() { current.is_empty() } else { current.contains(&code) };
            let hover = t.accent;
            let next: Vec<String> = if code.is_empty() {
                vec![]
            } else if on {
                current.iter().filter(|c| **c != code).cloned().collect()
            } else {
                current.iter().cloned().chain(std::iter::once(code.clone())).collect()
            };
            let pick = on_pick.clone();
            let me = !code.is_empty() && self.data.me.as_ref() == Some(&code);
            row = row.child(
                div()
                    .id(SharedString::from(format!("{prefix}-{i}")))
                    .flex()
                    .h_6()
                    .items_center()
                    .px_2()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .mono()
                    .t_px(12.5, 16.)
                    .border_1()
                    .map(|d| {
                        if !on {
                            d.border_color(t.border).text_color(t.muted_foreground).hover(move |s| s.bg(hover))
                        } else if code.is_empty() {
                            d.bg(t.primary).text_color(t.primary_foreground).border_color(t.primary)
                        } else {
                            // the person's own colour
                            let (bg, fg) = crate::entries::assignee_tint(&code, &self.data, &t);
                            d.bg(bg).text_color(fg).border_color(a(fg, 0.5))
                        }
                    })
                    .when(me, |d| d.tip(tr!("Das bist du", "That's you")))
                    .child(if code.is_empty() { tr!("Ohne", "None").to_string() } else { code.clone() })
                    .on_click(cx.listener(move |ws, _, _, cx| {
                        pick(ws, next.clone());
                        cx.notify();
                    })),
            );
        }
        row
    }

    pub fn start_edit(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.save_subtask_edit(cx);
        let Some(e) = self.data.entries.iter().find(|e| e.id == id).cloned() else { return };
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Titel (Pflicht)", "Title (required)")));
        let body = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10).placeholder(if e.is_task() { tr!("Beschreibung", "Description") } else { tr!("Kernsatz", "Key point") }));
        let bullets = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 10).placeholder(tr!("Stichpunkte, einer pro Zeile (z. B. „Offen: Rücksprache mit TB“)", "Bullet points, one per line (e.g. “Open: check with TB”)")));
        title.update(cx, |s, cx| {
            s.set_value(e.title.clone(), window, cx);
            s.focus(window, cx);
        });
        body.update(cx, |s, cx| s.set_value(e.body.clone(), window, cx));
        bullets.update(cx, |s, cx| s.set_value(e.bullets.join("\n"), window, cx));
        let subtasks = e.subtasks.iter().map(|s| self.subtask_draft(s.clone(), window, cx)).collect();
        self.edit = Some(EditDraft {
            id: e.id.clone(),
            kind: e.kind,
            topic: e.topic_id.clone(),
            due: e.due.clone().unwrap_or_default(),
            priority: e.priority,
            assignees: e.who().to_vec(),
            remind: e.remind_at.map(time::to_local_input).unwrap_or_default(),
            recurrence: reminders::recurrence_to_string(e.recurrence.as_ref()),
            title,
            body,
            bullets,
            subtasks,
            opened: e,
        });
        cx.notify();
    }

    pub fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    pub fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ed) = self.edit.as_ref() else { return };
        let (title, tags) = capture::strip_tags(&self.data, &ed.title.read(cx).value());
        if title.trim().is_empty() {
            return;
        }
        let body = ed.body.read(cx).value().trim().to_string();
        let bullets: Vec<String> = ed
            .bullets
            .read(cx)
            .value()
            .lines()
            .map(|b| b.trim().trim_start_matches(['-', '•', '*']).trim().to_string())
            .filter(|b| !b.is_empty())
            .collect();
        let (id, kind, topic, due, priority, mut who, remind, recurrence) =
            (ed.id.clone(), ed.kind, ed.topic.clone(), ed.due.clone(), ed.priority, ed.assignees.clone(), ed.remind.clone(), ed.recurrence.clone());
        who.extend(tags);
        let subtasks: Vec<Subtask> = ed.subtasks.iter().map(|s| Subtask { id: s.id.clone(), text: s.input.read(cx).value().trim().to_string(), done: s.done }).collect();
        let opened = ed.opened.clone();
        let known: Vec<String> = opened.subtasks.iter().map(|s| s.id.clone()).collect();
        let task = kind == EntryKind::Aufgabe;
        let title = title.trim().to_string();
        self.commit(
            trf!("„{title}“ bearbeitet", "Edited “{title}”"),
            move |d| {
                let who = if task { who } else { vec![] };
                for a in &who {
                    if !d.assignees.contains(a) {
                        d.assignees.push(a.clone());
                    }
                }
                // Deleted on another device in the meantime: what was just written is worth more.
                if !d.entries.iter().any(|e| e.id == id) {
                    d.trash.retain(|x| x.pointer("/entry/id").and_then(|v| v.as_str()) != Some(id.as_str()));
                    d.entries.push(opened.clone());
                }
                let Some(slot) = d.entries.iter_mut().find(|e| e.id == id) else { return };
                let now = slot.clone();
                let mut edited = if mindpalace_core::edits::differs(&opened, &now) { opened.clone() } else { now.clone() };
                let e = &mut edited;
                e.kind = kind;
                e.title = title;
                e.body = body;
                e.bullets = if task { vec![] } else { bullets };
                mindpalace_core::ops::set_subtasks(e, subtasks, &known);
                e.due = (task && !due.is_empty()).then_some(due);
                let p = if task { priority } else { 0 };
                e.priority = p;
                e.urgent = p == 4;
                e.set_who(who);
                e.topic_id = topic;
                e.remind_at = time::from_local_input(&remind);
                e.recurrence = if task { capture::parse_recurrence(&recurrence) } else { None };
                e.updated_at = time::now_ms();
                *slot = mindpalace_core::edits::merge(&opened, edited, &now);
            },
            cx,
        );
        self.edit = None;
        window.focus(&self.focus, cx);
    }

    /// The editor in place of the entry row.
    pub fn render_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(ed) = self.edit.as_ref() else { return div().into_any_element() };
        let t = cx.tokens().clone();
        let task = ed.kind == EntryKind::Aufgabe;
        let entry = self.data.entries.iter().find(|e| e.id == ed.id);
        let title_ok = !capture::strip_tags(&self.data, &ed.title.read(cx).value()).0.trim().is_empty();

        let kind_sel = select(
            "ed-kind",
            select_trigger("ed-kind-t", None, if task { tr!("Aufgabe", "Task").into() } else { tr!("Gedanke", "Thought").into() }, rems(8.), cx),
            rems(8.),
            vec![SelectOption::new("aufgabe", tr!("Aufgabe", "Task")), SelectOption::new("gedanke", tr!("Gedanke", "Thought"))],
            if task { "aufgabe" } else { "gedanke" },
            |ws, v, _| {
                if let Some(ed) = ws.edit.as_mut() {
                    ed.kind = if v == "aufgabe" { EntryKind::Aufgabe } else { EntryKind::Gedanke };
                }
            },
            cx,
        );
        let mut topics: Vec<(String, String)> = self.data.topics.iter().filter(|t| !t.archived).map(|t| (t.id.clone(), self.data.topic_path(&t.id))).collect();
        topics.sort_by_key(|(_, p)| mindpalace_core::markdown::de_key(p));
        let mut topic_opts = vec![SelectOption::new("", tr!("Unsortiert", "Unsorted")).icon(|| lucide("inbox"))];
        topic_opts.extend(topics.into_iter().map(|(id, p)| SelectOption::new(id, p).icon(|| lucide("folder"))));
        let topic_label = ed.topic.as_deref().map(|id| self.data.topic_path(id)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into());
        let topic_sel = select(
            "ed-topic",
            select_trigger("ed-topic-t", Some(lucide(if ed.topic.is_some() { "folder" } else { "inbox" })), topic_label, rems(16.), cx),
            rems(18.),
            topic_opts,
            ed.topic.as_deref().unwrap_or(""),
            |ws, v, _| {
                if let Some(ed) = ws.edit.as_mut() {
                    ed.topic = (!v.is_empty()).then(|| v.to_string());
                }
            },
            cx,
        );

        let due_picker = date_picker(
            "ed-due",
            &ed.due.clone(),
            false,
            tr!("Kein Termin", "No due date"),
            rems(10.),
            |ws, v, _| {
                let time = ws.settings.default_reminder_time().to_string();
                let Some(ed) = ws.edit.as_mut() else { return };
                // a reminder that still is the default one moves along with the due date
                let old_default = (!ed.due.is_empty()).then(|| reminders::default_remind_at(Some(&ed.due), &time, 0)).flatten();
                let current = time::from_local_input(&ed.remind);
                if !time.is_empty() && ed.kind == EntryKind::Aufgabe && (current.is_none() || current == old_default) {
                    ed.remind = if v.is_empty() { String::new() } else { reminders::default_remind_at(Some(&v), &time, time::now_ms()).map(time::to_local_input).unwrap_or_default() };
                }
                ed.due = v;
            },
            self,
            cx,
        );
        let prio_sel = select(
            "ed-prio",
            select_trigger("ed-prio-t", Some(lucide("signal")), crate::ui::priority_label(ed.priority).to_string(), rems(10.), cx),
            rems(10.),
            (0..5).map(|p| SelectOption::new(p.to_string(), crate::ui::priority_label(p as u8)).glyph(move |t| crate::ui::priority_glyph(p as u8, 13., t))).collect(),
            &ed.priority.to_string(),
            |ws, v, _| {
                if let Some(ed) = ws.edit.as_mut() {
                    ed.priority = v.parse().unwrap_or(0);
                }
            },
            cx,
        );
        let chips = self.assignee_chips("ed-as".into(), &ed.assignees, |ws, codes| {
            if let Some(ed) = ws.edit.as_mut() {
                ed.assignees = codes;
            }
        }, cx);
        let remind_picker = date_picker(
            "ed-remind",
            &ed.remind.clone(),
            true,
            tr!("Keine Erinnerung", "No reminder"),
            rems(13.),
            |ws, v, _| {
                if let Some(ed) = ws.edit.as_mut() {
                    ed.remind = v;
                }
            },
            self,
            cx,
        );
        let rec_opts = reminders::recurrence_options(&ed.recurrence);
        let rec_label = rec_opts.iter().find(|(v, _)| *v == ed.recurrence).map(|(_, l)| l.clone()).unwrap_or_default();
        let rec_sel = select(
            "ed-rec",
            select_trigger("ed-rec-t", Some(lucide("repeat")), rec_label, rems(11.), cx),
            rems(11.),
            rec_opts.into_iter().map(|(v, l)| SelectOption::new(v, l)).collect(),
            &ed.recurrence.clone(),
            |ws, v, _| {
                if let Some(ed) = ws.edit.as_mut() {
                    ed.recurrence = v.to_string();
                }
            },
            cx,
        );
        // Verknüpfungen: chips with jump / remove, and "Verknüpfen …" (the palette's entry search)
        let links = entry.map(|e| {
            let eid = e.id.clone();
            let add = button("ed-link", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                .child(lucide("link-2").size_3p5())
                .child(tr!("Verknüpfen …", "Link to …"))
                .on_click(cx.listener(move |ws, _, w, cx| ws.open_palette(crate::palette::Palette::LinkEntry(eid.clone()), w, cx)));
            match self.link_row(e, true, cx) {
                Some(row) => row.child(add),
                None => div().flex().items_center().child(add),
            }
        });
        let subtasks = if task { self.subtask_fields(cx) } else { None };
        let field = |el: AnyElement| div().rounded_control().border_1().border_color(t.border).bg(if t.dark { a(t.foreground, 0.035) } else { t.card }).px_3().py_1p5().child(el);
        // the kit's textarea brings its own inset: keep its text on the title's edge
        let area = |el: AnyElement| div().rounded_control().border_1().border_color(t.border).bg(if t.dark { a(t.foreground, 0.035) } else { t.card }).pl(px(4.)).pr_1().py_0p5().child(el);

        // links are changed right here, everything else comes from outside
        let changed = self.devices_ui.paired()
            && entry.is_none_or(|e| mindpalace_core::edits::differs(&ed.opened, &Entry { links: ed.opened.links.clone(), ..e.clone() }));
        let note = changed.then(|| {
            if entry.is_none() {
                tr!("Dieser Eintrag wurde auf einem anderen Gerät gelöscht. Speichern legt ihn wieder an.", "This entry was deleted on another device. Saving brings it back.")
            } else {
                tr!("Dieser Eintrag hat sich inzwischen geändert. Beim Speichern bleiben deine Änderungen, alles andere kommt vom neuen Stand.", "This entry has changed in the meantime. Saving keeps your changes and takes everything else from the new state.")
            }
        });

        div()
            .flex()
            .flex_col()
            .gap_3()
            .bg(t.card)
            .px_4()
            .py_3()
            .when_some(note, |d, n| d.child(div().rounded_control().border_1().border_color(t.border).bg(t.muted).px_2p5().py_1p5().t_xs().text_color(t.foreground).child(n)))
            .child(div().flex().flex_wrap().items_center().gap_2().child(kind_sel).child(topic_sel))
            .child(field(Input::new(&ed.title).appearance(false).px_0().t_base().medium().into_any_element()))
            .child(area(Textarea::new(&ed.body).appearance(false).into_any_element()))
            .when(!task, |d| d.child(area(Textarea::new(&ed.bullets).appearance(false).into_any_element())))
            .when_some(subtasks, |d, s| d.child(s))
            .when(task, |d| d.child(div().flex().flex_wrap().items_center().gap_2().child(due_picker).child(prio_sel)))
            .when(task, |d| d.child(div().flex().min_w_0().items_center().gap_2().child(div().flex_shrink_0().child(caps(tr!("Bearbeiter", "Assignee"), &t))).child(chips)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().flex().items_center().gap_1p5().text_color(t.faint).child(lucide("bell").size_3()).child(caps(tr!("Erinnerung", "Reminder"), &t)))
                    .child(remind_picker)
                    .when(task, |d| d.child(rec_sel)),
            )
            .when_some(links, |d, l| d.child(l))
            .when_some(entry, |d, e| {
                d.child(div().mono().t_px(12., 16.).text_color(t.faint).child(trf!("Erstellt {} · geändert {}", "Created {} · edited {}", time::format_date(e.created_at), time::format_date(e.updated_at))))
                    .when(!e.original.is_empty(), |d| {
                        d.child(div().rounded_control().border_1().border_color(a(t.border, 0.7)).bg(t.muted).px_2p5().py_1p5().t_xs().text_color(t.muted_foreground).child(trf!("Ursprüngliche Notiz: {}", "Original note: {}", e.original)))
                    })
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("ed-cancel", BtnVariant::Ghost, BtnSize::Sm, cx).child(tr!("Abbrechen", "Cancel")).on_click(cx.listener(|ws, _, window, cx| ws.cancel_edit(window, cx))))
                    .child(
                        button("ed-save", BtnVariant::Primary, BtnSize::Sm, cx)
                            .when(!title_ok, |b| b.opacity(0.5))
                            .child(tr!("Speichern", "Save"))
                            .on_click(cx.listener(|ws, _, window, cx| ws.save_edit(window, cx))),
                    ),
            )
            .into_any_element()
    }
}
