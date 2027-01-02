# Frame

The parts of the frame around an app. Each part is built unless its line says what is missing.

- problem: built.
- banner: built.
- page-state: built. `PageState::line` is the quiet line of an empty section.
- group-label: built.
- kicker: built.
- page-header: built. `title_element` and `description_element` take a part in the place of the words, such as an
  `InlineEdit`. `back_label` says where the way back leads.
- pane-tabs: built. If a tab closes while it has the focus, the focus goes to the tab that shows.
- side-panel: built. `PanelSection` takes no id, because it keeps no state and handles no events.
- rail: built. Give `on_collapsed_change` to each rail that is not a strip. The sidebar button is then first in its head.
  - `mark` is only for a strip. A wide rail has the button and the name.
  - `RailEntry::value` is a short reading at the end of a row, such as 75%. A collapsed rail and a strip leave it out.
  - It is 240 wide at the start, or 264 in a window whose buttons stand over it. `default_size` sets another width.
  - A count over an icon is gray. `count_tone(CountTone::Critical)` gives it the critical color, for something wrong
    that a person must look at.
- top-bar: built. `sidebar` adds the same button for a frame without a rail, such as an editor.
- status-line: built.
- sub-nav: built.
- shell-panel: built.
- command-palette: built.
  - `PaletteSearch` puts the results that the app finds under the commands. A `Shell` takes it through
    `palette(|palette| palette.search(..))`. `PaletteSearch::results` asks and opens as the `Search` of the top bar does.
  - `title`, `empty`, and `keys` and `words` for the foot are for a second palette, such as one that opens a note by its
    name.
  - A command that answers later is a `Task`. If the palette closes before the answer, it drops the task.
  - `in_page` draws the palette as the full content of a launcher's window. See [A launcher's window](#a-launchers-window).
- toast: built. `Toaster::place` puts the toasts at the bottom or the top, at the end or in the middle. A person swipes
  a toast away with the pointer, past its edge or toward the end. gpui reports a finger as a pointer.
- settings-dialog: built. Its state is in the app, because there is no route. `SettingsSection::part` adds a part.
- settings-page: built, as `SettingsPage`, from the groups that `SettingsDialog` takes. It needs a box with a height.
  - In a window of its own, `head()` draws the title, moves the window and makes space for its buttons.
  - If the search is empty, the app gets Escape, and can close the window with it.
- hotkey-field: built.
  - gpui 0.3 names a key and its modifiers but does not give its place on the keyboard, so `KeyPress` has no place. If an
    app registers keys by place, it asks the platform inside `on_record`. `on_record` runs while the system's own event
    is in progress.
  - `on_recording` gives no window, because a recording also ends when its window closes.
  - `record_at_start` starts a recording when the field is first drawn, for a hotkey that a person just added.
- key-caps: built.
- server-menu: built. It calls `on_recheck` when the pointer or the focus comes to its face, before the tooltip shows.
- notification-inbox: built.
- tour: built. The target of a step is a part that is marked with `tour_target`.
  - If a target is out of sight, the tour scrolls to it in every `scroll_area` around it.
  - `RailEntry::tour_target` marks an entry of the rail.
  - `scrolls_in` names a scroll box of the app.
- refresh-control: built. A window that is fully out of sight does not refresh by itself. If a refresh becomes due in
  that time, it runs when the window is visible again.
- detail-pane: built. `DetailPane` takes no id, because it keeps no state itself.
- no-access: built. `title`, `reason`, `signed_in_as` and `sign_out_label` are the web's `words`. For the web's `desktop`,
  the window itself has the setting ([desktop.md](../desktop.md)).
- service-notice: built.
- shell: built, as `Shell` with the pieces named below.
- kiosk: built.
  - Its figures are the `Stat`s themselves, drawn as tiles. An app gives its actions one at a time. `figures_row` takes
    any other row in the place of the figures, such as a status wall.
  - The kiosk calculates the scale of the room from the window, and `zoomed` draws the frame at that scale. See
    [What a wall's scale reaches](#what-a-walls-scale-reaches).
  - `awake()` keeps the screen awake while the kiosk is drawn and its window is in sight. `keep_awake` does this for any
    other view ([desktop.md](../desktop.md)).
- prompt: built, as `PromptDialog` ([beyond.md](beyond.md)).

These are in addition to the parts:

- `Shell` with its phone layout (drawer, sheet, panel strip, place tabs)
- `ShellPage`, `ShellHead`, `ShellTop`
- `ShellCommands` (the commands of a page that is built before its shell)
- `SearchField`, `SettingRow`, `ShortcutsDialog`
- the keys that a window listens for (`Shortcut`, `listen`)

A `Setting` is also an element, so the output of `ThemePicker::settings` can be on any page. If two settings have the same
title, `Setting::row` gives one an id of its own. `SettingRow::dense` has the minimum row height of the density.
`SettingCard` puts settings or rows on a card, dense.

An `error` says what is wrong with a setting. The `note` of a
setting takes words. `note_element` takes a part, for a note with links such as the attribution of a data source.

`SearchField` is identified by its `InputState`, so it takes no id. If a page has several of them, all of them get `/`.
Give the shortcut to one only, as on the web.

A shortcut runs once, however long a person holds its key, unless it calls `repeats()`, the web's `repeat: true`. On X11,
gpui does not report that a person holds a key, so there the shortcut runs each time.

The keys of a shortcut have `mod-`, `alt-` and `shift-` before the key, such as `mod-alt-left`. With `alt-`, the shortcut
goes by the key and not by the character that Option types. In a debug build, `Shortcut::new` panics on any other word.

An item of a list takes its action as its last argument, because an item has no use without an action. Examples are
`ToolbarItem`, `PaletteCommand` and `Shortcut`.

gpui leaves the focus on an element that is no longer drawn, and then no element gets the keys. Inside a `Shell`, such a
focus goes to the start of the page. If the items of a part can go away (tabs, tags, rows), the part calls
`parts::keep_focus`.

In a window without a title bar ([desktop.md](../desktop.md)), the head of the rail and the top bar make space for the
window buttons. They also move the window, and zoom it on a double click.

The start of the window is the same in each app:

1. The window buttons, where the system draws them.
2. The sidebar button. It is at the same place in both states, and it keeps the focus after a press.
3. The name of the app while the sidebar is open. In an editor, this is the trail.

If a rail folds, its icons are centered under the window buttons. A folded rail is narrower than the window buttons and the
sidebar button. Thus the rail draws the button over the start of the bar beside it, and that bar leaves the room free. In a
shell without a top bar, the button and the name are in a row below the window buttons.

Mod+B presses the sidebar button, also while a person types in a field. In an editor of text, these keys do nothing. If the
app gives a `Shortcut` for Mod+B, only that one runs, and the tooltip of the button does not show the keys. The tooltip does
not know a key that the app binds with gpui's own `bind_keys`, but that key also comes first.

The panel beside a page is a column on a wide window and a sheet on a narrow window. Only the column is useful to save. An
app that saves it holds a `PanelHandle` (`Shell::panel_held_by`). `toggle` opens or closes the one that shows, and
`is_open` and `is_sheet` give its state. Observe `state()` to know when to save `column()`.

An app can get Escape before its controls do, by `intercept_keystrokes`. Such an app calls `hangs_open` first, because a
list, a menu, a popover, a sheet or a dialog takes the key itself. If an `attach` of the app also takes Escape, it calls
`.hangs()`.

## A launcher's window

`CommandPalette::in_page` fills its space, and the app does the rest:

- The app sorts by itself and passes `PaletteFilter::AsGiven`. For a plain list, it gives one `PaletteGroup` with an
  empty title.
- The app gets the words by `on_query`, or gives its own `InputState` with `input`.
- The app gets the active row by `on_active`, for example to preview a theme. It gets Tab on a row by
  `PaletteCommand::tab`.
- The commands say what happens to the window, because a selection closes nothing. `on_close` is Escape when the search
  and the trail are empty.
- `trail` draws the earlier selections, and the app removes a step in `on_back`.
- `on_height` gives the height of the window with every row in sight. `folded` shows only the search, 60 tall.
- A window under 768 wide is drawn as on a phone, unless `set_window_phone(Some(false), ..)` says otherwise.

## Saying things as they happen

gpui names no live region, but its elements write their own AccessKit node, and AccessKit announces a live node.
`spoken(id, words)` uses this: a screen reader says the words when they appear and when they change.

- `.urgent(true)` interrupts the text that the screen reader reads.
- `.changes()` is for a line that is always there. It says only a change, not the first words.
- `.around(el)` is for words that are drawn.

A part gives `spoken` the text of the web's live region. `Stage::heard` tells a test what was said. `noted(el, |node| ..)`
writes other properties for which gpui has no method, such as that a list is read only.

## What a wall's scale reaches

gpui has no zoom, for a window or for an element. The sizes of the library are in pixels, but the web's are in rem. For
this reason, `zoomed(by, child)` scales the tokens that everything inside it reads. It scales text and its lines, every
height of the density, and the lengths of the tokens. It does not scale corners, rings and scrollbars.

`Tokens::px(n)` is a space or an icon of a part itself, and it scales with the tokens. `Kiosk` and the parts for a wall
display use it: `DepartureBoard`, `LineBadge`, `StatusWall`, `AlertTicker`, `Stat`, `Button`, `IconButton`, `Chip`, `Badge`,
`Freshness`, `UptimeBar`, `Meter`, `ProgressBar`, `Countdown`, `Callout`, `PersonAvatar`, `PresenceDot`, `MetaLine`,
`DueText` and `Empty`.

- A line of one pixel stays one pixel, as on the web.
- In any other part, the text and the heights grow, but the small spaces between them do not.
- If the content that an app puts in a kiosk reads the tokens, make it a component of its own (`RenderOnce`). It then
  reads them inside the zoom.
- A popup that opens from inside has the same scale as its opener.
