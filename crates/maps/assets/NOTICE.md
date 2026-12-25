# Map data and imagery

- `previews/light.jpg` and `previews/dark.jpg` are pictures of the Positron and Dark basemaps as
  OpenFreeMap (https://openfreemap.org) serves them. Map data (c) OpenStreetMap contributors, available
  under the Open Database License 1.0 (https://opendatacommons.org/licenses/odbl/1-0/,
  https://www.openstreetmap.org/copyright). Vector tiles in the OpenMapTiles schema, (c) OpenMapTiles
  (https://openmaptiles.org). The Positron style comes from OpenMapTiles and CARTO.
- `previews/satellite.jpg` is a picture of NASA's Blue Marble: Next Generation mosaic as NASA GIBS serves
  it. NASA imagery is not subject to copyright in the United States; credit: NASA Earth Observatory.
- `world.json` is Natural Earth's 1:110m Admin 0 countries, version 5.1.2
  (https://www.naturalearthdata.com, public domain), trimmed to each country's outline, code and name, as
  sokkel-ui's maps package ships it.
- `world-50m.bin` and `world-10m.bin` are the outlines of Natural Earth's Admin 0 countries at 1:50m and
  1:10m, version 5.1.2 (https://www.naturalearthdata.com, public domain), read from its repository
  (https://github.com/nvkelso/natural-earth-vector) and packed by `scripts/world.py`: 0.2 MB and 1.1 MB. They
  hold outlines only; a country's code and name are read from `world.json`.
