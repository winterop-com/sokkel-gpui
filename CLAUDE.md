# sokkel-gpui

sokkel-ui's parts for [gpui](https://gpui.rs): the same tokens, themes, parts and words, drawn natively in
Rust. The contract is `../sokkel-design` (`parts/<id>.md` and `.json`, `tokens/`, `messages/en.json`,
`principles.md`); the reference is `../sokkel-ui`; the nearest relative is `../sokkel-egui`, whose pictures
(`examples/storybook/tests/snapshots`) are drawn at the same scale and can be laid beside ours.

## Layout

- `crates/core` (`sokkel-gpui`): tokens, theme, text, icons, overlays and the core parts.
- `crates/<name>` (`sokkel-gpui-charts`, `-maps`, ...): add-ons with an engine of their own. They depend on
  core only, never on each other.
- `crates/testkit`: draws a view without a window and compares pictures.
- `examples/storybook`: every part in its states, as an app and as pictures.
- `docs/parts/<family>.md`: each part of a family, built or not, and what still differs from its spec.

The parts others build on stand in `crates/core/src/widgets/`; the rest stand in a folder by family (`values`,
`forms`, `frame`, `data`, `chat`), a file a part. A family's stories stand in
`examples/storybook/src/stories/<family>/`, its pictures in `examples/storybook/tests/snapshots/<family>/`.

## How a part is written

`crates/core/src/widgets/button.rs` is the model for a pressable part, `text_field.rs` for a field,
`menu.rs` for a popup, `select.rs` for a control with a list, `dialog.rs` for what covers the page.

- A part is a builder that derives `IntoElement` and implements `RenderOnce`. Its first argument is its id.
  Values are controlled: the app passes the value and hears `on_change`. State the app has no use for
  (hover, a highlight, a scroll position) lives in `window.use_keyed_state((id, "name"), ..)`. Only what
  edits text or runs over time is an `Entity`.
- `let t = tokens(window, cx);` once at the top of `render`. Every color comes from `t.paint("<part>.<variant|base>.<state>.<piece>")`,
  or `t.color("..")` where the spec names a token; every corner from `t.radius(..)`; every height from
  `t.density(..)`; every text from `text_role`. No hex values, no font sizes, no weights of its own.
- Padding stands inside the 1px edge, as CSS's does: `px(px(10.0)).border_1()` is right for `padX` 10.
- Letter spacing does not exist in gpui: `tracked(words, em)` for page titles and eyebrows.
- Focus: `focus(id, window, cx)` gives the handle and whether to draw the ring; `ring(outline, radius, border)` is an
  absolute child, so the part is `relative()` and does not clip.
- Popups: `Popover` (focus, Escape, press outside, nesting), `attach` (placing alone), `over_window` (a scrim),
  `Tooltip::on`. Never gpui's own `.tooltip()` or `deferred()`.
- Below 768 (`t.phone`) press targets are at least `spacing-finger` tall: `t.target(height)`.
- Give everything pressable a `.role(..)`, an `.aria_label(..)` and a `.child(probe(name))`: the probe is how a
  test finds it.
- Words a part says itself come from sokkel-design's `messages/en.json` by id: `word(cx, "dialogShell.cancel")`, or
  `phrase(cx, "issueCount.errors", &[("count", 2usize.into())])` for one with arguments, which reads ICU's plurals,
  selects and dates. Never a literal in the drawing code. An app's own words are arguments.
- Numbers, days, sums and periods go through `numbers`, `day`, `dates`, `money` and `periods`.
- What a press does takes gpui's listener shape, `Fn(&Event, &mut Window, &mut App)`, so an app can pass
  `cx.listener(..)`.
- A missing value is a dash. A shut action says why (`reason`). A form never changes height when a value is refused.
- Comments say why, in few words. No emojis, American English, "Chap" in prose. Demo data is the fictional
  Tidevann company (jobs nightly-export and sync-inventory; ada, grace, linus, margaret; projects harbor,
  juniper, larkspur), never a real app or person.

## What was learned the hard way

- `window.with_id` scopes kept state only during the call: the outermost element needs its own `.id(..)` too.
- What a row of a column drawn row by row holds is forgotten out of sight: keep its state above it. A long
  column whose last row changes often goes in `LazyColumn`.
- A chart over many rows is handed the same `Rc<[Row]>` each frame and reads them through `kept.rs`, never by a
  pivot or a distinct over `spec.rows` in a frame.
- Text from a link or a file has limits: its size, its unpacked size, its columns and its cells.
- Recursion over text a person writes is bounded and tested on a 1 MB stack, on a background thread 512 KB.
- A part's spaces go through `t.px`, so it can stand on a wall or in something zoomed.
- `.truncate()` is inherited: an element in a cut line is cut too. A custom `Element` must not implement
  `IntoElement`, which gpui does for all.
- Rows drawn behind a text of several lines use `window.pixel_snap`. A weight or a slant inside an editor goes
  through a text decoration and `assets::EDITOR`.
- `CodeEditorState::set_text` emits no change event. An overlay shown while files are dragged needs `drag_over`.
- A shortcut that steps says `.repeats()`. A dock panel that scrolls by itself takes `DockPanel::fill()`.
- An example opens a second window through `tidevann_shared::open_beside`.

## Checks

- `make check`: format, clippy, unit tests, every picture.
- What a part does in a window and no picture shows is tested in `crates/core/tests/window`.
- A window test finds a title as "<title> dialog", "<title> panel" or "<title> section", and a composer by its
  placeholder. `Stage::tap(name)` is a finger's tap, `Stage::hold_key` a key held. A story's window is not in
  front: a field hears no blur before `stage.activate()`.
- A picture test that presses a map by its pixels moves when the fit or a corner card changes.
- `scripts/world.py` makes the finer coasts and `bun scripts/web.ts <app> --from <checkout>` the web's
  answers an example is held against (`tests/web/data.json`): never edit what they write by hand.
- `make snap ONLY=button`: only the pictures whose name holds "button". A difference leaves `.new.png` and
  `.diff.png` beside the saved one. Look at them, then `make snap ONLY=button UPDATE=1`.
- `uv run scripts/sheet.py out.png table --egui data_table` lays pictures side by side, ours and sokkel-egui's.
- A picture is looked at before it is saved: open it, and lay it beside sokkel-egui's or the web's.
- `make coverage` counts the parts built, from `docs/parts/<family>.md`: a line there is `- <id>: built ...`,
  `- <id>: not built ...` or the same in a table.
- `make storybook` opens the app.

Pictures need a GPU (Metal or Vulkan) but no screen.
