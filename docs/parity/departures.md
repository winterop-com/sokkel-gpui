# Departures: sokkel-ui's boards of a station

`examples/departures` is sokkel-ui's `examples/departures/web`, ported one to one with the public parts of sokkel-gpui
and the ground every example stands on (`examples/shared`): a station's next departures, its board on a wall, the
traffic notices, the lines and the settings. Its timetable, notices and trouble are the web's: a unit test holds every
station's board at six moments, in UTC and in Oslo, against what the web's own `sim/network.ts` gives under bun. The
pictures in `examples/departures/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=departures     # the app in a window
make snap NAME=departures    # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The settings, the look and the rail are kept in `sokkel-gpui-departures/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a page has an address, `stations/juniper/wall`, but it can only be gone to from inside. | A window has none. |
| Everywhere | Times are those of the zone the machine is set to, as on the web, and of UTC in the pictures. | Pictures are the same everywhere. |
| Clock | It moves on the window's tick, once a second, the shared ground's. | The ground has one clock for every app. |
| Rail | It folds, by the button in its head. | Every example's rail does here. |
| Wall | The head makes room for the window's own buttons and moves the window, until it is in full screen. | A native window has them over its page; the web's wall is a browser's page. |
| Wall | PageUp, PageDown, Home and End scroll it as soon as it is opened. | The web hears them once the focus is inside the frame. |
| Reset | Reset demo data puts the settings and the notices' search back and keeps the page shown; nothing is loaded again. | A window has no page to load. |

The wall is drawn at the page's scale, as the web's is: its board has its own large size. `Kiosk` sized to its room is in
the storybook.
