//! The view of a canvas: its pan and zoom, the view that fits a drawing, and the actions that move
//! it.

use gpui::{Bounds, Point, Size, point, size};

use crate::layout::GraphDirection;

/// Room left around a fitted graph, as a share of the canvas.
const FIT_PADDING: f32 = 0.12;
/// The same as the share left on each side.
const SIDE: f32 = FIT_PADDING / (2.0 * (1.0 + FIT_PADDING));
/// A fit never magnifies a graph past its own size.
const FIT_MAX_ZOOM: f32 = 1.0;
/// Nor shrinks one below a size its words can be read at.
pub(crate) const FIT_MIN_ZOOM: f32 = 0.75;
/// How far a reader may zoom by hand.
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 2.0;
/// One press of a zoom button, as a factor.
const ZOOM_STEP: f32 = 1.4;
/// How far from the canvas's edge a graph too big to fit starts.
const OVERFLOW_MARGIN: f32 = 24.0;
/// The ground a fitted frame keeps around its drawing, and the shortest it is drawn.
pub(crate) const FITTED_GROUND: f32 = 40.0;
pub(crate) const FITTED_MIN_HEIGHT: f32 = 120.0;
/// Below this width a flow reads top to bottom, and a fit may go under the usual least zoom.
const NARROW: f32 = 560.0;
const NARROW_MIN_ZOOM: f32 = 0.6;
/// The gap kept between a box and what floats over the canvas's corner.
const CLEAR_GAP: f32 = 8.0;
/// How much of its size above that corner a drawing keeps beside it to be drawn there.
const NEARLY: f32 = 0.8;
/// How finely a canvas's room is told apart where a graph is cut into rows for it.
const ROOM_STEP: f32 = 48.0;

/// The way a flow is laid out for the width its canvas has: down when narrow, else right.
pub fn fit_direction(width: f32) -> GraphDirection {
    if width > 0.0 && width < NARROW {
        GraphDirection::Down
    } else {
        GraphDirection::Right
    }
}

/// The pan, in the canvas's own pixels, and the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GraphView {
    pub at: Point<f32>,
    pub zoom: f32,
}

impl Default for GraphView {
    fn default() -> Self {
        Self {
            at: Point::default(),
            zoom: 1.0,
        }
    }
}

impl GraphView {
    /// The point on the canvas for a point of the graph.
    pub fn on_canvas(&self, at: Point<f32>) -> Point<f32> {
        point(self.at.x + at.x * self.zoom, self.at.y + at.y * self.zoom)
    }

    /// The point of the graph for a point on the canvas.
    pub fn in_graph(&self, at: Point<f32>) -> Point<f32> {
        point((at.x - self.at.x) / self.zoom, (at.y - self.at.y) / self.zoom)
    }

    /// `factor` times as large, with what is drawn at `about` staying there.
    pub(crate) fn zoomed(&self, factor: f32, about: Point<f32>) -> Self {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let share = zoom / self.zoom;
        let at = point(
            about.x - (about.x - self.at.x) * share,
            about.y - (about.y - self.at.y) * share,
        );
        Self { at, zoom }
    }

    /// One press of a zoom button.
    pub(crate) fn stepped(&self, closer: bool, about: Point<f32>) -> Self {
        self.zoomed(if closer { ZOOM_STEP } else { 1.0 / ZOOM_STEP }, about)
    }

    /// Whether a box of the graph is wholly on a canvas of this size.
    pub(crate) fn shows(&self, node: &Bounds<f32>, canvas: Size<f32>) -> bool {
        let (start, end) = (self.on_canvas(node.origin), self.on_canvas(node.bottom_right()));
        start.x >= 0.0 && start.y >= 0.0 && end.x <= canvas.width && end.y <= canvas.height
    }

    /// The same zoom with a box of the graph in the middle.
    pub(crate) fn centered(&self, node: &Bounds<f32>, canvas: Size<f32>) -> Self {
        let middle = node.center();
        let at = point(
            canvas.width / 2.0 - middle.x * self.zoom,
            canvas.height / 2.0 - middle.y * self.zoom,
        );
        Self { at, ..*self }
    }

    /// Part of the way to another view, for a zoom that glides.
    pub(crate) fn toward(&self, to: &Self, share: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Self {
            at: point(mix(self.at.x, to.at.x), mix(self.at.y, to.at.y)),
            zoom: mix(self.zoom, to.zoom),
        }
    }
}

/// How far a fit may shrink a graph.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fit {
    pub least: f32,
    /// A narrow canvas goes under `least` so the drawing's width fits it.
    pub narrow: bool,
    /// How far under `least` a drawing goes whose height alone does not fit.
    pub tall: Option<f32>,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            least: FIT_MIN_ZOOM,
            narrow: true,
            tall: None,
        }
    }
}

impl Fit {
    /// The room a canvas has for a graph drawn as small as a fit goes, in the graph's own points and
    /// in steps, so a resize lays the graph out again only past one. A canvas as tall as its drawing
    /// has none of its own down.
    pub(crate) fn room(&self, canvas: Size<f32>, fitted: bool) -> Size<f32> {
        let narrow = self.narrow && canvas.width < NARROW;
        let across = if narrow {
            self.least.min(NARROW_MIN_ZOOM)
        } else {
            self.least
        };
        let down = self.tall.map_or(self.least, |tall| tall.min(self.least));
        let room = |length: f32, zoom: f32| (length * (1.0 - 2.0 * FIT_PADDING) / zoom / ROOM_STEP).floor() * ROOM_STEP;
        size(
            room(canvas.width, across),
            if fitted { 0.0 } else { room(canvas.height, down) },
        )
    }

    /// The least zoom on a canvas this wide.
    fn floor(&self, canvas: f32, drawing: f32) -> f32 {
        if !self.narrow || canvas >= NARROW {
            return self.least;
        }
        let across = if drawing > 0.0 {
            canvas * (1.0 - 2.0 * FIT_PADDING) / drawing
        } else {
            self.least
        };
        self.least.min(across.max(NARROW_MIN_ZOOM))
    }

    /// The least zoom of a first fit: the floor, or under it for a drawing only too tall.
    fn least_for(&self, canvas: Size<f32>, drawing: Size<f32>) -> f32 {
        let least = self.floor(canvas.width, drawing.width);
        let tall = self.tall.unwrap_or(least).min(least);
        let room = 1.0 - 2.0 * FIT_PADDING;
        let fits = |canvas: f32, drawing: f32| if drawing > 0.0 { canvas * room / drawing } else { least };
        let down = fits(canvas.height, drawing.height);
        if tall >= least || down >= least {
            return least;
        }
        let tall = tall.max(down);
        if fits(canvas.width, drawing.width) >= tall {
            tall
        } else {
            least
        }
    }

    /// The whole drawing in the middle of the canvas; what does not fit at the least zoom hangs
    /// off the far edges, start first. `top` is kept clear, for a toolbar. A `fitted` frame keeps
    /// its own ground above and below in place of a share of its height.
    pub(crate) fn view(&self, canvas: Size<f32>, drawing: Bounds<f32>, top: f32, fitted: bool) -> GraphView {
        let canvas = Size {
            height: canvas.height - top,
            ..canvas
        };
        let size = drawing.size;
        if canvas.width <= 0.0 || canvas.height <= 0.0 || size.width <= 0.0 || size.height <= 0.0 {
            return GraphView::default();
        }
        let pad = |length: f32| length * SIDE;
        let above = if fitted {
            FITTED_GROUND / 2.0
        } else {
            pad(canvas.height)
        };
        let across = (canvas.width - 2.0 * pad(canvas.width)) / size.width;
        let down = (canvas.height - 2.0 * above) / size.height;
        let zoom = across.min(down).min(FIT_MAX_ZOOM).max(self.least_for(canvas, size));
        let place = |start: f32, length: f32, room: f32| {
            if length * zoom <= room {
                (room - length * zoom) / 2.0 - start * zoom
            } else {
                OVERFLOW_MARGIN - start * zoom
            }
        };
        let at = point(
            place(drawing.origin.x, size.width, canvas.width),
            place(drawing.origin.y, size.height, canvas.height) + top,
        );
        GraphView { at, zoom }
    }

    /// The same, clear of what floats over the canvas's bottom right corner, `held` large with its
    /// margin: where one of the `boxes` would stand under it, the drawing is fitted into the room
    /// beside it, or above it where it is seen much larger there.
    pub(crate) fn view_clear(
        &self,
        canvas: Size<f32>,
        drawing: Bounds<f32>,
        top: f32,
        fitted: bool,
        boxes: &[Bounds<f32>],
        held: Size<f32>,
    ) -> GraphView {
        let kept = size(held.width + CLEAR_GAP, held.height + CLEAR_GAP);
        let corner = Bounds::new(point(canvas.width - kept.width, canvas.height - kept.height), kept);
        let clear = |view: &GraphView| {
            let mut drawn = boxes
                .iter()
                .map(|at| Bounds::new(view.on_canvas(at.origin), at.size * view.zoom));
            !drawn.any(|at| at.intersects(&corner))
        };
        let whole = self.view(canvas, drawing, top, fitted);
        if held.width <= 0.0 || clear(&whole) {
            return whole;
        }
        let above = size(canvas.width, canvas.height - held.height);
        let beside = size(canvas.width - kept.width, canvas.height);
        let [beside, above] = [beside, above].map(|room| {
            let view = self.view(room, drawing, top, fitted);
            // one too large for the canvas stands under it wherever it starts
            clear(&view).then_some(view)
        });
        match (beside, above) {
            // a little smaller but in the middle, rather than pushed up; a fitted frame has a row of
            // its own for the buttons
            (Some(beside), Some(above)) if !fitted && beside.zoom >= above.zoom * NEARLY => beside,
            (Some(beside), None) => beside,
            (_, above) => above.unwrap_or(whole),
        }
    }

    /// How tall a fitted frame is at a width: the drawing as a fit would draw it, and its ground.
    pub(crate) fn height(&self, drawing: Size<f32>, width: f32) -> f32 {
        if drawing.width <= 0.0 || drawing.height <= 0.0 || width <= 0.0 {
            return FITTED_MIN_HEIGHT;
        }
        let zoom = (width / (drawing.width * (1.0 + FIT_PADDING)))
            .max(self.floor(width, drawing.width))
            .min(FIT_MAX_ZOOM);
        (drawing.height * zoom + FITTED_GROUND).ceil().max(FITTED_MIN_HEIGHT)
    }
}

/// How much `pixels` of a wheel turned away from the reader zoom in, where the wheel scrolls
/// smoothly.
pub(crate) fn wheel_factor(pixels: f32) -> f32 {
    (pixels * 0.002).exp2()
}

/// The same with the control or command key held, held to 15% an event either way.
pub(crate) fn held_wheel_factor(pixels: f32) -> f32 {
    (pixels * 0.01).exp().clamp(1.0 / 1.15, 1.15)
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn drawing(width: f32, height: f32) -> Bounds<f32> {
        Bounds::new(point(0.0, 0.0), size(width, height))
    }

    #[test]
    fn a_small_drawing_is_centered_at_its_own_size() {
        let view = Fit::default().view(size(800.0, 400.0), drawing(400.0, 100.0), 0.0, false);
        assert_eq!((view.zoom, view.at), (1.0, point(200.0, 150.0)));
    }

    #[test]
    fn what_does_not_fit_hangs_off_the_far_edge() {
        let view = Fit::default().view(size(800.0, 400.0), drawing(4000.0, 100.0), 0.0, false);
        assert_eq!((view.zoom, view.at.x), (FIT_MIN_ZOOM, OVERFLOW_MARGIN));
        assert_eq!(view.at.y, (400.0 - 75.0) / 2.0);
    }

    #[test]
    fn a_narrow_canvas_goes_under_the_least_zoom_for_the_width() {
        let fit = Fit::default();
        let view = fit.view(size(300.0, 900.0), drawing(400.0, 400.0), 0.0, false);
        assert!(view.zoom < FIT_MIN_ZOOM && view.zoom >= NARROW_MIN_ZOOM, "{view:?}");
        let kept = Fit { narrow: false, ..fit }.view(size(300.0, 900.0), drawing(400.0, 400.0), 0.0, false);
        assert_eq!(kept.zoom, 0.75);
    }

    #[test]
    fn a_drawing_only_too_tall_goes_to_the_tall_floor() {
        let fit = Fit {
            tall: Some(0.4),
            ..Fit::default()
        };
        let whole = fit.view(size(800.0, 400.0), drawing(300.0, 600.0), 0.0, false);
        assert!(whole.zoom < FIT_MIN_ZOOM && 600.0 * whole.zoom <= 400.0, "{whole:?}");
        let wide = fit.view(size(800.0, 400.0), drawing(3000.0, 600.0), 0.0, false);
        assert_eq!(wide.zoom, FIT_MIN_ZOOM);
    }

    #[test]
    fn a_fit_leaves_the_corner_with_the_buttons_clear() {
        let (fit, canvas, held) = (Fit::default(), size(360.0, 480.0), size(140.0, 52.0));
        let boxes = [Bounds::new(point(0.0, 400.0), size(300.0, 50.0))];
        let drawing = drawing(300.0, 450.0);
        let bottom = |view: GraphView| view.on_canvas(boxes[0].bottom_right()).y;
        assert!(bottom(fit.view(canvas, drawing, 0.0, false)) > 480.0 - 52.0);
        let view = fit.view_clear(canvas, drawing, 0.0, false, &boxes, held);
        assert!(bottom(view) <= 480.0 - 52.0);
        // nothing moves for what stands clear of it already
        let aside = [Bounds::new(point(0.0, 400.0), size(90.0, 50.0))];
        let same = fit.view_clear(canvas, drawing, 0.0, false, &aside, held);
        assert_eq!(same, fit.view(canvas, drawing, 0.0, false));
    }

    #[test]
    fn a_fitted_frame_holds_its_drawing() {
        let fit = Fit::default();
        assert_eq!(fit.height(size(400.0, 200.0), 800.0), 240.0);
        assert_eq!(fit.height(size(400.0, 20.0), 800.0), FITTED_MIN_HEIGHT);
        let view = fit.view(size(800.0, 240.0), drawing(400.0, 200.0), 0.0, true);
        assert_eq!((view.zoom, view.at.y), (1.0, 20.0));
    }

    #[test]
    fn a_zoom_keeps_what_is_under_the_pointer_and_stops_at_its_ends() {
        let view = GraphView {
            at: point(30.0, 10.0),
            zoom: 1.0,
        };
        let about = point(200.0, 120.0);
        let closer = view.stepped(true, about);
        assert_eq!(closer.zoom, ZOOM_STEP);
        let (was, now) = (view.in_graph(about), closer.in_graph(about));
        assert!((was.x - now.x).abs() < 0.01 && (was.y - now.y).abs() < 0.01);
        let far = (0..20).fold(view, |view, _| view.stepped(false, about));
        assert_eq!(far.zoom, MIN_ZOOM);
    }

    #[test]
    fn a_node_off_the_canvas_is_brought_to_its_middle() {
        let node = Bounds::new(point(900.0, 40.0), size(100.0, 44.0));
        let canvas = size(400.0, 300.0);
        let view = GraphView::default();
        assert!(!view.shows(&node, canvas));
        let moved = view.centered(&node, canvas);
        assert!(moved.shows(&node, canvas));
        assert_eq!(moved.on_canvas(node.center()), point(200.0, 150.0));
    }
}
