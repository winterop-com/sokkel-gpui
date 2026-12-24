# Analytics: sokkel-ui's figures of a company

`examples/analytics` is sokkel-ui's `examples/analytics/web`, ported one to one with the public parts of sokkel-gpui,
its charts and its maps, on the ground every example stands on (`examples/shared`). Its two years of made-up history
(13,665 teams and what they were billed), the figures read from it and the live stream that adds to it give the web's
values, checked in the tests against the web's own code run from the same moment: the figures of every page, the CSV
file of a report, the progress of a goal, and the first events of the stream. The pictures in
`examples/analytics/tests/snapshots` are taken at 2026-11-18 09:00 UTC, before the stream has sent anything.

```sh
make app NAME=analytics      # the app in a window
make snap NAME=analytics     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The changes, the saved views, funnels, reports and goals (once one has changed), the preferences, the look and the rail are kept in `sokkel-gpui-analytics/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Only the first building of the history is waited for, and shown as loading; a change shows once the figures are read again, with no button saying Saving or Changing. | The web's waits are made up, to show the parts' busy states; the storybook has those. |
| Everywhere | The range, the comparison and the segment are the app's own and hold from page to page, and so does the chosen view of the invoices. | The web keeps them in the page's address; a window has none. |
| Everywhere | A row's action that does not apply says why. | The library's row menu asks for the reason of what it turns off. |
| Live stream | The words for a stream that waits say "window" where the web's say "page"; what was due while the window was out of sight is not made up for. | A window has no page. |
| Arranging a dashboard | In a narrow tile the grip, the sizes and the remove stand under the title where it has no room beside them. | The web squeezes the title to a few letters, though its head is meant to wrap. |
| Overview, map | The countries' outlines are the map, with no streets under them when it is brought near. | The web loads its streets from a server, and falls back to the outlines without one; an example needs no network here. |
| Overview, map | The legend leaves out every other sum where they are too long to stand beside each other, as in kroner. | The web's run into each other. |
| Overview, map | No button to choose between base maps. | There is one ground: the countries. |
| Customers | Three columns are 12 to 16 px wider. | A head keeps room for its sort arrow here even while unsorted, and would stand on two lines at the web's widths. |
| Goals | A goal's line stops at today. | The web's repeats today's figure at the next day, which has not come. |
| Charts and reports | A chart, or a report's CSV file, is saved where the app asks the system's dialog for the place, and the note says "CSV saved". | A window has no downloads. |
| An address that leads nowhere | The way back is called as in every app. | The words are the library's. |
| Settings | The question before the demo is reset is the same for every example, and the page is not loaded again. | One section serves every example; a window has no page to load. |
