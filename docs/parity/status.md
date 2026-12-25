# Status: sokkel-ui's live board

`examples/status` is sokkel-ui's `examples/status/web`, ported one to one with the public parts of sokkel-gpui and the
ground every example stands on (`examples/shared`). Its services, sites, incidents, deploys, windows, rotation and
ninety days of uptime give the web's values, checked in the unit tests; its readings are drawn at random there and here.
The pictures in `examples/status/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=status         # the app in a window
make snap NAME=status        # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The rows (once one has changed), the settings, the arrangement, the look and the rail are kept in `sokkel-gpui-status/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no table shows its first load, no button its spinner, and a change shows at once. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a page has an address, `services/worker/2026-11-01`, but it can only be gone to from inside. | A window has none. |
| Readings | They come from a seeded stream, so every start of the demo goes the same way, and the first two minutes are calm. | The web draws from `Math.random`, which its own pictures have to hold still. |
| Readings | A reading is taken on the window's tick, once a second, at the 1, 2 or 5 s chosen. | The shared ground has one clock for every app. |
| Charts | A chart is kept as a picture where the app asks the system's dialog for the place. | A window has no downloads. |
| Maps | The countries are the library's own (`Basemap::world`), with no streets and no choice of basemap. | The web fetches its tiles; an example here never goes to the network. |
| A service's dependencies | The graph's own engine lays them out: the same ranks, a few edges run otherwise. | The web lays out with elk. |
| Status page | Subscribe in its bar jumps to the form. | The web scrolls there smoothly; the scroller here has no such motion. |
| Status page | The page has no rail, in the same `Shell` as the board. | The web's stands under an `AppBar`. There is one here too, but the page's banner and its toasts are the shell's. |
| Reset | From the settings it asks in the web's words, from the account menu in those every example shares; the page is not loaded again. | A window has no page to load. |
