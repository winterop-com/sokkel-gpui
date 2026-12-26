# FHIR: sokkel-ui's FHIR workbench

`examples/fhir` is a port of sokkel-ui's `examples/fhir/web`, one to one. It uses the public parts of sokkel-gpui and
the code that all examples share (`examples/shared`). The server is simulated, as on the web, and the app never uses the
network. The app's own engine (`src/fhirpath`) evaluates FHIRPath. It gives the same answers as the npm package fhirpath
5.2.3.

`tests/web.rs` compares these with the output of the web's own modules under bun with a constant clock (`tests/web`):

- the seed, the types and their schemas, and the checks
- a thousand expressions with their results and errors
- the search parameters and the searches
- the versions and the diffs

The pictures in `examples/fhir/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=fhir         # the app in a window
make snap NAME=fhir        # its pictures
cargo test -p fhir         # the web's answers, and what is typed and pressed
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps its data in `sokkel-gpui-fhir/settings.json` in the config folder of the person. The data is the unsaved edits, the expression, the query, the look and the rail. It is also the resources, versions and searches, after they change. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | No page shows its first load. To save, create and delete, and to keep a search, the app waits as on the web, with the same busy states. | The rows are in the app from its start. |
| Everywhere | There is no address bar. A resource has an address, `resources/Patient/pat-001`, but a person can go to it only from inside the app. | A window has no address bar. |
| Reset | The question is the same for every example, and the app does not load the page again. | A window has no page to load. |
| FHIRPath, Search | An expression and a query run off the main thread, on the content of the server at the time of the request. The last answer stays until the new answer is there. A later request stops the one before it. | A person can type an expression that takes a long time, and the window must continue to answer. |
| FHIRPath | If an evaluation takes too long, or would give more than a million values, the app stops it and says so. The app shows a maximum of a megabyte of a result, and 2,000 characters of an error message. | The page of the web stops, or its tab has no more memory. |
| FHIRPath | An expression can nest 64 deep and a JSON text 128 deep. If it is deeper, the app gives an error in its own words. | A person can type any text, and it must never stop the app. |
| FHIRPath | A pattern in `matches` and `replaceMatches` takes no lookaround and no reference back to a group. | The crate `regex` has neither, but its time has a limit. |
| FHIRPath | The app converts units only between the common units of UCUM (`src/fhirpath/units.rs`). Other units compare only with the same unit. | The package contains the full table of UCUM. |
| FHIRPath | `htmlChecks`, `weight` and `ordinal`, `%factory`, `%terminologies` and instance selectors are not there. The app refuses an expression with one of them. | They need a terminology server or a type factory, and the workbench does not have these. |
| FHIRPath | The app knows the types of elements for the resource types of the server, a Bundle and the data types. | `r4.txt` contains those types from the package's R4 model. |
| FHIRPath | Names that JavaScript gives to every object, such as `constructor`, select nothing. An integer of more than 128 bits is an error, and so is a date outside the years 1 to 9999. | They are accidents of the engine that the package is written in. |
| FHIRPath | If the package did not intend an error, such as JavaScript's own `TypeError`, the app has different words for it. | The words of the package name its internal parts. |
| FHIRPath | `toChars` and `split` cut between characters, never in a character. | A string here cannot contain half a character. |
| FHIRPath | `trace` writes nowhere. | There is no console. |
