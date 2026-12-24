# Frame

The parts an app stands in. Built unless a line says what is missing.

- problem: built.
- banner: built.
- page-state: built.
- group-label: built.
- kicker: built.
- page-header: built.
- pane-tabs: built. A tab closed while it has the focus leaves it to the tab shown.
- side-panel: built. `PanelSection` takes no id: it holds nothing and hears nothing.
- rail: built.
- top-bar: built.
- status-line: built.
- sub-nav: built.
- shell-panel: built.
- command-palette: built. `PaletteSearch` puts what the app finds under the commands; a `Shell` takes it through `palette(|palette| palette.search(..))`. `title`, `empty` and the foot's `keys` are for a second palette, such as one that opens a note by its name. A command that answers later is a `Task`, which the palette drops when it lets it go.
- toast: built. It is swiped away with the pointer, down or toward the end; gpui tells of no finger apart from it.
- settings-dialog: built; its state is the app's, there is no route.
- server-menu: built; `on_recheck` is asked as the pointer or the focus comes to the face, before the tooltip shows.
- notification-inbox: built.
- tour: built; a step's target is a part marked with `tour_target`. One out of sight is scrolled to in every `scroll_area` around it;
  a scrolling box of the app's own is named with `scrolls_in`.
- refresh-control: built. A window of which nothing is to be seen does not refresh by itself; one that fell due runs as the window is seen again.
- detail-pane: built. `DetailPane` takes no id: it holds nothing itself.
- no-access: built. The web's `desktop` is the window's own to say ([desktop.md](../desktop.md)).
- service-notice: built.

Beside the parts: `Shell` with its phone layout (drawer, sheet, panel strip, place tabs), `ShellPage`,
`ShellHead`, `ShellTop`, `ShellCommands` (the commands of a page that is built before its shell), `SearchField`, `SettingRow`, `ShortcutsDialog` and the keys a window listens for (`Shortcut`, `listen`).

`SearchField` is known by the `InputState` it is given, so it takes no id. Several of them on a page all hear `/`:
leave the shortcut to one, as on the web. An item of a list, such as a `ToolbarItem`, a `PaletteCommand` or a
`Shortcut`, takes what it does as its last argument, since it is nothing without it.

gpui leaves the focus on a thing that is drawn no more, and the keys then reach nothing. Inside a `Shell` such a focus
goes to the start of the page; a part whose own things go away (tabs, tags, rows) calls `parts::keep_focus`.

In a window without a title bar ([desktop.md](../desktop.md)) the rail's head and the top bar make room for the window's buttons, move the window, and zoom it on a double click.

## Saying things as they happen

gpui names no live region, but its elements write their own AccessKit node, and AccessKit announces a live one.
`spoken(id, words)` is that: words said as they appear and as they change, `.urgent(true)` over what is being read,
`.changes()` for a line that is always there, `.around(el)` for words that are drawn. A part gives it what the web's
live region says; `Stage::heard` tells a test what was said. `noted(el, |node| ..)` writes what else gpui has no
method for, such as that a list is read only.
