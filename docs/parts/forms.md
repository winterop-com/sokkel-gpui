# forms

- section: built.
- unfoldable: built.
- issue-count: built.
- property-row: built. The part draws the dotted underline, because gpui has none.
- component-section: built.
- date-field: built.
- time-field: built. Its placeholders, `hh:mm` and `h:mm`, have no message in sokkel-design.
- time-range-picker: built. The calendar is in the crate, so an app sets `loading` only if the app itself waits for
  something.
- period-picker: built.
- repeat-field: built. An English "and" joins the weekdays in the line of the rule, because sokkel-design has no message
  for a list. The field has no label of its own that an app can set: the select is always "Repeats".
- tree-select: built.
- reference-field: built. The field filters a page to the accepted kinds after the page arrives. It is better
  that the source filters by kind, if it can.
- repeated-group: built. A drag near an edge scrolls a `scroll_area` around the group. It does not scroll a `div` that
  scrolls by itself.
- letter: built.
- line-items: built.
- schema-form: built. A form is a `SchemaFormState` that the app keeps and a `SchemaForm` that draws it. `scrolls_in`
  names the area with the marks of the form. The web finds this area by itself.

These items have no spec of their own:

- `PersonAvatar` and `PresenceDot` are in `widgets/avatar.rs`.
- `SearchList` is in `widgets/search_list.rs`. It is a search over options that it has, or that it asks for one page at a
  time. It works alone or in a `Select::search`. `on_create` offers to make the item that the person types.

`ChoicesField` keeps several choices as chips. It is the web's `AsyncSelect` with `multiple`. Its search is in the
list, not among the chips.

`Sorting` in `widgets/sortable.rs` contains the order of items that a person drags or moves with the arrow keys, in a
column or a grid. The sortable grid uses it.
