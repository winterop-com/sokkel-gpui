//! The cameras' pictures, painted from their scenes: moving ones, each painted again as its moment
//! or its view changes, and stills, which are kept since a moment's picture never changes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, ImageSource, RenderImage, Window};
use tidevann_shared::clips::canvas::as_picture;

use crate::sim::picture::paint;
use crate::sim::world::{CameraSpec, View};

/// How often a live picture is painted: fifteen times a second, as the web's are.
pub const FRAME: Duration = Duration::from_millis(66);

/// How large the pictures are painted, in pixels.
pub const LIVE: (u32, u32) = (640, 360);
pub const REVIEW: (u32, u32) = (960, 540);
const STILL: (u32, u32) = (480, 270);

/// How many stills are kept; more than a page shows at once.
const KEPT: usize = 240;

/// The scene seconds of the live picture shown at `now`, in milliseconds: what is drawn between two
/// pictures, as the pointer moves, shows the same one.
pub fn frame_time(now: i64) -> f64 {
    let step = FRAME.as_millis() as i64;
    (now.div_euclid(step) * step) as f64 / 1000.0
}

#[derive(Default)]
pub struct Feeds {
    moving: HashMap<(&'static str, (u32, u32)), Moving>,
    stills: Rc<RefCell<Stills>>,
}

struct Moving {
    of: (View, f64),
    picture: Arc<RenderImage>,
}

impl Feeds {
    /// What a camera sees at `t`, for a picture that moves on.
    pub fn moving(
        &mut self,
        camera: &CameraSpec,
        size: (u32, u32),
        of: (View, f64),
        window: &mut Window,
        cx: &mut App,
    ) -> Arc<RenderImage> {
        let slot = (camera.id, size);
        if let Some(kept) = self.moving.get(&slot).filter(|kept| kept.of == of) {
            return kept.picture.clone();
        }
        let picture = as_picture(paint(camera, of.0, of.1, size));
        let next = Moving {
            of,
            picture: picture.clone(),
        };
        if let Some(old) = self.moving.insert(slot, next) {
            cx.drop_image(old.picture, Some(window));
        }
        picture
    }

    /// What a camera saw at `t`, painted once a tile that shows it is drawn.
    pub fn still(&self, camera: &'static CameraSpec, view: View, t: f64) -> ImageSource {
        let stills = self.stills.clone();
        let still =
            move |window: &mut Window, cx: &mut App| Some(Ok(stills.borrow_mut().picture(camera, view, t, window, cx)));
        still.into()
    }
}

#[derive(Default)]
struct Stills {
    /// Each with when it was last asked for, as a count of the asking.
    kept: HashMap<(&'static str, [u64; 4]), (u64, Arc<RenderImage>)>,
    asked: u64,
}

impl Stills {
    fn picture(
        &mut self,
        camera: &CameraSpec,
        view: View,
        t: f64,
        window: &mut Window,
        cx: &mut App,
    ) -> Arc<RenderImage> {
        self.asked += 1;
        let key = (camera.id, [view.x, view.y, view.zoom, t].map(f64::to_bits));
        if let Some((asked, picture)) = self.kept.get_mut(&key) {
            *asked = self.asked;
            return picture.clone();
        }
        let picture = as_picture(paint(camera, view, t, STILL));
        self.kept.insert(key, (self.asked, picture.clone()));
        if self.kept.len() > KEPT
            && let Some(oldest) = self.kept.iter().min_by_key(|(_, kept)| kept.0).map(|(key, _)| *key)
            && let Some((_, old)) = self.kept.remove(&oldest)
        {
            cx.drop_image(old, Some(window));
        }
        picture
    }
}
