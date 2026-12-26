//! Keeps a map on one thing that moves (sokkel-design `parts/map-follow`).

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ClickEvent, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{ControlSize, IconButton, TextExt, TextRole, Weight, icons, phrase, spoken, word};

use crate::control::{Heard, plate};
use crate::{Drawn, MapCorner, MapFrame, MapPart, Position};

/// Keeps the map centered on a thing while the app gives this part.
///
/// The map moves smoothly to each new position. A banner shows the name of the thing, with a button
/// that stops the follow. A drag of the map also stops it. When the app does not give this part
/// anymore, the map goes back to the area that it fits, unless the user moved it.
#[derive(Clone)]
pub struct MapFollow {
    at: Position,
    name: SharedString,
    zoom: f64,
    duration: Duration,
    corner: MapCorner,
    release: Option<Heard<MapFollowRelease>>,
}

/// How the user stopped the follow.
#[derive(Clone, Debug)]
pub enum MapFollowRelease {
    /// With a drag of the map.
    Dragged,
    /// With the button of the banner.
    Pressed(ClickEvent),
}

impl MapFollow {
    /// The current position of the thing, and its name.
    pub fn new(at: Position, name: impl Into<SharedString>) -> Self {
        Self {
            at,
            name: name.into(),
            zoom: 0.0,
            duration: Duration::from_millis(600),
            corner: MapCorner::TopLeft,
            release: None,
        }
    }

    /// The zoom of the map when the follow starts, unless the map is already zoomed in more.
    pub fn zoom(mut self, zoom: f64) -> Self {
        self.zoom = zoom;
        self
    }

    /// The time of each step after the thing.
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    pub fn corner(mut self, corner: MapCorner) -> Self {
        self.corner = corner;
        self
    }

    /// Called one time when the user stops the follow. The app must then not give this part to the
    /// map anymore.
    pub fn on_release(mut self, release: impl Fn(&MapFollowRelease, &mut Window, &mut App) + 'static) -> Self {
        self.release = Some(Rc::new(release));
        self
    }
}

impl MapPart for MapFollow {
    fn draw(self: Box<Self>, frame: &mut MapFrame, window: &mut Window, cx: &mut App) -> Drawn {
        let state = frame.state.clone();
        let told = window.use_keyed_state("dragged", cx, |_, _| false);
        let dragged = state.read(cx).is_dragged();
        let first = dragged && !*told.read(cx);
        told.update(cx, |told, _| *told = dragged);
        if dragged {
            if let Some(release) = self.release.clone().filter(|_| first) {
                window.defer(cx, move |window, cx| release(&MapFollowRelease::Dragged, window, cx));
            }
        } else if state.update(cx, |state, cx| {
            state.follow(self.at, self.zoom, self.duration.as_secs_f64(), cx)
        }) {
            frame.keep_moving();
        }
        let t = &frame.t;
        let look = t.paint("map-follow.base.rest.banner");
        let words = phrase(cx, "mapFollow.following", &[("name", self.name.into())]);
        let icon = icons::LOCATE_FIXED.size(px(14.0));
        let release = self.release;
        let banner = plate(look, t.radius("control"), t)
            .id("follow")
            .role(Role::Status)
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(8.0))
            .pr(px(2.0))
            .py(px(2.0))
            .text_role(t, TextRole::Xs)
            .child(match look.mark {
                Some(mark) => icon.ink(mark),
                None => icon,
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .weight(t, Weight::Medium)
                    .child(spoken("said", words.clone()).around(words)),
            )
            .child(
                IconButton::new("release", icons::X, word(cx, "mapFollow.release"))
                    .size(ControlSize::Xs)
                    .on_click(move |press, window, cx| {
                        if let Some(release) = &release {
                            release(&MapFollowRelease::Pressed(press.clone()), window, cx);
                        }
                    }),
            );
        Drawn::new().corner(self.corner, banner)
    }
}
