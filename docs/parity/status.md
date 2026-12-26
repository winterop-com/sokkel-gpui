# Status: sokkel-ui's live board

`examples/status` is a port of sokkel-ui's `examples/status/web`, one to one. It uses the public parts of sokkel-gpui
and the code that all examples share (`examples/shared`). Its services, sites, incidents, deploys, windows, rotation and
ninety days of uptime give the values of the web, and the unit tests check them. Its readings are random on the web and
here. The pictures in `examples/status/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=status         # the app in a window
make snap NAME=status        # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-status/settings.json` in the config folder of the person. The data is the settings, the arrangement, the look and the rail. It is also the rows, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no table shows its first load, no button shows its spinner, and a change shows immediately. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A page has an address, `services/worker/2026-11-01`, but a person can go to it only from inside the app. | A window has no address bar. |
| Readings | They come from a stream with a seed, so the demo is the same after every start, and the first two minutes are calm. | The web uses `Math.random`, and its own pictures must keep that constant. |
| Readings | The app takes a reading on the window's tick, which comes once a second, at the selected interval of 1, 2 or 5 s. | The shared code has one clock for every app. |
| Charts | The app saves a chart as a picture in the place that the person selects in the system's dialog. | A window has no downloads. |
| Maps | The countries are the library's own (`Basemap::world`), with no streets. A person cannot select a different basemap. | The web gets its tiles from the network. An example here never uses the network. |
| A service's dependencies | The graph's own engine lays them out. The ranks are the same, but a few edges have a different path. | The web uses elk for the layout. |
| Status page | Subscribe in its bar goes to the form immediately. | The web scrolls there smoothly. The scroll area here has no such motion. |
| Status page | The page has no rail, and is in the same `Shell` as the board. | The page of the web is under an `AppBar`. There is one here too, but the banner and the toasts of the page are from the shell. |
| Reset | From the settings, the question has the words of the web. From the account menu, it has the words that every example shares. The app does not load the page again. | A window has no page to load. |
