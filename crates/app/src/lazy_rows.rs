//! Long lists inside a scroll area: only the rows in and around the visible part are built, the others are empty
//! space of the same height. Without it every row was built and laid out again on every frame of a scroll.
//!
//! A `LazyArea` belongs to one scroll container (`scroll`) and remembers its scroll position and the height of every
//! row it has shown. A `column` is a run of rows somewhere in it (one card, one unfolded topic); a row not shown yet
//! counts with the caller's estimate. When a row above the visible part turns out taller or shorter than assumed, the
//! scroll position moves along, so nothing on screen jumps.

use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Rows this far above and below the visible part are built too.
const MARGIN: f32 = 320.;

/// One row of a column, before it is built.
pub struct Row {
    /// Stays the same while the row exists, e.g. the entry id.
    pub key: String,
    /// Height in px until the row has been shown once.
    pub estimate: f32,
    /// Build it wherever it is (it holds the keyboard focus, the pointer is on it, …).
    pub keep: bool,
}

#[derive(Clone, Default)]
pub struct LazyArea(Rc<Shared>);

#[derive(Default)]
struct Shared {
    scroll: ScrollHandle,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    page: String,
    heights: HashMap<String, f32>,
    /// Columns of the last frame: top edge in the scrolled content, height.
    last: HashMap<String, (f32, f32)>,
    /// Columns of this frame in order: key, top as far as known, height.
    now: Vec<(String, f32, f32)>,
    nodes: Vec<(Part, LayoutId)>,
    /// Visible part of the content while this frame is built.
    view: (f32, f32),
}

enum Part {
    Column(String),
    /// Key and the height it counted with.
    Row(String, f32),
    Space,
}

impl LazyArea {
    pub fn scroll_to_bottom(&self) {
        self.0.scroll.scroll_to_bottom();
    }

    pub fn scroll_to_top(&self) {
        self.0.scroll.set_offset(point(px(0.), px(0.)));
    }

    /// Before the area's columns are built. `page` names what it shows: positions of another page mean nothing here.
    /// `height` is used until the scroll container has been painted once.
    pub fn begin(&self, page: &str, height: f32) {
        let mut s = self.0.state.borrow_mut();
        if s.page != page {
            s.page = page.to_string();
            s.last.clear();
        }
        s.now.clear();
        s.nodes.clear();
        let top = -f32::from(self.0.scroll.offset().y);
        let shown = f32::from(self.0.scroll.bounds().size.height);
        s.view = (top, top + if shown > 0. { shown } else { height });
    }

    /// A column of rows; `build` makes row `i`. `key` is unique in the area.
    pub fn column(&self, key: &str, rows: &[Row], mut build: impl FnMut(usize) -> AnyElement) -> Div {
        let (mut y, view) = {
            let s = self.0.state.borrow();
            (s.top_of(key), s.view)
        };
        let top = y;
        let mut space = 0.;
        let mut out: Vec<AnyElement> = vec![];
        for (i, row) in rows.iter().enumerate() {
            let h = self.0.state.borrow().heights.get(&row.key).copied().unwrap_or(row.estimate);
            if row.keep || (y + h > view.0 - MARGIN && y < view.1 + MARGIN) {
                if space > 0. {
                    out.push(self.space(std::mem::take(&mut space)));
                }
                out.push(self.part(Part::Row(row.key.clone(), h), build(i)));
            } else {
                space += h;
            }
            y += h;
        }
        if space > 0. {
            out.push(self.space(space));
        }
        self.0.state.borrow_mut().now.push((key.to_string(), top, y - top));
        let rows = div().flex().flex_col().children(out).into_any_element();
        div().child(self.part(Part::Column(key.to_string()), rows))
    }

    /// The scroll container around the columns.
    pub fn scroll(&self, container: Stateful<Div>) -> AnyElement {
        Area { area: self.clone(), child: container.track_scroll(&self.0.scroll).into_any_element() }.into_any_element()
    }

    fn space(&self, h: f32) -> AnyElement {
        self.part(Part::Space, div().flex_shrink_0().h(px(h)).into_any_element())
    }

    fn part(&self, part: Part, child: AnyElement) -> AnyElement {
        Tracked { area: self.clone(), part: Some(part), child }.into_any_element()
    }
}

impl State {
    /// Where a column starts: its place in the last frame, moved by what changed above it since.
    fn top_of(&self, key: &str) -> f32 {
        let Some(&(top, _)) = self.last.get(key) else {
            // new: right below the one before it, at the least
            return self.now.last().map_or(0., |(_, top, h)| top + h);
        };
        let now = |k: &str| self.now.iter().find(|c| c.0 == k).map_or(0., |c| c.2);
        let moved: f32 = self.last.iter().filter(|(_, c)| c.0 < top).map(|(k, c)| now(k) - c.1).sum();
        let added: f32 = self.now.iter().filter(|c| !self.last.contains_key(&c.0)).map(|c| c.2).sum();
        top + moved + added
    }

    /// Takes over the layout of this frame. Returns how much the rows above `scroll_top` grew against what they
    /// counted with.
    fn measure(&mut self, parts: &[(Part, Bounds<Pixels>)], origin: f32, scroll_top: f32) -> f32 {
        let mut grown = 0.;
        self.last.clear();
        for (part, b) in parts {
            let (top, h) = (f32::from(b.origin.y) - origin, f32::from(b.size.height));
            match part {
                Part::Column(key) => {
                    self.last.insert(key.clone(), (top, h));
                }
                Part::Row(key, assumed) => {
                    if (h - assumed).abs() > 0.01 && top - grown + assumed <= scroll_top {
                        grown += h - assumed;
                    }
                    self.heights.insert(key.clone(), h);
                }
                Part::Space => {}
            }
        }
        grown
    }
}

/// Passes everything to `child` and notes its layout node.
struct Tracked {
    area: LazyArea,
    part: Option<Part>,
    child: AnyElement,
}

impl Element for Tracked {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let id = self.child.request_layout(window, cx);
        if let Some(part) = self.part.take() {
            self.area.0.state.borrow_mut().nodes.push((part, id));
        }
        (id, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.prepaint(window, cx);
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
    }
}

struct Area {
    area: LazyArea,
    child: AnyElement,
}

impl Element for Area {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        // the layout is done, but the container has not placed its content yet: the moment to correct the scroll
        // position without a visible jump
        let Shared { scroll, state } = &*self.area.0;
        let nodes = std::mem::take(&mut state.borrow_mut().nodes);
        let parts: Vec<(Part, Bounds<Pixels>)> = nodes.into_iter().map(|(p, id)| (p, window.layout_bounds(id))).collect();
        let origin = f32::from(bounds.origin.y);
        let offset = scroll.offset();
        let grown = state.borrow_mut().measure(&parts, origin, -f32::from(offset.y));
        if grown != 0. {
            scroll.set_offset(point(offset.x, offset.y - px(grown)));
        }
        self.child.prepaint(window, cx);
        // empty space in sight (a new page, a far jump): the next frame knows the positions and fills it
        let top = -f32::from(scroll.offset().y);
        let bottom = top + f32::from(bounds.size.height);
        let gap = parts.iter().any(|(p, b)| {
            let y = f32::from(b.origin.y) - origin;
            matches!(p, Part::Space) && y + f32::from(b.size.height) > top + 1. && y < bottom - 1.
        });
        if gap {
            window.request_animation_frame();
        }
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize, estimate: f32) -> Vec<Row> {
        (0..n).map(|i| Row { key: format!("r{i}"), estimate, keep: i == 90 }).collect()
    }

    fn built(area: &LazyArea, key: &str, rows: &[Row]) -> Vec<usize> {
        let mut out = vec![];
        let _ = area.column(key, rows, |i| {
            out.push(i);
            Empty.into_any_element()
        });
        out
    }

    fn at(y: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(y)), size(px(100.), px(h)))
    }

    #[::core::prelude::v1::test]
    fn only_rows_near_the_visible_part_are_built() {
        let area = LazyArea::default();
        area.begin("p", 400.);
        // 400px in sight and the margin below: rows 0 to 14, and the one to keep
        let all = built(&area, "a", &rows(100, 50.));
        assert_eq!(all, (0..15).chain([90]).collect::<Vec<_>>());
        // the next column starts 5000px further down
        assert_eq!(built(&area, "b", &rows(10, 50.)), Vec::<usize>::new());
    }

    #[::core::prelude::v1::test]
    fn columns_move_with_what_changes_above() {
        let mut s = State::default();
        s.last.insert("a".into(), (100., 5000.));
        s.last.insert("b".into(), (5200., 300.));
        // "a" was folded away
        assert_eq!(s.top_of("b"), 200.);
        // "a" is still there, a new column of 700px above "b"
        s.now = vec![("a".into(), 100., 5000.), ("new".into(), 5100., 700.)];
        assert_eq!(s.top_of("b"), 5900.);
        // side by side: the neighbour on the same line does not count
        s.last.insert("c".into(), (100., 80.));
        assert_eq!(s.top_of("c"), 100. + 700.);
    }

    #[::core::prelude::v1::test]
    fn taller_rows_above_the_visible_part_are_reported() {
        let mut s = State::default();
        let parts = [
            (Part::Row("r0".into(), 50.), at(10., 70.)),
            (Part::Row("r1".into(), 50.), at(80., 40.)),
            (Part::Row("r2".into(), 50.), at(120., 90.)),
        ];
        // r0 and r1 end above y = 100 as assumed, r2 does not
        assert_eq!(s.measure(&parts, 10., 100.), 10.);
        assert_eq!(s.heights["r2"], 90.);
    }
}
