# Notes: sokkel-ui's vault of linked notes

`examples/notes` is sokkel-ui's `examples/notes/web`, ported one to one with the public parts of sokkel-gpui and the
ground every example stands on (`examples/shared`). Its notes, links, tags, mentions, outlines, search and graph give the
web's values. The pictures in `examples/notes/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=notes          # the app in a window
make snap NAME=notes         # its pictures
cargo test -p notes          # the vault's rules, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The vault (once it has changed), the preferences with the open tabs, the look and the rail are kept in `sokkel-gpui-notes/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | Nothing waits for the backend: no table shows its first load, and a change shows at once, the status line alone saying that it is being saved. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a note has an address, `note/retry`, but it can only be gone to from inside, and a link cannot be opened in a browser's tab. | A window has none. |
| A note | What can be undone and where the caret stood are kept while the note is open, from one tab to another. | The web makes the editor anew for each note, which forgets both. Here each open note has its editor. |
| A note | Renaming a note one other links to says "1 note linking to it now says". | The web says "1 notes". |
| A note | What is typed in several notes is saved together, a moment after the last letter. | One timer is enough, and nothing is saved later than on the web. |
| Graph | Around the open note stand those at most two links away. | The web takes in some further away too, which ones depending on the order it reads the notes in. |
| Deleting a folder | One message, for the folder. | The web says one for each note in it as well. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
