# data

- badge: built.
- chip: built, with sokkel-ui's status chip, `Chip::status`.
- meter: built.
- line-badge: built.
- freshness: built.
- tree: built. While the actions of a row show, the row cuts its words before them and does not fade them, because gpui
  has no mask. `Tree::on_rename_later` is for a name that a server can refuse.
- table: built.
  - For a table inside a card, put an `unframed()` table in `Section::flush()`, with its count in the `meta` of the
    section. The table has no `inSection` of its own.
  - A row that opens has one detail, which the app draws. The head of a column is words, not a drawing.
  - `Cell::icon` puts an icon before the text of a cell.
  - Shift+F10 opens the menu of the active row. The menu key does the same on Windows and on Linux. gpui does not
    name this key on macOS.
  - The grid names its active row for a screen reader, which reads the row each time that the keys move it.
- stat: built.
- progress-cell: built.
- description-list: built. Values and terms wrap. If a value must be cut to one line, the app gives its own element.
- filter-chip: built. An option starts with an icon or a dot, or the app draws all of it (`SelectOption::row`).
  `editor_name` is the web's `editorLabel`.
- filter-bar: built. An app can save a `Filter`, with its operator by its key.
- item-card: built. `fill` is for a box with a fixed height, as in the grid of a table. The `bare_cards` of that table
  leaves the frame to the card.
- task-card: built.
- board: built. A finger drags a card immediately, because gpui has no drag after a hold.
- board-item-panel: built. The activity is an element of the app.
- sortable-grid: built.
- status-wall: built. A view that shows only a status wall keeps the screen awake with `keep_awake`
  ([desktop.md](../desktop.md)).
- agenda: built.
- series-scope-dialog: built.
- departure-board: built. `Departure::operator_mark` draws a mark in the place of the operator's name. The app sets its
  width. `title`, `track_word` and `empty_word` set the app's own words, for boards side by side.
- run-timeline: built. A finger drags immediately.
- countdown: built.
- alert-ticker: built.
- asset-grid: built. A field that accepts an asset uses the asset's own kind (`DragData::what`).
- json-tree: built. A long string wraps at its words, not at any character.
- code-readout: built.
- qr-code: built. A module is a whole number of pixels of the screen, also in a narrow container.
- api-link: built.

## Carrying from the keyboard

gpui drags with the pointer only. `DragGrip` is a grip for the pointer and the keyboard:

- Space or Enter picks the item up.
- The arrow keys carry it to the nearest place in that direction that accepts it.
- Space or Enter releases it, and Escape puts it back.

The keyboard drag moves a pointer of its own, so an element with `on_drop::<DragData>` also gets this drop. If an app
has a drop place of its own, it draws a `drop_place` in the box of that place. The arrow keys find the place by it. The
rows of the tree, the entries of the rail and the reference field do this. The arrow keys go only to places in view,
because a tree or a table does not draw the others.

## What stays in view

`sticky(head)` keeps a head, or a cover beside a long list, at the top of its scroll area. It stays there until its
`relative()` box scrolls out of view. The days of the agenda use it.
