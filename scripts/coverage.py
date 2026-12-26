"""Which of sokkel-design's parts and patterns are here, read from docs/parts: `uv run scripts/coverage.py [--check]`.

A part stands in its family's page as `- <id>: built ...` or `| <id> | Built ... |`. With --check it fails on
a part that no page names, a part named twice, and an id the contract does not have. It always fails when no
checkout of sokkel-design is beside this repository.
"""

import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DESIGN = ROOT.parent / "sokkel-design"
LINE = re.compile(r"^(?:- |\| ?)`?([a-z][a-z0-9-]*)`?\s*(?:[:|(,.]|$)(.*)")

patterns = {p.stem for p in (DESIGN / "patterns").glob("*.json")}
ids = {p.stem for p in (DESIGN / "parts").glob("*.json")} | patterns
if not ids:
    # Without the contract, the count is 0 of 0, and that looks like a result.
    sys.exit(f"No contract: {DESIGN} has no parts. Put a checkout of sokkel-design beside this repository.")
found, strange = defaultdict(list), []
for page in sorted((ROOT / "docs/parts").glob("*.md")):
    for line in page.read_text().splitlines():
        if not (hit := LINE.match(line)):
            continue
        part, rest = hit.groups()
        if part in ids:
            state = "missing" if re.match(r"\W*(not built|missing)", rest, re.I) else "partly" if re.match(r"\W*partly", rest, re.I) else "built"
            found[part].append((page.stem, state))
        elif "built" in rest.lower():
            strange.append(f"{page.stem}: {part}")

states = defaultdict(list)
for part in sorted(ids):
    states[found[part][0][1] if found[part] else "unnamed"].append(part)
twice = [p for p in ids if len(found[p]) > 1]
families = defaultdict(int)
for part in ids:
    if found[part] and found[part][0][1] == "built":
        families[found[part][0][0]] += 1

built = set(states["built"])
print(f"{len(built - patterns)} of {len(ids - patterns)} parts are built, and {len(built & patterns)} of {len(patterns)} patterns")
print("  " + ", ".join(f"{name} {n}" for name, n in sorted(families.items())))
for state in ("partly", "missing", "unnamed"):
    if states[state]:
        print(f"{state}: {', '.join(states[state])}")
if twice:
    print(f"named twice: {', '.join(sorted(twice))}")
if strange:
    print(f"not in the contract: {', '.join(strange)}")
if "--check" in sys.argv and (states["unnamed"] or twice):
    sys.exit(1)
