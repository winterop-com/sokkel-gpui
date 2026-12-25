# Harbor: sokkel-ui's harbor watch

`examples/harbor` is sokkel-ui's `examples/harbor/web`, ported one to one with the public parts of sokkel-gpui, its
maps, its timeline and its trackers, on the ground every example stands on (`examples/shared`). The waters are the
tracking crate's simulated coast: no receiver and no feed is listened to, and nothing here opens a socket. What is
seen, what is logged and what is written of it is the web's, checked against the web's own code run from the same
moments: every track with its place, its motion, its zones and what it says of itself, every line of the log and
the zones' areas stand in the unit tests, for two seeds and three moments. The pictures in
`examples/harbor/tests/snapshots` are taken as the feed's own evening starts, 2026-11-20 17:00 UTC.

```sh
make app NAME=harbor      # the app in a window
make snap NAME=harbor     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The clock's moment, the settings, the tasks, the zones, the log's own lines, the affiliations set by hand, the look and the rail are kept in `sokkel-gpui-harbor/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows at once, so no dialog says Saving. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a page has an address, `tasks`, but it can only be gone to from inside. | A window has none. |
| Everywhere | A track judged twice at one moment, as while the feed is paused, has the later affiliation. | On the web the first of the two holds and the second does nothing but write a line in the log: its rows come newest first, where its feed expects them oldest first. |
| Maps | The countries are the library's own (`Basemap::world`), with no streets and no choice of basemap. | The web fetches its tiles; an example here never goes to the network. |
| Maps | The map does not lean toward the horizon close in. | The library's maps are seen from straight above. |
| Settings | A seed that is none is marked with the words `A whole number from 1 to 999,999.` under it. | The web only turns the field red; a field here is wrong for a reason it says, which a reader without colors needs too. |
