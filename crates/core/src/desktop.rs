//! An app in its own window. The page goes up to the top edge of the window, and on macOS the
//! window buttons are above the head of the frame. The module also has the usual menus and keys to
//! quit, close and hide the app.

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
pub use place::{NotAPlace, WindowPlace, on_window_place};

mod place;

actions!(
    app,
    [
        /// Quits the app.
        Quit,
        /// Closes the front window.
        CloseWindow,
        /// Hides the app.
        Hide,
        /// Hides all apps but this one.
        HideOthers,
        /// Shows all apps again.
        ShowAll,
        /// Moves the front window to the Dock.
        Minimize,
        /// Makes the front window as large as its screen permits, or gives it its previous size.
        Zoom,
        /// Puts the front window in full screen, or takes it out of full screen.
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
            cx.default_global::<place::Followed>().0.remove(&closed);
        })
        .detach();
    }
    cx.default_global::<T>()
}

/// Gives the app its menus and keys, with `name` as its name in the menus. The app then quits when
/// its last window closes. Call it one time, after [`crate::init`].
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
            // After the other key: the menu shows the first one, and gpui leaves fn out of a menu, so that it would take F.
            KeyBinding::new("fn-f", FullScreen, None),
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

/// Makes `window` ask before it closes: with its button, with its key, or when the app quits.
///
/// `ask` returns whether the window can close. If there are changes that are not saved, return
/// false and show the question to the user. When the user chooses to leave, close the window with
/// [`Window::remove_window`].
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

/// Opens a window with the title `title` around the app's own view, in [`crate::root`].
///
/// On macOS, its title bar is hidden. A [`crate::Shell`] and a [`crate::SignIn`] in the window make
/// room for the window buttons, and the user can move the window by their heads. On other systems,
/// the title bar of the system stays.
pub fn open_window<V: Into<AnyView>>(
    title: impl Into<SharedString>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> V + 'static,
) {
    open_window_at(title, None, cx, build);
}

/// The same as [`open_window`], at the place that the window had before.
///
/// Get the place from [`on_window_place`] and keep it as text. A window that would be out of reach
/// goes to the center of the screen, for example after a screen is disconnected. Without a place,
/// the system chooses one.
pub fn open_window_at<V: Into<AnyView>>(
    title: impl Into<SharedString>,
    place: Option<WindowPlace>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> V + 'static,
) {
    let bare = cfg!(target_os = "macos");
    let (bounds, screen) = place.map(|place| place.on_screen(cx)).unzip();
    let options = WindowOptions {
        window_bounds: bounds,
        display_id: screen.flatten(),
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

/// The place on the main screen where a [`Panel`] opens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PanelPlace {
    /// In the horizontal center and above the vertical center, where the user expects a question.
    #[default]
    Upper,
    Center,
    /// At this top left corner, measured from the top left corner of the main screen.
    At(Point<Pixels>),
}

/// A small window above the windows of other programs, for example to type a note from anywhere.
///
/// It gets the keys while the program behind it stays in front. It has no title bar, and on macOS
/// it stays when the app is hidden. The app keeps one panel, and opens, closes or toggles it.
///
/// It counts as a window: an app that called [`start`] quits when its last window closes, also when
/// that is a panel.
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

    /// The window of the panel, while it is open.
    pub fn window(&self, cx: &App) -> Option<AnyWindowHandle> {
        match self.window.get() {
            Opened::At(window) if cx.windows().contains(&window) => Some(window),
            _ => None,
        }
    }

    /// Opens the panel around the app's own view, in [`crate::root`]. If the panel is already open,
    /// it gets the keys.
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

    /// Closes the panel, unless it asks first ([`before_closing`]).
    pub fn close(&self, cx: &mut App) {
        let Some(window) = self.window(cx) else { return };
        let close = |_: AnyView, window: &mut Window, cx: &mut App| {
            if may_close(window, cx) {
                window.remove_window();
            }
        };
        // a window at work cannot be reached, so what the panel itself asks for comes after that
        if window.update(cx, close).is_err() {
            cx.defer(move |cx| {
                window.update(cx, close).ok();
            });
        }
    }

    /// Closes the panel when it has the keys. Otherwise it opens the panel or gives it the keys.
    /// Use it for the key that shows the panel.
    pub fn toggle<V: Into<AnyView>>(&self, cx: &mut App, build: impl FnOnce(&mut Window, &mut App) -> V + 'static) {
        let typed_in = self
            .window(cx)
            .map(|window| window.update(cx, |_, window, _| window.is_window_active()));
        match typed_in {
            Some(Ok(true)) => self.close(cx),
            Some(Err(_)) => {
                let panel = self.clone();
                cx.defer(move |cx| panel.toggle(cx, build));
            }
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

/// Tells the library that `window` opened without the title bar of the system. Use it for a window
/// that the app opens itself.
pub fn hide_title_bar(window: &Window, cx: &mut App) {
    listed::<Bare>(cx).0.insert(window.window_handle().window_id());
}

#[derive(Clone, Copy)]
struct Over(bool);

/// Sets for `child` whether the window buttons are above it, for any window. A frame in the page of
/// another frame thus makes no room for the buttons.
pub fn buttons(over: bool, child: impl IntoElement) -> impl IntoElement {
    within(Over(over), child)
}

/// Whether the window's buttons stand over the page: its title bar is hidden and it is not in full
/// screen, where macOS hides them.
pub(crate) fn buttons_over(window: &Window, cx: &App) -> bool {
    match innermost(cx) {
        Some(Over(over)) => over,
        None => has_buttons(window, cx) && !window.is_fullscreen(),
    }
}

/// Whether the window's buttons stand over the page when it is not in full screen. A size that depends on them
/// uses this, so that it stays the same in full screen.
pub(crate) fn has_buttons(window: &Window, cx: &App) -> bool {
    match innermost(cx) {
        Some(Over(over)) => over,
        None => cx
            .try_global::<Bare>()
            .is_some_and(|bare| bare.0.contains(&window.window_handle().window_id())),
    }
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
