# Tasks: sokkel-ui's lists of tasks

`examples/tasks` is sokkel-ui's `examples/tasks/web`, ported one to one with the public parts of sokkel-gpui and the
ground every example stands on (`examples/shared`). Its fourteen tasks, its lists, their order and their counts give
the web's values. The pictures in `examples/tasks/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=tasks          # the app in a window
make snap NAME=tasks         # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The tasks (once one has changed), the preferences, the look and the rail are kept in `sokkel-gpui-tasks/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no table shows its first load, and a change shows at once, the status line alone saying that it is being saved. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a list has an address, `larkspur`, but it can only be gone to from inside. | A window has none. |
| Lists | A due date is typed as `2026-11-21` in its editor. | The table's own editor for a day; see `docs/parts/data.md`. |
| Lists, on a phone | A task's facts stand under its grip and box, not under its title. | The table's stacked rows; the same page. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
