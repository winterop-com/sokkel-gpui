# DHIS2: sokkel-ui's metadata workbench

`examples/dhis2` is a port of sokkel-ui's `examples/dhis2/web`, one to one. It uses the public parts of sokkel-gpui, its
charts and its DHIS2 languages (`crates/dhis2`), and the code that all examples share (`examples/shared`).

It has the indicators, validation rules and program rules of Tidevann, written in the expression languages of DHIS2. The
app checks them against the version that the server runs, and runs them on simulated data. The server is also simulated
and is in the app: nothing goes to the network.

These have exactly the values of the web:

- the uids, the metadata and the data values
- what each version knows, and how the app reads an expression
- what a check finds, and where
- every calculated value, and the violations of a rule
- what the rules of the program do on a form

`examples/dhis2/tests/web.rs` compares them with the output of the web's own code under bun with a constant clock
(`tests/web/data.json`). The pictures in `examples/dhis2/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=dhis2      # the app in a window
make snap NAME=dhis2     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the version of the server, the look and the rail in `sokkel-gpui-dhis2/settings.json` in the config folder of the person. It also keeps the indicators and the rules there, after one of them changes. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | No page shows a first load. To save, make and delete, the app waits for the simulated server, as on the web. | The first load of the web is also simulated, to show the busy states of the parts. The storybook has those states. |
| Everywhere | New makes one row at a time. While the app makes the first row, a second press does nothing. | A double click on the web makes two. |
| Expressions | If an expression has more than 20,000 characters, or more than 100 nested levels, the app does not read it. The check says so. The app refuses an expression with a tree taller than 300 (as many operators in a row) in the same way. The list shows a maximum of 100 findings. | A person can paste any text, and to read it, the app goes down through its levels. A browser stops a script that does not end, but a window would close. |
| Expressions | A text that an expression builds stops at 50,000 bytes. `d2:validatePattern` matches a maximum of 1,000 characters, 50 times in one run. After that, the value is missing. | The reason is the same: `d2:concatenate` inside itself makes a text twice as long at each level. |
| Expressions | A pattern with a look-around or a back-reference matches nothing. | The crate `regex` reads the patterns of the library, and its time has a limit. It has neither of the two. |
| Expressions | The app reads, checks and calculates an expression once for each text and version, not again each time that it draws. | A window draws again for each move of the pointer. |
| Program rules | If the open rule has unsaved changes, the bar with Save is under the rule, at the foot of its pane. It does not scroll with the rule. | The bar of the web sticks to the foot of the pane, which looks the same. |
| Settings | The reset of the demo has the name Reset demo data, and its question is the same for every example. | All examples share one section. |

The name of the server, its address and the account are the web's own invented ones.
