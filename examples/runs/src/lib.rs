//! Tidevann's jobs console, ported one to one from sokkel-ui's `examples/runs/web`: every page on a
//! simulated backend, drawn with sokkel-gpui's public parts alone.

mod actions;
pub mod backend;
mod console;
pub mod logs;
pub mod model;
mod pages;
mod parts;
pub mod schedule;
pub mod seed;
mod store;
pub mod timeline;

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};
use sokkel_gpui::{Icon, StatusColor, StatusLook};

pub use console::Console;

/// 2026-11-18 09:00 UTC: the moment the app's pictures are taken at, as the web's are.
pub const DEMO_START: i64 = 1_794_992_400_000;

/// Tidevann's mark.
pub(crate) const MARK: Icon = Icon::asset("runs/tidevann.svg");

/// The app's own pictures, for [`sokkel_gpui::Assets::with`].
pub struct Pictures;

impl AssetSource for Pictures {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let mark = include_bytes!("../assets/tidevann.svg");
        Ok((path == MARK.name()).then_some(Cow::Borrowed(mark.as_slice())))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// What the app names over the library's own, a job's paused schedule, and the zone its times are
/// told in. Call it once, after [`sokkel_gpui::init`].
pub fn init(cx: &mut gpui::App) {
    sokkel_gpui::set_zone(sokkel_gpui::Zone::utc(), cx);
    sokkel_gpui::set_statuses(cx, [("paused", StatusLook::new("paused", StatusColor::Warning))]);
}
