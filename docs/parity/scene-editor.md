# Scene editor: sokkel-ui's 3D scene, moved by hand and played by scripts

`examples/scene-editor` is sokkel-ui's `examples/scene-editor/web`, ported one to one with the public parts of
sokkel-gpui, its `scene` and `dock` crates, and the ground every example stands on (`examples/shared`). The harbor's
pier scene is moved, turned and scaled with handles, listed, inspected, painted by a chat and played by small Lua
scripts, all of it in one undo history.

The Lua is the web's own small interpreter, `lua.ts`, carried over line for line: no Lua runtime and no C. The seed, the
prefabs' shapes, the history with its joined steps and its depth, the player at every time scale, scripts that fail, the
interpreter over 49 sources and the assistant's answers to 69 requests are held in `tests/web.rs` against what the web's
own modules gave for `tests/web/inputs.json`, run under bun with the clock held. The pictures in
`examples/scene-editor/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=scene-editor       # the app in a window
make snap NAME=scene-editor      # its pictures
cargo test -p scene-editor       # the web's answers, and what is typed, pressed and dragged
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The scene, the scripts, the preferences, the panes and the look are kept in `sokkel-gpui-scene-editor/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend, and the toast "Could not save the scene" cannot come: nothing refuses a change here. | The web's waits and refusals are made up. |
| Closing | What was changed in the last 600 ms is kept too. | The web saves 600 ms after the last change, and a page closed before that loses it. A window can say what it holds as it closes. |
| Scripts | What a script may do is bounded: 20,000 steps each time it runs, 200,000 for all the scripts of one frame, calls and values nested 200 deep, a text of 10,000 bytes, and as written 200 values in an expression and 30 brackets or blocks in each other. Past a bound it stops, with its line in the console, as for any other mistake. | The web has no bounds: a function that calls itself without end stops with the browser's RangeError, and one that doubles its calls or a text hangs the page. Here the same would end the app. None of the scene's own scripts comes near one. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
| Settings | The three snap fields are equally wide. | The web leaves each at the browser's own width for a field, so the unit makes one wider than the next. |
| The handles | An arrow stands at the end of each axis alone. | three.js draws a second one at its other end. This is the library's canvas, as in its stories. |
| The scene | It is drawn by the library's own renderer, so edges and shades differ by a hair. | gpui has no WebGL; `docs/parts/scene.md` says how it is drawn. |
| A phone | A finger does not turn the camera. | gpui tells of none on a desktop. |

## What a frame costs

On an Apple M4, in a release build, the window of 1280 x 800 at two pixels a point: 3.8 ms a frame while the scene plays
with its four scripts, the new picture of the scene in it, and 1.7 ms with the scene still. The scripts move the scene
through the app's state, so the whole window is laid out anew each frame. `cargo test -p scene-editor --release --test
frame_time` measures it again; showing the frame on a screen is not in it.
