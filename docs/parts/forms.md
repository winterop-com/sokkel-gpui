# forms

- section: built.
- unfoldable: built.
- issue-count: built.
- property-row: built. The dotted underline is drawn by the part, since gpui has none.
- component-section: built.
- date-field: built.
- time-field: built. Its placeholders, `hh:mm` and `h:mm`, have no message in sokkel-design.
- time-range-picker: built.
- period-picker: built. A field's help stands between the select and the typed input.
- repeat-field: built. The weekdays in the rule's line are joined with an English "and": sokkel-design has no message for
  a list. It has no label of its own to give, the select is always "Repeats".
- tree-select: built.
- reference-field: built. A page asked for is narrowed to the kinds taken once it has come, so a source that can filter by
  kind should.
- repeated-group: built. The other rows jump aside while one is dragged, without sliding. A drag near an edge
  scrolls a `scroll_area` around the group, not a `div` that scrolls by itself.
- letter: built.
- line-items: built.
- schema-form: built. A form is a `SchemaFormState` the app keeps and a `SchemaForm` that draws it; `scrolls_in`
  names the area its marks run along, which the web finds by itself.

`PersonAvatar` and `PresenceDot`, which have no spec of their own, stand in `widgets/avatar.rs`.
`SearchList`, which has no spec either, stands in `widgets/search_list.rs`: a search over options held
or asked for a page at a time, by itself or in a `Select::search`; `on_create` offers to make what is typed.
`ChoicesField` keeps several choices as chips, the web's `AsyncSelect` with `multiple`. Its search stands in the list,
not among the chips.

`Sorting` in `widgets/sortable.rs` holds the order of things dragged or moved by the arrow keys, in a column or
a grid; the sortable grid stands on it.
