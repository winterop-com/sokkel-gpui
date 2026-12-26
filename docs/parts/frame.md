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
- command-palette: built. `PaletteSearch` puts what the app finds under the commands; a `Shell` takes it through `palette(|palette| palette.search(..))`. `PaletteSearch::results` asks and opens what the top bar's `Search` does. `title`, `empty` and the foot's `keys` and `words` are for a second palette, such as one that opens a note by its name. A command that answers later is a `Task`, which the palette drops when it lets it go. `in_page` draws it as the whole of a launcher's window: see below.
- toast: built. It is swiped away with the pointer, down or toward the end; gpui tells of no finger apart from it.
- settings-dialog: built; its state is the app's, there is no route.
- settings-page: built, as `SettingsPage`, from the groups `SettingsDialog` takes. It wants a box with a height. In a
  window of its own, `head()` draws the title, moves the window and makes room for its buttons. Escape with nothing in
  the search is the app's, to close the window with.
- hotkey-field: built. gpui 0.3 names a key and its modifiers and does not tell its place on the keyboard, so `KeyPress`
  has none. An app that registers keys by place asks the platform inside `on_record`, which runs while the system's own
  event is being handled. `on_recording` has no window to give, since a recording also ends as its window closes.
  `record_at_start` records as the field is first drawn, for a hotkey just added.
- key-caps: built.
- server-menu: built; `on_recheck` is asked as the pointer or the focus comes to the face, before the tooltip shows.
- notification-inbox: built.
- tour: built; a step's target is a part marked with `tour_target`. One out of sight is scrolled to in every `scroll_area` around it;
  an entry of the rail is marked by `RailEntry::tour_target`;
  a scrolling box of the app's own is named with `scrolls_in`.
- refresh-control: built. A window of which nothing is to be seen does not refresh by itself; one that fell due runs as the window is seen again.
- detail-pane: built. `DetailPane` takes no id: it holds nothing itself.
- no-access: built. `title`, `reason`, `signed_in_as` and `sign_out_label` stand for the web's `words`. The web's `desktop` is the window's own to say ([desktop.md](../desktop.md)).
- service-notice: built.
- shell: built, as `Shell` with the pieces named below.
- kiosk: built. Its figures are the `Stat`s themselves, drawn as tiles, and its actions are given one at a time.
  `figures_row` takes any other row in their place, such as a status wall. The
  room's scale is worked out from the window, and `zoomed` draws the frame at it: see below what that reaches.
  `awake()` keeps the screen awake while the kiosk is drawn and its window is in sight; `keep_awake` does so for any
  other view ([desktop.md](../desktop.md)).
- prompt: built, as `PromptDialog` ([beyond.md](beyond.md)).

Beside the parts: `Shell` with its phone layout (drawer, sheet, panel strip, place tabs), `ShellPage`,
`ShellHead`, `ShellTop`, `ShellCommands` (the commands of a page that is built before its shell), `SearchField`, `SettingRow`, `ShortcutsDialog` and the keys a window listens for (`Shortcut`, `listen`).

A `Setting` is an element too, so what `ThemePicker::settings` gives can stand on any page; `Setting::row` gives it an
id of its own, where two have one title. `SettingRow::dense` is as low as the density has a row, and `SettingCard`
gathers settings or rows, dense, on a card. An `error` says what stands in a setting's way.

A setting's `note` takes words and `note_element` a part, for a note with links such as a data source's attribution.

`SearchField` is known by the `InputState` it is given, so it takes no id. Several of them on a page all hear `/`:
leave the shortcut to one, as on the web. A shortcut is done once however long its key is held, unless it
`repeats()`, the web's `repeat: true`; on X11 gpui does not say that a key is held, and there it is done each time. An item of a list, such as a `ToolbarItem`, a `PaletteCommand` or a
`Shortcut`, takes what it does as its last argument, since it is nothing without it.

gpui leaves the focus on a thing that is drawn no more, and the keys then reach nothing. Inside a `Shell` such a focus
goes to the start of the page; a part whose own things go away (tabs, tags, rows) calls `parts::keep_focus`.

In a window without a title bar ([desktop.md](../desktop.md)) the rail's head and the top bar make room for the window's buttons, move the window, and zoom it on a double click. The mark of a rail that folds
is what folds it there, in both states, and what the rail holds stands centered under those buttons.

The panel beside a page is a column on a wide window and a sheet on a narrow one, and only the column is worth
keeping. An app that keeps it holds a `PanelHandle` (`Shell::panel_held_by`): `toggle` turns the one that shows,
`is_open` and `is_sheet` say which, and observing `state()` tells when to save `column()`.

An app that hears Escape before its controls do, by `intercept_keystrokes`, asks `hangs_open` first: a list, a menu, a
popover, a sheet or a dialog takes the key itself. An `attach` of the app's own that does so says `.hangs()`.

## A launcher's window

`CommandPalette::in_page` fills the room it is given, and the app goes on from there:

- It sorts by itself and passes `PaletteFilter::AsGiven`, with one `PaletteGroup` whose title is empty for a plain list.
- It hears the words by `on_query`, or hands its own `InputState` with `input`; the active row by `on_active`, which a
  theme being tried on needs; and Tab on a row by `PaletteCommand::tab`.
- Its commands say what happens to the window, as choosing one closes nothing. `on_close` is Escape with the search and the
  trail empty.
- It draws what was chosen before with `trail`, and takes a step off in `on_back`.
- `on_height` tells how tall the window would be with every row in sight; `folded` leaves the search alone, 60 tall.
- A window under 768 wide is drawn as a phone's unless `set_window_phone(Some(false), ..)` says otherwise.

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
