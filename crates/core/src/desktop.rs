//! An app in a window of its own: the page reaches the window's top edge, macOS's buttons standing
//! over the frame's head, and the menus and keys every app has quit it, close it and hide it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyView, App, Global, IntoElement, KeyBinding, Menu, MenuItem, OsAction, QuitMode, SharedString, SystemMenuType,
    TitlebarOptions, Window, WindowId, WindowOptions, actions, point, px, size,
};
use gpui_base::input;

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
    cx.default_global::<Asks>().0.insert(id, Rc::new(ask));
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
    cx.spawn(async move |_| opening.await.map(|_| ()).expect("a window opens"))
        .detach();
    cx.activate(true);
}

/// Says that `window` was opened without the system's title bar, for one the app opens itself.
pub fn hide_title_bar(window: &Window, cx: &mut App) {
    cx.default_global::<Bare>().0.insert(window.window_handle().window_id());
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
