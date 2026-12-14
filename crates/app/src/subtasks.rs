//! Subtasks: the rows below a task (always shown, also while the task is folded), the same rows in the palette that
//! adds new ones, and their list in the editor. Everywhere they are renamed, deleted and put in another order by dragging.

use crate::dnd::{DraggedSubtask, SubtaskPlace};
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::{Entry, Subtask, uid};
use mindpalace_core::ops;

/// Width of the grip column left of a subtask's checkbox.
const GRIP: Pixels = px(17.);

fn toggle_label() -> &'static str {
    tr!("Unteraufgabe abgehakt", "Subtask checked off")
}

/// The subtask being renamed right in its row.
pub struct SubtaskEdit {
    pub entry: String,
    pub sub: String,
    pub place: SubtaskPlace,
    pub input: Entity<InputState>,
    _events: Subscription,
}

/// One subtask line of the entry editor.
pub struct SubtaskDraft {
    pub id: String,
    pub done: bool,
    pub input: Entity<InputState>,
    _events: Subscription,
}

/// The grip that shows a subtask can be dragged; it appears with the pointer on the row (`group`).
fn grip(id: String, group: SharedString, t: &crate::theme::Tokens) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .flex()
        .h_6()
        .w(GRIP)
        .flex_shrink_0()
        .items_center()
        .cursor_grab()
        .opacity(0.)
        .group_hover(group, |s| s.opacity(1.))
        .tip(tr!("Ziehen, um die Reihenfolge zu ändern", "Drag to change the order"))
        .child(lucide("grip-vertical").size_3p5().text_color(t.muted_foreground))
}

impl Workspace {
    /// A press anywhere takes the keyboard from the text field: in the palette it goes back to the field for new
    /// subtasks, elsewhere to the window.
    fn focus_after_subtask(&self, place: SubtaskPlace, window: &mut Window, cx: &mut Context<Self>) {
        if place == SubtaskPlace::Palette && self.palette.is_some() {
            self.palette_input.update(cx, |s, cx| s.focus(window, cx));
        } else {
            window.focus(&self.focus, cx);
        }
    }

    pub fn toggle_subtask(&mut self, entry_id: &str, sub_id: &str, cx: &mut Context<Self>) {
        note_toggle(&format!("sub:{sub_id}"));
        self.commit(toggle_label(), |d| ops::toggle_subtask(d, entry_id, sub_id), cx);
    }

    pub fn start_subtask_edit(&mut self, entry_id: &str, sub_id: &str, place: SubtaskPlace, window: &mut Window, cx: &mut Context<Self>) {
        // another one still being renamed keeps its text
        self.save_subtask_edit(cx);
        let Some(text) = self.data.entries.iter().find(|e| e.id == entry_id).and_then(|e| e.subtasks.iter().find(|s| s.id == sub_id)).map(|s| s.text.clone()) else { return };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Unteraufgabe", "Subtask")));
        input.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.focus(window, cx);
        });
        let events = cx.subscribe_in(&input, window, move |ws, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => {
                ws.save_subtask_edit(cx);
                ws.focus_after_subtask(place, window, cx);
            }
            InputEvent::Blur => ws.save_subtask_edit(cx),
            _ => {}
        });
        self.subtask_edit = Some(SubtaskEdit { entry: entry_id.into(), sub: sub_id.into(), place, input, _events: events });
        cx.notify();
    }

    /// Keeps the new text; an emptied field leaves the subtask as it was.
    pub fn save_subtask_edit(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.subtask_edit.take() else { return };
        let text = ed.input.read(cx).value().trim().to_string();
        let changed = self.data.entries.iter().any(|e| e.id == ed.entry && e.subtasks.iter().any(|s| s.id == ed.sub && s.text != text));
        if changed && !text.is_empty() {
            self.commit(trf!("Unteraufgabe „{text}“ bearbeitet", "Edited subtask “{text}”"), |d| ops::update_subtask(d, &ed.entry, &ed.sub, &text), cx);
        }
        cx.notify();
    }

    pub fn cancel_subtask_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ed) = self.subtask_edit.take() {
            self.focus_after_subtask(ed.place, window, cx);
            cx.notify();
        }
    }

    /// The subtasks of a task, below it in the list or in the palette. Click ticks, double-click (or the pencil)
    /// renames, dragging reorders. The grips hang out to the left of the checkboxes (by `GRIP`).
    pub fn subtask_list(&self, e: &Entry, place: SubtaskPlace, cx: &mut Context<Self>) -> Div {
        let t = cx.tokens().clone();
        let movable = e.subtasks.len() > 1;
        let rows: Vec<AnyElement> = e
            .subtasks
            .iter()
            .map(|s| {
                let (eid, sid) = (e.id.clone(), s.id.clone());
                let check = div()
                    .id(SharedString::from(format!("subcheck-{sid}")))
                    .flex()
                    .h_6()
                    .flex_shrink_0()
                    .items_center()
                    .cursor_pointer()
                    .child(checkbox_anim(s.done, false, 0.875, &format!("sub:{sid}"), cx))
                    .on_click({
                        let (eid, sid) = (eid.clone(), sid.clone());
                        cx.listener(move |ws, _, window, cx| {
                            cx.stop_propagation();
                            ws.toggle_subtask(&eid, &sid, cx);
                            ws.focus_after_subtask(place, window, cx);
                        })
                    });
                let row = div().id(SharedString::from(format!("sub-{sid}"))).flex().ml(-GRIP).min_h_6().items_start().t_px(13., 19.5).rounded(px(6.));
                let gap = || div().w(px(8.)).flex_shrink_0();
                if let Some(ed) = self.subtask_edit.as_ref().filter(|x| x.entry == eid && x.sub == sid && x.place == place) {
                    // clicks in the field must not reach the row (its double-click opens the editor)
                    return row
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(div().w(GRIP).flex_shrink_0())
                        .child(check)
                        .child(gap())
                        .child(div().flex().h_6().min_w_0().flex_1().items_center().ml(px(-4.)).px(px(3.)).rounded(px(5.)).border_1().border_color(t.ring).bg(t.card).child(Input::new(&ed.input).appearance(false).px_0().t_px(13., 19.5)))
                        .into_any_element();
                }
                let group = SharedString::from(format!("subrow-{sid}"));
                let act = |name: &str, icon: &str, cx: &App| {
                    button(SharedString::from(format!("{name}-{sid}")), BtnVariant::GhostMuted, BtnSize::IconXs, cx).child(lucide(icon).size(btn_icon_size(BtnSize::IconXs)))
                };
                let (e1, s1, e2, s2, e3, s3) = (eid.clone(), sid.clone(), eid.clone(), sid.clone(), eid.clone(), sid.clone());
                let row = row
                    .group(group.clone())
                    .child(if movable { grip(format!("subgrip-{sid}"), group.clone(), &t) } else { div().id("nogrip").w(GRIP).flex_shrink_0() })
                    .child(check)
                    .child(gap())
                    .child(
                        div()
                            .id(SharedString::from(format!("subtext-{sid}")))
                            .min_w_0()
                            .flex_1()
                            .py(px(3.))
                            .cursor_pointer()
                            .map(|d| if s.done { d.line_through().text_color(t.muted_foreground) } else { d.text_color(a(t.foreground, 0.85)) })
                            .child(s.text.clone())
                            .on_click(cx.listener(move |ws, ev: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                if ev.click_count() == 1 {
                                    ws.toggle_subtask(&e1, &s1, cx);
                                    ws.focus_after_subtask(place, window, cx);
                                } else if ev.click_count() == 2 {
                                    // the first click of the double-click ticked it: take that back without a trace
                                    if ws.undo_stack.last().is_some_and(|u| u.0 == toggle_label())
                                        && let Some((_, before)) = ws.undo_stack.pop()
                                    {
                                        ws.data = before;
                                        ws.schedule_save(cx);
                                    }
                                    ws.start_subtask_edit(&e1, &s1, place, window, cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .h_6()
                            .flex_shrink_0()
                            .items_center()
                            .gap_0p5()
                            .opacity(0.)
                            .group_hover(group, |s| s.opacity(1.))
                            .child(act("subedit", "pencil", cx).tip(tr!("Unteraufgabe bearbeiten", "Edit subtask")).on_click(cx.listener(move |ws, _, window, cx| {
                                cx.stop_propagation();
                                ws.start_subtask_edit(&e2, &s2, place, window, cx);
                            })))
                            .child(act("subdel", "x", cx).tip(tr!("Unteraufgabe löschen", "Delete subtask")).on_click(cx.listener(move |ws, _, window, cx| {
                                cx.stop_propagation();
                                ws.commit_toast(tr!("Unteraufgabe gelöscht", "Subtask deleted"), |d| ops::delete_subtask(d, &e3, &s3), cx);
                                ws.focus_after_subtask(place, window, cx);
                            }))),
                    );
                if !movable {
                    return row.into_any_element();
                }
                let row = self.subtask_target(row, &eid, &sid, place, GRIP, cx);
                crate::dnd::drag_subtask(row, DraggedSubtask { entry: eid, id: sid, text: s.text.clone(), place }).into_any_element()
            })
            .collect();
        div().flex().flex_col().children(rows)
    }

    /// A subtask was dropped before / after `anchor`: a change at once, in the editor it waits for "Speichern".
    pub fn drop_subtask(&mut self, d: &DraggedSubtask, anchor: &str, before: bool, window: &mut Window, cx: &mut Context<Self>) {
        if d.place != SubtaskPlace::Editor {
            self.commit(tr!("Reihenfolge der Unteraufgaben geändert", "Subtask order changed"), |data| ops::place_subtask(data, &d.entry, &d.id, anchor, before), cx);
            self.focus_after_subtask(d.place, window, cx);
        } else if let Some(ed) = self.edit.as_mut() {
            ops::place_by(&mut ed.subtasks, |s| s.id == d.id, |s| s.id == anchor, before);
            cx.notify();
        }
    }

    pub fn subtask_draft(&self, s: Subtask, window: &mut Window, cx: &mut Context<Self>) -> SubtaskDraft {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Unteraufgabe", "Subtask")));
        input.update(cx, |i, cx| i.set_value(s.text, window, cx));
        let id = s.id.clone();
        let events = cx.subscribe_in(&input, window, move |ws, input, ev: &InputEvent, window, cx| {
            // Enter goes on with a new line below; Ctrl+Enter saves the form
            if let InputEvent::PressEnter { secondary: false, .. } = ev
                && !input.read(cx).value().trim().is_empty()
            {
                ws.add_subtask_draft(Some(&id), window, cx);
            }
        });
        SubtaskDraft { id: s.id, done: s.done, input, _events: events }
    }

    /// A new, focused line in the editor: below the line `after`, else at the end.
    fn add_subtask_draft(&mut self, after: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.subtask_draft(Subtask { id: uid(), ..Default::default() }, window, cx);
        let Some(ed) = self.edit.as_mut() else { return };
        draft.input.update(cx, |i, cx| i.focus(window, cx));
        let at = after.and_then(|id| ed.subtasks.iter().position(|s| s.id == id)).map_or(ed.subtasks.len(), |i| i + 1);
        ed.subtasks.insert(at, draft);
        cx.notify();
    }

    /// The subtask list of the entry editor: grip, checkbox, text, delete, and a button for a new line.
    pub fn subtask_fields(&self, cx: &mut Context<Self>) -> Option<Div> {
        let ed = self.edit.as_ref()?;
        let t = cx.tokens().clone();
        let rows: Vec<AnyElement> = ed
            .subtasks
            .iter()
            .map(|s| {
                let (id, del) = (s.id.clone(), s.id.clone());
                let group = SharedString::from(format!("ed-subrow-{}", s.id));
                let grip = crate::dnd::drag_subtask(grip(format!("ed-subgrip-{}", s.id), group.clone(), &t), DraggedSubtask { entry: ed.id.clone(), id: s.id.clone(), text: s.input.read(cx).value().to_string(), place: SubtaskPlace::Editor });
                let row = div()
                    .id(SharedString::from(format!("ed-sub-{}", s.id)))
                    .flex()
                    .group(group.clone())
                    .h_8()
                    .ml(-GRIP)
                    .items_center()
                    .child(grip)
                    .child(div().id(SharedString::from(format!("ed-subcheck-{}", s.id))).flex_shrink_0().cursor_pointer().child(checkbox(s.done, false, 0.875, cx)).on_click(cx.listener(
                        move |ws, _, _, cx| {
                            if let Some(s) = ws.edit.as_mut().and_then(|ed| ed.subtasks.iter_mut().find(|s| s.id == id)) {
                                s.done = !s.done;
                                cx.notify();
                            }
                        },
                    )))
                    .child(div().ml_2().min_w_0().flex_1().child(Input::new(&s.input).appearance(false).px_0().t_sm()))
                    .child(
                        button(SharedString::from(format!("ed-subdel-{}", s.id)), BtnVariant::GhostMuted, BtnSize::IconXs, cx)
                            .opacity(0.)
                            .group_hover(group, |s| s.opacity(1.))
                            .child(lucide("x").size(btn_icon_size(BtnSize::IconXs)))
                            .tip(tr!("Unteraufgabe löschen", "Delete subtask"))
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                if let Some(ed) = ws.edit.as_mut() {
                                    ed.subtasks.retain(|s| s.id != del);
                                    cx.notify();
                                }
                            })),
                    );
                self.subtask_target(row, &ed.id, &s.id, SubtaskPlace::Editor, GRIP, cx).into_any_element()
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .child(div().pb_1().child(caps(tr!("Unteraufgaben", "Subtasks"), &t)))
                .children(rows)
                .child(
                    div().flex().child(
                        button("ed-sub-add", BtnVariant::GhostMuted, BtnSize::Xs, cx)
                            .child(lucide("plus").size_3p5())
                            .child(tr!("Unteraufgabe hinzufügen", "Add subtask"))
                            .on_click(cx.listener(|ws, _, window, cx| ws.add_subtask_draft(None, window, cx))),
                    ),
                ),
        )
    }
}
