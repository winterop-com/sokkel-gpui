# Analytics: sokkel-ui's figures of a company

`examples/analytics` is a port of sokkel-ui's `examples/analytics/web`, one to one. It uses the public parts of
sokkel-gpui, its charts and its maps, and the code that all examples share (`examples/shared`). It has two years of
simulated history: 13,665 teams and their bills.

The history, the figures from it and the live stream that adds to it give the values of the web. The tests compare them
with the output of the web's own code from the same moment. They compare the figures of every page, the CSV file of a
report, the progress of a goal, and the first events of the stream. The pictures in `examples/analytics/tests/snapshots`
are taken at 2026-11-18 09:00 UTC, before the stream sends anything.

```sh
make app NAME=analytics      # the app in a window
make snap NAME=analytics     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-analytics/settings.json` in the config folder of the person. The data is the changes, the preferences, the look and the rail. It is also the arrangements of the dashboards, and the saved views, funnels, reports and goals, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | The app waits only for the first build of the history, and shows that it is loading. A change shows after the app reads the figures again, and no button says Saving or Changing. | The waits of the web are simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | The app itself keeps the range, the comparison and the segment, and they stay the same from page to page. The selected view of the invoices also stays the same. | The web keeps them in the address of the page. A window has no address. |
| Everywhere | If an action of a row does not apply, it says why. | The row menu of the library asks for the reason of each action that it disables. |
| Live stream | The words for a stream that waits say "window", and the words of the web say "page". While the window is out of sight, the stream sends nothing, and it does not send the missed events later. | A window has no page. |
| Arranging a dashboard | In a narrow tile, the grip, the sizes and the remove button are under the title if there is no room beside it. | The web makes the title only a few letters wide, although its head is meant to wrap. |
| Overview, map | The map is the outlines of the countries. It shows no streets under them when a person zooms in. | The web loads its streets from a server, and uses the outlines if there is no server. An example needs no network here. |
| Overview, map | If the sums in the legend are too long to be beside each other, as in kroner, the legend shows only every second sum, or fewer. | On the web, the sums overlap. |
| Overview, map | There is no button to select a base map. | There is only one base map: the countries. |
| Goals | The line of a goal stops at today. | The line of the web repeats the figure of today at the next day, which is in the future. |
| Charts and reports | The app saves a chart, or the CSV file of a report, in the place that the person selects in the system's dialog. The note says "CSV saved". | A window has no downloads. |
| An address that leads nowhere | The way back has the same name as in every app. | The words are from the library. |
| Settings | The question before a reset of the demo is the same for every example, and the app does not load the page again. | All examples share one section. A window has no page to load. |
