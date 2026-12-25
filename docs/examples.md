# Adding an example app

An example is a package under `examples/`, ported from sokkel-ui's folder of the same name, on `tidevann-shared`
(`examples/shared`). `examples/tasks` is the least of them and the one to copy.

| File | What it holds |
|:--|:--|
| `Cargo.toml` | The package, named as its folder: `tidevann-shared` as a dependency, and once more with the feature `shots` under `[dev-dependencies]`. |
| `src/main.rs` | `tidevann_shared::open::<Tasks>()`, nothing else. |
| `src/lib.rs`, `src/app.rs` | The view of the window, which implements `Demo`. |
| `tests/snapshots.rs` | The list of its pictures, given to `take`. A test without cargo's harness. |
| `tests/window.rs` | Where it is worth it: what a person does in the app, pressed and typed, given to the testkit's `run`. `examples/notes` has one. |
| `tests/web.rs` | Where the app has data or rules of its own: they are held against what the web's modules gave, kept in `tests/web/`. |
| `docs/parity/<name>.md` | What differs from the web's, and why. |

The data of dataviz, dhis2, fhir, models, music and scene-editor is made by `bun scripts/web.ts <name> --from <a checkout of
sokkel-ui>`: alone it says whether the file is still what the web gives, and with `--write` it keeps what it gives now.

The workspace, `make app NAME=<name>` and `make snap` find it by its folder; `make snap NAME=<name>` builds and takes
its pictures alone.

## What the shared crate does

- `Demo` is what an app says of itself: its name, its title where that is not its name (its manifest gives `make app`
  the same one, under `package.metadata.bundle`), its themes, how it starts, what it keeps and puts back, and what it
  does each second. `Kept` is written to `sokkel-gpui-<name>/settings.json` with the look and the rail, by a window
  only.
- `Frame` holds what every app has: the address, the open settings and their search, the reset question, whether the
  rail is folded, and whether the changes are saved. `app.go("larkspur")` goes to a page, `settings/appearance` opens a
  section over it.
- `Hand` is how a part's handler reaches the app: `press` for a click, `hear` for a value, `act` for what takes neither,
  `go` for an address.
- `backend::Collection` holds rows by id. Its changes answer at once; `self.frame.follow(answer, cx)` has the status
  line say that they are being saved, or why one was refused.
- `demo_commands`, `account_menu`, `appearance_section`, `demo_section`, `settings_dialog`, `reset_question` and
  `saving_line` draw what is the same in every app.
- `open_beside(cx, build)` opens another window of an app that runs. What both are to show stands in an entity that
  `build` hands over: the windows of one app share it, so nothing is sent from one to the other.
- `clips` makes the videos of the video apps: `clips::frame(&spec, seconds, size, card)` paints a scene of Tidevann's world
  at any second, and `clips::synthesize(&spec)` the sound under it, the same every time. Each new frame of a clip replaces
  the one before, which the app drops by `cx.drop_image`.
- `MARK` is Tidevann's mark. An app's own pictures come through `Demo::picture`, by the path its `Icon::asset` names.

## Rules

- Public parts only. What a part lacks goes into the library, with a story or a test.
- Read the clock by `now(cx)` and `today(cx)`: a picture holds both still.
- Nothing goes to the network, but for a live source a person has chosen in the settings: such an app takes the shared
  crate's feature `http` and gives `http::client()` as `Demo::http_client`, which only a window asks for. A test
  answers with a client of its own.
- Nothing is heard but in a window: an app with sound ([sound.md](sound.md)) calls `play_aloud` in `Demo::opened`, which
  only a window asks for, and `say_silent` where there is no output. Its tests play the same sound to nobody.
- 12 to 20 pictures, each showing something new: `shot(name, path)`, then `.dark()`, `.phone()`, `.tall(height)` and
  `.act(..)`, which presses and types as a person would. `saved(stage)` waits for the status line.
- Look at each picture beside the web's before `make snap NAME=<name> UPDATE=1`.
