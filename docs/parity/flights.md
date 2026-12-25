# Flights: sokkel-ui's flight watch

`examples/flights` is sokkel-ui's `examples/flights/web`, ported one to one with the public parts of sokkel-gpui, its
maps, its timeline and its flight tracker, on the ground every example stands on (`examples/shared`). The aircraft are
the tracking crate's simulated ones. Every value the pages write of them, their trails, the hour played back and how
busy each two minutes of it was are the web's: the unit tests compare them with what the web's own code gives at the
same moments. The pictures in `examples/flights/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=flights      # the app in a window
make snap NAME=flights     # its pictures
```

## The live feed

The app asks nobody anything until a person chooses Live under Settings, Source, or in the palette. From then on it
reads the aircraft around the middle of the map from adsb.lol's public API, as the web's Electron shell does, at the
interval chosen, sooner where the map has moved far, and never twice within ten seconds. It sends a point, a radius and
the name `flight-watch`; nothing of the person. Where a read fails, the simulation stands in under a banner that says
why, and the next one is tried at the interval or by Retry. The choice is kept for the next start, as on the web.

No test and no picture reaches the network. The client is given to gpui by a window alone (`Demo::http_client`), and
the tests answer the reads themselves. The feed itself has not been tried from this app.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The settings, the look and the rail are kept in `sokkel-gpui-flights/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a flight has an address, `map/f2e2f5`, but it can only be gone to from inside. | A window has none. |
| Maps | The ground is the world the maps carry with them, in the theme's colors. Its coasts are drawn for a whole world and are rough this close. There is no choice of street maps or of satellite pictures. | The web's street maps are vector tiles, which the map here does not draw, and its satellite pictures come over the network. No example here needs the network for its ground. |
| Live | Offered always, with no word that it cannot be chosen. | The web can read it in its Electron shell only, as a page in a browser may not ask adsb.lol; a native app may. |
| Live | The point asked for is rounded to two decimals, about a kilometer; the web's to four. | The tracking crate's address says no more of where a person looks than a radius of many kilometers needs. |
| Live | The feed learns where the map is once it has rested for a second. | The web's map says when a movement ends; this one says that it moved. The least time between two reads is ten seconds either way. |
| Live | An answer that sends the reader on to another address is a failed read. | The app asks the one host it names. |
| Settings | The links under Source carry no mark that they lead outside. | A sentence with links wraps as one text here, and has no place for a drawing among its words. |
| Settings | A reset starts the app over on the page shown. | The web loads the page again, which comes to the same; a window has no page to load. |
