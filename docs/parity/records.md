# Records: sokkel-ui's survey records

`examples/records` is sokkel-ui's `examples/records/web`, ported one to one with the public parts of sokkel-gpui and
sokkel-gpui-maps and the ground every example stands on (`examples/shared`). Its forms, places, households and
responses, the test answers a seed gives, the receipts' ids, the server's checks and its API give the web's values,
checked in the unit tests. The pictures in `examples/records/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=records        # the app in a window
make snap NAME=records       # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The responses, the households and the forms' order (once one has changed), the preferences, the look and the rail are kept in `sokkel-gpui-records/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | A page never waits for its first read; filing, sending on, withdrawing, removing, checking and asking the API do wait, as on the web. | What the server holds is in the app's own memory. |
| Everywhere | No address bar: a page has an address, `people/household-1`, but it can only be gone to from inside. | A window has none. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
| Server | The storage reads "This app, through the demo backend". | The web's says "This browser". |
| Playground | The place read by its id is `/places/bong`, and the sample filed is said to be from Alder Crossing. | The web's presets name a place its own server does not know, and another than the one they file for. |
| Playground | How long an answer took is the made-up wait, 150 ms. | Nothing is sent over a network. |
