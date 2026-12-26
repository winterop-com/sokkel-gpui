# Calendar: sokkel-ui's shared calendar

`examples/calendar` is a port of sokkel-ui's `examples/calendar/web`, one to one. It uses the public parts of
sokkel-gpui and the code that all examples share (`examples/shared`).

The events and how they repeat give the values of the web. The effect of a change to a series, and who answers an
invitation and how, also give them. The unit tests compare them with the web's own functions. The pictures in
`examples/calendar/tests/snapshots` are taken at 2026-12-03 08:30 UTC, the day of the web's server.

```sh
make app NAME=calendar       # the app in a window
make snap NAME=calendar      # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | Today is the real date, and the app puts the seed around it. An event that is on a Thursday on the web is on the weekday of today here. The standup is on Monday to Friday in both. | The web's server always starts on Thursday 3 December 2026. |
| Everywhere | The app keeps the settings, the order of the calendars, the look and the rail in `sokkel-gpui-calendar/settings.json` in the config folder of the person. It also keeps the events there, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend. A change shows immediately, and Create and Save have no spinner. | The waits of the web are simulated. |
| Everywhere | There is no address bar. A page has an address, `week/2026-12-03`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | The app writes a day as its language does: `Nov 30 - Dec 6, 2026`, `Thu, Dec 3`. | The web writes `30 Nov - 6 Dec 2026` in every language. |
| A new event | The answer of its first guest can be different from the answer on the web. | The answer of a guest comes from the id of the event. The id of a new event is `calendar-new-1` here and `event-1` on the web. |
| The day and the week | Each row has room for the scrollbar at the right. The scrollbar goes away a short time after the last scroll. | The web also keeps the room, but the browser decides if its scrollbar stays. All scrollbars of the library show and go away. |
| The day and the week | If a word is too long for a very narrow event, it continues on the next line without a hyphen. | On the web, the browser adds the hyphen. gpui has no hyphenation. |
