//! Bearbeiter page (PeopleView.tsx) and the trash list (MainView.tsx TrashList).

use crate::entries::assignee_pill;
use crate::state::{Derived, is_open_task};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::Entry;
use mindpalace_core::time;
use serde_json::Value;

const TRASH_DAYS: i64 = 30;

impl Workspace {
    /// openPerson (view.ts): the Bearbeiter page with this person's card open.
    pub fn open_person(&mut self, code: &str, cx: &mut Context<Self>) {
        self.people_toggled.remove(code);
        self.sidebar_open = false;
        self.select(crate::state::Selection::People, cx);
        cx.notify();
    }

    /// People in the list: managed codes, then codes only used on tasks (exportTasks.ts peopleCodes).
    fn people_codes(&self, d: &Derived) -> Vec<String> {
        let mut extra: Vec<String> = self
            .data
            .entries
            .iter()
            .filter(|e| d.is_active(e) && e.is_task())
            .flat_map(|e| e.who().iter().cloned())
            .filter(|a| !self.data.assignees.contains(a))
            .collect();
        extra.sort();
        extra.dedup();
        self.data.assignees.iter().cloned().chain(extra).collect()
    }

    fn open_tasks_of(&self, d: &Derived, code: Option<&str>) -> Vec<&Entry> {
        let mut v: Vec<&Entry> = self.data.entries.iter().filter(|e| d.is_active(e) && is_open_task(e) && code.map_or(!e.has_any_assignee(), |c| e.has_assignee(c))).collect();
        v.sort_by(|a, b| {
            b.priority.cmp(&a.priority).then_with(|| match (&a.due, &b.due) {
                (Some(x), Some(y)) => x.cmp(y).then(b.created_at.cmp(&a.created_at)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => b.created_at.cmp(&a.created_at),
            })
        });
        v
    }

    pub fn render_people(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let d = Derived::new(&self.data);
        let codes = self.people_codes(&d);
        let unassigned = self.open_tasks_of(&d, None);
        // @3xl (48rem) two columns, @7xl (80rem) three.
        let width = self.main_width;
        let content = width - 2. * 1.5 * crate::REM;
        // a column stays at least ~30rem wide, so a row with due date, reminder and tag keeps its title on one or two lines
        let cols = if content >= 96. * crate::REM { 3 } else if content >= 62. * crate::REM { 2 } else { 1 };
        self.row_width.set((content - (cols - 1) as f32 * 1.5 * crate::REM) / cols as f32 - 2.);
        let mut cards: Vec<AnyElement> = codes.iter().map(|c| self.person_card(Some(c), &d, cx).into_any_element()).collect();
        if !unassigned.is_empty() {
            cards.push(self.person_card(None, &d, cx).into_any_element());
        }
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .flex()
                    .min_h_9()
                    .items_center()
                    .gap_2p5()
                    .child(page_title(crate::dotscope::icon_matrix("users-round", "people", &t), tr!("Bearbeiter", "Assignees"), None, &t))
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child({
                                let blocks: Vec<(Option<String>, Vec<Entry>)> = codes
                                    .iter()
                                    .map(|c| (Some(c.clone()), self.open_tasks_of(&d, Some(c)).into_iter().cloned().collect()))
                                    .chain(std::iter::once((None, self.open_tasks_of(&d, None).into_iter().cloned().collect())))
                                    .collect();
                                button("copy-all", BtnVariant::Outline, BtnSize::Sm, cx)
                                    .child(lucide("copy").size_4())
                                    .child(tr!("Alle kopieren", "Copy all"))
                                    .on_click(cx.listener(move |ws, _, _, cx| ws.copy_tasks(blocks.clone(), cx)))
                            })
                            .child(
                                button("add-person", BtnVariant::GhostMuted, BtnSize::Sm, cx)
                                    .child(lucide("plus").size_4())
                                    .child(tr!("Bearbeiter", "Assignee"))
                                    .on_click(cx.listener(|ws, _, w, cx| ws.open_person_editor(None, w, cx))),
                            ),
                    ),
            )
            .when(codes.is_empty(), |el| {
                el.child(
                    card(&t)
                        .items_center()
                        .gap_1()
                        .px_6()
                        .py_12()
                        .child(div().t_sm().medium().child(tr!("Noch keine Bearbeiter", "No assignees yet")))
                        .child(
                            div()
                                .t_xs()
                                .text_color(t.muted_foreground)
                                .child(tr!("Lege Kürzel mit Namen an, um Aufgaben zuzuteilen – dann reicht in Notizen auch der Name statt des Kürzels.", "Add people with their initials to assign tasks. In notes you can then use either the name or the initials.")),
                        ),
                )
            })
            .when(!cards.is_empty(), |el| el.child(div().grid().grid_cols(cols).gap_x_6().gap_y_6().items_start().children(cards)))
    }

    fn person_card(&self, code: Option<&String>, d: &Derived, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let key = code.cloned().unwrap_or_else(|| "__none".into());
        // Cards start open, "Ohne Bearbeiter" closed; toggled ones are remembered for the session.
        let open = if code.is_some() { !self.people_toggled.contains(&key) } else { self.people_toggled.contains(&key) };
        let tasks = self.open_tasks_of(d, code.map(String::as_str));
        let urgent = tasks.iter().filter(|e| e.urgent).count();
        let name = code.and_then(|c| self.data.assignee_info.get(c)).map(|i| i.name.clone()).filter(|n| !n.is_empty());
        let toggle_key = key.clone();
        let rows = (open && !tasks.is_empty()).then(|| self.entry_rows(&format!("person-{key}"), &tasks, None, cx));
        div()
            .flex()
            .min_w_0()
            .flex_col()
            .gap_1p5()
            .rounded_lg()
            .child(
                div()
                    .flex()
                    .h_8()
                    .items_center()
                    .gap_2()
                    .px_1()
                    .child(
                        div()
                            .id(SharedString::from(format!("person-{key}")))
                            .flex()
                            .min_w_0()
                            .cursor_pointer()
                            .items_center()
                            .gap_1p5()
                            .t_sm()
                            .medium()
                            .child(lucide("chevron-down").size_3p5().flex_shrink_0().text_color(t.muted_foreground).when(!open, |i| i.rotate(radians(-std::f32::consts::FRAC_PI_2))))
                            .map(|d| match code {
                                Some(c) => d.child(assignee_pill(c, &self.data, &t)).when(self.data.me.as_ref() == Some(c), |d| d.child(div().t_xs().font_weight(FontWeight::NORMAL).text_color(t.muted_foreground).child(tr!("(du)", "(you)")))),
                                None => d.child(div().truncate().child(tr!("Ohne Bearbeiter", "Unassigned"))),
                            })
                            .when_some(name, |d, n| d.child(div().truncate().font_weight(FontWeight::NORMAL).text_color(t.muted_foreground).child(n)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.people_toggled.remove(&toggle_key) {
                                    this.people_toggled.insert(toggle_key.clone());
                                }
                                cx.notify();
                            })),
                    )
                    .child({
                        // how much of this person's work is done, as a short dot bar
                        let all = self.data.entries.iter().filter(|e| e.is_task() && !e.archived && code.map_or(!e.has_any_assignee(), |c| e.has_assignee(c))).count();
                        let done = all.saturating_sub(tasks.len());
                        div()
                            .w(rems(3.))
                            .flex_shrink_0()
                            .when(all > 0, |d| d.child(crate::dotscope::strip(format!("person-{key}"), done as f32 / all as f32, 1, 3.2, &t)))
                    })
                    .child(
                        div()
                            .mono()
                            .t_px(12., 16.)
                            .text_color(t.faint)
                            .child(format!(
                                "{}{}",
                                if tasks.is_empty() { tr!("keine offenen Aufgaben", "no open tasks").to_string() } else { trf!("{} offen", "{} open", tasks.len()) },
                                if urgent > 0 { trf!(", {urgent} dringend", ", {urgent} urgent") } else { String::new() }
                            )),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                {
                                    let block = vec![(code.cloned(), tasks.iter().map(|e| (*e).clone()).collect::<Vec<Entry>>())];
                                    button(SharedString::from(format!("copy-{key}")), BtnVariant::Outline, BtnSize::Xs, cx)
                                        .when(tasks.is_empty(), |b| b.opacity(0.64))
                                        .child(lucide("copy").size_3p5())
                                        .child(tr!("Kopieren", "Copy"))
                                        .on_click(cx.listener(move |ws, _, _, cx| ws.copy_tasks(block.clone(), cx)))
                                },
                            )
                            .when(code.is_some(), |d| {
                                let c = code.cloned().unwrap_or_default();
                                let (c1, c2, c3, c4, c5) = (c.clone(), c.clone(), c.clone(), c.clone(), c.clone());
                                let is_me = self.data.me.as_ref() == Some(&c);
                                d.child(crate::select::menu(
                                    SharedString::from(format!("pmenu-{key}")),
                                    button(SharedString::from(format!("pmore-{key}")), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("ellipsis").size_3p5()),
                                    vec![
                                        crate::select::MenuEntry::item_win("pencil", tr!("Bearbeiten …", "Edit …"), move |ws, w, cx| ws.open_person_editor(Some(&c1), w, cx)),
                                        crate::select::MenuEntry::item("user-round-check", tr!("Das bin ich", "This is me"), move |ws, cx| ws.set_me((!is_me).then(|| c5.clone()), cx))
                                            .detail(tr!("„ich“ in Notizen", "“I” in notes"))
                                            .checked(is_me),
                                        crate::select::MenuEntry::Separator,
                                        crate::select::MenuEntry::item("user-minus", tr!("Aus der Liste entfernen", "Remove from the list"), move |ws, cx| ws.remove_person(&c2, false, cx)).detail(tr!("Aufgaben behalten das Kürzel", "Their tasks keep the initials")),
                                        crate::select::MenuEntry::item("trash", tr!("Löschen", "Delete"), move |ws, cx| ws.remove_person(&c3, true, cx)).destructive(),
                                    ],
                                    rems(15.),
                                    cx,
                                ))
                                .child(
                                    button(SharedString::from(format!("pedit-{key}")), BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                                        .tip(trf!("{c4} bearbeiten: Name, Farbe, löschen", "Edit {c4}: name, color, delete"))
                                        .child(lucide("pencil").size_3p5())
                                        .on_click(cx.listener(move |ws, _, w, cx| ws.open_person_editor(Some(&c4), w, cx))),
                                )
                            }),
                    ),
            )
            .when_some(rows, |d, rows| d.child(card(&t).child(rows)))
    }

    pub fn render_trash(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let mut items: Vec<&Value> = self.data.trash.iter().collect();
        items.sort_by_key(|v| -v.get("deletedAt").and_then(Value::as_i64).unwrap_or(0));
        if items.is_empty() {
            return card(&t)
                .items_center()
                .gap_1()
                .px_6()
                .py_12()
                .child(crate::dotscope::glyph(crate::dotscope::EmptyGlyph::Trash, &t))
                .child(div().t_sm().medium().child(tr!("Der Papierkorb ist leer", "The trash is empty")))
                .into_any_element();
        }
        let now = time::now_ms();
        let rows = items.into_iter().enumerate().map(|(i, it)| {
            let deleted = it.get("deletedAt").and_then(Value::as_i64).unwrap_or(now);
            let left = (TRASH_DAYS - (now - deleted) / 86_400_000).max(0);
            let is_topic = it.get("type").and_then(Value::as_str) == Some("topic");
            let s = |v: Option<&Value>, k: &str| v.and_then(|x| x.get(k)).and_then(Value::as_str).unwrap_or("").to_string();
            let (title, what, where_) = if is_topic {
                let tp = it.get("topic");
                let parent = s(tp, "parentId");
                (s(tp, "name"), tr!("Thema", "Topic"), if parent.is_empty() { tr!("oberste Ebene", "top level").to_string() } else { self.data.topic_path(&parent) })
            } else {
                let en = it.get("entry");
                let tid = s(en, "topicId");
                (
                    s(en, "title"),
                    if s(en, "kind") == "aufgabe" { tr!("Aufgabe", "Task") } else { tr!("Gedanke", "Thought") },
                    if tid.is_empty() { tr!("Unsortiert", "Unsorted").to_string() } else { self.data.topic_path(&tid) },
                )
            };
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2p5()
                .when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.5)))
                .child(lucide(if is_topic { "folder" } else { "lightbulb" }).size_4().flex_shrink_0().text_color(t.muted_foreground))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(div().truncate().t_sm().medium().child(title))
                        .child(
                            div()
                                .truncate()
                                .mono()
                                .t_px(12., 16.)
                                .text_color(t.faint)
                                .child(trf!("{what} aus {where_}, gelöscht {}, noch {left} T.", "{what} from {where_}, deleted {}, {left} d left", time::format_date(deleted))),
                        ),
                )
                .child({
                    let tid = it.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    button(("restore", i), BtnVariant::Outline, BtnSize::Xs, cx)
                        .child(lucide("archive-restore").size_3p5())
                        .child(tr!("Wiederherstellen", "Restore"))
                        .on_click(cx.listener(move |this, _, _, cx| this.restore_trash(&tid, cx)))
                })
                .child(
                    button(("purge", i), BtnVariant::GhostDanger, BtnSize::Xs, cx)
                        .child(lucide("trash").size_3p5())
                        .child(tr!("Endgültig löschen", "Delete permanently"))
                        .on_click({
                            let tid = it.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                            cx.listener(move |this, _, _, cx| this.purge_trash(&tid, cx))
                        }),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(card(&t).children(rows))
            .into_any_element()
    }
}

/// GROUP card (styles.ts).
pub fn card(t: &crate::theme::Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(10.))
        .border_1()
        .border_color(t.border)
        .bg(t.card)
        .shadow(plate_shadow(&t))
}
