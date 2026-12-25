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
- `buttons(false, child)` is for a frame drawn inside another's page, as the storybook draws the shell's stories.

`make apps` builds every example as a macOS app with an icon in `dist/apps`; `make apps NAME=tasks` one of them. They are
signed for the Mac they were built on only: giving them to others takes an Apple developer certificate and notarizing.
