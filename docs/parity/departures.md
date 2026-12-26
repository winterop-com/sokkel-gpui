# Departures: sokkel-ui's boards of a station

`examples/departures` is a port of sokkel-ui's `examples/departures/web`, one to one. It uses the public parts of
sokkel-gpui and the code that all examples share (`examples/shared`). It shows the next departures of a station, its
board on a wall, the traffic notices, the lines and the settings.

Its timetable, notices and trouble are those of the web. A unit test takes the board of every station at six moments, in
UTC and in Oslo. It compares them with the output of the web's own `sim/network.ts` under bun. The pictures in
`examples/departures/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=departures     # the app in a window
make snap NAME=departures    # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the settings, the look and the rail in `sokkel-gpui-departures/settings.json` in the config folder of the person. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A page has an address, `stations/juniper/wall`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | Times are in the time zone of the machine, as on the web, and in UTC in the pictures. | The pictures are then the same everywhere. |
| Clock | It moves once a second, with the window's tick from the shared code. | The shared code has one clock for every app. |
| Rail | It folds, with the button in its head. | The rail of every example does this here. |
| Wall | The head makes space for the window buttons and moves the window, until the window is in full screen. | The buttons of a native window are on top of its page. The wall of the web is a page in a browser. |
| Wall | PageUp, PageDown, Home and End scroll the wall immediately after it opens. | On the web, these keys operate after the focus goes into the frame. |
| Reset | Reset demo data puts back the settings and the search of the notices, and the same page stays. The app loads nothing again. | A window has no page to load. |

The app draws the wall at the scale of the page, as the web does: its board has its own large size. The storybook has a
`Kiosk` with the size of its room.
