//! How the lit part of a dot strip lives: calm effects in Hex's dot-matrix style. Each fills one
//! (power, freshness) pair per dot, row by row, and a per-column light for the soft bloom around the strip.
//! Everything is a pure function of time, so any frame rate draws the same picture.

use std::f32::consts::TAU;

/// The strip effects. `Braid` is the default for long bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fx {
    /// No motion: the lit part rests at an even glow.
    Static,
    /// Hex's braided traces scaled to a bar: two slow sine traces wind through the rows of lit dots, each dot
    /// brightening and growing where a trace passes and dimming between them, with a phosphor afterglow.
    #[default]
    Braid,
    /// Two slow waves of different length drift against each other; their beat makes a calm moiré of light.
    Moire,
    /// Every few seconds a soft pulse rolls back from the fill edge into the lit part and fades out.
    Ripple,
    /// A few single dots at a time slowly brighten (growing, with Hex's halo) and fade again, at random.
    Twinkle,
    /// Soft, slow patches of light drift through the lit part, like a field breathing.
    Breathe,
    /// "Data": now and then a dot blinks dim or bright for an instant, like a readout ticking over.
    Flicker,
    /// Rarely, a short bright head with a phosphor tail runs once along the lit part.
    Comet,
    /// The first version: bands of light flowing left to right (Hex's Flow).
    Wave,
}

impl Fx {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "static" | "none" => Fx::Static,
            "braid" => Fx::Braid,
            "moire" => Fx::Moire,
            "ripple" => Fx::Ripple,
            "twinkle" => Fx::Twinkle,
            "breathe" => Fx::Breathe,
            "flicker" => Fx::Flicker,
            "comet" => Fx::Comet,
            "wave" => Fx::Wave,
            _ => return None,
        })
    }

    pub fn animates(self) -> bool {
        self != Fx::Static
    }
}

/// A stable pseudo-random number in 0..1 for (`a`, `b`, `c`).
fn hash(a: u32, b: u32, c: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ c.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The resting brightness of lit dots.
const REST: f32 = 0.78;

/// Fills `dots` (columns × rows, row by row) and `light` (per column, 0..1, for the bloom) for a strip whose
/// first `lit_cols` columns are lit, at `time` seconds.
pub fn strip(fx: Fx, columns: usize, rows: usize, lit_cols: f32, time: f32, dots: &mut Vec<[f32; 2]>, light: &mut Vec<f32>) {
    dots.clear();
    dots.resize(columns * rows, [0.0, 0.0]);
    light.clear();
    light.resize(columns, 0.0);
    let breath = 0.5 + 0.5 * (time * TAU / 5.5).sin();
    for i in 0..columns {
        let lit = sstep(-0.6, 0.6, lit_cols - (i as f32 + 0.5));
        if lit <= 0.0 {
            continue;
        }
        let x = i as f32;
        for j in 0..rows {
            let (iu, ju) = (i as u32, j as u32);
            // spark: extra light 0..1 on this dot; dim: brightness taken away 0..1
            let (spark, dim) = match fx {
                Fx::Static => (0.0, 0.0),
                Fx::Braid => {
                    // the rows' positions 0..1; two traces travel slowly in opposite phase and wind round each other
                    let y = if rows > 1 { j as f32 / (rows - 1) as f32 } else { 0.5 };
                    let amp = 0.55 + 0.2 * (time * 0.21 + x * 0.013).sin();
                    let tr = |ph: f32| 0.5 + amp * 0.5 * (x * 0.085 - time * 0.42 + ph).sin();
                    // the afterglow: where the trace was a moment ago still glows faintly
                    let near = |ph: f32, lag: f32| {
                        let d = (y - 0.5 - amp * 0.5 * (x * 0.085 - (time - lag) * 0.42 + ph).sin()) / 0.42;
                        (-d * d).exp()
                    };
                    let a = (-((y - tr(0.0)) / 0.38).powi(2)).exp();
                    let b = (-((y - tr(std::f32::consts::PI)) / 0.38).powi(2)).exp();
                    let glow = 0.25 * near(0.0, 0.6).max(near(std::f32::consts::PI, 0.6));
                    let on = a.max(b).max(glow);
                    // lit where a trace passes, a little dimmer between them: motion without single sparks
                    (0.55 * on, 0.22 * (1.0 - on))
                }
                Fx::Moire => {
                    let w1 = (x * 0.19 - time * 0.33 + j as f32 * 0.9).sin();
                    let w2 = (x * 0.155 + time * 0.27).sin();
                    let beat = 0.5 + 0.5 * w1 * w2;
                    (0.5 * beat * beat, 0.25 * (1.0 - beat))
                }
                Fx::Ripple => {
                    let period = 4.5;
                    let phase = time.rem_euclid(period);
                    let depth = lit_cols - x; // columns behind the fill edge
                    let front = phase * 26.0;
                    let d = (depth - front) / 3.2;
                    let fade = (-depth / 60.0).exp() * (1.0 - phase / period);
                    let wobble = 0.85 + 0.15 * hash(iu, ju, 11);
                    ((-d * d).exp() * fade * wobble * 0.8, 0.0)
                }
                Fx::Twinkle => {
                    // each dot has its own slow cycle; in a few cycles it twinkles once
                    let period = 3.2 + 3.5 * hash(iu, ju, 1);
                    let u = time / period + hash(iu, ju, 2);
                    let cycle = u.floor() as u32;
                    let local = u - u.floor();
                    if hash(iu, ju, 1000 + cycle) < 0.09 {
                        let d = (local - 0.5) / 0.11;
                        ((-d * d).exp(), 0.0)
                    } else {
                        (0.0, 0.0)
                    }
                }
                Fx::Breathe => {
                    let n = (x * 0.11 + time * 0.55).sin() * (x * 0.037 - time * 0.23 + 1.3 + j as f32 * 0.4).sin();
                    let n = 0.5 + 0.5 * n;
                    (n * n * 0.75, 0.0)
                }
                Fx::Flicker => {
                    let slot = (time * 7.0) as u32;
                    let r = hash(iu, ju, slot);
                    if r < 0.012 {
                        (0.0, 0.7)
                    } else if r > 0.992 {
                        (1.0, 0.0)
                    } else {
                        (0.0, 0.0)
                    }
                }
                Fx::Comet => {
                    let period = 7.0;
                    let run = 1.3;
                    let phase = time.rem_euclid(period);
                    if phase < run {
                        let head = phase / run * (lit_cols + 10.0) - 4.0;
                        let behind = head - x;
                        let l = if behind >= 0.0 { (-behind / 6.0).exp() } else { (-(behind / 0.9) * (behind / 0.9)).exp() };
                        // rows of the head light a touch apart, so the comet is not a flat bar
                        (l * (0.85 + 0.15 * hash(iu, ju, 7)), 0.0)
                    } else {
                        (0.0, 0.0)
                    }
                }
                Fx::Wave => {
                    let spacing = (0.7 * columns as f32).max(38.0);
                    let offset = (time / 2.6).fract() * spacing;
                    let d = (x - offset + spacing / 2.0).rem_euclid(spacing) - spacing / 2.0;
                    let w = 2.3;
                    ((-(d / w) * (d / w)).exp(), 0.0)
                }
            };
            let rest = REST + if fx.animates() { 0.04 * breath } else { 0.0 };
            let power = (rest + (1.0 - rest) * spark) * (1.0 - dim);
            dots[j * columns + i] = [lit * power, 0.7 + 0.3 * spark];
            light[i] = light[i].max(lit * spark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(fx: Fx, time: f32) -> f32 {
        let (mut dots, mut light) = (vec![], vec![]);
        strip(fx, 100, 2, 60.0, time, &mut dots, &mut light);
        light.iter().copied().fold(0.0, f32::max)
    }

    #[test]
    fn comet_runs_once_per_period_and_rests_between() {
        assert!(peak(Fx::Comet, 7.5) > 0.9);
        assert!(peak(Fx::Comet, 3.0) < 1e-3);
    }

    #[test]
    fn twinkle_lights_a_few_dots_at_any_time() {
        for t in [1.0, 4.2, 9.9] {
            let (mut dots, mut light) = (vec![], vec![]);
            strip(Fx::Twinkle, 200, 2, 200.0, t, &mut dots, &mut light);
            let bright = dots.iter().filter(|d| d[0] > 0.9).count();
            assert!((1..40).contains(&bright), "t {t}: {bright}");
        }
    }

    #[test]
    fn unlit_dots_stay_dark() {
        let (mut dots, mut light) = (vec![], vec![]);
        strip(Fx::Twinkle, 50, 2, 10.0, 3.0, &mut dots, &mut light);
        assert!(dots[20..50].iter().all(|d| d[0] == 0.0));
    }
}

/// A small dot-matrix glyph: rows of `#` (lit) and `.` (resting).
pub struct Glyph(pub &'static [&'static str]);

impl Glyph {
    /// Nothing captured yet: a note with lines.
    pub const NOTE: Glyph = Glyph(&[
        ".#######.",
        ".#.....#.",
        ".#.###.#.",
        ".#.....#.",
        ".#.##..#.",
        ".#.....#.",
        ".#######.",
    ]);
    /// No search hits: a magnifier.
    pub const SEARCH: Glyph = Glyph(&[
        "..###....",
        ".#...#...",
        ".#...#...",
        ".#...#...",
        "..###....",
        ".....#...",
        "......#..",
    ]);
    /// An empty trash can.
    pub const TRASH: Glyph = Glyph(&[
        "...###...",
        ".#######.",
        "..#...#..",
        "..#.#.#..",
        "..#.#.#..",
        "..#...#..",
        "..#####..",
    ]);
    /// An empty archive box.
    pub const ARCHIVE: Glyph = Glyph(&[
        ".#######.",
        ".#######.",
        "..#...#..",
        "..#.#.#..",
        "..#...#..",
        "..#...#..",
        "..#####..",
    ]);

    /// A topic: a folder.
    pub const FOLDER: Glyph = Glyph(&[
        "###......",
        "#..#####.",
        "#.......#",
        "#.......#",
        "#.......#",
        "#.......#",
        "#########",
    ]);
    /// All entries: stacked layers.
    pub const LAYERS: Glyph = Glyph(&[
        "...###...",
        ".##...##.",
        "#..###..#",
        ".##...##.",
        "#..###..#",
        ".##...##.",
        "...###...",
    ]);
    /// Unsorted: an inbox tray.
    pub const INBOX: Glyph = Glyph(&[
        "#.......#",
        "#.......#",
        "#.......#",
        "###...###",
        "#..###..#",
        "#.......#",
        "#########",
    ]);
    /// People: a person.
    pub const PERSON: Glyph = Glyph(&[
        "...###...",
        "..#...#..",
        "..#...#..",
        "...###...",
        ".........",
        ".#######.",
        "#.......#",
    ]);

    pub fn columns(&self) -> usize {
        self.0.first().map_or(0, |r| r.len())
    }

    pub fn rows(&self) -> usize {
        self.0.len()
    }

    /// The glyph's dots (power, freshness), row by row: lit dots dimmed to `level`.
    pub fn dots(&self, level: f32) -> Vec<[f32; 2]> {
        self.0.iter().flat_map(|row| row.bytes().map(move |b| if b == b'#' { [level, 0.5] } else { [0.0, 0.0] })).collect()
    }
}
