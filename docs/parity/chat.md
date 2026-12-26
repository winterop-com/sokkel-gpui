# Chat: sokkel-ui's team chat

`examples/chat` is a port of sokkel-ui's `examples/chat/web`, one to one. It uses the public parts of sokkel-gpui and
the code that all examples share (`examples/shared`). Its people, conversations and messages are the same as on the web.
What the teammates say, and how often, is also the same.

The app simulates the teammates. It uses no network and has no keys. The pictures in `examples/chat/tests/snapshots` are
taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=chat          # the app in a window
make snap NAME=chat         # its pictures
cargo test -p chat          # what counts as unread, the teammates' rules, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-chat/settings.json` in the config folder of the person. The data is the settings, the last open conversation, the last used emoji, the look and the rail. It is also the conversations and messages, after they change. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing shows a first load, and a change shows immediately. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A conversation has an address, `c/harbor/pins`, but a person can go to it only from inside the app. | A window has no address bar. |
| Teammates | The app looks at what they do once a second, so an answer can come up to a second later than on the web. | One clock operates the app, and nothing else needs a finer clock. |
| A message | The app keeps the path of a picture on the disk, and shows the picture at any size. A pasted picture is a card after the next start. | The web puts pictures up to 600 KB in the storage of the browser, and shares a larger picture as a card. |
| A message | "Copied the text" always shows. | A browser can refuse the clipboard. |
| The composer | If the app cannot attach a file, a toast says so. The app never fails to send a message. | The file dialog can fail here. The app reads nothing when it sends a message. |
| Search | The address of the page follows the typed text, and Back does not go through each step of it. | A window has no history. |
| Reset | The question is the same in every example, and the app does not load the page again. | A window has no page to load. |
