//! Selects, menus and the segmented control in the Hex / Linear look: a raised popover (10px radius, hairline,
//! soft shadow, pop-in), compact rows with a check mark on the chosen one. Positioning and click-outside come from
//! gpui-kit's Popover.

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
    /// Records the trigger's laid-out width under this key (see `trigger_width`).
    measure: Option<SharedString>,
}

impl Trigger {
    pub fn new(el: impl IntoElement) -> Self {
        Self { el: el.into_any_element(), open: false, measure: None }
    }
    fn measured(mut self, key: SharedString) -> Self {
        self.measure = Some(key);
        self
    }
}

thread_local! {
    /// Last laid-out width of each measured trigger, so a popup can be at least as wide as its trigger.
    static TRIGGER_W: std::cell::RefCell<std::collections::HashMap<SharedString, Pixels>> = Default::default();
}

/// The width the trigger registered under `key` had in the last frame.
fn trigger_width(key: &SharedString) -> Option<Pixels> {
    TRIGGER_W.with(|m| m.borrow().get(key).copied())
}

thread_local! {
    /// Room (below, above) the trigger had in the window in the last frame, so a menu can open upward.
    static TRIGGER_ROOM: std::cell::RefCell<std::collections::HashMap<SharedString, (Pixels, Pixels)>> = Default::default();
}

/// Whether a menu of about `rows` rows should open above its trigger (no room below, more room above),
/// like Radix's collision flip in Electron.
fn opens_up(key: &SharedString, rows: usize) -> bool {
    let need = px(rows as f32 * 30. + 16.);
    TRIGGER_ROOM.with(|m| m.borrow().get(key).copied()).is_some_and(|(below, above)| below < need && above > below)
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
        let Some(key) = self.measure else { return self.el };
        div()
            .relative()
            .flex()
            .child(self.el)
            .child(
                canvas(
                    move |bounds, window, _| {
                        TRIGGER_W.with(|m| m.borrow_mut().insert(key.clone(), bounds.size.width));
                        let below = window.viewport_size().height - bounds.bottom();
                        TRIGGER_ROOM.with(|m| m.borrow_mut().insert(key.clone(), (below, bounds.top())));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }
}

/// The popover surface used by selects, menus, pickers and the date picker.
pub fn dropdown_surface(t: &crate::theme::Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w(rems(10.))
        .p_1()
        .rounded(px(10.))
        .border_1()
        .border_color(modal_border(&t))
        .bg(t.popover)
        .text_color(t.foreground)
        .shadow(vec![
            BoxShadow { color: t.plate_edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
            BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.6 } else { 0.1 }), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(-8.), inset: false },
            BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.3 } else { 0.04 }), offset: point(px(0.), px(2.)), blur_radius: px(4.), spread_radius: px(0.), inset: false },
        ])
}

/// Widest a select list grows before its options are cut.
const SELECT_MAX_W: Rems = Rems(24.);

/// Tallest a menu or select list gets: 28rem, or what the window has room for (the popup is then clamped into the
/// window, so it stays whole and clickable in small windows and scrolls instead).
fn popup_max_h(window: &Window) -> Pixels {
    let rem = window.rem_size();
    rems(28.).to_pixels(rem).min(window.viewport_size().height - px(16.)).max(rem * 6.)
}

/// A popover body that fades in (subtle, 120ms).
fn popped<E: IntoElement + Styled + 'static>(el: E, id: &'static str) -> impl IntoElement {
    el.with_animation(
        id,
        Animation::new(crate::ui::anim_ms(180)).with_easing(ease_out_quint()),
        |el, d| el.opacity(d).relative().top(px(-6. * (1. - d))),
    )
}

/// Segmented control (Linear / Hex): a muted track, the chosen option raised.
#[allow(dead_code)] // kept for pages that switch views
pub fn segmented(
    id: &'static str,
    options: &[(&'static str, &'static str)],
    current: &str,
    on_pick: impl Fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>) + 'static,
    cx: &mut Context<Workspace>,
) -> Div {
    let t = cx.tokens().clone();
    let on_pick = Rc::new(on_pick);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(8.))
        .bg(if t.dark { a(t.foreground, 0.06) } else { hsla(0., 0., 0.93, 1.) })
        .children(options.iter().enumerate().map(|(i, (value, label))| {
            let on = *value == current;
            let f = on_pick.clone();
            let v = value.to_string();
            let hover = t.foreground;
            div()
                .id((id, i))
                .flex()
                .h(px(26.))
                .items_center()
                .gap_1p5()
                .px_2p5()
                .rounded(px(6.))
                .cursor_pointer()
                .t_sm()
                .map(|d| {
                    if on {
                        d.bg(if t.dark { a(t.foreground, 0.1) } else { t.card })
                            .text_color(t.foreground)
                            .shadow(plate_shadow(&t))
                    } else {
                        d.text_color(t.muted_foreground).hover(move |s| s.text_color(hover))
                    }
                })
                // the chosen segment carries a lit dot that grows in
                .when(on, |d| {
                    d.child(lit_dot(true, 4., &t).with_animation(
                        SharedString::from(format!("segdot-{id}-{i}")),
                        Animation::new(crate::ui::anim_ms(260)).with_easing(ease_out_quint()),
                        |el, d| el.opacity(d).size(px(1. + 3. * d)),
                    ))
                })
                .child(label.to_string())
                .on_click(cx.listener(move |ws, _, window, cx| {
                    f(ws, &v, window, cx);
                    cx.notify();
                }))
        }))
}

/// Select trigger (Linear): compact field with the value and an up/down chevron; hairline, no shadow.
pub fn trigger_field(id: impl Into<ElementId>, icon: Option<gpui_kit::component::Icon>, label: String, width: Rems, cx: &App) -> Stateful<Div> {
    // db/select.tsx SelectTrigger size "sm": min-h-7, px-2.5 (minus the border), gap-2, rounded-lg, text-sm,
    // icons size-4 and a chevron-down 3.5 in foreground/70 pulled to the edge (-me-1)
    let t = cx.tokens();
    let hover = if t.dark { a(t.foreground, 0.07) } else { t.accent };
    div()
        .id(id)
        .flex()
        .h_7()
        .w(width)
        .min_w(rems(8.))
        .flex_shrink_0()
        .cursor_pointer()
        .items_center()
        .justify_between()
        .gap_2()
        .pl(r(0.625) - px(1.))
        .pr(r(0.625) - px(1.) - r(0.25))
        .rounded(rems(0.5))
        .border_1()
        .border_color(t.border)
        .bg(if t.dark { a(t.foreground, 0.035) } else { t.card })
        .shadow(plate_shadow(t))
        .t_sm()
        .text_color(t.foreground)
        .hover(move |s| s.bg(hover))
        .child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .when_some(icon, |d, i| d.child(i.size_4().flex_shrink_0()))
                .child(div().min_w_0().truncate().child(label)),
        )
        .child(lucide("chevron-down").size_3p5().flex_shrink_0().text_color(a(t.foreground, 0.7)))
}

/// A select: `trigger` opens a list of `options`; `on_pick` gets the chosen value. Like Electron's SelectPopup the
/// list sizes to its options, at least as wide as the trigger (`width` until it has been measured) and at most
/// `SELECT_MAX_W`; longer options are cut with an ellipsis.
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
    let key = SharedString::from(id.to_string());
    let ws = cx.entity().downgrade();
    let options = Rc::new(options);
    let current = current.to_string();
    let on_pick = Rc::new(on_pick);
    let tokens = cx.tokens().clone();
    Popover::new(id).trigger(Trigger::new(trigger).measured(key.clone())).p_0().border_0().bg(transparent_black()).shadow(vec![]).content(move |_state, window, cx| {
        let t = tokens.clone();
        let hover = t.accent;
        let min = trigger_width(&key).unwrap_or(width.to_pixels(window.rem_size()));
        let max = min.max(SELECT_MAX_W.to_pixels(window.rem_size()));
        popped(dropdown_surface(&t).id("select-scroll").min_w(min).max_w(max).max_h(popup_max_h(window)).overflow_y_scroll().children(options.iter().enumerate().map(|(i, o)| {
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
                .rounded(rems(0.25))
                .px_2()
                .py_1()
                .t_sm()
                .text_color(t.foreground)
                .when(selected, |d| d.medium().bg(a(t.foreground, 0.08)))
                .hover(move |s| s.bg(hover))
                .when_some(o.icon.clone(), |d, f| d.child(div().flex().flex_shrink_0().text_color(a(t.muted_foreground, 0.8)).child(f().size_4())))
                .child(div().min_w_0().flex_1().truncate().child(o.label.clone()))
                .when(selected, |d| d.child(lucide("check").size_3p5().flex_shrink_0()))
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
        })), "select-pop")
    })
}

/// One row of a DevBench menu (db/menu.tsx MenuItem / MenuSeparator).
pub enum MenuEntry {
    Item { icon: Option<&'static str>, label: String, detail: Option<String>, destructive: bool, checked: bool, action: Option<Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>> },
    Separator,
    Label(String),
    /// A row that opens its own list in place of the menu (Electron's submenus; keeps long menus short).
    Sub { icon: Option<&'static str>, label: String, detail: Option<String>, entries: Rc<Vec<MenuEntry>> },
}

impl MenuEntry {
    pub fn item(icon: &'static str, label: impl Into<String>, action: impl Fn(&mut Workspace, &mut Context<Workspace>) + 'static) -> Self {
        MenuEntry::Item { icon: Some(icon), label: label.into(), detail: None, destructive: false, checked: false, action: Some(Rc::new(move |ws, _, cx| action(ws, cx))) }
    }
    /// An item whose action needs the window (focusing a field).
    pub fn item_win(icon: &'static str, label: impl Into<String>, action: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static) -> Self {
        MenuEntry::Item { icon: Some(icon), label: label.into(), detail: None, destructive: false, checked: false, action: Some(Rc::new(action)) }
    }
    /// A submenu row: picking it shows `entries`, with a row back to the menu.
    pub fn sub(icon: &'static str, label: impl Into<String>, entries: Vec<MenuEntry>) -> Self {
        MenuEntry::Sub { icon: Some(icon), label: label.into(), detail: None, entries: Rc::new(entries) }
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
        if let MenuEntry::Item { detail, .. } | MenuEntry::Sub { detail, .. } = &mut self {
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

/// The menus' dot cursor: a small lit dot in the row's left gutter, visible while the row is hovered.
fn dot_cursor(group: SharedString, t: &crate::theme::Tokens) -> Div {
    div()
        .absolute()
        .left(px(3.))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .opacity(0.)
        .group_hover(group, |s| s.opacity(1.))
        .child(lit_dot(true, 3., t))
}

/// An open right-click menu: where, which rows, and an opened submenu.
pub struct CtxMenu {
    pub pos: Point<Pixels>,
    pub entries: Rc<Vec<MenuEntry>>,
    pub sub: Option<usize>,
}

impl Workspace {
    /// Opens a right-click menu at `pos` (Electron's context menus on rows, topics and folders).
    pub fn open_ctx_menu(&mut self, pos: Point<Pixels>, entries: Vec<MenuEntry>, key: Option<String>, cx: &mut Context<Self>) {
        self.menu_open = key.clone();
        self.ctx_menu = Some(CtxMenu { pos, entries: Rc::new(entries), sub: None });
        cx.notify();
    }

    pub fn close_ctx_menu(&mut self, cx: &mut Context<Self>) {
        if self.ctx_menu.take().is_some() {
            self.menu_open = None;
            cx.notify();
        }
    }

    /// The open right-click menu: a backdrop that closes it and the menu at the cursor, kept inside the window.
    pub fn render_ctx_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.ctx_menu.as_ref()?;
        let t = cx.tokens().clone();
        let hover = t.accent;
        let (list, back): (Rc<Vec<MenuEntry>>, Option<String>) = match m.sub.and_then(|i| m.entries.get(i)) {
            Some(MenuEntry::Sub { label, entries, .. }) => (entries.clone(), Some(label.clone())),
            _ => (m.entries.clone(), None),
        };
        let mut rows: Vec<AnyElement> = vec![];
        if let Some(label) = back {
            rows.push(
                div()
                    .id("ctx-back")
                    .flex()
                    .min_h(px(30.))
                    .cursor_pointer()
                    .items_center()
                    .gap_2()
                    .rounded_control()
                    .px_2()
                    .t_sm()
                    .text_color(t.muted_foreground)
                    .hover(move |s| s.bg(hover))
                    .child(lucide("chevron-left").size_4().flex_shrink_0())
                    .child(label)
                    .on_click(cx.listener(|ws, _, _, cx| {
                        if let Some(m) = ws.ctx_menu.as_mut() {
                            m.sub = None;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            rows.push(div().mx_1().my_1().h_px().bg(t.border).into_any_element());
        }
        for (i, e) in list.iter().enumerate() {
            rows.push(match e {
                MenuEntry::Separator => div().mx_1().my_1().h_px().bg(t.border).into_any_element(),
                MenuEntry::Label(l) => div().px_2().pt_2().pb_1().child(caps(l, &t)).into_any_element(),
                MenuEntry::Sub { icon, label, detail, .. } => div()
                    .id(("ctx-sub", i))
                    .flex()
                    .min_h(px(30.))
                    .cursor_pointer()
                    .items_center()
                    .gap_2()
                    .rounded_control()
                    .px_2()
                    .t_sm()
                    .hover(move |s| s.bg(hover))
                    .when_some(*icon, |d, ic| d.child(lucide(ic).size_4().flex_shrink_0()))
                    .child(div().min_w_0().flex_1().child(label.clone()))
                    .when_some(detail.clone(), |d, x| d.child(div().pl_3().mono().t_px(12., 16.).text_color(t.faint).child(x)))
                    .child(lucide("chevron-right").size_3p5().flex_shrink_0().text_color(t.muted_foreground))
                    .on_click(cx.listener(move |ws, _, _, cx| {
                        if let Some(m) = ws.ctx_menu.as_mut() {
                            m.sub = Some(i);
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                MenuEntry::Item { icon, label, detail, destructive, checked, action } => {
                    let fg = if *destructive { t.destructive_foreground } else { t.foreground };
                    let action = action.clone();
                    let grp = SharedString::from(format!("ctx-item-{i}"));
                    div()
                        .id(("ctx-item", i))
                        .group(grp.clone())
                        .relative()
                        .flex()
                        .min_h(px(30.))
                        .cursor_pointer()
                        .items_center()
                        .gap_2()
                        .rounded_control()
                        .pl(px(12.))
                        .pr_2()
                        .child(dot_cursor(grp, &t))
                        .t_sm()
                        .text_color(fg)
                        .hover(move |s| s.bg(hover))
                        .when_some(*icon, |d, ic| d.child(lucide(ic).size_4().flex_shrink_0()))
                        .child(div().min_w_0().flex_1().child(label.clone()))
                        .when_some(detail.clone(), |d, x| d.child(div().pl_3().mono().t_px(12., 16.).text_color(t.faint).child(x)))
                        .when(*checked, |d| d.child(lucide("check").size_3p5().flex_shrink_0()))
                        .on_click(cx.listener(move |ws, _, window, cx| {
                            ws.close_ctx_menu(cx);
                            if let Some(a) = action.clone() {
                                a(ws, window, cx);
                            }
                        }))
                        .into_any_element()
                }
            });
        }
        let pos = m.pos;
        let sub_key = m.sub.unwrap_or(usize::MAX);
        Some(
            div()
                .id("ctx-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|ws, _, _, cx| ws.close_ctx_menu(cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(|ws, _, _, cx| ws.close_ctx_menu(cx)))
                .child(
                    deferred(
                        anchored().position(pos).snap_to_window_with_margin(px(8.)).child(
                            dropdown_surface(&t)
                                .id("ctx-menu")
                                .min_w(rems(14.))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                                .children(rows)
                                .with_animation(
                                    ("ctx-pop", sub_key),
                                    Animation::new(crate::ui::anim_ms(160)).with_easing(ease_out_quint()),
                                    |el, d| el.opacity(d).relative().top(px(-6. * (1. - d))),
                                ),
                        ),
                    )
                    .with_priority(2),
                )
                .into_any_element(),
        )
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
    let id: ElementId = id.into();
    let room_key = SharedString::from(format!("menu:{id:?}"));
    let up = opens_up(&room_key, entries.len());
    let entries = Rc::new(entries);
    let tokens = cx.tokens().clone();
    Popover::new(id)
        .anchor(if up { Anchor::BottomLeft } else { Anchor::TopLeft })
        .on_open_change(move |open, _, cx| {
            let key = key.clone();
            let open = *open;
            ws_open
                .update(cx, |ws, cx| {
                    ws.menu_open = if open { key } else { None };
                    ws.menu_sub = None;
                    cx.notify();
                })
                .ok();
        })
        .trigger(Trigger::new(trigger).measured(room_key)).p_0().border_0().bg(transparent_black()).shadow(vec![]).content(move |_state, window, cx| {
        let t = tokens.clone();
        let hover = t.accent;
        // an opened submenu replaces the rows, with a row back on top
        let sub = ws.upgrade().and_then(|w| w.read(cx).menu_sub).and_then(|i| match entries.get(i) {
            Some(MenuEntry::Sub { label, entries, .. }) => Some((label.clone(), entries.clone())),
            _ => None,
        });
        let rows: Vec<AnyElement> = match &sub {
            Some((label, list)) => {
                let ws_back = ws.clone();
                let back = div()
                    .id("menu-back")
                    .flex()
                    .min_h(px(30.))
                    .cursor_pointer()
                    .items_center()
                    .gap_2()
                    .rounded_control()
                    .px_2()
                    .t_sm()
                    .text_color(t.muted_foreground)
                    .hover(move |s| s.bg(hover))
                    .child(lucide("chevron-left").size_4().flex_shrink_0())
                    .child(label.clone())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        ws_back.update(cx, |ws, cx| {
                            ws.menu_sub = None;
                            cx.notify();
                        })
                        .ok();
                        cx.notify();
                    }))
                    .into_any_element();
                std::iter::once(back).chain(std::iter::once(div().mx_1().my_1().h_px().bg(t.border).into_any_element())).chain(menu_rows(list, "menu-sub-item", &ws, &t, cx)).collect()
            }
            None => menu_rows(&entries, "menu-item", &ws, &t, cx),
        };
        dropdown_surface(&t).id("menu-scroll").min_w(min_w).max_h(popup_max_h(window)).overflow_y_scroll().with_animation(
            "menu-pop",
            Animation::new(crate::ui::anim_ms(180)).with_easing(ease_out_quint()),
            |el, d| el.opacity(d).relative().top(px(-6. * (1. - d))),
        ).children(rows)
    })
}

/// The rows of a menu or submenu.
fn menu_rows(entries: &[MenuEntry], id: &'static str, ws: &WeakEntity<Workspace>, t: &crate::theme::Tokens, cx: &mut Context<gpui_kit::component::popover::PopoverState>) -> Vec<AnyElement> {
    let hover = t.accent;
    entries.iter().enumerate().map(|(i, e)| match e {
            MenuEntry::Separator => div().mx_1().my_1().h_px().bg(t.border).into_any_element(),
            MenuEntry::Label(l) => div().px_2().pt_2().pb_1().child(caps(l, t)).into_any_element(),
            MenuEntry::Sub { icon, label, detail, .. } => {
                let ws = ws.clone();
                div()
                    .id((id, i))
                    .flex()
                    .min_h(px(30.))
                    .cursor_pointer()
                    .items_center()
                    .gap_2()
                    .rounded_control()
                    .px_2()
                    .py_1()
                    .t_sm()
                    .text_color(t.foreground)
                    .hover(move |s| s.bg(hover))
                    .when_some(*icon, |d, i| d.child(lucide(i).size_4().flex_shrink_0()))
                    .child(div().min_w_0().flex_1().child(label.clone()))
                    .when_some(detail.clone(), |d, x| d.child(div().ml_auto().pl_3().mono().t_px(12., 16.).text_color(t.faint).child(x)))
                    .child(lucide("chevron-right").size_3p5().flex_shrink_0().text_color(t.muted_foreground))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        ws.update(cx, |ws, cx| {
                            ws.menu_sub = Some(i);
                            cx.notify();
                        })
                        .ok();
                        cx.notify();
                    }))
                    .into_any_element()
            }
            MenuEntry::Item { icon, label, detail, destructive, checked, action } => {
                let fg = if *destructive { t.destructive_foreground } else { t.foreground };
                let icon_fg = fg;
                let ws = ws.clone();
                let action = action.clone();
                let grp = SharedString::from(format!("{id}-{i}"));
                div()
                    .id((id, i))
                    .group(grp.clone())
                    .relative()
                    .flex()
                    .min_h_7()
                    .cursor_pointer()
                    .items_center()
                    .gap_2()
                    .rounded(rems(0.25))
                    .pl(px(12.))
                    .pr_2()
                    .child(dot_cursor(grp, t))
                    .py_1()
                    .t_sm()
                    .text_color(fg)
                    .hover(move |s| s.bg(hover))
                    .when_some(*icon, |d, i| d.child(lucide(i).size_4().flex_shrink_0().text_color(icon_fg)))
                    .child(div().min_w_0().flex_1().child(label.clone()))
                    .when_some(detail.clone(), |d, x| d.child(div().ml_auto().pl_3().mono().t_px(12., 16.).text_color(t.faint).child(x)))
                    .when(*checked, |d| d.child(lucide("check").size_3p5().ml_auto().flex_shrink_0()))
                    .on_click(cx.listener(move |state, _, window, cx| {
                        state.dismiss(window, cx);
                        if let Some(action) = action.clone() {
                            ws.update(cx, |ws, cx| action(ws, window, cx)).ok();
                        }
                    }))
                    .into_any_element()
            }
        }).collect()
}
