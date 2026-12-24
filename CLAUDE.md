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

## Checks

- `make check`: format, clippy, unit tests, every picture.
- What a part does in a window and no picture shows is tested in `crates/core/tests/window`.
- `make snap ONLY=button`: only the pictures whose name holds "button". A difference leaves `.new.png` and
  `.diff.png` beside the saved one. Look at them, then `make snap ONLY=button UPDATE=1`.
- `uv run scripts/sheet.py out.png table --egui data_table` lays pictures side by side, ours and sokkel-egui's.
- A picture is looked at before it is saved: open it, and lay it beside sokkel-egui's or the web's.
- `make coverage` counts the parts built, from `docs/parts/<family>.md`: a line there is `- <id>: built ...`,
  `- <id>: not built ...` or the same in a table.
- `make storybook` opens the app.

Pictures need a GPU (Metal or Vulkan) but no screen.
