# An app's window

`sokkel_gpui::desktop` is what an app needs in addition to its first view:

```rust
sokkel_gpui::init(cx);
desktop::start("Tidevann", cx);
desktop::open_window("Tidevann", cx, |window, cx| cx.new(|cx| Console::new(window, cx)));
```

- `start` gives the app its menus and keys: Quit, Hide, Close Window, Minimize, Zoom, Full Screen, and those of Edit,
  which go to the field in focus. It also makes the app quit when its last window closes. Without a menu, macOS does not
  do Cmd+Q.
  - Full Screen has the keys Ctrl+Cmd+F and fn+F on macOS, and F11 on other systems. The menu shows only Ctrl+Cmd+F.
- `open_window` opens a window with no title bar on macOS. The page goes up to the top edge, and the window buttons are
  on top of it, as in the desktop apps of sokkel-ui. On other systems, the title bar of the system stays.
- `open_window_at` opens a window where the user left it. `on_window_place` gives the app the new `WindowPlace` when a
  window was moved and is still again. The app keeps it as text (`to_string`, `parse`). If the screen of the window is
  gone, or if the user cannot reach the head of the window, the window opens in the center of the screen.
- `Shell`, `SignIn`, `SignUp`, `Setup` and `Kiosk` make space for the buttons automatically, and their heads move the
  window. In full screen, macOS hides the buttons, and these parts use the space again. If an app opens a window with its
  own options, it calls `hide_title_bar`.
- `sokkel_gpui::root` keeps the keyboard in place. When a press removes or disables the control with the focus, the
  nearest control gets the focus. After a press with the pointer, Tab goes on from the area around it.
- `before_closing` makes a window ask before it closes, by its button, by Cmd+W or when the app quits. A window with
  unsaved changes answers no, asks the person, and closes itself after the person chooses to leave.
- A small window, such as a launcher or its settings, is narrow but is not a phone. Call
  `set_window_phone(Some(false), window, cx)` to set this for that window only.
- `Panel` is a small window above the windows of other programs, for example a window for a note from anywhere.
  - The app keeps one `Panel`, with its title, size and place (`PanelPlace`: above the middle, in the middle, or at a
    point of the main screen). The app opens, closes or toggles it, and `window` returns its handle. It has no title
    bar, so its head is a `drags_window`.
  - On macOS it gets the keys while the program behind it stays in front. It shows in every space and above an app in
    full screen, and it stays while the app is hidden.
  - On Windows it is above the other windows and is not in the taskbar. On X11 it bypasses the window manager, so it can
    be above the other windows and not get the keys. On Wayland it is an ordinary window, and the compositor sets its
    position. We have not tried any of these three.
  - `PanelPlace::Below` opens it below an item in the menu bar, on the screen of that item and always inside that screen.
  - With `close_on_blur`, it closes when another window gets the keys. It stays if `before_closing` says no.
  - `on_open_change` says when it opens and when it closes.
  - It counts as a window. An app that called `start` quits when its last window closes, also when that window is a panel.
    If the app must continue, call `cx.set_quit_mode(QuitMode::Explicit)` after `start`.
- `MenuBarItem` is an item in the menu bar of macOS. The app keeps it, and it goes away when the app drops it.
  - `set_image` replaces the image, for example each second. An SVG is sharp on every screen. macOS draws it in the color
    of the menu bar, or with `colored` in its own colors. `is_dark` says which colors are readable there.
  - `set_text` puts a short text after the image. Its digits all have the same width.
  - `set_label` sets what a screen reader says in place of the text. It also shows under the pointer. Give the readings
    in words, and set it again when they change.
  - `mark_while_open` draws the item as selected while its panel is open.
  - `on_press` gives the place of the item, for `PanelPlace::Below`. A right-click opens the menu of `set_menu`. Without
    `on_press`, each press opens the menu.
  - The menu does not show the keys of its actions. On other systems, the item does nothing.
  - `cargo run -p sokkel-gpui --example menu_bar` shows an item with a panel.
- `sokkel_gpui::keep_awake(id, reason, active, window, cx)` keeps the screen awake for a wall display that nobody touches,
  as `useWakeLock` does on the web. Call it when a view is drawn. `Kiosk::awake()` calls it. The effect ends when the view
  is no longer drawn, when no part of the window is in sight, and when the window closes.
  - On macOS the display stays on. `pmset -g assertions` lists it by its reason.
  - On Windows and Linux only the computer stays awake, and its screen can still go dark, because gpui (0.3) has no more
    than that. The answer is then `Awake::Computer`, or `Awake::Refused`. Set the screen's own sleep to off there. We
    have not tried either system.
- `drags_window` makes a bar of the app move the window, and zoom it on a double click.
- `window_strip` is for a page that fills a window and has no bar, such as a `PageState` while the app starts. Put it
  first in a `relative` page. In a window without a title bar, a strip as high as a top bar then moves the window, and
  a double click zooms it. `SignIn`, `SignUp` and `Setup` have this strip across their full width, and `NoAccess` has a
  bar that does the same.
- `buttons(false, child)` is for a frame inside the page of another frame. The storybook draws the stories of the shell
  this way.

`make apps` builds every example as a macOS app with an icon in `dist/apps`. `make apps NAME=tasks` builds one of them.
The signature of these apps is only for the Mac that built them. To give them to other people, you need an Apple
developer certificate and notarization.
