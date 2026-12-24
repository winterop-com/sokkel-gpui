# /// script
# dependencies = ["fonttools[woff]", "brotli"]
# ///
"""Cuts the static faces sokkel-gpui draws with from the IBM Plex files sokkel-ui ships.

gpui picks a face by family and weight and cannot set a variable font's axis, and a platform's
matching between 400, 450 and 500 is its own. So each weight the tokens name is cut into a face of
its own family (`Sokkel Sans 450`), which a lookup by name always finds. "Plex" is a reserved font
name under the OFL, so a cut face may not carry it.

    uv run scripts/fonts.py <sokkel-ui>/packages/core/node_modules
"""

import sys
from pathlib import Path

from fontTools.merge import Merger, Options
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

SOURCE = Path(sys.argv[1])
OUT = Path(__file__).parent.parent / "crates/core/assets/fonts"
WORK = Path(sys.argv[2]) if len(sys.argv) > 2 else OUT / ".work"
WORK.mkdir(parents=True, exist_ok=True)


def rename(font: TTFont, family: str, italic: bool) -> None:
    style = "Italic" if italic else "Regular"
    names = font["name"]
    names.names = [n for n in names.names if n.nameID in (0, 13, 14)]
    for name_id, value in {
        1: family,
        2: style,
        3: f"{family} {style}",
        4: f"{family} {style}" if italic else family,
        5: "Version 1.0",
        6: f"{family.replace(' ', '')}-{style}",
    }.items():
        names.setName(value, name_id, 3, 1, 0x409)
        names.setName(value, name_id, 1, 0, 0)
    font["OS/2"].usWeightClass = 400
    font["OS/2"].fsSelection = (font["OS/2"].fsSelection & ~0b100001) | (0b1 if italic else 0b1000000)
    font["head"].macStyle = 0b10 if italic else 0
    if "STAT" in font:
        del font["STAT"]


def cut(parts: list[Path], weight: int | None, family: str, italic: bool, out: str) -> None:
    files = []
    for i, part in enumerate(parts):
        font = TTFont(part)
        if weight is not None:
            axes = {a.axisTag: a.defaultValue for a in font["fvar"].axes}
            font = instantiateVariableFont(font, axes | {"wght": weight}, inplace=False)
        font.flavor = None
        path = WORK / f"{out}-{i}.ttf"
        font.save(path)
        files.append(str(path))
    merged = Merger(options=Options(drop_tables=["vmtx", "vhea", "MATH", "DSIG"])).merge(files)
    rename(merged, family, italic)
    merged.save(OUT / f"{out}.ttf")
    print(out, len(merged.getBestCmap()), "characters", (OUT / f"{out}.ttf").stat().st_size)


sans = SOURCE / "@fontsource-variable/ibm-plex-sans/files"
mono = SOURCE / "@fontsource/ibm-plex-mono/files"
for italic in (False, True):
    style = "italic" if italic else "normal"
    tail = "-Italic" if italic else ""
    for weight in (400, 450, 500, 600):
        parts = [sans / f"ibm-plex-sans-{s}-wght-{style}.woff2" for s in ("latin", "latin-ext")]
        if all(p.exists() for p in parts):
            cut(parts, weight, f"Sokkel Sans {weight}", italic, f"SokkelSans-{weight}{tail}")
    for weight in (400, 500, 600):
        parts = [mono / f"ibm-plex-mono-{s}-{weight}-{style}.woff2" for s in ("latin", "latin-ext")]
        if all(p.exists() for p in parts):
            cut(parts, None, f"Sokkel Mono {weight}", italic, f"SokkelMono-{weight}{tail}")
