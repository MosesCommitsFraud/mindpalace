//! Sidebar (port of Sidebar.tsx + SidebarFooter.tsx).

use crate::dnd::{DraggedSubtask, SubtaskPlace};
use crate::state::{DEFAULT_SIDEBAR, Derived, MIN_SIDEBAR, Selection, is_open_task};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::{Entry, Topic};

/// Linear-style tree: each level's icon sits under the name of the row above (16px icon + 10px gap).
pub const LEVEL: f32 = 26.;
/// `--sidebar-row-content-inset`; rows draw their selection ring as a 1px border, so the padding is 1px less.
pub fn row_inset() -> Pixels {
    r(0.625) - px(1.)
}

/// ROW: h-8 rounded px-inset text-sm, hover background; ROW_SELECTED when `selected`.
fn row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let t = cx.tokens();
    let hover = t.sidebar_row_hover;
    let id: ElementId = id.into();
    let r = div()
        .id(id)
        .group("row")
        .relative()
        .flex()
        .h_8()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .cursor_pointer()
        .items_center()
        .gap_2p5()
        .rounded_control()
        .px(row_inset())
        .t_sm()
        .border_1()
        .border_color(transparent_black());
    if selected {
        // Hex plate: the chosen row is a small raised plate with a hairline and a lit top edge; it fades in once
        let edge = t.plate_edge;
        r.bg(t.sidebar_row_active)
            .border_color(t.border)
            .shadow(vec![BoxShadow { color: edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true }])
            .text_color(t.sidebar_foreground)
    } else {
        r.text_color(a(t.sidebar_foreground, 0.86)).hover(move |s| s.bg(hover))
    }
}

/// ICON: size-4, --sidebar-icon-color
fn row_icon(name: &str, _cx: &App) -> Icon {
    // no own colour: the icon takes its row's text colour (user, 2026-12-08)
    lucide(name).size_4().flex_shrink_0()
}

fn count(n: usize, cx: &App) -> Div {
    div().ml_auto().flex_shrink_0().mono().t_px(12., 16.).text_color(cx.tokens().faint).child(n.to_string())
}

/// The clickable area around a task's checkbox: the full height of the row and a little to its sides, without
/// moving the checkbox.
fn tick_area(id: String) -> Stateful<Div> {
    div().id(SharedString::from(id)).flex().h_full().flex_shrink_0().items_center().mx(px(-5.)).px(px(5.)).cursor_pointer()
}

/// Disclosure chevron of a tree row; `key` is the row's `tree_open` key (it turns when just toggled).
fn chevron(open: bool, key: &str, cx: &App) -> Div {
    let t = cx.tokens();
    div()
        .flex()
        .flex_shrink_0()
        .size_4()
        .items_center()
        .justify_center()
        .rounded_sm()
        .text_color(t.sidebar_muted_foreground)
        .child(turning_chevron(lucide("chevron-down").size_3(), &format!("tree:{key}"), open))
}

impl Workspace {
    fn nav_row(&self, id: &'static str, icon: &str, label: &str, sel: Selection, n: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.tokens();
        let selected = self.selection == sel;
        row(id, selected, cx)
            .when(!selected, |r| r.text_color(a(t.sidebar_foreground, 0.86)))
            .child(row_icon(icon, cx))
            .child(div().flex_1().truncate().child(label.to_string()))
            .when(n > 0, |r| r.child(count(n, cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.select(sel.clone(), cx)))
    }

    /// The sidebar's width as shown: the saved one, within what the docked layout allows in this window.
    pub fn sidebar_w(&self) -> f32 {
        let min = (MIN_SIDEBAR * self.rem_px).ceil();
        let max = if self.narrow { f32::MAX } else { (self.viewport.0 * 0.6).max(min) };
        self.ui.sidebar_width.clamp(min, max)
    }

    /// Sidebar.tsx Resizer: a grip over the edge of the docked sidebar. Dragging changes the width, a double click
    /// resets it. While dragging, a layer over the window keeps the resize cursor and takes the mouse.
    pub fn sidebar_resizer(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        const GRIP: f32 = 8.;
        let t = cx.tokens().clone();
        let dragging = self.sidebar_drag.is_some();
        let line = a(t.foreground, if dragging { 0.35 } else { 0.22 });
        // occlude: the right half lies over the title bar's drag area (see window_controls)
        let grip = div()
            .id("sidebar-resizer")
            .group("sidebar-resizer")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(self.sidebar_w() - GRIP / 2.))
            .w(px(GRIP))
            .occlude()
            .cursor_col_resize()
            .child(div().absolute().top_0().bottom_0().left(px(GRIP / 2. - 1.)).w(px(1.)).when(dragging, |d| d.bg(line)).group_hover("sidebar-resizer", move |s| s.bg(line)))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count == 2 {
                    this.update_ui(|u| u.sidebar_width = DEFAULT_SIDEBAR, cx);
                } else {
                    this.sidebar_drag = Some(this.sidebar_w() - f32::from(ev.position.x));
                    cx.notify();
                }
            }));
        let mut out = vec![grip.into_any_element()];
        if dragging {
            out.push(
                div()
                    .id("sidebar-resizing")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_col_resize()
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                        // released where the window did not see it
                        if ev.pressed_button != Some(MouseButton::Left) {
                            return this.end_sidebar_drag(cx);
                        }
                        let Some(grab) = this.sidebar_drag else { return };
                        this.ui.sidebar_width = f32::from(ev.position.x) + grab;
                        this.ui.sidebar_width = this.sidebar_w().round();
                        cx.notify();
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.end_sidebar_drag(cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.end_sidebar_drag(cx)))
                    .into_any_element(),
            );
        }
        out
    }

    fn end_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        if self.sidebar_drag.take().is_some() {
            self.ui.save();
            cx.notify();
        }
    }

    pub fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        self.side_rows.begin("", self.viewport.1);
        let d = Derived::new(&self.data);
        let total = self.data.entries.iter().filter(|e| is_open_task(e) && d.is_active(e)).count();
        let unsorted = self.data.entries.iter().filter(|e| e.topic_id.is_none() && is_open_task(e)).count();
        let archived = self.data.entries.iter().filter(|e| e.archived || e.topic_id.as_ref().is_some_and(|t| d.archived_topics.contains(t))).count();
        let trash = self.data.trash.len();
        let logo = self.logo.clone();

        let roots: Vec<Topic> = self.data.child_topics(None).into_iter().cloned().collect();
        // dropping a topic on "Alle Einträge" moves it to the top level
        let all_row = self.nav_row("nav-all", "layers", tr!("Alle Einträge", "All entries"), Selection::All, total, cx);
        let all_row = all_row
            .drag_over::<crate::dnd::DraggedTopic>({
                let (bg, ring) = crate::dnd::sidebar_drop_colors(&t);
                move |s, _, _, _| s.bg(bg).border_color(ring)
            })
            .on_drop(cx.listener(|ws, d: &crate::dnd::DraggedTopic, _, cx| ws.move_topic(&d.id, None, cx)));
        let mut tree: Vec<AnyElement> = vec![all_row.into_any_element()];
        if self.inline == Some(crate::topics::Inline::NewTopic { parent: None }) {
            tree.push(self.inline_row(0, cx));
        }
        for topic in roots.iter() {
            let node = div().mt_1().children(self.topic_node(topic, 0, &d, cx));
            tree.push(node.into_any_element());
        }
        if roots.is_empty() && self.inline.is_none() {
            tree.push(
                div()
                    .px(rems(0.625))
                    .py_2()
                    .t_xs()
                    .text_color(t.sidebar_muted_foreground)
                    .child(tr!("Noch keine Themen. Lege eins mit + an oder lass beim Ausformulieren eins vorschlagen.", "No topics yet. Add one with +, or let the AI suggest one when it writes up a note."))
                    .into_any_element(),
            );
        }

        div()
            .relative()
            .flex()
            .flex_col()
            .h_full()
            .flex_shrink_0()
            .w(px(self.sidebar_w()))
            .border_r_1()
            .border_color(t.sidebar_border)
            .bg(t.sidebar)
            .text_color(t.sidebar_foreground)
            // Title row: logo + wordmark (go home).
            .child(
                div().flex().h(px(40.)).flex_shrink_0().items_center().px(rems(1.125)).child(
                    // Logo and wordmark are one unit (Logo.tsx + wordmark, gap-2): the mark and the capitals share a
                    // 16px line box and are centred on it, so the caps sit on the mark's optical middle
                    div()
                        .id("home")
                        .flex()
                        .h(px(28.))
                        .items_center()
                        .gap(px(9.))
                        .ml(px(-4.))
                        .px(px(4.))
                        .rounded_control()
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.8))
                        .on_click(cx.listener(|this, _, _, cx| this.select(Selection::All, cx)))
                        .child(img(logo).size(px(20.)).flex_shrink_0())
                        // Hex's wordmark: small, heavy, tracked capitals; the last letter's tracking is not added, so the
                        // unit ends at the "E"
                        .child(tracked("MINDPALACE", px(2.)).h(px(20.)).items_center().t_px(15.5, 20.).font_weight(FontWeight(650.)).text_color(t.foreground)),
                ),
            )
            // Search, new note, undo/redo.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_0p5()
                    .px_2()
                    .pb_2()
                    // optically the same air below the logo as above it (measured: 12px top, was 13px below)
                    .mt(px(-2.))
                    .child(
                        row("search", false, cx)
                            .gap_2()
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| this.focus_search(window, cx)))
                            .child(row_icon("search", cx))
                            // the label in the same ink as every other item (the field's own placeholder would be greyer)
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .child(gpui_kit::component::input::Input::new(&self.search_input).appearance(false).px_0().t_sm())
                                    .when(self.search.is_empty(), |d| d.child(div().absolute().left_0().top_0().bottom_0().flex().items_center().t_sm().child(tr!("Suchen", "Search")))),
                            )
                            .when(self.search.is_empty(), |d| d.child(div().flex().gap_0p5().child(kbd(tr!("Strg", "Ctrl"), &t)).child(kbd("F", &t))))
                            .when(!self.search.is_empty(), |d| {
                                d.child(
                                    button("search-clear", BtnVariant::GhostMuted, BtnSize::IconMicro, cx).child(lucide("x").size_3()).on_click(cx.listener(|this, _, window, cx| {
                                        this.clear_search(window, cx);
                                        cx.notify();
                                    })),
                                )
                            }),
                    )
                    .when(!self.search.is_empty(), |d| {
                        let on = self.search_archive;
                        d.child(
                            div()
                                .id("search-archive")
                                .flex()
                                .items_center()
                                .gap_2()
                                .px(row_inset())
                                .py_1()
                                .cursor_pointer()
                                .t_xs()
                                .text_color(t.sidebar_muted_foreground)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.search_archive = !this.search_archive;
                                    cx.notify();
                                }))
                                .child(checkbox(on, false, 0.875, cx))
                                .child(tr!("Auch im Archiv suchen", "Search the archive too")),
                        )
                    })
                    .child(
                        row("new-note", false, cx)
                            .on_click(cx.listener(|this, _, window, cx| this.open_new_note(window, cx)))
                            .child(row_icon("square-pen", cx))
                            .child(div().flex_1().truncate().child(tr!("Neue Notiz", "New note"))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_0p5()
                            .child(
                                row("undo", false, cx)
                                    .flex_1()
                                    .when(self.steps.next_undo().is_none(), |d| d.opacity(0.64))
                                    .tip(self.steps.next_undo().map(|l| trf!("Rückgängig: {l} (Strg+Z)", "Undo: {l} (Ctrl+Z)")).unwrap_or_else(|| tr!("Nichts rückgängig zu machen", "Nothing to undo").into()))
                                    .on_click(cx.listener(|this, _, _, cx| this.undo(cx)))
                                    .child(row_icon("undo-2", cx))
                                    .child(div().flex_1().truncate().child(tr!("Rückgängig", "Undo"))),
                            )
                            .child(
                                row("redo", false, cx)
                                    .w_8()
                                    .justify_center()
                                    .px_0()
                                    .when(self.steps.next_redo().is_none(), |d| d.opacity(0.64))
                                    .tip(self.steps.next_redo().map(|l| trf!("Wiederholen: {l} (Strg+Y)", "Redo: {l} (Ctrl+Y)")).unwrap_or_else(|| tr!("Nichts zu wiederholen", "Nothing to redo").into()))
                                    .on_click(cx.listener(|this, _, _, cx| this.redo(cx)))
                                    .child(row_icon("redo-2", cx)),
                            ),
                    ),
            )
            // Scrolling part: topics, then the fixed views.
            .child(self.side_rows.scroll(
                div()
                    .id("sidebar-scroll")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_2()
                    .pb_3()
                    .child(
                        div()
                            .flex()
                            .h_8()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2()
                            .mt_1()
                            .pl(rems(0.625))
                            .pr_1()
                            .child(div().flex_1().child(caps(tr!("Themen", "Topics"), &t)))
                            .child(
                                button("new-topic", BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                                    .tip(tr!("Neues Thema", "New topic"))
                                    .child(lucide("plus").size(btn_icon_size(BtnSize::IconXs)))
                                    .on_click(cx.listener(|this, _, window, cx| this.start_inline(crate::topics::Inline::NewTopic { parent: None }, window, cx))),
                            ),
                    )
                    .child(div().flex().flex_col().children(tree))
                    .child(
                        div()
                            .mt_3()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .border_t_1()
                            .border_color(a(t.sidebar_border, 0.7))
                            .pt_3()
                            .child(self.nav_row("nav-people", "circle-user-round", tr!("Bearbeiter", "Assignees"), Selection::People, 0, cx))
                            .child({
                                let r = self.nav_row("nav-unsorted", "inbox", tr!("Unsortiert", "Unsorted"), Selection::Unsorted, unsorted, cx);
                                self.drop_target(r, None, false, cx)
                            })
                            .child(self.nav_row("nav-archive", "archive", tr!("Archiv", "Archive"), Selection::Archive(None), archived, cx))
                            .child(self.nav_row("nav-trash", "trash", tr!("Papierkorb", "Trash"), Selection::Trash, trash, cx)),
                    ),
            ))
            .child(self.sidebar_footer(cx))
    }

    fn topic_node(&self, topic: &Topic, depth: usize, d: &Derived, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let children: Vec<Topic> = self.data.child_topics(Some(&topic.id)).into_iter().cloned().collect();
        // the same order as the main list (urgent first, then the chosen sort), so dragging here matches there
        let open_tasks: Vec<&Entry> = d.open_tasks.get(&topic.id).into_iter().flatten().map(|i| &self.data.entries[*i]).collect();
        let sorted = crate::entries::sort_tasks(open_tasks, &self.ui.task_sort);
        let tasks: Vec<&Entry> = sorted.iter().filter(|e| e.urgent).chain(sorted.iter().filter(|e| !e.urgent)).copied().collect();
        let has_kids = !children.is_empty() || !tasks.is_empty();
        let open = self.ui.tree_open.contains(&topic.id);
        let selected = self.selection == Selection::Topic(topic.id.clone());
        let agg = d.agg.get(&topic.id).copied().unwrap_or_default();
        let hue = topic_hue(Derived::root_of(&self.data, &topic.id));
        let icon = topic_icon_name(topic.icon.as_deref(), open && has_kids);

        if self.inline == Some(crate::topics::Inline::Rename { topic: topic.id.clone() }) {
            return vec![self.inline_row(depth, cx)];
        }
        let id = topic.id.clone();
        let toggle_id = topic.id.clone();
        let hover_key = format!("topic:{}", topic.id);
        let hovered = self.is_hovered(&hover_key);
        let mut r = row(SharedString::from(format!("topic-{}", topic.id)), selected, cx)
            .on_hover(self.hover_listener(hover_key, cx))
            .pl(row_inset() + px(depth as f32 * LEVEL))
            .on_click(cx.listener(move |this, _, _, cx| this.select(Selection::Topic(id.clone()), cx)));
        let ctx_id = topic.id.clone();
        r = r.on_mouse_down(MouseButton::Right, cx.listener(move |ws, ev: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            let items = ws.topic_menu_entries(&ctx_id);
            ws.open_ctx_menu(ev.position, items, Some(format!("topic:{ctx_id}")), cx);
        }));
        r = crate::dnd::drag_topic(r, &topic.id, &topic.name);
        r = self.drop_target(r, Some(topic.id.clone()), true, cx);
        // a dragged topic: a line above / below this row, or the row lit when it would go inside
        match crate::dnd::topic_hint(&topic.id, cx) {
            Some(crate::dnd::TopicZone::Into) => {
                let (bg, ring) = crate::dnd::sidebar_drop_colors(&t);
                r = r.bg(bg).border_color(ring);
            }
            Some(z) => r = r.child(crate::dnd::insert_line(z == crate::dnd::TopicZone::Before, row_inset() + px(depth as f32 * LEVEL), &t)),
            None => {}
        }
        if !selected {
            r = r.text_color(a(t.sidebar_foreground, 0.86));
        }
        // only the icon, no tile around it (user, 2026-12-08)
        let _ = hue;
        r = r.child(lucide(&icon).size_4().flex_shrink_0());
        r = r
            .child(div().min_w_0().flex_1().truncate().child(topic.name.clone()))
            .when(agg.urgent > 0, |r| r.child(priority_icon(4, 12., cx)))
            .when(agg.open > 0 && !hovered, |r| r.child(div().flex_shrink_0().mono().t_px(12., 16.).text_color(t.faint).child(agg.open.to_string())))
            .when(hovered, |r| r.child(slide_in(
                hover_slot()
                    .child(self.topic_menu(
                        SharedString::from(format!("tset-{}", topic.id)),
                        &topic.id,
                        button(SharedString::from(format!("tsetb-{}", topic.id)), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("ellipsis").size(btn_icon_size(BtnSize::IconXs))),
                        cx,
                    ))
                    .child(crate::select::menu_keyed(
                        SharedString::from(format!("tadd-{}", topic.id)),
                        Some(format!("topic:{}", topic.id)),
                        button(SharedString::from(format!("taddb-{}", topic.id)), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide("plus").size(btn_icon_size(BtnSize::IconXs))),
                        {
                            let (a1, a2) = (topic.id.clone(), topic.id.clone());
                            vec![
                                crate::select::MenuEntry::item_win("square-check", tr!("Aufgabe", "Task"), move |ws, w, cx| ws.start_inline(crate::topics::Inline::NewTask { topic: a1.clone() }, w, cx)),
                                crate::select::MenuEntry::item_win("folder-plus", tr!("Unterthema", "Subtopic"), move |ws, w, cx| ws.start_inline(crate::topics::Inline::NewTopic { parent: Some(a2.clone()) }, w, cx)),
                            ]
                        },
                        rems(11.),
                        cx,
                    )),
                SharedString::from(format!("tacts-{}", topic.id)),
                crate::ui::r(3.),
            )))
            .when(has_kids, |r| {
                r.child(
                    div()
                        .id(SharedString::from(format!("toggle-{}", topic.id)))
                        .child(chevron(open, &topic.id, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_tree(&toggle_id, cx);
                        })),
                )
            });

        let mut out = vec![r.into_any_element()];
        let adding_here = matches!(&self.inline, Some(crate::topics::Inline::NewTopic { parent: Some(p) }) | Some(crate::topics::Inline::NewTask { topic: p }) if *p == topic.id);
        if (open && has_kids) || adding_here {
            let mut kids: Vec<AnyElement> = vec![];
            if adding_here {
                kids.push(self.inline_row(depth + 1, cx));
            }
            for c in &children {
                kids.extend(self.topic_node(c, depth + 1, d, cx));
            }
            if !tasks.is_empty() {
                // only the rows near the visible part are built
                let rows: Vec<crate::lazy_rows::Row> = tasks
                    .iter()
                    .map(|e| {
                        let subs = if self.ui.tree_open.contains(&format!("e:{}", e.id)) { e.subtasks.len() } else { 0 };
                        crate::lazy_rows::Row { key: e.id.clone(), estimate: f32::from(crate::ui::r(1.75 * (1 + subs) as f32)), keep: crate::dnd::is_row_target("side", &e.id) }
                    })
                    .collect();
                kids.push(self.side_rows.column(&topic.id, &rows, |i| div().children(self.task_node(tasks[i], depth + 1, cx)).into_any_element()).into_any_element());
            }
            // the children fade in below their row when it was just unfolded
            out.push(reveal(div().children(kids), &format!("tree:{}", topic.id)));
        }
        out
    }

    fn task_node(&self, e: &Entry, depth: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let key = format!("e:{}", e.id);
        let open = self.ui.tree_open.contains(&key);
        let pad = |n: usize| row_inset() + px(n as f32 * LEVEL);
        let done = e.subtasks_done();
        let toggle_key = key.clone();
        let done_id = e.id.clone();
        let r = row(SharedString::from(format!("task-{}", e.id)), false, cx)
            .h_7()
            .t_sm()
            .text_color(a(t.sidebar_foreground, 0.86))
            .pl(pad(depth))
            .child(
                tick_area(format!("tcheck-{}", e.id))
                    .child(checkbox_anim(false, e.priority == 4, 0.875, &format!("done:{}", e.id), cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_done(&done_id, cx);
                    })),
            )
            .when(e.priority > 0, |r| r.child(priority_icon(e.priority, 12., cx)))
            .child(div().min_w_0().flex_1().truncate().child(e.title.clone()))
            .when(!e.subtasks.is_empty(), |r| {
                r.child(div().flex_shrink_0().mono().t_px(12., 16.).text_color(t.faint).child(format!("{done}/{}", e.subtasks.len())))
            })
            .child(
                div()
                    .id(SharedString::from(format!("ttoggle-{}", e.id)))
                    .when(e.subtasks.is_empty(), |d| d.invisible())
                    .child(chevron(open, &key, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_tree(&toggle_key, cx);
                    })),
            );
        let r = self.reorder_target(r, e, true, pad(depth), cx);
        let r = r.when(crate::dnd::dragged_entry_id(cx).as_deref() == Some(e.id.as_str()), |r| r.opacity(0.4));
        let r = crate::dnd::drag_entry(r, e);
        let mut out = vec![r.into_any_element()];
        if open {
            let mut subs: Vec<AnyElement> = vec![];
            let movable = e.subtasks.len() > 1;
            for s in &e.subtasks {
                // like in the list: a click anywhere on the row ticks, dragging it changes the order
                let (eid, sid) = (e.id.clone(), s.id.clone());
                let r = row(SharedString::from(format!("sub-{}", s.id)), false, cx)
                    .h_7()
                    .t_sm()
                    .text_color(a(t.sidebar_foreground, 0.86))
                    .pl(pad(depth + 1))
                    .child(checkbox_anim(s.done, false, 0.75, &format!("sub:{}", s.id), cx))
                    .child(div().min_w_0().flex_1().truncate().when(s.done, |d| d.line_through()).child(s.text.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_subtask(&eid, &sid, cx)));
                let r = if movable {
                    let place = SubtaskPlace::Sidebar;
                    let r = self.subtask_target(r, &e.id, &s.id, place, pad(depth + 1), cx);
                    crate::dnd::drag_subtask(r, DraggedSubtask { entry: e.id.clone(), id: s.id.clone(), text: s.text.clone(), place })
                } else {
                    r
                };
                subs.push(r.into_any_element());
            }
            out.push(reveal(div().children(subs), &format!("tree:{key}")));
        }
        out
    }

    fn sidebar_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.tokens().clone();
        let icon_btn = |id: &'static str, icon: &str, cx: &App| {
            let hover = t.sidebar_row_hover;
            div()
                .id(id)
                .flex()
                .size_8()
                .flex_shrink_0()
                .cursor_pointer()
                .items_center()
                .justify_center()
                .rounded_control()
                .hover(move |s| s.bg(hover))
                .child(lucide(icon).size_4().text_color(cx.tokens().sidebar_muted_foreground))
        };
        let hover = t.sidebar_row_hover;
        let chat_open = self.chat_open;
        div().flex().flex_col().flex_shrink_0().gap_1().px_2().pt_1().pb_2().child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .id("fragen")
                        .flex()
                        .h_8()
                        .min_w_0()
                        .flex_1()
                        .cursor_pointer()
                        .items_center()
                        .gap_2()
                        .rounded_control()
                        .px_2()
                        .t_sm()
                        .border_1()
                        .border_color(transparent_black())
                        .map(|d| {
                            if chat_open {
                                let edge = t.plate_edge;
                                d.bg(t.sidebar_row_active).text_color(t.sidebar_foreground).border_color(t.border).shadow(vec![BoxShadow { color: edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true }])
                            } else {
                                d.text_color(t.sidebar_muted_foreground).hover(move |s| s.bg(hover))
                            }
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            let next = crate::history::Location { sel: this.selection.clone(), chat: !this.chat_open };
                            this.remember_location(&next);
                            this.chat_open = next.chat;
                            this.clear_search(window, cx);
                            cx.notify();
                        }))
                        .child(lucide("messages-square").size_4().flex_shrink_0())
                        .child(div().truncate().child(tr!("Fragen", "Ask"))),
                )
                .child(icon_btn("save-state", if self.save_error.is_some() { "folder-x" } else { "folder-check" }, cx).on_click(cx.listener(|this, _, _, cx| this.open_data_folder(cx))))
                .child(crate::select::menu(
                    "backup-menu",
                    icon_btn("backup", "archive", cx),
                    vec![
                        crate::select::MenuEntry::item("download", tr!("Sicherung exportieren …", "Export backup …"), |ws, cx| ws.export_backup(cx)),
                        crate::select::MenuEntry::item("upload", tr!("Sicherung oder Gedankenbuch importieren …", "Import backup or Gedankenbuch …"), |ws, cx| ws.import_backup(cx)),
                        crate::select::MenuEntry::item("mail", tr!("Nachricht importieren (.msg, .eml) …", "Import message (.msg, .eml) …"), |ws, cx| ws.pick_import_file(cx)),
                        crate::select::MenuEntry::item("clipboard-paste", tr!("Aus der Zwischenablage importieren", "Import from the clipboard"), |ws, cx| ws.import_from_clipboard(cx)).detail(tr!("Strg+Umschalt+V", "Ctrl+Shift+V")),
                        crate::select::MenuEntry::Separator,
                        crate::select::MenuEntry::item("folder-open", tr!("Datenordner öffnen", "Open data folder"), |ws, cx| ws.open_data_folder(cx)),
                    ],
                    rems(21.),
                    cx,
                ))
                .child(icon_btn("settings", "settings", cx).on_click(cx.listener(|this, _, _, cx| {
                    this.settings_open = true;
                    cx.notify();
                }))),
        )
    }
}
