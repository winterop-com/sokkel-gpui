//! Image lightbox (sokkel-ui `ImageLightbox`): a picture that opens on top of the full window. The user can zoom into
//! it and go to the next one.

use gpui::{
    App, ElementId, Entity, ImageSource, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels,
    Point, Role, ScrollDelta, SharedString, Size, Window, checkerboard, div, img, point, prelude::*, px, size,
};

use super::image_annotations::{ImageBox, ImageBoxes};
use crate::parts::{loaded_image, pressable, wide_picture};
use crate::widgets::dialog::{Act, DialogState, backdrop, on_top};
use crate::within::{Round, within};
use crate::{
    Button, ControlSize, IconButton, Layer, PaintExt, Side, TextExt, TextRole, Tooltip, Weight, col, eased,
    focus_outline, icons, in_the_dark, over_window, phrase, probe, ring, row, tokens, word,
};

/// One of the pictures in a lightbox.
#[derive(Clone)]
pub struct LightboxImage {
    source: ImageSource,
    name: SharedString,
    boxes: Vec<ImageBox>,
}

impl LightboxImage {
    pub fn new(source: impl Into<ImageSource>, name: impl Into<SharedString>) -> Self {
        Self {
            source: source.into(),
            name: name.into(),
            boxes: Vec::new(),
        }
    }

    /// The things that were found in the picture, each in a box on it, as in an [`crate::ImageAnnotations`].
    pub fn boxes(mut self, boxes: impl IntoIterator<Item = ImageBox>) -> Self {
        self.boxes = boxes.into_iter().collect();
        self
    }
}

/// A picture that opens on top of the window on a press.
///
/// - The wheel, a pinch or the buttons zoom into the open picture, and a drag moves it.
/// - The arrow keys, a swipe and the buttons at its sides go to the other pictures.
/// - Escape, the close button and a press on the background around the picture close it.
#[derive(IntoElement)]
pub struct ImageLightbox {
    id: ElementId,
    image: LightboxImage,
    images: Vec<LightboxImage>,
    index: usize,
    width: Option<Pixels>,
    max_height: Option<Pixels>,
    fill: bool,
    numbered: bool,
    checkered: bool,
    flat: bool,
    framed: Option<Size<Pixels>>,
    open: bool,
}

impl ImageLightbox {
    pub fn new(id: impl Into<ElementId>, source: impl Into<ImageSource>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            image: LightboxImage::new(source, name),
            images: Vec::new(),
            index: 0,
            width: None,
            max_height: None,
            fill: false,
            numbered: false,
            checkered: false,
            flat: false,
            framed: None,
            open: false,
        }
    }

    /// The pictures in the open lightbox, with this one at `index`. The picture on the page can be different, such as a
    /// smaller copy.
    pub fn images(mut self, images: impl IntoIterator<Item = LightboxImage>, index: usize) -> Self {
        self.images = images.into_iter().collect();
        self.index = index;
        self
    }

    /// The width of the picture on the page. Its height comes from the width.
    pub fn width(mut self, width: impl Into<Pixels>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Makes the picture on the page as wide as its container. Its height comes from the width.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// The things that were found in the picture, in boxes on it, both on the page and in the open lightbox. It needs a
    /// width or [`ImageLightbox::fill`].
    pub fn boxes(mut self, boxes: impl IntoIterator<Item = ImageBox>) -> Self {
        self.image = self.image.boxes(boxes);
        self
    }

    /// Starts each tag with the position of its box among them, counted from 1.
    pub fn numbered(mut self) -> Self {
        self.numbered = true;
        self
    }

    /// The maximum height of the picture on the page. The full picture shows within this height and the available
    /// width.
    pub fn max_height(mut self, height: impl Into<Pixels>) -> Self {
        self.max_height = Some(height.into());
        self
    }

    /// Shows the open picture on a checkered background, which is visible through its transparent parts.
    pub fn checkered(mut self) -> Self {
        self.checkered = true;
        self
    }

    /// Without corners of its own, in a frame of the page's.
    pub(crate) fn flat(mut self) -> Self {
        self.flat = true;
        self
    }

    /// With an edge and the corners of a card, as a picture sent with a message has: in its own
    /// proportions, no larger than `room`.
    pub(crate) fn framed(mut self, room: Size<Pixels>) -> Self {
        self.framed = Some(room);
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
}

impl RenderOnce for ImageLightbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let first = self.open;
        let open = window.use_keyed_state((self.id.clone(), "open"), cx, |_, _| first);
        let shown = *open.read(cx);
        let radius = match (self.flat, self.framed.is_some()) {
            (true, _) => px(0.0),
            (_, true) => t.length("radius-lg"),
            _ => t.length("radius-md"),
        };
        let name = word(cx, "imageLightbox.open");
        let (press, own) = {
            let name = format!("{name}: {}", self.image.name);
            pressable((self.id.clone(), "picture"), name, window, cx)
        };
        let framed = self.framed.map(|room| {
            let own = loaded_image(&self.image.source, window, cx).map(|image| image.size(0));
            own.map_or(room, |own| {
                let own = own.map(|side| px(side.0 as f32));
                let scale = (room.width / own.width).min(room.height / own.height).min(1.0);
                own.map(|side| side * scale)
            })
        });
        let source = self.image.source.clone();
        let picture = if self.fill {
            wide_picture(source, radius, window, cx).into_any_element()
        } else {
            img(source)
                .max_w_full()
                .rounded(radius)
                .object_fit(ObjectFit::Contain)
                .when_some(framed, |el, own| {
                    el.w(own.width)
                        .h(own.height)
                        .object_fit(ObjectFit::Cover)
                        .border_1()
                        .border_color(t.color("border"))
                })
                .when_some(self.width, |el, width| el.w(width))
                .when_some(self.max_height, |el, height| el.max_h(height))
                .into_any_element()
        };
        let boxes = self.image.boxes.clone();
        let boxes = (!boxes.is_empty()).then(|| ImageBoxes::new(boxes, self.numbered));
        let opens = open.clone();
        let button = press
            .flex_none()
            .max_w_full()
            .when(self.fill, |el| el.w_full())
            .rounded(radius)
            .child(picture)
            .children(boxes)
            .when(own.visible, |el| {
                el.child(ring(focus_outline(&t), radius.max(t.length("radius-md")), px(0.0)))
            })
            .on_click(move |_, _, cx| {
                opens.update(cx, |open, cx| {
                    *open = true;
                    cx.notify();
                })
            });
        let images = if self.images.is_empty() {
            vec![self.image]
        } else {
            self.images
        };
        let index = self.index.min(images.len() - 1);
        div()
            .id(self.id)
            .flex_none()
            .max_w_full()
            .when(self.fill, |el| el.w_full())
            .child(button)
            .when(shown, |el| {
                el.child(Open {
                    images,
                    start: index,
                    checkered: self.checkered,
                    numbered: self.numbered,
                    open,
                })
            })
    }
}

/// The room between a picture that fits and the stage's edges.
const MARGIN: f32 = 24.0;
/// Each button's step.
const STEP: f32 = 1.5;
/// How far a press moves before it is a drag.
const SLOP: f32 = 6.0;
/// How far a swipe across a picture that fits goes on to the next one.
const SWIPE: f32 = 60.0;
/// How far the zoom goes past the fit: this many times, or twice the picture's own pixels where that
/// is more.
const REACH: f32 = 4.0;

/// The share of its own size a picture is drawn at to fit `room`, never larger than its pixels.
fn fit_scale(image: Size<f32>, room: Size<f32>) -> f32 {
    if image.width <= 0.0 || image.height <= 0.0 {
        return 1.0;
    }
    let share = (room.width / image.width).min(room.height / image.height);
    share.clamp(0.0, 1.0)
}

fn max_zoom(fit: f32) -> f32 {
    if fit > 0.0 { REACH.max(2.0 / fit) } else { REACH }
}

fn clamp_zoom(zoom: f32, most: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(1.0, most.max(1.0))
    } else {
        1.0
    }
}

/// `pan` held so that the picture leaves no gap at an edge it runs over, and stands in the middle of
/// an axis it does not fill.
fn clamp_pan(pan: Point<f32>, drawn: Size<f32>, zoom: f32, stage: Size<f32>) -> Point<f32> {
    let held = |pan: f32, drawn: f32, stage: f32| {
        let spare = ((drawn * zoom - stage) / 2.0).max(0.0);
        pan.clamp(-spare, spare)
    };
    point(
        held(pan.x, drawn.width, stage.width),
        held(pan.y, drawn.height, stage.height),
    )
}

/// The pan that keeps what is under `at`, from the stage's middle, in its place.
fn zoom_at(pan: Point<f32>, at: Point<f32>, from: f32, to: f32) -> Point<f32> {
    let ratio = to / from;
    point(at.x - (at.x - pan.x) * ratio, at.y - (at.y - pan.y) * ratio)
}

/// What a double press goes to: the picture's own pixels, or twice the fit where it is at them.
fn actual_zoom(fit: f32) -> f32 {
    if fit > 0.0 && 1.0 / fit > 1.01 { 1.0 / fit } else { 2.0 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    zoom: f32,
    pan: Point<f32>,
}

const FIT: Look = Look {
    zoom: 1.0,
    pan: Point { x: 0.0, y: 0.0 },
};

impl Look {
    /// Whether `at`, from the stage's middle, is on the picture.
    fn covers(&self, at: Point<f32>, drawn: Size<f32>) -> bool {
        (at.x - self.pan.x).abs() <= drawn.width * self.zoom / 2.0
            && (at.y - self.pan.y).abs() <= drawn.height * self.zoom / 2.0
    }
}

/// The stage and the picture on it as last drawn.
#[derive(Clone, Copy, Default)]
struct Stage {
    size: Size<f32>,
    top: f32,
    drawn: Size<f32>,
    fit: f32,
}

impl Stage {
    /// `at` in the window, from the stage's middle.
    fn off_middle(&self, at: Point<Pixels>) -> Point<f32> {
        point(
            f32::from(at.x) - self.size.width / 2.0,
            f32::from(at.y) - self.top - self.size.height / 2.0,
        )
    }

    fn zoomed(&self, look: Look, to: f32, at: Point<f32>) -> Look {
        let zoom = clamp_zoom(to, max_zoom(self.fit));
        let pan = zoom_at(look.pan, at, look.zoom, zoom);
        Look {
            zoom,
            pan: clamp_pan(pan, self.drawn, zoom, self.size),
        }
    }
}

struct Held {
    from: Point<f32>,
    look: Look,
    moved: bool,
    on_picture: bool,
}

struct Viewer {
    index: usize,
    count: usize,
    look: Look,
    /// Where an eased change began, and how many there were.
    before: Look,
    turn: usize,
    stage: Stage,
    held: Option<Held>,
}

impl Viewer {
    fn go(&mut self, step: isize) {
        if self.count > 1 {
            self.index = self.index.wrapping_add_signed(step + self.count as isize) % self.count;
            (self.look, self.before) = (FIT, FIT);
        }
    }

    /// Goes to `look`, which a button or a key moves over a moment.
    fn ease(&mut self, look: Look) {
        self.before = self.look;
        self.look = look;
        self.turn += 1;
    }

    fn follow(&mut self, look: Look) {
        (self.look, self.before) = (look, look);
    }

    fn step(&mut self, by: f32) {
        self.ease(self.stage.zoomed(self.look, self.look.zoom * by, Point::default()));
    }

    fn toggle(&mut self, at: Point<f32>) {
        let look = match self.look.zoom > 1.01 {
            true => FIT,
            false => self.stage.zoomed(self.look, actual_zoom(self.stage.fit), at),
        };
        self.ease(look);
    }

    fn drag(&mut self, at: Point<f32>) {
        let stage = self.stage;
        let Some(held) = &mut self.held else { return };
        let by = at - held.from;
        held.moved |= by.x.hypot(by.y) >= SLOP;
        if held.moved && held.look.zoom > 1.0 {
            let look = Look {
                zoom: held.look.zoom,
                pan: clamp_pan(held.look.pan + by, stage.drawn, held.look.zoom, stage.size),
            };
            self.follow(look);
        }
    }

    /// Whether the press that ends at `at` closes the picture.
    fn release(&mut self, at: Point<f32>, presses: usize) -> bool {
        let Some(held) = self.held.take() else { return false };
        let swiped = at.x - held.from.x;
        if held.look.zoom <= 1.0 && swiped.abs() > SWIPE {
            self.go(if swiped < 0.0 { 1 } else { -1 });
        } else if !held.moved && !held.on_picture {
            return true;
        } else if !held.moved && presses == 2 {
            self.toggle(at);
        }
        false
    }
}

/// The pictures over the window, while they are open.
#[derive(IntoElement)]
struct Open {
    images: Vec<LightboxImage>,
    start: usize,
    checkered: bool,
    numbered: bool,
    open: Entity<bool>,
}

impl RenderOnce for Open {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (start, count) = (self.start, self.images.len());
        let dialog = window.use_keyed_state("lightbox", cx, DialogState::new);
        let viewer = window.use_keyed_state("viewer", cx, |_, _| Viewer {
            index: start,
            count,
            look: FIT,
            before: FIT,
            turn: 0,
            stage: Stage::default(),
            held: None,
        });
        viewer.update(cx, |viewer, _| {
            viewer.count = count;
            viewer.index = viewer.index.min(count - 1);
        });
        let open = self.open;
        let close: Act = std::rc::Rc::new(move |_, cx| {
            open.update(cx, |open, cx| {
                *open = false;
                cx.notify();
            })
        });
        let (images, checkered, numbered) = (self.images, self.checkered, self.numbered);
        over_window(Layer::Dialog, move |room, window, cx| {
            let t = tokens(window, cx);
            let focus = dialog.read(cx).focus.clone();
            let top = on_top(&dialog, window, cx);
            let sheet = Sheet {
                images,
                checkered,
                numbered,
                room,
                viewer: viewer.clone(),
                close: close.clone(),
            };
            let sheet = in_the_dark(sheet, cx).into_any_element();
            let keys = move |event: &KeyDownEvent, _: &mut Window, cx: &mut App| {
                let key = event.keystroke.key_char.as_deref().unwrap_or(&event.keystroke.key);
                let held = event.keystroke.modifiers;
                if !top || held.platform || held.control || held.alt {
                    return;
                }
                let act: fn(&mut Viewer) = match (event.keystroke.key.as_str(), key) {
                    ("right", _) => |viewer| viewer.go(1),
                    ("left", _) => |viewer| viewer.go(-1),
                    (_, "+" | "=") => |viewer| viewer.step(STEP),
                    (_, "-") => |viewer| viewer.step(1.0 / STEP),
                    (_, "0") => |viewer| viewer.ease(FIT),
                    _ => return,
                };
                cx.stop_propagation();
                viewer.update(cx, |viewer, cx| {
                    act(viewer);
                    cx.notify();
                });
            };
            div().on_key_down(keys).child(backdrop(
                "lightbox".into(),
                &focus,
                room,
                &t,
                false,
                None,
                Some(close),
                sheet,
            ))
        })
    }
}

/// What stands over the window, drawn in the dark whatever the page wears, as a room for pictures is.
#[derive(IntoElement)]
struct Sheet {
    images: Vec<LightboxImage>,
    checkered: bool,
    numbered: bool,
    room: Size<Pixels>,
    viewer: Entity<Viewer>,
    close: Act,
}

impl RenderOnce for Sheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let bar = t.target(px(32.0)) + px(16.0);
        let index = self.viewer.read(cx).index;
        let image = self.images[index].clone();
        let own = loaded_image(&image.source, window, cx).map(|image| image.size(0).map(|side| side.0 as f32));
        let stage = size(f32::from(self.room.width), f32::from(self.room.height - bar));
        let room = stage.map(|side| (side - MARGIN * 2.0).max(0.0));
        let fit = own.map_or(1.0, |own| fit_scale(own, room));
        let drawn = own.map_or(room, |own| own.map(|side| side * fit));
        let turn = self.viewer.read(cx).turn;
        let done = eased("turn", turn as f32, window, cx);
        let look = self.viewer.update(cx, |viewer, _| {
            viewer.stage = Stage {
                size: stage,
                top: f32::from(bar),
                drawn,
                fit,
            };
            let share = (1.0 - (turn as f32 - done)).clamp(0.0, 1.0);
            let mix = |from: f32, to: f32| from + (to - from) * share;
            let (from, to) = (viewer.before, viewer.look);
            Look {
                zoom: mix(from.zoom, to.zoom),
                pan: point(mix(from.pan.x, to.pan.x), mix(from.pan.y, to.pan.y)),
            }
        });
        let end = self.viewer.read(cx).look;

        let act = |act: fn(&mut Viewer)| {
            let viewer = self.viewer.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                viewer.update(cx, |viewer, cx| {
                    act(viewer);
                    cx.notify();
                });
            }
        };
        let many = self.images.len() > 1;
        let zoomed = end.zoom > 1.01;
        let scale = word(
            cx,
            if zoomed {
                "imageLightbox.fit"
            } else {
                "imageLightbox.actual"
            },
        );
        let count = many.then(|| {
            let args = [("index", (index + 1).into()), ("total", self.images.len().into())];
            div()
                .flex_none()
                .px(px(4.0))
                .weight(&t, Weight::Medium)
                .tabular()
                .child(phrase(cx, "imageLightbox.count", &args))
        });
        let close = self.close.clone();
        let head = row()
            .flex_none()
            .h(bar)
            .min_w_0()
            .gap(px(4.0))
            .px(px(12.0))
            .text_role(&t, TextRole::Sm)
            .children(count)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px(px(4.0))
                    .text_color(t.color("muted-foreground"))
                    .child(image.name.clone()),
            )
            .child(
                IconButton::new("zoom-out", icons::ZOOM_OUT, word(cx, "imageLightbox.zoomOut"))
                    .side(Side::Bottom)
                    .disabled(end.zoom <= 1.0)
                    .on_click(act(|viewer| viewer.step(1.0 / STEP))),
            )
            .child(
                row().min_w(px(56.0)).justify_center().tabular().child(
                    Button::new("scale", format!("{}%", (end.zoom * fit * 100.0).round()))
                        .ghost()
                        .size(ControlSize::Sm)
                        .named(scale.clone())
                        .tooltip(Tooltip::new(scale).side(Side::Bottom))
                        .on_click(act(|viewer| viewer.toggle(Point::default()))),
                ),
            )
            .child(
                IconButton::new("zoom-in", icons::ZOOM_IN, word(cx, "imageLightbox.zoomIn"))
                    .side(Side::Bottom)
                    .disabled(end.zoom >= max_zoom(fit))
                    .on_click(act(|viewer| viewer.step(STEP))),
            )
            .child(
                IconButton::new("close", icons::X, word(cx, "imageLightbox.close"))
                    .side(Side::Bottom)
                    .on_click(move |_, window, cx| close(window, cx)),
            );

        let whole = drawn.map(|side| side * look.zoom);
        let radius = t.radius(if self.checkered { "surface" } else { "control" });
        let picture = div()
            .absolute()
            .left(px((stage.width - whole.width) / 2.0 + look.pan.x))
            .top(px((stage.height - whole.height) / 2.0 + look.pan.y))
            .w(px(whole.width))
            .h(px(whole.height))
            .rounded(radius)
            .elevation(&t, "pop")
            .when(self.checkered, |el| {
                // a pattern is measured in the screen's own pixels
                let squares = checkerboard(t.color("muted"), 8.0 * window.scale_factor());
                el.bg(t.color("background"))
                    .child(div().absolute().inset_0().rounded(radius).bg(squares))
            })
            .child(
                img(image.source)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(radius)
                    .object_fit(ObjectFit::Contain),
            )
            .when(self.checkered, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .border_1()
                        .border_color(t.color("border-strong")),
                )
            })
            .when(!image.boxes.is_empty(), |el| {
                el.child(ImageBoxes::new(image.boxes, self.numbered))
            });
        let side = |id: &'static str, icon, name, side: Side, act| {
            row()
                .absolute()
                .top_0()
                .bottom_0()
                .map(|el| match side {
                    Side::Left => el.right(px(12.0)),
                    _ => el.left(px(12.0)),
                })
                .child(
                    div()
                        .rounded_full()
                        .bg(t.color_at("background", 0.7))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(within(
                            Round(true),
                            IconButton::new(id, icon, word(cx, name))
                                .size(ControlSize::Md)
                                .side(side)
                                .on_click(act),
                        )),
                )
        };
        let sides = many.then(|| {
            let before = act(|viewer| viewer.go(-1));
            let next = act(|viewer| viewer.go(1));
            [
                side(
                    "previous",
                    icons::CHEVRON_LEFT,
                    "imageLightbox.previous",
                    Side::Right,
                    before,
                )
                .into_any_element(),
                side("next", icons::CHEVRON_RIGHT, "imageLightbox.next", Side::Left, next).into_any_element(),
            ]
        });
        let hears = |act: fn(&mut Viewer, Point<f32>)| {
            let viewer = self.viewer.clone();
            move |at: Point<Pixels>, cx: &mut App| {
                viewer.update(cx, |viewer, cx| {
                    let at = viewer.stage.off_middle(at);
                    act(viewer, at);
                    cx.notify();
                });
            }
        };
        let press = hears(|viewer, at| {
            viewer.held = Some(Held {
                from: at,
                look: viewer.look,
                moved: false,
                on_picture: viewer.look.covers(at, viewer.stage.drawn),
            });
        });
        let drag = hears(Viewer::drag);
        let zoom = {
            let viewer = self.viewer.clone();
            move |at: Point<Pixels>, by: f32, cx: &mut App| {
                viewer.update(cx, |viewer, cx| {
                    let look = viewer.look;
                    let at = viewer.stage.off_middle(at);
                    viewer.follow(viewer.stage.zoomed(look, look.zoom * by, at));
                    cx.notify();
                });
            }
        };
        let pinch = zoom.clone();
        let release = {
            let (viewer, close) = (self.viewer.clone(), self.close.clone());
            move |event: &MouseUpEvent, window: &mut Window, cx: &mut App| {
                let shut = viewer.update(cx, |viewer, cx| {
                    cx.notify();
                    let at = viewer.stage.off_middle(event.position);
                    viewer.release(at, event.click_count)
                });
                if shut {
                    close(window, cx);
                }
            }
        };
        let away = release.clone();
        let place = div()
            .id("stage")
            .role(Role::Image)
            .aria_label(image.name.clone())
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .map(|el| match end.zoom > 1.0 {
                true => el.cursor_grab(),
                false => el.cursor_pointer(),
            })
            .child(picture)
            .child(probe(image.name))
            .children(sides.into_iter().flatten())
            .on_mouse_down(MouseButton::Left, move |event, _, cx| press(event.position, cx))
            .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                if event.dragging() {
                    drag(event.position, cx);
                }
            })
            .on_mouse_up(MouseButton::Left, release)
            .on_mouse_up_out(MouseButton::Left, away)
            .on_scroll(move |event, _, cx| {
                cx.stop_propagation();
                let by = match event.delta {
                    ScrollDelta::Pixels(by) => f32::from(by.y),
                    ScrollDelta::Lines(by) => by.y * 20.0,
                };
                let speed = if event.modifiers.control { 0.01 } else { 0.002 };
                zoom(event.position, (by * speed).exp(), cx);
            })
            .on_pinch(move |event, _, cx| pinch(event.position, 1.0 + event.delta, cx));
        col()
            .id("sheet")
            .role(Role::Dialog)
            .aria_label(word(cx, "imageLightbox.open"))
            .occlude()
            .size_full()
            .bg(t.color_at("shade", 0.85))
            .text_color(t.color("foreground"))
            .child(head)
            .child(place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_whole_and_never_past_its_own_pixels() {
        let room = |width, height| size(width, height);
        assert_eq!(fit_scale(size(1600.0, 1200.0), room(800.0, 800.0)), 0.5);
        assert_eq!(fit_scale(size(1000.0, 2000.0), room(800.0, 500.0)), 0.25);
        assert_eq!(fit_scale(size(200.0, 100.0), room(800.0, 800.0)), 1.0);
        assert_eq!(fit_scale(size(0.0, 0.0), room(800.0, 800.0)), 1.0);
    }

    #[test]
    fn the_zoom_is_held_between_the_fit_and_the_most() {
        assert_eq!((max_zoom(1.0), max_zoom(0.1)), (4.0, 20.0));
        assert_eq!(
            [0.4, 2.5, 9.0, f32::NAN].map(|zoom| clamp_zoom(zoom, 4.0)),
            [1.0, 2.5, 4.0, 1.0]
        );
        assert_eq!((actual_zoom(0.25), actual_zoom(1.0)), (4.0, 2.0));
    }

    #[test]
    fn a_picture_leaves_no_gap_at_an_edge_it_runs_over() {
        let (drawn, stage) = (size(400.0, 300.0), size(800.0, 600.0));
        assert_eq!(clamp_pan(point(50.0, -40.0), drawn, 1.5, stage), point(0.0, 0.0));
        assert_eq!(clamp_pan(point(500.0, -500.0), drawn, 3.0, stage), point(200.0, -150.0));
        assert_eq!(clamp_pan(point(-120.0, 90.0), drawn, 3.0, stage), point(-120.0, 90.0));
    }

    #[test]
    fn what_is_under_the_pointer_keeps_its_place() {
        assert_eq!(
            zoom_at(point(0.0, 0.0), point(100.0, -50.0), 1.0, 2.0),
            point(-100.0, 50.0)
        );
        assert_eq!(zoom_at(point(30.0, 20.0), point(0.0, 0.0), 2.0, 4.0), point(60.0, 40.0));
    }

    #[test]
    fn a_press_beside_the_picture_closes_and_a_swipe_goes_on() {
        let mut viewer = Viewer {
            index: 0,
            count: 3,
            look: FIT,
            before: FIT,
            turn: 0,
            stage: Stage {
                size: size(800.0, 600.0),
                top: 48.0,
                drawn: size(400.0, 300.0),
                fit: 0.5,
            },
            held: None,
        };
        let press = |viewer: &mut Viewer, from: Point<f32>, to: Point<f32>| {
            viewer.held = Some(Held {
                from,
                look: viewer.look,
                moved: false,
                on_picture: viewer.look.covers(from, viewer.stage.drawn),
            });
            viewer.drag(to);
            viewer.release(to, 1)
        };
        assert!(!press(&mut viewer, point(150.0, 100.0), point(150.0, 100.0)));
        assert!(press(&mut viewer, point(250.0, 0.0), point(250.0, 0.0)));
        assert!(!press(&mut viewer, point(100.0, 0.0), point(180.0, 0.0)));
        assert_eq!(viewer.index, 2, "back from the first is the last");
        viewer.toggle(Point::default());
        assert_eq!(viewer.look.zoom, 2.0);
        assert!(!press(&mut viewer, point(250.0, 0.0), point(250.0, 0.0)));
        press(&mut viewer, point(0.0, 0.0), point(300.0, 0.0));
        assert_eq!(
            (viewer.index, viewer.look.pan),
            (2, point(0.0, 0.0)),
            "it does not run over"
        );
    }
}
