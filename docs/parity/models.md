# Models: sokkel-ui's local model runner

`examples/models` is a port of sokkel-ui's `examples/models/web`, one to one. It uses the public parts of sokkel-gpui
and its charts, and the code that all examples share (`examples/shared`). All of it is simulated, as on the web. No
model runs, and the app downloads nothing. The simulated models use no disk and no network.

These have exactly the values of the web:

- the catalog, the seed and the pulls
- the answers, and how fast they come
- the loads and the memory of the runner
- the chat, the comparison and the search
- how the app writes sizes and times

The tests compare them with `examples/models/tests/web/data.json`. The web's own modules made that file for
`inputs.json`, with a constant clock and constant random numbers. The pictures in `examples/models/tests/snapshots` are
taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=models        # the app in a window
make snap NAME=models       # its pictures
```

## An answer as it streams

The messages of the conversation are rows of a `LazyColumn`. A new token thus draws only the visible rows, and the app
reads the text that is already there only once.

We measured the time from a new token to the drawn window, the median of twenty, in the unoptimized build that the tests
use. It is 34 ms in the conversation of the seed, and 29 ms in a conversation of 366 messages. If the app laid out the
full conversation, the second time would be many times the first.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the changes of the person, the look and the rail in `sokkel-gpui-models/settings.json` in the config folder of the person. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A page has an address, `library/reef-8b-q4_k_m`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | The app does not show the first load, and nothing can refuse a change. The simulated waits of the web's backend, 150 ms before it tells the app about a change, are not here. A load thus begins 150 ms sooner. | There is no backend between them. A change shows immediately in both. |
| Downloads | The app cuts a long name before its rounding, so the rounding stays visible. | The web cuts the two as one text, so the rounding is not visible. |
| Chat | If a person opens a "Thought", and its answer scrolls out of view and back, the "Thought" is closed again. | The app does not draw rows that are out of view, and such rows keep no state of their own. |
| Chat | The app shows an attached picture from its file, and keeps a pasted picture only until the app closes. | The web writes the picture itself into its storage. |
| Chat, a model's page | The app keeps a system prompt while a person types it, not when the field loses the focus. | Nothing else shows it, and nothing is lost if the window closes. |
| Chat | When the pointer is over the time of an answer, the day and time show in the app's own format, `Nov 18, 2026 09:00`. | The web asks the browser, which writes them the American way. |
| Settings | If a root is not the path of a folder, the reason is under its field. | In this library, a field with a mistake always gives the reason in words. |
| Settings | The section for the look and the question before a reset are the same in every example. | All examples share one section. |
