# Calendar: sokkel-ui's shared calendar

`examples/calendar` is sokkel-ui's `examples/calendar/web`, ported one to one with the public parts of sokkel-gpui and
the ground every example stands on (`examples/shared`). Its events, how they repeat, what a change of a series does, who
answers an invitation and how give the web's values, checked in the unit tests against its own functions. The pictures
in `examples/calendar/tests/snapshots` are taken at 2026-12-03 08:30 UTC, the web server's day.

```sh
make app NAME=calendar       # the app in a window
make snap NAME=calendar      # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | Today is the day it is, and the seed is placed around it: what falls on a Thursday on the web falls on that day here, the standup on Monday to Friday all the same. | The web's server always starts on Thursday 3 December 2026. |
| Everywhere | The events (once one has changed), the settings, the calendars' order, the look and the rail are kept in `sokkel-gpui-calendar/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: a change shows at once, and Create and Save have no spinner. | The web's waits are made up. |
| Everywhere | No address bar: a page has an address, `week/2026-12-03`, but it can only be gone to from inside. | A window has none. |
| Everywhere | A day is written as the app's language does: `Nov 30 - Dec 6, 2026`, `Thu, Dec 3`. | The web writes `30 Nov - 6 Dec 2026` in every language. |
| A new event | Its first guest's answer may be another than on the web. | A guest's answer comes from the event's id, and a new event's is `calendar-new-1` here, `event-1` there. |
| The day and the week | Room for the scrollbar is kept at the right of every row, and the bar goes a while after the last scroll. | The web keeps the room too; whether its bar stays is the browser's to say. The library's bars all come and go. |
| The day and the week | A word too long for a very narrow event goes on in the next line without a hyphen. | The web has the browser hyphenate; gpui knows no hyphenation. |
