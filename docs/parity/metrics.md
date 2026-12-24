# Metrics: sokkel-ui's dashboards of time series, and their alerts

`examples/metrics` is sokkel-ui's `examples/metrics/web`, ported one to one with the public parts of sokkel-gpui and its
charts, on the ground every example stands on (`examples/shared`). Its three dashboards, the source they read (nine
metrics, seven hosts and their logs), the rules and what they fired give the web's values: every panel's data was
compared with the web's own code run at the same moment, over three ranges and with and without a variable set, and the
unit tests hold a part of those figures. The pictures in `examples/metrics/tests/snapshots` are taken at 2026-11-18
09:00 UTC.

```sh
make app NAME=metrics      # the app in a window
make snap NAME=metrics     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The dashboards, the rules and what fired (once one has changed), the preferences, the look and the rail are kept in `sokkel-gpui-metrics/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows at once. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a dashboard's address holds its range, refresh and variables as the web's does, but it can only be gone to from inside. The link that Share makes is on `metrics.tidevann.example.org`. | A window has no address, so the web's own page has none to give. |
| Everywhere | The dashboards refresh by themselves only while the window can be seen. | The web leaves that to the browser, which slows a hidden page down. |
| Arranging | In a narrow stat tile the grip, the sizes and the remove stand on a line under the title. | The web squeezes the title to a few letters beside them, though its head is meant to wrap. |
| Phone | A gauge's tools stand under its title when both do not fit. | The web cuts the title to its first letter, the tools being a finger wide there. |
| Changes not saved | The window asks before it closes or the app quits. | The web asks as its page is left. |
| Panels, inspecting | A chart and a CSV are kept where the person says, in the system's dialog. | A window has no downloads. |
| Settings | The time zone's first choice is This computer, not This browser. | There is no browser. |
| Settings | The demo's section is called Demo data, not Data; its question is the same for every example, and the page is not loaded again. | One section serves every example; a window has no page to load. |
