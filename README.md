# sokkel-gpui

[![CI](https://github.com/winterop-com/sokkel-gpui/actions/workflows/ci.yml/badge.svg)](https://github.com/winterop-com/sokkel-gpui/actions/workflows/ci.yml)
[![CodeQL](https://github.com/winterop-com/sokkel-gpui/actions/workflows/codeql.yml/badge.svg)](https://github.com/winterop-com/sokkel-gpui/actions/workflows/codeql.yml)
[![License: all rights reserved](https://img.shields.io/badge/license-all%20rights%20reserved-lightgrey)](LICENSE)

sokkel-gpui draws the design system of [sokkel-ui](https://github.com/winterop-com/sokkel-ui) with
[gpui](https://gpui.rs). It has the same tokens, themes, parts and words, native in Rust. The contract is
[sokkel-design](https://winterop-com.github.io/sokkel-design/). Every renderer reads it, so a theme or a density
is available on the web and on the desktop.

![The app frame, drawn with gpui](examples/storybook/tests/snapshots/frame/shell.png)

## What is here

| Crate | What it holds |
|:--|:--|
| [`sokkel-gpui`](crates/core) | Tokens, themes, text, icons, popups and the core parts: buttons, fields, forms, tables, dialogs, the app frame, chat and code. |
| [`sokkel-gpui-charts`](crates/charts) | Every chart, the dashboard panels, and the grid for their arrangement. |
| [`sokkel-gpui-dhis2`](crates/dhis2) | DHIS2's expression languages for the code editor, and the health checks of a server as data. |
| [`sokkel-gpui-dock`](crates/dock) | Panels docked around a center. A person can drag, fold, close and restore them. |
| [`sokkel-gpui-fhir`](crates/fhir) | FHIRPath and CQL for the code editor. |
| [`sokkel-gpui-maps`](crates/maps) | A small map, flat or a globe, and the layers and controls on it. |
| [`sokkel-gpui-graph`](crates/graph) | Graphs of a pipeline, its editor and its run, a network of linked things, and the canvas for all graphs. |
| [`sokkel-gpui-media`](crates/media) | Playback and clip timelines, camera walls and detections, players, and pictures of sound. |
| [`sokkel-gpui-presentation`](crates/presentation) | Slides, decks and titles over a picture. |
| [`sokkel-gpui-scene`](crates/scene) | A 3D scene with its camera, gizmos and tools. |
| [`sokkel-gpui-sound`](crates/sound) | A player for the samples that an app makes: speed, volume, crossfade, and a position that agrees with the audible sound. |
| [`sokkel-gpui-tracking`](crates/tracking) | Feeds for a tracking console, live or simulated: aircraft, vessels, satellites, network flows, incidents and server checks. |
| [`sokkel-gpui-testkit`](crates/testkit) | Draws a view without a window and compares pictures. |

An add-on depends on the core only, never on another add-on. For every part, [`docs/parts`](docs/parts) tells you if
it is built and how it still differs from its spec. `make coverage` counts the parts.

## Using it

```rust
Button::new("run", "Run now")
    .icon(icons::PLAY)
    .on_click(cx.listener(|this, _, _, cx| {
        this.runs += 1;
        cx.notify();
    }))
```

[`crates/core/examples/hello.rs`](crates/core/examples/hello.rs) is the minimum app. It has
`sokkel_gpui::init` and a window of [`desktop`](docs/desktop.md). `desktop` gives the app menus, keys and a page that
goes up to the top edge of the window.

`make storybook` opens every part in its states. There are also full apps, ported one to one from those of sokkel-ui.
`make app NAME=mail` opens one of them:

- [analytics](examples/analytics): the figures of a company, for any range
- [calendar](examples/calendar): a shared calendar
- [cameras](examples/cameras): a monitor for live cameras
- [casework](examples/casework): a workbench for an analyst of public information
- [chat](examples/chat): the channels, threads and calls of a team
- [control](examples/control): the many feeds of a control site, on one map and one status wall
- [cut](examples/cut): a video editor with a bin, a preview and a timeline of many tracks
- [dashboard](examples/dashboard): live dashboards that you can arrange
- [dataviz](examples/dataviz): import and edit datasets, build charts from them, and share boards and charts as links
- [departures](examples/departures): the departure board of a station, and the screen on its wall
- [dhis2](examples/dhis2): check indicators, validation rules and program rules against a DHIS2 version, and run them on invented data
- [fhir](examples/fhir): the resources of a FHIR server, FHIRPath, CQL libraries and search
- [flights](examples/flights): aircraft on a map, with a follow mode and playback
- [harbor](examples/harbor): a harbor monitor with simulated vessels and aircraft
- [mail](examples/mail): a mailbox
- [metrics](examples/metrics): live dashboards of time series, a panel editor and alerts
- [models](examples/models): a local model runner with a library, pulls, a streaming chat and a comparison, all simulated
- [music](examples/music): a music library and its player; a synthesizer makes the songs
- [network](examples/network): the connections of a machine, on a map and over time
- [notes](examples/notes): a vault of linked notes
- [podcast](examples/podcast): podcasts and their player; a synthesizer speaks the podcasts
- [records](examples/records): survey records and their forms
- [runs](examples/runs): a console for jobs
- [scene-editor](examples/scene-editor): a 3D scene that you move by hand and small scripts play
- [status](examples/status): a live board of services, and its public page
- [studio](examples/studio): a workspace of pipelines, schemas and queries
- [tasks](examples/tasks): lists of tasks
- [video](examples/video): a video site that paints its clips and makes their sound during playback

[`docs/parity`](docs/parity) gives the differences for each app. [`docs/examples.md`](docs/examples.md) tells you how to
add an app.

### In another language

`Catalog::from_json(..).locale("nb-NO").install(cx)` puts the messages of an app in every part. Numbers, days, moments,
sums of money and plural forms follow the locale. They come from CLDR through
[ICU4X](https://github.com/unicode-org/icu4x), which adds about 1.2 MB to a program. An app writes its own values with
`numbers::number`, `numbers::percent`, `dates::short_day` and `words::fill_in`. If the catalog does not have a message,
that message is in English, and its numbers and days are also in English.

Some items still use American English:

- A short count keeps its `K`, `M` and `B` (`52,4K`).
- The ticks of charts, the scale of a map and the readout of the media bar write their figures and days in English.

## Working on it

```sh
make            # show the menu of commands
make apps       # build every example as a macOS app with an icon, in dist/apps; NAME=tasks builds one
make check      # check the format, clippy with warnings denied, unit tests and every picture
make snap ONLY=button            # compare some pictures; a difference writes .new.png and .diff.png beside the saved one
make snap ONLY=button UPDATE=1   # save them, after you look at each one
make tokens     # copy the tokens and words from main of sokkel-design; make tokens-check compares them
```

Run `make check` before a merge. GitHub does not run the picture tests, so a green result there does not show that a part
looks correct.

The picture tests need a GPU (Metal or Vulkan) but no screen. [`CLAUDE.md`](CLAUDE.md) contains the rules of the project.

## License

All rights reserved. The source is published for reference only. See [`LICENSE`](LICENSE). For the fonts, icons and data
in the repository, see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
