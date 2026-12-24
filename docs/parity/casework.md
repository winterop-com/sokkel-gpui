# Casework: sokkel-ui's workbench for public information

`examples/casework` is sokkel-ui's `examples/casework/web`, ported one to one with the public parts of sokkel-gpui
only. The cases and all they hold, the collectors' simulated sources (AIS sentences, a flight feed's answers, registry
extracts, web pages, notices and scenes seen from above), the route each vessel and aircraft goes round, the report and
the search give the web's values: the unit tests hold the SHA-256 of what each source takes against the web's own. The
pictures in `examples/casework/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=casework       # the app in a window
make snap NAME=casework      # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The cases (once they have changed), the settings, the look and the rail are kept in `sokkel-gpui-casework/settings.json` under the person's config folder; the pictures and the tests never read or write it. | The web keeps them in the browser's storage. |
| Everywhere | No address bar: a place has an address, `cases/harbor/evidence/harbor-ais-3`, but it can only be gone to from inside. | A window has none. |
| Everywhere | No table shows its first load, and only adding files keeps a button busy. | The web's waits for its database in the browser are over before they show; here there is nothing to wait for. |
| Everywhere | A file is saved, and the report exported, where the system's dialog is told to. | A window has no downloads. |
| Timeline | One vehicle in a picture is "1 vehicle seen from above."; the web writes "1 vehicles". | It reads better, and changes no figure. |
| A capture | A web page is plain text, without colors. | The editor reads JSON, YAML, Markdown, SQL and shell; HTML is no language of it. |
