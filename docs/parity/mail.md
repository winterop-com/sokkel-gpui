# Mail: sokkel-ui's mailbox with a composer

`examples/mail` is sokkel-ui's `examples/mail/web`, ported one to one with the public parts of sokkel-gpui and the
ground every example stands on (`examples/shared`). Its mail, what arrives and when, the answers and the moments a snooze
offers are the web's. The pictures in `examples/mail/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=mail          # the app in a window
make snap NAME=mail         # its pictures
cargo test -p mail          # the post's rules, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The mail (once it has changed), the preferences, where the rule between the panes stands, the look and the rail are kept in `sokkel-gpui-mail/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No table shows a first load, and a change shows at once. | The web's waits are made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | No address bar: a conversation has an address, `inbox/launch`, but it can only be gone to from inside. | A window has none. |
| The list | The Label filter does not work in a label's own list, and no filter works among the drafts. | The web hides those chips there but goes on filtering by them, which leaves a list short with nothing to say why. |
| Undo | A conversation that was snoozed sleeps on once a move is undone, and one snoozed from the trash goes back there. | The web puts back only the box after a move, and only the sleep after a snooze. |
| A letter | A file attached from the disk that is not text is kept by where it stands there, not by its bytes; one moved since cannot be opened, and a toast says so. | The web has no path to keep. The file is the reader's own, and need not be copied into the settings. |
| A letter | A file that cannot be read in the app opens in the system's app for it, and Download asks where to. | The web opens a browser's tab, and saves into the browser's folder. |
| A letter | A picture that came with a letter is drawn from its scene each time, never a JPEG. | It is drawn once and held; nothing is gained by packing it. |
| A letter | The reader's own letters wear an A. | The web takes the bracket of "Ada (me)" for a second initial. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
