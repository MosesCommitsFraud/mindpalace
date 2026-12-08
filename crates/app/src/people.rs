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
            .filter_map(|e| e.assignee.clone())
            .filter(|a| !self.data.assignees.contains(a))
            .collect();
        extra.sort();
        extra.dedup();
        self.data.assignees.iter().cloned().chain(extra).collect()
    }

    fn open_tasks_of(&self, d: &Derived, code: Option<&str>) -> Vec<&Entry> {
        let mut v: Vec<&Entry> = self.data.entries.iter().filter(|e| d.is_active(e) && is_open_task(e) && e.assignee.as_deref() == code).collect();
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
        let cols = if content >= 80. * crate::REM { 3 } else if content >= 48. * crate::REM { 2 } else { 1 };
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
                    .child(page_title(
                        lucide("users-round").text_color(t.muted_foreground),
                        "Bearbeiter",
                        Some(format!("{} Personen · {} ohne Bearbeiter", codes.len(), unassigned.len())),
                        &t,
                    ))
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
                                    .child("Alle kopieren")
                                    .on_click(cx.listener(move |ws, _, _, cx| ws.copy_tasks(blocks.clone(), cx)))
                            })
                            .child(
                                button("add-person", BtnVariant::GhostMuted, BtnSize::Sm, cx)
                                    .child(lucide("plus").size_4())
                                    .child("Bearbeiter")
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
                        .child(div().t_sm().medium().child("Noch keine Bearbeiter"))
                        .child(
                            div()
                                .t_xs()
                                .text_color(t.muted_foreground)
                                .child("Lege Kürzel mit Namen an, um Aufgaben zuzuteilen – dann reicht in Notizen auch der Name statt des Kürzels."),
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
        let rows: Vec<AnyElement> = if open {
            tasks.iter().enumerate().map(|(i, e)| self.entry_row_public(e, None, cx).when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.5))).into_any_element()).collect()
        } else {
            vec![]
        };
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
                                Some(c) => d.child(assignee_pill(c, &self.data, &t)),
                                None => d.child(div().truncate().child("Ohne Bearbeiter")),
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
                        let all = self.data.entries.iter().filter(|e| e.is_task() && !e.archived && e.assignee.as_deref() == code.map(|c| c.as_str())).count();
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
                                if tasks.is_empty() { "keine offenen Aufgaben".to_string() } else { format!("{} offen", tasks.len()) },
                                if urgent > 0 { format!(", {urgent} dringend") } else { String::new() }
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
                                        .child("Kopieren")
                                        .on_click(cx.listener(move |ws, _, _, cx| ws.copy_tasks(block.clone(), cx)))
                                },
                            )
                            .when(code.is_some(), |d| {
                                let c = code.cloned().unwrap_or_default();
                                let (c1, c2, c3, c4) = (c.clone(), c.clone(), c.clone(), c.clone());
                                d.child(crate::select::menu(
                                    SharedString::from(format!("pmenu-{key}")),
                                    button(SharedString::from(format!("pmore-{key}")), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("ellipsis").size_3p5()),
                                    vec![
                                        crate::select::MenuEntry::item_win("pencil", "Bearbeiten …", move |ws, w, cx| ws.open_person_editor(Some(&c1), w, cx)),
                                        crate::select::MenuEntry::Separator,
                                        crate::select::MenuEntry::item("user-minus", "Aus der Liste entfernen", move |ws, cx| ws.remove_person(&c2, false, cx)).detail("Aufgaben behalten das Kürzel"),
                                        crate::select::MenuEntry::item("trash", "Löschen", move |ws, cx| ws.remove_person(&c3, true, cx)).destructive(),
                                    ],
                                    rems(15.),
                                    cx,
                                ))
                                .child(
                                    button(SharedString::from(format!("pedit-{key}")), BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                                        .tip(format!("{c4} bearbeiten: Name, Farbe, löschen"))
                                        .child(lucide("pencil").size_3p5())
                                        .on_click(cx.listener(move |ws, _, w, cx| ws.open_person_editor(Some(&c4), w, cx))),
                                )
                            }),
                    ),
            )
            .when(!rows.is_empty(), |d| d.child(card(&t).children(rows)))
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
                .child(div().t_sm().medium().child("Der Papierkorb ist leer"))
                .child(div().t_xs().text_color(t.muted_foreground).child(format!("Gelöschtes bleibt hier {TRASH_DAYS} Tage.")))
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
                (s(tp, "name"), "Thema", if parent.is_empty() { "oberste Ebene".to_string() } else { self.data.topic_path(&parent) })
            } else {
                let en = it.get("entry");
                let tid = s(en, "topicId");
                (
                    s(en, "title"),
                    if s(en, "kind") == "aufgabe" { "Aufgabe" } else { "Gedanke" },
                    if tid.is_empty() { "Unsortiert".to_string() } else { self.data.topic_path(&tid) },
                )
            };
            let hover_red = t.destructive_foreground;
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
                                .child(format!("{what} aus {where_}, gelöscht {}, noch {left} T.", time::format_date(deleted))),
                        ),
                )
                .child({
                    let tid = it.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    button(("restore", i), BtnVariant::Outline, BtnSize::Xs, cx)
                        .child(lucide("archive-restore").size_3p5())
                        .child("Wiederherstellen")
                        .on_click(cx.listener(move |this, _, _, cx| this.restore_trash(&tid, cx)))
                })
                .child(
                    button(("purge", i), BtnVariant::GhostMuted, BtnSize::Xs, cx)
                        .hover(move |s| s.text_color(hover_red))
                        .child(lucide("trash").size_3p5())
                        .child("Endgültig löschen")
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
            .child(div().px_1().t_xs().text_color(t.muted_foreground).child(format!("Elemente werden nach {TRASH_DAYS} Tagen automatisch endgültig gelöscht.")))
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
