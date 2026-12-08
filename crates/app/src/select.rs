//! SimpleSelect / DevBench select popup: trigger plus a list popup (db/select.tsx look: dropdown surface,
//! rounded-lg, p-1, rows h-7 px-2 text-sm rounded-sm, selected row foreground/8, hovered row accent).
//! Positioning and click-outside come from gpui-kit's Popover.

use crate::theme::ActiveTokens as _;
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Icon, Selectable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;

pub struct SelectOption {
    pub value: String,
    pub label: String,
    pub icon: Option<Rc<dyn Fn() -> Icon>>,
}

impl SelectOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into(), icon: None }
    }
    pub fn icon(mut self, f: impl Fn() -> Icon + 'static) -> Self {
        self.icon = Some(Rc::new(f));
        self
    }
}

/// Wraps any element so it can be a Popover trigger.
#[derive(IntoElement)]
pub struct Trigger {
    el: AnyElement,
    open: bool,
}

impl Trigger {
    pub fn new(el: impl IntoElement) -> Self {
        Self { el: el.into_any_element(), open: false }
    }
}

impl Selectable for Trigger {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }
    fn is_selected(&self) -> bool {
        self.open
    }
}

impl RenderOnce for Trigger {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.el
    }
}

/// The dropdown surface (dropdown-glass + shadow) used by selects and menus.
pub fn dropdown_surface(t: &crate::theme::Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w(rems(10.))
        .p_1()
        .rounded_lg()
        .border_1()
        .border_color(if t.dark { a(gpui_kit::white(), 0.1) } else { a(t.border, 0.8) })
        .bg(t.popover)
        .text_color(t.foreground)
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., if t.dark { 0.8 } else { 0.55 }),
            offset: point(px(0.), px(16.)),
            blur_radius: px(40.),
            spread_radius: px(-18.),
            inset: false,
        }])
}

/// A select: `trigger` opens a list of `options`; `on_pick` gets the chosen value.
pub fn select(
    id: impl Into<ElementId>,
    trigger: impl IntoElement,
    options: Vec<SelectOption>,
    current: &str,
    on_pick: impl Fn(&mut Workspace, &str, &mut Context<Workspace>) + 'static,
    cx: &mut Context<Workspace>,
) -> Popover {
    let id: ElementId = id.into();
    let ws = cx.entity().downgrade();
    let options = Rc::new(options);
    let current = current.to_string();
    let on_pick = Rc::new(on_pick);
    let tokens = cx.tokens().clone();
    Popover::new(id).trigger(Trigger::new(trigger)).p_0().border_0().bg(transparent_black()).shadow(vec![]).content(move |_state, _window, cx| {
        let t = tokens.clone();
        let hover = t.accent;
        let sel_bg = a(t.foreground, 0.08);
        dropdown_surface(&t).children(options.iter().enumerate().map(|(i, o)| {
            let ws = ws.clone();
            let on_pick = on_pick.clone();
            let value = o.value.clone();
            let selected = o.value == current;
            div()
                .id(("opt", i))
                .flex()
                .min_h_7()
                .cursor_pointer()
                .items_center()
                .gap_2()
                .rounded_sm()
                .px_2()
                .py_1()
                .t_sm()
                .when(selected, |d| d.bg(sel_bg))
                .hover(move |s| s.bg(hover))
                .when_some(o.icon.clone(), |d, f| d.child(f().size(px(14.)).flex_shrink_0()))
                .child(div().min_w_0().flex_1().child(o.label.clone()))
                .on_click(cx.listener(move |state, _, window, cx| {
                    state.dismiss(window, cx);
                    let value = value.clone();
                    let on_pick = on_pick.clone();
                    ws.update(cx, |ws, cx| {
                        on_pick(ws, &value, cx);
                        cx.notify();
                    })
                    .ok();
                }))
        }))
    })
}
