//! The setup window's picture: a field of dots in which the brand mark (three stacked cards) stands. The cards drop
//! into place when the window opens, fill with light as the installation proceeds and send out a ring when it is
//! done. The dots under the pointer light up.

use crate::theme::Tokens;
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

const PITCH: f32 = 8.;

/// A card in dots, relative to the mark's centre: half width, top, bottom, resting light.
struct Card {
    hw: f32,
    top: f32,
    bottom: f32,
    light: f32,
}

/// Back to front, as in assets/icon.svg.
const CARDS: [Card; 3] = [
    Card { hw: 7.5, top: -10.5, bottom: 1.5, light: 0.36 },
    Card { hw: 9.5, top: -5.5, bottom: 6.5, light: 0.6 },
    Card { hw: 11.5, top: -0.5, bottom: 10.5, light: 1. },
];
const RADIUS: f32 = 2.6;
/// Light of a card still to be filled.
const EMPTY: f32 = 0.2;
/// Share of the progress after which each card is full.
const FILLED: [f32; 4] = [0., 0.2, 0.48, 1.];
/// When each card has landed, in seconds after opening, and how long it falls.
const LAND: [f32; 3] = [0.75, 0.95, 1.15];
const DROP: f32 = 0.7;

#[derive(Clone, Copy, PartialEq)]
pub enum Mood {
    Idle,
    /// Progress 0..1
    Filling(f32),
    Done,
    Failed,
}

pub struct Field {
    start: Instant,
    last: f32,
    mood: Mood,
    since: f32,
    /// Eased 0..1: how much the cards show their fill instead of resting light.
    work: f32,
    /// Eased brightness of the whole mark (dimmed on failure).
    power: f32,
    pointer: Point<f32>,
}

impl Field {
    pub fn new() -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self { start: Instant::now(), last: 0., mood: Mood::Idle, since: 0., work: 0., power: 1., pointer: point(-400., -400.) }))
    }

    pub fn set(&mut self, mood: Mood) {
        if std::mem::discriminant(&self.mood) != std::mem::discriminant(&mood) {
            self.since = self.start.elapsed().as_secs_f32();
        }
        self.mood = mood;
    }

    fn step(&mut self, pointer: Point<f32>) -> f32 {
        let now = self.start.elapsed().as_secs_f32();
        let dt = (now - self.last).clamp(0., 0.1);
        self.last = now;
        let ease = |v: &mut f32, to: f32, tau: f32| *v += (to - *v) * (1. - (-dt / tau).exp());
        ease(&mut self.work, if matches!(self.mood, Mood::Filling(_)) { 1. } else { 0. }, 0.18);
        ease(&mut self.power, if self.mood == Mood::Failed { 0.35 } else { 1. }, 0.25);
        ease(&mut self.pointer.x, pointer.x, 0.07);
        ease(&mut self.pointer.y, pointer.y, 0.07);
        now
    }
}

/// How much of a dot at (x, y) lies in a rounded card, with a soft half-dot edge.
fn inside(x: f32, y: f32, c: &Card, grow: f32, dy: f32) -> f32 {
    let (hw, hh) = (c.hw + grow, (c.bottom - c.top) / 2. + grow);
    let cy = (c.top + c.bottom) / 2. + dy;
    let (qx, qy) = (x.abs() - hw + RADIUS, (y - cy).abs() - hh + RADIUS);
    let d = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - RADIUS;
    ((0.3 - d) * 2.).clamp(0., 1.)
}

/// A fixed random number 0..1 per dot.
fn noise(i: i32, j: i32) -> f32 {
    let n = i.wrapping_mul(374_761_393).wrapping_add(j.wrapping_mul(668_265_263));
    let n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xffff) as f32 / 65535.
}

fn ease_out(x: f32) -> f32 {
    1. - (1. - x.clamp(0., 1.)).powi(4)
}

/// Light 0..1 of the mark at a dot, and how much of the field behind it the mark hides there.
fn mark(f: &Field, now: f32, i: i32, j: i32, still: bool) -> (f32, f32) {
    let (x, y) = (i as f32, j as f32);
    let mut covered = 0f32;
    let mut light = 0.;
    for k in (0..3).rev() {
        let c = &CARDS[k];
        let d = if still { 1. } else { ease_out((now - LAND[k] + DROP) / DROP) };
        let dy = -16. * (1. - d);
        let cov = inside(x, y, c, 0., dy) * (1. - covered);
        if cov > 0. {
            let mut l = c.light;
            if f.work > 0.001 {
                let p = match f.mood {
                    Mood::Filling(p) => p,
                    _ => 1.,
                };
                // this card's own progress, sweeping left to right with a ragged front
                let own = ((p - FILLED[k]) / (FILLED[k + 1] - FILLED[k])).clamp(0., 1.);
                let at = (x + c.hw) / (2. * c.hw) * 0.8 + noise(i, j) * 0.2;
                let edge = (own * 1.06 - at) / 0.06;
                let lit = edge.clamp(0., 1.);
                // fresh dots flash before they settle
                let flash = if own < 1. { (-(edge - 1.).max(0.) / 2.5).exp() * lit } else { 0. };
                let shimmer = 0.05 * (now * 3. + noise(j, i) * 40.).sin();
                let fill = EMPTY + (c.light - EMPTY + shimmer) * lit + (1. - c.light) * 0.7 * flash;
                l += (fill - l) * f.work;
            }
            light += cov * l * d;
        }
        // the gap around a card in front; it opens as the card arrives
        covered = covered.max(inside(x, y, c, 1., dy) * d);
    }
    (light * f.power, covered)
}

/// A ring of light running outwards from the centre, `age` seconds old.
fn ring(dist: f32, age: f32, speed: f32, width: f32) -> f32 {
    if age <= 0. {
        return 0.;
    }
    let d = (dist - age * speed) / width;
    (-d * d).exp() * (-age * 1.7).exp()
}

/// The field, filling its parent.
pub fn view(field: Rc<RefCell<Field>>, t: &Tokens) -> impl IntoElement {
    let fg = t.foreground;
    let dark = t.dark;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let still = cx.reduce_motion();
            let mut f = field.borrow_mut();
            let m = window.mouse_position();
            let now = f.step(point(f32::from(m.x - bounds.origin.x), f32::from(m.y - bounds.origin.y)));
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let (cx0, cy0) = (w / 2., h * 0.5 + 6.);
            let (ni, nj) = ((w / 2. / PITCH) as i32, (h / 2. / PITCH) as i32 + 1);
            let intro = if still { 1. } else { (now / 0.9).clamp(0., 1.) };
            let age = now - f.since;
            // dark ink on paper needs less of everything around the mark
            let amb = if dark { 1. } else { 0.75 };
            let s = window.scale_factor();
            for j in -nj..=nj {
                for i in -ni..=ni {
                    let (x, y) = (cx0 + i as f32 * PITCH, cy0 + j as f32 * PITCH);
                    if y < 4. || y > h - 2. {
                        continue;
                    }
                    let dist = (x - cx0).hypot(y - cy0);
                    let mut l = 0.085;
                    if !still {
                        let (u, v) = (i as f32, j as f32);
                        // slow light drifting over the field
                        l += 0.05 * ((u * 0.16 + now * 0.5).sin() * (v * 0.23 - now * 0.37).cos() + (u * 0.07 - v * 0.11 + now * 0.31).sin());
                        // the cards landing
                        l += LAND.iter().map(|at| 0.22 * ring(dist, now - at + 0.35, 330., 26.)).sum::<f32>();
                        // working: light is drawn in towards the mark
                        l += f.work * 0.16 * (0.5 + 0.5 * (dist * 0.045 + now * 4.2).sin()).powi(3) * (-dist / 260.).exp();
                        if f.mood == Mood::Done {
                            l += 0.9 * ring(dist, age, 420., 34.) + 0.45 * ring(dist, age - 0.22, 420., 26.);
                        }
                        let p = (x - f.pointer.x).hypot(y - f.pointer.y);
                        l += 0.3 * (-(p / 58.).powi(2)).exp();
                    }
                    // the field thins out towards the sides and fades into the page below
                    let side = 1. - ((x - cx0).abs() / (w / 2.)).powi(3) * 0.75;
                    let floor = ((h - y) / (h * 0.34)).clamp(0., 1.);
                    let (card, hidden) = mark(&f, now, i, j, still);
                    let l = (l.max(0.02) * amb * side * floor * intro * (1. - hidden) + card).min(1.);
                    if l < 0.012 {
                        continue;
                    }
                    let dot = |d: f32, alpha: f32| {
                        let snap = |v: f32| px(((v - d / 2.) * s).round() / s);
                        let o = point(bounds.origin.x + snap(x), bounds.origin.y + snap(y));
                        fill(Bounds::new(o, size(px(d), px(d))), Hsla { a: alpha, ..fg }).corner_radii(px(d / 2.))
                    };
                    if dark && l > 0.5 {
                        window.paint_quad(dot(PITCH + 1., (l - 0.5) * 0.14));
                    }
                    window.paint_quad(dot(1.8 + 3.4 * l.powf(0.7), l));
                }
            }
            if !still {
                window.request_animation_frame();
            }
        },
    )
    .size_full()
}
