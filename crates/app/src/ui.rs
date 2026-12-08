//! Small building blocks that mirror the Tailwind/DevBench classes of the Electron app.
//! Spacing and font sizes are in rem like Tailwind; the window's rem size is 17px as in the Electron app.

use crate::theme::{ActiveTokens as _, Tokens};
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// Tailwind font sizes with their line heights (`text-xs` = .75rem/1rem, ...).
pub trait Tw: Styled + Sized {
    fn t_xs(self) -> Self {
        self.text_size(rems(0.75)).line_height(rems(1.))
    }
    fn t_sm(self) -> Self {
        self.text_size(rems(0.875)).line_height(rems(1.25))
    }
    fn t_base(self) -> Self {
        self.text_size(rems(1.)).line_height(rems(1.5))
    }
    fn t_lg(self) -> Self {
        self.text_size(rems(1.125)).line_height(rems(1.75))
    }
    fn t_xl(self) -> Self {
        self.text_size(rems(1.25)).line_height(rems(1.75))
    }
    /// Arbitrary px size, line height in px.
    fn t_px(self, size: f32, line: f32) -> Self {
        self.text_size(px(size)).line_height(px(line))
    }
    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }
    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }
    /// `rounded-(--control-radius)` = .5rem
    fn rounded_control(self) -> Self {
        self.rounded(rems(0.5))
    }
    /// `shadow-xs/5`
    fn shadow_xs5(self) -> Self {
        self.shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.05), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false }])
    }
}

impl<T: Styled + Sized> Tw for T {}

/// Any Lucide icon by its kebab-case name ("folder-open"); size and color via Styled.
pub fn lucide(name: &str) -> Icon {
    Icon::empty().path(SharedString::from(format!("icons/{name}.svg")))
}

/// rem in px (the window's rem size is fixed at 17px), for arithmetic with px values.
pub fn r(x: f32) -> Pixels {
    px(x * crate::REM)
}

/// ProviderIcon.tsx: Claude's mark (orange), OpenAI's mark (text colour), the local model's brand icon (text colour)
/// or DevBench's server icon.
pub fn provider_icon(settings: &mindpalace_core::settings::Settings) -> Icon {
    provider_icon_for(settings.active_provider(), settings)
}

pub fn provider_icon_for(provider: &str, settings: &mindpalace_core::settings::Settings) -> Icon {
    match provider {
        "codex" => Icon::empty().path("brand/openai.svg"),
        "local" => {
            let key = mindpalace_core::model_icons::pick_icon_key(
                crate::assets::model_icon_keys(),
                settings.local_model(),
                None,
                None,
                Some(settings.local_base_url()),
            );
            match key {
                Some(k) => Icon::empty().path(SharedString::from(format!("model-icons/{k}.svg"))),
                None => lucide("server"),
            }
        }
        _ => Icon::empty().path("brand/claude.svg").text_color(rgb(0xd97757)),
    }
}

/// `color/alpha` as in Tailwind (`text-sidebar-foreground/90`).
pub fn a(c: Hsla, alpha: f32) -> Hsla {
    Hsla { a: c.a * alpha, ..c }
}

/// `fg` composited over an opaque `bg`. GPUI paints box shadows under the whole box, so translucent card
/// backgrounds (CSS `bg-card/40`) are flattened onto the page color first.
pub fn over(fg: Hsla, bg: Hsla) -> Hsla {
    let (f, b) = (Rgba::from(fg), Rgba::from(bg));
    let k = f.a;
    Rgba { r: f.r * k + b.r * (1. - k), g: f.g * k + b.g * (1. - k), b: f.b * k + b.b * (1. - k), a: 1. }.into()
}

/// The topic hue palette (TopicIcon.tsx).
const TOPIC_HUES: [f32; 10] = [250., 160., 30., 300., 195., 345., 95., 275., 60., 215.];

/// Hue of a top-level topic, the same hash as the Electron app (`h * 31 + charCode`, u32).
pub fn topic_hue(root_id: &str) -> f32 {
    let mut h: u32 = 0;
    for ch in root_id.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(ch as u32);
    }
    TOPIC_HUES[(h % TOPIC_HUES.len() as u32) as usize]
}

fn okl(l: f32, c: f32, h: f32) -> Hsla {
    crate::theme::oklch(l * 100., c, h).into()
}

/// Topic tile colours (border, background, icon): monochrome – the hue is kept in the signature for later.
pub fn tile_tint(_hue: f32, t: &Tokens) -> (Hsla, Hsla, Hsla) {
    (t.border, t.muted, t.muted_foreground)
}

/// Topic icon colour: monochrome.
pub fn icon_tint(_hue: f32, t: &Tokens) -> Hsla {
    t.muted_foreground
}

/// Text with CSS letter-spacing (`tracking-tight` = -0.025em): GPUI has no letter spacing, so each character is its
/// own run with a negative gap. Only for short, non-wrapping texts (wordmark, page titles).
pub fn tracked(text: &str, spacing: Pixels) -> Div {
    div().flex().flex_shrink_0().children(text.chars().enumerate().map(|(i, c)| div().when(i > 0, |d| d.ml(spacing)).child(c.to_string())))
}

/// Lucide name of a topic icon (`Topic.icon`, with the old keys of the fixed set).
pub fn topic_icon_name(key: Option<&str>, open: bool) -> String {
    match key.unwrap_or("folder") {
        "folder" | "" => if open { "folder-open" } else { "folder" }.into(),
        "cart" => "shopping-cart".into(),
        "home" => "house".into(),
        "graduation" => "graduation-cap".into(),
        "book" => "book-open".into(),
        "file" => "file-text".into(),
        "flask" => "flask-conical".into(),
        k => k.into(),
    }
}

/// PriorityIcon.tsx: Linear-style bars, red square for Dringend. `size` in px (default 14).
pub fn priority_icon(p: u8, size: f32, cx: &App) -> AnyElement {
    let t = cx.tokens();
    let s = size / 14.;
    let rect = |x: f32, y: f32, w: f32, h: f32, r: f32, c: Hsla| div().absolute().left(px(x * s)).top(px(y * s)).w(px(w * s)).h(px(h * s)).rounded(px(r * s)).bg(c);
    let base = div().relative().flex_shrink_0().size(px(size));
    match p {
        4 => base
            .child(rect(0.5, 0.5, 13., 13., 3., t.destructive))
            .child(rect(6.1, 3., 1.8, 5., 0.9, gpui_kit::white()))
            .child(rect(6.1, 9.4, 1.8, 1.8, 0.9, gpui_kit::white()))
            .into_any_element(),
        0 => base.children([1.5, 6., 10.5].map(|x| rect(x, 6.25, 2., 1.5, 0.75, a(t.muted_foreground, 0.6)))).into_any_element(),
        _ => base
            .children((0..3).map(|i| {
                let h = 4. + i as f32 * 3.5;
                rect(1.5 + i as f32 * 4.5, 12.5 - h, 2.5, h, 0.75, a(t.foreground, if i < p as usize { 0.75 } else { 0.75 * 0.25 }))
            }))
            .into_any_element(),
    }
}

/// The "Dringend" priority mark in grey (stats while nothing is urgent).
pub fn priority_mark_grey(size: f32, t: &Tokens) -> Div {
    let s = size / 14.;
    let rect = |x: f32, y: f32, w: f32, h: f32, r: f32, c: Hsla| div().absolute().left(px(x * s)).top(px(y * s)).w(px(w * s)).h(px(h * s)).rounded(px(r * s)).bg(c);
    div()
        .relative()
        .flex_shrink_0()
        .size(px(size))
        .child(rect(0.5, 0.5, 13., 13., 3., t.muted_foreground))
        .child(rect(6.1, 3., 1.8, 5., 0.9, t.background))
        .child(rect(6.1, 9.4, 1.8, 1.8, 0.9, t.background))
}

/// DevBench checkbox (db/checkbox.tsx). `size` in rem: 1 (md), .875 (sm), .75 (xs).
pub fn checkbox(checked: bool, urgent: bool, size: f32, cx: &App) -> Div {
    let t = cx.tokens();
    let b = div().flex().flex_shrink_0().items_center().justify_center().size(rems(size)).rounded(rems(0.25)).border_1();
    if checked {
        b.border_color(t.primary).bg(t.primary).child(lucide("check").size(rems(size * 0.75)).text_color(t.primary_foreground))
    } else {
        b.border_color(if urgent { a(t.destructive, 0.7) } else { t.input })
            .bg(if t.dark { a(t.input, 0.32) } else { t.background })
            .shadow_xs5()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum BtnVariant {
    GhostMuted,
    Ghost,
    Outline,
    Primary,
    Secondary,
}

#[derive(Clone, Copy, PartialEq)]
pub enum BtnSize {
    /// size-6, svg 3.5
    IconXs,
    /// size-5, svg 3
    IconMicro,
    /// size-7
    IconSm,
    /// size-8
    Icon,
    /// h-7 px-2.5-1px text-sm, svg 4
    Sm,
    /// h-6 px-2-1px text-xs, svg 3.5
    Xs,
    /// h-8
    Default,
    /// h-5 rounded-sm px-1.5-1px text-[11px], svg 3
    Micro,
}

/// DevBench Button (db/button.tsx) for the variants/sizes the app uses. Children are added by the caller.
pub fn button(id: impl Into<ElementId>, variant: BtnVariant, size: BtnSize, cx: &App) -> Stateful<Div> {
    let t = cx.tokens();
    let mut b = div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap_2()
        .cursor_pointer()
        .rounded_control()
        .border_1()
        .medium()
        .t_sm();
    b = match size {
        BtnSize::IconXs => b.size_6(),
        BtnSize::IconMicro => b.size_5().rounded(rems(0.25)),
        BtnSize::IconSm => b.size_7(),
        BtnSize::Icon => b.size_8(),
        BtnSize::Sm => b.h_7().gap_1p5().px(r(0.625) - px(1.)),
        BtnSize::Xs => b.h_6().gap_1p5().px(r(0.5) - px(1.)).t_xs(),
        BtnSize::Default => b.h_8().px(r(0.75) - px(1.)),
        BtnSize::Micro => b.h_5().gap_1p5().rounded(rems(0.25)).px(r(0.375) - px(1.)).t_px(11., 11.),
    };
    let (hover_bg, hover_fg) = (t.accent, t.foreground);
    match variant {
        BtnVariant::GhostMuted => b.border_color(transparent_black()).text_color(t.muted_foreground).hover(move |s| s.bg(hover_bg).text_color(hover_fg)),
        BtnVariant::Ghost => b.border_color(transparent_black()).text_color(t.foreground).hover(move |s| s.bg(hover_bg)),
        BtnVariant::Outline => {
            let hover = if t.dark { a(t.input, 0.64) } else { a(t.accent, 0.5) };
            b.border_color(t.input)
                .bg(if t.dark { a(t.input, 0.32) } else { t.popover })
                .text_color(t.foreground)
                .shadow_xs5()
                .hover(move |s| s.bg(hover))
        }
        BtnVariant::Secondary => {
            let hover = a(t.secondary, 0.9);
            b.border_color(transparent_black()).bg(t.secondary).text_color(t.secondary_foreground).hover(move |s| s.bg(hover))
        }
        BtnVariant::Primary => {
            let hover = a(t.primary, 0.9);
            b.border_color(t.primary).bg(t.primary).text_color(t.primary_foreground).hover(move |s| s.bg(hover))
        }
    }
}

/// Icon size for a button size (the `[&_svg]:size-*` rules).
pub fn btn_icon_size(size: BtnSize) -> Rems {
    match size {
        BtnSize::IconXs | BtnSize::Xs => rems(0.875),
        BtnSize::IconMicro | BtnSize::Micro => rems(0.75),
        _ => rems(1.),
    }
}

/// Row actions that only exist while their row is hovered and then push the meta aside (Electron slides them in with
/// a max-width transition). Hover is tracked by the workspace (`Workspace::hovered`), not by hover styles: GPUI
/// panics when a hover style changes `display` between prepaint and paint.
pub fn hover_slot() -> Div {
    div().flex().flex_shrink_0().items_center().gap_0p5()
}

/// Slides hover actions in: width grows from 0 and they fade in over 200ms (Electron: max-width/opacity
/// transition, ease-out). The animation plays each time the slot appears.
pub fn slide_in(slot: Div, id: impl Into<ElementId>, max: Pixels) -> impl IntoElement {
    slot.overflow_hidden().with_animation(id, Animation::new(std::time::Duration::from_millis(200)).with_easing(ease_out_quint()), move |el, delta| {
        el.max_w(max * delta).opacity(delta)
    })
}

/// Fades and scales a dialog in (AppModal: opacity + scale .985 → 1, 150ms).
pub fn pop_in<E: IntoElement + Styled + 'static>(el: E, id: impl Into<ElementId>) -> impl IntoElement {
    el.with_animation(id, Animation::new(std::time::Duration::from_millis(150)).with_easing(ease_out_quint()), |el, delta| el.opacity(delta))
}

/// The brand mark (Logo.tsx): three stacked cards, each cut out behind the one in front. currentColor = fill.
pub fn logo_svg(dark: bool) -> String {
    let c = if dark { "#fff" } else { "#18181b" };
    let r = |x: f32, y: f32, w: f32, h: f32, rx: f32| format!(r#"x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}""#);
    let g = 0.9;
    let grow = |x: f32, y: f32, w: f32, h: f32, rx: f32| r(x - g, y - g, w + 2. * g, h + 2. * g, rx + g);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="22" height="22" viewBox="5 4.5 22 22">
<defs><mask id="m" maskUnits="userSpaceOnUse"><rect x="0" y="0" width="32" height="32" fill="#fff"/><rect {fg} fill="#000"/></mask>
<mask id="b" maskUnits="userSpaceOnUse"><rect x="0" y="0" width="32" height="32" fill="#fff"/><rect {mg} fill="#000"/></mask></defs>
<rect {back} fill="{c}" fill-opacity=".38" mask="url(#b)"/><rect {mid} fill="{c}" fill-opacity=".65" mask="url(#m)"/><rect {front} fill="{c}"/></svg>"##,
        fg = grow(6., 14.5, 20., 11.5, 2.8),
        mg = grow(7.75, 9.5, 16.5, 12., 2.4),
        back = r(9.5, 5., 13., 12., 2.2),
        mid = r(7.75, 9.5, 16.5, 12., 2.4),
        front = r(6., 14.5, 20., 11.5, 2.8),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hue_matches_js_hash() {
        // JS: for (ch of "ifjtsdkb8co4") h = (h*31 + code) >>> 0
        let mut h: u64 = 0;
        for c in "ifjtsdkb8co4".chars() {
            h = (h * 31 + c as u64) % (1 << 32);
        }
        assert_eq!(topic_hue("ifjtsdkb8co4"), TOPIC_HUES[(h % 10) as usize]);
    }
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Paints one dot of a dot-matrix field (after Hex's Dot scope, `rune_hud.wgsl`): a faint floor for unlit dots,
/// lit dots grow, brighten and get a soft halo twice their radius. `power` 0..1.
fn paint_dot(window: &mut Window, center: Point<Pixels>, pitch: f32, power: f32, halo: bool, fg: Hsla, floor: f32) {
    let scale = window.scale_factor();
    let p = power.clamp(0., 1.);
    let alpha = floor + (0.96 - floor) * p.powf(0.85);
    // whole device pixels, so every dot of a row has the same shape
    let diameter = |d: f32| ((d * scale).round().max(1.)) / scale;
    let circle = |d: f32, alpha: f32| {
        let r = d / 2.;
        let b = Bounds::new(point(center.x - px(r), center.y - px(r)), size(px(d), px(d)));
        gpui_kit::fill(b, a(fg, alpha)).corner_radii(px(r))
    };
    let d = diameter((0.4 + 0.16 * p.powf(0.6)) * pitch);
    if halo && p > 0.05 {
        window.paint_quad(circle(diameter(d * 2.), 0.1 * p * p));
    }
    window.paint_quad(circle(d, alpha));
}

/// Progress as a dot-matrix strip (Hex's Dot scope look, monochrome): `rows` rows of dots at `pitch` px. When it
/// appears or the value changes (`key`), the lit dots fill in from the left and a light sweep runs across them once;
/// otherwise it is static, so an idle window never redraws.
pub fn dot_bar(key: impl Into<ElementId>, frac: f32, rows: u32, pitch: f32, halo: bool, t: &Tokens) -> impl IntoElement {
    let fg = t.foreground;
    let floor = if t.dark { 0.12 } else { 0.1 };
    let frac = frac.clamp(0., 1.);
    let phase = std::rc::Rc::new(std::cell::Cell::new(1f32));
    let ph = phase.clone();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let scale = window.scale_factor();
            let snap = |v: f32| (v * scale).round() / scale;
            // the pitch in whole device pixels (no beat pattern at fractional scale factors)
            let pitch = ((pitch * scale).round().max(2.)) / scale;
            let cols = (f32::from(bounds.size.width) / pitch).floor().max(1.) as i32;
            // centre the grid in the bounds
            // origin on a whole device pixel; the pitch is whole device pixels too, so every dot lands alike
            let x0 = snap(f32::from(bounds.origin.x) + (f32::from(bounds.size.width) - cols as f32 * pitch) / 2. + pitch / 2.);
            let y0 = snap(f32::from(bounds.origin.y) + pitch / 2.);
            let phase = ph.get();
            let reveal = 1. - (1. - phase).powi(3); // ease-out
            let lit = frac * cols as f32 * reveal;
            // the sweep: a soft band of extra light that runs over the lit part once
            let head = phase * 1.25 * lit - 0.1 * lit;
            for c in 0..cols {
                let x = c as f32 + 0.5;
                let base = sstep(-0.9, 0.9, lit - x);
                let sweep = if phase < 1. && lit > 0. { (-((x - head) / 3.).powi(2)).exp() * (1. - phase) * 0.6 } else { 0. };
                let power = (base * (0.82 + sweep)).min(1.);
                for r in 0..rows {
                    let center = point(px(x0 + c as f32 * pitch), px(y0 + r as f32 * pitch));
                    paint_dot(window, center, pitch, power, halo, fg, floor);
                }
            }
        },
    )
    .w_full()
    .h(px(pitch * rows as f32))
    .with_animation(key, Animation::new(std::time::Duration::from_millis(900)), move |el, delta| {
        phase.set(delta);
        el
    })
}
