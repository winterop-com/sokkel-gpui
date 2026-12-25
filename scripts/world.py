# /// script
# requires-python = ">=3.10"
# ///
"""Writes the finer coasts the maps crate carries, crates/maps/assets/world-50m.bin and
world-10m.bin, from Natural Earth's Admin 0 countries (public domain) at the pinned version.

    uv run scripts/world.py            fetches the pinned files, about 16 MB
    uv run scripts/world.py <folder>   reads ne_50m.geojson and ne_10m.geojson from there

Only the outlines are kept, without Antarctica, as sokkel-ui's scripts/world-data.ts keeps them:
rounded to a hundredth of a degree at 1:50m, as there, and to a thousandth at 1:10m.

A file is numbers of seven bits a byte, the lowest first, the top bit set while more follow, a
number that may be negative folded onto the even and the odd ones:

    steps in a degree
    for each polygon: the bytes after this number; its west and south; how far its east and north
        are from those; its rings, the outside first
    for each ring: its points; each point's step east and north from the one before, the first
        from the polygon's west and south
"""

import json
import sys
import urllib.request
from pathlib import Path

VERSION = "v5.1.2"
SOURCE = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/{}/geojson/ne_{}_admin_0_countries.geojson"
ASSETS = Path(__file__).parent.parent / "crates" / "maps" / "assets"
STEPS = {"50m": 100, "10m": 1000}


def number(value: int) -> bytes:
    out = bytearray()
    while value > 127:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)
    return bytes(out)


def signed(value: int) -> bytes:
    return number(value * 2 if value >= 0 else -value * 2 - 1)


def rounded(ring: list, steps: int) -> list[tuple[int, int]]:
    """The ring on the grid, without the points that fell on the one before and without its last."""
    points = []
    for lon, lat, *_ in ring:
        point = (round(lon * steps), round(lat * steps))
        if not points or points[-1] != point:
            points.append(point)
    return points[:-1]


def polygon(rings: list, steps: int) -> bytes:
    rings = [ring for ring in (rounded(ring, steps) for ring in rings) if len(ring) > 2]
    if not rings:
        return b""
    xs, ys = zip(*rings[0])
    west, south = min(xs), min(ys)
    out = signed(west) + signed(south) + number(max(xs) - west) + number(max(ys) - south) + number(len(rings))
    for ring in rings:
        out += number(len(ring))
        last = (west, south)
        for point in ring:
            out += signed(point[0] - last[0]) + signed(point[1] - last[1])
            last = point
    return number(len(out)) + out


def read(scale: str, folder: str | None) -> dict:
    if folder is not None:
        return json.loads((Path(folder) / f"ne_{scale}.geojson").read_text())
    with urllib.request.urlopen(SOURCE.format(VERSION, scale)) as answer:
        return json.load(answer)


for scale, steps in STEPS.items():
    out = number(steps)
    for country in read(scale, sys.argv[1] if len(sys.argv) > 1 else None)["features"]:
        if country["properties"]["ADM0_A3"] == "ATA":
            continue
        shape = country["geometry"]
        polygons = [shape["coordinates"]] if shape["type"] == "Polygon" else shape["coordinates"]
        out += b"".join(polygon(rings, steps) for rings in polygons)
    path = ASSETS / f"world-{scale}.bin"
    path.write_bytes(out)
    print(f"wrote {path.name}: {len(out)} bytes")
