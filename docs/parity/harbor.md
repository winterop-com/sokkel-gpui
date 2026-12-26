# Harbor: sokkel-ui's harbor watch

`examples/harbor` is a port of sokkel-ui's `examples/harbor/web`, one to one. It uses the public parts of sokkel-gpui,
its maps, its timeline and its trackers, and the code that all examples share (`examples/shared`). The waters are the
simulated coast of the tracking crate. The app uses no receiver and no feed, and opens no socket.

What the app sees, logs and writes is the same as on the web. The unit tests compare it with the output of the web's own
code from the same moments, for two seeds and three moments. They compare:

- every track with its place, its motion, its zones and what it says about itself
- every line of the log
- the areas of the zones

The pictures in `examples/harbor/tests/snapshots` are taken when the evening of the feed itself starts, 2026-11-20 17:00
UTC.

```sh
make app NAME=harbor      # the app in a window
make snap NAME=harbor     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-harbor/settings.json` in the config folder of the person. The data is the moment of the clock, the settings, the tasks, the zones and the log's own lines. It is also the affiliations that a person set, the look and the rail. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows immediately, so no dialog says Saving. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A page has an address, `tasks`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | If a person sets the affiliation of a track twice at one moment, the track has the later affiliation. This occurs, for example, while the feed is paused. | On the web, the track has the first affiliation, and the second only writes a line in the log. The rows of the web come newest first, but its feed expects them oldest first. |
| Maps | The countries are the library's own (`Basemap::world`), with no streets. A person cannot select a different basemap. | The web gets its tiles from the network. An example here never uses the network. |
| Settings | If a seed is not a correct number, the field is marked, and the words `A whole number from 1 to 999,999.` are under it. | The web only makes the field red. A field here gives the reason why it is wrong, and a person who does not see colors also needs the reason. |
