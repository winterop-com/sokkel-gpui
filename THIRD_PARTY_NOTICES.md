# Third-party notices

What this repository carries of others' work. The crates it builds on (gpui, gpui_platform and gpui-base,
Apache-2.0, and theirs) come from crates.io under their own licenses.

- cpal 0.18.2, by its contributors, under the Apache License 2.0, and wsola 0.3.0, Copyright (c) Jacob
  Heider, under the MIT license, in the programs that play sound (`crates/sound`): `crates/sound/licenses`.
- IBM Plex Sans and IBM Plex Mono, Copyright 2019 IBM Corp., under the SIL Open Font License 1.1:
  `crates/core/assets/fonts/IBMPlexSans-OFL.txt` and `IBMPlexMono-OFL.txt`. `scripts/fonts.py` cuts static
  faces from the files `@fontsource-variable/ibm-plex-sans` and `@fontsource/ibm-plex-mono` ship and names them
  Sokkel Sans and Sokkel Mono, since "Plex" is a reserved font name.
- KaTeX's faces, Copyright (c) 2009-2010 Design Science, Inc., 2014-2018 Khan Academy, under the SIL Open Font
  License 1.1, as the crate `ratex-katex-fonts` carries them; a program that shows a formula loads them with an `m`
  added to those without one.
- Lucide icons (`crates/core/assets/lucide.tsv`), as lucide-react 1.94.0 ships them, under the ISC license,
  Copyright (c) Lucide Contributors; parts of them from Feather, Copyright (c) Cole Bemis, under the MIT license.
- The emoji list (`crates/core/data/emoji-en.json`): the English names, keywords, groups and skin tones of
  `emojibase-data` 18.0.0, trimmed by sokkel-ui's `scripts/emoji-data.ts`, Copyright (c) 2017-2019 Miles Johnson,
  under the MIT license. Derived from the Unicode emoji data files and the Unicode CLDR annotations, Copyright (c)
  1991-2026 Unicode, Inc., under the Unicode License v3 (https://www.unicode.org/license.txt).
- fhirpath.js 5.2.3, developed by the Lister Hill National Center for Biomedical Communications of the U.S. National
  Library of Medicine and Health Samurai: how it reads and evaluates an expression, ported to Rust in
  `examples/fhir/src/fhirpath`, and a part of its R4 model (`r4.txt` there). Its license, based on the BSD license, stands
  beside them in `LICENSE.md`.
- cmdk 1.1.1's command score, Copyright (c) 2022 Paco Coursey, under the MIT license: ported to Rust in
  `crates/core/src/widgets/frame/palette/score.rs`.
- d3-force 3.0.1 and d3-quadtree 3.0.2, Copyright 2010-2026 Mike Bostock, under the ISC license: ported to Rust in
  `crates/graph/src/force.rs` (the simulation, its link, many-body, collide and centering forces, its seeded random
  source, and the quadtree they search), which lays `NetworkGraph` out.
- The JSON Schema 2020-12 meta-schema (`crates/core/tokens/json-schema-2020-12.json`), flattened as sokkel-ui's
  `json-schema.ts` does, Copyright (c) 2022 JSON Schema Specification Authors, under the BSD 3-Clause License.
- Basemap previews and the world's outlines (`crates/maps/assets`), and the storybook's coast
  (`examples/storybook/fixtures/north-sea.json`, Natural Earth): OpenFreeMap, OpenMapTiles and OpenStreetMap
  contributors (Open Database License 1.0), NASA's Blue Marble and Natural Earth (public domain). The whole notice is
  `crates/maps/assets/NOTICE.md`.
