# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow"]
# ///
"""Lays pictures side by side on one sheet, each under its name, to look at many at once.

    uv run scripts/sheet.py out.png button menu            # ours whose names hold a word
    uv run scripts/sheet.py out.png button --egui actions_button   # and sokkel-egui's that hold another

The drawn picture (`.new.png`) is taken before the saved one. More pictures than stay readable on one sheet go
on further ones, out-2.png and so on.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OURS = ROOT / "examples/storybook/tests/snapshots"
EGUI = ROOT.parent / "sokkel-egui/examples/storybook/tests/snapshots"
SIDE, GAP, AREA = 3800, 24, 24_000_000


def pictures(folder: Path, words: list[str], tag: str):
    drawn = (p for p in folder.rglob("*.png") if not p.name.endswith(".diff.png"))
    names = {p.with_name(p.name.removesuffix(".png").removesuffix(".new")) for p in drawn}
    for stem in sorted(names):
        name = str(stem.relative_to(folder))
        if any(w in name for w in words):
            new = stem.with_name(f"{stem.name}.new.png")
            path = new if new.exists() else stem.with_name(f"{stem.name}.png")
            yield f"{tag}{name}", Image.open(path).convert("RGB")


out, *words = sys.argv[1:]
split = words.index("--egui") if "--egui" in words else len(words)
shots = list(pictures(OURS, words[:split], ""))
shots += list(pictures(EGUI, words[split + 1 :], "egui: "))
if not shots:
    sys.exit("no picture has a name with those words")
font = ImageFont.load_default(22)


def laid(shots, width):
    """The rows of a sheet this wide, and its size."""
    rows, line, x = [], [], 0
    for name, image in shots:
        if line and x + image.width > width:
            rows.append(line)
            line, x = [], 0
        line.append((x, name, image))
        x += image.width + GAP
    rows.append(line)
    heights = [max(i.height for _, _, i in r) + 34 + GAP for r in rows]
    return rows, heights, (max(x + i.width for r in rows for x, _, i in r), sum(heights))


def pages(shots):
    """As many to a sheet as cover no more than AREA."""
    page, area = [], 0
    for shot in shots:
        size = shot[1].width * shot[1].height
        if page and area + size > AREA:
            yield page
            page, area = [], 0
        page.append(shot)
        area += size
    yield page


for n, page in enumerate(pages(shots), 1):
    # the width that comes nearest a square
    rows, heights, size = min((laid(page, w) for w in range(1200, 9000, 400)), key=lambda s: max(s[2]))
    sheet = Image.new("RGB", size, (128, 128, 128))
    draw, y = ImageDraw.Draw(sheet), 0
    for row, height in zip(rows, heights):
        for x, name, image in row:
            draw.text((x + 4, y + 4), name, fill=(255, 255, 255), font=font)
            sheet.paste(image, (x, y + 34))
        y += height
    sheet.thumbnail((SIDE, SIDE))
    path = Path(out) if n == 1 else Path(out).with_stem(f"{Path(out).stem}-{n}")
    sheet.save(path)
    print(f"{path}: {len(page)} pictures, {sheet.width} x {sheet.height}")
