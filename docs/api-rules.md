# How the parts speak to an app

Each thing that an app gives or gets has one shape. What you learn on one part is also correct for the next part.

- **Handlers** have gpui's listener shape, `Fn(&Event, &mut Window, &mut App)`, so `cx.listener(..)` fits every handler.
  - A handler gets the value by reference, also a small value: `&bool`, `&f64`, `&SharedString`, `&Option<Day>`.
  - Lists are slices, `&[SharedString]`. A press gives `&ClickEvent`.
  - More than one value is a struct with named fields, not a tuple.
- **Handlers are builders**, `on_..`, never arguments of `new`.
- **Open and closed**: `open(bool)`, `default_open(bool)`, `on_open_change(&bool)`. `on_open` is only for "this one was
  opened", and it gives the item. Parts that fold (rail, panel) keep `collapsed`, `default_collapsed`,
  `on_collapsed_change`.
- **The value of a field or a tab strip**: `value`, `default_value` where the part can keep its own value, `on_change`.
- **A selection among things** (rows, nodes, cards, tiles): `selected`, `default_selected`, `on_select`.
- **A value that the app holds has its plain name, and the first value is `default_..`**: `sort` and `default_sort`,
  `page` and `default_page`.
- **Moves** give what moved, from where and to where, by key and place: `Moved { id, from, to }`.
- **`new(id, ..)`**: the id is first, then the label where the part has one. The value is a builder.
- **A value that can be absent** has the type `impl Into<Option<_>>`: bounds, icons, times.
- **Spans** are `std::time::Duration`. Moments are milliseconds since 1970 as `i64`.
- **Sizes** are `.size(ControlSize)` where the steps are small, medium and large.
- **Everything that an app can disable** has `disabled` and `reason`.
- Ids and words are `SharedString`.
- Nothing public shadows the prelude of Rust, or has an unclear name at the root of the crate. Drawing helpers that the
  add-ons need are in a `#[doc(hidden)]` module.
