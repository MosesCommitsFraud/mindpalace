//! Settings › Darstellung: size, colour scheme tiles (ThemeWireframe.tsx) and the theme library
//! (ThemeSettings.tsx + ThemePreviewCircles.tsx). Theme data comes from the Electron sources, exported to
//! assets/themes.json.

use crate::settings_view::{section, select_trigger, setting_row};
use crate::theme::{ActiveTokens as _, C, css, mix_oklab};
use crate::ui::*;
use crate::workspace::Workspace;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use std::sync::{Arc, OnceLock};

/// The colours a theme preview uses (ThemeCardPreviewColors).
#[derive(Clone, Copy)]
pub struct PreviewColors {
    pub sidebar: C,
    pub canvas: C,
    pub surface: C,
    pub accent_surface: C,
    pub accent: C,
    pub message_action: C,
}

pub struct ThemeCard {
    pub id: String,
    pub label: String,
    pub light: Option<PreviewColors>,
    pub dark: Option<PreviewColors>,
}

fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../assets/themes.json")).unwrap_or(Value::Null))
}

fn col(v: &Value, k: &str) -> C {
    v.get(k).and_then(Value::as_str).and_then(css).unwrap_or(crate::theme::WHITE)
}

fn preview_of(colors: &Value) -> PreviewColors {
    PreviewColors {
        sidebar: col(colors, "sidebar"),
        canvas: col(colors, "canvas"),
        surface: col(colors, "surface"),
        accent_surface: col(colors, "accentSurface"),
        accent: col(colors, "accent"),
        message_action: col(colors, "messageAction"),
    }
}

/// Colours of a built-in theme for one appearance (its own appearance or its variant), None for "default".
#[allow(dead_code)] // themes are off for now
pub fn theme_colors(id: &str, dark: bool) -> Option<&'static Value> {
    let t = data()["themes"].as_array()?.iter().find(|t| t["id"].as_str() == Some(id))?;
    let own = t["appearance"].as_str() == Some(if dark { "dark" } else { "light" });
    if own { Some(&t["colors"]) } else { t.get("variants").and_then(|v| v.get(if dark { "dark" } else { "light" })) }
}

/// STANDARD_THEME_CARDS ("DevBench") followed by the built-in themes.
pub fn theme_cards() -> &'static Vec<ThemeCard> {
    static CARDS: OnceLock<Vec<ThemeCard>> = OnceLock::new();
    CARDS.get_or_init(|| {
        let d = data();
        let std = |mode: &str, sidebar: u32, surface: u32, accent_surface: u32| {
            let p = &d["standardPreview"][mode];
            PreviewColors {
                sidebar: crate::theme::hex(sidebar),
                surface: crate::theme::hex(surface),
                accent_surface: crate::theme::hex(accent_surface),
                canvas: col(p, "canvas"),
                accent: col(p, "accent"),
                message_action: col(p, "messageAction"),
            }
        };
        let mut v = vec![ThemeCard {
            id: "default".into(),
            label: "DevBench".into(),
            light: Some(std("light", 0xfafafa, 0xffffff, 0xf4f4f5)),
            dark: Some(std("dark", 0x0f0f10, 0x121212, 0x27272a)),
        }];
        for t in d["themes"].as_array().into_iter().flatten() {
            let appearance = t["appearance"].as_str().unwrap_or("light");
            let base = Some(preview_of(&t["colors"]));
            let other = t.get("variants").and_then(|x| x.get(if appearance == "light" { "dark" } else { "light" })).map(preview_of);
            let (light, dark) = if appearance == "light" { (base, other) } else { (other, base) };
            v.push(ThemeCard { id: t["id"].as_str().unwrap_or("").into(), label: t["label"].as_str().unwrap_or("").into(), light, dark });
        }
        v
    })
}

/// THEME_PREVIEW_RENDER_SPECS → an SVG orb: canvas mixed towards the mode base, two radial glows, blurred and
/// slightly scaled, clipped to a circle (CSS does this with radial-gradient + filter: blur).
fn orb_svg(c: &PreviewColors, dark: bool) -> String {
    let spec = &data()["specs"][if dark { "dark" } else { "light" }];
    let f = |p: &str| spec.pointer(p).and_then(Value::as_f64).unwrap_or(0.) as f32;
    let base_target = spec["baseTarget"].as_str().and_then(css).unwrap_or(crate::theme::WHITE);
    let base = mix_oklab(c.canvas, f("/baseWeight"), base_target);
    let (ax, ay) = (f("/accent/center/0"), f("/accent/center/1"));
    let (bx, by) = (f("/action/center/0"), f("/action/center/1"));
    // CSS `circle at X Y` defaults to farthest-corner: the radius reaches the farthest corner of the box.
    let far = |x: f32, y: f32| [(0., 0.), (1., 0.), (0., 1.), (1., 1.)].iter().map(|(cx, cy): &(f32, f32)| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()).fold(0., f32::max);
    let (ra, rb) = (far(ax, ay), far(bx, by));
    let scale = f("/scale");
    let blur = f("/blurAt56Px");
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="56" height="56" viewBox="0 0 56 56">
<defs>
<clipPath id="c"><circle cx="28" cy="28" r="28"/></clipPath>
<radialGradient id="a" cx="{ax}" cy="{ay}" r="{ra}" gradientUnits="objectBoundingBox">
<stop offset="0" stop-color="{acc}"/><stop offset="{am}" stop-color="{acc}" stop-opacity="{amo}"/><stop offset="{ae}" stop-color="{acc}" stop-opacity="0"/></radialGradient>
<radialGradient id="b" cx="{bx}" cy="{by}" r="{rb}" gradientUnits="objectBoundingBox">
<stop offset="0" stop-color="{act}" stop-opacity="{bso}"/><stop offset="{be}" stop-color="{act}" stop-opacity="0"/></radialGradient>
<filter id="f" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="{blur}"/></filter>
</defs>
<g clip-path="url(#c)"><g filter="url(#f)" transform="translate(28 28) scale({scale}) translate(-28 -28)">
<rect width="56" height="56" fill="{base}"/><rect width="56" height="56" fill="url(#a)"/><rect width="56" height="56" fill="url(#b)"/></g></g></svg>"##,
        acc = c.accent.to_hex(),
        am = f("/accent/middleOffset"),
        amo = f("/accent/middleOpacity"),
        ae = f("/accent/endOffset"),
        act = c.message_action.to_hex(),
        bso = f("/action/startOpacity"),
        be = f("/action/endOffset"),
        base = base.to_hex(),
    )
}

fn orb_image(card_id: &str, c: &PreviewColors, dark: bool) -> Arc<Image> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Image>>>> = OnceLock::new();
    let key = format!("{card_id}-{dark}");
    let mut m = CACHE.get_or_init(Default::default).lock().unwrap();
    m.entry(key).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, orb_svg(c, dark).into_bytes()))).clone()
}

/// The wireframe in greys: every colour keeps its lightness, the hue goes (the app's monochrome look).
fn mono(c: &PreviewColors) -> PreviewColors {
    let g = |c: C| {
        let l = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        C { r: l, g: l, b: l, a: c.a }
    };
    PreviewColors { sidebar: g(c.sidebar), canvas: g(c.canvas), surface: g(c.surface), accent_surface: g(c.accent_surface), accent: g(c.accent), message_action: g(c.message_action) }
}

/// ThemeWireframe pane: Mindpalace's layout in miniature; numbers are percentages of the pane.
fn wireframe_pane(c: &PreviewColors, w: Pixels, h: Pixels) -> Div {
    let line = hsla(0., 0., 0.5, 0.28);
    let soft = hsla(0., 0., 0.5, 0.18);
    let border = hsla(0., 0., 0.5, 0.22);
    let hc = |c: C| -> Hsla { c.into() };
    let bx = |l: f32, t: f32, bw: f32, bh: f32| div().absolute().left(w * (l / 100.)).top(h * (t / 100.)).w(w * (bw / 100.)).h(h * (bh / 100.));
    let bxr = |r: f32, t: f32, bw: f32, bh: f32| div().absolute().right(w * (r / 100.)).top(h * (t / 100.)).w(w * (bw / 100.)).h(h * (bh / 100.));
    let ring = |d: Div| d.border_1().border_color(line);
    let (sb, m) = (26., 31.);
    let mw = 100. - m - 5.;
    let mut p = div().absolute().top_0().left_0().w(w).h(h).bg(hc(c.canvas));
    p = p.child(div().absolute().top_0().left_0().h(h).w(w * (sb / 100.)).bg(hc(c.sidebar)).border_r_1().border_color(border));
    p = p.child(bx(4., 5., 3.2, 7.).rounded(px(2.)).bg(hc(c.message_action)));
    p = p.child(bx(9., 7., 11., 3.).rounded_full().bg(line));
    for t in [16., 23., 30.] {
        p = p.child(ring(bx(4., t, 2.6, 4.).rounded(px(1.)))).child(bx(8.5, t + 0.6, if t == 23. { 11. } else { 9. }, 2.8).rounded_full().bg(soft));
    }
    p = p.child(bx(4., 40., 7., 2.4).rounded_full().bg(soft));
    p = p.child(bx(2.5, 45., 21., 8.).rounded(px(3.)).bg(hc(c.surface)).border_1().border_color(border));
    p = p.child(bx(4.5, 47.6, 11., 2.8).rounded_full().bg(line));
    for (i, t) in [56., 63.].into_iter().enumerate() {
        p = p.child(ring(bx(4., t, 2.6, 4.).rounded(px(1.)))).child(bx(8.5, t + 0.6, if i == 1 { 7. } else { 10. }, 2.8).rounded_full().bg(soft));
    }
    p = p.child(ring(bx(4., 91., 2.6, 4.).rounded(px(1.)))).child(bx(8.5, 91.6, 9., 2.8).rounded_full().bg(soft));
    // breadcrumb, title, summarize button
    p = p.child(bx(m, 5., 22., 3.).rounded_full().bg(soft));
    p = p.child(ring(bx(m, 14., 3.4, 6.).rounded(px(1.))));
    p = p.child(bx(m + 5., 14.5, 20., 5.).rounded_full().bg(line));
    p = p.child(bxr(5., 13.5, 14., 7.).rounded(px(3.)).bg(hc(c.surface)).border_1().border_color(border));
    // cards: composer, stats, entries (inner boxes are percentages of the card)
    let card = |l: f32, t: f32, cw: f32, ch: f32| bx(l, t, cw, ch).rounded(px(4.)).bg(hc(c.surface)).border_1().border_color(border);
    let (cw, ch) = (w * (mw / 100.), h * (20. / 100.));
    let ib = |cw: Pixels, ch: Pixels, l: f32, t: f32, bw: f32, bh: f32| div().absolute().left(cw * (l / 100.)).top(ch * (t / 100.)).w(cw * (bw / 100.)).h(ch * (bh / 100.));
    let ibr = |cw: Pixels, ch: Pixels, r: f32, t: f32, bw: f32, bh: f32| div().absolute().right(cw * (r / 100.)).top(ch * (t / 100.)).w(cw * (bw / 100.)).h(ch * (bh / 100.));
    p = p.child(
        card(m, 26., mw, 20.)
            .child(ib(cw, ch, 4., 18., 34., 14.).rounded_full().bg(soft))
            .child(ibr(cw, ch, 20., 62., 16., 22.).rounded_full().bg(hc(c.accent_surface)).border_1().border_color(border))
            .child(ibr(cw, ch, 9., 64., 8., 20.).rounded_full().bg(soft))
            .child(ibr(cw, ch, 2.5, 55., 5., 36.).rounded_full().bg(hc(c.message_action))),
    );
    let ch2 = h * (13. / 100.);
    let mut stats = card(m, 51., mw, 13.);
    for i in 0..4 {
        let x = i as f32 * 25.;
        if i > 0 {
            stats = stats.child(ib(cw, ch2, x, 0., 0.6, 100.).bg(border));
        }
        stats = stats.child(ib(cw, ch2, x + 4., 20., 4., 24.).rounded(px(1.)).bg(line)).child(ib(cw, ch2, x + 4., 58., 13., 18.).rounded_full().bg(soft));
    }
    p = p.child(stats);
    let ch3 = h * (26. / 100.);
    let mut list = card(m, 69., mw, 26.);
    for i in 0..3 {
        let y = i as f32 * 33.3;
        if i > 0 {
            list = list.child(ib(cw, ch3, 0., y, 100., 1.2).bg(border));
        }
        let check = ib(cw, ch3, 3.5, y + 9., 3.4, 15.).rounded_full();
        list = list
            .child(if i == 2 { check.bg(hc(c.message_action)) } else { check.border_1().border_color(line) })
            .child(ib(cw, ch3, 10., y + 12., [46., 32., 38.][i], 10.).rounded_full().bg(if i == 2 { soft } else { line }));
        if i == 0 {
            list = list.child(ibr(cw, ch3, 4., 10., 9., 13.).rounded_full().bg(hc(c.accent_surface)));
        }
    }
    p.child(list)
}

impl Workspace {
    pub fn appearance_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.tokens().clone();
        let mode = self.settings.theme();
        let cards = theme_cards();
        let theme_id = self.settings.theme_id();
        let base = cards.iter().find(|c| c.id == theme_id).unwrap_or(&cards[0]);
        let (half_light, half_dark) = self.settings.theme_halves();
        let light_owner = half_light.as_deref().and_then(|id| cards.iter().find(|c| c.id == id)).unwrap_or(base);
        let dark_owner = half_dark.as_deref().and_then(|id| cards.iter().find(|c| c.id == id)).unwrap_or(base);
        let pick = |card: &ThemeCard, dark: bool| if dark { card.dark.or(card.light) } else { card.light.or(card.dark) }.unwrap();
        let (lc, dc) = (mono(&pick(light_owner, false)), mono(&pick(dark_owner, true)));

        // Tile width: modal content (min(window - 5rem, 80rem) - border - 15rem nav), page max 56rem, px-6, 3 columns.
        let vw = self.main_width + self.sidebar_w();
        // modal: min(window - 5rem, 72rem), nav 13.5rem, page max 48rem with px-8
        let rem = self.ui_size() as f32;
        let modal = (vw - 5. * rem).min(72. * rem);
        let content = (modal - 2. - 13.5 * rem - 4. * rem).min(48. * rem - 4. * rem);
        let cols = ((content + 0.75 * rem) / (12.5 * rem + 0.75 * rem)).floor().clamp(1., 3.);
        let tile_w = (content - (cols - 1.) * 0.75 * rem) / cols;
        let wf_w = px(tile_w - 2. * 0.5 * rem - 2. - 4.);
        let wf_h = wf_w * (10. / 16.);

        use mindpalace_core::settings::ThemeMode as M;
        let tiles = [(M::System, "System"), (M::Light, tr!("Hell", "Light")), (M::Dark, tr!("Dunkel", "Dark"))].map(|(m, label)| {
            let active = m == mode;
            let frame = div().relative().w(wf_w).h(wf_h).overflow_hidden().rounded(px(6.)).border_1().border_color(t.border);
            let frame = match m {
                M::System => frame
                    .child(div().absolute().top_0().left_0().h_full().w(wf_w / 2. - px(1.)).overflow_hidden().child(wireframe_pane(&lc, wf_w, wf_h)))
                    .child(div().absolute().top_0().right_0().h_full().w(wf_w / 2. - px(1.)).overflow_hidden().child(wireframe_pane(&dc, wf_w, wf_h).left_auto().right_0())),
                M::Light => frame.child(wireframe_pane(&lc, wf_w, wf_h)),
                M::Dark => frame.child(wireframe_pane(&dc, wf_w, wf_h)),
            };
            let hover = if t.dark { a(t.foreground, 0.04) } else { t.accent };
            let value = match m {
                M::System => "system",
                M::Light => "light",
                M::Dark => "dark",
            };
            div()
                .id(label)
                .on_click(cx.listener(move |ws, _, window, cx| {
                    ws.set_setting("/theme", serde_json::json!(value), cx);
                    ws.apply_theme(window, cx);
                }))
                .flex()
                .flex_col()
                .items_stretch()
                .gap_2()
                .cursor_pointer()
                .rounded(px(10.))
                .p_2()
                .border_1()
                .bg(t.card)
                .map(|d| if active { d.border_color(a(t.foreground, 0.75)) } else { d.border_color(t.border).hover(move |s| s.bg(hover)) })
                .child(frame)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_1p5()
                        .t_xs()
                        .medium()
                        .text_color(if active { t.foreground } else { t.muted_foreground })
                        .when(active, |d| d.child(lucide("check").size_3()))
                        .child(label),
                )
        });

        let _theme_cards_el = cards.iter().map(|card| {
            let orbs = [(false, card.light), (true, card.dark)].into_iter().filter_map(|(dark, c)| c.map(|c| (dark, c))).map(|(dark, c)| {
                let half_id = card.id.clone();
                let picked = if dark { std::ptr::eq(dark_owner, card) } else { std::ptr::eq(light_owner, card) };
                let edge = if dark { hsla(0., 0., 1., 0.14) } else { hsla(0., 0., 0., 0.10) };
                div()
                    .id(SharedString::from(format!("orb-{}-{dark}", card.id)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |ws, _, window, cx| {
                        // one appearance of this theme (DevBench theme halves)
                        cx.stop_propagation();
                        let key = if dark { "/themeHalves/dark" } else { "/themeHalves/light" };
                        ws.set_setting(key, serde_json::json!(half_id), cx);
                        ws.apply_theme(window, cx);
                    }))
                    .relative()
                    .flex()
                    .size(px(68.))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .p_1p5()
                    .child(
                        div()
                            .size(px(56.))
                            .rounded_full()
                            .border_2()
                            .border_color(t.background)
                            .shadow(vec![BoxShadow { color: hsla(0., 0., 0., if dark { 0.18 } else { 0.08 }), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false }])
                            .overflow_hidden()
                            .child(div().size_full().rounded_full().border_1().border_color(edge).child(img(orb_image(&card.id, &c, dark)).size_full().rounded_full())),
                    )
                    .when(picked, |d| {
                        d.child(div().absolute().inset_0().rounded_full().border_2().border_color(t.ring)).child(
                            div()
                                .absolute()
                                .bottom(px(2.))
                                .right(px(2.))
                                .flex()
                                .size_5()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_1()
                                .border_color(a(t.border, 0.7))
                                .bg(t.background)
                                .text_color(t.foreground)
                                .child(lucide(if dark { "moon" } else { "sun" }).size_3()),
                        )
                    })
            });
            let card_id = card.id.clone();
            let active = std::ptr::eq(light_owner, card) && std::ptr::eq(dark_owner, card);
            div()
                .id(SharedString::from(format!("theme-{}", card.id)))
                .cursor_pointer()
                .on_click(cx.listener(move |ws, _, window, cx| {
                    // the whole theme replaces the light/dark mix
                    ws.set_setting("/themeId", serde_json::json!(card_id), cx);
                    ws.set_setting("/themeHalves", serde_json::json!({}), cx);
                    ws.apply_theme(window, cx);
                }))
                .overflow_hidden()
                .rounded_xl()
                .border_1()
                .border_color(if active { t.ring } else { a(t.border, 0.7) })
                .bg(over(a(t.card, 0.6), t.background))
                .child(div().flex().min_h_16().items_center().justify_center().gap_2p5().px_3().pt_3().children(orbs))
                .child(div().px_3().pb_3().pt_2().t_sm().medium().text_color(t.foreground).child(card.label.clone()))
        });

        let size = self.ui_size();
        let dots_on = crate::dotscope::enabled();
        let size_label = crate::state::ui_sizes().iter().find(|(v, _)| *v == size).map(|(_, l)| *l).unwrap_or(tr!("Standard", "Default"));
        let size_opts = crate::state::ui_sizes().iter().map(|(v, l)| crate::select::SelectOption::new(v.to_string(), *l)).collect();
        use mindpalace_core::i18n::Lang;
        let lang_setting = Lang::parse(self.settings.str_value("/language"));
        let like_windows = trf!("Wie Windows ({})", "Same as Windows ({})", Lang::system().name());
        let lang_label = lang_setting.map_or_else(|| like_windows.clone(), |l| l.name().to_string());
        let lang_opts = vec![
            crate::select::SelectOption::new("system", like_windows),
            crate::select::SelectOption::new("de", Lang::De.name()),
            crate::select::SelectOption::new("en", Lang::En.name()),
        ];
        vec![
            section(
                tr!("Sprache", "Language"),
                vec![setting_row(
                    tr!("Sprache der App", "App language"),
                    Some(tr!("Gilt auch für Texte, die die KI neu schreibt. Vorhandene Einträge bleiben, wie sie sind.", "Also used for anything the AI writes from now on. Existing entries stay as they are.").into()),
                    None,
                    Some(
                        crate::select::select("app-lang", select_trigger("app-lang-t", None, lang_label, rems(14.), cx), rems(14.), lang_opts, lang_setting.map_or("system", |l| l.code()), |ws, v, cx| {
                            let v = v.to_string();
                            let (window, this) = (ws.reminders.window, cx.entity());
                            // the fields' placeholders need the window, which is busy with this click
                            cx.defer(move |cx| {
                                let _ = window.map(|w| cx.update_window(w, |_, window, cx| this.update(cx, |ws, cx| ws.set_language(&v, window, cx))));
                            });
                        }, cx)
                        .into_any_element(),
                    ),
                    &t,
                )],
                &t,
            )
            .into_any_element(),
            section(
                tr!("Oberfläche", "Interface"),
                vec![setting_row(
                    tr!("Schrift und Abstände", "Text and spacing"),
                    None,
                    None,
                    Some(
                        crate::select::select("ui-size", select_trigger("ui-size-t", None, size_label.into(), rems(12.), cx), rems(12.), size_opts, &size.to_string(), |ws, v, cx| {
                            let px_size = v.parse().unwrap_or(crate::state::default_ui_size());
                            ws.update_ui(|u| u.ui_size = px_size, cx);
                            apply_ui_size(px_size, cx);
                            cx.refresh_windows();
                        }, cx)
                        .into_any_element(),
                    ),
                    &t,
                ),
                setting_row(
                    tr!("Punktmatrix-Stil", "Dot matrix style"),
                    None,
                    None,
                    Some(
                        crate::settings_view::switch("dot-style", dots_on, cx)
                            .on_click(cx.listener(move |ws, _, _, cx| {
                                ws.update_ui(|u| u.dot_style = !dots_on, cx);
                                crate::dotscope::set_enabled(!dots_on);
                                cx.refresh_windows();
                            }))
                            .into_any_element(),
                    ),
                    &t,
                )],
                &t,
            )
            .into_any_element(),
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().flex().min_h_6().items_end().px_1().child(caps(tr!("Farbschema", "Color scheme"), &t)))
                .child(div().grid().grid_cols(cols as u16).gap_3().children(tiles))
                // designs (themes) are off for now: light / dark / system only
                .into_any_element(),
        ]
    }

    /// Interface size (root font px, store.ts uiSize).
    pub fn ui_size(&self) -> u32 {
        let v = self.ui.ui_size;
        if crate::state::ui_sizes().iter().any(|(s, _)| *s == v) { v } else { crate::state::default_ui_size() }
    }
}

/// applyUiSize: rem-based sizes follow the root font size (gpui-kit sets the window's rem size from its theme).
pub fn apply_ui_size(px_size: u32, cx: &mut App) {
    let v = if crate::state::ui_sizes().iter().any(|(s, _)| *s == px_size) { px_size } else { crate::state::default_ui_size() };
    gpui_kit::component::Theme::global_mut(cx).font_size = px(v as f32);
}
