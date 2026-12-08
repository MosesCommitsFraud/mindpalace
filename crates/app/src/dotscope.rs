//! Hex's Dot scope in GPUI: the simulation and a CPU port of its shader live in the `mindpalace-dotscope` crate;
//! this module turns their frames into elements:
//! - `strip`: progress as a dot matrix (long bars twinkle, short ones rest), `meter` a static one with a marker;
//! - `working`: Hex's Processing look (the braid turning, light flowing through it) for AI pending states;
//! - `glyph`: small static dot-matrix pictures for empty states;
//! - `bubble`: the recording plate (later the dictation indicator).
//!
//! With the dot style off (Settings › Darstellung › Punktmatrix-Stil, the default) every one of these switches to
//! its plain Linear-like counterpart right here: thin rounded bars, a line spinner, Lucide line icons, a 1px frame,
//! a level-bar plate. Nothing is rasterized then.
//!
//! Every frame is shaded into a small BGRA image at device resolution and painted as an image sprite. Elements
//! only animate while they are painted: each paint asks for the next frame, so anything scrolled away or closed
//! costs nothing, and with reduce motion (or nothing to animate) the frame is static and reused.

use crate::theme::Tokens;
use gpui_kit::*;
use mindpalace_dotscope::fx::{self, Fx, Glyph};
use mindpalace_dotscope::raster::{self, Frame, Look, Rgb};
use mindpalace_dotscope::sim::{self, Processing, Scope, Stage, Tuning};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

static DOTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the dot-matrix style is on (UiPrefs::dot_style; off by default).
pub fn enabled() -> bool {
    DOTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Switches the style for every window; callers refresh the windows. `MINDPALACE_DEBUG_DOTS=1|0` overrides it.
pub fn set_enabled(on: bool) {
    let on = match std::env::var("MINDPALACE_DEBUG_DOTS").ok().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => on,
    };
    DOTS.store(on, std::sync::atomic::Ordering::Relaxed);
}

thread_local! {
    static BARS: RefCell<HashMap<String, (f32, f32)>> = RefCell::new(HashMap::new());
    static EPOCH: Instant = Instant::now();
    static TICK_PENDING: Cell<bool> = const { Cell::new(false) };
    static STRIPS: RefCell<HashMap<String, StripState>> = RefCell::new(HashMap::new());
    static FIELDS: RefCell<HashMap<String, FieldState>> = RefCell::new(HashMap::new());
    static GLYPHS: RefCell<HashMap<(usize, usize, usize, bool), Arc<RenderImage>>> = RefCell::new(HashMap::new());
    static BUBBLE: RefCell<Option<FieldState>> = const { RefCell::new(None) };
}

fn now() -> f32 {
    EPOCH.with(|e| e.elapsed().as_secs_f32())
}

/// Redraws the window after `ms` (one pending tick at a time), for the strips' slow light.
fn tick(window: &Window, cx: &App, ms: u64) {
    if TICK_PENDING.with(|p| p.replace(true)) {
        return;
    }
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            TICK_PENDING.with(|p| p.set(false));
            cx.update(|window, _| window.refresh()).ok();
        })
        .detach();
}

fn rgb(c: Hsla) -> Rgb {
    let c = Rgba::from(c);
    [c.r, c.g, c.b]
}

fn bgra_image(w: usize, h: usize, bytes: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buf = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(w as u32, h as u32, bytes)?;
    Some(Arc::new(RenderImage::new(SmallVec::from_elem(image::Frame::new(buf), 1))))
}

/// Paints `img` (w×h device pixels) with its top-left corner on the device pixel at or before `origin`.
fn paint(window: &mut Window, origin: Point<Pixels>, w: usize, h: usize, img: Arc<RenderImage>) {
    let s = window.scale_factor();
    let o = point(px((f32::from(origin.x) * s).round() / s), px((f32::from(origin.y) * s).round() / s));
    let b = Bounds::new(o, size(px(w as f32 / s), px(h as f32 / s)));
    window.paint_image(b, b, Corners::default(), img, 0, false).ok();
}

/// Dots in the foreground colour on the page, a dimmer base for resting dots.
fn page_look(t: &Tokens) -> Look {
    let core = rgb(t.foreground);
    let muted = rgb(t.muted_foreground);
    let base = [0, 1, 2].map(|i| muted[i] + (core[i] - muted[i]) * if t.dark { 0.55 } else { 0.6 });
    Look { dark: t.dark, base, core, plate: [0.0; 4], rim: [0.0; 4], shadow: [0.0; 4] }
}

/// The effect of long progress bars: `MINDPALACE_DEBUG_STRIP=twinkle|breathe|flicker|comet|wave|static`, else
/// Twinkle.
fn long_fx() -> Fx {
    thread_local! {
        static FX: Fx = std::env::var("MINDPALACE_DEBUG_STRIP").ok().and_then(|s| Fx::parse(&s)).unwrap_or_default();
    }
    FX.with(|f| *f)
}

// ---------------------------------------------------------------- strips

struct StripState {
    shown: f32,
    last: f32,
    img: Option<Arc<RenderImage>>,
    /// What `img` shows, so a still frame is reused instead of shaded again.
    sig: (usize, usize, u32, u32, u32),
    buf: Vec<u8>,
    dots: Vec<[f32; 2]>,
    light: Vec<f32>,
    bloom: Vec<f32>,
}

/// Progress `frac` as `rows` rows of dots, `pitch_pt` apart (rounded to whole device pixels). Bars of two or more
/// rows (the long ones) twinkle calmly; one-row bars rest. A new value eases in. `key` keys the eased value, so it
/// must be stable for the same bar.
pub fn strip(key: impl Into<String>, frac: f32, rows: usize, pitch_pt: f32, t: &Tokens) -> AnyElement {
    if !enabled() {
        let thick = if rows >= 2 { 4. } else { 3. };
        return plain_bar(key.into(), frac, None, pitch_pt * (rows as f32 + 2.4), thick, t).into_any_element();
    }
    let fx = if rows >= 2 { long_fx() } else { Fx::Static };
    strip_fx(key.into(), frac, rows, pitch_pt, fx, None, t).into_any_element()
}

/// A static dot meter (settings: usage limits): `frac` lit, and an optional `marker` column (0..1) lit across all
/// rows, e.g. where the pace says one should be.
pub fn meter(key: impl Into<String>, frac: f32, marker: Option<f32>, t: &Tokens) -> AnyElement {
    if !enabled() {
        return plain_bar(key.into(), frac, marker, 3.2 * 5.4, 4., t).into_any_element();
    }
    strip_fx(key.into(), frac, 3, 3.2, Fx::Static, marker, t).into_any_element()
}

/// The plain bar (dot style off): a `thick` px rounded track with the fill easing to a new value (Linear), in a box
/// `height` px tall; `marker` a thin tick across it. Two quads, no image.
fn plain_bar(key: String, frac: f32, marker: Option<f32>, height: f32, thick: f32, t: &Tokens) -> impl IntoElement {
    let frac = frac.clamp(0.0, 1.0);
    let track = crate::ui::a(t.foreground, if t.dark { 0.12 } else { 0.08 });
    let ink = crate::ui::a(t.foreground, if t.dark { 0.88 } else { 0.82 });
    let tick_c = t.foreground;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let motion = !cx.reduce_motion();
            let time = now();
            let shown = BARS.with(|m| {
                let mut m = m.borrow_mut();
                let st = m.entry(key.clone()).or_insert((frac, time));
                let dt = (time - st.1).clamp(0.0, 0.25);
                st.1 = time;
                if motion {
                    st.0 += (frac - st.0) * (1.0 - (-dt / 0.16).exp());
                    if (st.0 - frac).abs() < 0.001 {
                        st.0 = frac;
                    }
                } else {
                    st.0 = frac;
                }
                st.0
            });
            let w = f32::from(bounds.size.width);
            let (x, y) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y) + (f32::from(bounds.size.height) - thick) / 2.0);
            let r = px(thick / 2.0);
            window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(w), px(thick))), track).corner_radii(r));
            if shown > 0.0 {
                let fw = (w * shown).max(thick);
                window.paint_quad(fill(Bounds::new(point(px(x), px(y)), size(px(fw), px(thick))), ink).corner_radii(r));
            }
            if let Some(mk) = marker {
                let mx = x + w * mk.clamp(0.0, 1.0) - 0.75;
                window.paint_quad(fill(Bounds::new(point(px(mx), px(y - 3.0)), size(px(1.5), px(thick + 6.0))), tick_c).corner_radii(px(0.75)));
            }
            if shown != frac {
                window.request_animation_frame();
            }
        },
    )
    .w_full()
    .h(px(height))
}

/// A line spinner (dot style off): a faint ring and a quarter arc turning, `size_pt` across.
pub fn spinner(size_pt: f32, t: &Tokens) -> impl IntoElement {
    let fg = t.foreground;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let still = cx.reduce_motion();
            let rot = if still { -1.2 } else { now() * std::f32::consts::TAU * 1.1 };
            paint_spinner(window, bounds.center(), size_pt, fg, rot);
            if !still {
                window.request_animation_frame();
            }
        },
    )
    .flex_shrink_0()
    .size(px(size_pt))
}

fn paint_spinner(window: &mut Window, c: Point<Pixels>, size_pt: f32, color: Hsla, rot: f32) {
    let stroke = (size_pt / 8.0).max(1.5);
    let r = size_pt / 2.0 - stroke / 2.0;
    let (cx_, cy_) = (f32::from(c.x), f32::from(c.y));
    let mut arc = |a0: f32, a1: f32, col: Hsla| {
        let n = ((a1 - a0).abs() / 0.12).ceil().max(2.0) as usize;
        let mut pb = PathBuilder::stroke(px(stroke));
        for i in 0..=n {
            let ang = a0 + (a1 - a0) * i as f32 / n as f32;
            let p = point(px(cx_ + r * ang.cos()), px(cy_ + r * ang.sin()));
            if i == 0 { pb.move_to(p) } else { pb.line_to(p) }
        }
        if let Ok(path) = pb.build() {
            window.paint_path(path, col);
        }
    };
    arc(0.0, std::f32::consts::TAU, Hsla { a: color.a * 0.16, ..color });
    arc(rot, rot + std::f32::consts::TAU * 0.27, color);
}

fn strip_fx(key: String, frac: f32, rows: usize, pitch_pt: f32, fx: Fx, marker: Option<f32>, t: &Tokens) -> impl IntoElement {
    let look = page_look(t);
    let frac = frac.clamp(0.0, 1.0);
    let floor = if t.dark { 0.12 } else { 0.09 };
    // light mode: a dark "glow" on white reads as a smudge, so almost none
    let bloom_k = if t.dark { 0.12 } else { 0.02 };
    let pad_pt = pitch_pt * 1.2;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let s = window.scale_factor();
            let w = (f32::from(bounds.size.width) * s).round().max(1.0) as usize;
            let h = (f32::from(bounds.size.height) * s).round().max(1.0) as usize;
            // at least 4 device px: closer dots merge into a mesh
            let pitch = (pitch_pt * s).round().max(4.0) as usize;
            let p = pitch as f32;
            let columns = ((w as f32 - p) / p).floor().max(0.0) as usize + 1;
            let x0 = ((w as f32 - (columns as f32 - 1.0) * p) / 2.0).floor() + 0.5;
            let y0 = ((h as f32 - (rows as f32 - 1.0) * p) / 2.0).floor() + 0.5;
            let motion = !cx.reduce_motion();
            let time = now();
            STRIPS.with(|m| {
                let mut m = m.borrow_mut();
                // a new bar starts at its value: no fill-in on first show, so a page that glides in does not
                // re-rasterize its bars every frame
                let st = m.entry(key.clone()).or_insert_with(|| StripState {
                    shown: frac,
                    last: time,
                    img: None,
                    sig: (0, 0, 0, 0, 0),
                    buf: Vec::new(),
                    dots: Vec::new(),
                    light: Vec::new(),
                    bloom: Vec::new(),
                });
                let dt = (time - st.last).clamp(0.0, 0.25);
                st.last = time;
                if motion {
                    st.shown += (frac - st.shown) * (1.0 - (-dt / 0.22).exp());
                    if (st.shown - frac).abs() < 0.001 {
                        st.shown = frac;
                    }
                } else {
                    st.shown = frac;
                }
                let lit_cols = st.shown * columns as f32;
                let animating = motion && fx.animates() && lit_cols > 0.05;
                let effect = if animating { fx } else { Fx::Static };
                let sig = (
                    w,
                    h,
                    st.shown.to_bits(),
                    (look.core[0] * 1000.0) as u32 * 2 + look.dark as u32,
                    if animating { time.to_bits() } else { marker.map_or(u32::MAX, f32::to_bits) },
                );
                if st.img.is_none() || st.sig != sig {
                    fx::strip(effect, columns, rows, lit_cols, time, &mut st.dots, &mut st.light);
                    if let Some(m) = marker {
                        let i = ((m.clamp(0.0, 1.0) * columns as f32) as usize).min(columns.saturating_sub(1));
                        for j in 0..rows {
                            st.dots[j * columns + i] = [1.0, 1.0];
                        }
                    }
                    st.bloom.clear();
                    let light = &st.light;
                    st.bloom.extend((0..w).map(|x| {
                        let c = (x as f32 + 0.5 - x0) / p;
                        let i0 = c.floor().clamp(0.0, (columns - 1) as f32) as usize;
                        let i1 = (i0 + 1).min(columns - 1);
                        let k = (c - i0 as f32).clamp(0.0, 1.0);
                        bloom_k * (light[i0] * (1.0 - k) + light[i1] * k)
                    }));
                    st.buf.resize(w * h * 4, 0);
                    raster::strip(Frame { w, h, out: &mut st.buf }, columns, rows, pitch, x0, y0, &st.dots, &st.bloom, floor, &look);
                    if let Some(img) = bgra_image(w, h, st.buf.clone())
                        && let Some(old) = st.img.replace(img)
                    {
                        window.drop_image(old).ok();
                    }
                    st.sig = sig;
                }
                if let Some(img) = st.img.clone() {
                    paint(window, bounds.origin, w, h, img);
                }
                if animating || (st.shown - frac).abs() > 0.0 {
                    // the slow effects look the same at 20 fps and cost a third less
                    let slow = animating && matches!(fx, Fx::Twinkle | Fx::Breathe | Fx::Braid | Fx::Moire | Fx::Ripple) && st.shown == frac;
                    tick(window, cx, if slow { 50 } else { 33 });
                }
            });
        },
    )
    .w_full()
    .h(px(rows as f32 * pitch_pt + 2.0 * pad_pt))
}

// ---------------------------------------------------------------- live fields (processing, recording)

struct FieldState {
    scope: Scope,
    last: f32,
    start: f32,
    buf: Vec<u8>,
    img: Option<Arc<RenderImage>>,
}

impl FieldState {
    fn new(tuning: Tuning, time: f32) -> Self {
        Self { scope: Scope::new(tuning), last: time, start: time, buf: Vec::new(), img: None }
    }
}

/// Shades one frame of `st`'s scope into an image and paints it centred in `bounds` (odd device sizes, so the
/// field's middle and with an odd number of columns and rows every dot centre sits on a pixel centre).
#[allow(clippy::too_many_arguments)]
fn paint_field(st: &mut FieldState, stage: Stage, loudness: f32, tuning: &Tuning, look: Look, k: f32, dots_only: bool, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
    let s = window.scale_factor();
    let mut w = (f32::from(bounds.size.width) * s).round() as usize;
    let mut h = (f32::from(bounds.size.height) * s).round() as usize;
    w -= 1 - w % 2;
    h -= 1 - h % 2;
    let time = now();
    let dt = (time - st.last).clamp(0.0, 0.1);
    st.last = time;
    st.scope.advance(dt, sim::Frame { stage, visible: true, loudness, reduce_motion: cx.reduce_motion() });
    let pose = st.scope.pose();
    st.buf.resize(w * h * 4, 0);
    raster::plate(
        Frame { w, h, out: &mut st.buf },
        st.scope.dots(),
        st.scope.columns(),
        st.scope.rows(),
        tuning.spacing,
        &pose,
        &look,
        k,
        w as f32 / 2.0,
        h as f32 / 2.0,
        dots_only,
    );
    if let Some(img) = bgra_image(w, h, st.buf.clone()) {
        if let Some(old) = st.img.replace(img.clone()) {
            window.drop_image(old).ok();
        }
        paint(window, bounds.origin, w, h, img);
    }
}

/// The working field's tuning: a small Hex scope (25×5 dots) whose plate is only as wide as the field.
fn working_tuning() -> Tuning {
    Tuning { columns: 25.0, rows: 5.0, width: 66.0, processing_width: 66.0, height: 15.0, processing: Processing::Flow, ..Tuning::default() }
}

/// An AI request is running: Hex's Processing look on the page (no plate): the braid turns while light flows
/// through it, and it grows in from the middle when it appears. `key` keeps its state while it stays on screen.
pub fn working(key: impl Into<String>, t: &Tokens) -> AnyElement {
    if !enabled() {
        return spinner(14., t).into_any_element();
    }
    working_with(key.into(), working_tuning(), 3.2, page_look(t)).into_any_element()
}

/// The same Processing look as a small square (7×5 dots), to sit inside a button (send, while the AI works).
pub fn working_mini(key: impl Into<String>, t: &Tokens) -> AnyElement {
    if !enabled() {
        return spinner(14., t).into_any_element();
    }
    let tuning = Tuning { columns: 7.0, rows: 5.0, width: 20.0, processing_width: 20.0, height: 15.0, processing: Processing::Flow, ..Tuning::default() };
    working_with(key.into(), tuning, 2.6, page_look(t)).into_any_element()
}

fn working_with(key: String, tuning: Tuning, pitch_pt: f32, look: Look) -> impl IntoElement {
    let zoom = pitch_pt / tuning.spacing;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let s = window.scale_factor();
            let k = (pitch_pt * s).round().max(4.0) / tuning.spacing;
            let time = now();
            FIELDS.with(|m| {
                let mut m = m.borrow_mut();
                let st = m.entry(key.clone()).or_insert_with(|| FieldState::new(tuning, time));
                // gone for a while: start over, so it grows in again
                if time - st.last > 0.5 {
                    *st = FieldState::new(tuning, time);
                }
                paint_field(st, Stage::Processing, -120.0, &tuning, look, k, true, bounds, window, cx);
            });
            if !cx.reduce_motion() {
                window.request_animation_frame();
            }
        },
    )
    .flex_shrink_0()
    .w(px((tuning.width + 4.0) * zoom))
    .h(px((tuning.height + 2.0) * zoom))
}

/// The plate's size in points before the `zoom`: Hex's 112×26 plate plus room for its shadow.
const PLATE_ROOM: (f32, f32) = (112.0 + 36.0, 26.0 + 36.0);

/// Hex's recording plate, `zoom` times its size, driven by Hex's synthetic voice (`demo_level`) until real
/// microphone levels arrive. Animates every frame while painted.
pub fn bubble(zoom: f32) -> AnyElement {
    if !enabled() {
        return level_plate(zoom, || (Stage::Recording, sim::demo_loudness(now()))).into_any_element();
    }
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let tuning = Tuning::default();
            // whole device pixels per dot pitch, so all dots are the same pixels
            let k = (tuning.spacing * zoom * window.scale_factor()).round().max(3.0) / tuning.spacing;
            let time = now();
            BUBBLE.with(|b| {
                let mut b = b.borrow_mut();
                let st = b.get_or_insert_with(|| FieldState::new(tuning, time));
                let loudness = sim::demo_loudness(time - st.start);
                let look = Look::hud(st.scope.pose().cool);
                paint_field(st, Stage::Recording, loudness, &tuning, look, k, false, bounds, window, cx);
            });
            if !cx.reduce_motion() {
                window.request_animation_frame();
            }
        },
    )
    .w(px(PLATE_ROOM.0 * zoom))
    .h(px(PLATE_ROOM.1 * zoom))
    .into_any_element()
}

/// The dictation plate with the dot style off: a small dark pill with level bars following the voice, a spinner
/// while transcribing, gone when done. `read` gives the stage and the loudness (dBFS) each frame.
fn level_plate(zoom: f32, read: impl Fn() -> (Stage, f32) + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (stage, db) = read();
            if matches!(stage, Stage::Done | Stage::Failed) {
                return;
            }
            let (pw, ph) = (60.0 * zoom, 22.0 * zoom);
            let c = bounds.center();
            let (x0, y0) = (f32::from(c.x) - pw / 2.0, f32::from(c.y) - ph / 2.0);
            let plate = Bounds::new(point(px(x0), px(y0)), size(px(pw), px(ph)));
            window.paint_quad(
                fill(plate, hsla(0., 0., 0.09, 0.94)).corner_radii(px(ph / 2.0)).border_widths(px(1.)).border_color(hsla(0., 0., 1., 0.1)),
            );
            if stage == Stage::Processing {
                paint_spinner(window, c, 11.0 * zoom, hsla(0., 0., 1., 0.9), now() * std::f32::consts::TAU * 1.1);
            } else {
                let level = ((db + 60.0) / 45.0).clamp(0.0, 1.0);
                let n = 9;
                let (bw, gap) = (2.0 * zoom, 2.6 * zoom);
                let total = n as f32 * bw + (n - 1) as f32 * gap;
                let time = now();
                for i in 0..n {
                    let wobble = 0.45 + 0.55 * (time * 7.0 + i as f32 * 0.9).sin().abs();
                    let centre = 1.0 - ((i as f32 - (n - 1) as f32 / 2.0).abs() / n as f32);
                    let h = (bw).max(ph * 0.62 * level * wobble * centre);
                    let x = f32::from(c.x) - total / 2.0 + i as f32 * (bw + gap);
                    let q = Bounds::new(point(px(x), px(f32::from(c.y) - h / 2.0)), size(px(bw), px(h)));
                    window.paint_quad(fill(q, hsla(0., 0., 1., 0.9)).corner_radii(px(bw / 2.0)));
                }
            }
            window.request_animation_frame();
        },
    )
    .w(px(PLATE_ROOM.0 * zoom))
    .h(px(PLATE_ROOM.1 * zoom))
}

/// What a live bubble shows: written by dictation (mic level, stage), read by the bubble every frame.
pub struct LiveScope {
    /// f32 bits: microphone loudness in dBFS
    loudness: std::sync::atomic::AtomicU32,
    /// 0 recording, 1 processing, 2 done, 3 failed
    stage: std::sync::atomic::AtomicU8,
    /// bumped per recording: a new recording restarts the plate (it grows in again)
    generation: std::sync::atomic::AtomicU32,
}

impl Default for LiveScope {
    fn default() -> Self {
        Self { loudness: std::sync::atomic::AtomicU32::new((-120f32).to_bits()), stage: Default::default(), generation: Default::default() }
    }
}

impl LiveScope {
    pub fn set_loudness(&self, db: f32) {
        self.loudness.store(db.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
    pub fn set_stage(&self, stage: Stage) {
        let v = match stage {
            Stage::Recording => 0,
            Stage::Processing => 1,
            Stage::Done => 2,
            Stage::Failed => 3,
        };
        self.stage.store(v, std::sync::atomic::Ordering::Relaxed);
    }
    /// A new recording: the plate starts over.
    pub fn restart(&self) {
        self.generation.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.set_stage(Stage::Recording);
        self.set_loudness(-120.0);
    }
    fn read(&self) -> (Stage, f32, u32) {
        use std::sync::atomic::Ordering::Relaxed;
        let stage = match self.stage.load(Relaxed) {
            1 => Stage::Processing,
            2 => Stage::Done,
            3 => Stage::Failed,
            _ => Stage::Recording,
        };
        (stage, f32::from_bits(self.loudness.load(Relaxed)), self.generation.load(Relaxed))
    }
}

thread_local! {
    static LIVE: RefCell<Option<(u32, FieldState)>> = const { RefCell::new(None) };
}

/// Hex's recording plate driven by the real microphone (`live`): Recording follows the voice, Processing is the
/// Flow look while transcribing, Done/Failed collapse it. Animates every frame while painted.
pub fn live_bubble(zoom: f32, live: Arc<LiveScope>) -> AnyElement {
    if !enabled() {
        return level_plate(zoom, move || {
            let (stage, db, _) = live.read();
            (stage, db)
        })
        .into_any_element();
    }
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let tuning = Tuning::default();
            let k = (tuning.spacing * zoom * window.scale_factor()).round().max(3.0) / tuning.spacing;
            let time = now();
            let (stage, loudness, generation) = live.read();
            LIVE.with(|b| {
                let mut b = b.borrow_mut();
                if b.as_ref().is_none_or(|(g, _)| *g != generation) {
                    *b = Some((generation, FieldState::new(tuning, time)));
                }
                let (_, st) = b.as_mut().expect("set above");
                let look = Look::hud(st.scope.pose().cool);
                paint_field(st, stage, loudness, &tuning, look, k, false, bounds, window, cx);
            });
            window.request_animation_frame();
        },
    )
    .w(px(PLATE_ROOM.0 * zoom))
    .h(px(PLATE_ROOM.1 * zoom))
    .into_any_element()
}

// ---------------------------------------------------------------- glyphs

/// Which picture an empty state shows.
#[derive(Clone, Copy)]
pub enum EmptyGlyph {
    Note,
    Search,
    Trash,
    Archive,
}

/// A small static dot-matrix picture for an empty state: dim lit dots over a faint grid.
pub fn glyph(kind: EmptyGlyph, t: &Tokens) -> AnyElement {
    if !enabled() {
        let name = match kind {
            EmptyGlyph::Note => "file-text",
            EmptyGlyph::Search => "search",
            EmptyGlyph::Trash => "trash-2",
            EmptyGlyph::Archive => "archive",
        };
        return div().mb_2().child(crate::ui::lucide(name).size(px(36.)).text_color(crate::ui::a(t.muted_foreground, 0.6))).into_any_element();
    }
    // plays the reveal once when the glyph appears; the id is per picture
    let t = t.clone();
    div().mb_2().with_animation(
        ("glyph-reveal", kind as usize),
        Animation::new(crate::ui::anim_ms(950)).with_easing(ease_out_quint()),
        move |el, d| el.child(glyph_at(kind, d, 4.8, 0.55, &t)),
    )
    .into_any_element()
}

fn glyph_at(kind: EmptyGlyph, reveal: f32, pitch_pt: f32, level: f32, t: &Tokens) -> impl IntoElement {
    #[allow(non_snake_case)]
    let PITCH_PT: f32 = pitch_pt;
    let g: &'static Glyph = match kind {
        EmptyGlyph::Note => &Glyph::NOTE,
        EmptyGlyph::Search => &Glyph::SEARCH,
        EmptyGlyph::Trash => &Glyph::TRASH,
        EmptyGlyph::Archive => &Glyph::ARCHIVE,
    };
    let look = page_look(t);
    let floor = if t.dark { 0.1 } else { 0.08 };
    let (cols, rows) = (g.columns(), g.rows());
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let s = window.scale_factor();
            let w = (f32::from(bounds.size.width) * s).round().max(1.0) as usize;
            let h = (f32::from(bounds.size.height) * s).round().max(1.0) as usize;
            let pitch = (PITCH_PT * s).round().max(3.0) as usize;
            let p = pitch as f32;
            let key = (g as *const Glyph as usize, w, h, look.dark);
            // a scan reveal while the glyph appears (`reveal` < 1, driven by the element's animation): cells light up
            // along a diagonal front with a phosphor head; at 1 the picture rests, cached
            if reveal < 1.0 && !cx.reduce_motion() {
                let x0 = ((w as f32 - (cols as f32 - 1.0) * p) / 2.0).floor() + 0.5;
                let y0 = ((h as f32 - (rows as f32 - 1.0) * p) / 2.0).floor() + 0.5;
                let front = reveal * 1.35;
                let span = (cols + rows) as f32;
                let mut dots = g.dots(level);
                for j in 0..rows {
                    for i in 0..cols {
                        let at = (i + j) as f32 / span;
                        let lit = ((front - at) / 0.18).clamp(0.0, 1.0);
                        let head = (-((front - at - 0.06) / 0.07).powi(2)).exp();
                        let dd = &mut dots[j * cols + i];
                        if dd[0] > 0.0 {
                            dd[0] = (dd[0] * lit + 0.45 * head * lit).min(1.0);
                            dd[1] = 0.7 + 0.3 * head;
                        }
                    }
                }
                let mut buf = vec![0u8; w * h * 4];
                raster::strip(Frame { w, h, out: &mut buf }, cols, rows, pitch, x0, y0, &dots, &[], floor, &look);
                if let Some(img) = bgra_image(w, h, buf) {
                    paint(window, bounds.origin, w, h, img);
                }
                return;
            }
            let img = GLYPHS.with(|m| {
                m.borrow_mut()
                    .entry(key)
                    .or_insert_with(|| {
                        let x0 = ((w as f32 - (cols as f32 - 1.0) * p) / 2.0).floor() + 0.5;
                        let y0 = ((h as f32 - (rows as f32 - 1.0) * p) / 2.0).floor() + 0.5;
                        let mut buf = vec![0u8; w * h * 4];
                        raster::strip(Frame { w, h, out: &mut buf }, cols, rows, pitch, x0, y0, &g.dots(level), &[], floor, &look);
                        bgra_image(w, h, buf).expect("buffer matches its size")
                    })
                    .clone()
            });
            paint(window, bounds.origin, w, h, img);
        },
    )
    .flex_shrink_0()
    .w(px(cols as f32 * PITCH_PT + PITCH_PT))
    .h(px(rows as f32 * PITCH_PT + PITCH_PT))
}

thread_local! {
    static ICON_IMGS: RefCell<HashMap<(String, usize, usize, bool), Arc<RenderImage>>> = RefCell::new(HashMap::new());
}

/// Grid of the title icons: 12×12 LED cells.
const ICON_N: usize = 12;
/// Cell pitch of the title icons (points; whole device pixels, at least 4 so the dots stay apart).
const ICON_PITCH_PT: f32 = 3.0;

/// A Lucide icon as an LED dot matrix in Hex's look (title-sized): the icon's ink decides which cells are lit and
/// how bright, lit dots grow and glow, the rest of the grid rests faint. Rendered at device pixels with the dot
/// rasterizer; lights up once along a diagonal scan when it appears (`key` changes with the page), then a cached
/// still image, no repaint.
pub fn icon_matrix(name: &str, key: impl Into<SharedString>, t: &Tokens) -> AnyElement {
    if !enabled() {
        // the plain title icon: the Lucide line icon at title size
        return crate::ui::lucide(name).size(px(26.)).flex_shrink_0().text_color(t.muted_foreground).into_any_element();
    }
    let t = t.clone();
    let name = name.to_string();
    let key: SharedString = key.into();
    div().flex_shrink_0().with_animation(
        SharedString::from(format!("icon-matrix-{key}-{name}")),
        Animation::new(crate::ui::anim_ms(650)).with_easing(ease_out_quint()),
        move |el, d| el.child(icon_matrix_at(&name, d, &t)),
    )
    .into_any_element()
}

fn icon_matrix_at(name: &str, reveal: f32, t: &Tokens) -> impl IntoElement {
    let n = ICON_N;
    let look = page_look(t);
    let floor = if t.dark { 0.11 } else { 0.09 };
    let name = name.to_string();
    let cov = crate::assets::icon_coverage(&name, n);
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let Some(cov) = cov.clone() else { return };
            let s = window.scale_factor();
            let w = (f32::from(bounds.size.width) * s).round().max(1.0) as usize;
            let h = (f32::from(bounds.size.height) * s).round().max(1.0) as usize;
            let pitch = (ICON_PITCH_PT * s).round().max(4.0) as usize;
            let p = pitch as f32;
            let x0 = ((w as f32 - (n as f32 - 1.0) * p) / 2.0).floor() + 0.5;
            let y0 = ((h as f32 - (n as f32 - 1.0) * p) / 2.0).floor() + 0.5;
            // power from ink coverage: strokes light fully, edges a little less; freshness gives lit dots their growth
            let dots_at = |front: Option<f32>| -> Vec<[f32; 2]> {
                (0..n * n)
                    .map(|k| {
                        let c = cov[k];
                        if c < 0.18 {
                            return [0.0, 0.0];
                        }
                        let mut power = 0.42 + 0.4 * (c * 1.6).min(1.0);
                        let mut fresh = 0.6;
                        if let Some(front) = front {
                            let (i, j) = (k % n, k / n);
                            let at = (i + j) as f32 / (2 * n) as f32;
                            let lit = ((front - at) / 0.18).clamp(0.0, 1.0);
                            let head = (-((front - at - 0.05) / 0.06).powi(2)).exp();
                            power = (power * lit + 0.4 * head * lit).min(1.0);
                            fresh = 0.75 + 0.25 * head;
                        }
                        [power, fresh]
                    })
                    .collect()
            };
            if reveal < 1.0 && !cx.reduce_motion() {
                let dots = dots_at(Some(reveal * 1.3));
                let mut buf = vec![0u8; w * h * 4];
                raster::strip(Frame { w, h, out: &mut buf }, n, n, pitch, x0, y0, &dots, &[], floor, &look);
                if let Some(img) = bgra_image(w, h, buf) {
                    paint(window, bounds.origin, w, h, img);
                }
                return;
            }
            let img = ICON_IMGS.with(|m| {
                m.borrow_mut()
                    .entry((name.clone(), w, h, look.dark))
                    .or_insert_with(|| {
                        let mut buf = vec![0u8; w * h * 4];
                        raster::strip(Frame { w, h, out: &mut buf }, n, n, pitch, x0, y0, &dots_at(None), &[], floor, &look);
                        bgra_image(w, h, buf).expect("buffer matches its size")
                    })
                    .clone()
            });
            paint(window, bounds.origin, w, h, img);
        },
    )
    .flex_shrink_0()
    .w(px(n as f32 * ICON_PITCH_PT + ICON_PITCH_PT))
    .h(px(n as f32 * ICON_PITCH_PT + ICON_PITCH_PT))
}

thread_local! {
    static DOT_FIELDS: RefCell<HashMap<(usize, usize, [u32; 4], u32, u32, u32), Arc<RenderImage>>> = RefCell::new(HashMap::new());
}

/// A resting grid of round dots filling the element (drop areas while dragging): `dot_pt` dot size, `pitch_pt`
/// spacing, `halo` > 0 adds a soft glow of that strength around every dot. Rendered once per size and look into
/// a cached image, so a big field is one sprite instead of thousands of quads.
/// A frame of dots along the edge of the element (a rounded rectangle with corner radius `radius_pt`), the inside
/// empty: drop areas while dragging. `glow` adds a soft halo to every dot. A few hundred quads at most.
pub fn dot_frame(color: Hsla, dot_pt: f32, pitch_pt: f32, radius_pt: f32, glow: Option<Hsla>) -> AnyElement {
    if !enabled() {
        // plain: a dashed 1px rounded frame, solid under the pointer (the lit variant comes with a glow)
        let f = div().absolute().inset_0().rounded(px(radius_pt)).border_1();
        return if glow.is_some() { f.border_color(Hsla { a: color.a * 0.6, ..color }) } else { f.border_dashed().border_color(color) }.into_any_element();
    }
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let inset = dot_pt / 2. + 1.;
            let (l, t, r, b) = (x0 + inset, y0 + inset, x0 + w - inset, y0 + h - inset);
            let rad = radius_pt.min((r - l) / 2.).min((b - t) / 2.).max(0.);
            let mut pts: Vec<(f32, f32)> = vec![];
            // straight edges, spaced evenly between the corners
            let mut edge = |ax: f32, ay: f32, bx: f32, by: f32| {
                let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
                let n = (len / pitch_pt).round().max(1.) as usize;
                for i in 0..n {
                    let k = i as f32 / n as f32;
                    pts.push((ax + (bx - ax) * k, ay + (by - ay) * k));
                }
            };
            edge(l + rad, t, r - rad, t);
            edge(r, t + rad, r, b - rad);
            edge(r - rad, b, l + rad, b);
            edge(l, b - rad, l, t + rad);
            // rounded corners
            let arc_n = ((std::f32::consts::FRAC_PI_2 * rad) / pitch_pt).round().max(1.) as usize;
            for (cx_, cy_, a0) in [(r - rad, t + rad, -90f32), (r - rad, b - rad, 0.), (l + rad, b - rad, 90.), (l + rad, t + rad, 180.)] {
                for i in 0..arc_n {
                    let ang = (a0 + 90. * i as f32 / arc_n as f32).to_radians();
                    pts.push((cx_ + rad * ang.cos(), cy_ + rad * ang.sin()));
                }
            }
            for (x, y) in pts {
                let q = Bounds::new(point(px(x - dot_pt / 2.), px(y - dot_pt / 2.)), size(px(dot_pt), px(dot_pt)));
                if let Some(g) = glow {
                    let gq = Bounds::new(point(px(x - dot_pt * 1.5), px(y - dot_pt * 1.5)), size(px(dot_pt * 3.), px(dot_pt * 3.)));
                    window.paint_quad(fill(gq, Hsla { a: g.a * 0.35, ..g }).corner_radii(px(dot_pt * 1.5)));
                }
                window.paint_quad(fill(q, color).corner_radii(px(dot_pt / 2.)));
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

pub fn dot_field(color: Hsla, dot_pt: f32, pitch_pt: f32, halo: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let s = window.scale_factor();
            let w = (f32::from(bounds.size.width) * s).round().max(1.0) as usize;
            let h = (f32::from(bounds.size.height) * s).round().max(1.0) as usize;
            let c = Rgba::from(color);
            let key = (w, h, [c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits()], (dot_pt * s * 100.) as u32, (pitch_pt * s * 100.) as u32, (halo * 1000.) as u32);
            let img = DOT_FIELDS.with(|m| {
                let mut m = m.borrow_mut();
                if let Some(img) = m.get(&key) {
                    return Some(img.clone());
                }
                if m.len() > 32 {
                    m.clear();
                }
                let img = bgra_image(w, h, dot_field_bytes(w, h, c, dot_pt * s, (pitch_pt * s).max(3.0), halo))?;
                m.insert(key, img.clone());
                Some(img)
            });
            if let Some(img) = img {
                paint(window, bounds.origin, w, h, img);
            }
        },
    )
    .absolute()
    .inset_0()
}

fn dot_field_bytes(w: usize, h: usize, c: Rgba, d: f32, pitch: f32, halo: f32) -> Vec<u8> {
    let mut alpha = vec![0f32; w * h];
    let cols = ((w as f32 - pitch) / pitch).floor().max(0.0) as usize + 1;
    let rows = ((h as f32 - pitch) / pitch).floor().max(0.0) as usize + 1;
    let ox = (w as f32 - (cols - 1) as f32 * pitch) / 2.0;
    let oy = (h as f32 - (rows - 1) as f32 * pitch) / 2.0;
    let r = d / 2.0;
    let hr = if halo > 0.0 { d * 1.6 } else { r + 1.0 };
    for j in 0..rows {
        for i in 0..cols {
            let (cx, cy) = (ox + i as f32 * pitch, oy + j as f32 * pitch);
            let (x0, x1) = (((cx - hr).floor().max(0.0)) as usize, ((cx + hr).ceil() as usize).min(w - 1));
            let (y0, y1) = (((cy - hr).floor().max(0.0)) as usize, ((cy + hr).ceil() as usize).min(h - 1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let dist = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                    let core = (r + 0.5 - dist).clamp(0.0, 1.0);
                    let glow = if halo > 0.0 { halo * (-(dist / (d * 0.9)).powi(2)).exp() } else { 0.0 };
                    let v = core + glow * (1.0 - core);
                    let a = &mut alpha[y * w + x];
                    *a = a.max(v);
                }
            }
        }
    }
    let (b, g, rr) = ((c.b * 255.0 + 0.5) as u8, (c.g * 255.0 + 0.5) as u8, (c.r * 255.0 + 0.5) as u8);
    let mut out = Vec::with_capacity(w * h * 4);
    for a in alpha {
        out.extend_from_slice(&[b, g, rr, (a * c.a * 255.0 + 0.5) as u8]);
    }
    out
}
