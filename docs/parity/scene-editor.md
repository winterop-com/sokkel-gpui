# Scene editor: sokkel-ui's 3D scene, moved by hand and played by scripts

`examples/scene-editor` is a port of sokkel-ui's `examples/scene-editor/web`, one to one. It uses the public parts of
sokkel-gpui, its `scene` and `dock` crates, and the code that all examples share (`examples/shared`).

The scene is the pier of the harbor. A person moves, turns and scales its objects with handles, and sees them in a list
and in an inspector. A chat paints them, and small Lua scripts play them. All of this is in one undo history.

The Lua is the web's own small interpreter, `lua.ts`, ported line by line. It uses no Lua runtime and no C.
`tests/web.rs` compares these with the output of the web's own modules for `tests/web/inputs.json`, under bun with a
constant clock:

- the seed, and the shapes of the prefabs
- the history, with its joined steps and its depth
- the player at every time scale, and scripts that fail
- the interpreter over 49 sources
- the answers of the assistant to 69 requests

The pictures in `examples/scene-editor/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=scene-editor       # the app in a window
make snap NAME=scene-editor      # its pictures
cargo test -p scene-editor       # the web's answers, and what is typed, pressed and dragged
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the scene, the scripts, the preferences, the panes and the look in `sokkel-gpui-scene-editor/settings.json` in the config folder of the person. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend, and the toast "Could not save the scene" cannot show, because nothing refuses a change here. | The waits and refusals of the web are simulated. |
| Closing | The app also keeps the changes of the last 600 ms. | The web saves 600 ms after the last change. If a person closes the page before that, the change is lost. A window can save its data when it closes. |
| Scripts | A script has limits. It can take a maximum of 20,000 steps each time it runs, and all the scripts of one frame together can take 200,000. Calls and values can nest 200 deep, and a text can have 10,000 bytes. The source of a script can have a maximum of 200 values in an expression, and 30 brackets or blocks inside each other. If a script goes past a limit, it stops, and its line is in the console, as for any other mistake. | The web has no limits. A function that calls itself without end stops with the browser's RangeError. A function that makes its calls or a text twice as long each time stops the page. Here, the same would stop the app. None of the scene's own scripts comes near a limit. |
| Reset | The question is the same for every example, and the app does not load the page again. | A window has no page to load. |
| Settings | The three snap fields have the same width. | On the web, each field has the browser's own width for a field, so the unit makes one field wider than the next. |
| The scene | The library's own renderer draws it, so edges and shades are very slightly different. | gpui has no WebGL. `docs/parts/scene.md` tells you how the renderer draws it. |
| A phone | A finger does not turn the camera. | On a desktop, gpui does not report a finger. |

## What a frame costs

We measured a release build on an Apple M4, with a window of 1280 x 800 at two pixels a point. While the scene plays
with its four scripts, a frame takes 3.8 ms, and this includes the new picture of the scene. While the scene does not
move, a frame takes 1.7 ms. The scripts move the scene through the state of the app, so the app lays out the full window
again for each frame.

`cargo test -p scene-editor --release --test frame_time` measures it again. These times do not include the time to show
the frame on a screen.
