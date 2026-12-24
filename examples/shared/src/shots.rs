//! An app's pictures, taken without a window and compared with the saved ones in its
//! `tests/snapshots`. An app lists its shots and calls [`take`].
//!
//! `make snap NAME=runs ONLY=runs_list` takes the ones whose name holds a word; `UPDATE=1` saves
//! what was drawn. Look at a picture before saving it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Entity, prelude::*};
use sokkel_gpui::{Appearance, Scheme};
use sokkel_gpui_testkit::compare;

pub use sokkel_gpui_testkit::Stage;

use crate::Demo;

/// 2026-11-18 09:00 UTC: the moment pictures are taken at, where the web's own are at no other.
pub const NOW: i64 = 1_794_992_400_000;

/// What is done in the app before its picture.
pub type Act<V> = fn(&mut Stage, &Entity<V>);

/// One picture: the app at an address, after something was done.
pub struct Shot<V: 'static> {
    name: &'static str,
    path: &'static str,
    size: (f32, f32),
    phone: bool,
    dark: bool,
    act: Act<V>,
}

/// The app at `path` in a window of 1280 by 800; the picture is saved as `<app>_<name>.png`.
pub fn shot<V: Demo>(name: &'static str, path: &'static str) -> Shot<V> {
    Shot {
        name,
        path,
        size: (1280.0, 800.0),
        phone: false,
        dark: false,
        act: |_, _| {},
    }
}

impl<V: Demo> Shot<V> {
    pub fn dark(mut self) -> Self {
        self.dark = true;
        self
    }

    /// A window tall enough for a whole page.
    pub fn tall(mut self, height: f32) -> Self {
        self.size.1 = height;
        self
    }

    /// On a phone, 390 by 844.
    pub fn phone(mut self) -> Self {
        (self.size, self.phone) = ((390.0, 844.0), true);
        self
    }

    /// Does something first: press, type, or change the app by [`put`].
    pub fn act(mut self, act: Act<V>) -> Self {
        self.act = act;
        self
    }

    fn file(&self) -> String {
        format!("{}_{}", V::NAME, self.name)
    }

    fn draw(&self, now: i64, folder: &Path) -> Result<(), String> {
        let (mut stage, app) = stage::<V>(self.size, self.phone, self.dark, now, self.path);
        (self.act)(&mut stage, &app);
        let path = folder.join(format!("{}.png", self.file()));
        compare(&path, &stage.image()).map_err(|difference| format!("{difference:?}"))
    }
}

/// The app at `path`, with no window: for a test that presses and types as well.
pub fn stage<V: Demo>(size: (f32, f32), phone: bool, dark: bool, now: i64, path: &str) -> (Stage, Entity<V>) {
    let look = Appearance {
        scheme: if dark { Scheme::Dark } else { Scheme::Light },
        ..Default::default()
    };
    let mut held = None;
    let stage = Stage::with_assets(crate::assets::<V>(), size, phone, look, |window, cx| {
        V::init(cx);
        sokkel_gpui::set_now(Some(now), cx);
        let app = cx.new(|cx| {
            let mut app = V::start(window, cx);
            app.go(path);
            app
        });
        held = Some(app.clone());
        app.into()
    });
    (stage, held.expect("the app is built"))
}

/// Changes the app by hand and draws it again.
pub fn put<V: Demo>(stage: &mut Stage, app: &Entity<V>, change: impl FnOnce(&mut V)) {
    stage.update(|_, cx| {
        app.update(cx, |app, cx| {
            change(app);
            cx.notify();
        })
    });
}

/// Waits until what was changed is saved, so the status line says so.
pub fn saved(stage: &mut Stage) {
    stage.advance(Duration::from_millis(crate::backend::LATENCY + 50));
}

/// Takes the pictures at `now`, all or those `ONLY` names, and ends the program with an error
/// where one differs.
pub fn take<V: Demo>(now: i64, mut shots: Vec<Shot<V>>) {
    // cargo sets it for a test as it runs, and it is the app's own
    let folder = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("run by cargo")).join("tests/snapshots");
    let mut names: Vec<&str> = shots.iter().map(|shot| shot.name).collect();
    names.sort_unstable();
    if let Some(pair) = names.windows(2).find(|pair| pair[0] == pair[1]) {
        eprintln!("two pictures are both named {}", pair[0]);
        std::process::exit(1);
    }
    let only = std::env::var("ONLY").unwrap_or_default();
    let words: Vec<&str> = only.split_whitespace().collect();
    shots.retain(|shot| words.is_empty() || words.iter().any(|word| shot.file().contains(word)));
    let mut failed = Vec::new();
    for shot in &shots {
        match catch_unwind(AssertUnwindSafe(|| shot.draw(now, &folder))) {
            Ok(Ok(())) => {}
            Ok(Err(difference)) => failed.push(format!("{}: {difference}", shot.file())),
            Err(_) => failed.push(format!("{}: panicked, see above", shot.file())),
        }
    }
    println!("{} pictures of {}, {} differ", shots.len(), V::NAME, failed.len());
    for line in &failed {
        println!("  {line}");
    }
    if !failed.is_empty() {
        std::process::exit(1);
    }
}
