# data

- badge: built.
- chip: built, and sokkel-ui's status chip, `Chip::status`.
- meter: built.
- line-badge: built.
- freshness: built.
- tree: built. While a row's actions show, its words are cut before them, not faded: gpui has no mask. `Tree::on_rename_later` is for a name refused by a server.
- table: built. A table inside a card is `Section::flush()` with the table `unframed()` in it and its count in the section's `meta`, rather than an `inSection` of the table's own. A row that opens has one detail, drawn by the app; a column's head is words, not a drawing. `Cell::icon` leads a cell's text with an icon.
- stat: built.
- progress-cell: built.
- description-list: built. Values and terms wrap; a value cut to one line is the app's own element.
- filter-chip: built. An option leads with an icon or a dot, or is drawn whole by the app (`SelectOption::row`). `editor_name` is the web's `editorLabel`.
- filter-bar: built. `Filter` can be kept, its operator by its key.
- item-card: built (`fill` for a box of a fixed height, as in a table's grid, whose `bare_cards` leaves the frame to the card).
- task-card: built.
- board: built. A finger drags a card at once, as gpui has no drag after a hold.
- board-item-panel: built; the activity is the app's own element.
- sortable-grid: built.
- status-wall: built. A view that shows one alone keeps the screen awake with `keep_awake` ([desktop.md](../desktop.md)).
- agenda: built.
- series-scope-dialog: built.
- departure-board: built. `Departure::operator_mark` draws a mark in place of the operator's name; it is as wide as the app says.
  `title`, `track_word` and `empty_word` say the app's own words, for boards side by side.
- run-timeline: built. A finger drags at once.
- countdown: built.
- alert-ticker: built.
- asset-grid: built. A field that takes an asset goes by the asset's own kind (`DragData::what`).
- json-tree: built. A long string wraps at its words, not at any character.
- code-readout: built.
- api-link: built.

## Carrying from the keyboard

gpui drags with the pointer alone. `DragGrip` is a thing's grip for both: Space or Enter picks the thing up, the arrows
carry it to the nearest place that way which takes it, Space or Enter lets it go and Escape puts it back. The carry
moves a pointer of its own, so whatever hears `on_drop::<DragData>` hears it too. A place of an app's own draws a
`drop_place` in its box, which is how the arrows find it; the tree's rows, the rail's entries and the reference field do.
Only the places in view are reached, as a tree or a table draws no others.

## What stays in view

`sticky(head)` holds a head, or a cover beside a long list, at the top of what scrolls until the `relative()` box it is
put in has gone by. The agenda's days stand on it.
