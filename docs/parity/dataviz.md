# Dataviz: sokkel-ui's visualizer of datasets, charts and boards

`examples/dataviz` is sokkel-ui's `examples/dataviz/web`, ported one to one with the public parts of sokkel-gpui, its
charts and its maps, on the ground every example stands on (`examples/shared`). Its four datasets, eleven charts and two
boards, the text it reads, the types it guesses, the figures of every view, the views it suggests, the filters and the
links it makes are the web's to the value: `examples/dataviz/tests/web.rs` holds them against what the web's own code
gave under bun for the same input (`tests/web/data.json`). The pictures in `examples/dataviz/tests/snapshots` are taken
at 2026-11-18 09:00 UTC.

```sh
make app NAME=dataviz      # the app in a window
make snap NAME=dataviz     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The datasets, charts and boards (once one has changed), the preferences, the look and the rail are kept in `sokkel-gpui-dataviz/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows at once. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Shared charts | A link is on `dataviz.tidevann.example.org` and ends as the web's does, so the web opens it under its own address. Open a shared link, in the palette, takes one pasted. | A window has no address bar to put a link in. |
| Shared charts | A link of more than 8 MB, or whose data unpacks to more than 16 MB, is refused in words, as is one with more columns or cells than an import takes. | A link comes from anybody, and a small one can unpack to gigabytes. The web reads whatever fits in the tab. |
| Shared charts | A link's field shows its first 1,000 letters; Copy link copies the whole. | A large dataset's link is millions of letters, which no line of text is meant to lay out. |
| Importing | At most 5 MB, as the web, and at most 200 columns and 2,000,000 cells. The pasted text has the same limits. | A file is anybody's; a short one can make a table of any width. |
| Importing | What is wrong with JSON is said in this app's words for it. | The web passes the browser's own on, which differ from one to the next. |
| Dates | A day past its month's end, such as 2025-02-30, runs over into the next month where dates are grouped. | The web leaves it to the browser; bun, which the data is held against, reads it so. |
| Downloads | A chart, a view's figures and a dataset are kept where the person says, in the system's dialog; one that cannot be written is said in a toast. | A window has no downloads. |
| Changes not saved | The window asks before it closes or the app quits. | The web asks as its page is left. |
| Boards | A chart taken off or added outside Edit is kept at once, without the web's list of changes on their way. | Nothing waits for the backend. |
| Boards, presented | The app's window takes the whole screen while a board is presented, and gives it back. Leaving the full screen by the system's own button leaves the board open in the window. | The browser closes the presentation with its full screen; a window is not told why it left it. |
| Settings | The demo's section is called Demo data, not Data; its question is the same for every example, it does not count what was imported, and the page is not loaded again. | One section serves every example; a window has no page to load. |
