# Notes: sokkel-ui's vault of linked notes

`examples/notes` is a port of sokkel-ui's `examples/notes/web`, one to one. It uses the public parts of sokkel-gpui and
the code that all examples share (`examples/shared`). Its notes, links, tags, mentions, outlines, search and graph give
the values of the web. The pictures in `examples/notes/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=notes          # the app in a window
make snap NAME=notes         # its pictures
cargo test -p notes          # the vault's rules, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-notes/settings.json` in the config folder of the person. The data is the preferences with the open tabs, the look and the rail. It is also the vault, after it changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | Nothing waits for the backend: no table shows its first load, and a change shows immediately. Only the status line says that the app saves the change. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A note has an address, `note/retry`, but a person can go to it only from inside the app. A person cannot open a link in a tab of a browser. | A window has no address bar. |
| A note | While a note is open, the app keeps its undo history and the position of the caret, also when the person changes tabs. | The web makes the editor again for each note, and the new editor has neither. Here, each open note has its own editor. |
| A note | If one other note links to a note, and a person renames that note, the app says "1 note linking to it now says". | The web says "1 notes". |
| A note | If a person types in several notes, the app saves them together, a moment after the last letter. | One timer is sufficient, and the app saves nothing later than the web does. |
| Graph | Around the open note are the notes that are a maximum of two links away. | The web also shows some notes that are further away. Which notes these are depends on the order in which it reads the notes. |
| Deleting a folder | There is one message, for the folder. | The web also shows one for each note in it. |
| Reset | The question is the same for every example, and the app does not load the page again. | A window has no page to load. |
