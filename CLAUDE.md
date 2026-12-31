# sokkel-gpui

This repository has sokkel-ui's parts for [gpui](https://gpui.rs): the same tokens, themes, parts and words, drawn
natively in Rust.

- The contract is `../sokkel-design` (`parts/<id>.md` and `.json`, `tokens/`, `messages/en.json`, `principles.md`).
- The reference is `../sokkel-ui`.
- The nearest relative is `../sokkel-egui`. Its pictures (`examples/storybook/tests/snapshots`) have the same scale as
  ours, so you can compare them side by side.

## Layout

- `crates/core` (`sokkel-gpui`): tokens, theme, text, icons, overlays and the core parts.
- `crates/<name>` (`sokkel-gpui-charts`, `-maps`, ...): add-ons with an engine of their own. They depend on
  core only, never on each other.
- `crates/testkit`: draws a view without a window and compares pictures.
- `examples/storybook`: every part in its states, as an app and as pictures.
- `docs/parts/<family>.md`: each part of a family, built or not, and how it still differs from its spec.

The parts that other parts use are in `crates/core/src/widgets/`. The other parts are in a folder for each family
(`values`, `forms`, `frame`, `data`, `chat`), with one file for each part. The stories of a family are in
`examples/storybook/src/stories/<family>/`. Its pictures are in `examples/storybook/tests/snapshots/<family>/`.

## Language

Write all text in ASD-STE100 Simplified Technical English (STE): docs, tutorials, comments, commit messages, pull
requests, new app words and artifacts. These are the primary rules:

- Use a maximum of 20 words in an instruction and 25 words in other sentences.
- Give one instruction in each sentence, in the imperative. Put a condition first.
- Use the active voice and simple tenses. Do not use contractions.
- Use one common, short word for one meaning, and always the same word for the same thing.
- Say plainly what a thing does. Do not use figures of speech.
- Do not change code, identifiers, product names, established technical terms or quotations.

## How a part is written

These files in `crates/core/src/widgets/` are the models:

- `button.rs` for a part that a person can press
- `text_field.rs` for a field
- `menu.rs` for a popup
- `select.rs` for a control with a list
- `dialog.rs` for a part that covers the page

The rules for a part:

- A part is a builder that derives `IntoElement` and implements `RenderOnce`. Its first argument is its id.
- Values are controlled: the app passes the value and gets each change through `on_change`. State that the app does not
  use (hover, a highlight, a scroll position) is in `window.use_keyed_state((id, "name"), ..)`. Only a part that edits
  text or runs over time is an `Entity`.
- Write `let t = tokens(window, cx);` once, at the top of `render`. Get every color from
  `t.paint("<part>.<variant|base>.<state>.<piece>")`, or from `t.color("..")` where the spec names a token. Get every
  corner from `t.radius(..)`, every height from `t.density(..)` and every text from `text_role`. A part has no hex
  values, no font sizes and no weights of its own.
- Padding is inside the 1px edge, as in CSS: `px(px(10.0)).border_1()` is correct for `padX` 10.
- gpui has no letter spacing. Use `tracked(words, em)` for page titles and eyebrows.
- Focus: `focus(id, window, cx)` gives the handle and tells you if the part must draw the ring.
  `ring(outline, radius, border)` is an absolute child, so the part is `relative()` and does not clip.
- Popups: use `Popover` (focus, Escape, a press outside, nested popups), `attach` (position only), `over_window` (a
  scrim) and `Tooltip::on`. Never use gpui's own `.tooltip()` or `deferred()`.
- Below 768 (`t.phone`), press targets are at least `spacing-finger` tall: `t.target(height)`.
- Give everything that a person can press a `.role(..)`, an `.aria_label(..)` and a `.child(probe(name))`. A test finds
  the element by its probe.
- The words that a part says itself come from sokkel-design's `messages/en.json` by id: `word(cx, "dialogShell.cancel")`.
  For a message with arguments, use `phrase(cx, "issueCount.errors", &[("count", 2usize.into())])`, which reads the
  plurals, selects and dates of ICU. Never write a literal in the drawing code. An app's own words are arguments.
- Numbers, days, sums and periods go through `numbers`, `day`, `dates`, `money` and `periods`.
- The handler for a press has gpui's listener shape, `Fn(&Event, &mut Window, &mut App)`, so an app can pass
  `cx.listener(..)`.
- A missing value is a dash. A disabled action gives its reason (`reason`). A form never changes height when it refuses
  a value.
- Comments give the reason, in few words. Use no emojis, American English, and "Chap" in prose.
- Demo data is about the fictional Tidevann company (jobs nightly-export and sync-inventory; ada, grace, linus,
  margaret; projects harbor, juniper, larkspur). Never use a real app or person.

## What was learned the hard way

- `window.with_id` scopes kept state only during the call. The outermost element also needs its own `.id(..)`.
- A column that draws row by row forgets the state of a row that is out of sight. Keep that state above the row. Put a
  long column whose last row changes often in `LazyColumn`.
- Give a chart with many rows the same `Rc<[Row]>` in each frame. The chart reads the rows through `kept.rs`. It never
  does a pivot or a distinct over `spec.rows` in a frame.
- Text from a link or a file has limits: its size, its unpacked size, its columns and its cells.
- Recursion over text that a person writes has a limit. Test it on a 1 MB stack, or on 512 KB for a background thread.
- The spaces of a part go through `t.px`, so the part can be on a wall display or in a zoomed element.
- Child elements inherit `.truncate()`: in a truncated line, an element is also truncated. A custom `Element` must not
  implement `IntoElement`, because gpui does that for all.
- Rows drawn behind a text of several lines use `window.pixel_snap`. A weight or a slant inside an editor goes
  through a text decoration and `assets::EDITOR`.
- `CodeEditorState::set_text` emits no change event. An overlay that shows during a drag of files needs `drag_over`.
- A shortcut that steps calls `.repeats()`. A dock panel that scrolls by itself uses `DockPanel::fill()`.
- An example opens a second window through `tidevann_shared::open_beside`.

## Checks

- `make check` runs the format check, clippy, the unit tests and every picture.
- If no picture shows what a part does in a window, test it in `crates/core/tests/window`.
- A window test finds a title as "<title> dialog", "<title> panel" or "<title> section". It finds the current page of a
  trail as "<name> page", and a composer by its placeholder. `Stage::tap(name)` is a tap with a finger, and
  `Stage::hold_key` is a key that a person holds. The window of a story is not in front: a field gets no blur event before
  `stage.activate()`.
- A picture test that presses a map by its pixels moves when the fit or a corner card changes.
- `scripts/world.py` makes the finer coasts. `bun scripts/web.ts <app> --from <checkout>` makes the web's answers for the
  comparison with an example (`tests/web/data.json`). Never edit the output of these scripts by hand.
- `make snap ONLY=button` runs only the pictures whose name contains "button". A difference writes `.new.png` and
  `.diff.png` beside the saved picture. Look at them, then run `make snap ONLY=button UPDATE=1`.
- `uv run scripts/sheet.py out.png table --egui data_table` puts our pictures and those of sokkel-egui side by side.
- Look at a picture before you save it: open it, and compare it with the picture from sokkel-egui or the web.
- `make press` presses each control of each story, with the keyboard and with the pointer. It reports a panic, and a
  focus that stays on an element that is not drawn. It takes more than ten minutes, so it is not part of `make test`.
  Run it before a release, with `SHARD=1/4` to `SHARD=4/4` at the same time.
- `make coverage` counts the built parts from `docs/parts/<family>.md`. A line there is `- <id>: built ...`,
  `- <id>: not built ...` or the same in a table.
- `make storybook` opens the app.

Pictures need a GPU (Metal or Vulkan) but no screen.

## Merge and release

GitHub opens no window and compares no picture. It runs only the format check, clippy, the unit tests, the comparison
of the tokens and the audit. Thus a green result on GitHub is not sufficient for a change of code.

Before a merge of code:

1. Run `make lint`, `make test` and `make snap` locally on the exact commit that you merge.
2. If a commit is added after that, run the three commands again.
3. If the change builds or completes a part, update `docs/parts/<family>.md`. Then update the `renderers` record of
   the part in sokkel-design to the merged commit.

A release is a signed tag `vX.Y.Z` on `main`. An app depends on a tag. The minor version is the minor version of the
contract (sokkel-design). The patch version is ours.

1. Get the approval of the owner. Never make a tag without it.
2. Run `make tokens` for the newest tokens and words. It records the commit of sokkel-design in
   `crates/core/tokens/design.commit`. If the files change, merge that change first, with its pictures.
3. Open a pull request `chore: X.Y.Z`. It sets `version` in `[workspace.package]` of `Cargo.toml`, updates `Cargo.lock`
   and changes the tag in "In an app of your own" in `README.md`. Write the commit of sokkel-design in its description.
4. After the merge, run `make lint`, `make test` and `make snap` on that commit of `main`.
5. If all three pass, tag that commit as `vX.Y.Z` and push the tag.
