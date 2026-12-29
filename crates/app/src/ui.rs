//! Small building blocks that mirror the Tailwind/DevBench classes of the Electron app.
//! Spacing and font sizes are in rem like Tailwind; the window's rem size is 17px as in the Electron app.

use crate::theme::{ActiveTokens as _, Tokens};
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// The type scale (user, 2026-12-08: three clear steps, a bit larger and denser than Tailwind's):
/// meta (`t_xs`, 13px at the default 17px rem), body (`t_sm`, 15.5px), heading (`t_lg`, 20px). `t_base` sits between
/// body and heading for emphasised body text. Mono meta (numbers, labels) uses `META_MONO`.
pub trait Tw: Styled + Sized {
    /// meta: descriptions, timestamps, hints
    fn t_xs(self) -> Self {
        self.text_size(rems(0.765)).line_height(rems(1.06))
    }
    /// body: rows, menus, controls
    fn t_sm(self) -> Self {
        self.text_size(rems(0.91)).line_height(rems(1.3))
    }
    fn t_base(self) -> Self {
        self.text_size(rems(1.)).line_height(rems(1.42))
    }
    /// heading: page and dialog titles
    fn t_lg(self) -> Self {
        self.text_size(rems(1.18)).line_height(rems(1.6))
    }
    #[allow(dead_code)]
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
    /// Hex's mono for numbers, labels, paths and key hints.
    fn mono(self) -> Self {
        self.font_family(MONO)
    }
    /// Text beside an icon in a small chip. Funnel Sans centres ascent+descent (1.0 / 0.25 em) in the line box, so
    /// capitals sit ~0.04 em and lowercase ~0.12 em below the box centre; next to a centred Lucide icon that reads as
    /// "text too low" (measured on screen: ~1.2px at 12–13px). Lift it by 1px so ink centres coincide.
    fn cap_lift(self) -> Self {
        self.relative().top(px(-1.))
    }
    /// Control radius (Hex/OpenCode `radius.md`): buttons, inputs, selects, menu rows.
    fn rounded_control(self) -> Self {
        self.rounded(px(6.))
    }
    /// `shadow-xs/5`
    fn shadow_xs5(self) -> Self {
        self.shadow(vec![BoxShadow { color: hsla(0., 0., 0., 0.05), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false }])
    }
}

impl<T: Styled + Sized> Tw for T {}

/// The mono face: Geist Mono, bundled (assets/fonts, OFL) and registered at startup.
pub const MONO: &str = "Geist Mono";

/// A Hex section label: small mono capitals, tracked, in the faint text colour ("THEMEN", "FORTSCHRITT").
pub fn caps(text: &str, t: &Tokens) -> Div {
    tracked(&text.to_uppercase(), px(0.9)).mono().t_px(11.5, 15.).font_weight(FontWeight::MEDIUM).text_color(t.faint)
}

/// A lit dot (Hex's dot matrix, one cell): a small foreground dot with a soft halo. `on` = lit, otherwise a dim cell.
pub fn lit_dot(on: bool, size: f32, t: &Tokens) -> Div {
    if !crate::dotscope::enabled() {
        // plain: a check when on, a faint dash when off
        let s = (size * 2.).max(12.);
        return div().flex().flex_shrink_0().child(if on { lucide("check").size(px(s)).text_color(t.foreground) } else { lucide("minus").size(px(s)).text_color(t.faint) });
    }
    let d = div().flex_shrink_0().size(px(size)).rounded_full();
    if on {
        d.bg(t.foreground).shadow(vec![BoxShadow { color: a(t.foreground, if t.dark { 0.55 } else { 0.28 }), offset: point(px(0.), px(0.)), blur_radius: px(size * 1.6), spread_radius: px(0.), inset: false }])
    } else {
        d.bg(a(t.foreground, if t.dark { 0.16 } else { 0.14 }))
    }
}

/// Hex's small loader: three dots that light up one after another, a phosphor tail fading behind.
pub fn dot_loader(id: impl Into<ElementId>, size: f32, t: &Tokens) -> AnyElement {
    if !crate::dotscope::enabled() {
        return crate::dotscope::spinner((size * 4.4).max(12.), t).into_any_element();
    }
    let fg = t.foreground;
    let glow = a(t.foreground, if t.dark { 0.6 } else { 0.3 });
    div().flex().flex_shrink_0().items_center().gap(px(size * 0.7)).children((0..3).map(move |i| {
        div().size(px(size)).rounded_full().bg(fg).with_animation(
            ("dl", i as usize),
            Animation::new(crate::ui::anim_ms(1050)).repeat(),
            move |el, d| {
                // each dot peaks a third of the cycle after the one before
                let p = (d - i as f32 / 3.).rem_euclid(1.);
                let l = if p < 0.18 { p / 0.18 } else { (1. - (p - 0.18) / 0.82).powf(2.2) };
                let l = 0.18 + 0.82 * l;
                el.opacity(l).shadow(vec![BoxShadow { color: a(glow, l * l), offset: point(px(0.), px(0.)), blur_radius: px(size * 1.8), spread_radius: px(0.), inset: false }])
            },
        )
    })).id(id).into_any_element()
}

/// Any Lucide icon by its kebab-case name ("folder-open"); size and color via Styled.
pub fn lucide(name: &str) -> Icon {
    Icon::empty().path(SharedString::from(format!("icons/{name}.svg")))
}

/// rem in px (the window's rem size is fixed at 17px), for arithmetic with px values.
pub fn r(x: f32) -> Pixels {
    px(x * crate::REM)
}

/// Provider marks, always in their brand colour (user, 2026-12-08: coloured and the same everywhere): Claude's
/// orange, OpenAI's green for Codex, the local model's brand colour (LobeHub key) or a calm violet server.
pub fn provider_icon(settings: &mindpalace_core::settings::Settings) -> Icon {
    provider_icon_for(settings.active_provider(), settings)
}

/// Brand colour of a LobeHub model icon key.
pub fn model_brand_color(key: &str) -> Hsla {
    let hex = match key {
        k if k.starts_with("qwen") => 0x615ced,
        k if k.starts_with("deepseek") => 0x4d6bfe,
        k if k.starts_with("mistral") || k.starts_with("codestral") => 0xfa520f,
        k if k.starts_with("gemma") || k.starts_with("gemini") || k.starts_with("google") => 0x4285f4,
        k if k.starts_with("meta") || k.starts_with("llama") => 0x0668e1,
        k if k.starts_with("openai") || k.starts_with("gpt") => 0x10a37f,
        k if k.starts_with("claude") || k.starts_with("anthropic") => 0xd97757,
        k if k.starts_with("nvidia") || k.starts_with("nemotron") => 0x76b900,
        k if k.starts_with("microsoft") || k.starts_with("phi") => 0x00a4ef,
        k if k.starts_with("zhipu") || k.starts_with("chatglm") || k.starts_with("glm") => 0x3859ff,
        k if k.starts_with("minimax") => 0xf23f5d,
        k if k.starts_with("ibm") || k.starts_with("granite") => 0x0f62fe,
        _ => 0x7c6cf0,
    };
    rgb(hex).into()
}

/// The served local models and their detected icon keys (from the last server check), so every place that draws
/// the local model's mark finds the same icon as its name, also when no model is set ("automatisch").
static LOCAL_MODELS: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(Vec::new());

/// Called after each check of the local server.
pub fn set_local_models(caps: &[mindpalace_core::local_caps::LocalModelCaps]) {
    if let Ok(mut g) = LOCAL_MODELS.lock() {
        *g = caps.iter().map(|c| (c.id.clone(), c.icon_key.clone())).collect();
    }
}

/// The icon key of a local model: what the server check found for it (name, vLLM root, Hugging Face org), else
/// a guess from the name and the server's host. An empty `model` means the server's first model.
pub fn local_icon_key(model: &str, settings: &mindpalace_core::settings::Settings) -> Option<String> {
    let known = LOCAL_MODELS.lock().map(|g| g.clone()).unwrap_or_default();
    let model = if model.is_empty() { known.first().map(|m| m.0.clone()).unwrap_or_default() } else { model.to_string() };
    known
        .iter()
        .find(|m| m.0 == model)
        .and_then(|m| m.1.clone())
        .or_else(|| mindpalace_core::model_icons::pick_icon_key(crate::assets::model_icon_keys(), &model, None, None, Some(settings.local_base_url())))
}

/// The mark of a local model (its brand icon, else a violet server).
pub fn local_model_icon(model: &str, settings: &mindpalace_core::settings::Settings) -> Icon {
    match local_icon_key(model, settings) {
        Some(k) => Icon::empty().path(SharedString::from(format!("model-icons/{k}.svg"))).text_color(model_brand_color(&k)),
        None => lucide("server").text_color(model_brand_color("")),
    }
}

pub fn provider_icon_for(provider: &str, settings: &mindpalace_core::settings::Settings) -> Icon {
    match provider {
        "codex" => Icon::empty().path("brand/openai.svg").text_color(rgb(0x10a37f)),
        "local" => local_model_icon(settings.local_model(), settings),
        "gateway" => lucide("users").text_color(rgb(0x7c6cf0)),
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

/// A dot-column level meter (Hex): `max` columns of LED cells growing in height, the first `level` lit with the
/// halo, the rest faint cells. Fits a `size` px square. Used for priority and thinking effort. Static quads.
pub fn dot_level(level: usize, max: usize, size: f32, color: Hsla, t: &Tokens) -> Div {
    let max = max.max(1);
    if !crate::dotscope::enabled() {
        // plain: rising rounded bars, filled up to `level`
        let bw = (size * 0.18).round().max(2.);
        let gap = (size * 0.14).round().max(1.);
        let faint = a(t.foreground, if t.dark { 0.2 } else { 0.16 });
        return div().flex().flex_shrink_0().items_end().gap(px(gap)).h(px(size)).children((0..max).map(move |i| {
            let h = (size * (i + 1) as f32 / max as f32).max(bw);
            div().w(px(bw)).h(px(h)).rounded(px(bw / 2.)).bg(if i < level { color } else { faint })
        }));
    }
    let rows = 4usize;
    let gap = (size * 0.09).max(1.);
    let cell = ((size - (rows as f32 - 1.) * gap) / rows as f32).max(1.5);
    let w = max as f32 * cell + (max as f32 - 1.) * gap;
    let glow = a(color, if t.dark { 0.55 } else { 0.3 });
    let faint = a(t.foreground, if t.dark { 0.16 } else { 0.13 });
    div().flex().flex_shrink_0().items_end().gap(px(gap)).w(px(w)).h(px(size)).children((0..max).map(move |i| {
        // column i is (i+1)/max of the full height, at least one cell
        let h = (((i + 1) * rows) as f32 / max as f32).ceil().max(1.) as usize;
        let on = i < level;
        div().flex().flex_col().gap(px(gap)).children((0..h).map(move |_| {
            let d = div().size(px(cell)).rounded(px(cell * 0.3));
            if on {
                d.bg(color).shadow(vec![BoxShadow { color: glow, offset: point(px(0.), px(0.)), blur_radius: px(cell * 1.5), spread_radius: px(0.), inset: false }])
            } else {
                d.bg(faint)
            }
        }))
    }))
}

/// Priority as a dot-column meter: three columns; Dringend lights all three in red. `size` in px (default 14).
pub fn priority_icon(p: u8, size: f32, cx: &App) -> AnyElement {
    priority_glyph(p, size, cx.tokens())
}

/// Priority as a glyph: the dot meter, or with the dot style off Linear's bars (a red square for Dringend).
pub fn priority_label(p: u8) -> &'static str {
    match p {
        0 => tr!("Keine Priorität", "No priority"),
        1 => tr!("Niedrig", "Low"),
        2 => tr!("Mittel", "Medium"),
        3 => tr!("Hoch", "High"),
        _ => tr!("Dringend", "Urgent"),
    }
}

pub fn priority_glyph(p: u8, size: f32, t: &Tokens) -> AnyElement {
    if !crate::dotscope::enabled() {
        return priority_bars(p, size, t);
    }
    match p {
        4 => dot_level(3, 3, size, t.destructive, t).into_any_element(),
        p => dot_level(p as usize, 3, size, t.foreground, t).into_any_element(),
    }
}

/// PriorityIcon.tsx: Linear-style bars, red square for Dringend. `size` in px (default 14).
fn priority_bars(p: u8, size: f32, t: &Tokens) -> AnyElement {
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

/// Checkbox: a quiet hairline square that fills with the foreground when checked (Linear). `size` in rem.
pub fn checkbox(checked: bool, urgent: bool, size: f32, cx: &App) -> Div {
    let t = cx.tokens();
    let b = div().flex().flex_shrink_0().items_center().justify_center().size(rems(size)).rounded(px(4.)).border_1();
    if checked {
        b.border_color(t.primary).bg(t.primary).child(lucide("check").size(rems(size * 0.72)).text_color(t.primary_foreground))
    } else {
        b.border_color(if urgent { a(t.destructive, 0.75) } else { a(t.foreground, if t.dark { 0.28 } else { 0.24 }) })
            .bg(if t.dark { a(t.foreground, 0.03) } else { t.card })
    }
}

// ---------------------------------------------------------------- state transitions

thread_local! {
    /// Keys of things the user just opened, closed or ticked, with the time: their next renders animate the change.
    static TOGGLED: std::cell::RefCell<std::collections::HashMap<String, std::time::Instant>> = Default::default();
}

/// How long a toggle counts as fresh: longer than every transition below.
fn toggle_fresh() -> std::time::Duration {
    anim_ms(450)
}

/// A transition's duration. `MINDPALACE_DEBUG_SLOWMO=<factor>` stretches every animation, to check in screenshots
/// that it plays.
pub fn anim_ms(ms: u64) -> std::time::Duration {
    thread_local! {
        static SLOWMO: f64 = std::env::var("MINDPALACE_DEBUG_SLOWMO").ok().and_then(|v| v.parse().ok()).filter(|f: &f64| *f > 0.).unwrap_or(1.);
    }
    std::time::Duration::from_millis((ms as f64 * SLOWMO.with(|f| *f)) as u64)
}

/// Records that `key` (a folder, an entry, a checkbox, the sidebar) was toggled just now.
pub fn note_toggle(key: &str) {
    TOGGLED.with(|m| {
        let mut m = m.borrow_mut();
        m.retain(|_, at| at.elapsed() < toggle_fresh());
        m.insert(key.to_string(), std::time::Instant::now());
    });
}

/// True while `key`'s last toggle is fresh: elements that appear or change because of it animate, everything else
/// (first paint, view switches) shows up at once.
pub fn just_toggled(key: &str) -> bool {
    TOGGLED.with(|m| m.borrow().get(key).is_some_and(|at| at.elapsed() < toggle_fresh()))
}

/// Content that opens below a header (folder sections, entry bodies, subtasks, sidebar children): fades in and drops
/// 4px into place over 180ms when `key` was just toggled.
pub fn reveal<E: IntoElement + Styled + 'static>(el: E, key: &str) -> AnyElement {
    reveal_part(el, key, "")
}

/// `reveal` for one of several parts opened by the same toggle (`part` keeps their animation ids apart).
pub fn reveal_part<E: IntoElement + Styled + 'static>(el: E, key: &str, part: &str) -> AnyElement {
    if !just_toggled(key) {
        return el.into_any_element();
    }
    el.with_animation(SharedString::from(format!("reveal-{key}-{part}")), Animation::new(crate::ui::anim_ms(180)).with_easing(ease_out_quint()), |el, d| {
        el.opacity(d).relative().top(px(-4. * (1. - d)))
    })
    .into_any_element()
}

/// A disclosure chevron (chevron-down, turned -90° while closed) that turns over 160ms when `key` was just toggled.
pub fn turning_chevron(icon: Icon, key: &str, open: bool) -> AnyElement {
    let closed = -std::f32::consts::FRAC_PI_2;
    if !just_toggled(key) {
        return icon.when(!open, |i| i.rotate(radians(closed))).into_any_element();
    }
    icon.with_animation(SharedString::from(format!("chev-{key}-{open}")), Animation::new(crate::ui::anim_ms(160)).with_easing(ease_out_quint()), move |i, d| {
        i.rotate(radians(if open { closed * (1. - d) } else { closed * d }))
    })
    .into_any_element()
}

/// `checkbox` that animates ticking (`key` just toggled): the fill fades in, the check grows from 40% and a short
/// halo glows like a lit Hex dot; unticking fades the fill out.
pub fn checkbox_anim(checked: bool, urgent: bool, size: f32, key: &str, cx: &App) -> AnyElement {
    if !just_toggled(key) {
        return checkbox(checked, urgent, size, cx).into_any_element();
    }
    let t = cx.tokens().clone();
    let id = SharedString::from(format!("tick-{key}-{checked}"));
    let rest = if urgent { a(t.destructive, 0.75) } else { a(t.foreground, if t.dark { 0.28 } else { 0.24 }) };
    let base = div().flex().flex_shrink_0().items_center().justify_center().size(rems(size)).rounded(px(4.)).border_1();
    let px_size = size * crate::REM;
    if checked {
        let glow = a(t.foreground, if t.dark { 0.5 } else { 0.25 });
        base.with_animation(id, Animation::new(crate::ui::anim_ms(220)).with_easing(ease_out_quint()), move |el, d| {
            el.border_color(over_a(t.primary, rest, d))
                .bg(a(t.primary, d))
                .shadow(vec![BoxShadow { color: a(glow, 1. - d), offset: point(px(0.), px(0.)), blur_radius: px(px_size * 0.9), spread_radius: px(0.), inset: false }])
                .child(lucide("check").size(rems(size * 0.72 * (0.4 + 0.6 * d))).text_color(t.primary_foreground))
        })
        .into_any_element()
    } else {
        let empty = if t.dark { a(t.foreground, 0.03) } else { t.card };
        base.with_animation(id, Animation::new(crate::ui::anim_ms(160)).with_easing(ease_out_quint()), move |el, d| {
            el.border_color(over_a(rest, t.primary, d)).bg(over_a(empty, t.primary, d)).when(d < 0.6, |el| {
                el.child(lucide("check").size(rems(size * 0.72)).text_color(a(t.primary_foreground, 1. - d / 0.6)))
            })
        })
        .into_any_element()
    }
}

/// Linear mix of two colours (`k` = 0 → `from`, 1 → `to`), alpha included.
fn over_a(to: Hsla, from: Hsla, k: f32) -> Hsla {
    let (f, t) = (Rgba::from(from), Rgba::from(to));
    Rgba { r: f.r + (t.r - f.r) * k, g: f.g + (t.g - f.g) * k, b: f.b + (t.b - f.b) * k, a: f.a + (t.a - f.a) * k }.into()
}

#[derive(Clone, Copy, PartialEq)]
pub enum BtnVariant {
    GhostMuted,
    /// GhostMuted that turns red on hover ("Endgültig löschen"); a second `.hover()` on a button panics
    GhostDanger,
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
        BtnVariant::GhostDanger => {
            let red = t.destructive;
            b.border_color(transparent_black()).text_color(t.muted_foreground).hover(move |s| s.bg(hover_bg).text_color(red))
        }
        BtnVariant::Ghost => b.border_color(transparent_black()).text_color(t.foreground).hover(move |s| s.bg(hover_bg)),
        BtnVariant::Outline => {
            // hairline border on the raised surface, no shadow (Linear / OpenCode)
            let hover = if t.dark { a(t.foreground, 0.07) } else { t.accent };
            b.border_color(t.border).bg(if t.dark { a(t.foreground, 0.035) } else { t.card }).text_color(t.foreground).hover(move |s| s.bg(hover))
        }
        BtnVariant::Secondary => {
            let hover = if t.dark { a(t.foreground, 0.1) } else { hsla(0., 0., 0.9, 1.) };
            b.border_color(transparent_black()).bg(t.secondary).text_color(t.secondary_foreground).hover(move |s| s.bg(hover))
        }
        BtnVariant::Primary => {
            // hover: a little lighter and a soft halo, like a lit Hex dot
            let hover = a(t.primary, 0.88);
            let glow = a(t.foreground, if t.dark { 0.32 } else { 0.2 });
            b.border_color(transparent_black()).bg(t.primary).text_color(t.primary_foreground).hover(move |s| {
                s.bg(hover).shadow(vec![BoxShadow { color: glow, offset: point(px(0.), px(0.)), blur_radius: px(12.), spread_radius: px(-3.), inset: false }])
            })
        }
    }
}

/// A keyboard hint chip ("Esc", "Strg K"), Linear-style.
pub fn kbd(text: &str, t: &Tokens) -> Div {
    // a tiny keycap: hairline, lit top edge, mono glyphs
    div()
        .flex()
        .flex_shrink_0()
        .h(px(18.))
        .min_w(px(18.))
        .items_center()
        .justify_center()
        .px(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_color(t.border)
        .bg(if t.dark { a(t.foreground, 0.04) } else { t.card })
        .shadow(vec![BoxShadow { color: a(t.foreground, if t.dark { 0.08 } else { 0.1 }), offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: false }])
        .mono()
        .t_px(11.5, 15.)
        .text_color(t.muted_foreground)
        .child(text.to_string())
}

/// A raised card (settings sections, lists): a plate laid out as a column.
pub fn surface_card(t: &Tokens) -> Div {
    plate(t).flex().flex_col().overflow_hidden()
}

/// Shadows of a plate: the lit top edge, plus a whisper of drop shadow in light mode.
pub fn plate_shadow(t: &Tokens) -> Vec<BoxShadow> {
    let mut sh = vec![BoxShadow { color: t.plate_edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true }];
    if !t.dark {
        sh.push(BoxShadow { color: hsla(0., 0., 0., 0.035), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false });
    }
    sh
}

/// Shadows of a floating plate (dialogs, palette, toasts, popovers): lit edge and a deep soft drop.
pub fn modal_shadow(t: &Tokens) -> Vec<BoxShadow> {
    vec![
        BoxShadow { color: t.plate_edge, offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
        BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.7 } else { 0.16 }), offset: point(px(0.), px(24.)), blur_radius: px(64.), spread_radius: px(-16.), inset: false },
        BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.4 } else { 0.05 }), offset: point(px(0.), px(2.)), blur_radius: px(6.), spread_radius: px(0.), inset: false },
    ]
}

/// The border of a floating plate.
pub fn modal_border(t: &Tokens) -> Hsla {
    if t.dark { a(t.foreground, 0.12) } else { t.border }
}

/// A page title (Linear / Hex): a small inline icon, the title in the heading size and, beneath, one mono meta line
/// with counts. No icon tile, no card.
/// The active tab's mark (Linear): a 1.5px underline in the ink that grows out from the centre when the tab becomes
/// active. Place it inside a `relative` tab; `key` must change with the active tab.
pub fn tab_underline(key: impl Into<ElementId>, t: &Tokens) -> impl IntoElement {
    div().absolute().left_0().right_0().bottom_0().flex().justify_center().child(
        div().h(px(1.5)).rounded_full().bg(t.foreground).with_animation(
            key,
            Animation::new(anim_ms(240)).with_easing(ease_out_quint()),
            |el, d| el.w(relative(0.3 + 0.7 * d)).opacity(d),
        ),
    )
}

pub fn page_title(lead: impl IntoElement, title: &str, meta: Option<String>, t: &Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .min_h(px(28.))
                .min_w_0()
                .items_center()
                .text_color(t.foreground)
                .gap_3()
                .child(div().flex().flex_shrink_0().items_center().child(lead))
                .child(page_heading(title)),
        )
        .when_some(meta, |d, m| d.child(div().pl(px(48.)).mono().t_px(11.5, 15.).text_color(t.faint).child(m.to_uppercase())))
}

/// The page title text alone (settings pages: no dot-matrix icon in front, the nav already shows it).
pub fn page_heading(title: &str) -> Div {
    div().min_w_0().overflow_hidden().text_size(px(22.)).line_height(px(28.)).semibold().child(tracked(title, px(-0.45)))
}

/// A Hex plate: the raised surface for cards, the composer and popovers. Hairline border, 10px radius, a lit
/// top edge (inset highlight) and, in light mode, a whisper of shadow.
pub fn plate(t: &Tokens) -> Div {
    div().rounded(px(10.)).border_1().border_color(t.border).bg(t.card).shadow(plate_shadow(t))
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
    slot.overflow_hidden().with_animation(id, Animation::new(crate::ui::anim_ms(200)).with_easing(ease_out_quint()), move |el, delta| {
        el.max_w(max * delta).opacity(delta)
    })
}

/// Fades and scales a dialog in like the settings (AppModal: opacity + scale .985 → 1, 150ms ease-out). GPUI has
/// no transform on divs, so the card grows from 98.5% of its width (`width`, at most `max_frac` of the parent) and
/// settles the last 2px into place.
pub fn pop_in<E: IntoElement + Styled + 'static>(el: E, id: impl Into<ElementId>, width: f32, max_frac: f32) -> impl IntoElement {
    el.with_animation(id, Animation::new(crate::ui::anim_ms(220)).with_easing(ease_out_quint()), move |el, d| {
        let k = 0.97 + 0.03 * d;
        el.opacity(d).w(rems(width * k)).max_w(relative(max_frac * k)).relative().top(px(10. * (1. - d)))
    })
}

/// The app's entering motion (user, 2026-12-08: "real" but tasteful animation): fade in while gliding `dy` px into
/// place, ease-out-quint. Uses a relative offset, so layout around it does not move. The element animates once
/// per `id`: pass an id that changes when the content does (a page, a tab, a chat) to replay it.
pub fn enter<E: IntoElement + Styled + 'static>(el: E, id: impl Into<ElementId>, ms: u64, dy: f32) -> AnimationElement<E> {
    el.with_animation(id, Animation::new(anim_ms(ms)).with_easing(ease_out_quint()), move |el, d| el.opacity(d).relative().top(px(dy * (1. - d))))
}

/// Text that may wrap after any character (CSS `overflow-wrap: anywhere` / `break-all`, for paths): a zero-width
/// space between the characters gives the line breaker an opportunity everywhere, so lines fill up instead of
/// breaking only at `:` or `\`.
pub fn break_anywhere(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 4);
    for (i, c) in s.chars().enumerate() {
        if i > 0 {
            out.push('\u{200B}');
        }
        out.push(c);
    }
    out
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

/// The tooltip popup (Hint.tsx / db/tooltip.tsx): popover surface with a hairline, rounded-md, text-xs, px-2 py-1.
pub struct TipView(SharedString);

impl Render for TipView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.tokens();
        div().pt_1().child(
            div()
                .max_w(rems(20.))
                .rounded(px(6.))
                .border_1()
                .border_color(a(t.foreground, if t.dark { 0.14 } else { 0.0 }))
                .bg(if t.dark { hsla(0., 0., 0.09, 1.) } else { t.foreground })
                .px_2()
                .py(px(3.))
                .t_px(12., 16.)
                .text_color(if t.dark { t.foreground } else { t.background })
                .shadow(vec![
                    BoxShadow { color: a(t.foreground, if t.dark { 0.08 } else { 0.0 }), offset: point(px(0.), px(1.)), blur_radius: px(0.), spread_radius: px(0.), inset: true },
                    BoxShadow { color: hsla(0., 0., 0., if t.dark { 0.5 } else { 0.18 }), offset: point(px(0.), px(4.)), blur_radius: px(12.), spread_radius: px(-2.), inset: false },
                ])
                .child(self.0.clone()),
        )
    }
}

/// `<Hint label=…>` around an icon-only button: a tooltip after 400ms of hover.
pub trait Tip: StatefulInteractiveElement + Sized {
    fn tip(self, label: impl Into<SharedString>) -> Self {
        let label: SharedString = label.into();
        self.tooltip(move |_, cx| cx.new(|_| TipView(label.clone())).into()).tooltip_show_delay(std::time::Duration::from_millis(400))
    }
}

impl<E: StatefulInteractiveElement + Sized> Tip for E {}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn toggles_are_fresh_only_briefly() {
        assert!(!just_toggled("test:a"));
        note_toggle("test:a");
        assert!(just_toggled("test:a"));
        assert!(!just_toggled("test:b"));
        std::thread::sleep(toggle_fresh() + std::time::Duration::from_millis(20));
        assert!(!just_toggled("test:a"));
    }

    #[::core::prelude::v1::test]
    fn break_anywhere_separates_every_character() {
        assert_eq!(break_anywhere(""), "");
        assert_eq!(break_anywhere("C:\\a"), "C\u{200B}:\u{200B}\\\u{200B}a");
        assert_eq!(break_anywhere("ä").chars().count(), 1);
    }

    #[::core::prelude::v1::test]
    fn hue_matches_js_hash() {
        // JS: for (ch of "ifjtsdkb8co4") h = (h*31 + code) >>> 0
        let mut h: u64 = 0;
        for c in "ifjtsdkb8co4".chars() {
            h = (h * 31 + c as u64) % (1 << 32);
        }
        assert_eq!(topic_hue("ifjtsdkb8co4"), TOPIC_HUES[(h % 10) as usize]);
    }
}

