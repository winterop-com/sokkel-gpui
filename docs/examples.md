# Adding an example app

An example is a package under `examples/`. It is a port of the folder with the same name in sokkel-ui, and it uses
`tidevann-shared` (`examples/shared`). `examples/tasks` is the smallest example. Copy that one.

| File | What it holds |
|:--|:--|
| `Cargo.toml` | The package, with the same name as its folder. `tidevann-shared` is a dependency, and is also under `[dev-dependencies]` with the feature `shots`. |
| `src/main.rs` | `tidevann_shared::open::<Tasks>()`, nothing else. |
| `src/lib.rs`, `src/app.rs` | The view of the window, which implements `Demo`. |
| `tests/snapshots.rs` | The list of its pictures, given to `take`. A test without the harness of cargo. |
| `tests/window.rs` | Only where it is useful: what a person presses and types in the app, given to `run` of the testkit. `examples/notes` has one. |
| `tests/web.rs` | Only where the app has data or rules of its own. It compares them with the output of the web's modules, which is in `tests/web/`. |
| `docs/parity/<name>.md` | The differences from the web's app, and the reasons. |

`bun scripts/web.ts <name> --from <a checkout of sokkel-ui>` makes the data of dataviz, dhis2, fhir, models, music and
scene-editor. Without more options, it tells you if the file still agrees with the output of the web. With `--write`, it
saves the output that it makes now.

The workspace, `make app NAME=<name>` and `make snap` find the example by its folder. `make snap NAME=<name>` builds
this example and takes its pictures only.

## What the shared crate does

- `Demo` describes an app:
  - its name, and its title where that is different from its name. Its manifest gives `make app` the same title, under
    `package.metadata.bundle`.
  - its themes, how it starts, what it keeps and restores, and what it does each second.
- `Kept` is written to `sokkel-gpui-<name>/settings.json`, with the look and the rail. Only a window writes it.
  - A save writes a new file and then gives it the name of the old file, so a stop in the middle loses nothing.
  - A file that does not read gets the name `settings.json.bad`, and the app prints one line and starts with its
    defaults.
- `Frame` contains what every app has: the address, the open settings and their search, and the reset question. It also
  knows if the rail is folded and if the changes are saved. `app.go("larkspur")` goes to a page. `settings/appearance`
  opens a section over the page.
- `Hand` connects the handler of a part to the app: `press` for a click, `hear` for a value, `act` for a handler that gets
  neither, `go` for an address.
- `backend::Collection` contains rows by id. Its changes answer immediately. With `self.frame.follow(answer, cx)`, the
  status line says that the app saves the changes, or why the backend refused one.
- `demo_commands`, `account_menu`, `appearance_section`, `demo_section`, `settings_dialog`, `reset_question` and
  `saving_line` draw what is the same in every app.
- `open_beside(cx, build)` opens one more window of an app that runs. Put what the two windows show in an entity that
  `build` passes to the new window. The windows of one app share the entity, so no window sends data to a different window.
- `clips` makes the videos of the video apps. `clips::frame(&spec, seconds, size, card)` paints a scene of the Tidevann
  world at any second. `clips::synthesize(&spec)` makes the sound for it, the same every time. Each new frame of a clip
  replaces the one before, which the app drops with `cx.drop_image`.
- `MARK` is the Tidevann mark. The pictures of an app come through `Demo::picture`, by the path in its `Icon::asset`.

## Rules

- Use public parts only. If a part does not have a function that you need, add it to the library, with a story or a test.
- Read the clock with `now(cx)` and `today(cx)`. A picture holds both constant.
- Do not use the network, except for a live source that a person selected in the settings. Such an app uses the feature
  `http` of the shared crate and gives `http::client()` as `Demo::http_client`. Only a window asks for it. A test
  answers with a client of its own.
- Play sound only in a window. An app with sound ([sound.md](sound.md)) calls `play_aloud` in `Demo::opened`, which
  only a window asks for. It calls `say_silent` where there is no output. Its tests play the same sound without an output.
- Take 12 to 20 pictures, and show something new in each. Use `shot(name, path)`, then `.dark()`, `.phone()`,
  `.tall(height)` and `.act(..)`, which presses and types as a person does. `saved(stage)` waits for the status line.
- Compare each picture with the web's picture before you run `make snap NAME=<name> UPDATE=1`.
