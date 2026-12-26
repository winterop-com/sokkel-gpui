# Studio: sokkel-ui's workspace of pipelines, schemas and queries

`examples/studio` is a port of sokkel-ui's `examples/studio/web`, one to one. It uses the public parts of sokkel-gpui
and the code that all examples share (`examples/shared`). The app reads, checks, edits and runs its pipelines as the web
does. Its queries give the rows of the web, and its runs give the steps, times and logs of the web. `tests/web.rs`
compares the answers of the two. The pictures in `examples/studio/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=studio         # the app in a window
make snap NAME=studio        # its pictures
cargo test -p studio         # the web's answers, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-studio/settings.json` in the config folder of the person. The data is the values that a person tried, the new positions of moved boxes, the open tabs, the look and the rail. It is also the files and runs, after they change. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no page shows its first load, no button shows its spinner, and a change shows immediately. Only the status line says that the app saves the change. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A file and a run have addresses, `file/harbor-nightly-export`, but a person can go to them only from inside the app. | A window has no address bar. |
| Changes not saved | The window asks before it closes or the app quits. | The web asks when a person leaves its page. |
| A pipeline | If a person selects a step on the graph, the text beside it shows the step, and the focus stays on the graph. Delete then removes the step, and the arrow keys move from it to other steps. | The web moves the focus to the editor, where Delete removes text. |
| Reset | The question is the same for every example, and the app does not load the page again. | A window has no page to load. |
