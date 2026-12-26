//! Camera wall (sokkel-design `parts/camera-wall`): cameras side by side, as in a control room. The
//! camera with the focus is first, and is two tiles wide.

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, ImageSource, Role, SharedString, Window, div, prelude::*, px, relative};
use sokkel_gpui::{
    ControlSize, Icon, IconButton, PaintExt, TextExt, TextRole, Tokens, Tooltip, Weight, dot, focus, icons, live,
    phrase, probe, ring, row, spinner, tokens, within, word,
};

use crate::TileMin;
use crate::detection_gallery::around;
use crate::picture::{aspect_of, contained, foot_fade, frame, loaded};
use crate::tiles::{Tiling, tiles};
use crate::video_player::PlayerControls;

/// The state of the feed of a camera. `Asleep` is a camera on a battery, which rests until a user
/// wants to see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraState {
    Live,
    Recording,
    Offline,
    Connecting,
    Asleep,
}

impl CameraState {
    fn word(self) -> &'static str {
        match self {
            Self::Live => "cameraWall.live",
            Self::Recording => "cameraWall.recording",
            Self::Offline => "cameraWall.offline",
            Self::Connecting => "cameraWall.connecting",
            Self::Asleep => "cameraWall.asleep",
        }
    }
}

/// A short fact about the condition of a camera, such as its battery.
#[derive(Clone, Debug)]
pub struct CameraFact {
    pub label: SharedString,
    pub value: SharedString,
    pub icon: Option<Icon>,
}

impl CameraFact {
    /// A fact. `label` shows on hover, and `value` is the app's own text: `84%`, `1.2 s`.
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            icon: None,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// One camera on a wall.
pub struct Camera {
    id: SharedString,
    name: SharedString,
    state: CameraState,
    frame: Option<ImageSource>,
    picture: Option<AnyElement>,
    detections: usize,
    alert: bool,
    facts: Vec<CameraFact>,
}

impl Camera {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, state: CameraState) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            state,
            frame: None,
            picture: None,
            detections: 0,
            alert: false,
            facts: Vec::new(),
        }
    }

    /// The current frame of the feed, or the last frame of a camera that is asleep.
    pub fn frame(mut self, frame: impl Into<ImageSource>) -> Self {
        self.frame = Some(frame.into());
        self
    }

    /// The app's own drawing of the feed, such as a [`crate::VideoPicture`] with a
    /// [`crate::DetectionOverlay`]. It fills the tile and gets its own presses. A
    /// [`crate::VideoPlayer`] draws no controls here, because the tile shows the name and the
    /// state.
    pub fn picture(mut self, picture: impl IntoElement) -> Self {
        self.picture = Some(picture.into_any_element());
        self
    }

    /// The number of things that the detector sees now.
    pub fn detections(mut self, count: usize) -> Self {
        self.detections = count;
        self
    }

    /// Whether the camera needs attention.
    pub fn alert(mut self, alert: bool) -> Self {
        self.alert = alert;
        self
    }

    pub fn facts(mut self, facts: impl IntoIterator<Item = CameraFact>) -> Self {
        self.facts = facts.into_iter().collect();
        self
    }
}

type FocusChange = Rc<dyn Fn(&Option<SharedString>, &mut Window, &mut App)>;
type Wake = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct CameraWall {
    id: ElementId,
    cameras: Vec<Camera>,
    focused: Option<SharedString>,
    min: TileMin,
    focus_change: Option<FocusChange>,
    wake: Option<Wake>,
}

impl CameraWall {
    pub fn new(id: impl Into<ElementId>, cameras: impl IntoIterator<Item = Camera>) -> Self {
        Self {
            id: id.into(),
            cameras: cameras.into_iter().collect(),
            focused: None,
            min: TileMin::Sm,
            focus_change: None,
            wake: None,
        }
    }

    /// The camera that is large.
    pub fn focused(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.focused = id.into();
        self
    }

    /// The minimum width of a tile. Below it, the wall has one column less.
    pub fn min(mut self, min: TileMin) -> Self {
        self.min = min;
        self
    }

    /// Makes each tile a button. A press makes the camera large, or puts the large one back.
    pub fn on_focus_change(mut self, change: impl Fn(&Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.focus_change = Some(Rc::new(change));
        self
    }

    /// Called to wake a camera that is asleep. Its tile shows a button for this on top of its last
    /// picture.
    pub fn on_wake(mut self, wake: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.wake = Some(Rc::new(wake));
        self
    }
}

impl RenderOnce for CameraWall {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let large = self
            .focused
            .as_ref()
            .and_then(|id| self.cameras.iter().position(|camera| camera.id == *id));
        let mut cameras: Vec<_> = self.cameras.into_iter().map(Some).collect();
        let tiling = Tiling {
            min: self.min.width(),
            gap: px(8.0),
            row_gap: None,
            height: Rc::new(|width| width * 9.0 / 16.0),
            more: None,
            large,
        };
        div()
            .w_full()
            .child(tiles(tiling, cameras.len(), move |nth, window, cx| {
                let Some(camera) = cameras[nth].take() else {
                    return gpui::Empty.into_any_element();
                };
                let place = Tile {
                    id: ElementId::from((self.id.clone(), camera.id.clone())),
                    large: large == Some(nth),
                    focus_change: self.focus_change.clone(),
                    wake: self.wake.clone(),
                };
                place.draw(camera, &t, window, cx)
            }))
    }
}

struct Tile {
    id: ElementId,
    large: bool,
    focus_change: Option<FocusChange>,
    wake: Option<Wake>,
}

/// A chip on the picture's dark.
fn chip(t: &Tokens) -> gpui::Div {
    row()
        .flex_none()
        .px(px(6.0))
        .py(px(2.0))
        .corner(t, "mini")
        .text_role(t, TextRole::TwoXs)
        .weight(t, Weight::Medium)
        .whitespace_nowrap()
}

impl Tile {
    fn draw(self, camera: Camera, t: &Tokens, window: &mut Window, cx: &mut App) -> AnyElement {
        let paint = |state: &str, piece: &str| t.paint(&format!("camera-wall.base.{state}.{piece}"));
        let radius = t.radius("surface");
        let ink = t.color("terminal-foreground");
        let away = camera.state == CameraState::Offline;
        let asleep = camera.state == CameraState::Asleep;
        let drawn_by_app = camera.picture.is_some();
        let enlarge = phrase(cx, "cameraWall.enlarge", &[("name", camera.name.to_string().into())]);
        let press = self.focus_change.clone().map(|change| {
            let id = (!self.large).then(|| camera.id.clone());
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| change(&id, window, cx)
        });

        let image = camera.frame.as_ref().and_then(|source| loaded(source, window, cx));
        let still = image.filter(|_| !away).map(|image| {
            let aspect = aspect_of(&image);
            let corner = if (aspect - 16.0 / 9.0).abs() < 0.01 {
                radius
            } else {
                px(0.0)
            };
            div()
                .absolute()
                .inset_0()
                .when(asleep, |still| still.opacity(0.6))
                .child(frame(image, corner, move |room| contained(room, aspect)))
        });
        let middle = || row().absolute().inset_0().justify_center();
        let picture = match camera.state {
            CameraState::Offline => Some(
                middle()
                    .child(icons::VIDEO_OFF.size(px(24.0)).ink(ink.opacity(0.5)))
                    .into_any_element(),
            ),
            CameraState::Asleep => Some(match self.wake.clone() {
                Some(wake) => middle()
                    .child(self.wake_button(&camera, wake, t, window, cx))
                    .into_any_element(),
                None => middle()
                    .child(icons::MOON.size(px(24.0)).ink(ink.opacity(0.6)))
                    .into_any_element(),
            }),
            _ => camera
                .picture
                .map(|picture| within(PlayerControls(false), picture))
                .map(|picture| div().absolute().inset_0().child(picture).into_any_element()),
        };

        let own = focus(self.id.clone(), window, cx);
        let whole = press
            .clone()
            .filter(|_| !drawn_by_app && !(asleep && self.wake.is_some()))
            .map(|press| {
                div()
                    .id(self.id.clone())
                    .role(Role::Button)
                    .aria_label(enlarge.clone())
                    .aria_toggled(self.large.into())
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .cursor_pointer()
                    .hover(|b| b.paint(paint("hover", "tile")))
                    .on_click(press)
                    .when(own.visible, |b| {
                        // inside the edge, which the tile fills
                        b.children(paint("focus", "tile").outline.map(|line| ring(line, radius, px(0.0))))
                    })
                    .child(probe(enlarge.clone()))
            });

        let mark = match camera.state {
            CameraState::Connecting => spinner((self.id.clone(), "connecting"), px(12.0)).into_any_element(),
            CameraState::Recording => {
                live((self.id.clone(), "recording"), dot(px(6.0), t.color("critical"))).into_any_element()
            }
            CameraState::Live => dot(px(6.0), t.color("good")).into_any_element(),
            CameraState::Offline | CameraState::Asleep => dot(px(6.0), t.color("faint")).into_any_element(),
        };
        let ground = paint("rest", "state");
        let state = chip(t)
            .paint(ground)
            .gap(px(6.0))
            .child(mark)
            .child(word(cx, camera.state.word()));
        let seen = (camera.detections > 0 && !away).then(|| {
            chip(t)
                .flex_shrink(1.0)
                .min_w_0()
                .paint(ground)
                .gap(px(4.0))
                .tabular()
                .child(icons::SCAN_EYE.size(px(12.0)))
                .child(div().min_w_0().truncate().child(phrase(
                    cx,
                    "cameraWall.detections",
                    &[("count", camera.detections.into())],
                )))
        });
        let taken_large = press.filter(|_| drawn_by_app).map(|press| {
            let icon = if self.large {
                icons::MINIMIZE_2
            } else {
                icons::MAXIMIZE_2
            };
            div().rounded(ControlSize::Xs.radius(t)).paint(ground).child(
                IconButton::new((self.id.clone(), "enlarge"), icon, enlarge)
                    .size(ControlSize::Xs)
                    .pressed(self.large)
                    .on_picture()
                    .on_click(press),
            )
        });
        let head = row()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .items_start()
            .justify_between()
            .gap(px(8.0))
            .p(px(8.0))
            .child(state)
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .justify_end()
                    .gap(px(4.0))
                    .children(seen)
                    .children(taken_large),
            );

        let facts: Vec<_> = camera
            .facts
            .into_iter()
            .enumerate()
            .map(|(nth, fact)| {
                let chip = chip(t)
                    .id((self.id.clone(), format!("fact {nth}")))
                    .role(Role::Label)
                    .aria_label(format!("{} {}", fact.label, fact.value))
                    .paint(paint("rest", "fact"))
                    .gap(px(4.0))
                    .tabular()
                    .children(fact.icon.map(|icon| icon.size(px(12.0))))
                    .child(fact.value)
                    .child(probe(fact.label.clone()));
                Tooltip::new(fact.label).on((self.id.clone(), nth.to_string()), false, chip, window, cx)
            })
            .collect();
        let foot = row()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .min_w_0()
            .gap(px(6.0))
            .px(px(8.0))
            .pt(px(16.0))
            .pb(px(6.0))
            .text_role(t, TextRole::Xs)
            .weight(t, Weight::Medium)
            .child(foot_fade(t.color_at("terminal", 0.85), radius))
            .child(div().flex_none().max_w_full().truncate().child(camera.name.clone()))
            .when(!facts.is_empty(), |foot| {
                // what does not fit wraps out of sight, so only whole chips show
                foot.child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .h(px(20.0))
                        .items_start()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(4.0))
                        .overflow_hidden()
                        .children(facts),
                )
            });

        let tile = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .rounded(radius)
            .paint(paint("rest", "tile"))
            .children(still)
            .children(picture)
            .child(foot)
            .child(head);
        div()
            .relative()
            .size_full()
            .child(tile)
            .children(whole)
            .when(camera.alert, |tile| {
                tile.children(paint("alert", "tile").ring.map(|edge| around(edge, radius)))
            })
            .into_any_element()
    }

    fn wake_button(
        &self,
        camera: &Camera,
        wake: Wake,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let own = focus((self.id.clone(), "wake"), window, cx);
        let paint = |state: &str| t.paint(&format!("camera-wall.base.{state}.wake"));
        let name = phrase(cx, "cameraWall.wake", &[("name", camera.name.to_string().into())]);
        let id = camera.id.clone();
        let radius = t.radius("control");
        row()
            .id((self.id.clone(), "wake"))
            .role(Role::Button)
            .aria_label(name.clone())
            .track_focus(&own.handle.clone().tab_stop(true))
            .relative()
            .max_w(relative(0.9))
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded(radius)
            .paint(paint("rest"))
            .text_role(t, TextRole::Sm)
            .cursor_pointer()
            .hover(|b| b.paint(paint("hover")))
            .on_click(move |_, window, cx| wake(&id, window, cx))
            .child(icons::MOON.size(px(16.0)))
            .child(div().min_w_0().truncate().child(name.clone()))
            .when(own.visible, |b| {
                b.children(paint("focus").outline.map(|line| ring(line, radius, px(0.0))))
            })
            .child(probe(name))
    }
}
