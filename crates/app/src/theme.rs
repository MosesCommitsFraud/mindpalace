//! DevBench colors, taken from the computed CSS variables of the Electron app (devbench.css, default theme).
//! Colors are defined like in CSS (oklch, hex, color-mix in srgb/oklab) and converted here, so the values stay
//! comparable with the stylesheet.

use gpui_kit::{App, Global, Hsla, Rgba, WindowAppearance};

/// Straight (non-premultiplied) sRGB color, 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const WHITE: C = C { r: 1., g: 1., b: 1., a: 1. };
pub const BLACK: C = C { r: 0., g: 0., b: 0., a: 1. };
pub const TRANSPARENT: C = C { r: 0., g: 0., b: 0., a: 0. };

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn from_linear(c: f32) -> f32 {
    if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1. / 2.4) - 0.055 }
}

/// sRGB → OKLab (L, a, b).
fn to_oklab(c: C) -> [f32; 3] {
    let (r, g, b) = (to_linear(c.r), to_linear(c.g), to_linear(c.b));
    let l = (0.412_221_47 * r + 0.536_332_5 * g + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab(lab: [f32; 3], a: f32) -> C {
    let [ll, aa, bb] = lab;
    let l = (ll + 0.396_337_78 * aa + 0.215_803_76 * bb).powi(3);
    let m = (ll - 0.105_561_346 * aa - 0.063_854_17 * bb).powi(3);
    let s = (ll - 0.089_484_18 * aa - 1.291_485_5 * bb).powi(3);
    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;
    C { r: from_linear(r).clamp(0., 1.), g: from_linear(g).clamp(0., 1.), b: from_linear(b).clamp(0., 1.), a }
}

/// `oklch(L% C H)` with L in percent.
pub fn oklch(l_pct: f32, c: f32, h_deg: f32) -> C {
    let h = h_deg.to_radians();
    from_oklab([l_pct / 100., c * h.cos(), c * h.sin()], 1.)
}

pub fn hex(v: u32) -> C {
    C { r: ((v >> 16) & 0xff) as f32 / 255., g: ((v >> 8) & 0xff) as f32 / 255., b: (v & 0xff) as f32 / 255., a: 1. }
}

impl C {
    pub fn alpha(self, a: f32) -> C {
        C { a: self.a * a, ..self }
    }
}

/// CSS `color-mix(in srgb, a p%, b)`: premultiplied interpolation in gamma sRGB.
pub fn mix_srgb(a: C, p: f32, b: C) -> C {
    let q = 1. - p;
    let alpha = a.a * p + b.a * q;
    if alpha <= 0. {
        return TRANSPARENT;
    }
    let ch = |x: f32, y: f32| (x * a.a * p + y * b.a * q) / alpha;
    C { r: ch(a.r, b.r), g: ch(a.g, b.g), b: ch(a.b, b.b), a: alpha }
}

/// CSS `color-mix(in oklab, a p%, b)`.
pub fn mix_oklab(a: C, p: f32, b: C) -> C {
    let q = 1. - p;
    let alpha = a.a * p + b.a * q;
    if alpha <= 0. {
        return TRANSPARENT;
    }
    let (la, lb) = (to_oklab(a), to_oklab(b));
    let ch = |i: usize| (la[i] * a.a * p + lb[i] * b.a * q) / alpha;
    from_oklab([ch(0), ch(1), ch(2)], alpha)
}

impl From<C> for Hsla {
    fn from(c: C) -> Hsla {
        Rgba { r: c.r, g: c.g, b: c.b, a: c.a }.into()
    }
}

/// The tokens the app draws with (names as in devbench.css without the leading `--`).
#[derive(Clone, Debug)]
pub struct Tokens {
    pub dark: bool,
    pub background: Hsla,
    pub foreground: Hsla,
    pub card: Hsla,
    pub popover: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub secondary: Hsla,
    pub secondary_foreground: Hsla,
    pub muted: Hsla,
    pub muted_foreground: Hsla,
    pub accent: Hsla,
    pub border: Hsla,
    pub input: Hsla,
    pub ring: Hsla,
    pub destructive: Hsla,
    pub destructive_foreground: Hsla,
    pub success: Hsla,
    pub success_foreground: Hsla,
    pub warning: Hsla,
    pub warning_foreground: Hsla,
    pub info: Hsla,
    pub sidebar: Hsla,
    pub sidebar_foreground: Hsla,
    pub sidebar_muted_foreground: Hsla,
    pub sidebar_control_surface: Hsla,
    pub sidebar_row_hover: Hsla,
    pub sidebar_row_active: Hsla,
    pub sidebar_border: Hsla,
    pub sidebar_icon: Hsla,
    pub toolbar_border: Hsla,
    pub toolbar_control: Hsla,
    pub toolbar_control_hover: Hsla,
    pub scrollbar_thumb: Hsla,
    pub placeholder: Hsla,
}

impl Global for Tokens {}

impl Tokens {
    pub fn light() -> Self {
        let fg = oklch(21., 0.006, 285.885);
        let muted_fg = oklch(55.2, 0.016, 285.938);
        let bg = oklch(99.2, 0., 0.);
        let sidebar = oklch(98.5, 0., 0.);
        let border = oklch(92., 0.004, 286.32);
        let accent = oklch(96.7, 0.001, 286.375);
        Self {
            dark: false,
            background: bg.into(),
            foreground: fg.into(),
            card: WHITE.into(),
            popover: WHITE.into(),
            primary: oklch(48.8, 0.217, 264.).into(),
            primary_foreground: WHITE.into(),
            secondary: oklch(98.5, 0., 0.).into(),
            secondary_foreground: oklch(27.4, 0.006, 286.033).into(),
            muted: oklch(98.5, 0., 0.).into(),
            muted_foreground: muted_fg.into(),
            accent: accent.into(),
            border: border.into(),
            input: oklch(87.1, 0.006, 286.286).into(),
            ring: oklch(48.8, 0.217, 264.).into(),
            destructive: oklch(63.7, 0.237, 25.331).into(),
            destructive_foreground: oklch(50.5, 0.213, 27.518).into(),
            success: oklch(69.6, 0.17, 162.48).into(),
            success_foreground: oklch(50.8, 0.118, 165.612).into(),
            warning: oklch(76.9, 0.188, 70.08).into(),
            warning_foreground: oklch(55.5, 0.163, 48.998).into(),
            info: oklch(62.3, 0.214, 259.815).into(),
            sidebar: sidebar.into(),
            sidebar_foreground: fg.into(),
            sidebar_muted_foreground: muted_fg.into(),
            sidebar_control_surface: accent.into(),
            sidebar_row_hover: bg.into(),
            sidebar_row_active: WHITE.into(),
            sidebar_border: border.into(),
            sidebar_icon: mix_srgb(muted_fg, 0.85, sidebar).into(),
            toolbar_border: border.into(),
            toolbar_control: WHITE.into(),
            toolbar_control_hover: accent.into(),
            scrollbar_thumb: hex(0xd9d9d9).into(),
            placeholder: muted_fg.into(),
        }
    }

    pub fn dark() -> Self {
        let fg = oklch(97., 0., 0.);
        let muted_fg = oklch(70.8, 0., 0.);
        let surface = mix_srgb(oklch(14.5, 0., 0.), 0.97, WHITE);
        let w = |p: f32| mix_oklab(WHITE, p, TRANSPARENT);
        Self {
            dark: true,
            background: BLACK.into(),
            foreground: fg.into(),
            card: surface.into(),
            popover: surface.into(),
            primary: oklch(57.1, 0.21, 264.).into(),
            primary_foreground: WHITE.into(),
            secondary: w(0.03).into(),
            secondary_foreground: fg.into(),
            muted: w(0.03).into(),
            muted_foreground: muted_fg.into(),
            accent: w(0.04).into(),
            border: w(0.08).into(),
            input: w(0.11).into(),
            ring: oklch(57.1, 0.21, 264.).into(),
            destructive: mix_srgb(oklch(63.7, 0.237, 25.331), 0.9, WHITE).into(),
            destructive_foreground: oklch(70.4, 0.191, 22.216).into(),
            success: oklch(69.6, 0.17, 162.48).into(),
            success_foreground: oklch(76.5, 0.177, 163.223).into(),
            warning: oklch(76.9, 0.188, 70.08).into(),
            warning_foreground: oklch(82.8, 0.189, 84.429).into(),
            info: oklch(62.3, 0.214, 259.815).into(),
            sidebar: surface.into(),
            sidebar_foreground: fg.into(),
            sidebar_muted_foreground: muted_fg.into(),
            sidebar_control_surface: w(0.03).into(),
            sidebar_row_hover: w(0.04).into(),
            sidebar_row_active: w(0.04).into(),
            sidebar_border: w(0.08).into(),
            sidebar_icon: mix_srgb(muted_fg, 0.85, surface).into(),
            toolbar_border: w(0.08).into(),
            toolbar_control: surface.into(),
            toolbar_control_hover: w(0.04).into(),
            scrollbar_thumb: C { r: 1., g: 1., b: 1., a: 0x5c as f32 / 255. }.into(),
            placeholder: muted_fg.into(),
        }
    }

    /// Tokens for the settings: appearance mode, then the theme for that appearance (themeHalves win over themeId);
    /// "default" keeps DevBench's standard palette. Mapping as in devbench.css html[data-theme-id].
    pub fn for_settings(s: &mindpalace_core::settings::Settings, system: WindowAppearance) -> Self {
        let base = Self::for_appearance(s.theme(), system);
        let dark = base.dark;
        let (hl, hd) = s.theme_halves();
        let id = if dark { hd } else { hl }.unwrap_or_else(|| s.theme_id().to_string());
        match crate::appearance::theme_colors(&id, dark) {
            Some(c) => base.with_theme(c),
            None => base,
        }
    }

    fn with_theme(mut self, c: &serde_json::Value) -> Self {
        let get = |k: &str| c.get(k).and_then(|v| v.as_str()).and_then(css).map(Hsla::from);
        macro_rules! set {
            ($field:ident, $key:expr) => {
                if let Some(v) = get($key) {
                    self.$field = v;
                }
            };
        }
        set!(background, "canvas");
        set!(foreground, "text");
        set!(card, "surface");
        set!(popover, "surfaceOverlay");
        set!(primary, "messageAction");
        set!(primary_foreground, "messageActionForeground");
        set!(secondary, "secondary");
        set!(secondary_foreground, "secondaryForeground");
        set!(muted, "muted");
        set!(muted_foreground, "mutedForeground");
        set!(placeholder, "placeholder");
        set!(accent, "accentSurface");
        set!(border, "border");
        set!(input, "input");
        set!(ring, "focus");
        set!(destructive, "error");
        set!(destructive_foreground, "errorForeground");
        set!(warning, "warning");
        set!(warning_foreground, "warningForeground");
        set!(sidebar, "sidebar");
        set!(sidebar_foreground, "sidebarForeground");
        set!(sidebar_muted_foreground, "sidebarMutedForeground");
        set!(sidebar_control_surface, "sidebarControlSurface");
        set!(sidebar_row_hover, "sidebarRowHover");
        set!(sidebar_row_active, "sidebarRowActive");
        set!(sidebar_border, "sidebarBorder");
        set!(toolbar_border, "toolbarBorder");
        set!(toolbar_control, "toolbarControl");
        set!(toolbar_control_hover, "toolbarControlHover");
        // --sidebar-icon-color: muted sidebar text mixed 85% into the sidebar
        let m: C = Rgba::from(self.sidebar_muted_foreground).into_c();
        let sb: C = Rgba::from(self.sidebar).into_c();
        self.sidebar_icon = mix_srgb(m, 0.85, sb).into();
        self
    }

    pub fn for_appearance(mode: mindpalace_core::settings::ThemeMode, system: WindowAppearance) -> Self {
        use mindpalace_core::settings::ThemeMode::*;
        let dark = match mode {
            Light => false,
            Dark => true,
            System => matches!(system, WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        if dark { Self::dark() } else { Self::light() }
    }
}

trait IntoC {
    fn into_c(self) -> C;
}
impl IntoC for Rgba {
    fn into_c(self) -> C {
        C { r: self.r, g: self.g, b: self.b, a: self.a }
    }
}

pub trait ActiveTokens {
    fn tokens(&self) -> &Tokens;
}

impl ActiveTokens for App {
    fn tokens(&self) -> &Tokens {
        self.global::<Tokens>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb8(c: C) -> [u8; 3] {
        [(c.r * 255.).round() as u8, (c.g * 255.).round() as u8, (c.b * 255.).round() as u8]
    }

    #[test]
    fn oklch_matches_browser() {
        // Values rendered by Chromium (canvas) in the Electron app.
        let near = |c: C, e: [u8; 3]| {
            let p = rgb8(c);
            assert!((0..3).all(|i| (p[i] as i32 - e[i] as i32).abs() <= 1), "{p:?} != {e:?}");
        };
        near(oklch(48.8, 0.217, 264.), [27, 78, 216]);
        near(oklch(92., 0.004, 286.32), [228, 228, 231]);
        near(oklch(21., 0.006, 285.885), [24, 24, 27]);
        near(oklch(98.5, 0., 0.), [250, 250, 250]);
        near(mix_srgb(oklch(55.2, 0.016, 285.938), 0.85, oklch(98.5, 0., 0.)), [133, 134, 142]);
        assert_eq!(rgb8(oklch(100., 0., 0.)), [255, 255, 255]);
    }

    #[test]
    fn mix_with_transparent_keeps_color() {
        let c = mix_oklab(WHITE, 0.08, TRANSPARENT);
        assert!((c.a - 0.08).abs() < 1e-4);
        assert_eq!(rgb8(c), [255, 255, 255]);
    }
}

/// Parses the CSS colors used in theme data: `oklch(L C H)` (L as 0..1 or percent), `#rgb`, `#rrggbb`.
pub fn css(s: &str) -> Option<C> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        return Some(match h.len() {
            3 => hex(((v >> 8) & 0xf) * 0x110000 + ((v >> 4) & 0xf) * 0x1100 + (v & 0xf) * 0x11),
            6 => hex(v),
            8 => C { a: (v & 0xff) as f32 / 255., ..hex(v >> 8) },
            _ => return None,
        });
    }
    let inner = s.strip_prefix("oklch(")?.strip_suffix(')')?;
    let mut parts = inner.split_whitespace();
    let l = parts.next()?;
    let l = match l.strip_suffix('%') {
        Some(p) => p.parse::<f32>().ok()?,
        None => l.parse::<f32>().ok()? * 100.,
    };
    let c = parts.next()?.parse::<f32>().ok()?;
    let h = parts.next().map(|h| h.trim_end_matches("deg")).and_then(|h| h.parse::<f32>().ok()).unwrap_or(0.);
    Some(oklch(l, c, h))
}

impl C {
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", (self.r * 255.).round() as u8, (self.g * 255.).round() as u8, (self.b * 255.).round() as u8)
    }
}
