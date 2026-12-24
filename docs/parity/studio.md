# Studio: sokkel-ui's workspace of pipelines, schemas and queries

`examples/studio` is sokkel-ui's `examples/studio/web`, ported one to one with the public parts of sokkel-gpui and the
ground every example stands on (`examples/shared`). Its pipelines are read, checked, edited and run as the web does it,
its queries give the web's rows and its runs the web's steps, times and logs: `tests/web.rs` holds the answers of both
side by side. The pictures in `examples/studio/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=studio         # the app in a window
make snap NAME=studio        # its pictures
cargo test -p studio         # the web's answers, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The files and runs (once they have changed), the values tried, where boxes were moved to, the open tabs, the look and the rail are kept in `sokkel-gpui-studio/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no page shows its first load, no button its spinner, and a change shows at once, the status line alone saying that it is being saved. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a file and a run have addresses, `file/harbor-nightly-export`, but they can only be gone to from inside. | A window has none. |
| Changes not saved | The window asks before it closes or the app quits. | The web asks as its page is left. |
| Editors | A place gone to, such as a problem's, is selected and scrolled just into sight. | The web puts its line in the middle. gpui-base's editor, told where to stand, no longer scrolls sideways to a place far along a line, which matters more. |
| A pipeline | A step chosen on the graph is shown in the text beside it with the focus left on the graph, so Delete removes the step and the arrow keys move on from it. | The web puts the focus in the editor, where Delete takes away text. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
