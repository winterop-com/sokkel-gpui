# Models: sokkel-ui's local model runner

`examples/models` is sokkel-ui's `examples/models/web`, ported one to one with the public parts of sokkel-gpui and its
charts, on the ground every example stands on (`examples/shared`). Everything in it is made up, as on the web: no model
runs, nothing is downloaded, no disk is touched and the network is never asked. The catalog, the seed, the answers and
how fast they come, the pulls, the runner's loads and memory, the chat, the comparison, the search and how sizes and
times are written are the web's to the value: the tests hold them against `examples/models/tests/web/data.json`, which
the web's own modules gave for `inputs.json` with the clock and the chance held. The pictures in
`examples/models/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=models        # the app in a window
make snap NAME=models       # its pictures
```

## An answer as it streams

The conversation's messages are rows of a `LazyColumn`, so a token draws the rows in view and not the conversation, and
the text already written is read once. The time from a new token to the window drawn, the middle of twenty, in the
unoptimized build the tests run: 34 ms in the seed's conversation, 29 ms in one of 366 messages. Laying out the whole
conversation would have made the second many times the first.

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | What the person changes, the look and the rail are kept in `sokkel-gpui-models/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a page has an address, `library/reef-8b-q4_k_m`, but it can only be gone to from inside. | A window has none. |
| Everywhere | The first load is not shown, and a change cannot be refused. The made-up waits of the web's backend, 150 ms before a change is told, are left out, so a load begins 150 ms sooner. | There is no backend between; a change shows at once in both. |
| Downloads | A long name is cut before its rounding, which stays in sight. | The web cuts the two as one text, so the rounding is what goes. |
| Chat, Compare | Python in an answer is not colored; shell, JSON, SQL, jq and YAML are. | The library reads no Python yet; the web's highlighter does. |
| Chat | An opened "Thought" is shut again once its answer has been scrolled out of view and back. | Rows out of view are not drawn, and keep nothing of their own. |
| Chat | A picture attached is shown from its file, and a pasted one is kept only until the app is closed. | The web writes the picture itself into its storage. |
| Chat, a model's page | A system prompt is kept as it is typed, not once its field is left. | Nothing else shows it, and closing the window loses nothing. |
| Chat | The time of an answer says its day and time on hover in the app's own words, `Nov 18, 2026 09:00`. | The web asks the browser, which writes them the American way. |
| Settings | A root that is no folder's path says why under its field. | A field with a mistake says it in words everywhere in this library. |
| Settings | The section on the look and the question before a reset are the ones every example has. | One section serves every example. |
