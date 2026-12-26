# Metrics: sokkel-ui's dashboards of time series, and their alerts

`examples/metrics` is a port of sokkel-ui's `examples/metrics/web`, one to one. It uses the public parts of sokkel-gpui
and its charts, and the code that all examples share (`examples/shared`). It has three dashboards, and the source that
they read: nine metrics, seven hosts and their logs. It also has the rules and the alerts that they fired.

All of these give the values of the web. We compared the data of every panel with the output of the web's own code at
the same moment. We did this over three ranges, with and without a variable set. The unit tests contain a part of those
figures. The pictures in `examples/metrics/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=metrics      # the app in a window
make snap NAME=metrics     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-metrics/settings.json` in the config folder of the person. The data is the preferences, the look and the rail. It is also the dashboards, the rules and the fired alerts, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows immediately. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. The address of a dashboard contains its range, refresh and variables, as on the web. A person can go to it only from inside the app. The link that Share makes is on `metrics.tidevann.example.org`. | A window has no address, so there is no address of a page to share. |
| Everywhere | The dashboards refresh by themselves only while the window is visible. | The browser does this for the web, because it slows down a hidden page. |
| Arranging | In a narrow stat tile, the grip, the sizes and the remove button are on a line under the title. | The web makes the title only a few letters wide beside them, although its head is meant to wrap. |
| Phone | If the title and the tools of a gauge do not both have room, the tools are under the title. | The web cuts the title to its first letter, because each tool there is as wide as a touch target. |
| Changes not saved | The window asks before it closes or the app quits. | The web asks when a person leaves its page. |
| Panels, inspecting | The app saves a chart and a CSV in the place that the person selects in the system's dialog. | A window has no downloads. |
| Settings | The first option for the time zone is This computer, not This browser. | There is no browser. |
| Settings | The section of the demo has the name Demo data, not Data. Its question is the same for every example, and the app does not load the page again. | All examples share one section. A window has no page to load. |
