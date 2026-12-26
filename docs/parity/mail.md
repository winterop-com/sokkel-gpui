# Mail: sokkel-ui's mailbox with a composer

`examples/mail` is a port of sokkel-ui's `examples/mail/web`, one to one. It uses the public parts of sokkel-gpui and
the code that all examples share (`examples/shared`). These are the same as on the web: its mail, what arrives and when,
the answers, and the moments that a snooze offers. The pictures in `examples/mail/tests/snapshots` are taken at
2026-11-18 09:00 UTC.

```sh
make app NAME=mail          # the app in a window
make snap NAME=mail         # its pictures
cargo test -p mail          # the post's rules, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-mail/settings.json` in the config folder of the person. The data is the preferences, the position of the line between the panes, the look and the rail. It is also the mail, after it changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | No table shows a first load, and a change shows immediately. | The waits of the web are also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | There is no address bar. A conversation has an address, `inbox/launch`, but a person can go to it only from inside the app. | A window has no address bar. |
| The list | The Label filter has no effect in the list of a label, and no filter has an effect on the drafts. | The web hides those chips there but continues to filter by them. The list is then short, and nothing tells the person why. |
| Undo | If a conversation was snoozed, it stays snoozed after a person undoes a move. If a person snoozed it from the trash, Undo puts it back in the trash. | After a move, the web puts back only the box. After a snooze, it puts back only the snooze. |
| A letter | If an attached file from the disk is not text, the app keeps its path, not its bytes. If the file moved after that, the app cannot open it, and a toast says so. | The web has no path to keep. The file belongs to the person, and a copy in the settings is not necessary. |
| A letter | If the app cannot show a file, it opens the file in the system's app for it. Download asks for the place. | The web opens a tab of the browser, and saves into the folder of the browser. |
| A letter | The app draws a picture that came with a letter from its scene, never as a JPEG. | The app draws it once in each run and keeps it, so a JPEG has no advantage. |
| A letter | The person's own letters show an A. | The web uses the bracket of "Ada (me)" as a second initial. |
| Reset | The question is the same for every example, and the app does not load the page again. | A window has no page to load. |
