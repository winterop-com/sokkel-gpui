# Chat: sokkel-ui's team chat

`examples/chat` is sokkel-ui's `examples/chat/web`, ported one to one with the public parts of sokkel-gpui and the
ground every example stands on (`examples/shared`). Its people, conversations and messages, what the teammates say and
how often are the web's; they are simulated in the app, which asks no network and has no keys. The pictures in
`examples/chat/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=chat          # the app in a window
make snap NAME=chat         # its pictures
cargo test -p chat          # what counts as unread, the teammates' rules, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The talk (once it has changed), the settings, the conversation opened last, the emoji used last, the look and the rail are kept in `sokkel-gpui-chat/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing shows a first load, and a change shows at once. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a conversation has an address, `c/harbor/pins`, but it can only be gone to from inside. | A window has none. |
| Teammates | What they do is looked at once a second, so an answer may come up to a second later than on the web. | One clock drives the app; nothing else needs a finer one. |
| A message | A picture is kept by where it lies on the disk and shown whatever its size; one that was pasted is a card after the next start. | The web packs pictures up to 600 KB into the browser's storage, and shares a larger one as a card. |
| A message | "Copied the text" always comes. | A browser can refuse the clipboard. |
| The composer | A file that cannot be attached says so in a toast; no message fails to be sent. | The file dialog can fail here; nothing is read when a message is sent. |
| Search | The page's address follows what is typed, and Back does not step through it. | A window has no history. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
