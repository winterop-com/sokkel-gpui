# Dashboard: sokkel-ui's live dashboards

`examples/dashboard` is a port of sokkel-ui's `examples/dashboard/web`, one to one. It uses the public parts of
sokkel-gpui, its charts and its maps, and the code that all examples share (`examples/shared`). It has three dashboards
and fourteen kinds of widget. They read a simulated source: the figures, runs, logs, sites and days of uptime.

All of these give the values of the web. The unit tests compare them with the output of the web's own code from the same
moment. The pictures in `examples/dashboard/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=dashboard      # the app in a window
make snap NAME=dashboard     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the preferences, the look and the rail in `sokkel-gpui-dashboard/settings.json` in the config folder of the person. It also keeps the dashboards and to-dos there, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows immediately. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A dashboard has an address, `d/operations`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | The app does not read the source while the window is out of sight. It continues from the same point when the window is visible again. | The browser does this for the web, because it slows down a hidden page. |
| Sites map | The map is the outlines of the countries. It shows no streets under them when a person zooms in. | The web loads its streets from a server. An example needs no network here. |
| Charts | The app saves a chart as a picture in the place that the person selects in the system's dialog. | A window has no downloads. |
| Settings | The section of the demo has the name Demo data, not Data. Its question is the same for every example, and the app does not load the page again. | All examples share one section. A window has no page to load. |
