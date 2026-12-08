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
            // complete: one lit Hex dot
            lit_dot(true, 6., t).into_any_element()
        } else {
            div().w(line_w).flex_shrink_0().child(crate::dotscope::strip(key, if total > 0 { done as f32 / total as f32 } else { 0. }, 1, 3.2, t)).into_any_element()
        })
        .child(div().flex().child(done.to_string()).child(div().text_color(t.faint).child(format!("/{total}"))))
}

fn sort_tasks<'a>(mut v: Vec<&'a Entry>, sort: &str) -> Vec<&'a Entry> {
    v.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| crate::state::base_compare(sort, a, b)));
    v
}

fn sort_thoughts<'a>(mut v: Vec<&'a Entry>, sort: &str) -> Vec<&'a Entry> {
    v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| crate::state::base_compare(sort, a, b)));
    v
}

/// What a folder holds, for its heading.
struct FolderInfo<'a> {
    topic: &'a Topic,
    sub: Vec<&'a Entry>,
    children: Vec<&'a Topic>,
    open: bool,
    thoughts: usize,
    urgent: bool,
    done_count: usize,
    task_count: usize,
}

impl Workspace {
    fn list_filter(&self, e: &Entry) -> bool {
        let f = match self.filter {
            Filter::All => true,
            Filter::Thoughts => !e.is_task(),
            Filter::Open => is_open_task(e),
            Filter::Done => e.is_task() && e.done,
        };
        let a = match self.assignee_filter.as_deref() {
            None => true,
            Some("__none") => e.is_task() && e.assignee.is_none(),
            Some(code) => e.assignee.as_deref() == Some(code),
        };
        f && a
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
        let t = cx.tokens().clone();
        let any_open = !self.ui.group_open.is_empty() || !self.expanded.is_empty();
        let show_assignees = !self.data.assignees.is_empty() && base.iter().any(|e| e.is_task());
        let open_count = |code: Option<&str>| {
            base.iter()
                .filter(|e| is_open_task(e) && match code {
                    Some("__none") => e.assignee.is_none(),
                    Some(c) => e.assignee.as_deref() == Some(c),
                    None => true,
                })
                .count()
        };
        // @container/toolbar: the bar is the page column plus -mx-1/px-1
        let bar_w = (self.page_width.get() + 8.5) / crate::REM;
        let (seg_labels, toggle_label, sort_label) = (bar_w >= 36., bar_w >= 42., bar_w >= 48.);
        // mono counts beside the filter labels
        let seg_count = |f: Filter| -> usize {
            base.iter()
                .filter(|e| match f {
                    Filter::All => true,
                    Filter::Thoughts => !e.is_task(),
                    Filter::Open => e.is_task() && !e.done,
                    Filter::Done => e.is_task() && e.done,
                })
                .count()
        };
        let segment = |id: &'static str, label: &'static str, f: Filter, cx: &mut Context<Self>| {
            let n = seg_count(f);
            let tk = cx.tokens().clone();
            let on = self.filter == f;
            // segmented toggle: pressed = background (dark: input/72), hover = background/55 (dark: input/32)
            let hover_bg = a(tk.foreground, 0.04);
            let on_bg = tk.card;
            let fg = tk.foreground;
            div()
                .id(id)
                .flex()
                .h_6()
                .items_center()
                .justify_center()
                .px(r(0.625) - px(1.))
                .rounded(px(6.))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .t_sm()
                .map(|d| {
                    if on {
                        d.bg(on_bg).text_color(tk.foreground).border_color(tk.border).shadow(vec![BoxShadow {
                            color: tk.plate_edge,
                            offset: point(px(0.), px(1.)),
                            blur_radius: px(0.),
                            spread_radius: px(0.),
                            inset: true,
                        }])
                    } else {
                        d.text_color(tk.muted_foreground).hover(move |s| s.bg(hover_bg).text_color(fg))
                    }
                })
                .gap_1p5()
                // the active tab carries a lit Hex dot
                .when(on, |d| {
                    let dot = lit_dot(true, 4., &tk);
                    d.child(dot.with_animation(
                        SharedString::from(format!("seg-dot-{id}")),
                        Animation::new(crate::ui::anim_ms(260)).with_easing(ease_out_quint()),
                        |el, d| el.opacity(d).size(px(1. + 3. * d)),
                    ))
                })
                .map(|d| {
                    if seg_labels {
                        d.child(label).child(div().mono().t_px(11., 14.).text_color(if on { tk.muted_foreground } else { tk.faint }).child(n.to_string()))
                    } else {
                        let icon = match f {
                            Filter::All => "layers",
                            Filter::Thoughts => "lightbulb",
                            Filter::Open => "circle",
                            Filter::Done => "circle-check",
                        };
                        d.child(lucide(icon).size_4().opacity(0.8))
                    }
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.filter = f;
                    cx.notify();
                }))
                .with_animation(
                    SharedString::from(format!("seg-{id}-{on}")),
                    Animation::new(crate::ui::anim_ms(220)).with_easing(ease_out_quint()),
                    move |el, d| if on { el.opacity(0.55 + 0.45 * d) } else { el },
                )
        };
        let chip = |id: SharedString, code: Option<&str>, label: &str, n: Option<usize>, cx: &mut Context<Self>| {
            let tk = cx.tokens().clone();
            let on = self.assignee_filter.as_deref() == code;
            let code_owned = code.map(str::to_owned);
            button(id, if on { BtnVariant::Secondary } else { BtnVariant::GhostMuted }, BtnSize::Xs, cx)
                .when(on, |b| b.border_color(tk.border))
                .map(|b| match code {
                    Some(c) if c != "__none" => b.child(assignee_pill(c, &self.data, &tk).ml(px(-4.)).h(rems(1.125)).px_1()),
                    _ => b.child(label.to_string()),
                })
                .when_some(n, |b, n| b.child(div().opacity(0.6).child(n.to_string())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.assignee_filter = if on && code_owned.is_some() { None } else { code_owned.clone() };
                    cx.notify();
                }))
        };
        let mut chips: Vec<AnyElement> = vec![chip("af-all".into(), None, "Alle", None, cx).into_any_element()];
        for code in self.data.assignees.clone() {
            let n = open_count(Some(&code));
            chips.push(chip(SharedString::from(format!("af-{code}")), Some(&code), &code, Some(n), cx).into_any_element());
        }
        let none_n = open_count(Some("__none"));
        chips.push(chip("af-none".into(), Some("__none"), "Ohne", Some(none_n), cx).into_any_element());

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
                    .child(div().flex_shrink_0().mr_1().child(caps("Einträge", &t)))
                    .child(
                        button("toggle-all", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                            .child(lucide(if any_open { "chevrons-down-up" } else { "chevrons-up-down" }).size_3p5())
                            .when(toggle_label, |b| b.child(if any_open { "Alle zuklappen" } else { "Alle aufklappen" }))
                            .when(!toggle_label, |b| b.tip(if any_open { "Alle zuklappen" } else { "Alle aufklappen" }))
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
                            .child({
                                let thoughts_only = self.filter == Filter::Thoughts;
                                let label = crate::state::sort_label(if thoughts_only { &self.ui.thought_sort } else { &self.ui.task_sort });
                                let mut items = vec![];
                                if !matches!(self.filter, Filter::Thoughts | Filter::Done) {
                                    items.push(crate::select::MenuEntry::Label("Aufgaben".into()));
                                    for (k, l) in std::iter::once(("due", "Fälligkeit")).chain(crate::state::THOUGHT_SORTS) {
                                        let on = self.ui.task_sort == k;
                                        items.push(crate::select::MenuEntry::item("dot", l, move |ws, cx| {
                                            ws.ui.task_sort = k.to_string();
                                            ws.ui.save();
                                            cx.notify();
                                        }).checked(on).no_icon());
                                    }
                                }
                                if matches!(self.filter, Filter::All | Filter::Thoughts) {
                                    items.push(crate::select::MenuEntry::Label("Gedanken".into()));
                                    for (k, l) in crate::state::THOUGHT_SORTS {
                                        let on = self.ui.thought_sort == k;
                                        items.push(crate::select::MenuEntry::item("dot", l, move |ws, cx| {
                                            ws.ui.thought_sort = k.to_string();
                                            ws.ui.save();
                                            cx.notify();
                                        }).checked(on).no_icon());
                                    }
                                }
                                crate::select::menu(
                                    "sort-menu",
                                    button("sort", BtnVariant::GhostMuted, BtnSize::Xs, cx).tip("Sortierung").child(lucide("arrow-up-down").size_3p5()).when(sort_label, |b| b.child(label)),
                                    items,
                                    rems(13.),
                                    cx,
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .gap_0p5()
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(a(t.border, 0.6))
                                    .bg(a(t.foreground, if t.dark { 0.025 } else { 0.035 }))
                                    .p(px(2.))
                                    .child(segment("f-all", "Alle", Filter::All, cx))
                                    .child(segment("f-thoughts", "Gedanken", Filter::Thoughts, cx))
                                    .child(segment("f-open", "Offen", Filter::Open, cx))
                                    .child(segment("f-done", "Erledigt", Filter::Done, cx)),
                            ),
                    ),
            )
            .when(show_assignees, |el| {
                el.child(
                    div()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap_1()
                        .child(div().mr_1p5().child(caps("Bearbeiter", &t)))
                        .children(chips),
                )
            })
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
                ("Keine Treffer", "Versuch es mit anderen Wörtern.")
            } else if matches!(self.selection, Selection::Archive(_)) {
                ("Archiv ist leer", "Schreib eine Notiz. Die KI formuliert sie aus und sortiert sie ein.")
            } else {
                ("Noch nichts erfasst", "Schreib eine Notiz. Die KI formuliert sie aus und sortiert sie ein.")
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
                        .child(div().t_xs().text_color(t.muted_foreground).child(hint)),
                )
                .into_any_element();
        }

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
            let label = |k: &str| if k.is_empty() { "Unsortiert".to_string() } else { self.data.topic_path(k) };
            groups.sort_by_key(|(k, _)| label(k).to_lowercase());
            let mut col = div().flex().flex_col().gap_4();
            for (k, items) in &groups {
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(section_label(&t).child(lucide("folder").size_3p5()).child(label(k)))
                        .child(group(&t).child(self.entry_section(items, (!k.is_empty()).then_some(k.as_str()), cx))),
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
        folders.sort_by_key(|t| t.name.to_lowercase());
        let direct: Vec<&Entry> = open.iter().copied().filter(|e| e.topic_id == root_id).collect();
        let infos: Vec<FolderInfo> = folders.iter().filter_map(|c| self.folder_info(c, &open, &list, d, filter_active)).collect();
        let has_rows = !direct.is_empty() || !infos.is_empty();

        let mut col = div().flex().flex_col().gap_4();
        if has_rows {
            match root_id.as_deref() {
                // a topic page: its own entries take drops into the topic itself
                Some(root) => {
                    let body = (!direct.is_empty()).then(|| group(&t).child(self.entry_section(&direct, Some(root), cx)).into_any_element());
                    col = col.children(self.direct_drop(root, body, cx));
                }
                None if !direct.is_empty() => col = col.child(group(&t).child(self.entry_section(&direct, None, cx))),
                None => {}
            }
            for f in &infos {
                col = col.child(self.folder_section(f, &open, &list, d, filter_active, cx));
            }
        } else {
            let (head, sub) = if filter_active {
                ("Nichts passt zum Filter", "Filter zurücksetzen, um alle Einträge zu sehen.")
            } else if !done.is_empty() {
                ("Alles erledigt", "Hier ist nichts mehr offen.")
            } else {
                ("Noch nichts erfasst", "Schreib eine Notiz. Die KI formuliert sie aus und sortiert sie ein.")
            };
            col = col.child(
                group(&t)
                    .items_center()
                    .gap_1()
                    .px_6()
                    .py_10()
                    .child(div().t_sm().medium().child(head))
                    .child(div().t_xs().text_color(t.muted_foreground).child(sub)),
            );
        }
        if self.filter != Filter::Done {
            col = col.when_some(self.done_section(&done, root_id.as_deref(), cx), |c, s| c.child(s));
        } else if !done.is_empty() {
            col = col.child(group(&t).child(self.entry_section(&done, root_id.as_deref(), cx)));
        }
        col.into_any_element()
    }

    fn folder_section(&self, f: &FolderInfo, entries: &[&Entry], all: &[&Entry], d: &Derived, filter_active: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let topic = f.topic;
        let toggle_id = topic.id.clone();
        let open_topic_id = topic.id.clone();

        // Chip rows down to the picked subfolder.
        let picked = self.ui.folder_pick.get(&topic.id).cloned();
        let mut chain: Vec<String> = vec![];
        if let Some(p) = &picked {
            let mut path = vec![];
            let mut cur = self.data.topic(p);
            while let Some(x) = cur {
                path.push(x.id.clone());
                cur = x.parent_id.as_deref().and_then(|q| self.data.topic(q));
            }
            path.reverse();
            if let Some(at) = path.iter().position(|x| *x == topic.id) {
                chain = path[at + 1..].to_vec();
            }
        }
        let focus_id = chain.last().cloned().unwrap_or_else(|| topic.id.clone());
        let focus_sub: Vec<&Entry> = if focus_id == topic.id {
            f.sub.clone()
        } else {
            self.data.topic(&focus_id).and_then(|c| self.folder_info(c, entries, all, d, filter_active)).map(|x| x.sub).unwrap_or_else(|| f.sub.clone())
        };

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
                                .tip(format!("{} von {} Aufgaben erledigt", f.done_count, f.task_count))
                                .child(progress_count(format!("folder-{}", f.topic.id), f.done_count, f.task_count, rems(3.5), &t)),
                        )
                    })
                    .when(f.thoughts > 0, |d| d.child(format!("{} {}", f.thoughts, if f.thoughts == 1 { "Gedanke" } else { "Gedanken" })))
                    .when(f.task_count == 0 && f.thoughts == 0, |d| d.child("leer")),
            );

        // while an entry is dragged the section shows its (enlarged) drop area as a dot matrix behind the content
        let drop_group = SharedString::from(format!("drop-{}", topic.id));
        let mut section = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .relative()
            .when(crate::dnd::entry_drag_active(cx), |d| d.child(crate::dnd::drop_field(drop_group.clone(), &t)))
            .child(heading);
        // the whole section takes dropped entries (into the picked subfolder, if any)
        let drop_into = focus_id.clone();
        if f.open {
            // the opened body (chip rows and entries) fades in when the folder was just unfolded
            let mut body = div().flex().flex_col().gap_1p5();
            // one chip row per level
            for (i, parent) in std::iter::once(topic.id.clone()).chain(chain.iter().cloned()).enumerate() {
                let Some(pt) = self.data.topic(&parent) else { continue };
                let mut kids: Vec<&Topic> =
                    self.data.topics.iter().filter(|x| x.parent_id.as_deref() == Some(pt.id.as_str()) && !d.archived_topics.contains(&x.id)).collect();
                kids.sort_by_key(|x| x.name.to_lowercase());
                let items: Vec<FolderInfo> = kids.into_iter().filter_map(|c| self.folder_info(c, entries, all, d, filter_active)).collect();
                if items.is_empty() {
                    continue;
                }
                let active = chain.get(i).cloned();
                let section_id = topic.id.clone();
                let parent_for_all = parent.clone();
                let mut row = div().mx(px(-4.25)).flex().min_w_0().items_center().gap_1().px_1().py_0p5();
                row = row.child(self.folder_chip(
                    SharedString::from(format!("chip-all-{parent}")),
                    None,
                    "Alle",
                    active.is_none(),
                    cx,
                    move |this, cx| {
                        let pick = if parent_for_all == section_id { None } else { Some(parent_for_all.clone()) };
                        let sid = section_id.clone();
                        this.update_ui(|u| match pick {
                            Some(p) => {
                                u.folder_pick.insert(sid, p);
                            }
                            None => {
                                u.folder_pick.remove(&sid);
                            }
                        }, cx);
                    },
                ));
                for c in &items {
                    let on = active.as_deref() == Some(c.topic.id.as_str());
                    let sid = topic.id.clone();
                    let cid = c.topic.id.clone();
                    let parent_c = parent.clone();
                    row = row.child(self.folder_chip(SharedString::from(format!("chip-{}", c.topic.id)), Some(c), &c.topic.name, on, cx, move |this, cx| {
                        let pick = if on { if parent_c == sid { None } else { Some(parent_c.clone()) } } else { Some(cid.clone()) };
                        let sid = sid.clone();
                        this.update_ui(|u| match pick {
                            Some(p) => {
                                u.folder_pick.insert(sid, p);
                            }
                            None => {
                                u.folder_pick.remove(&sid);
                            }
                        }, cx);
                    }));
                }
                body = body.child(row);
            }
            body = if focus_sub.is_empty() {
                body.child(
                    div()
                        .flex()
                        .h_11()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.))
                        .border_1()
                        .border_dashed()
                        .border_color(t.border)
                        .t_xs()
                        .text_color(t.faint)
                        .child("Leer. Einträge hierher ziehen."),
                )
            } else {
                body.child(group(&t).child(self.entry_section(&focus_sub, Some(&focus_id), cx)))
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
                            .child(div().truncate().child(e.title.clone()))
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
        // while dragging, every section grows by a tall "IN „X“ ABLEGEN" slot: big targets even for folded folders
        let drop_name = self.data.topic(&drop_into).map(|x| x.name.clone()).unwrap_or_default();
        let section = section.when(crate::dnd::entry_drag_active(cx), |d| d.child(crate::dnd::drop_slot(drop_group.clone(), &drop_name, &t)));
        // padding with a matching negative margin: a big target around heading and card without moving the layout
        let section = section.id(SharedString::from(format!("section-{}", topic.id))).group(drop_group).p(px(8.)).m(px(-8.)).rounded(px(14.));
        self.drop_target(section, Some(drop_into), false, cx)
    }

    fn folder_chip(
        &self,
        id: SharedString,
        f: Option<&FolderInfo>,
        label: &str,
        active: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let t = cx.tokens().clone();
        button(id, if active { BtnVariant::Secondary } else { BtnVariant::GhostMuted }, BtnSize::Xs, cx)
            .when(active, |b| b.border_color(t.border))
            .when_some(f, |b, f| {
                let hue = topic_hue(Derived::root_of(&self.data, &f.topic.id));
                b.child(lucide(&topic_icon_name(f.topic.icon.as_deref(), active)).size_3p5().text_color(icon_tint(hue, &t)))
            })
            .child(label.to_string())
            .when_some(f.filter(|f| f.urgent), |b, _| b.child(priority_icon(4, 12.75, cx)))
            .when_some(f, |b, f| b.child(div().opacity(0.6).child(f.sub.len().to_string())))
            .when_some(f.filter(|f| !f.children.is_empty()), |b, _| {
                b.child(lucide("chevron-right").size_3p5().opacity(0.5).when(active, |i| i.rotate(radians(std::f32::consts::FRAC_PI_2))))
            })
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
    }

    /// EntrySection: urgent tasks, other tasks, thoughts, done tasks; rows divided by hairlines.
    fn entry_section(&self, entries: &[&Entry], group_topic: Option<&str>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let tasks = sort_tasks(entries.iter().copied().filter(|e| e.is_task() && !e.done).collect(), &self.ui.task_sort);
        let thoughts = sort_thoughts(entries.iter().copied().filter(|e| !e.is_task()).collect(), &self.ui.thought_sort);
        let done: Vec<&Entry> = entries.iter().copied().filter(|e| e.is_task() && e.done).collect();
        let ordered: Vec<&Entry> =
            tasks.iter().copied().filter(|e| e.urgent).chain(tasks.iter().copied().filter(|e| !e.urgent)).chain(thoughts).chain(done).collect();
        div().flex().flex_col().children(ordered.into_iter().enumerate().map(|(i, e)| {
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
        }))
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
        let copy_text = format!("{}{}", e.title, if e.body.is_empty() { String::new() } else { format!("\n{}", e.body) });
        let mut items = vec![
            MenuEntry::item("copy", "Kopieren", move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()))).detail("für Teams"),
            MenuEntry::Separator,
        ];
        // Priorität and Erinnerung open as submenus (Electron), so the menu fits small windows
        if is_task && !e.done {
            let label = ["Keine Priorität", "Niedrig", "Mittel", "Hoch", "Dringend"][e.priority.min(4) as usize];
            let mut prio = vec![];
            for (p, name) in [(4u8, "Dringend"), (3, "Hoch"), (2, "Mittel"), (1, "Niedrig"), (0, "Keine Priorität")] {
                let id = id.clone();
                prio.push(MenuEntry::item("chevron-right", name, move |ws, cx| ws.set_priority(&id, p, cx)).no_icon().checked(name == label));
            }
            items.push(MenuEntry::sub("signal", "Priorität", prio).detail(label));
        }
        let mut remind = self.reminder_menu(e);
        if !remind.is_empty() {
            remind.retain(|m| !matches!(m, MenuEntry::Label(_)));
            if matches!(remind.last(), Some(MenuEntry::Separator)) {
                remind.pop();
            }
            let now = mindpalace_core::time::now_ms();
            let current = e.remind_at.filter(|r| *r > now).map(|r| mindpalace_core::reminders::format_reminder(r, now));
            let sub = MenuEntry::sub("bell", "Erinnerung", remind);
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
            items.push(MenuEntry::item_win("corner-down-right", "Unteraufgabe", move |ws, w, cx| ws.open_palette(crate::palette::Palette::AddSubtask(eid.clone()), w, cx)));
        }
        let busy = self.hints.busy.contains_key(&e.id);
        if is_task && !e.done && self.ai_on() && !busy {
            let eid = e.id.clone();
            items.push(MenuEntry::item("list-plus", "Unteraufgaben vorschlagen", move |ws, cx| ws.suggest_steps(&eid, cx)));
        }
        if !is_task && self.ai_on() && !busy && (e.body.chars().count() > 60 || !e.bullets.is_empty()) {
            let eid = e.id.clone();
            items.push(MenuEntry::item("list-tree", "Strukturieren", move |ws, cx| ws.structure_entry(&eid, cx)));
        }
        let eid = e.id.clone();
        items.push(MenuEntry::item_win("pencil", "Bearbeiten", move |ws, w, cx| ws.start_edit(&eid, w, cx)));
        let eid = e.id.clone();
        items.push(MenuEntry::item_win("arrow-right-left", "Thema ändern …", move |ws, w, cx| ws.open_palette(crate::palette::Palette::MoveEntry(eid.clone()), w, cx)));
        let eid = e.id.clone();
        items.push(MenuEntry::item_win("link-2", "Verknüpfen …", move |ws, w, cx| ws.open_palette(crate::palette::Palette::LinkEntry(eid.clone()), w, cx)));
        items.push(MenuEntry::Separator);
        if !is_task || e.done {
            let id = id.clone();
            items.push(MenuEntry::item("archive", "Archivieren", move |ws, cx| ws.archive_entries(vec![id.clone()], cx)));
        }
        let tid = id.clone();
        items.push(MenuEntry::item("trash", "In den Papierkorb", move |ws, cx| ws.trash_entry(&tid, cx)).destructive());
        items
    }

    /// AssigneeTag (EntryRow.tsx): the code with its person's name as tooltip; a click opens the person on
    /// the Bearbeiter page.
    fn assignee_tag(&self, entry_id: &str, code: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let name = self.data.assignee_info.get(code).map(|i| i.name.clone()).filter(|n| !n.is_empty());
        let label = match name {
            Some(n) => format!("{n} ({code}) – auf der Bearbeiter-Seite öffnen"),
            None => format!("{code} – auf der Bearbeiter-Seite öffnen"),
        };
        let lit = a(t.foreground, if t.dark { 0.18 } else { 0.12 });
        let c = code.to_string();
        div()
            .id(SharedString::from(format!("assignee-{entry_id}")))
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

    pub fn entry_row_public(&self, e: &Entry, group_topic: Option<&str>, cx: &mut Context<Self>) -> Stateful<Div> {
        self.entry_row(e, group_topic, cx)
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
        crate::dnd::drag_entry(row, &e.id, &e.title, e.is_task())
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
                None => Some("Unsortiert".to_string()),
                Some(tid) => {
                    let depth = group_topic.map(|g| self.data.topic_path(g).split(" › ").count()).unwrap_or(0);
                    Some(self.data.topic_path(tid).split(" › ").skip(depth).collect::<Vec<_>>().join(" › "))
                }
            }
        } else {
            None
        };
        let full_path = e.topic_id.as_deref().map(|x| self.data.topic_path(x)).unwrap_or_else(|| "Unsortiert".into());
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
        let mut actions = hover_slot().h_5();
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
                    .when(lg, |d| d.child(if job == crate::hints_ui::EntryJob::Steps { "Schritte" } else { "Strukturiere" })),
            );
        }
        // narrow rows keep only "Mehr"
        if md && is_task && !e.done && e.assignee.is_none() {
            actions = actions.child(act(format!("assign-{}", e.id), "user-round-plus", cx).tip("Bearbeiter zuweisen"));
        }
        if md && is_task && !e.done {
            let eid = e.id.clone();
            actions = actions.child(act(format!("addsub-{}", e.id), "corner-down-right", cx).tip("Unteraufgabe").on_click(cx.listener(move |ws, _, w, cx| {
                cx.stop_propagation();
                ws.open_palette(crate::palette::Palette::AddSubtask(eid.clone()), w, cx);
            })));
        }
        if md && !is_task {
            let (id, pinned) = (e.id.clone(), e.pinned);
            actions = actions.child(
                act(format!("pin-{}", e.id), "pin", cx)
                    .tip(if e.pinned { "Loslösen" } else { "Anheften" })
                    .when(e.pinned, |b| b.text_color(t.primary))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_pinned(&id, !pinned, cx))),
            );
        }
        if md {
            let eid = e.id.clone();
            actions = actions.child(act(format!("edit-{}", e.id), "pencil", cx).tip("Bearbeiten").on_click(cx.listener(move |ws, _, w, cx| {
                cx.stop_propagation();
                ws.start_edit(&eid, w, cx);
            })));
        }
        actions = actions.child(self.entry_menu(e, act(format!("more-{}", e.id), "ellipsis", cx), cx));
        div()
            .id(SharedString::from(format!("entry-{}", e.id)))
            .on_hover(self.hover_listener(hover_key, cx))
            .flex()
            .items_start()
            .gap_2p5()
            .px_4()
            .py_2p5()
            .hover(move |s| s.bg(hover))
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
                                        .tip(format!("Priorität: {}", ["Keine Priorität", "Niedrig", "Mittel", "Hoch", "Dringend"][e.priority.min(4) as usize]))
                                        .child(priority_icon(e.priority, 14.875, cx))
                                        .when(e.priority == 4 && xxl, |d| d.child(div().t_xs().medium().text_color(t.destructive).child("Dringend"))),
                                )
                            })
                            .child(
                                div()
                                    .id(SharedString::from(format!("title-{}", e.id)))
                                    .min_w_0()
                                    .flex_1()
                                    .cursor_pointer()
                                    .t_sm()
                                    .line_height(rems(1.25))
                                    .map(|d| if e.done { d.line_through().text_color(t.muted_foreground) } else { d.medium().text_color(t.foreground) })
                                    .child(if e.title.is_empty() { "Ohne Titel".to_string() } else { e.title.clone() })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        note_toggle(&format!("entry:{id}"));
                                        if !this.expanded.remove(&id) {
                                            this.expanded.insert(id.clone());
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
                                                .flex()
                                                .h_5()
                                                .max_w(rems(11.))
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(border)
                                                .bg(bg)
                                                .px_1p5()
                                                .t_xs()
                                                .text_color(fg)
                                                .child(lucide("folder").size_3().flex_shrink_0())
                                                .child(div().truncate().child(p)),
                                        )
                                    })
                                    .when(!e.subtasks.is_empty(), |d| d.child(div().id(SharedString::from(format!("meter-{}", e.id))).tip(format!("{sub_done} von {} Unteraufgaben erledigt{}", e.subtasks.len(), if expanded { "" } else { " – anzeigen" })).flex().h_5().items_center().px_1().rounded_sm().child(progress_count(format!("subtasks-{}", e.id), sub_done, e.subtasks.len(), if lg { rems(3.) } else { rems(1.75) }, &t))))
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
                                    .when_some(e.assignee.clone().filter(|_| is_task), |d, code| d.child(self.assignee_tag(&e.id, &code, cx))),
                            ),
                    )
                    .when(!expanded && (!e.body.is_empty() || !e.bullets.is_empty()), |d| {
                        let text = if e.body.is_empty() { e.bullets[0].clone() } else { e.body.clone() };
                        d.child(
                            div()
                                .mt_1()
                                .flex()
                                .w_full()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .t_px(13., 13. * 1.625)
                                .text_color(t.muted_foreground)
                                .child(div().truncate().child(text))
                                .when(!e.bullets.is_empty(), |d| d.child(div().flex_shrink_0().mono().t_px(11.5, 15.).text_color(t.faint).child(format!("{} Punkte ▸", e.bullets.len())))),
                        )
                    })
                    .when(expanded && (!e.body.is_empty() || !e.bullets.is_empty()), |d| {
                        // the body text stays where the preview line was (no fade, no jump); only the bullets below are new
                        d.child(
                            div()
                                .mt_1()
                                .t_px(13., 13. * 1.625)
                                .text_color(a(t.foreground, 0.8))
                                .when(!e.body.is_empty(), |d| d.child(div().child(e.body.clone())))
                                .when(!e.bullets.is_empty(), |d| {
                                    d.child(reveal_part(div().mt_1().flex().flex_col().gap_0p5().children(e.bullets.iter().map(|b| bullet(b, &t))), &format!("entry:{}", e.id), "bullets"))
                                }),
                        )
                    })
                    .when_some(self.link_row(e, !matches!(self.selection, Selection::Archive(_)), cx), |d, row| d.child(row.mt_1p5()))
                    .when(expanded && is_task && !e.subtasks.is_empty(), |d| {
                        d.child(reveal_part(div().mt_2().flex().flex_col().gap_0p5().children(e.subtasks.iter().map(|s| {
                            let (eid, sid) = (e.id.clone(), s.id.clone());
                            div()
                                .id(SharedString::from(format!("sub-{}", s.id)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| this.toggle_subtask(&eid, &sid, cx)))
                                .flex()
                                .min_h_6()
                                .items_center()
                                .gap_2()
                                .t_px(13., 19.5)
                                .child(checkbox_anim(s.done, false, 0.875, &format!("sub:{}", s.id), cx))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .map(|d| if s.done { d.line_through().text_color(t.muted_foreground) } else { d.text_color(a(t.foreground, 0.85)) })
                                        .child(s.text.clone()),
                                )
                        })), &format!("entry:{}", e.id), "subtasks"))
                    }),
            )
            .when(hovered || busy.is_some(), |d| d.child(slide_in(actions, SharedString::from(format!("acts-{}", e.id)), r(if busy.is_some() { 14. } else { 8. }))))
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
                                .child("Erledigt")
                                .child(done.len().to_string())
                                .on_click(cx.listener(|this, _, _, cx| this.update_ui(|u| u.done_open = !u.done_open, cx))),
                        )
                        .child(
                            button("archive-done", BtnVariant::GhostMuted, BtnSize::Micro, cx)
                                .ml_auto()
                                .child(lucide("archive").size_3())
                                .child("Archivieren")
                                .tip("Alle erledigten Aufgaben der Ansicht archivieren")
                                .on_click(cx.listener(move |ws, _, _, cx| {
                                    let n = done_ids.len();
                                    ws.archive_entries_labeled(done_ids.clone(), format!("{n} erledigte Aufgaben archiviert"), cx);
                                })),
                        ),
                )
                .when(open, |d| d.child(group(&t).child(self.entry_section(&sorted, group_topic, cx))))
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
