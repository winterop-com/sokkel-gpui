# Frame

The parts an app stands in. Built unless a line says what is missing.

- problem: built.
- banner: built.
- page-state: built. `PageState::line` is the quiet line of an empty section.
- group-label: built.
- kicker: built.
- page-header: built. `title_element` and `description_element` take a part in the words' place, such as an `InlineEdit`; `back_label` says where the way back leads.
- pane-tabs: built. A tab closed while it has the focus leaves it to the tab shown.
- side-panel: built. `PanelSection` takes no id: it holds nothing and hears nothing.
- rail: built.
- top-bar: built.
- status-line: built.
- sub-nav: built.
- shell-panel: built.
- command-palette: built. `PaletteSearch` puts what the app finds under the commands; a `Shell` takes it through `palette(|palette| palette.search(..))`. `PaletteSearch::results` asks and opens what the top bar's `Search` does. `title`, `empty` and the foot's `keys` and `words` are for a second palette, such as one that opens a note by its name. A command that answers later is a `Task`, which the palette drops when it lets it go.
- toast: built. It is swiped away with the pointer, down or toward the end; gpui tells of no finger apart from it.
- settings-dialog: built; its state is the app's, there is no route.
- server-menu: built; `on_recheck` is asked as the pointer or the focus comes to the face, before the tooltip shows.
- notification-inbox: built.
- tour: built; a step's target is a part marked with `tour_target`. One out of sight is scrolled to in every `scroll_area` around it;
  an entry of the rail is marked by `RailEntry::tour_target`;
  a scrolling box of the app's own is named with `scrolls_in`.
- refresh-control: built. A window of which nothing is to be seen does not refresh by itself; one that fell due runs as the window is seen again.
- detail-pane: built. `DetailPane` takes no id: it holds nothing itself.
- no-access: built. The web's `desktop` is the window's own to say ([desktop.md](../desktop.md)).
- service-notice: built.
- shell: built, as `Shell` with the pieces named below.
- kiosk: built. Its figures are the `Stat`s themselves, drawn as tiles, and its actions are given one at a time. The
  room's scale is worked out from the window, and `zoomed` draws the frame at it: see below what that reaches.
- prompt: built, as `PromptDialog` ([beyond.md](beyond.md)).

Beside the parts: `Shell` with its phone layout (drawer, sheet, panel strip, place tabs), `ShellPage`,
`ShellHead`, `ShellTop`, `ShellCommands` (the commands of a page that is built before its shell), `SearchField`, `SettingRow`, `ShortcutsDialog` and the keys a window listens for (`Shortcut`, `listen`).

A setting's `note` takes words and `note_element` a part, for a note with links such as a data source's attribution.

`SearchField` is known by the `InputState` it is given, so it takes no id. Several of them on a page all hear `/`:
leave the shortcut to one, as on the web. A shortcut is done once however long its key is held, unless it
`repeats()`, the web's `repeat: true`; on X11 gpui does not say that a key is held, and there it is done each time. An item of a list, such as a `ToolbarItem`, a `PaletteCommand` or a
`Shortcut`, takes what it does as its last argument, since it is nothing without it.

gpui leaves the focus on a thing that is drawn no more, and the keys then reach nothing. Inside a `Shell` such a focus
goes to the start of the page; a part whose own things go away (tabs, tags, rows) calls `parts::keep_focus`.

In a window without a title bar ([desktop.md](../desktop.md)) the rail's head and the top bar make room for the window's buttons, move the window, and zoom it on a double click. The mark of a rail that folds
is what folds it there, in both states, and what the rail holds stands centered under those buttons.

## Saying things as they happen

gpui names no live region, but its elements write their own AccessKit node, and AccessKit announces a live one.
`spoken(id, words)` is that: words said as they appear and as they change, `.urgent(true)` over what is being read,
`.changes()` for a line that is always there, `.around(el)` for words that are drawn. A part gives it what the web's
live region says; `Stage::heard` tells a test what was said. `noted(el, |node| ..)` writes what else gpui has no
method for, such as that a list is read only.

## What a wall's scale reaches

gpui has no zoom, for a window or for an element, and the library's sizes are in pixels where the web's are in rem. So
`zoomed(by, child)` scales the tokens that everything inside it reads: text and its lines, every height of the density
and the tokens' lengths but corners, rings and scrollbars. `Tokens::px(n)` is a part's own space or icon, scaled with
them. `Kiosk` and the parts a wall is made of ask for theirs that way: `DepartureBoard`, `LineBadge`, `StatusWall`,
`AlertTicker`, `Stat`, `Button`, `IconButton`, `Chip`, `Badge`, `Freshness`, `UptimeBar`, `Meter`, `ProgressBar`,
`Countdown`, `Callout`, `PersonAvatar`, `PresenceDot`, `MetaLine`, `DueText` and `Empty`. A line of one pixel stays one, as
on the web. In any other part the text and the heights grow and the small spaces between stay. What an app puts in
a kiosk is a component of its own (`RenderOnce`) where it reads the tokens, so that it reads them inside the zoom. A
popup opened from inside is scaled as its opener.
