# sokkel-gpui

[![CI](https://github.com/winterop-com/sokkel-gpui/actions/workflows/ci.yml/badge.svg)](https://github.com/winterop-com/sokkel-gpui/actions/workflows/ci.yml)
[![CodeQL](https://github.com/winterop-com/sokkel-gpui/actions/workflows/codeql.yml/badge.svg)](https://github.com/winterop-com/sokkel-gpui/actions/workflows/codeql.yml)
[![License: all rights reserved](https://img.shields.io/badge/license-all%20rights%20reserved-lightgrey)](LICENSE)

[sokkel-ui](https://github.com/winterop-com/sokkel-ui)'s design system drawn with [gpui](https://gpui.rs): the
same tokens, themes, parts and words, native in Rust. The contract is
[sokkel-design](https://winterop-com.github.io/sokkel-design/), which every renderer reads, so a theme or a density
reaches the web and the desktop alike.

![The app frame, drawn with gpui](examples/storybook/tests/snapshots/frame/shell.png)

## What is here

| Crate | What it holds |
|:--|:--|
| [`sokkel-gpui`](crates/core) | Tokens, themes, text, icons, popups and the core parts: buttons, fields, forms, tables, dialogs, the app frame, chat and code. |
| [`sokkel-gpui-charts`](crates/charts) | Every chart, the dashboard panels, and the grid they are arranged on. |
| [`sokkel-gpui-dhis2`](crates/dhis2) | DHIS2's expression languages for the code editor, and a server's health checks as data. |
| [`sokkel-gpui-dock`](crates/dock) | Panels docked around a center: dragged, folded, closed and brought back. |
| [`sokkel-gpui-fhir`](crates/fhir) | FHIRPath and CQL for the code editor. |
| [`sokkel-gpui-maps`](crates/maps) | A small map, flat or a globe, and what stands on it. |
| [`sokkel-gpui-graph`](crates/graph) | A pipeline, its editor and a run of it as graphs, a network of linked things, and the canvas any graph stands on. |
| [`sokkel-gpui-media`](crates/media) | Playback and clip timelines, camera walls and detections, players, and a picture of sound. |
| [`sokkel-gpui-presentation`](crates/presentation) | Slides, decks and titles over a picture. |
| [`sokkel-gpui-scene`](crates/scene) | A 3D scene with its camera, gizmos and tools. |
| [`sokkel-gpui-sound`](crates/sound) | A player for the samples an app makes: speed, volume, crossfade, and where it is by what is heard. |
| [`sokkel-gpui-tracking`](crates/tracking) | What a tracking console follows, read from its feeds: aircraft, vessels, satellites, network flows, incidents and server checks, live or simulated. |
| [`sokkel-gpui-testkit`](crates/testkit) | Draws a view without a window and compares pictures. |

An add-on depends on the core only, never on another add-on. [`docs/parts`](docs/parts) says of every part whether it
is built and what still differs from its spec; `make coverage` counts them.

## Using it

```rust
Button::new("run", "Run now")
    .icon(icons::PLAY)
    .on_click(cx.listener(|this, _, _, cx| {
        this.runs += 1;
        cx.notify();
    }))
```

[`crates/core/examples/hello.rs`](crates/core/examples/hello.rs) is the least an app needs: `sokkel_gpui::init`
and a window of [`desktop`](docs/desktop.md), which gives it menus, keys and a page up to the window's top edge.

`make storybook` opens every part in its states. Whole apps, ported one to one from sokkel-ui's, stand beside it;
`make app NAME=mail` opens one:

- [analytics](examples/analytics): a company's figures, read over any range
- [calendar](examples/calendar): a shared calendar
- [cameras](examples/cameras): a watch over live cameras
- [casework](examples/casework): an analyst's workbench for public information
- [chat](examples/chat): a team's channels, threads and calls
- [control](examples/control): a control site's many feeds on one map and one status wall
- [cut](examples/cut): a video editor with a bin, a preview and a timeline of many tracks
- [dashboard](examples/dashboard): live dashboards to arrange
- [dataviz](examples/dataviz): datasets imported and edited, charts built from them, boards and charts shared as links
- [departures](examples/departures): a station's departure board, and the screen on its wall
- [dhis2](examples/dhis2): indicators, validation rules and program rules checked against a DHIS2 version and run on made-up data
- [fhir](examples/fhir): a FHIR server's resources, FHIRPath, CQL libraries and search
- [flights](examples/flights): aircraft on a map, followed and played back
- [harbor](examples/harbor): a harbor watch over simulated vessels and aircraft
- [mail](examples/mail): a mailbox
- [metrics](examples/metrics): live dashboards of time series, a panel editor and alerts
- [models](examples/models): a local model runner: a library, pulls, a streaming chat and a comparison, all simulated
- [music](examples/music): a music library whose songs a synthesizer makes, and its player
- [network](examples/network): a machine's connections, on a map and over time
- [notes](examples/notes): a vault of linked notes
- [podcast](examples/podcast): podcasts, spoken by a synthesizer, and their player
- [records](examples/records): survey records and their forms
- [runs](examples/runs): a console for jobs
- [scene-editor](examples/scene-editor): a 3D scene, moved by hand and played by small scripts
- [status](examples/status): a live board of services, and the page the public sees
- [studio](examples/studio): a workspace of pipelines, schemas and queries
- [tasks](examples/tasks): lists of tasks
- [video](examples/video): a video site, its clips painted and their sound made as they play

[`docs/parity`](docs/parity) says what differs in each, [`docs/examples.md`](docs/examples.md) how one is added.

### In another language

`Catalog::from_json(..).locale("nb-NO").install(cx)` puts an app's own messages in every part. Numbers, days, moments,
sums of money and the forms of a plural follow the locale, from CLDR through [ICU4X](https://github.com/unicode-org/icu4x),
which adds about 1.2 MB to a program; an app writes its own with `numbers::number`, `numbers::percent`,
`dates::short_day` and `words::fill_in`. A message the catalog lacks is English, its numbers and days too.

A few things still read as in American English: a short count keeps its `K`, `M` and `B` (`52,4K`), and the ticks of
charts, the scale of a map and the media bar's readout write their figures and days so.

## Working on it

```sh
make            # the menu of commands
make apps       # every example as a macOS app with an icon, in dist/apps; NAME=tasks makes one
make check      # format, clippy with warnings denied, unit tests, every picture
make snap ONLY=button            # some pictures; a difference leaves .new.png and .diff.png beside the saved one
make snap ONLY=button UPDATE=1   # save them, once each has been looked at
make tokens     # copy the tokens and words of sokkel-design's main; make tokens-check compares them
```

GitHub runs no pictures, so run `make check` before a merge: green there says nothing about how a part looks.

Pictures need a GPU (Metal or Vulkan) but no screen. [`CLAUDE.md`](CLAUDE.md) holds the project's rules.

## License

All rights reserved; the source is published for reference only. See [`LICENSE`](LICENSE), and
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for the fonts, icons and data it carries.
