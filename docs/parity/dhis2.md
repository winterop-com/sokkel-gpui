# DHIS2: sokkel-ui's metadata workbench

`examples/dhis2` is sokkel-ui's `examples/dhis2/web`, ported one to one with the public parts of sokkel-gpui, its
charts and its DHIS2 languages (`crates/dhis2`), on the ground every example stands on (`examples/shared`): Tidevann's
indicators, validation rules and program rules, written in DHIS2's expression languages, checked against the version
the server runs and run on simulated data. The uids, the metadata, the data values, what each version knows, how an
expression is read, what a check finds and where, every value worked out, the violations of a rule and what the
program's rules do on a form are the web's to the value: `examples/dhis2/tests/web.rs` holds them against what the
web's own code gave under bun at a held clock (`tests/web/data.json`). The pictures in `examples/dhis2/tests/snapshots`
are taken at 2026-11-18 09:00 UTC. The server is made up and in the app: nothing goes to the network.

```sh
make app NAME=dhis2      # the app in a window
make snap NAME=dhis2     # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The indicators and the rules (once one has changed), the server's version, the look and the rail are kept in `sokkel-gpui-dhis2/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No page shows a first load. Saving, making and deleting wait for the made-up server as on the web. | The web's first load is made up too, to show the parts' busy states; the storybook has those. |
| Everywhere | New makes one row at a time: a second press while the first is on its way does nothing. | A double click on the web makes two. |
| Expressions | One of more than 20,000 characters, or nested deeper than 100 levels, is not read; the check says so. One whose tree is taller than 300 (as many operators in a row) is refused the same way. At most 100 findings are listed. | Anybody's text can be pasted, and reading one goes down its nesting: the browser stops a runaway script, a window would close. |
| Expressions | A text an expression builds stops at 50,000 bytes, and `d2:validatePattern` matches at most 1,000 characters, 50 times in one run; past that the value is missing. | The same: `d2:concatenate` in itself doubles a text at each level. |
| Expressions | A pattern with a look-around or a back-reference matches nothing. | The library's patterns are read by `regex`, whose time does not run away; it has neither. |
| Expressions | They are read, checked and worked out once for each text and version, not again for each drawing. | A window draws again for each move of the pointer. |
| Lists | The head of a table has room for a second line where a name and its sort arrow would not fit on one, though the arrow is not shown yet ("Norway, Oct 2026"). | The rows would jump down as the column is sorted. It is so in every table of the library. |
| Program rules | While the rule shown has unsaved changes, the bar with Save stands under the rule, over the foot of its pane, and does not scroll with it. | The web's sticks to the pane's foot, which looks the same. |
| Settings | The demo's reset is called Reset demo data, and its question is the same for every example. | One section serves every example. |

The server's name, its address and the account are the web's own made-up ones.
