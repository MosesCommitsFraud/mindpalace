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
    width: Rems,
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
        // SelectPopup matches the trigger width; items min-h-8, 16px text and icons (base-ui select item)
        dropdown_surface(&t).w(width).children(options.iter().enumerate().map(|(i, o)| {
            let ws = ws.clone();
            let on_pick = on_pick.clone();
            let value = o.value.clone();
            let selected = o.value == current;
            div()
                .id(("opt", i))
                .flex()
                .min_h_8()
                .cursor_pointer()
                .items_center()
                .gap_2()
                .rounded_sm()
                .px_2()
                .py_1()
                .t_px(16., 22.)
                .when(selected, |d| d.bg(sel_bg))
                .hover(move |s| s.bg(hover))
                .when_some(o.icon.clone(), |d, f| d.child(f().size_4().flex_shrink_0()))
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

/// One row of a DevBench menu (db/menu.tsx MenuItem / MenuSeparator).
pub enum MenuEntry {
    Item { icon: Option<&'static str>, label: String, detail: Option<String>, destructive: bool, checked: bool, action: Option<Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>> },
    Separator,
    Label(String),
}

impl MenuEntry {
    pub fn item(icon: &'static str, label: impl Into<String>, action: impl Fn(&mut Workspace, &mut Context<Workspace>) + 'static) -> Self {
        MenuEntry::Item { icon: Some(icon), label: label.into(), detail: None, destructive: false, checked: false, action: Some(Rc::new(move |ws, _, cx| action(ws, cx))) }
    }
    /// An item whose action needs the window (focusing a field).
    pub fn item_win(icon: &'static str, label: impl Into<String>, action: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static) -> Self {
        MenuEntry::Item { icon: Some(icon), label: label.into(), detail: None, destructive: false, checked: false, action: Some(Rc::new(action)) }
    }
    /// A text-only row.
    pub fn no_icon(mut self) -> Self {
        if let MenuEntry::Item { icon, .. } = &mut self {
            *icon = None;
        }
        self
    }
    /// Shows a check mark at the end of the row.
    pub fn checked(mut self, on: bool) -> Self {
        if let MenuEntry::Item { checked, .. } = &mut self {
            *checked = on;
        }
        self
    }
    pub fn detail(mut self, d: impl Into<String>) -> Self {
        if let MenuEntry::Item { detail, .. } = &mut self {
            *detail = Some(d.into());
        }
        self
    }
    pub fn destructive(mut self) -> Self {
        if let MenuEntry::Item { destructive, .. } = &mut self {
            *destructive = true;
        }
        self
    }
}

/// A menu popup opened by `trigger` (rows min-h-7 px-2 text-sm, icons 4 muted, destructive in red).
pub fn menu(id: impl Into<ElementId>, trigger: impl IntoElement, entries: Vec<MenuEntry>, min_w: Rems, cx: &mut Context<Workspace>) -> Popover {
    menu_keyed(id, None, trigger, entries, min_w, cx)
}

/// Like `menu`; while open, `Workspace::menu_open` holds `key`, so hover-only actions stay on screen
/// (Electron: `has-data-popup-open`).
pub fn menu_keyed(id: impl Into<ElementId>, key: Option<String>, trigger: impl IntoElement, entries: Vec<MenuEntry>, min_w: Rems, cx: &mut Context<Workspace>) -> Popover {
    let ws = cx.entity().downgrade();
    let ws_open = ws.clone();
    let entries = Rc::new(entries);
    let tokens = cx.tokens().clone();
    Popover::new(id)
        .on_open_change(move |open, _, cx| {
            let key = key.clone();
            let open = *open;
            ws_open
                .update(cx, |ws, cx| {
                    ws.menu_open = if open { key } else { None };
                    cx.notify();
                })
                .ok();
        })
        .trigger(Trigger::new(trigger)).p_0().border_0().bg(transparent_black()).shadow(vec![]).content(move |_state, _window, cx| {
        let t = tokens.clone();
        let hover = t.accent;
        dropdown_surface(&t).id("menu-scroll").min_w(min_w).max_h(rems(28.)).overflow_y_scroll().children(entries.iter().enumerate().map(|(i, e)| match e {
            MenuEntry::Separator => div().mx_2().my_1().h_px().bg(t.border).into_any_element(),
            MenuEntry::Label(l) => div().px_2().py_1p5().t_xs().medium().text_color(t.muted_foreground).child(l.clone()).into_any_element(),
            MenuEntry::Item { icon, label, detail, destructive, checked, action } => {
                let fg = if *destructive { t.destructive_foreground } else { t.foreground };
                let icon_fg = if *destructive { t.destructive_foreground } else { a(t.muted_foreground, 0.8) };
                let ws = ws.clone();
                let action = action.clone();
                div()
                    .id(("menu-item", i))
                    .flex()
                    .min_h_7()
                    .cursor_pointer()
                    .items_center()
                    .gap_2()
                    .rounded_sm()
                    .px_2()
                    .py_1()
                    .t_sm()
                    .text_color(fg)
                    .hover(move |s| s.bg(hover))
                    .when_some(*icon, |d, i| d.child(lucide(i).size_4().flex_shrink_0().text_color(icon_fg)))
                    .child(div().min_w_0().flex_1().child(label.clone()))
                    .when_some(detail.clone(), |d, x| d.child(div().ml_auto().pl_3().t_xs().text_color(t.muted_foreground).child(x)))
                    .when(*checked, |d| d.child(lucide("check").size_4().ml_auto().flex_shrink_0()))
                    .on_click(cx.listener(move |state, _, window, cx| {
                        state.dismiss(window, cx);
                        if let Some(action) = action.clone() {
                            ws.update(cx, |ws, cx| action(ws, window, cx)).ok();
                        }
                    }))
                    .into_any_element()
            }
        }))
    })
}
