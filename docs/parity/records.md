# Records: sokkel-ui's survey records

`examples/records` is a port of sokkel-ui's `examples/records/web`, one to one. It uses the public parts of sokkel-gpui
and sokkel-gpui-maps, and the code that all examples share (`examples/shared`).

These give the values of the web, and the unit tests check them:

- the forms, places, households and responses
- the test answers from a seed, and the ids of the receipts
- the checks of the server, and its API

The pictures in `examples/records/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=records        # the app in a window
make snap NAME=records       # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-records/settings.json` in the config folder of the person. The data is the preferences, the look and the rail. It is also the responses, the households and the order of the forms, after one of them changes. The app also keeps the requests that the playground sent, and whether the server is down. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | A page never waits for its first read. To file, send on, withdraw, remove and check, and to ask the API, the app waits, as on the web. | The data of the server is in the app's own memory. |
| Everywhere | There is no address bar. A page has an address, `people/household-1`, but a person can go to it only from inside the app. | A window has no address bar. |
| Reset | The question is the same for every example, and the app does not load the page again. | A window has no page to load. |
| Server | The storage reads "This app, through the demo backend". | That of the web says "This browser". |
| Playground | The place that a request reads by its id is `/places/bong`. The words for the sample that a request files say that it is from Alder Crossing. | The web's presets name a place that its own server does not know, and a place that is not the one they file for. |
| Playground | The time that an answer took is the simulated wait, 150 ms. | The app sends nothing over a network. |
