# Tasks: sokkel-ui's lists of tasks

`examples/tasks` is a port of sokkel-ui's `examples/tasks/web`, one to one. It uses the public parts of sokkel-gpui and
the code that all examples share (`examples/shared`). Its fourteen tasks, its lists, their order and their counts give
the values of the web. The pictures in `examples/tasks/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=tasks          # the app in a window
make snap NAME=tasks         # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the preferences, the look and the rail in `sokkel-gpui-tasks/settings.json` in the config folder of the person. It also keeps the tasks there, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no table shows its first load, and a change shows immediately. Only the status line says that the app saves the change. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A list has an address, `larkspur`, but a person can go to it only from inside the app. | A window has no address bar. |
| Reset | The question is the same for every example, and the app does not load the page again. | A window has no page to load. |
