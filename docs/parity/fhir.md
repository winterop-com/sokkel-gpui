# FHIR: sokkel-ui's FHIR workbench

`examples/fhir` is sokkel-ui's `examples/fhir/web`, ported one to one with the public parts of sokkel-gpui and the ground
every example stands on (`examples/shared`). The server is simulated, as on the web, and the network is never reached.
FHIRPath is evaluated by the app's own engine (`src/fhirpath`), which answers as the npm package fhirpath 5.2.3 does.
`tests/web.rs` holds the seed, the types and their schemas, the checks, a thousand expressions with their results and
errors, the search parameters and searches, the versions and the diffs against what the web's own modules give under bun
at a held clock (`tests/web`). The pictures in `examples/fhir/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=fhir         # the app in a window
make snap NAME=fhir        # its pictures
cargo test -p fhir         # the web's answers, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The resources, versions and searches (once they have changed), the unsaved edits, the expression, the query, the look and the rail are kept in `sokkel-gpui-fhir/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No page shows its first load. Saving, creating, deleting and keeping a search wait as on the web, with the same busy states. | The rows are in the app from its start. |
| Everywhere | No address bar: a resource has an address, `resources/Patient/pat-001`, but it can only be gone to from inside. | A window has none. |
| Reset | One question for every example, and the page is not loaded again. | A window has no page to load. |
| FHIRPath, Search | An expression and a query run beside the main thread, on what the server held as they were asked; the answer before stays until the new one is there, and one asked for later stops the one before. | A person can type an expression that takes long, and the window must go on answering. |
| FHIRPath | An evaluation that goes on too long, or would answer with more than a million values, is stopped and says so. A result over a megabyte is shown to that length, and an error's message to 2,000 characters. | The web's page stands still, or its tab runs out of memory. |
| FHIRPath | An expression nests 64 deep and a JSON text 128 deep; deeper is an error in words of the app's own. | A person can type any text, and it must never end the app. |
| FHIRPath | A pattern in `matches` and `replaceMatches` takes no lookaround and no reference back to a group. | The crate `regex` has neither, and in turn its time is bounded. |
| FHIRPath | Units are converted among the common ones of UCUM only (`src/fhirpath/units.rs`); between others only the same unit compares. | The package carries UCUM's whole table. |
| FHIRPath | `htmlChecks`, `weight` and `ordinal`, `%factory`, `%terminologies` and instance selectors are not there; an expression with one is refused. | They need a terminology server or a type factory, which the workbench has not. |
| FHIRPath | The types of elements are known for the resource types the server keeps, a Bundle and the data types. | `r4.txt` holds those of the package's R4 model. |
| FHIRPath | Names that JavaScript gives every object, such as `constructor`, select nothing. An integer beyond 128 bits and a date outside the years 1 to 9999 are errors. | They are accidents of the engine it is written in. |
| FHIRPath | An error the package did not mean, such as JavaScript's own `TypeError`, is worded otherwise. | Its words name the package's insides. |
| FHIRPath | `toChars` and `split` cut between characters, never within one. | A string here cannot hold half a character. |
| FHIRPath | `trace` writes nowhere. | There is no console. |
| Versions compared | The lines of a diff cannot be selected. | See `DiffView` in [docs/parts/beyond.md](../parts/beyond.md). |
| Editors | A place gone to, such as a problem's, is selected and scrolled just into sight. | As in [studio](studio.md). |
