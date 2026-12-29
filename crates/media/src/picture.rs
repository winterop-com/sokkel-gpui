//! The picture of a video: the frame that the app decoded, complete in its box. The layers on top
//! of it (detections, zones) move with it. A view can show only a part of it.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Canvas, ElementId, ImageSource, Pixels, RenderImage, Size, Window, canvas, div, fill,
    point, prelude::*, px, size,
};
pub(crate) use sokkel_gpui::parts::loaded_image as loaded;
use sokkel_gpui::{col, row, tokens};

use crate::VideoFollow;

/// The picture's shape until its first frame says otherwise.
const WIDE: f32 = 16.0 / 9.0;

/// A part of the picture, in shares of its size from its top left corner: `x` and `w` of its width,
/// `y` and `h` of its height, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureRegion {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PictureRegion {
    pub const WHOLE: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };

    /// Itself, or the whole picture where it is no part of one: a side of nothing, or not a number.
    fn or_whole(self) -> Self {
        let there = [self.x, self.y, self.w, self.h].iter().all(|each| each.is_finite());
        if there && self.w > 0.0 && self.h > 0.0 {
            self
        } else {
            Self::WHOLE
        }
    }

    fn toward(self, to: Self, share: f32) -> Self {
        if share >= 1.0 {
            // rounding could stop just short of it
            return to;
        }
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Self {
            x: mix(self.x, to.x),
            y: mix(self.y, to.y),
            w: mix(self.w, to.w),
            h: mix(self.h, to.h),
        }
    }
}

/// An image's width over its height.
pub(crate) fn aspect_of(image: &RenderImage) -> f32 {
    let size = image.size(0);
    size.width.0.max(1) as f32 / size.height.0.max(1) as f32
}

/// What an app gives as the current frame.
enum Source {
    Image(ImageSource),
    #[cfg(target_os = "macos")]
    Surface(crate::VideoSurface),
}

/// A frame that is there to be drawn.
enum Shown {
    Image(Arc<RenderImage>),
    #[cfg(target_os = "macos")]
    Surface(crate::VideoSurface),
}

impl Shown {
    fn aspect(&self) -> f32 {
        match self {
            Self::Image(image) => aspect_of(image),
            #[cfg(target_os = "macos")]
            Self::Surface(surface) => surface.aspect(),
        }
    }

    fn draw(self, radius: Pixels, place: impl FnOnce(Bounds<Pixels>) -> Bounds<Pixels> + 'static) -> Canvas<()> {
        match self {
            Self::Image(image) => frame(image, radius, place),
            // the box around it cuts what a view leaves out
            #[cfg(target_os = "macos")]
            Self::Surface(surface) => canvas(
                |_, _, _| (),
                move |bounds, _, window, _| window.paint_surface(place(bounds), surface.buffer()),
            )
            .absolute()
            .inset_0(),
        }
    }
}

/// Paints an image over the `relative()` box it is put in, cut to the box and its corners, where
/// `place` puts the whole of it.
pub(crate) fn frame(
    image: Arc<RenderImage>,
    radius: Pixels,
    place: impl FnOnce(Bounds<Pixels>) -> Bounds<Pixels> + 'static,
) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let whole = place(bounds);
            window.paint_image(bounds, whole, radius.into(), image, 0, false).ok();
        },
    )
    .absolute()
    .inset_0()
}

/// Where a picture of this shape stands when all of it is shown in `room`.
pub(crate) fn contained(room: Bounds<Pixels>, aspect: f32) -> Bounds<Pixels> {
    let width = room.size.width.min(room.size.height * aspect);
    let within = size(width, width / aspect);
    Bounds::centered_at(room.center(), within)
}

/// Where the whole picture stands when `region` of it fills `room`: scaled up, never down, the
/// region's middle in the room's middle, held so that no edge the picture covered is left bare, and
/// centered on an axis it does not fill.
fn viewed(room: Size<Pixels>, aspect: f32, region: PictureRegion) -> Bounds<Pixels> {
    if room.width <= px(0.0) || room.height <= px(0.0) {
        return Bounds::default();
    }
    let picture = contained(Bounds::new(point(px(0.0), px(0.0)), room), aspect);
    let scale = (room.width / (picture.size.width * region.w))
        .min(room.height / (picture.size.height * region.h))
        .max(1.0);
    let axis = |room: Pixels, length: Pixels, at: f32, extent: f32| {
        let length = length * scale;
        if length <= room {
            (room - length) / 2.0
        } else {
            (room / 2.0 - length * (at + extent / 2.0)).clamp(room - length, px(0.0))
        }
    };
    let origin = point(
        axis(room.width, picture.size.width, region.x, region.w),
        axis(room.height, picture.size.height, region.y, region.h),
    );
    Bounds::new(origin, picture.size.map(|side| side * scale))
}

/// The view on its way to another part of the picture.
struct Glide {
    from: PictureRegion,
    to: PictureRegion,
    since: Instant,
}

/// The picture of a video: its current frame in a dark box with the shape of the frame. The app
/// plays the video and gives each frame as an image, or on macOS as a [`VideoSurface`](crate::VideoSurface).
#[derive(IntoElement)]
pub struct VideoPicture {
    id: ElementId,
    frame: Source,
    layers: Vec<AnyElement>,
    overlay: Option<AnyElement>,
    view: Option<PictureRegion>,
    follow: Option<VideoFollow>,
    fills: bool,
    square: bool,
}

impl VideoPicture {
    pub fn new(id: impl Into<ElementId>, frame: impl Into<ImageSource>) -> Self {
        Self::of(id.into(), Source::Image(frame.into()))
    }

    /// A picture whose frame is still in the memory of the video decoder. Its corners, and those of
    /// a [`VideoPlayer`](crate::VideoPlayer) around it, are square, because gpui cannot round them.
    #[cfg(target_os = "macos")]
    pub fn surface(id: impl Into<ElementId>, frame: crate::VideoSurface) -> Self {
        Self::of(id.into(), Source::Surface(frame)).square(true)
    }

    fn of(id: ElementId, frame: Source) -> Self {
        Self {
            id,
            frame,
            layers: Vec::new(),
            overlay: None,
            view: None,
            follow: None,
            fills: false,
            square: false,
        }
    }

    /// Adds a layer on top of the picture itself, inside any bars. It moves with the view. An
    /// example is a [`crate::DetectionOverlay`].
    pub fn layer(mut self, layer: impl IntoElement) -> Self {
        self.layers.push(layer.into_any_element());
        self
    }

    /// Adds an element in the top corner of the picture, for any view of the picture.
    pub fn overlay(mut self, overlay: impl IntoElement) -> Self {
        self.overlay = Some(overlay.into_any_element());
        self
    }

    /// The part of the picture that fills the box. The view moves to it smoothly. Without a part,
    /// the full picture shows.
    pub fn view(mut self, region: impl Into<Option<PictureRegion>>) -> Self {
        self.view = region.into();
        self
    }

    /// Keeps the view on a detection, with its banner in the corner.
    pub fn follow(mut self, follow: impl Into<Option<VideoFollow>>) -> Self {
        self.follow = follow.into();
        self
    }

    /// Makes the picture as large as its box, which must be `relative()` or have a size. Without
    /// it, the picture is as wide as its container, with the shape of the frame.
    pub fn fill(mut self) -> Self {
        self.fills = true;
        self
    }

    /// Without round corners, as over the whole window.
    pub(crate) fn square(mut self, square: bool) -> Self {
        self.square |= square;
        self
    }

    pub(crate) fn is_square(&self) -> bool {
        self.square
    }
}

impl RenderOnce for VideoPicture {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let shown = match self.frame {
            Source::Image(source) => loaded(&source, window, cx).map(Shown::Image),
            #[cfg(target_os = "macos")]
            Source::Surface(surface) => Some(Shown::Surface(surface)),
        };
        let aspect = shown.as_ref().map_or(WIDE, Shown::aspect);
        if let Some(follow) = self.follow.take() {
            self.view = follow.view(window, cx);
            self.overlay = Some(follow.into_any_element());
        }
        let wanted = self.view.map_or(PictureRegion::WHOLE, PictureRegion::or_whole);
        let clock = cx.background_executor().now();
        let glide = window.use_keyed_state((self.id.clone(), "view"), cx, |_, _| Glide {
            from: wanted,
            to: wanted,
            since: clock,
        });
        let still = cx.reduce_motion();
        let region = glide.update(cx, |glide, _| {
            let share = ((clock - glide.since).as_secs_f32() / t.duration("motion-base").as_secs_f32()).min(1.0);
            let now = glide.from.toward(glide.to, 1.0 - (1.0 - share).powi(3));
            if still {
                (glide.from, glide.to) = (wanted, wanted);
                return wanted;
            }
            if glide.to != wanted {
                (glide.from, glide.to, glide.since) = (now, wanted, clock);
            }
            if now != wanted {
                window.request_animation_frame();
            }
            now
        });
        let radius = if self.square { px(0.0) } else { t.radius("surface") };
        let layers = self.layers;
        let inside = gpui::container_query(move |room, _, _| {
            let at = viewed(room, aspect, region);
            div()
                .relative()
                .size_full()
                .overflow_hidden()
                .children(
                    shown
                        .map(|shown| shown.draw(radius, move |bounds| Bounds::new(bounds.origin + at.origin, at.size))),
                )
                .child(
                    div()
                        .absolute()
                        .left(at.origin.x)
                        .top(at.origin.y)
                        .w(at.size.width)
                        .h(at.size.height)
                        .children(layers),
                )
        });
        col()
            .id(self.id)
            .relative()
            .w_full()
            .map(|b| if self.fills { b.h_full() } else { b.aspect_ratio(aspect) })
            .rounded(radius)
            .bg(t.color("terminal"))
            .child(inside)
            .children(self.overlay.map(|overlay| {
                row()
                    .absolute()
                    .top(px(8.0))
                    .left(px(8.0))
                    .right(px(8.0))
                    .child(overlay)
            }))
    }
}

/// A fade up from the picture's ground, for words over its foot.
pub(crate) fn foot_fade(ink: gpui::Hsla, radius: Pixels) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let ground = gpui::linear_gradient(
                0.0,
                gpui::linear_color_stop(ink, 0.0),
                gpui::linear_color_stop(ink.opacity(0.0), 1.0),
            );
            let corners = gpui::Corners {
                bottom_left: radius,
                bottom_right: radius,
                ..Default::default()
            };
            window.paint_quad(fill(bounds, ground).corner_radii(corners));
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Size<Pixels> = Size {
        width: px(400.0),
        height: px(200.0),
    };

    #[test]
    fn a_picture_of_another_shape_leaves_bars() {
        let at = contained(Bounds::new(point(px(0.0), px(0.0)), ROOM), 1.0);
        assert_eq!(at, Bounds::new(point(px(100.0), px(0.0)), size(px(200.0), px(200.0))));
        assert_eq!(viewed(ROOM, 1.0, PictureRegion::WHOLE), at);
        // a box with no room yet
        assert_eq!(
            viewed(size(px(400.0), px(0.0)), 1.0, PictureRegion::WHOLE),
            Bounds::default()
        );
    }

    #[test]
    fn a_view_fills_the_room_and_leaves_no_edge_bare() {
        let quarter = |x: f32, y: f32| PictureRegion { x, y, w: 0.5, h: 0.5 };
        let middle = viewed(ROOM, 2.0, quarter(0.25, 0.25));
        assert_eq!(
            middle,
            Bounds::new(point(px(-200.0), px(-100.0)), size(px(800.0), px(400.0)))
        );
        let corner = viewed(ROOM, 2.0, quarter(0.9, 0.9));
        assert_eq!(corner.origin, point(px(-400.0), px(-200.0)));
        // a narrow picture grows into its bars first
        let narrow = viewed(ROOM, 1.0, quarter(0.25, 0.25));
        assert_eq!(narrow.size, size(px(400.0), px(400.0)));
        assert_eq!(narrow.origin.x, px(0.0));
    }

    #[test]
    fn a_glide_ends_on_the_very_part_it_was_sent_to() {
        let from = PictureRegion {
            x: 0.1,
            y: 0.2,
            w: 0.7,
            h: 0.3,
        };
        let to = PictureRegion {
            x: 0.3,
            y: 0.61,
            w: 0.2,
            h: 0.2,
        };
        assert_eq!(from.toward(to, 1.0), to);
    }

    #[test]
    fn a_part_with_no_side_is_the_whole_picture() {
        for (w, h) in [(0.0, 0.5), (0.5, -0.1), (f32::NAN, 0.5)] {
            assert_eq!(PictureRegion { x: 0.1, y: 0.1, w, h }.or_whole(), PictureRegion::WHOLE);
        }
    }
}
