//! Smooth scrolling for every scroll area: Windows reports the mouse wheel in whole lines, which GPUI applies
//! in one jump. A capture-phase listener takes those line steps and replays them as small pixel steps over
//! ~150 ms (ease-out), dispatched like ordinary scroll events, so whatever container is under the pointer moves.
//! Pixel deltas (our own replay, precise devices) pass through untouched.

use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::time::Duration;

struct Pending {
    position: Point<Pixels>,
    modifiers: Modifiers,
    left: Point<f32>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
    static RUNNING: Cell<bool> = const { Cell::new(false) };
}

/// Share of the remaining distance applied per frame; with ~8 ms frames the step settles in ~150 ms.
const STEP: f32 = 0.24;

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
                PENDING.with(|p| {
                    let mut p = p.borrow_mut();
                    match p.as_mut() {
                        // keep adding to the running glide (fast wheel spins accelerate naturally)
                        Some(q) => {
                            q.left.x += lines.x * lh;
                            q.left.y += lines.y * lh;
                            q.position = e.position;
                            q.modifiers = e.modifiers;
                        }
                        None => *p = Some(Pending { position: e.position, modifiers: e.modifiers, left: point(lines.x * lh, lines.y * lh) }),
                    }
                });
                if !RUNNING.with(|r| r.replace(true)) {
                    window
                        .spawn(cx, async move |cx| {
                            loop {
                                cx.background_executor().timer(Duration::from_millis(8)).await;
                                let more = cx
                                    .update(|window, cx| {
                                        let Some((position, modifiers, step)) = PENDING.with(|p| {
                                            let mut p = p.borrow_mut();
                                            let q = p.as_mut()?;
                                            let mut step = point(q.left.x * STEP, q.left.y * STEP);
                                            // finish with the remainder once it is under a pixel
                                            if q.left.x.abs() < 1.0 && q.left.y.abs() < 1.0 {
                                                step = q.left;
                                            }
                                            q.left.x -= step.x;
                                            q.left.y -= step.y;
                                            let out = (q.position, q.modifiers, step);
                                            if q.left.x == 0.0 && q.left.y == 0.0 {
                                                *p = None;
                                            }
                                            Some(out)
                                        }) else {
                                            return false;
                                        };
                                        if std::env::var_os("MINDPALACE_DEBUG_SCROLL").is_some() {
                                            eprintln!("[scroll] step {:.1}", step.y);
                                        }
                                        window.dispatch_event(
                                            PlatformInput::Scroll(ScrollEvent {
                                                position,
                                                delta: ScrollDelta::Pixels(point(px(step.x), px(step.y))),
                                                modifiers,
                                                touch_phase: TouchPhase::Moved,
                                                source: ScrollSource::Pointer,
                                            }),
                                            cx,
                                        );
                                        PENDING.with(|p| p.borrow().is_some())
                                    })
                                    .unwrap_or(false);
                                if !more {
                                    RUNNING.with(|r| r.set(false));
                                    break;
                                }
                            }
                        })
                        .detach();
                }
            });
        },
    )
    .absolute()
    .size_0()
}
