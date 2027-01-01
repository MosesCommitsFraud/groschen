#!/usr/bin/env python3
"""Turns Phosphor icons into symbols for the iPhone app, so that they take size and weight from the type like a symbol of the system.

  ios/scripts/icons.py

Takes the icons named in ios/Shared/Glyph.swift from those of the desktop app (crates/app/assets/icons) or, if it has
none of that name, from ios/Icons, and the filled ones for coins from ios/Icons/fill. Writes ios/Groschen/Resources/Assets.xcassets/Icons. Run it after adding an
icon; what it writes is checked in.
"""
import json, re, shutil, sys
from pathlib import Path

IOS = Path(__file__).resolve().parent.parent
SOURCES = [IOS.parent / "crates/app/assets/icons", IOS / "Icons"]
OUT = IOS / "Groschen/Resources/Assets.xcassets/Icons"

# The template of a symbol, in its own units: capitals are 70.459 high, and a round symbol of the system about 101.
BASELINE, CAP = 1126.0, 70.459
# A circle of Phosphor is 208 of 256 wide. Its line is then as thick as that of the system's regular weight.
SCALE = 101 / 208
# The three sizes of a symbol beside the same type, and where the template has them.
SIZES = {"S": (0.8, BASELINE - 430), "M": (1.0, BASELINE), "L": (1.29, BASELINE + 430)}
# Phosphor has one line for all of them: the weight of the type does not change a symbol here.
WEIGHTS = ["Ultralight", "Thin", "Light", "Regular", "Medium", "Semibold", "Bold", "Heavy", "Black"]

NUMBER = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")
COUNT = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}


def tokens(d):
    """Yields (command, numbers) for every segment of a path."""
    i, command = 0, None
    while i < len(d):
        c = d[i]
        if c.isspace() or c == ",":
            i += 1
        elif c.isalpha():
            command, i = c, i + 1
            if c in "Zz":
                yield c, []
        else:
            values = []
            for n in range(COUNT[command.upper()]):
                while d[i].isspace() or d[i] == ",":
                    i += 1
                if command in "Aa" and n in (3, 4):
                    # the two flags of an arc are single digits and may stand without anything between them
                    values.append(float(d[i]))
                    i += 1
                else:
                    m = NUMBER.match(d, i)
                    values.append(float(m[0]))
                    i = m.end()
            yield command, values
            # after a move, further pairs are lines
            command = {"M": "L", "m": "l"}.get(command, command)


def fit(d, scale):
    """The path in the units of the template: smaller, and around the middle of a capital."""
    top = -CAP / 2 - 128 * scale
    def x(v, absolute): return v * scale
    def y(v, absolute): return v * scale + (top if absolute else 0)
    out = []
    for command, v in tokens(d):
        absolute, kind = command.isupper(), command.upper()
        if kind == "H":
            v = [x(v[0], absolute)]
        elif kind == "V":
            v = [y(v[0], absolute)]
        elif kind == "A":
            v = [v[0] * scale, v[1] * scale, v[2], v[3], v[4], x(v[5], absolute), y(v[6], absolute)]
        else:
            v = [x(n, absolute) if i % 2 == 0 else y(n, absolute) for i, n in enumerate(v)]
        out.append(command + " ".join(f"{n:.3f}".rstrip("0").rstrip(".") for n in v))
    return "".join(out)


def symbol(name, svg):
    if re.search(r"<(circle|rect|line|polyline|polygon|ellipse)\b", svg):
        sys.exit(f"{name}: only paths can be turned into a symbol")
    shapes = re.findall(r'<path[^>]*\bd="([^"]+)"', svg)
    line = 'style="fill:none;stroke:#00AEEF;stroke-width:0.5"'
    guides, symbols = [], []
    for size, (factor, baseline) in SIZES.items():
        guides.append(f'  <line id="Baseline-{size}" {line} x1="263" x2="3036" y1="{baseline}" y2="{baseline}"/>')
        guides.append(f'  <line id="Capline-{size}" {line} x1="263" x2="3036" y1="{baseline - CAP:.3f}" y2="{baseline - CAP:.3f}"/>')
        scale = SCALE * factor
        paths = "".join(f'<path d="{fit(d, scale)}"/>' for d in shapes)
        for column, weight in enumerate(WEIGHTS):
            left = 560 + column * 296 - 128 * scale
            symbols.append(f'  <g id="{weight}-{size}" transform="matrix(1 0 0 1 {left:.3f} {baseline})">{paths}</g>')
            if (weight, size) == ("Regular", "M"):
                for side, x in [("left", left), ("right", left + 256 * scale)]:
                    guides.append(f'  <line id="{side}-margin-Regular-M" {line} x1="{x:.3f}" x2="{x:.3f}" y1="{baseline - 96}" y2="{baseline + 24}"/>')
    guides, symbols = "\n".join(guides), "\n".join(symbols)
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<svg version="1.1" xmlns="http://www.w3.org/2000/svg" width="3300" height="2200">
 <g id="Notes">
  <rect height="2200" id="artboard" style="fill:white;opacity:1" width="3300" x="0" y="0"/>
  <text id="template-version" style="stroke:none;fill:black;font-family:sans-serif;font-size:13;text-anchor:end" transform="matrix(1 0 0 1 3036 1933)">Template v.3.0</text>
  <text id="descriptive-name" style="stroke:none;fill:black;font-family:sans-serif;font-size:13;text-anchor:end" transform="matrix(1 0 0 1 3036 1951)">Phosphor {name}, MIT</text>
 </g>
 <g id="Guides">
{guides}
 </g>
 <g id="Symbols">
{symbols}
 </g>
</svg>
"""


shutil.rmtree(OUT, ignore_errors=True)
OUT.mkdir(parents=True)
(OUT / "Contents.json").write_text(json.dumps({"info": {"author": "xcode", "version": 1}}, indent=2) + "\n")
wanted = sorted(set(re.findall(r'^\s+case \w+ = "([a-z-]+)"', (IOS / "Shared/Glyph.swift").read_text(), re.M)) | {
    name for line in re.findall(r"^\s+case ([a-z, ]+)$", (IOS / "Shared/Glyph.swift").read_text(), re.M) for name in line.split(", ")})
sources = {f"{solid.stem}-fill": [solid] for solid in sorted((IOS / "Icons/fill").glob("*.svg"))}
for name in wanted:
    sources[name] = [folder / f"{name}.svg" for folder in SOURCES if (folder / f"{name}.svg").exists()]
for name, found in sources.items():
    if not found:
        sys.exit(f"there is no icon called {name}")
    target = OUT / f"{name}.symbolset"
    target.mkdir()
    (target / f"{name}.svg").write_text(symbol(name, found[0].read_text()))
    (target / "Contents.json").write_text(json.dumps({"info": {"author": "xcode", "version": 1}, "symbols": [{"filename": f"{name}.svg", "idiom": "universal"}]}, indent=2) + "\n")
unused = sorted(source.stem for source in (IOS / "Icons").glob("*.svg") if source.stem not in wanted)
print(f"{len(sources)} icons" + (f"; not used: {', '.join(unused)}" if unused else ""))
