//! Hex's Dot scope in GPUI: the simulation (`sim`, ported from Hex), a CPU port of its shader (`raster`), and
//! two elements: `strip` (progress as a dot matrix with light flowing through the lit part) and `bubble` (the
//! recording plate, later the dictation indicator).
//!
//! Every frame is shaded into a small BGRA image at device resolution and painted as an image sprite. Elements
//! only animate while they are painted: each paint asks for the next frame, so a strip that is scrolled away or a
//! closed bubble costs nothing, and with reduce motion (or nothing lit) the frame is static and reused.

use crate::theme::Tokens;
use gpui_kit::*;
use mindpalace_dotscope::raster::{self, Frame, Look, Rgb};
use mindpalace_dotscope::sim::{self, Scope, Stage, Tuning};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::{Duration, Instant};

thread_local! {
    static EPOCH: Instant = Instant::now();
    static TICK_PENDING: Cell<bool> = const { Cell::new(false) };
    static STRIPS: RefCell<HashMap<String, StripState>> = RefCell::new(HashMap::new());
    static BUBBLE: RefCell<Option<BubbleState>> = const { RefCell::new(None) };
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

// ---------------------------------------------------------------- progress strip

struct StripState {
    shown: f32,
    last: f32,
    img: Option<Arc<RenderImage>>,
    /// What `img` shows, so a still frame is reused instead of shaded again.
    sig: (usize, usize, u32, u32, bool),
    buf: Vec<u8>,
    column: Vec<[f32; 2]>,
    bloom: Vec<f32>,
}

/// The strip's colours: dots in the foreground colour on the card, dimmer base for the resting part.
fn strip_look(t: &Tokens) -> Look {
    let core = rgb(t.foreground);
    let muted = rgb(t.muted_foreground);
    let base = [0, 1, 2].map(|i| muted[i] + (core[i] - muted[i]) * if t.dark { 0.55 } else { 0.6 });
    Look { dark: t.dark, base, core, plate: [0.0; 4], rim: [0.0; 4], shadow: [0.0; 4] }
}

/// Progress `frac` as `rows` rows of dots, `pitch_pt` apart (rounded to whole device pixels). The lit part rests
/// at a steady glow while slow bands of light flow through it left to right (Hex's Flow look, quieter); a new
/// value eases in. `key` keys the eased value, so it must be stable for the same bar.
pub fn strip(key: impl Into<String>, frac: f32, rows: usize, pitch_pt: f32, t: &Tokens) -> impl IntoElement {
    let key: String = key.into();
    let look = strip_look(t);
    let frac = frac.clamp(0.0, 1.0);
    let floor = if t.dark { 0.12 } else { 0.09 };
    // light mode: a dark "glow" on white reads as a smudge, so almost none
    let bloom_k = if t.dark { 0.14 } else { 0.025 };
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
                let st = m.entry(key.clone()).or_insert_with(|| StripState {
                    shown: 0.0,
                    last: time,
                    img: None,
                    sig: (0, 0, 0, 0, false),
                    buf: Vec::new(),
                    column: Vec::new(),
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
                let animating = motion && lit_cols > 0.05;
                let sig = (w, h, st.shown.to_bits(), (look.core[0] * 1000.0) as u32 + if look.dark { 1 } else { 0 }, animating);
                if animating || st.img.is_none() || st.sig != sig {
                    // Flow: bands of light every `spacing` device px, moving right at one spacing per `period`.
                    let k = p / 2.6;
                    let spacing = (0.7 * w as f32).max(150.0 * k);
                    let period = 2.6;
                    let offset = (time / period).fract() * spacing;
                    let band_w = 9.0 * k;
                    let light = |x: f32| {
                        if !animating {
                            return 0.0;
                        }
                        let d = (x - offset + spacing / 2.0).rem_euclid(spacing) - spacing / 2.0;
                        (-(d / band_w) * (d / band_w)).exp()
                    };
                    let breath = 0.5 + 0.5 * (time * TAU / 5.5).sin();
                    st.column.clear();
                    for i in 0..columns {
                        let lit = raster::sstep(-0.6, 0.6, lit_cols - (i as f32 + 0.5));
                        let l = light(x0 + i as f32 * p);
                        let rest = 0.78 + if animating { 0.05 * breath } else { 0.0 };
                        st.column.push([lit * (rest + (1.0 - rest) * l), 0.7 + 0.3 * l]);
                    }
                    let edge = x0 + lit_cols * p;
                    st.bloom.clear();
                    st.bloom.extend((0..w).map(|x| {
                        let x = x as f32 + 0.5;
                        bloom_k * raster::sstep(edge + 0.5 * p, edge - 0.5 * p, x) * light(x)
                    }));
                    st.buf.resize(w * h * 4, 0);
                    raster::strip(Frame { w, h, out: &mut st.buf }, columns, rows, pitch, x0, y0, &st.column, &st.bloom, floor, &look);
                    if let Some(img) = bgra_image(w, h, st.buf.clone()) {
                        if let Some(old) = st.img.replace(img) {
                            window.drop_image(old).ok();
                        }
                    }
                    st.sig = sig;
                }
                if let Some(img) = st.img.clone() {
                    paint(window, bounds.origin, w, h, img);
                }
                if animating || (st.shown - frac).abs() > 0.0 {
                    tick(window, cx, 33);
                }
            });
        },
    )
    .w_full()
    .h(px(rows as f32 * pitch_pt + 2.0 * pad_pt))
}

// ---------------------------------------------------------------- recording bubble

struct BubbleState {
    scope: Scope,
    last: f32,
    start: f32,
    buf: Vec<u8>,
    img: Option<Arc<RenderImage>>,
}

/// The plate's size in points before the `zoom`: Hex's 112×26 plate plus room for its shadow.
const PLATE_ROOM: (f32, f32) = (112.0 + 36.0, 26.0 + 36.0);

/// Hex's recording plate, `zoom` times its size, driven by Hex's synthetic voice (`demo_level`) until real
/// microphone levels arrive. Animates every frame while painted.
pub fn bubble(zoom: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let s = window.scale_factor();
            let tuning = Tuning::default();
            // whole device pixels per dot pitch, so all dots are the same pixels
            let pitch_px = (tuning.spacing * zoom * s).round().max(3.0);
            let k = pitch_px / tuning.spacing;
            let mut w = (f32::from(bounds.size.width) * s).round() as usize;
            let mut h = (f32::from(bounds.size.height) * s).round() as usize;
            // odd sizes put the plate's middle (and with 43×9 dots every dot centre) on a pixel centre
            w -= 1 - w % 2;
            h -= 1 - h % 2;
            let time = now();
            let motion = !cx.reduce_motion();
            BUBBLE.with(|b| {
                let mut b = b.borrow_mut();
                let st = b.get_or_insert_with(|| BubbleState { scope: Scope::new(tuning), last: time, start: time, buf: Vec::new(), img: None });
                let dt = (time - st.last).clamp(0.0, 0.1);
                st.last = time;
                let t = time - st.start;
                st.scope.advance(
                    dt,
                    sim::Frame { stage: Stage::Recording, visible: true, loudness: sim::demo_loudness(t), reduce_motion: !motion },
                );
                let pose = st.scope.pose();
                let look = Look::hud(pose.cool);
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
                );
                if let Some(img) = bgra_image(w, h, st.buf.clone()) {
                    if let Some(old) = st.img.replace(img.clone()) {
                        window.drop_image(old).ok();
                    }
                    paint(window, bounds.origin, w, h, img);
                }
            });
            if motion {
                window.request_animation_frame();
            }
        },
    )
    .w(px(PLATE_ROOM.0 * zoom))
    .h(px(PLATE_ROOM.1 * zoom))
}
