//! What every example app stands on, after sokkel-ui's `examples/shared`: the window it opens in,
//! the frame around its pages, the backend it makes believe it has, what it keeps between starts,
//! and, with the feature `shots`, its pictures. `docs/examples.md` says how an app is added.

pub mod backend;
pub mod clips;
mod frame;
#[cfg(feature = "http")]
pub mod http;
pub mod order;
#[cfg(feature = "shots")]
pub mod shots;
mod store;

use std::borrow::Cow;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::http_client::HttpClient;
use gpui::{App, AssetSource, Context, Global, Render, SharedString, Window, prelude::*};
use serde::{Serialize, de::DeserializeOwned};
use sokkel_gpui::{Assets, Icon, Toast, desktop};

pub use frame::{
    Frame, Hand, account_menu, appearance_section, demo_commands, demo_section, reset_question, saving_line,
    settings_dialog,
};
use store::Store;

/// Tidevann's mark: a drop over a wave.
pub const MARK: Icon = Icon::asset("tidevann/mark.svg");

/// An example app: the view of its window.
pub trait Demo: Render + Sized {
    /// Its folder under `examples` and its package; its settings and its pictures are named after it.
    const NAME: &'static str;
    /// The themes its palette and its settings offer, those the web's carries the styles of.
    const THEMES: &'static [&'static str] = &["tidevann"];
    /// What it keeps between starts beside the look and the rail. A missing field is as it starts:
    /// put `#[serde(default)]` on it.
    type Kept: Clone + Default + PartialEq + Serialize + DeserializeOwned + 'static;

    /// What the menus and the window call it: `scene-editor` is "Scene editor".
    fn title() -> String {
        let words = Self::NAME.replace('-', " ");
        words[..1].to_uppercase() + &words[1..]
    }

    /// What it sets for the whole app, such as a zone or the names of its states.
    fn init(_: &mut App) {}

    /// The pictures it carries, by the paths its [`Icon::asset`]s name.
    fn picture(_: &str) -> Option<&'static [u8]> {
        None
    }

    /// What it asks a live source with, for an app that has one: `http::client()`, with the feature
    /// `http`. Only [`open`] asks for it, so no test and no picture reaches the network.
    fn http_client() -> Option<Arc<dyn HttpClient>> {
        None
    }

    /// What it turns on outside itself, such as the sound output: `sokkel_gpui_sound::play_aloud(cx)`.
    /// Only [`open`] asks for it, so no test and no picture is heard.
    fn opened(_: &mut App) {}

    /// The app as the demo starts. Read the clock by [`sokkel_gpui::now`] and [`sokkel_gpui::today`]:
    /// a picture holds both.
    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self;

    fn frame(&self) -> &Frame;

    fn frame_mut(&mut self) -> &mut Frame;

    /// What is kept for the next start. Only a window opened by [`open`] keeps it, never a test.
    fn kept(&self) -> Self::Kept;

    /// Puts back what the last start left.
    fn restore(&mut self, kept: Self::Kept, window: &mut Window, cx: &mut Context<Self>);

    /// Hears every second go by, in a window only. Call `cx.notify()` where something moved.
    fn tick(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    /// Goes to an address such as `jobs/nightly-export`; `settings` opens over the page shown.
    fn go(&mut self, path: &str) {
        self.frame_mut().go(path);
    }

    /// Everything as the demo started, on the page shown; the look and the rail stay.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = Self::start(window, cx);
        let was = std::mem::replace(self, fresh);
        let frame = self.frame_mut();
        frame.path.clone_from(&was.frame().path);
        frame.rail_collapsed = was.frame().rail_collapsed;
    }

    /// Puts a section of the settings back as it came; the look's own is the frame's to put back.
    fn reset_section(&mut self, _: &str, _: &mut Context<Self>) {}
}

struct Pictures<V>(PhantomData<fn() -> V>);

impl<V: Demo> AssetSource for Pictures<V> {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let mark = include_bytes!("../assets/tidevann.svg");
        let picture = (path == MARK.name()).then_some(mark.as_slice());
        Ok(picture.or_else(|| V::picture(path)).map(Cow::Borrowed))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// The library's pictures, Tidevann's mark and the app's own.
fn assets<V: Demo>() -> Assets<Pictures<V>> {
    Assets::with(Pictures::<V>(PhantomData))
}

/// Opens the app in a window, its settings as they were left: all an app's `main` does.
pub fn open<V: Demo>() {
    gpui_platform::application()
        .with_assets(assets::<V>())
        .run(|cx: &mut App| {
            sokkel_gpui::init(cx);
            V::init(cx);
            if let Some(client) = V::http_client() {
                cx.set_http_client(client);
            }
            V::opened(cx);
            let title = V::title();
            desktop::start(title.clone(), cx);
            cx.set_global(Keeps);
            desktop::open_window(title, cx, |window, cx| cx.new(|cx| resume::<V>(window, cx)));
        });
}

/// Says in the corner that there is no sound output to play through, once what goes on now is done.
pub fn say_silent(cx: &mut App) {
    cx.defer(|cx| {
        let Some(window) = cx.windows().first().copied() else {
            return;
        };
        let told = window.update(cx, |_, window, cx| {
            Toast::new("No sound output")
                .description("It plays on without sound until there is one.")
                .show(window, cx);
        });
        told.ok();
    });
}

/// Set where the app was opened by [`open`], so its windows keep what changes for the next start.
struct Keeps;

impl Global for Keeps {}

/// Opens one more window of the app, on the view `build` makes. It hears its own seconds, and what
/// changes in it is kept as in the first; what the two are to share, the app has them share.
pub fn open_beside<V: Demo>(cx: &mut App, build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static) {
    desktop::open_window(V::title(), cx, |window, cx| {
        cx.new(|cx| {
            let app = build(window, cx);
            let store = cx.has_global::<Keeps>().then(|| Store::open(V::NAME));
            follow(store, window, cx);
            app
        })
    });
}

/// The app as it was left.
fn resume<V: Demo>(window: &mut Window, cx: &mut Context<V>) -> V {
    let mut app = V::start(window, cx);
    let store = Store::<V::Kept>::open(V::NAME);
    if let Some(kept) = store.kept() {
        sokkel_gpui::set_appearance(kept.look, cx);
        app.frame_mut().rail_collapsed = kept.rail_collapsed;
        app.restore(kept.own, window, cx);
    }
    follow(Some(store), window, cx);
    app
}

/// Tells the app each second, and keeps it in `store` each second it changed and once more as its
/// window goes.
fn follow<V: Demo>(store: Option<Store<V::Kept>>, window: &mut Window, cx: &mut Context<V>) {
    let store = Rc::new(RefCell::new(store));
    let keep = move |app: &V, cx: &App| {
        if let Some(store) = store.borrow_mut().as_mut() {
            store.keep(app, cx);
        }
    };
    let last = keep.clone();
    cx.on_release(move |app, cx| last(app, cx)).detach();
    cx.spawn_in(window, async move |app, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let told = app.update_in(cx, |app, window, cx| {
                app.tick(window, cx);
                keep(app, cx);
            });
            if told.is_err() {
                break;
            }
        }
    })
    .detach();
}
