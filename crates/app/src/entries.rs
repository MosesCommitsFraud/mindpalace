//! Entry list of the main view: toolbar (MainView.tsx Toolbar), folder sections (FolderSection), entry rows
//! (EntryRow.tsx) and the done section.

use crate::state::{Derived, Filter, Selection, is_open_task};
use crate::theme::{ActiveTokens as _, Tokens};
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::{Entry, MindpalaceData, Topic};
use mindpalace_core::time;

/// GROUP: rounded-xl card with hairline-divided rows.
fn group(t: &Tokens) -> Div {
    surface_card(t)
}

/// Done tone: monochrome, the ink colour (a lit dot marks completion).
fn done_tone(t: &Tokens) -> Hsla {
    t.foreground
}

/// AssigneePill (Assignee.tsx): colored code tag.
pub fn assignee_pill(code: &str, data: &MindpalaceData, t: &Tokens) -> Div {
    let (bg, fg) = assignee_tint(code, data, t);
    div()
        .flex()
        .h_5()
        .flex_shrink_0()
        .items_center()
        .rounded(px(4.))
        .px_1p5()
        .mono()
        .text_size(px(10.5))
        .line_height(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .bg(bg)
        .text_color(fg)
        .child(code.to_string())
}

/// Person tag colours: a stable hue per code (user, 2026-12-08), kept quiet: a faint tinted chip with the code in a
/// readable shade of the same hue.
pub fn assignee_tint(code: &str, _data: &MindpalaceData, t: &Tokens) -> (Hsla, Hsla) {
    let hue = person_hue(code);
    if t.dark {
        (crate::theme::oklch(36., 0.07, hue).into(), crate::theme::oklch(86., 0.09, hue).into())
    } else {
        (crate::theme::oklch(94., 0.035, hue).into(), crate::theme::oklch(42., 0.11, hue).into())
    }
}

/// Hue of a person code: FNV over the code, spread over 12 well separated hues.
pub fn person_hue(code: &str) -> f32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in code.to_uppercase().bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    const HUES: [f32; 12] = [25., 55., 85., 135., 160., 190., 215., 245., 270., 295., 320., 350.];
    HUES[(h % 12) as usize]
}

/// ProgressCount: slim line (or green check) plus "3/8".
fn progress_count(key: String, done: usize, total: usize, line_w: Rems, t: &Tokens) -> Div {
    let complete = total > 0 && done >= total;
    let tone = done_tone(t);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .mono()
        .t_px(12., 16.)
        .text_color(if complete { tone } else { a(t.foreground, 0.7) })
        .child(if complete {
            lucide("check").size_3p5().flex_shrink_0().into_any_element()
        } else {
            div().w(line_w).flex_shrink_0().child(crate::dotscope::strip(key, if total > 0 { done as f32 / total as f32 } else { 0. }, 1, 3.2, t)).into_any_element()
        })
        .child(div().flex().child(done.to_string()).child(div().text_color(t.faint).child(format!("/{total}"))))
}

/// Height of a row before it is shown for the first time: padding and a one-line title, a line of text, the subtasks.
fn row_estimate(e: &Entry) -> f32 {
    let text = !e.body.is_empty() || !e.bullets.is_empty();
    let subtasks = if e.is_task() { e.subtasks.len() } else { 0 };
    f32::from(r(2.5)) + if text { f32::from(r(0.25)) + 13. * 1.625 } else { 0. } + if subtasks > 0 { f32::from(r(0.375 + 1.5 * subtasks as f32)) } else { 0. }
}

pub(crate) fn sort_tasks<'a>(mut v: Vec<&'a Entry>, sort: &str) -> Vec<&'a Entry> {
    if sort == "alpha" {
        // the sort key of a title is costly: made once per entry, not per comparison
        v.sort_by_cached_key(|e| mindpalace_core::markdown::de_key(&e.title));
        v.sort_by_key(|e| std::cmp::Reverse(e.priority));
        return v;
    }
    // "Eigene Reihenfolge" is exactly the dragged order; every other sort puts higher priority first
    v.sort_by(|a, b| if sort == "custom" { std::cmp::Ordering::Equal } else { b.priority.cmp(&a.priority) }.then_with(|| crate::state::base_compare(sort, a, b)));
    v
}

fn sort_thoughts<'a>(mut v: Vec<&'a Entry>, sort: &str) -> Vec<&'a Entry> {
    if sort == "alpha" {
        v.sort_by_cached_key(|e| mindpalace_core::markdown::de_key(&e.title));
        v.sort_by_key(|e| !e.pinned);
        return v;
    }
    v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| crate::state::base_compare(sort, a, b)));
    v
}

/// What a folder holds, for its heading.
pub(crate) struct FolderInfo<'a> {
    pub(crate) topic: &'a Topic,
    pub(crate) sub: Vec<&'a Entry>,
    pub(crate) children: Vec<&'a Topic>,
    pub(crate) open: bool,
    pub(crate) thoughts: usize,
    pub(crate) urgent: bool,
    pub(crate) done_count: usize,
    pub(crate) task_count: usize,
}

impl Workspace {
    fn list_filter(&self, e: &Entry) -> bool {
        let a = match self.assignee_filter.as_deref() {
            None => true,
            Some("__none") => e.is_task() && !e.has_any_assignee(),
            Some(code) => e.has_assignee(code),
        };
        self.filter.matches(e) && a
    }

    fn folder_info<'a>(&'a self, c: &'a Topic, entries: &[&'a Entry], all: &[&'a Entry], d: &Derived, filter_active: bool) -> Option<FolderInfo<'a>> {
        let ids = self.data.subtree_ids(&c.id);
        let inside = |e: &&Entry| e.topic_id.as_ref().is_some_and(|t| ids.contains(t));
        let sub: Vec<&Entry> = entries.iter().copied().filter(inside).collect();
        if filter_active && sub.is_empty() {
            return None;
        }
        let tasks_all: Vec<&Entry> = all.iter().copied().filter(inside).filter(|e| e.is_task() && !e.archived).collect();
        Some(FolderInfo {
            topic: c,
            children: self.data.topics.iter().filter(|x| x.parent_id.as_deref() == Some(c.id.as_str()) && !d.archived_topics.contains(&x.id)).collect(),
            open: self.ui.group_open.contains(&c.id),
            thoughts: sub.iter().filter(|e| !e.is_task()).count(),
            urgent: sub.iter().any(|e| is_open_task(e) && (e.urgent || e.priority == 4)),
            done_count: tasks_all.iter().filter(|e| e.done).count(),
            task_count: tasks_all.len(),
            sub,
        })
    }

    pub fn render_entries(&self, base: &[&Entry], d: &Derived, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div().flex().flex_col().gap_2p5().child(self.toolbar(base, cx)).child(self.entry_list(base, d, cx))
    }

    fn toolbar(&self, base: &[&Entry], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let any_open = !self.ui.group_open.is_empty() || !self.expanded.is_empty();
        // @container/toolbar: the bar is the page column plus -mx-1/px-1
        let bar_w = (self.page_width.get() + 8.5) / crate::REM;
        let (seg_labels, toggle_label, sort_label) = (bar_w >= 36., bar_w >= 42., bar_w >= 48.);
        // the kind filter uses the same chips as the subtopic row (user, 2026-12-08)
        let segment = |id: &'static str, label: &'static str, f: Filter, cx: &mut Context<Self>| {
            let tk = cx.tokens().clone();
            let on = self.filter == f;
            button(id, if on { BtnVariant::Secondary } else { BtnVariant::GhostMuted }, BtnSize::Xs, cx)
                .when(on, |b| b.border_color(tk.border))
                .map(|d| {
                    if seg_labels {
                        d.child(label)
                    } else {
                        let icon = match f {
                            Filter::All => "layers",
                            Filter::Thoughts => "lightbulb",
                            Filter::Open => "circle",
                            _ => "circle-check",
                        };
                        d.child(lucide(icon).size_4().opacity(0.8))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filter = f;
                    cx.notify();
                }))
        };
        div()
            .mx(px(-4.25))
            .flex()
            .flex_col()
            .gap_2()
            .px_1()
            .py_1p5()
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap_1p5()
                    .child(
                        button("toggle-all", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                            .child(lucide(if any_open { "chevrons-down-up" } else { "chevrons-up-down" }).size_3p5())
                            .when(toggle_label, |b| b.child(if any_open { tr!("Alle zuklappen", "Collapse all") } else { tr!("Alle aufklappen", "Expand all") }))
                            .when(!toggle_label, |b| b.tip(if any_open { tr!("Alle zuklappen", "Collapse all") } else { tr!("Alle aufklappen", "Expand all") }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if any_open {
                                    this.expanded.clear();
                                    this.update_ui(|u| u.group_open.clear(), cx);
                                } else {
                                    let ids: Vec<String> = this.data.topics.iter().filter(|t| !t.archived).map(|t| t.id.clone()).collect();
                                    this.update_ui(|u| u.group_open.extend(ids), cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .min_w_0()
                            .items_center()
                            .gap_1()
                            .children(self.assignee_menu(base, toggle_label, cx))
                            .child({
                                let thoughts_only = self.filter == Filter::Thoughts;
                                let label = crate::state::sort_label(if thoughts_only { &self.ui.thought_sort } else { &self.ui.task_sort });
                                let mut items = vec![];
                                if !matches!(self.filter, Filter::Thoughts | Filter::Done) {
                                    items.push(crate::select::MenuEntry::Label(tr!("Aufgaben", "Tasks").into()));
                                    for (k, l) in std::iter::once(("due", tr!("Fälligkeit", "Due date"))).chain(crate::state::thought_sorts()) {
                                        let on = self.ui.task_sort == k;
                                        items.push(crate::select::MenuEntry::item("dot", l, move |ws, cx| {
                                            ws.ui.task_sort = k.to_string();
                                            ws.ui.save();
                                            cx.notify();
                                        }).checked(on).no_icon());
                                    }
                                }
                                if matches!(self.filter, Filter::All | Filter::Thoughts) {
                                    items.push(crate::select::MenuEntry::Label(tr!("Gedanken", "Thoughts").into()));
                                    for (k, l) in crate::state::thought_sorts() {
                                        let on = self.ui.thought_sort == k;
                                        items.push(crate::select::MenuEntry::item("dot", l, move |ws, cx| {
                                            ws.ui.thought_sort = k.to_string();
                                            ws.ui.save();
                                            cx.notify();
                                        }).checked(on).no_icon());
                                    }
                                }
                                let trigger = button("sort", BtnVariant::GhostMuted, BtnSize::Xs, cx).tip(tr!("Sortierung", "Sorting")).child(lucide("arrow-up-down").size_3p5()).when(sort_label, |b| b.child(label));
                                crate::select::menu("sort-menu", trigger, items, rems(13.), cx)
                            })
                            // a filter picked in the details card that has no segment: shown here, a click takes it off
                            .children({
                                let picked = match self.filter {
                                    Filter::Urgent => Some((priority_icon(4, 14., cx), tr!("Dringend", "Urgent"))),
                                    Filter::DueSoon => Some((lucide("calendar-clock").size_3p5().into_any_element(), tr!("Fällig in 7 Tagen", "Due within 7 days"))),
                                    Filter::Overdue => Some((lucide("calendar-clock").size_3p5().into_any_element(), tr!("Überfällig", "Overdue"))),
                                    _ => None,
                                };
                                let border = cx.tokens().border;
                                picked.map(|(icon, label)| {
                                    button("f-picked", BtnVariant::Secondary, BtnSize::Xs, cx)
                                        .border_color(border)
                                        .tip(tr!("Filter aufheben", "Clear filter"))
                                        .child(icon)
                                        .when(toggle_label, |b| b.child(label))
                                        .child(lucide("x").size_3())
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.filter = Filter::All;
                                            cx.notify();
                                        }))
                                })
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(segment("f-all", tr!("Alle", "All"), Filter::All, cx))
                                    .child(segment("f-thoughts", tr!("Gedanken", "Thoughts"), Filter::Thoughts, cx))
                                    .child(segment("f-open", tr!("Offen", "Open"), Filter::Open, cx))
                                    .child(segment("f-done", tr!("Erledigt", "Done"), Filter::Done, cx)),
                            ),
                    ),
            )
    }

    /// The person filter: one button in the toolbar with the people who have tasks in this view; while a person is
    /// picked it shows them, with a button to take the filter off.
    fn assignee_menu(&self, base: &[&Entry], show_label: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::select::MenuEntry;
        let t = cx.tokens().clone();
        let current = self.assignee_filter.clone();
        // (tasks, open tasks) of a person in this view
        let count = |code: Option<&str>| {
            let mut n = (0, 0);
            for e in base.iter().filter(|e| e.is_task() && code.map_or(!e.has_any_assignee(), |c| e.has_assignee(c))) {
                n.0 += 1;
                n.1 += is_open_task(e) as usize;
            }
            n
        };
        let name = |code: &str| self.data.assignee_info.get(code).map(|i| i.name.clone()).filter(|n| !n.is_empty());
        let pick = |code: Option<String>| {
            move |ws: &mut Workspace, cx: &mut Context<Workspace>| {
                ws.assignee_filter = code.clone();
                cx.notify();
            }
        };
        let mut items = vec![];
        for code in &self.data.assignees {
            let (tasks, open) = count(Some(code));
            let on = current.as_deref() == Some(code.as_str());
            if tasks > 0 || on {
                items.push(MenuEntry::item(format!("person:{code}"), name(code).unwrap_or_default(), pick(Some(code.clone()))).detail(open.to_string()).checked(on));
            }
        }
        let (tasks, open) = count(None);
        let none_on = current.as_deref() == Some("__none");
        if !items.is_empty() && (tasks > 0 || none_on) {
            items.push(MenuEntry::item("user-round-x", tr!("Ohne Bearbeiter", "Unassigned"), pick(Some("__none".into()))).detail(open.to_string()).checked(none_on));
        }
        if items.is_empty() {
            return None;
        }
        items.insert(0, MenuEntry::item("users-round", tr!("Alle Bearbeiter", "All assignees"), pick(None)).checked(current.is_none()));
        items.insert(1, MenuEntry::Separator);
        let trigger = button("assignee-filter", if current.is_some() { BtnVariant::Secondary } else { BtnVariant::GhostMuted }, BtnSize::Xs, cx).when(!show_label, |b| b.tip(tr!("Nach Bearbeiter filtern", "Filter by assignee"))).map(|b| match current.as_deref() {
            None => b.child(lucide("user-round").size_3p5()).when(show_label, |b| b.child(tr!("Bearbeiter", "Assignee"))),
            Some("__none") => b.border_color(t.border).child(lucide("user-round-x").size_3p5()).when(show_label, |b| b.child(tr!("Ohne", "None"))),
            Some(code) => b
                .border_color(t.border)
                .child(assignee_pill(code, &self.data, &t).ml(px(-4.)).h(rems(1.125)).px_1())
                .when_some(name(code).filter(|_| show_label), |b, n| b.child(div().max_w(rems(8.)).truncate().child(n.split(' ').next().unwrap_or_default().to_string()))),
        });
        let filtered = current.is_some();
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .child(crate::select::menu("assignee-menu", trigger, items, rems(14.), cx))
                .when(filtered, |d| {
                    d.child(button("assignee-clear", BtnVariant::GhostMuted, BtnSize::IconXs, cx).tip(tr!("Filter aufheben", "Clear filter")).child(lucide("x").size_3p5()).on_click(cx.listener(|ws, _, _, cx| {
                        ws.assignee_filter = None;
                        cx.notify();
                    })))
                })
                .into_any_element(),
        )
    }

    fn entry_list(&self, base: &[&Entry], d: &Derived, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let filter_active = self.filter != Filter::All || self.assignee_filter.is_some();
        let list: Vec<&Entry> = base.iter().copied().filter(|e| self.list_filter(e)).collect();
        let open: Vec<&Entry> = list.iter().copied().filter(|e| !(e.is_task() && e.done)).collect();
        let done: Vec<&Entry> = list.iter().copied().filter(|e| e.is_task() && e.done).collect();

        let searching = !self.search.trim().is_empty();
        if base.is_empty() {
            let (title, hint) = if searching {
                (tr!("Keine Treffer", "No matches"), "")
            } else if matches!(self.selection, Selection::Archive(_)) {
                (tr!("Archiv ist leer", "The archive is empty"), "")
            } else {
                (tr!("Noch nichts erfasst", "Nothing captured yet"), "")
            };
            return div()
                .child(
                    group(&t)
                        .items_center()
                        .gap_1()
                        .px_6()
                        .py_12()
                        .child(crate::dotscope::glyph(if searching { crate::dotscope::EmptyGlyph::Search } else if matches!(self.selection, Selection::Archive(_)) { crate::dotscope::EmptyGlyph::Archive } else { crate::dotscope::EmptyGlyph::Note }, &t))
                        .child(div().t_sm().medium().child(title))
                        .when(!hint.is_empty(), |d| d.child(div().t_xs().text_color(t.muted_foreground).child(hint))),
                )
                .into_any_element();
        }

        let no_match = || group(&t).items_center().gap_1().px_6().py_10().child(div().t_sm().medium().child(tr!("Nichts passt zum Filter", "Nothing matches the filter")));

        // Archive / unsorted: one card per folder under a path label.
        if searching || matches!(self.selection, Selection::Archive(_) | Selection::Unsorted) {
            let mut groups: Vec<(String, Vec<&Entry>)> = vec![];
            let show_done = searching || self.filter == Filter::Done || matches!(self.selection, Selection::Archive(_));
            for e in open.iter().chain(if show_done { done.iter() } else { [].iter() }) {
                let k = e.topic_id.clone().unwrap_or_default();
                match groups.iter_mut().find(|(g, _)| *g == k) {
                    Some((_, v)) => v.push(e),
                    None => groups.push((k, vec![e])),
                }
            }
            let label = |k: &str| if k.is_empty() { tr!("Unsortiert", "Unsorted").to_string() } else { self.data.topic_path(k) };
            groups.sort_by_key(|(k, _)| label(k).to_lowercase());
            let mut col = div().flex().flex_col().gap_4().when(list.is_empty(), |d| d.child(no_match()));
            for (k, items) in &groups {
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(section_label(&t).child(lucide("folder").size_3p5()).child(div().cap_lift().child(label(k))))
                        .child(group(&t).child(self.entry_section(&format!("group-{k}"), items, (!k.is_empty()).then_some(k.as_str()), cx))),
                );
            }
            if !matches!(self.selection, Selection::Archive(_)) && self.filter != Filter::Done {
                col = col.when_some(self.done_section(&done, None, cx), |c, s| c.child(s));
            }
            return col.into_any_element();
        }

        let root_id = self.selected_topic().map(str::to_owned);
        let folders: Vec<&Topic> =
            self.data.topics.iter().filter(|c| c.parent_id == root_id && !d.archived_topics.contains(&c.id)).collect();
        let mut folders = folders;
        folders.sort_by(|a, b| mindpalace_core::model::topic_cmp(a, b));
        let direct: Vec<&Entry> = open.iter().copied().filter(|e| e.topic_id == root_id).collect();
        let infos: Vec<FolderInfo> = folders.iter().filter_map(|c| self.folder_info(c, &open, &list, d, filter_active)).collect();
        let has_rows = !direct.is_empty() || !infos.is_empty();

        let mut col = div().flex().flex_col().gap_4();
        if has_rows {
            match root_id.as_deref() {
                // a topic page: its own entries take drops into the topic itself
                Some(root) => {
                    let body = (!direct.is_empty()).then(|| group(&t).child(self.entry_section("direct", &direct, Some(root), cx)).into_any_element());
                    col = col.children(self.direct_drop(root, body, cx));
                }
                None if !direct.is_empty() => col = col.child(group(&t).child(self.entry_section("direct", &direct, None, cx))),
                None => {}
            }
            for f in &infos {
                col = col.child(self.folder_section(f, &open, &list, d, filter_active, cx));
            }
        } else if filter_active {
            // "Erledigt" and a person's finished tasks have their rows below
            col = col.when(done.is_empty(), |d| d.child(no_match()));
        } else {
            let (head, sub) = if !done.is_empty() {
                (tr!("Alles erledigt", "All done"), "")
            } else {
                (tr!("Noch nichts erfasst", "Nothing captured yet"), "")
            };
            col = col.child(
                group(&t)
                    .items_center()
                    .gap_1()
                    .px_6()
                    .py_10()
                    .child(div().t_sm().medium().child(head))
                    .when(!sub.is_empty(), |d| d.child(div().t_xs().text_color(t.muted_foreground).child(sub))),
            );
        }
        if self.filter != Filter::Done {
            col = col.when_some(self.done_section(&done, root_id.as_deref(), cx), |c, s| c.child(s));
        } else if !done.is_empty() {
            col = col.child(group(&t).child(self.entry_section("done", &done, root_id.as_deref(), cx)));
        }
        col.into_any_element()
    }

    fn folder_section<'a>(&'a self, f: &FolderInfo<'a>, entries: &[&'a Entry], all: &[&'a Entry], d: &Derived, filter_active: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let topic = f.topic;
        let toggle_id = topic.id.clone();
        let open_topic_id = topic.id.clone();

        // The picked subtopics from below this folder down, as far as they are there to see: an archived one, or one
        // the list filter leaves empty, ends the path early.
        let mut chain: Vec<FolderInfo> = vec![];
        if let Some(p) = self.ui.folder_pick.get(&topic.id) {
            let mut path = vec![];
            let mut cur = self.data.topic(p);
            while let Some(x) = cur.filter(|x| x.id != topic.id && path.len() < 64) {
                path.push(x);
                cur = x.parent_id.as_deref().and_then(|q| self.data.topic(q));
            }
            if cur.is_some_and(|x| x.id == topic.id) {
                chain = path.into_iter().rev().map_while(|x| (!d.archived_topics.contains(&x.id)).then(|| self.folder_info(x, entries, all, d, filter_active)).flatten()).collect();
            }
        }
        let focus = chain.last().unwrap_or(f);
        let focus_id = focus.topic.id.clone();

        let ctx_id = topic.id.clone();
        let heading = div()
            .id(SharedString::from(format!("folder-{}", topic.id)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |ws, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let items = ws.topic_menu_entries(&ctx_id);
                ws.open_ctx_menu(ev.position, items, Some(format!("topic:{ctx_id}")), cx);
            }))
            .mx(px(-4.25))
            .flex()
            .h_9()
            .cursor_pointer()
            .items_center()
            .gap_2()
            .rounded_lg()
            .px_1()
            .on_click(cx.listener(move |this, _, _, cx| {
                let id = toggle_id.clone();
                note_toggle(&format!("group:{id}"));
                this.update_ui(|u| {
                    if !u.group_open.remove(&id) {
                        u.group_open.insert(id);
                    }
                }, cx)
            }))
            .child(lucide(&topic_icon_name(topic.icon.as_deref(), f.open)).size_4().flex_shrink_0().text_color(t.foreground))
            .child(
                div()
                    .id(SharedString::from(format!("folder-name-{}", topic.id)))
                    .flex_shrink_0()
                    .truncate()
                    .t_sm()
                    .semibold()
                    .text_color(t.foreground)
                    .hover(|s| s.underline())
                    .child(topic.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.select(Selection::Topic(open_topic_id.clone()), cx);
                    })),
            )
            .when(f.urgent, |d| d.child(priority_icon(4, 14., cx)))
            .child(turning_chevron(
                lucide("chevron-down").size_3p5().flex_shrink_0().text_color(a(t.muted_foreground, 0.7)),
                &format!("group:{}", topic.id),
                f.open,
            ))
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2p5()
                    .mono()
                    .t_px(12., 16.)
                    .text_color(t.faint)
                    .when(f.task_count > 0, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("folder-progress-{}", f.topic.id)))
                                .tip(trf!("{} von {} Aufgaben erledigt", "{} of {} tasks done", f.done_count, f.task_count))
                                .child(progress_count(format!("folder-{}", f.topic.id), f.done_count, f.task_count, rems(3.5), &t)),
                        )
                    })
                    .when(f.thoughts > 0, |d| d.child(format!("{} {}", f.thoughts, if f.thoughts == 1 { tr!("Gedanke", "thought") } else { tr!("Gedanken", "thoughts") })))
                    .when(f.task_count == 0 && f.thoughts == 0, |d| d.child(tr!("leer", "empty"))),
            );

        // while an entry is dragged the section gets a soft tint, only under the pointer
        let drop_group = SharedString::from(format!("drop-{}", topic.id));
        let mut section = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .relative()
            .when(crate::dnd::entry_drag_active(cx), |d| d.child(crate::dnd::drop_highlight(drop_group.clone(), &t)))
            .child(heading);
        // the whole section takes dropped entries (into the picked subfolder, if any)
        let drop_into = focus_id.clone();
        if f.open {
            // the opened body (chip rows and entries) fades in when the folder was just unfolded
            let mut body = div().flex().flex_col().gap_1p5();
            let kids_of = |f: &FolderInfo<'a>| {
                let mut kids = f.children.clone();
                kids.sort_by(|a, b| mindpalace_core::model::topic_cmp(a, b));
                kids.into_iter().filter_map(|c| self.folder_info(c, entries, all, d, filter_active)).collect::<Vec<_>>()
            };
            // one row: the path, then the next level; a picked subtopic without its own stays among its siblings
            let mut path: Vec<&Topic> = chain.iter().map(|c| c.topic).collect();
            let mut kids = kids_of(focus);
            let mut leaf = None;
            if kids.is_empty() && path.pop().is_some() {
                kids = kids_of(chain.iter().rev().nth(1).unwrap_or(f));
                leaf = Some(focus_id.as_str());
            }
            body = body.children(self.subtopic_row(topic, &path, &kids, leaf, cx));
            // an empty folder shows nothing more: its heading already says "leer"
            body = if focus.sub.is_empty() {
                body
            } else {
                body.child(group(&t).child(self.entry_section(&format!("folder-{}", topic.id), &focus.sub, Some(&focus_id), cx)))
            };
            section = section.child(reveal(body, &format!("group:{}", topic.id)));
        } else if !f.sub.is_empty() {
            let mut preview = f.sub.clone();
            preview.sort_by(|a, b| (b.urgent as u8).cmp(&(a.urgent as u8)).then(b.priority.cmp(&a.priority)));
            preview.truncate(3);
            let hover = over(a(t.accent, 0.4), t.background);
            let toggle_id = topic.id.clone();
            section = section.child(
                div()
                    .id(SharedString::from(format!("preview-{}", topic.id)))
                    .flex()
                    .min_w_0()
                    .cursor_pointer()
                    .items_center()
                    .gap_1p5()
                    .overflow_hidden()
                    .rounded_xl()
                    .border_1()
                    .border_color(a(t.border, 0.6))
                    .bg(over(a(t.card, 0.4), t.background))
                    .px_4()
                    .py_2()
                    .shadow_xs5()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = toggle_id.clone();
                        note_toggle(&format!("group:{id}"));
                        this.update_ui(|u| {
                            u.group_open.insert(id);
                        }, cx)
                    }))
                    .children(preview.iter().map(|e| {
                        let icon: AnyElement = if !e.is_task() {
                            lucide("lightbulb").size_3().flex_shrink_0().text_color(t.muted_foreground).into_any_element()
                        } else if e.urgent || e.priority > 0 {
                            priority_icon(if e.urgent { 4 } else { e.priority }, 12.75, cx)
                        } else {
                            lucide("circle").size_3().flex_shrink_0().text_color(t.muted_foreground).into_any_element()
                        };
                        div()
                            .flex()
                            .min_w_0()
                            .flex_shrink(1.)
                            .items_center()
                            .gap_1p5()
                            .rounded_md()
                            .bg(over(a(t.muted, 0.6), over(a(t.card, 0.4), t.background)))
                            .px_2()
                            .py_0p5()
                            .t_xs()
                            .text_color(a(t.foreground, 0.8))
                            .child(icon)
                            .child(div().truncate().cap_lift().child(e.title.clone()))
                    }))
                    .when(f.sub.len() > preview.len(), |d| d.child(div().flex_shrink_0().pl_0p5().t_xs().text_color(t.muted_foreground).child(format!("+{}", f.sub.len() - preview.len()))))
                    .when(!f.children.is_empty(), |d| {
                        d.child(
                            div()
                                .ml_auto()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .pl_2()
                                .t_xs()
                                .text_color(t.muted_foreground)
                                .child(lucide("folder").size_3())
                                .child(f.children.len().to_string()),
                        )
                    }),
            );
        }
        // padding with a matching negative margin: a big target around heading and card without moving the layout
        let section = section.id(SharedString::from(format!("section-{}", topic.id))).group(drop_group).p(px(5.)).m(px(-5.)).rounded(px(12.));
        self.drop_area(section, Some(drop_into), cx)
    }

    /// EntrySection: urgent tasks, other tasks, thoughts, done tasks; rows divided by hairlines.
    fn entry_section(&self, key: &str, entries: &[&Entry], group_topic: Option<&str>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tasks = sort_tasks(entries.iter().copied().filter(|e| e.is_task() && !e.done).collect(), &self.ui.task_sort);
        let thoughts = sort_thoughts(entries.iter().copied().filter(|e| !e.is_task()).collect(), &self.ui.thought_sort);
        let done: Vec<&Entry> = entries.iter().copied().filter(|e| e.is_task() && e.done).collect();
        let ordered: Vec<&Entry> =
            tasks.iter().copied().filter(|e| e.urgent).chain(tasks.iter().copied().filter(|e| !e.urgent)).chain(thoughts).chain(done).collect();
        self.entry_rows(key, &ordered, group_topic, cx)
    }

    /// Entry rows divided by hairlines; only those near the visible part are built. `key` names the list on its page.
    pub fn entry_rows(&self, key: &str, entries: &[&Entry], group_topic: Option<&str>, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let rows: Vec<crate::lazy_rows::Row> = entries.iter().map(|e| crate::lazy_rows::Row { key: e.id.clone(), estimate: row_estimate(e), keep: self.keep_row(e) }).collect();
        self.main_rows.column(key, &rows, |i| {
            let e = entries[i];
            // only a just-created entry glides in (pages glide as a whole); other rows stay plain elements
            let row = self.entry_row(e, group_topic, cx).when(i > 0, |d| d.border_t_1().border_color(a(t.border, 0.5)));
            if time::now_ms() - e.created_at < 1500 {
                row.with_animation(
                    SharedString::from(format!("row-in-{}", e.id)),
                    Animation::new(crate::ui::anim_ms(320)).with_easing(ease_out_quint()),
                    |el, d| el.opacity(d).relative().top(px(8. * (1. - d))),
                )
                .into_any_element()
            } else {
                row.into_any_element()
            }
        })
    }

    /// Rows that stay built while they are scrolled out of sight: open in the editor, under the pointer, or the place
    /// a dragged entry would go to.
    fn keep_row(&self, e: &Entry) -> bool {
        self.edit.as_ref().is_some_and(|ed| ed.id == e.id)
            || self.subtask_edit.as_ref().is_some_and(|ed| ed.entry == e.id)
            || [&self.hovered, &self.menu_open].into_iter().flatten().any(|k| k.strip_prefix("entry:") == Some(e.id.as_str()))
            || crate::dnd::is_row_target("main", &e.id)
    }

    /// EntryRow.tsx "Mehr" menu.
    fn entry_menu(&self, e: &Entry, trigger: impl IntoElement, cx: &mut Context<Self>) -> gpui_kit::component::popover::Popover {
        let items = self.entry_menu_entries(e);
        crate::select::menu_keyed(SharedString::from(format!("menu-{}", e.id)), Some(format!("entry:{}", e.id)), trigger, items, rems(14.), cx)
    }

    /// The rows of an entry's menu ("…" button and right-click).
    pub fn entry_menu_entries(&self, e: &Entry) -> Vec<crate::select::MenuEntry> {
        use crate::select::MenuEntry;
        let is_task = e.is_task();
        let id = e.id.clone();
        let resource_id = id.clone();
        let share_id = id.clone();
        let copy_text = format!("{}{}", e.title, if e.body.is_empty() { String::new() } else { format!("\n{}", e.body) });
        let mut items = vec![
            MenuEntry::item("paperclip", format!("{} ({})",tr!("Ressourcen","Resources"),e.resources.len()), move |ws,cx| ws.entry_resources(&resource_id,cx)),
            MenuEntry::item("link-2", tr!("Mindpalace-Link kopieren", "Copy Mindpalace link"), move |ws, cx| ws.copy_link(&share_id, cx)),
            MenuEntry::item("copy", tr!("Kopieren", "Copy"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()))).detail(tr!("für Teams", "for Teams")),
            MenuEntry::Separator,
        ];
        // Priorität and Erinnerung open as submenus (Electron), so the menu fits small windows
        if is_task && !e.done {
            let label = [tr!("Keine Priorität", "No priority"), tr!("Niedrig", "Low"), tr!("Mittel", "Medium"), tr!("Hoch", "High"), tr!("Dringend", "Urgent")][e.priority.min(4) as usize];
            let mut prio = vec![];
            const PRIO_ICON: [&str; 5] = ["prio:0", "prio:1", "prio:2", "prio:3", "prio:4"];
            for (p, name) in [(4u8, tr!("Dringend", "Urgent")), (3, tr!("Hoch", "High")), (2, tr!("Mittel", "Medium")), (1, tr!("Niedrig", "Low")), (0, tr!("Keine Priorität", "No priority"))] {
                let id = id.clone();
                prio.push(MenuEntry::item(PRIO_ICON[p as usize], name, move |ws, cx| ws.set_priority(&id, p, cx)).checked(name == label));
            }
            items.push(MenuEntry::sub(PRIO_ICON[e.priority.min(4) as usize], tr!("Priorität", "Priority"), prio).detail(label));
        }
        let mut remind = self.reminder_menu(e);
        if !remind.is_empty() {
            remind.retain(|m| !matches!(m, MenuEntry::Label(_)));
            if matches!(remind.last(), Some(MenuEntry::Separator)) {
                remind.pop();
            }
            let now = mindpalace_core::time::now_ms();
            let current = e.remind_at.filter(|r| *r > now).map(|r| mindpalace_core::reminders::format_reminder(r, now));
            let sub = MenuEntry::sub("bell", tr!("Erinnerung", "Reminder"), remind);
            items.push(match current {
                Some(c) => sub.detail(c),
                None => sub,
            });
        }
        if !matches!(items.last(), Some(MenuEntry::Separator)) {
            items.push(MenuEntry::Separator);
        }
        if is_task && !e.done {
            let eid = e.id.clone();
            items.push(MenuEntry::item_win("corner-down-right", tr!("Unteraufgabe", "Subtask"), move |ws, w, cx| ws.open_palette(crate::palette::Palette::AddSubtask(eid.clone()), w, cx)));
        }
        let busy = self.hints.busy.contains_key(&e.id);
        if is_task && !e.done && self.ai_on() && !busy {
            let eid = e.id.clone();
            items.push(MenuEntry::item("list-plus", tr!("Unteraufgaben vorschlagen", "Suggest subtasks"), move |ws, cx| ws.suggest_steps(&eid, cx)));
        }
        if !is_task && self.ai_on() && !busy && (e.body.chars().count() > 60 || !e.bullets.is_empty()) {
            let eid = e.id.clone();
            items.push(MenuEntry::item("list-tree", tr!("Strukturieren", "Outline"), move |ws, cx| ws.structure_entry(&eid, cx)));
        }
        let eid = e.id.clone();
        items.push(MenuEntry::item_win("pencil", tr!("Bearbeiten", "Edit"), move |ws, w, cx| ws.start_edit(&eid, w, cx)));
        let eid = e.id.clone();
        items.push(MenuEntry::item_win("arrow-right-left", tr!("Thema ändern …", "Change topic …"), move |ws, w, cx| ws.open_palette(crate::palette::Palette::MoveEntry(eid.clone()), w, cx)));
        let eid = e.id.clone();
        items.push(MenuEntry::item_win("link-2", tr!("Verknüpfen …", "Link to …"), move |ws, w, cx| ws.open_palette(crate::palette::Palette::LinkEntry(eid.clone()), w, cx)));
        items.push(MenuEntry::Separator);
        if !is_task || e.done {
            let id = id.clone();
            items.push(MenuEntry::item("archive", tr!("Archivieren", "Archive"), move |ws, cx| ws.archive_entries(vec![id.clone()], cx)));
        }
        let tid = id.clone();
        items.push(MenuEntry::item("trash", tr!("In den Papierkorb", "Move to trash"), move |ws, cx| ws.trash_entry(&tid, cx)).destructive());
        items
    }

    /// AssigneeTag (EntryRow.tsx): the code with its person's name as tooltip; a click opens the person on
    /// the Bearbeiter page.
    fn assignee_tag(&self, entry_id: &str, code: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let name = self.data.assignee_info.get(code).map(|i| i.name.clone()).filter(|n| !n.is_empty());
        let label = match name {
            Some(n) => trf!("{n} ({code}) – auf der Bearbeiter-Seite öffnen", "Open {n} ({code}) under Assignees"),
            None => trf!("{code} – auf der Bearbeiter-Seite öffnen", "Open {code} under Assignees"),
        };
        let lit = a(t.foreground, if t.dark { 0.18 } else { 0.12 });
        let c = code.to_string();
        div()
            .id(SharedString::from(format!("assignee-{entry_id}-{code}")))
            .flex()
            .h_5()
            .flex_shrink_0()
            .items_center()
            .rounded(px(4.))
            .cursor_pointer()
            .hover(move |s| s.bg(lit))
            .tip(label)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.open_person(&c, cx);
            }))
            .child(assignee_pill(code, &self.data, &t))
    }

    fn entry_row(&self, e: &Entry, group_topic: Option<&str>, cx: &mut Context<Self>) -> Stateful<Div> {
        let editing = self.edit.as_ref().is_some_and(|ed| ed.id == e.id);
        let row = self.entry_row_inner(e, group_topic, cx);
        if editing {
            return row;
        }
        // right-click: the row's menu at the pointer (built only when asked)
        let rid = e.id.clone();
        let row = row.on_mouse_down(MouseButton::Right, cx.listener(move |ws, ev: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            if let Some(entry) = ws.data.entries.iter().find(|x| x.id == rid).cloned() {
                let items = ws.entry_menu_entries(&entry);
                ws.open_ctx_menu(ev.position, items, Some(format!("entry:{rid}")), cx);
            }
        }));
        // the row being dragged stays in place, dimmed, until it is dropped
        let row = row.when(crate::dnd::dragged_entry_id(cx).as_deref() == Some(e.id.as_str()), |r| r.opacity(0.4));
        let row = self.reorder_target(row, e, false, px(-4.), cx);
        crate::dnd::drag_entry(row, e)
    }

    fn entry_row_inner(&self, e: &Entry, group_topic: Option<&str>, cx: &mut Context<Self>) -> Stateful<Div> {
        if self.edit.as_ref().is_some_and(|ed| ed.id == e.id) {
            return div().id(SharedString::from(format!("edit-{}", e.id))).child(self.render_editor(cx));
        }
        let t = cx.tokens().clone();
        // @container/entry breakpoints: md 28rem, lg 32rem, xl 36rem, 2xl 42rem
        let w = self.row_width.get() / crate::REM;
        let (md, lg, xl, xxl) = (w >= 28., w >= 32., w >= 36., w >= 42.);
        let expanded = self.expanded.contains(&e.id);
        let is_task = e.is_task();
        let rel_path = if !xl {
            None
        } else if e.topic_id.as_deref() != group_topic {
            match &e.topic_id {
                None => Some(tr!("Unsortiert", "Unsorted").to_string()),
                Some(tid) => {
                    let depth = group_topic.map(|g| self.data.topic_path(g).split(" › ").count()).unwrap_or(0);
                    Some(self.data.topic_path(tid).split(" › ").skip(depth).collect::<Vec<_>>().join(" › "))
                }
            }
        } else {
            None
        };
        let full_path = e.topic_id.as_deref().map(|x| self.data.topic_path(x)).unwrap_or_else(|| tr!("Unsortiert", "Unsorted").into());
        let tint = e.topic_id.as_deref().map(|tid| tile_tint(topic_hue(Derived::root_of(&self.data, tid)), &t));
        let sub_done = e.subtasks_done();
        let overdue = e.due.as_deref().and_then(time::days_until).is_some_and(|d| d < 0) && !e.done;
        let hover = over(a(t.accent, 0.4), t.background);
        let id = e.id.clone();
        let act = |id: String, icon: &str, cx: &App| {
            button(SharedString::from(id), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide(icon).size(btn_icon_size(BtnSize::IconXs)))
        };
        let hover_key = format!("entry:{}", e.id);
        let hovered = self.is_hovered(&hover_key);
        let busy = self.hints.busy.get(&e.id).copied();
        let toggle_key = hover_key.clone();
        // a text being folded stays whole until its box is small (fold.rs)
        let whole = expanded || crate::fold::moving(&toggle_key);
        let mut actions = hover_slot().h_5();
        // the buttons in it: the title keeps their room free, so nothing wraps anew when they appear
        let mut count = 1.;
        if let Some(job) = busy {
            actions = actions.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_1()
                    .t_xs()
                    .text_color(t.muted_foreground)
                    .child(crate::dotscope::working(format!("busy-{}", e.id), &t))
                    .when(lg, |d| d.child(if job == crate::hints_ui::EntryJob::Steps { tr!("Schritte", "Steps") } else { tr!("Strukturiere", "Outlining") })),
            );
        }
        // narrow rows keep only "Mehr"
        if md && is_task && !e.done && !e.has_any_assignee() {
            count += 1.;
            actions = actions.child(act(format!("assign-{}", e.id), "user-round-plus", cx).tip(tr!("Bearbeiter zuweisen", "Assign someone")));
        }
        if md && is_task && !e.done {
            let eid = e.id.clone();
            count += 1.;
            actions = actions.child(act(format!("addsub-{}", e.id), "corner-down-right", cx).tip(tr!("Unteraufgabe", "Subtask")).on_click(cx.listener(move |ws, _, w, cx| {
                cx.stop_propagation();
                ws.open_palette(crate::palette::Palette::AddSubtask(eid.clone()), w, cx);
            })));
        }
        if md && !is_task {
            let (id, pinned) = (e.id.clone(), e.pinned);
            count += 1.;
            actions = actions.child(
                act(format!("pin-{}", e.id), "pin", cx)
                    .tip(if e.pinned { tr!("Loslösen", "Unpin") } else { tr!("Anheften", "Pin") })
                    .when(e.pinned, |b| b.text_color(t.primary))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_pinned(&id, !pinned, cx))),
            );
        }
        if md {
            let eid = e.id.clone();
            count += 1.;
            actions = actions.child(act(format!("edit-{}", e.id), "pencil", cx).tip(tr!("Bearbeiten", "Edit")).on_click(cx.listener(move |ws, _, w, cx| {
                cx.stop_propagation();
                ws.start_edit(&eid, w, cx);
            })));
        }
        actions = actions.child(self.entry_menu(e, act(format!("more-{}", e.id), "ellipsis", cx), cx));
        // IconXs buttons with gap_0p5, plus the gap to the marks beside them
        let room = r(count * 1.5 + (count - 1.) * 0.125 + 0.375);
        let in_out = format!("hover:{toggle_key}");
        let in_out = just_toggled(&in_out).then(|| SharedString::from(format!("{in_out}-{hovered}")));
        div()
            .id(SharedString::from(format!("entry-{}", e.id)))
            .on_hover(self.hover_listener(hover_key, cx))
            .flex()
            .items_start()
            .gap_2p5()
            .px_4()
            .py_2p5()
            .hover(move |s| s.bg(hover))
            // double-click anywhere on the row (outside its buttons) edits it, like "Bearbeiten"
            .on_click({
                let id = e.id.clone();
                cx.listener(move |this, ev: &ClickEvent, w, cx| {
                    if ev.click_count() == 2 {
                        this.start_edit(&id, w, cx);
                    }
                })
            })
            .child(div().flex().h_5().flex_shrink_0().items_center().child(if is_task {
                let id = e.id.clone();
                div()
                    .id(SharedString::from(format!("check-{}", e.id)))
                    .cursor_pointer()
                    .child(checkbox_anim(e.done, e.priority == 4, 1., &format!("done:{}", e.id), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_done(&id, cx);
                    }))
                    .into_any_element()
            } else if e.pinned {
                lucide("pin").size_3p5().text_color(t.primary).into_any_element()
            } else {
                lucide("lightbulb").size_3p5().text_color(a(t.muted_foreground, 0.55)).into_any_element()
            }))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .relative()
                            .flex()
                            .min_w_0()
                            .items_start()
                            .gap_2()
                            .when(is_task && !e.done && e.priority > 0, |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .h_5()
                                        .flex_shrink_0()
                                        .items_center()
                                        .gap_1()
                                        .id(SharedString::from(format!("prio-{}", e.id)))
                                        .tip(trf!("Priorität: {}", "Priority: {}", [tr!("Keine Priorität", "No priority"), tr!("Niedrig", "Low"), tr!("Mittel", "Medium"), tr!("Hoch", "High"), tr!("Dringend", "Urgent")][e.priority.min(4) as usize]))
                                        .child(priority_icon(e.priority, 14.875, cx))
                                        .when(e.priority == 4 && xxl, |d| d.child(div().t_xs().medium().text_color(t.destructive).child(tr!("Dringend", "Urgent")))),
                                )
                            })
                            .child(
                                div()
                                    .id(SharedString::from(format!("title-{}", e.id)))
                                    .min_w_0()
                                    .flex_1()
                                    .when(busy.is_none(), |d| d.pr(room))
                                    .cursor_pointer()
                                    .t_sm()
                                    .line_height(rems(1.25))
                                    .map(|d| if e.done { d.line_through().text_color(t.muted_foreground) } else { d.medium().text_color(t.foreground) })
                                    // folded, a long title ends after two lines
                                    .child(crate::fold::fold(
                                        "fold-title",
                                        &toggle_key,
                                        expanded,
                                        2.,
                                        div().when(!whole, |d| d.line_clamp(2).text_ellipsis()).child(if e.title.is_empty() { tr!("Ohne Titel", "Untitled").to_string() } else { e.title.clone() }),
                                    ))
                                    .on_click(cx.listener(move |this, ev: &ClickEvent, w, cx| {
                                        if !this.expanded.remove(&id) {
                                            this.expanded.insert(id.clone());
                                        }
                                        if ev.click_count() >= 2 {
                                            // double-click: the second toggle undoes the first, so the row keeps its
                                            // state, and the editor takes its place right away (no visible flip)
                                            cx.stop_propagation();
                                            this.start_edit(&id, w, cx);
                                        } else {
                                            note_toggle(&format!("entry:{id}"));
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .h_5()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1p5()
                                    .when_some(rel_path, |d, p| {
                                        let (border, bg, fg) = tint.unwrap_or((a(t.border, 0.7), a(t.background, 0.6), t.muted_foreground));
                                        d.child(
                                            div()
                                                .id(SharedString::from(format!("path-{}", e.id)))
                                                .tip(full_path.clone())
                                                // text box as tall as the text (no leading), ink lifted onto the icon centre (cap_lift); 3px all round = 20px like the other chips
                                                .flex()
                                                .max_w(rems(11.))
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(border)
                                                .bg(bg)
                                                .p(px(3.))
                                                .text_size(px(12.))
                                                .line_height(px(12.))
                                                .text_color(fg)
                                                .child(lucide("folder").size_3().flex_shrink_0())
                                                .child(div().truncate().cap_lift().child(p)),
                                        )
                                    })
                                    .when(!e.subtasks.is_empty(), |d| d.child(div().id(SharedString::from(format!("meter-{}", e.id))).tip(trf!("{sub_done} von {} Unteraufgaben erledigt", "{sub_done} of {} subtasks done", e.subtasks.len())).flex().h_5().items_center().px_1().rounded_sm().child(progress_count(format!("subtasks-{}", e.id), sub_done, e.subtasks.len(), if lg { rems(3.) } else { rems(1.75) }, &t))))
                                    .children(self.reminder_marks(e, cx))
                                    .when_some(e.due.clone().filter(|_| !e.done), |d, due| {
                                        d.child(
                                            div()
                                                .mono()
                                                .t_px(12., 16.)
                                                .when(overdue, |d| d.text_color(t.destructive))
                                                .when(!overdue, |d| d.text_color(t.muted_foreground))
                                                .child(time::format_due(&due)),
                                        )
                                    })
                                    .when(is_task, |d| d.children(e.who().iter().map(|code| self.assignee_tag(&e.id, code, cx))))
                                    // the marks move aside for the actions, into the room the title left
                                    .relative()
                                    .map(|d| match in_out.clone().filter(|_| busy.is_none()) {
                                        Some(id) => d
                                            .with_animation(id, Animation::new(anim_ms(180)).with_easing(ease_out_quint()), move |d, k| d.left(-room * if hovered { k } else { 1. - k }))
                                            .into_any_element(),
                                        None => d.when(hovered && busy.is_none(), |d| d.left(-room)).into_any_element(),
                                    }),
                            )
                            .map(|d| match in_out {
                                _ if busy.is_some() => d.child(actions),
                                Some(id) => d.child(
                                    actions.absolute().top_0().right_0().with_animation(SharedString::from(format!("acts-{id}")), Animation::new(anim_ms(180)).with_easing(ease_out_quint()), move |d, k| {
                                        d.opacity(((if hovered { k } else { 1. - k }) * 2. - 1.).max(0.)) // only once the marks are out of the way
                                    }),
                                ),
                                None => d.when(hovered, |d| d.child(actions.absolute().top_0().right_0())),
                            }),
                    )
                    .when(!e.body.is_empty() || !e.bullets.is_empty(), |d| {
                        // the whole text starts where the folded line was, so opening only adds to it
                        let inner = if whole {
                            div()
                                .when(!e.body.is_empty(), |d| d.child(div().child(e.body.clone())))
                                .when(!e.bullets.is_empty(), |d| {
                                    d.child(div().when(!e.body.is_empty(), |d| d.mt_1()).flex().flex_col().gap_0p5().children(e.bullets.iter().map(|b| bullet(b, &t))))
                                })
                        } else {
                            // one line, also when the text has paragraphs
                            let text = if e.body.is_empty() { &e.bullets[0] } else { &e.body }.split_whitespace().collect::<Vec<_>>().join(" ");
                            div()
                                .flex()
                                .w_full()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(div().truncate().child(text))
                                .when(!e.bullets.is_empty(), |d| d.child(div().flex_shrink_0().mono().t_px(11.5, 15.).text_color(t.faint).child(trf!("{} Punkte ▸", "{} points ▸", e.bullets.len()))))
                        };
                        d.child(
                            div()
                                .mt_1()
                                .t_px(13., 13. * 1.625)
                                .text_color(if expanded { a(t.foreground, 0.8) } else { t.muted_foreground })
                                .child(crate::fold::fold(SharedString::from(format!("fold-body-{}", e.id)), &toggle_key, expanded, 1., inner)),
                        )
                    })
                    .when_some(self.other_versions(e, cx), |d, v| d.child(v))
                    .when_some(self.link_row(e, !matches!(self.selection, Selection::Archive(_)), cx), |d, row| d.child(row.mt_1p5()))
                    // always there, whether the text above is folded or not
                    .when(is_task && !e.subtasks.is_empty(), |d| d.child(self.subtask_list(e, crate::dnd::SubtaskPlace::List, cx).mt_1p5())),
            )
    }

    fn done_section(&self, done: &[&Entry], group_topic: Option<&str>, cx: &mut Context<Self>) -> Option<AnyElement> {
        if done.is_empty() {
            return None;
        }
        let t = cx.tokens().clone();
        let open = self.ui.done_open;
        let mut sorted = done.to_vec();
        sorted.sort_by(|a, b| b.done_at.unwrap_or(0).cmp(&a.done_at.unwrap_or(0)));
        let fg = t.foreground;
        let done_ids: Vec<String> = done.iter().map(|e| e.id.clone()).collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    section_label(&t)
                        .child(
                            div()
                                .id("done-toggle")
                                .flex()
                                .cursor_pointer()
                                .items_center()
                                .gap_1p5()
                                .hover(move |s| s.text_color(fg))
                                .child(lucide("chevron-down").size_3p5().when(!open, |i| i.rotate(radians(-std::f32::consts::FRAC_PI_2))))
                                .child(tr!("Erledigt", "Done"))
                                .child(done.len().to_string())
                                .on_click(cx.listener(|this, _, _, cx| this.update_ui(|u| u.done_open = !u.done_open, cx))),
                        )
                        .child(
                            button("archive-done", BtnVariant::GhostMuted, BtnSize::Micro, cx)
                                .ml_auto()
                                .child(lucide("archive").size_3())
                                .child(tr!("Archivieren", "Archive"))
                                .tip(tr!("Alle erledigten Aufgaben der Ansicht archivieren", "Archive all completed tasks in this view"))
                                .on_click(cx.listener(move |ws, _, _, cx| {
                                    let n = done_ids.len();
                                    ws.archive_entries_labeled(done_ids.clone(), trf!("{n} erledigte Aufgaben archiviert", "{n} completed tasks archived"), cx);
                                })),
                        ),
                )
                .when(open, |d| d.child(group(&t).child(self.entry_section("done", &sorted, group_topic, cx))))
                .into_any_element(),
        )
    }
}

/// SECTION_LABEL: h-7 gap-2 px-1 text-xs medium muted.
fn section_label(t: &Tokens) -> Div {
    div().flex().h_7().items_center().gap_2().px_1().t_xs().medium().text_color(t.muted_foreground)
}

/// "Stichwort: Inhalt" gets a bold keyword.
fn bullet(text: &str, t: &Tokens) -> Div {
    let row = div().flex().gap_2().child(div().text_color(a(t.muted_foreground, 0.6)).child("•"));
    match text.split_once(": ") {
        Some((k, v)) if k.chars().count() <= 32 && !k.contains(':') => row.child(
            div().flex().flex_wrap().child(div().medium().text_color(t.foreground).child(format!("{k}:"))).child(div().ml_1().child(v.to_string())),
        ),
        _ => row.child(div().child(text.to_string())),
    }
}
