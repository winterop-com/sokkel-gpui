# Dashboard: sokkel-ui's live dashboards

`examples/dashboard` is sokkel-ui's `examples/dashboard/web`, ported one to one with the public parts of sokkel-gpui,
its charts and its maps, on the ground every example stands on (`examples/shared`). Its three dashboards, its fourteen
kinds of widget and the simulated source they read (the figures, runs, logs, sites and days of uptime) give the web's
values, checked in the unit tests against the web's own code run from the same moment. The pictures in
`examples/dashboard/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=dashboard      # the app in a window
make snap NAME=dashboard     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The dashboards and to-dos (once one has changed), the preferences, the look and the rail are kept in `sokkel-gpui-dashboard/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows at once. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a dashboard has an address, `d/operations`, but it can only be gone to from inside. | A window has none. |
| Everywhere | The source is not read while the window is out of sight; it goes on from there once the window is back. | The web leaves that to the browser, which slows a hidden page down. |
| Sites map | The countries' outlines are the map, with no streets under them when it is brought near. | The web loads its streets from a server; an example needs no network here. |
| Charts | A chart is kept as a picture where the app asks the system's dialog for the place. | A window has no downloads. |
| Settings | The demo's section is called Demo data, not Data; its question is the same for every example, and the page is not loaded again. | One section serves every example; a window has no page to load. |
