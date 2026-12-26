# An app's window

`sokkel_gpui::desktop` is what an app needs beside its first view:

```rust
sokkel_gpui::init(cx);
desktop::start("Tidevann", cx);
desktop::open_window("Tidevann", cx, |window, cx| cx.new(|cx| Console::new(window, cx)));
```

- `start` gives the app its menus and keys (Quit, Hide, Close Window, Minimize, Zoom, Full Screen, and Edit's, which reach
  the field in focus), and has it quit with its last window. Without a menu macOS answers no Cmd+Q.
- `open_window` opens a window with no title bar on macOS: the page reaches the top edge and the window's buttons stand
  over it, as in sokkel-ui's desktop apps. Elsewhere the system's title bar stays.
- `Shell`, `SignIn` and `Kiosk` make room for the buttons by themselves, and their heads move the window; in full screen, where
  macOS hides the buttons, they take the room back. An app that opens a window with options of its own says so with
  `hide_title_bar`.
- `before_closing` has a window ask before it closes, by its button, by Cmd+W or as the app quits: one with changes not
  saved answers no, asks the person, and closes itself once they choose to leave.
- A small window, such as a launcher or its settings, is narrow and no phone: `set_window_phone(Some(false), window, cx)`
  says so for that window alone.
- `Panel` is a small window over the other programs' windows, such as one a note is typed in from anywhere. The app keeps
  one, by its title, size and place (`PanelPlace`: above the middle, in the middle, or at a point), and opens, closes or
  toggles it; `window` hands back its handle. It has no title bar, so its head is a `drags_window`.
  - On macOS it takes the keys while the program behind it stays in front, shows in every space and over an app in full
    screen, and stays while the app is hidden.
  - On Windows it stands over the other windows and out of the taskbar. On X11 the window manager is passed by, so it
    may stand over the others and not be given the keys. On Wayland it is an ordinary window, placed by the compositor.
    None of the three has been tried.
  - It counts as a window: an app given `start` quits as its last one closes, a panel too.
- `sokkel_gpui::keep_awake(id, reason, active, window, cx)`, called as a view is drawn, keeps the screen awake for a wall
  nobody touches, as the web's `useWakeLock`; `Kiosk::awake()` calls it. It is let go of when the view is drawn no more,
  when no part of the window is in sight, and when the window closes.
  - On macOS the display stays on. `pmset -g assertions` lists it by its reason.
  - On Windows and Linux only the computer is kept awake and its screen may still go dark: gpui (0.3) offers no more.
    The answer is then `Awake::Computer`, or `Awake::Refused`. Turn the screen's own sleep off there. Neither has been
    tried.
- `drags_window` makes a bar of the app's own move the window, and zoom it on a double click.
- `buttons(false, child)` is for a frame drawn inside another's page, as the storybook draws the shell's stories.

`make apps` builds every example as a macOS app with an icon in `dist/apps`; `make apps NAME=tasks` one of them. They are
signed for the Mac they were built on only: giving them to others takes an Apple developer certificate and notarizing.
