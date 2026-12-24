# How the parts speak to an app

One shape for each thing an app says or hears, so what is learned on one part holds on the next.

- **Handlers** take gpui's listener shape, `Fn(&Event, &mut Window, &mut App)`, so `cx.listener(..)` fits every one.
  The value is told by reference, small ones too: `&bool`, `&f64`, `&SharedString`, `&Option<Day>`. Lists are slices,
  `&[SharedString]`. A press tells `&ClickEvent`. More than one value is a struct with named fields, not a tuple.
- **Handlers are builders**, `on_..`, never arguments of `new`.
- **Open and shut**: `open(bool)`, `default_open(bool)`, `on_open_change(&bool)`. `on_open` is only for "this one was
  opened" and tells which. Folded parts (rail, panel) keep `collapsed`, `default_collapsed`, `on_collapsed_change`.
- **What a field or a tab strip holds**: `value`, `default_value` where it can keep its own, `on_change`.
- **What is chosen among things** (rows, nodes, cards, tiles): `selected`, `default_selected`, `on_select`.
- **A held value has its plain name, the first value is `default_..`**: `sort` and `default_sort`, `page` and `default_page`.
- **Moves** tell what moved, from where and to where, by key and place: `Moved { id, from, to }`.
- **`new(id, ..)`**: the id first, then the label where the part has one. The value is a builder.
- **What may be missing** takes `impl Into<Option<_>>`: bounds, icons, times.
- **Spans** are `std::time::Duration`; moments are milliseconds since 1970 as `i64`.
- **Sizes** are `.size(ControlSize)` where the steps are small, medium and large.
- **Everything that can be shut** has `disabled` and `reason`.
- Ids and words are `SharedString`. Nothing public shadows Rust's prelude or has a name that says nothing at the crate's
  root; drawing helpers the add-ons need stand in a `#[doc(hidden)]` module.
