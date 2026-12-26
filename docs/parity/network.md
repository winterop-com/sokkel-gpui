# Network: sokkel-ui's network watch

`examples/network` is a port of sokkel-ui's `examples/network/web`, one to one. It uses the public parts of sokkel-gpui,
its charts, its maps, its timeline and its flow tracker, and the code that all examples share (`examples/shared`). It
watches the simulated machine of the tracking crate.

Every connection of every second that the app keeps is the same as on the web. The rates, the colors on the map and the
alerts are also the same. The tests compare them with the output of the web's own code from the same moment. The unit
tests contain the figures of three moments and the alerts of the first quarter of an hour. The pictures in
`examples/network/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=network      # the app in a window
make snap NAME=network     # its pictures
```

## Simulated traffic only

The app never reads the connections of the machine that it runs on. It runs no system tool and opens no socket. The web
can read them, but only in its Electron shell, through `lsof` or `netstat`. Its Tauri shell and the page in a browser
show only the simulated machine, and this app does the same. The hosts that a person's machine connects to are private,
and an example does not need them.

These items are for reading a machine, so they are not here:

- the Reading setting
- the pages without byte counts
- the wait for a first reading
- the message that the app could not read a machine

The Source setting is there, but it is disabled, as in the web's Tauri shell.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-network/settings.json` in the config folder of the person. The data is the preferences, what is known, which alerts the list shows, the look and the rail. It is also the alerts, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no page shows its first load, and a change shows immediately. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A page has an address, `traffic`, but a person can go to it only from inside the app. | A window has no address bar. |
| Places | There is only the built-in lookup, which gives a place to the documentation addresses of the simulated machine. There is no GeoLite2, and no MaxMind attribution in the settings. | The web reads a GeoLite2 file through its dev server or its Electron shell, if a person downloaded one. This app contains no such file and reads none. |
| Host panel | No line says how far away the real place can be. | Only GeoLite2 gives a radius. |
| Connections | The Protocol column is 96 wide, and that of the web is 80. | At 80, its head is cut to "Proto..." here. |
| Traffic | The app saves a chart as a picture in the place that the person selects in the system's dialog. | A window has no downloads. |
| Settings | The notes under Source and Locations are about this app. They are not about the shells and the servers that the web can run in. | Such notes would name things that are not here. |
| Settings | A reset starts the app again on the map, and starts the simulated machine again immediately. | The web loads the page again, with the same result. A window has no page to load. |
| Settings | Data has no Reset to defaults. | It has nothing to put back: its two preferences are for reading a machine. |
