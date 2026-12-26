//! An app in a window of its own: the page reaches the window's top edge, macOS's buttons standing
//! over the frame's head, and the menus and keys every app has quit it, close it and hide it.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyView, AnyWindowHandle, App, Bounds, Global, IntoElement, KeyBinding, Menu, MenuItem, OsAction, Pixels, Point,
    QuitMode, SharedString, Size, SystemMenuType, TitlebarOptions, Window, WindowBounds, WindowId, WindowKind,
    WindowOptions, actions, point, px, size,
};
use gpui_base::input;

pub use crate::widgets::{drags_window, window_strip};
use crate::{innermost, within};

actions!(
    app,
    [
        /// Quits the app.
        Quit,
        /// Closes the window in front.
        CloseWindow,
        /// Hides the app.
        Hide,
        /// Hides every app but this one.
        HideOthers,
        /// Shows every app again.
        ShowAll,
        /// Puts the window in front in the Dock.
        Minimize,
        /// Makes the window in front as large as its screen has room for, or as it was.
        Zoom,
        /// Takes the window in front into full screen, or out of it.
        FullScreen,
    ]
);

/// The windows whose title bar is hidden.
#[derive(Default)]
struct Bare(HashSet<WindowId>);

impl Global for Bare {}

/// What each window asks before it closes.
#[derive(Default)]
struct Asks(HashMap<WindowId, Rc<dyn Fn(&mut Window, &mut App) -> bool>>);

impl Global for Asks {}

/// Says that a window which closes leaves the lists of windows.
struct Tidy;

impl Global for Tidy {}

/// A list of windows, made when it is first asked for. A window that closes leaves each list, so
/// that an app which opens many windows keeps nothing of them.
fn listed<T: Global + Default>(cx: &mut App) -> &mut T {
    if !cx.has_global::<Tidy>() {
        cx.set_global(Tidy);
        cx.on_window_closed(|cx, closed| {
            cx.default_global::<Asks>().0.remove(&closed);
            cx.default_global::<Bare>().0.remove(&closed);
            cx.default_global::<Panels>().0.remove(&closed);
        })
        .detach();
    }
    cx.default_global::<T>()
}

/// Gives the app its menus and keys, by the name a menu calls it, and has it quit with its last
/// window. Call it once, after [`crate::init`].
pub fn start(name: impl Into<SharedString>, cx: &mut App) {
    let name = name.into();
    cx.set_quit_mode(QuitMode::LastWindowClosed);
    cx.on_action(|_: &Quit, cx| cx.defer(quit));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &CloseWindow, cx| {
        in_front(cx, |window, cx| {
            if may_close(window, cx) {
                window.remove_window();
            }
        });
    });
    cx.on_action(|_: &Minimize, cx| in_front(cx, |window, _| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| in_front(cx, |window, _| window.zoom_window()));
    cx.on_action(|_: &FullScreen, cx| in_front(cx, |window, _| window.toggle_fullscreen()));
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("cmd-alt-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
            KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        ]);
    } else {
        cx.bind_keys([
            KeyBinding::new("ctrl-q", Quit, None),
            KeyBinding::new("ctrl-w", CloseWindow, None),
            KeyBinding::new("f11", FullScreen, None),
        ]);
    }
    cx.set_menus([
        Menu::new(name.clone()).items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(format!("Hide {name}"), Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {name}"), Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::action("Full Screen", FullScreen),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
    ]);
}

/// Acts on the window in front once what was pressed in it is dealt with.
fn in_front(cx: &mut App, act: fn(&mut Window, &mut App)) {
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            window.update(cx, |_, window, cx| act(window, cx)).ok();
        }
    });
}

/// Has `window` ask before it closes, by its button, by its key or as the app quits: `ask` answers
/// whether it may. One that holds changes not saved answers no and puts the question to the person,
/// and closes the window itself ([`Window::remove_window`]) once they choose to leave.
pub fn before_closing(window: &Window, cx: &mut App, ask: impl Fn(&mut Window, &mut App) -> bool + 'static) {
    let id = window.window_handle().window_id();
    listed::<Asks>(cx).0.insert(id, Rc::new(ask));
    window.on_window_should_close(cx, may_close);
}

fn may_close(window: &mut Window, cx: &mut App) -> bool {
    let id = window.window_handle().window_id();
    let ask = cx.try_global::<Asks>().and_then(|asks| asks.0.get(&id).cloned());
    ask.is_none_or(|ask| ask(window, cx))
}

/// Quits, unless a window asks first; that one comes to the front.
fn quit(cx: &mut App) {
    for window in cx.windows() {
        let stays = window.update(cx, |_, window, cx| {
            let stays = !may_close(window, cx);
            if stays {
                window.activate_window();
            }
            stays
        });
        if stays.unwrap_or(false) {
            return;
        }
    }
    cx.quit();
}

/// Opens a window called `title` around the app's own view, under [`crate::root`]. On macOS its
/// title bar is hidden: a [`crate::Shell`] and a [`crate::SignIn`] in it make room for the window's
/// buttons and move the window by their heads. Elsewhere the system's title bar stays.
pub fn open_window<V: Into<AnyView>>(
    title: impl Into<SharedString>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> V + 'static,
) {
    let bare = cfg!(target_os = "macos");
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: bare,
            // centered on the frame's 46 px head
            traffic_light_position: bare.then(|| point(px(12.0), px(16.0))),
        }),
        app_owns_titlebar_drag: bare,
        window_min_size: Some(size(px(360.0), px(400.0))),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        if bare {
            hide_title_bar(window, cx);
        }
        let view = build(window, cx);
        crate::root(view, window, cx)
    });
    cx.spawn(async move |_| {
        // a system that refuses a window does not stop the app
        if let Err(why) = opening.await {
            eprintln!("A window does not open: {why}");
        }
    })
    .detach();
    cx.activate(true);
}

/// Where on the main screen a [`Panel`] opens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PanelPlace {
    /// In the middle across and above the middle, where a question is looked for.
    #[default]
    Upper,
    Center,
    /// Its top left corner, from the main screen's.
    At(Point<Pixels>),
}

/// A small window over the other programs' windows, such as one a note is typed in from anywhere.
/// It takes the keys while the program behind it stays in front, has no title bar, and on macOS
/// stays while the app is hidden. The app keeps one and opens, closes or toggles it.
///
/// It counts as a window: an app given [`start`] quits as its last one closes, a panel too.
#[derive(Clone)]
pub struct Panel {
    title: SharedString,
    size: Size<Pixels>,
    place: PanelPlace,
    window: Rc<Cell<Opened>>,
}

#[derive(Clone, Copy, Default)]
enum Opened {
    #[default]
    No,
    /// Asked for, and not there yet.
    Soon,
    At(AnyWindowHandle),
}

impl Panel {
    pub fn new(title: impl Into<SharedString>, size: Size<Pixels>) -> Self {
        Self {
            title: title.into(),
            size,
            place: PanelPlace::default(),
            window: Rc::default(),
        }
    }

    pub fn place(mut self, place: PanelPlace) -> Self {
        self.place = place;
        self
    }

    /// Its window, while it is open.
    pub fn window(&self, cx: &App) -> Option<AnyWindowHandle> {
        match self.window.get() {
            Opened::At(window) if cx.windows().contains(&window) => Some(window),
            _ => None,
        }
    }

    /// Opens it around the app's own view, under [`crate::root`], or gives it the keys where it is
    /// open already.
    pub fn open<V: Into<AnyView>>(&self, cx: &mut App, build: impl FnOnce(&mut Window, &mut App) -> V + 'static) {
        if let Some(window) = self.window(cx) {
            window.update(cx, |_, window, _| window.activate_window()).ok();
            return;
        }
        if matches!(self.window.get(), Opened::Soon) {
            return;
        }
        self.window.set(Opened::Soon);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(self.bounds(cx))),
            titlebar: None,
            kind: WindowKind::PopUp,
            is_resizable: false,
            is_minimizable: false,
            // shown once it is known to stay while the app is hidden, or the app would show with it
            show: false,
            ..Default::default()
        };
        let (title, opened) = (self.title.clone(), self.window.clone());
        let opening = cx.open_window(options, move |window, cx| {
            window.set_window_title(&title);
            listed::<Panels>(cx).0.insert(window.window_handle().window_id());
            stays_while_hidden(window);
            let view = build(window, cx);
            crate::root(view, window, cx)
        });
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                opened.set(Opened::At(window.into()));
                window.update(cx, |_, window, _| window.activate_window()).ok();
            }
            Err(why) => {
                opened.set(Opened::No);
                eprintln!("A panel does not open: {why}");
            }
        })
        .detach();
    }

    /// Closes it, unless it asks first ([`before_closing`]).
    pub fn close(&self, cx: &mut App) {
        let Some(window) = self.window(cx) else { return };
        window
            .update(cx, |_, window, cx| {
                if may_close(window, cx) {
                    window.remove_window();
                }
            })
            .ok();
    }

    /// Closes it where it has the keys, else opens it or gives it the keys, as the key that brings
    /// it does.
    pub fn toggle<V: Into<AnyView>>(&self, cx: &mut App, build: impl FnOnce(&mut Window, &mut App) -> V + 'static) {
        let typed_in = self
            .window(cx)
            .and_then(|window| window.update(cx, |_, window, _| window.is_window_active()).ok());
        match typed_in {
            Some(true) => self.close(cx),
            _ => self.open(cx, build),
        }
    }

    fn bounds(&self, cx: &App) -> Bounds<Pixels> {
        let Some(screen) = cx.primary_display().map(|display| display.bounds()) else {
            return Bounds::centered(None, self.size, cx);
        };
        let panel = size(
            self.size.width.min(screen.size.width),
            self.size.height.min(screen.size.height),
        );
        let left = (screen.size.width - panel.width) / 2.0;
        let spare = screen.size.height - panel.height;
        let from = match self.place {
            PanelPlace::Upper => point(left, (screen.size.height * 0.22).min(spare)),
            PanelPlace::Center => point(left, spare / 2.0),
            PanelPlace::At(at) => at,
        };
        Bounds::new(screen.origin + from, panel)
    }
}

/// The windows a [`Panel`] opened.
#[derive(Default)]
struct Panels(HashSet<WindowId>);

impl Global for Panels {}

pub(crate) fn is_panel(window: &Window, cx: &App) -> bool {
    let panels = cx.try_global::<Panels>();
    panels.is_some_and(|panels| panels.0.contains(&window.window_handle().window_id()))
}

/// macOS hides an app's windows with it, and showing one of them shows them all.
#[cfg(target_os = "macos")]
fn stays_while_hidden(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    if let RawWindowHandle::AppKit(handle) = handle.as_raw() {
        // SAFETY: the view is the window's own, which lives as long as `window` is borrowed, and
        // gpui has its windows on the main thread only.
        let view = unsafe { handle.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
        if let Some(window) = view.window() {
            window.setCanHide(false);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn stays_while_hidden(_: &Window) {}

/// Says that `window` was opened without the system's title bar, for one the app opens itself.
pub fn hide_title_bar(window: &Window, cx: &mut App) {
    listed::<Bare>(cx).0.insert(window.window_handle().window_id());
}

#[derive(Clone, Copy)]
struct Over(bool);

/// `child`, told whether the window's buttons stand over it, whatever the window: a frame drawn
/// inside another's page makes no room for them.
pub fn buttons(over: bool, child: impl IntoElement) -> impl IntoElement {
    within(Over(over), child)
}

/// Whether the window's buttons stand over the page: its title bar is hidden and it is not in full
/// screen, where macOS hides them.
pub(crate) fn buttons_over(window: &Window, cx: &App) -> bool {
    if let Some(Over(over)) = innermost(cx) {
        return over;
    }
    let bare = cx.try_global::<Bare>();
    bare.is_some_and(|bare| bare.0.contains(&window.window_handle().window_id())) && !window.is_fullscreen()
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, div};

    use super::*;

    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[gpui::test]
    fn a_closed_window_leaves_no_question_behind(cx: &mut TestAppContext) {
        let held = Rc::new(());
        for _ in 0..3 {
            let window = cx.add_window(|_, _| Blank);
            let held = held.clone();
            let ask = move |_: &mut Blank, window: &mut Window, cx: &mut Context<Blank>| {
                before_closing(window, cx, move |_, _| Rc::strong_count(&held) > 0);
                window.remove_window();
            };
            window.update(cx, ask).unwrap();
            cx.run_until_parked();
        }
        let asks = cx.update(|cx| cx.global::<Asks>().0.len());
        assert_eq!((asks, Rc::strong_count(&held)), (0, 1));
    }
}
