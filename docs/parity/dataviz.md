# Dataviz: sokkel-ui's visualizer of datasets, charts and boards

`examples/dataviz` is a port of sokkel-ui's `examples/dataviz/web`, one to one. It uses the public parts of sokkel-gpui,
its charts and its maps, and the code that all examples share (`examples/shared`).

These have exactly the values of the web:

- the four datasets, eleven charts and two boards
- the text that the app reads, and the types that it guesses
- the figures of every view, and the views that the app suggests
- the filters, and the links that the app makes

`examples/dataviz/tests/web.rs` compares them with the output of the web's own code under bun for the same input
(`tests/web/data.json`). The pictures in `examples/dataviz/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=dataviz      # the app in a window
make snap NAME=dataviz     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the preferences, the look and the rail in `sokkel-gpui-dataviz/settings.json` in the config folder of the person. It also keeps the datasets, charts and boards there, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows immediately. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Shared charts | A link is on `dataviz.tidevann.example.org` and has the same end as a link of the web, so the web opens it under its own address. To open a link here, a person pastes it into Open a shared link, in the palette. | A window has no address bar for a link. |
| Shared charts | The app refuses a link of more than 8 MB, or with data that unpacks to more than 16 MB. It also refuses a link with more columns or cells than an import takes. It tells the person why. | A link can come from any person, and a small link can unpack to gigabytes. The web reads all that the tab has room for. |
| Shared charts | The field of a link shows its first 1,000 letters. Copy link copies the full link. | The link of a large dataset has millions of letters, and a line of text is not made for that. |
| Importing | An import takes a maximum of 5 MB, as on the web, and a maximum of 200 columns and 2,000,000 cells. Pasted text has the same limits. | A file can come from any person, and a short file can make a table of any width. |
| Importing | If JSON has an error, the app describes it in its own words. | The web shows the words of the browser, and they are different in each browser. |
| Dates | If a day is after the end of its month, such as 2025-02-30, it goes into the next month where the app groups dates. | On the web, the browser decides this. The app agrees with bun, because the tests compare its data with bun's. |
| Downloads | The app saves a chart, the figures of a view and a dataset in the place that the person selects in the system's dialog. If it cannot write one, a toast says so. | A window has no downloads. |
| Changes not saved | The window asks before it closes or the app quits. | The web asks when a person leaves its page. |
| Boards | If a person adds or removes a chart outside Edit, the app saves this immediately. It does not have the web's list of changes in progress. | Nothing waits for the backend. |
| Boards, presented | While the app presents a board, its window is in full screen. After that, the window goes back to its size. If a person leaves the full screen with the system's own button, the board stays open in the window. | The browser closes the presentation together with its full screen. A window does not get the reason why it left the full screen. |
| Settings | The section of the demo has the name Demo data, not Data. Its question is the same for every example and does not count the imports. The app does not load the page again. | All examples share one section. A window has no page to load. |
