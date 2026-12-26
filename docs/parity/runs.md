# Runs: sokkel-ui's jobs console

`examples/runs` is a port of sokkel-ui's `examples/runs/web`, one to one. It uses only the public parts of sokkel-gpui.
A simulated backend is in the place of a server. The backend, its two days of history, the schedules, the steps and the
logs give the values of the web. The unit tests check them. The pictures in `examples/runs/tests/snapshots` are taken at
2026-11-18 09:00 UTC.

```sh
make runs                    # the app in a window
make snap NAME=runs          # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | At each start, the views, jobs and runs are as at the start of the demo. The app keeps its data in `sokkel-gpui-runs/settings.json` in the config folder of the person. The data is the settings, the look, the layout of the overview and the rail. It is also the username of the sign-in page and the width of its brand panel. The pictures and the tests never read or write this file. | The web keeps all of it in the storage of the browser. A window has no such storage, and a small file is sufficient for the person's own data. |
| Everywhere | Nothing waits for the backend, so no table shows its first load and no button shows its spinner. Only the sign-in takes its 0.6 s. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A page has an address, `runs/run_toos50a9`, but a person can go to it only from inside the app. | A window has no address bar. |
| Runs | The filter shows its states and people as words. The web draws their chips. | `FilterField` takes labels only. |
| Overview | The app saves a chart as a picture in the place that the person selects in the system's dialog. | A window has no downloads. |
| Settings | There is no link to a section from outside the app. | The reason is the same as for the address bar. |
