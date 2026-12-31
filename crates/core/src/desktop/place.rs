//! The size and the place of a window, so that it opens where the user left it.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::str::FromStr;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, DisplayId, Entity, Global, Pixels, Subscription, Task, Window, WindowBounds, WindowId,
};
use gpui::{point, px, size};

use super::listed;

/// How long a window stays still before the app hears of its place. A drag moves it many times each second.
const STILL: Duration = Duration::from_millis(400);
/// How much of the head of a window must be on the screen, so that the user can take it.
const HEAD: (f32, f32) = (120.0, 40.0);

/// The size and the place of a window on its screen, for [`super::open_window_at`].
///
/// The app keeps it as text: write it with `to_string` and read it with `parse`.
///
/// ```
/// use sokkel_gpui::desktop::WindowPlace;
///
/// let kept = "windowed 40 60 1200 800";
/// let place: WindowPlace = kept.parse().unwrap();
/// assert_eq!(place.to_string(), kept);
/// assert!("windowed 40".parse::<WindowPlace>().is_err());
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct WindowPlace {
    bounds: WindowBounds,
    /// The id of the screen that the system keeps over a restart.
    screen: Option<String>,
}

impl WindowPlace {
    /// Where `window` is now. In full screen, it is the place that the window goes back to.
    pub fn of(window: &Window, cx: &App) -> Self {
        let screen = window.display(cx).and_then(|screen| screen.uuid().ok());
        Self {
            bounds: window.window_bounds(),
            screen: screen.map(|id| id.to_string()),
        }
    }

    /// The bounds on a screen that is there now, and that screen. A window whose screen is gone goes
    /// to the center of the main screen.
    pub(super) fn on_screen(&self, cx: &App) -> (WindowBounds, Option<DisplayId>) {
        let own = self.screen.as_ref().and_then(|id| {
            let mut screens = cx.displays().into_iter();
            screens.find(|screen| screen.uuid().is_ok_and(|its| its.to_string() == *id))
        });
        let bounds = self.bounds.get_bounds();
        let (bounds, screen) = match own.clone().or_else(|| cx.primary_display()) {
            Some(screen) => (
                fitted(bounds, screen.visible_bounds(), own.is_some()),
                Some(screen.id()),
            ),
            None => (bounds, None),
        };
        let bounds = match self.bounds {
            WindowBounds::Windowed(_) => WindowBounds::Windowed(bounds),
            WindowBounds::Maximized(_) => WindowBounds::Maximized(bounds),
            WindowBounds::Fullscreen(_) => WindowBounds::Fullscreen(bounds),
        };
        (bounds, screen)
    }
}

/// `bounds` no larger than `room`, and in its center unless the user can take the window by its head where it is.
fn fitted(bounds: Bounds<Pixels>, room: Bounds<Pixels>, stays: bool) -> Bounds<Pixels> {
    let size = size(
        bounds.size.width.min(room.size.width),
        bounds.size.height.min(room.size.height),
    );
    let (wide, high) = (px(HEAD.0), px(HEAD.1));
    let across = bounds.left() + size.width >= room.left() + wide && bounds.left() + wide <= room.right();
    let down = bounds.top() >= room.top() && bounds.top() + high <= room.bottom();
    let origin = if stays && across && down {
        bounds.origin
    } else {
        let spare = room.size - size;
        room.origin + point(spare.width / 2.0, spare.height / 2.0)
    };
    Bounds { origin, size }
}

impl fmt::Display for WindowPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.bounds {
            WindowBounds::Windowed(_) => "windowed",
            WindowBounds::Maximized(_) => "maximized",
            WindowBounds::Fullscreen(_) => "fullscreen",
        };
        let Bounds { origin, size } = self.bounds.get_bounds();
        let [x, y, width, height] = [origin.x, origin.y, size.width, size.height].map(Pixels::as_f32);
        write!(f, "{kind} {x} {y} {width} {height}")?;
        self.screen.iter().try_for_each(|screen| write!(f, " {screen}"))
    }
}

/// The text is not a [`WindowPlace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAPlace;

impl fmt::Display for NotAPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the text is not the place of a window")
    }
}

impl std::error::Error for NotAPlace {}

impl FromStr for WindowPlace {
    type Err = NotAPlace;

    fn from_str(text: &str) -> Result<Self, NotAPlace> {
        let mut words = text.split_whitespace();
        let kind = match words.next() {
            Some("windowed") => WindowBounds::Windowed,
            Some("maximized") => WindowBounds::Maximized,
            Some("fullscreen") => WindowBounds::Fullscreen,
            _ => return Err(NotAPlace),
        };
        let mut number = || {
            let number = words.next().and_then(|word| word.parse::<f32>().ok());
            number.filter(|number| number.is_finite()).map(px).ok_or(NotAPlace)
        };
        let origin = point(number()?, number()?);
        let size = size(number()?, number()?);
        if size.width <= px(0.0) || size.height <= px(0.0) {
            return Err(NotAPlace);
        }
        let screen = words.next().map(str::to_owned);
        if words.next().is_some() {
            return Err(NotAPlace);
        }
        Ok(Self {
            bounds: kind(Bounds { origin, size }),
            screen,
        })
    }
}

/// Tells the app the place of a window after each move.
pub(super) struct Follows {
    still: Option<Task<()>>,
    _moved: Subscription,
}

/// The windows whose place an app follows.
#[derive(Default)]
pub(super) struct Followed(pub(super) HashMap<WindowId, Entity<Follows>>);

impl Global for Followed {}

/// Calls `hears` with the new place when the user moved `window` or changed its size, and the window
/// is still again. The app keeps the place, and gives it to [`super::open_window_at`] at its next start.
pub fn on_window_place(window: &mut Window, cx: &mut App, hears: impl Fn(WindowPlace, &mut App) + 'static) {
    let hears = Rc::new(hears);
    let follows = cx.new(|cx| Follows {
        still: None,
        _moved: cx.observe_window_bounds(window, move |follows: &mut Follows, window, cx| {
            let hears = hears.clone();
            follows.still = Some(cx.spawn_in(window, async move |_, cx| {
                cx.background_executor().timer(STILL).await;
                cx.update(|window, cx| hears(WindowPlace::of(window, cx), cx)).ok();
            }));
        }),
    });
    let id = window.window_handle().window_id();
    listed::<Followed>(cx).0.insert(id, follows);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(height)),
        }
    }

    const SCREEN: (f32, f32, f32, f32) = (0.0, 25.0, 1000.0, 700.0);

    fn on(bounds: Bounds<Pixels>, stays: bool) -> Bounds<Pixels> {
        fitted(bounds, at(SCREEN.0, SCREEN.1, SCREEN.2, SCREEN.3), stays)
    }

    #[test]
    fn a_place_goes_through_text() {
        for text in [
            "windowed 40 60 1200 800",
            "maximized -20.5 0 900 700.25 37D8832A-2D66-02CA-B9F7-8F30A301B230",
            "fullscreen 0 25 1000 700",
        ] {
            assert_eq!(text.parse::<WindowPlace>().unwrap().to_string(), text);
        }
        for text in [
            "",
            "windowed",
            "windowed 1 2 3",
            "windowed 1 2 0 4",
            "windowed 1 2 NaN 4",
            "windowed 1 2 inf 4",
            "minimized 1 2 3 4",
            "windowed 1 2 3 4 screen more",
        ] {
            assert_eq!(text.parse::<WindowPlace>(), Err(NotAPlace), "{text:?}");
        }
    }

    #[test]
    fn a_window_stays_where_its_head_can_be_taken() {
        for bounds in [
            at(40.0, 60.0, 600.0, 400.0),
            at(-400.0, 60.0, 600.0, 400.0),
            at(800.0, 600.0, 600.0, 400.0),
        ] {
            assert_eq!(on(bounds, true), bounds);
        }
    }

    #[test]
    fn a_window_out_of_reach_goes_to_the_center() {
        let center = at(200.0, 175.0, 600.0, 400.0);
        for bounds in [
            at(-590.0, 60.0, 600.0, 400.0),
            at(980.0, 60.0, 600.0, 400.0),
            at(40.0, -300.0, 600.0, 400.0),
            at(40.0, 720.0, 600.0, 400.0),
        ] {
            assert_eq!(on(bounds, true), center);
        }
        // its screen is gone, so its place means nothing on this one
        assert_eq!(on(at(40.0, 60.0, 600.0, 400.0), false), center);
        assert_eq!(on(at(0.0, 25.0, 3000.0, 2000.0), true), at(0.0, 25.0, 1000.0, 700.0));
    }
}
