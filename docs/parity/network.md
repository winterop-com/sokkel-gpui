# Network: sokkel-ui's network watch

`examples/network` is sokkel-ui's `examples/network/web`, ported one to one with the public parts of sokkel-gpui, its
charts, its maps, its timeline and its flow tracker, on the ground every example stands on (`examples/shared`). The
machine it watches is the tracking crate's simulated one. Every connection of every second it keeps, the rates, the
colors on the map and the alerts raised are the web's, checked against the web's own code run from the same moment:
the figures of three moments and the alerts of the first quarter of an hour stand in the unit tests. The pictures in
`examples/network/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=network      # the app in a window
make snap NAME=network     # its pictures
```

## Simulated traffic only

The app never reads the connections of the machine it runs on: it runs no system tool and opens no socket. The web can,
in its Electron shell alone, through `lsof` or `netstat`; its Tauri shell and the page in a browser show the simulated
machine only, and this app does as they do. Which hosts a person's machine talks to is theirs, and an example has no
need of it. What follows from reading a machine is left out with it: the Reading setting, the pages without byte
counts, the wait for a first reading and the word that a machine could not be read. The Source setting stands, turned
off, as in the web's Tauri shell.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The preferences, the alerts (once one has changed), what is known, which alerts are listed, the look and the rail are kept in `sokkel-gpui-network/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows at once. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a page has an address, `traffic`, but it can only be gone to from inside. | A window has none. |
| Places | Only the built-in lookup, which places the simulated machine's documentation addresses. No GeoLite2, and no MaxMind attribution in the settings. | The web reads a GeoLite2 file through its dev server or its Electron shell, where someone has downloaded one; this app carries and reads none. |
| Host panel | No line for how far off a place may be. | Only GeoLite2 gives a radius. |
| Connections | The Protocol column is 96 wide, the web's 80. | At 80 its head is cut to "Proto..." here. |
| Traffic | A chart is kept as a picture where the app asks the system's dialog for the place. | A window has no downloads. |
| Settings | The notes under Source and Locations speak of this app, not of the shells and the servers the web may run in. | They would name what is not here. |
| Settings | A reset starts the app over on the map and restarts the simulated machine at once. | The web loads the page again, which comes to the same; a window has no page to load. |
| Settings | Data has no Reset to defaults. | It has nothing to put back: its two preferences belong to reading a machine. |
