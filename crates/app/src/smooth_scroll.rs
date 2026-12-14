//! Smooth scrolling for every scroll area: Windows reports the mouse wheel in whole lines, which GPUI applies
//! in one jump. A capture-phase listener takes those line steps and replays them as small pixel steps over
//! ~180 ms, one per drawn frame, dispatched like ordinary scroll events, so whatever container is under the pointer
//! moves. Pixel deltas (our own replay, precise devices) pass through untouched.

use gpui_kit::*;
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// One axis of the glide: a critically damped spring towards 0. Its speed never jumps, so the steps of a turning
/// wheel melt into one movement.
#[derive(Clone, Copy, Default, Debug)]
struct Axis {
    /// What is left to scroll, and how fast that changes per second.
    left: f32,
    speed: f32,
}

/// Stiffness of the glide in 1/s: a wheel step is through after about 180 ms.
const PULL: f32 = 32.;

impl Axis {
    fn add(&mut self, delta: f32) {
        // turning back takes effect at once instead of finishing the old way first
        self.left = if self.left * delta < 0. { delta } else { self.left + delta };
    }

    /// Moves on by `dt` seconds and returns the distance covered. Depends on time alone, not on the frame rate.
    fn step(&mut self, dt: f32) -> f32 {
        let from = self.left;
        let k = self.speed + PULL * self.left;
        let fade = (-PULL * dt).exp();
        self.left = (from + k * dt) * fade;
        self.speed = (self.speed - PULL * k * dt) * fade;
        // the last pixel goes in one step, and the spring never swings past its end
        if self.left.abs() < 0.5 || self.left * from < 0. {
            *self = Self::default();
        }
        from - self.left
    }
}

struct Glide {
    x: Axis,
    y: Axis,
    modifiers: Modifiers,
    last: Instant,
}

thread_local! {
    static GLIDE: RefCell<Option<Glide>> = const { RefCell::new(None) };
}

/// Put once into the window's root; registers the listener while painting.
pub fn interceptor() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |_, _, window, _| {
            window.on_mouse_event(|e: &ScrollEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || e.source != ScrollSource::Pointer || std::env::var_os("MINDPALACE_NO_SMOOTH_SCROLL").is_some() {
                    return;
                }
                let ScrollDelta::Lines(lines) = e.delta else { return };
                let lh = f32::from(window.line_height());
                cx.stop_propagation();
                let start = GLIDE.with(|g| {
                    let mut g = g.borrow_mut();
                    // a glide whose window closed under it never ended: start over
                    if g.as_ref().is_some_and(|g| g.last.elapsed() > Duration::from_secs(1)) {
                        *g = None;
                    }
                    let start = g.is_none();
                    let g = g.get_or_insert_with(|| Glide { x: Axis::default(), y: Axis::default(), modifiers: e.modifiers, last: Instant::now() });
                    g.x.add(lines.x * lh);
                    g.y.add(lines.y * lh);
                    g.modifiers = e.modifiers;
                    start
                });
                if start {
                    window.on_next_frame(glide);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// One step, right before a frame is drawn, so every frame moves by what its time is worth.
fn glide(window: &mut Window, cx: &mut App) {
    let Some((step, modifiers)) = GLIDE.with(|g| {
        let mut g = g.borrow_mut();
        let q = g.as_mut()?;
        let now = Instant::now();
        let dt = (now - q.last).as_secs_f32();
        q.last = now;
        let out = (point(px(q.x.step(dt)), px(q.y.step(dt))), q.modifiers);
        if q.x.left == 0. && q.y.left == 0. {
            *g = None;
        }
        Some(out)
    }) else {
        return;
    };
    if std::env::var_os("MINDPALACE_DEBUG_SCROLL").is_some() {
        eprintln!("[scroll] step {:.1}", f32::from(step.y));
    }
    // asked for before the event goes out: a wheel step arriving meanwhile joins this glide
    if GLIDE.with(|g| g.borrow().is_some()) {
        window.on_next_frame(glide);
    }
    window.dispatch_event(
        PlatformInput::Scroll(ScrollEvent {
            position: window.mouse_position(),
            delta: ScrollDelta::Pixels(step),
            modifiers,
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Pointer,
        }),
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(hz: f32, seconds: f32) -> (f32, Axis) {
        let mut a = Axis::default();
        a.add(-60.);
        let mut moved = 0.;
        for _ in 0..(seconds * hz) as usize {
            moved += a.step(1. / hz);
        }
        (moved, a)
    }

    #[::core::prelude::v1::test]
    fn a_wheel_step_arrives_whole_at_any_frame_rate() {
        for hz in [30., 60., 144., 240.] {
            let (moved, rest) = run(hz, 0.3);
            assert!((moved + 60.).abs() < 0.001, "{hz} Hz: {moved}");
            assert_eq!(rest.left, 0.);
        }
        // and is equally far on its way in between
        assert!((run(60., 0.05).0 - run(240., 0.05).0).abs() < 0.5);
    }

    #[::core::prelude::v1::test]
    fn turning_back_drops_the_old_direction() {
        let mut a = Axis::default();
        a.add(-200.);
        a.step(0.02);
        a.add(60.);
        assert_eq!(a.left, 60.);
    }
}
