//! CPU port of Hex's Dot scope fragment shader (`dot_scope_fragment` in Hex's `src/rune_hud.wgsl`, MIT,
//! (c) 2026 Christopher Langton): the plate with its shadow and rim, the glow behind the voice, and the
//! dots (faint floor, lit dots that grow, a halo twice their radius, smoothstep coverage), then Hex's
//! ordered dither against banding. GPUI has no custom shaders, so every frame is shaded into a small
//! BGRA image at device resolution.

use crate::sim::Pose;

pub type Rgb = [f32; 3];

#[inline]
pub fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn coverage(distance: f32, softness: f32) -> f32 {
    sstep(softness, -softness, distance)
}

#[inline]
fn rounded_box(px: f32, py: f32, hx: f32, hy: f32, radius: f32) -> f32 {
    let qx = px.abs() - hx + radius;
    let qy = py.abs() - hy + radius;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

#[inline]
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Premultiplied "over".
#[inline]
fn composite(d: &mut [f32; 4], c: Rgb, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    d[0] = c[0] * a + d[0] * (1.0 - a);
    d[1] = c[1] * a + d[1] * (1.0 - a);
    d[2] = c[2] * a + d[2] * (1.0 - a);
    d[3] = a + d[3] * (1.0 - a);
}

#[inline]
fn fract(x: f32) -> f32 {
    x - x.floor()
}

/// Hex's `dithered` (interleaved gradient noise, ±1/255) and the conversion to straight-alpha BGRA bytes,
/// which is what GPUI's image sprites take.
#[inline]
fn store(out: &mut [u8], x: usize, y: usize, mut r: [f32; 4]) {
    if r[3] > 0.0 {
        let (fx, fy) = (x as f32, y as f32);
        let n1 = fract(52.982_918 * fract(fx * 0.067_110_56 + fy * 0.005_837_15));
        let n2 = fract(52.982_918 * fract((fx + 17.0) * 0.067_110_56 + (fy + 31.0) * 0.005_837_15));
        let dither = (n1 - n2) / 255.0 * r[3];
        let alpha = r[3];
        for c in &mut r[..3] {
            *c = (*c + dither).clamp(0.0, alpha);
        }
        let a = r[3].min(1.0);
        out[0] = ((r[2] / a) * 255.0 + 0.5) as u8;
        out[1] = ((r[1] / a) * 255.0 + 0.5) as u8;
        out[2] = ((r[0] / a) * 255.0 + 0.5) as u8;
        out[3] = (a * 255.0 + 0.5) as u8;
    } else {
        out.copy_from_slice(&[0, 0, 0, 0]);
    }
}

/// The colours of one field: Hex's `Palette`, monochrome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub base: Rgb,
    pub core: Rgb,
    pub plate: [f32; 4],
    pub rim: [f32; 4],
    pub shadow: [f32; 4],
}

impl Look {
    /// Hex's HUD look (always its dark plate), without the warm / blue tint: pearl grey dots that cool a little
    /// while processing.
    pub fn hud(cool: f32) -> Self {
        let you = [0.84, 0.84, 0.86];
        let you_core = [0.98, 0.98, 0.99];
        let agent = [0.74, 0.75, 0.79];
        let agent_core = [0.93, 0.94, 0.97];
        Self {
            dark: true,
            base: mix(you, agent, cool),
            core: mix(you_core, agent_core, cool),
            plate: [17.0 / 255.0, 17.0 / 255.0, 20.0 / 255.0, 0.94],
            rim: [1.0, 1.0, 1.0, 0.11],
            shadow: [0.0, 0.0, 0.0, 0.5],
        }
    }
}

/// One dot's look for this frame (Hex's inner loop, everything that does not depend on the pixel): colour,
/// alpha and radius of the dot, and its halo (twice the radius) when lit. `mask` fades dots at the plate's edge.
#[derive(Clone, Copy, Default)]
pub struct Dot {
    color: Rgb,
    alpha: f32,
    radius: f32,
    halo: f32,
    /// Beyond this distance (squared) neither the dot nor its halo covers a pixel.
    reach2: f32,
}

impl Dot {
    pub fn new(look: &Look, pitch: f32, power: f32, fresh: f32, floor_alpha: f32, mask: f32, aa: f32) -> Self {
        let (full, curve) = if look.dark { (0.96, 0.9) } else { (1.0, 0.75) };
        let power = power.max(1e-5);
        let alpha = floor_alpha + (full - floor_alpha) * power.powf(curve * (1.4 + (1.0 - 1.4) * fresh));
        let radius = (0.25 + 0.17 * power.powf(0.6)) * (1.0 + ((0.82 + 0.18 * fresh) - 1.0) * sstep(0.03, 0.2, power)) * pitch;
        let core = (power * power * 1.1).clamp(0.0, 0.9) * (0.3 + 0.7 * fresh);
        let halo = if power > 0.05 { 0.132 * power * power * mask } else { 0.0 };
        let outer = if halo > 0.0 { radius * 2.0 } else { radius } + aa;
        Self { color: mix(look.base, look.core, core), alpha: alpha * mask, radius, halo, reach2: outer * outer }
    }

    /// Shades the pixel `dx`, `dy` (field units) from the dot's centre into `d`; `shape` is the plate's coverage.
    #[inline]
    fn shade(&self, d: &mut [f32; 4], dx: f32, dy: f32, shape: f32, aa: f32) {
        let d2 = dx * dx + dy * dy;
        if d2 >= self.reach2 || self.alpha <= 0.0 {
            return;
        }
        let from_center = d2.sqrt();
        if self.halo > 0.0 {
            composite(d, self.color, self.halo * shape * coverage(from_center - self.radius * 2.0, aa));
        }
        composite(d, self.color, self.alpha * shape * coverage(from_center - self.radius, aa));
    }
}

/// A BGRA frame being shaded.
pub struct Frame<'a> {
    pub w: usize,
    pub h: usize,
    pub out: &'a mut [u8],
}

/// The recording plate (Hex's stock HUD): `dots` are the simulation's (brightness, freshness) pairs, `k` device
/// pixels per field point, the plate's middle at device (`cx`, `cy`). `dots_only` (Hex's override of the same
/// name) leaves out shadow, plate, rim and glow: just the dots, for fields that sit on the page.
#[allow(clippy::too_many_arguments)]
pub fn plate(f: Frame, dots: &[[f32; 2]], columns: usize, rows: usize, pitch: f32, pose: &Pose, look: &Look, k: f32, cx: f32, cy: f32, dots_only: bool) {
    let scale = pose.scale.max(0.001);
    let pixel = 1.0 / (k * scale);
    let softness = pose.softness.max(0.0);
    let aa = pixel * 0.75 + softness * 0.72;
    let (hx, hy) = (pose.width * 0.5, pose.height * 0.5);
    let radius = hy;
    let unlit = if look.dark { 0.07 } else { 0.085 };
    let presence = 0.5 + 0.5 * pose.live.max(pose.cool);
    let (cox, coy) = ((columns as f32 - 1.0) * 0.5, (rows as f32 - 1.0) * 0.5);
    let glow = pose.glow;
    let glow_reach = 34.0 + 20.0 * glow;
    let glow_strength = if look.dark { 0.3 } else { 0.19 } * 0.55 * glow.min(1.0);
    let middle = mix(look.base, look.core, 0.5);
    let prepared: Vec<Dot> = (0..rows * columns)
        .map(|n| {
            let (i, j) = (n % columns, n / columns);
            let ccx = (i as f32 - cox) * pitch + pose.shift;
            let ccy = (j as f32 - coy) * pitch;
            let mask = sstep(1.4, 4.6, -rounded_box(ccx, ccy, hx, hy, radius));
            // Hex's dots_only: a quiet centreline, not a plate-shaped bed of inactive dots
            let floor_alpha = if dots_only {
                if j == rows / 2 { 0.26 } else { 0.0 }
            } else {
                unlit * (1.0 - 0.7 * sstep(0.35, 0.95, ccy.abs() / hy)) * presence * pose.grid
            };
            let [power, fresh] = dots[n];
            Dot::new(look, pitch, power, fresh, floor_alpha, mask, aa)
        })
        .collect();
    for y in 0..f.h {
        for x in 0..f.w {
            let px = (x as f32 + 0.5 - cx) / k / scale;
            let py = (y as f32 + 0.5 - cy) / k / scale;
            let distance = rounded_box(px, py, hx, hy, radius);
            let mut r = [0.0f32; 4];
            let shadow_distance = rounded_box(px, py - 3.0, hx, hy, radius);
            // tanh(4) ≈ 0.9993: beyond that the shadow is gone
            if !dots_only && shadow_distance < 26.0 {
                composite(&mut r, [look.shadow[0], look.shadow[1], look.shadow[2]], look.shadow[3] * (0.5 - 0.5 * (shadow_distance / 6.5).tanh()));
            }
            let shape = coverage(distance, aa);
            if !dots_only && (shape > 0.0 || distance < 2.0) {
                composite(&mut r, [look.plate[0], look.plate[1], look.plate[2]], look.plate[3] * shape);
                composite(&mut r, [look.rim[0], look.rim[1], look.rim[2]], look.rim[3] * coverage(distance.abs() - 0.3, aa));
            }
            if shape > 0.0 {
                if !dots_only && glow > 0.01 {
                    let t = ((px * px + py * py).sqrt() / glow_reach).clamp(0.0, 1.0);
                    composite(&mut r, mix(middle, look.base, t), glow_strength * (1.0 - t) * shape);
                }
                let i0 = ((px - pose.shift) / pitch + cox).round() as i32;
                let j0 = (py / pitch + coy).round() as i32;
                for dj in -1..=1 {
                    for di in -1..=1 {
                        let (i, j) = (i0 + di, j0 + dj);
                        if i < 0 || j < 0 || i >= columns as i32 || j >= rows as i32 {
                            continue;
                        }
                        let ccx = (i as f32 - cox) * pitch + pose.shift;
                        let ccy = (j as f32 - coy) * pitch;
                        prepared[j as usize * columns + i as usize].shade(&mut r, px - ccx, py - ccy, shape, aa);
                    }
                }
            }
            for c in &mut r {
                *c *= pose.opacity;
            }
            let o = (y * f.w + x) * 4;
            store(&mut f.out[o..o + 4], x, y, r);
        }
    }
}

/// A progress strip: `rows` rows of dots every `pitch` device pixels (whole pixels, centres on pixel centres, so
/// every dot is the same set of pixels), `dots` each dot's (power, freshness) row by row, `bloom` a soft glow
/// around the strip for each device column x. No plate: the strip sits on the card.
#[allow(clippy::too_many_arguments)]
pub fn strip(f: Frame, columns: usize, rows: usize, pitch: usize, x0: f32, y0: f32, dots: &[[f32; 2]], bloom: &[f32], floor: f32, look: &Look) {
    let p = pitch as f32;
    let aa = 0.75;
    let half_rows = (rows as f32 - 1.0) * 0.5 * p;
    let mid_y = y0 + half_rows;
    let bloom_h = (rows as f32 * p * 0.75).max(2.0);
    let prepared: Vec<Dot> = dots.iter().map(|&[power, fresh]| Dot::new(look, p, power, fresh, floor, 1.0, aa)).collect();
    for y in 0..f.h {
        let fy = y as f32 + 0.5;
        let j0 = ((fy - y0) / p).round() as i32;
        for x in 0..f.w {
            let fx = x as f32 + 0.5;
            let mut r = [0.0f32; 4];
            let b = bloom.get(x).copied().unwrap_or(0.0);
            if b > 0.002 {
                let dy = (fy - mid_y).abs() - half_rows;
                let v = if dy <= 0.0 { 1.0 } else { (-(dy / bloom_h) * (dy / bloom_h)).exp() };
                composite(&mut r, look.core, b * v);
            }
            let i0 = ((fx - x0) / p).round() as i32;
            for dj in -1..=1 {
                let j = j0 + dj;
                if j < 0 || j >= rows as i32 {
                    continue;
                }
                for di in -1..=1 {
                    let i = i0 + di;
                    if i < 0 || i >= columns as i32 {
                        continue;
                    }
                    prepared[j as usize * columns + i as usize].shade(&mut r, fx - (x0 + i as f32 * p), fy - (y0 + j as f32 * p), 1.0, aa);
                }
            }
            let o = (y * f.w + x) * 4;
            store(&mut f.out[o..o + 4], x, y, r);
        }
    }
}
