# Casework: sokkel-ui's workbench for public information

`examples/casework` is a port of sokkel-ui's `examples/casework/web`, one to one. It uses only the public parts of
sokkel-gpui. These give the values of the web:

- the cases and all their content
- the simulated sources of the collectors: AIS sentences, the answers of a flight feed, registry extracts, web pages,
  notices, and scenes seen from above
- the route of each vessel and aircraft
- the report and the search

The unit tests compare the SHA-256 of what each source takes with the web's own. The pictures in
`examples/casework/tests/snapshots` are taken at 2026-11-18 09:00 UTC.

```sh
make app NAME=casework       # the app in a window
make snap NAME=casework      # its pictures
```

## What differs

| Where | What | Why |
|:--|:--|:--|
| Everywhere | The app keeps the settings, the look and the rail in `sokkel-gpui-casework/settings.json` in the config folder of the person. It also keeps the cases there, after they change. The pictures and the tests never read or write this file. | The web keeps them in the storage of the browser. |
| Everywhere | There is no address bar. A place has an address, `cases/harbor/evidence/harbor-ais-3`, but a person can go to it only from inside the app. | A window has no address bar. |
| Everywhere | No table shows its first load. A button stays busy only while the app adds files. | The web waits for its database in the browser, but these waits end before a person sees them. Here there is nothing to wait for. |
| Everywhere | The app saves a file, and exports the report, to the place that the person selects in the system's dialog. | A window has no downloads. |
| Timeline | For one vehicle in a picture, the app writes "1 vehicle seen from above."; the web writes "1 vehicles". | It is easier to read, and it changes no figure. |
