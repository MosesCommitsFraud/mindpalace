//! Text that folds down to its first lines: while it opens or closes, its box grows or shrinks smoothly and cuts off
//! what does not fit yet, so everything below glides along instead of jumping.

use crate::ui::{anim_ms, just_toggled};
use gpui_kit::*;
use std::time::Instant;

/// `child` in a box that takes `lines` lines of the surrounding text style while closed. The caller shows the whole
/// text while `open` or while the fold is moving (`moving`), else the shortened one.
pub struct Fold {
    id: ElementId,
    open: bool,
    moving: bool,
    lines: f32,
    child: AnyElement,
}

/// True while the toggle `key` still plays: a closing text stays whole until its box is small.
pub fn moving(key: &str) -> bool {
    just_toggled(key)
}

pub fn fold(id: impl Into<ElementId>, key: &str, open: bool, lines: f32, child: impl IntoElement) -> Fold {
    Fold { id: id.into(), open, moving: moving(key), lines, child: child.into_any_element() }
}

#[derive(Clone, Default)]
struct FoldState {
    open: bool,
    /// Height of the box in the last frame, and of the content in it.
    shown: Pixels,
    natural: Pixels,
    /// The running change: when it began and the height it began at.
    run: Option<(Instant, Pixels)>,
}

impl Element for Fold {
    type RequestLayoutState = (LayoutId, bool);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        let closed = window.line_height() * self.lines;
        let height = window.with_element_state(id.unwrap(), |state: Option<FoldState>, window| {
            let known = state.is_some();
            let mut s = state.unwrap_or_default();
            if !self.moving {
                s.run = None;
            } else if known && s.open != self.open {
                s.run = Some((Instant::now(), s.shown));
            }
            s.open = self.open;
            let height = s.run.map(|(start, from)| {
                // frames go on until the toggle is no longer fresh: the last one swaps in the shortened text
                window.request_animation_frame();
                let t = (start.elapsed().as_secs_f32() / anim_ms(220).as_secs_f32()).min(1.);
                let to = if self.open { s.natural } else { s.natural.min(closed) };
                // nothing of the new content is measured on the first frame
                if t <= 0. { from } else { from + (to - from) * ease_out_quint()(t) }
            });
            (height, s)
        });
        let child = self.child.request_layout(window, cx);
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        if let Some(h) = height {
            style.size.height = h.into();
        }
        (window.request_layout(style, [child], cx), (child, height.is_some()))
    }

    fn prepaint(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, layout: &mut Self::RequestLayoutState, window: &mut Window, cx: &mut App) {
        let natural = window.layout_bounds(layout.0).size.height;
        window.with_element_state(id.unwrap(), |state: Option<FoldState>, _| {
            let mut s = state.unwrap_or_default();
            s.shown = bounds.size.height;
            s.natural = natural;
            ((), s)
        });
        let mask = layout.1.then_some(ContentMask { bounds });
        window.with_content_mask(mask, |window| self.child.prepaint(window, cx));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, layout: &mut Self::RequestLayoutState, _: &mut (), window: &mut Window, cx: &mut App) {
        let mask = layout.1.then_some(ContentMask { bounds });
        window.with_content_mask(mask, |window| self.child.paint(window, cx));
    }
}
