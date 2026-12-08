//! Undo / redo (store.ts commit/undoLast/redoLast), back / forward (view.ts), toasts (App.tsx Toast) and search.

use crate::state::Selection;
use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use mindpalace_core::model::{Entry, MindpalaceData};
use std::time::Duration;

const MAX_UNDO: usize = 40;

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Plain,
    Undo,
    Redo,
}

pub struct Toast {
    pub id: u64,
    pub text: String,
    pub kind: ToastKind,
    /// Playing its exit (fades and drops away) before it is removed.
    pub leaving: bool,
}

/// How long a toast stays, and how long its exit plays.
const TOAST_MS: u64 = 6000;
const TOAST_EXIT_MS: u64 = 220;

/// A place back / forward can return to.
#[derive(Clone, PartialEq)]
pub struct Location {
    pub sel: Selection,
    pub chat: bool,
}

/// derive.ts matchesSearch: every word occurs in title, body, original, assignee, bullets or subtasks.
pub fn matches_search(e: &Entry, q: &str) -> bool {
    let hay = [e.title.as_str(), e.body.as_str(), e.original.as_str(), e.assignee.as_deref().unwrap_or("")]
        .into_iter()
        .chain(e.bullets.iter().map(String::as_str))
        .chain(e.subtasks.iter().map(|s| s.text.as_str()))
        .collect::<Vec<_>>()
        .join("\n")
        .to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}

impl Workspace {
    pub fn push_undo(&mut self, label: String, prev: MindpalaceData) {
        self.undo_stack.push((label, prev));
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        let Some((label, snapshot)) = self.undo_stack.pop() else { return };
        let current = std::mem::replace(&mut self.data, snapshot);
        self.redo_stack.push((label.clone(), current));
        self.show_toast(format!("Rückgängig: {label}"), ToastKind::Redo, cx);
        self.schedule_save(cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        let Some((label, snapshot)) = self.redo_stack.pop() else { return };
        let current = std::mem::replace(&mut self.data, snapshot);
        self.undo_stack.push((label.clone(), current));
        self.show_toast(format!("Wiederholt: {label}"), ToastKind::Undo, cx);
        self.schedule_save(cx);
    }

    pub fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let id = self.toast_seq;
        self.toast = Some(Toast { id, text: text.into(), kind, leaving: false });
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(TOAST_MS)).await;
            this.update(cx, |this, cx| this.dismiss_toast(id, cx)).ok();
        })
        .detach();
    }

    /// Lets toast `id` play its exit, then removes it.
    pub fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(t) = self.toast.as_mut().filter(|t| t.id == id && !t.leaving) else { return };
        t.leaving = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::ui::anim_ms(TOAST_EXIT_MS)).await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|t| t.id == id) {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn location(&self) -> Location {
        Location { sel: self.selection.clone(), chat: self.chat_open }
    }

    /// Records the place we are leaving (view.ts setView): called before every change of place.
    pub fn remember_location(&mut self, next: &Location) {
        let before = self.location();
        let same = before.chat == next.chat && (before.chat || before.sel == next.sel);
        if !same {
            self.back.push(before);
            if self.back.len() > 100 {
                self.back.remove(0);
            }
            self.forward.clear();
        }
    }

    fn go(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let target = if back { self.back.pop() } else { self.forward.pop() };
        let Some(target) = target else { return };
        let here = self.location();
        if back { self.forward.push(here) } else { self.back.push(here) }
        self.selection = target.sel;
        self.chat_open = target.chat;
        self.sidebar_open = false;
        self.assignee_filter = None;
        self.clear_search(window, cx);
        cx.notify();
    }

    pub fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(true, window, cx)
    }

    pub fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(false, window, cx)
    }

    pub fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.is_empty() {
            self.search.clear();
            self.search_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input.update(cx, |s, cx| s.focus(window, cx));
    }

    /// view.ts openNewNote: go to a view that has the composer and focus it.
    pub fn open_new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has_composer = matches!(self.selection, Selection::All | Selection::Topic(_) | Selection::Unsorted);
        if self.chat_open || !has_composer {
            let next = Location { sel: if has_composer { self.selection.clone() } else { Selection::All }, chat: false };
            self.remember_location(&next);
            self.selection = next.sel;
            self.chat_open = false;
        }
        self.sidebar_open = false;
        self.clear_search(window, cx);
        self.composer.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    /// True while one of our text fields has the keyboard (Ctrl+Z then belongs to the field).
    pub fn text_focused(&self, window: &Window, cx: &App) -> bool {
        self.composer.read(cx).focus_handle(cx).is_focused(window)
            || self.chat_composer.read(cx).focus_handle(cx).is_focused(window)
            || self.search_input.read(cx).focus_handle(cx).is_focused(window)
            || self.inline_input.read(cx).focus_handle(cx).is_focused(window)
            || self.palette_input.read(cx).focus_handle(cx).is_focused(window)
            || self.person_edit.as_ref().is_some_and(|p| {
                p.code_input.read(cx).focus_handle(cx).is_focused(window) || p.name_input.read(cx).focus_handle(cx).is_focused(window) || p.alias_input.read(cx).focus_handle(cx).is_focused(window)
            })
            || self.edit.as_ref().is_some_and(|e| {
                e.title.read(cx).focus_handle(cx).is_focused(window) || e.body.read(cx).focus_handle(cx).is_focused(window) || e.bullets.read(cx).focus_handle(cx).is_focused(window)
            })
    }

    /// The toast in the bottom-right corner (App.tsx Toast).
    /// The toast: a dark Hex HUD plate in both themes, the message, mono key hints for undo/redo and a dot bar along
    /// the bottom whose cells go out while it stays. Glides up in and drops away out.
    pub fn render_toast(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let t = cx.tokens().clone();
        let kind = toast.kind;
        let id = toast.id;
        // the HUD's own ink: always dark, like Hex's plates
        let (plate, ink, dim, edge) = (hsla(0., 0., 0.055, 1.), hsla(60. / 360., 0.09, 0.94, 1.), hsla(220. / 360., 0.04, 0.6, 1.), hsla(0., 0., 1., 0.12));
        let action = |id: &'static str, icon: &'static str, label: &'static str, keys: &'static str, _cx: &mut Context<Self>| {
            let hover = hsla(0., 0., 1., 0.08);
            div()
                .id(id)
                .flex()
                .h(px(26.))
                .items_center()
                .gap_1p5()
                .px_2()
                .rounded(px(6.))
                .border_1()
                .border_color(edge)
                .cursor_pointer()
                .text_color(ink)
                .t_sm()
                .hover(move |s| s.bg(hover))
                .child(lucide(icon).size_3p5())
                .child(label)
                .child(div().mono().t_px(10.5, 14.).text_color(dim).child(keys))
        };
        let el = div()
            .absolute()
            .right_4()
            .bottom_4()
            .overflow_hidden()
            // the time left as a dot bar (Dot scope): cells go out from the right, the last lit one fades and glows
            .child(
                div().absolute().left(px(14.)).right(px(14.)).bottom(px(3.)).h(px(3.)).with_animation(
                    ("toast-life", id as usize),
                    Animation::new(crate::ui::anim_ms(TOAST_MS)),
                    |el, d| {
                        const N: usize = 32;
                        let left = (1. - d) * N as f32;
                        el.flex().items_center().justify_between().children((0..N).map(move |i| {
                            let lit = (left - i as f32).clamp(0., 1.);
                            let edge = lit > 0. && lit < 1. || (i + 1) as f32 > left && i as f32 <= left;
                            let dot = div().size(px(2.)).rounded_full().bg(hsla(0., 0., 1., 0.12 + 0.6 * lit));
                            if edge && lit > 0. {
                                dot.shadow(vec![BoxShadow { color: hsla(0., 0., 1., 0.55 * lit), offset: point(px(0.), px(0.)), blur_radius: px(5.), spread_radius: px(0.), inset: false }])
                            } else {
                                dot
                            }
                        }))
                    },
                ),
            )
            .flex()
            .max_w(rems(40.))
            .items_center()
            .gap_3()
            .rounded(px(12.))
            .border_1()
            .border_color(edge)
            .bg(plate)
            .pl(px(14.))
            .pr(px(8.))
            .py(px(8.))
            .shadow(vec![
                BoxShadow { color: hsla(0., 0., 1., 0.08), offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
                BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.7 } else { 0.28 }), offset: point(px(0.), px(18.)), blur_radius: px(40.), spread_radius: px(-10.), inset: false },
            ])
            .child(div().min_w_0().flex_1().truncate().t_sm().text_color(ink).child(toast.text.clone()))
            .when(kind == ToastKind::Undo, |d| {
                d.child(action("toast-undo", "undo-2", "Rückgängig", "Strg Z", cx).on_click(cx.listener(|this, _, _, cx| {
                    this.toast = None;
                    this.undo(cx);
                    this.toast = None;
                })))
            })
            .when(kind == ToastKind::Redo, |d| {
                d.child(action("toast-redo", "redo-2", "Wiederholen", "Strg Y", cx).on_click(cx.listener(|this, _, _, cx| {
                    this.redo(cx);
                    this.toast = None;
                })))
            })
            .child(
                div()
                    .id("toast-close")
                    .flex()
                    .size(px(24.))
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_color(dim)
                    .hover(move |s| s.bg(hsla(0., 0., 1., 0.08)).text_color(ink))
                    .child(lucide("x").size_3p5())
                    .on_click(cx.listener(move |this, _, _, cx| this.dismiss_toast(id, cx))),
            );
        let el = if toast.leaving {
            el.with_animation(("toast-out", id as usize), Animation::new(crate::ui::anim_ms(TOAST_EXIT_MS)).with_easing(ease_in_out), |el, d| {
                el.opacity(1. - d).bottom(px(16. - 14. * d))
            })
            .into_any_element()
        } else {
            el.with_animation(("toast", id as usize), Animation::new(crate::ui::anim_ms(360)).with_easing(ease_out_quint()), |el, d| {
                el.opacity(d).bottom(px(16. - 26. * (1. - d)))
            })
            .into_any_element()
        };
        Some(el)
    }
}
