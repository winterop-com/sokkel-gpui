# Flights: sokkel-ui's flight watch

`examples/flights` is a port of sokkel-ui's `examples/flights/web`, one to one. It uses the public parts of sokkel-gpui,
its maps, its timeline and its flight tracker, and the code that all examples share (`examples/shared`). The aircraft
are the simulated aircraft of the tracking crate.

These are the same as on the web: every value that the pages write about the aircraft, their trails, and the hour of the
playback. How busy each two minutes of that hour was is also the same. The unit tests compare them with the output of
the web's own code at the same moments. The pictures in `examples/flights/tests/snapshots` are taken at 2026-11-18 09:00
UTC.

```sh
make app NAME=flights      # the app in a window
make snap NAME=flights     # its pictures
```

## The live feed

The app sends no request until a person selects Live under Settings, Source, or in the palette. After that, it reads the
aircraft around the middle of the map from adsb.lol's public API, as the web's Electron shell does. It reads at the
selected interval, and sooner if the map moves far, but never twice in ten seconds. It sends a point, a radius and the
name `flight-watch`, and nothing about the person.

If a read fails, the app shows the simulation under a banner that gives the reason. It tries again after the interval,
or when a person presses Retry. The app keeps the selection for the next start, as on the web.

No test and no picture uses the network. Only a window gives the client to gpui (`Demo::http_client`), and the tests
answer the reads themselves. We have not tried the feed itself from this app.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the settings, the look and the rail in `sokkel-gpui-flights/settings.json` in the config folder of the person. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A flight has an address, `map/f2e2f5`, but a person can go to it only from inside the app. | A window has no address bar. |
| Maps | The ground is the world that is in the maps crate, in the colors of the theme. A person cannot select street maps or satellite pictures. | The web's street maps and satellite pictures come over the network. No example here needs the network for its ground. The library can draw street maps (`Basemap::streets`), but this app does not use them. |
| Live | A person can always select Live, and no text says that it is not available. | The web can read the feed only in its Electron shell, because a page in a browser is not permitted to ask adsb.lol. A native app is permitted to ask it. |
| Live | The app rounds the point in the request to two decimals, about a kilometer. The web rounds it to four. | The radius is many kilometers. The address from the tracking crate thus gives the place that a person looks at only as accurately as necessary. |
| Live | The feed gets the position of the map after the map does not move for a second. | The map of the web tells the app when a movement ends. This map tells the app that it moved. In both, the minimum time between two reads is ten seconds. |
| Live | If an answer sends the reader to another address, the read fails. | The app asks only the one host that it names. |
| Settings | A reset starts the app again on the same page. | The web loads the page again, with the same result. A window has no page to load. |
