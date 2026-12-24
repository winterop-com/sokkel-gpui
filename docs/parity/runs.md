# Runs: sokkel-ui's jobs console

`examples/runs` is sokkel-ui's `examples/runs/web`, ported one to one with the public parts of sokkel-gpui only. The
backend that stands in for a server, its two days of history, the schedules, the steps and the logs give the web's
values, checked in the unit tests. The pictures in `examples/runs/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make runs                    # the app in a window
make snap NAME=runs          # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | Views, jobs and runs are as the demo started at each start. The settings, the look, the overview's layout, the rail and the door's username and width are kept in `sokkel-gpui-runs/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps all of it in the browser's storage. A window has none, and a small file is enough for what is the person's own. |
| Everywhere | Nothing waits for the backend, so no table shows its first load and no button its spinner; signing in alone takes its 0.6 s. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a page has an address, `runs/run_toos50a9`, but it can only be gone to from inside. | A window has none. |
| Runs | The filter's states and people are words, where the web draws their chips. | `FilterField` takes labels only. |
| Overview | A chart is kept as a picture where the app asks the system's dialog for the place. | A window has no downloads. |
| Settings | No link to a section from outside. | See the address bar. |
