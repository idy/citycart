"""Build the European Cup districts on their shared, single 256x256 palette.

blender -b --factory-startup -P scripts/blender/build_euro.py [-- OUTPUT_DIR]

All buildings have local +Z facing the road on export. The Arc, Tower Bridge
and Monaco tunnel use actual openings. Leaves use the local hinge as origin.
"""

import sys
from itertools import pairwise
from math import cos, pi, sin, tau
from pathlib import Path

import bpy
import numpy as np

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_metro_kit as m
import cclib as L
from build_shanghai import band, clock_face, ring

OUT = Path(L.ASSETS) / "buildings" / "kit_euro_classic"
DISTRICTS = ("paris", "london", "monaco")


def palette():
    for key, tint in [
        ("chalk", "#FAE9D2"),
        ("biscuit", "#D6B48A"),
        ("lead", "#3E5573"),
        ("copper", "#389694"),
        ("brass_lit", "#FFBD52"),
        ("bus_red", "#D22634"),
        ("prussian", "#17284B"),
        ("pier", "#3475B6"),
        ("aqua", "#14C2D3"),
        ("rosewood", "#84464F"),
        ("cypress", "#207463"),
    ]:
        m.R[key] = len(m.RAMPS)
        m.RAMPS.append(tint)
    pixels = m.make_palette()

    def fill(x, y, w, h, c):
        pixels[y : y + h, x : x + w, :3] = m.srgb(c)

    def lettering(x, y, w, h, text, c):
        mask = L.text_coverage(text, 64, bold=0.53)
        L.stamp(pixels, mask, x, y, m.srgb(c), fit=(w, h))

    # Street-level names and hanging canopies, with enough padding for mipmaps.
    signs = [
        ("CAFE", "#8F3934"),
        ("HOTEL", "#184B50"),
        ("THE CROWN", "#193531"),
        ("BAKERY", "#923D40"),
        ("MARINA", "#175676"),
        ("RIVIERA", "#28587B"),
    ]
    for i, (txt, color) in enumerate(signs):
        x, y = (i % 2) * 64, 160 + i // 2 * 16
        m.tile("shop" + str(i), x, y, 64, 16)
        fill(x, y, 64, 16, color)
        fill(x + 1, y + 1, 62, 1, "#E3AE62")
        fill(x + 1, y + 14, 62, 1, "#E3AE62")
        lettering(x + 4, y + 3, 56, 10, txt, "#FFF3CE")
    # Recessed blue shutters, glazed bus panels, gilded louvres.
    for i, (key, tint, frame) in enumerate(
        [
            ("riviera", "#2A909F", "#FFE0B6"),
            ("coach", "#2D3E57", "#D72C3D"),
            ("tracery", "#FFBA52", "#294261"),
            ("night", "#FFC469", "#7B493E"),
        ]
    ):
        x, y = 32 * i, 224
        m.tile(key, x, y, 32, 32)
        fill(x, y, 32, 32, frame)
        for a in (4, 17):
            fill(x + a - 1, y + 3, 13, 26, "#29354C")
            fill(x + a, y + 5, 11, 22, tint)
            fill(x + a, y + 5, 1, 21, "#FFE5AD")
            fill(x + a, y + 12, 11, 2, "#282A36")
            fill(x + a + 5, y + 5, 1, 23, "#293543")
        fill(x + 1, y + 28, 30, 2, "#DCB473")
        if key == "tracery":
            for j in range(9):
                fill(x + 2 + j, y + 4 + j, 2, 3, "#392A3E")
                fill(x + 28 - j, y + 4 + j, 2, 3, "#392A3E")
    # Anti-slip steel, countersunk bolts and fluted edges. The moving deck
    # samples this tile eight times with no additional texture or draw.
    m.tile("deck", 128, 160, 64, 64)
    yy, xx = np.mgrid[:64, :64]
    noise = np.random.default_rng(67).normal(0, 0.023, (64, 64))
    rows = (0.5 + 0.5 * np.sin(yy * 0.17 + xx * 0.09)) * 0.042
    flutes = ((yy + xx // 4) % 4 == 0) * 0.045
    wear = np.exp(-(((xx - 27) / 10) ** 2)) * 0.055
    pixels[160:224, 128:192, :3] = m.srgb("#465978") + (rows + noise + flutes - wear)[:, :, None]
    for j in (160, 192):
        fill(128, j, 64, 2, "#1A304D")
        fill(128, j + 2, 64, 1, "#8094B0")
        fill(128, j, 2, 32, "#203151")
        fill(130, j, 1, 32, "#859CB6")
        for x in (132, 186):
            for y in (j + 5, j + 25):
                fill(x, y, 3, 3, "#162137")
                fill(x, y, 2, 2, "#A4BBCA")
    # A neutral chip for untextured road furniture in the same static batch.
    fill(240, 240, 16, 16, "#FFFFFF")
    return (np.clip(pixels, 0, 1) * 255 + 0.5).astype(np.uint8)


def pad(k, x, y, z, w, d, h, paint, top=True):
    k.box((x, y, z + h * 0.5), (w, d, h), paint, top=top)


def facade(k, x, y, z, w, d, h, name, cols, rows, base="cream"):
    sides = {f: (name, cols, rows) for f in "ns"}
    sides.update({f: (name, max(1, round(d * cols / w)), rows) for f in "ew"})
    k.box((x, y, z + h * 0.5), (w, d, h), base, tiles=sides)


def roof(k, x, y, z, w, d, h, slope, paint):
    def profile(height, scale):
        return [
            (x + u * w * scale * 0.5, y + v * d * scale * 0.5, height)
            for u, v in [(-1, -1), (1, -1), (1, 1), (-1, 1)]
        ]

    cap = profile(z + h, slope)
    band(k, profile(z, 1), cap, paint)
    k.face(cap, paint)


def shop(k, city, style):
    # Shared spacing, distinct rooflines and inscribed façades in each city.
    floor = 3.35
    w = [15.8, 14.6, 16.5][style]
    levels = {"paris": (4, 5, 4), "london": (3, 4, 3), "monaco": (3, 5, 4)}[city][style]
    crown = 4.6 + floor * levels
    wall, stone, tile = {
        "paris": ("stone_lit" if style == 0 else "stone_window", "cream", "lead"),
        "london": ("brick_lit" if style == 0 else "night", "brick", "prussian"),
        "monaco": ("riviera" if style != 1 else "stone_lit", "chalk", "terracotta"),
    }[city]
    floor_tile = "shop_a" if style % 2 == 0 else "shop_b"
    pad(k, 0, 0, -1.5, w, 8, 1.73, "steel")
    facade(k, 0, 0, 0.2, w, 8, 4.4, floor_tile, 2, 1, "iron")
    facade(k, 0, 0, 4.6, w, 8, crown - 4.6, wall, 4, levels, stone)
    label = DISTRICTS.index(city) * 2 + style % 2
    k.board((0, -4.13, 4.02), w * 0.72, 1.48, 0.24, "shop" + str(label), both=False)
    k.box((0, 0, crown + 0.08), (w + 0.48, 8.52, 0.48), stone, bottom=True)
    for x in (-w * 0.484, w * 0.484):
        pad(k, x, -4.15, 0, 0.63, 0.6, crown, stone)
    if style == 2:
        # A projecting shop bay and wrought-iron balcony break long rows.
        k.box(
            (-w * 0.28, -4.64, 7.9),
            (3.7, 1.45, 6.51),
            stone,
            tiles={"s": (wall, 2, 2), "e": (wall, 1, 2), "w": (wall, 1, 2)},
        )
        k.box((-w * 0.28, -4.64, 11.2), (4.09, 1.72, 0.44), "brass", bottom=True)
        k.quad_tile(
            (-w * 0.28 - 2, -5.51, 11.35),
            (-w * 0.28 + 2, -5.51, 11.35),
            (-w * 0.28 + 2, -5.51, 12.44),
            (-w * 0.28 - 2, -5.51, 12.44),
            "rail",
        )
    if city == "london":
        # Gabled dormers and twin banks of terracotta chimney pots.
        for i in (-1, 1):
            x = i * w * 0.25
            roof(k, x, 0, crown + 0.2, w * 0.5, 8, 2.6, 0.28, tile)
            k.prism_y([(x - w * 0.23, crown), (x + w * 0.23, crown), (x, crown + 2.65)], -4.1, -3.56, "brick")
            pad(k, x + 1.5, 1.5, crown + 0.2, 1.61, 1.2, 2.9, "brick")
            for dx in (-0.44, 0.44):
                k.cyl((x + 1.5 + dx, 1.5, crown + 3.1), 0.25, 0.77, "terracotta", segs=5)
        k.box((0, 0, 7.9), (w + 0.26, 8.5, 0.34), "brass", bottom=True)
    else:
        roof(k, 0, 0, crown + 0.32, w + 0.4, 8.24, 2.95 if city == "paris" else 1.5, 0.74, tile)
        for x in (-w * 0.31, 0, w * 0.31):
            k.box((x, -3.87, crown + 0.89), (1.96, 0.63, 1.79), stone, tiles={"s": (wall, 1, 1)})
            roof(k, x, -3.87, crown + 1.78, 2.26, 1, 0.68, 0.15, tile)
        for z in (4.68, crown - floor + 0.05):
            k.box((0, -4.47, z), (w, 0.91, 0.35), stone, bottom=True)
            k.quad_tile(
                (-w * 0.48, -4.89, z),
                (w * 0.48, -4.89, z),
                (w * 0.48, -4.89, z + 1.09),
                (-w * 0.48, -4.89, z + 1.09),
                "rail",
                4,
            )
        canopy = "red_canvas" if city == "paris" else "jade_canvas"
        k.quad_tile(
            (-w / 2, -5.3, 2.72), (w / 2, -5.3, 2.72), (w / 2, -4.02, 3.36), (-w / 2, -4.02, 3.36), canopy, 3
        )


def lamp(k, city):
    # The planter is inset in the pavement to follow the banked sections.
    pad(k, 0, 0, -0.52, 1.80, 1.10, 0.85, "iron")
    pad(k, 0, 0, 0.3, 1.91, 1.19, 0.16, "gold")
    if city == "monaco":
        k.tube([(0, 0, 0.35), (0.11, 0.064, 2.9), (0.55, 0.2, 5.12)], 0.187, "wood", 6)
        for i in range(9):
            a = i * tau / 9

            def frond(d, z, width, a=a):
                return (0.55 + d * cos(a) - width * sin(a), 0.2 + d * sin(a) + width * cos(a), z)

            b = frond(0, 5.12, 0)
            tip = frond(2.07, 4.53 + 0.34 * (i % 2), 0)
            lo = frond(0.82, 5.62, -0.43)
            hi = frond(0.82, 5.62, 0.43)
            for f in ([b, lo, hi], [hi, lo, tip]):
                k.face(f, "cypress" if i % 2 else "leaf")
                k.face(f[::-1], "leaf_dark")
        return
    k.cyl((0, 0, 0.41), 0.133, 4.12, "iron", segs=6, r2=0.087)
    for x in (-0.66, 0.66):
        k.tube([(0, 0, 3.4), (x, 0, 3.82), (x, 0, 4.38)], 0.065, "iron", 4)
        k.cyl((x, 0, 4.22), 0.213, 0.75, "lamp", segs=5, r2=0.345, shade=1)
        k.cyl((x, 0, 4.97), 0.4, 0.4, "iron", segs=5, r2=0.068)
    if city == "paris":
        k.sphere((-1, 0.27, 1.18), 0.85, "leaf_dark", segs=6, rings=4)
        k.sphere((-0.82, 0.1, 1.74), 0.67, "leaf", segs=6, rings=3)
    else:
        # Cast red telephone kiosk facing the pavement.
        k.box((1.2, 0, 1.45), (1.33, 1.39, 3.04), "bus_red", tiles={side: ("coach", 1, 2) for side in "nsew"})
        pad(k, 1.2, 0, 2.97, 1.49, 1.54, 0.34, "red")
        roof(k, 1.2, 0, 3.31, 1.45, 1.50, 0.23, 0.53, "bus_red")
        for dx in (-0.61, 0.61):
            pad(k, 1.2 + dx, -0.72, 0.03, 0.12, 0.14, 3.03, "red")


def leaf(k, far=False):
    # Hinge at z=0 (in glTF). Both leaves share this rigid mesh, with the
    # far leaf turned 180 degrees in the road plane. A clear driving deck
    # lies below the markings up to the opening at z=14.
    k.box((0, -7, -0.1325), (15.8, 14, 0.335), "lead", top=False, bottom=True)
    for j in range(4):
        k.quad_tile(
            (-7.9, -3.5 * (j + 1), 0.035),
            (7.9, -3.5 * (j + 1), 0.035),
            (7.9, -3.5 * j, 0.035),
            (-7.9, -3.5 * j, 0.035),
            "deck",
            4,
        )
    for side in (-1, 1):
        for offset in (-10.6, -8.6):
            k.face(
                [
                    (side * x, offset + y, 0.061)
                    for x, y in [(0, -0.74), (2.7, 0.51), (2.7, 0.96), (0, -0.28)]
                ][::side],
                "cyan",
                shade=1.0,
            )
    for s in (-1, 1):
        pad(k, 7.54 * s, -7, 0.036, 0.52, 13.95, 0.028, "brass_lit")
        for j in range(4):
            k.quad_tile(
                (6.83 * s - 0.33, -3.5 * (j + 1), 0.066),
                (6.83 * s + 0.33, -3.5 * (j + 1), 0.066),
                (6.83 * s + 0.33, -3.5 * j, 0.066),
                (6.83 * s - 0.33, -3.5 * j, 0.066),
                "hazard",
            )
        for x in (1.8, 5.46):
            pad(k, x * s, -7, -0.65, 0.4, 14, 0.36, "iron")
    for y in (-1.18, -5.59, -12.44):
        pad(k, 0, y, 0.036, 0.20, 2.06, 0.015, "white")


def arch(k, half, d, spring, crown, over, stone, far, at=0):
    # Vault underside and voussoirs on both façades with open space below.
    n = 8 if far else 16

    def curve(i, y):
        return (half * cos(pi * i / n), y + at, spring + (crown - spring) * sin(pi * i / n))

    for i in range(n):
        k.face([curve(i, -d), curve(i + 1, -d), curve(i + 1, d), curve(i, d)], "stone_shadow", shade=0.70)
        for s in (-1, 1):
            a, b = curve(i, s * d), curve(i + 1, s * d)
            face = [b, a, (a[0], a[1], over), (b[0], b[1], over)]
            k.face(face if s < 0 else face[::-1], stone)
            if not far:
                u = (a[0] * 1.07, a[1], a[2] + 0.91)
                v = (b[0] * 1.07, b[1], b[2] + 0.91)
                reveal = [(x, y + s * 0.065, z) for x, y, z in [b, a, u, v]]
                k.face(reveal if s < 0 else reveal[::-1], "chalk" if i % 2 == 0 else "biscuit")


def triumph(k, far):
    # The lower edge has 22 m of clear width until the arch starts at 12 m.
    h = 11.0
    for s in (-1, 1):
        x = s * 16.15
        pad(k, x, 0, -0.48, 10.3, 12, 23.03, "cream")
        for z in (0, 11.2):
            pad(k, x, 0, z, 10.53, 12.68, 0.76, "biscuit")
        # Fabric standards hang in front of each upper relief panel.
        for side in (-1, 1):
            for j, tint in enumerate(("blue", "white", "red")):
                xpos = x - 2.35 + j * 1.57
                k.face(
                    [
                        (xpos, 6.41 * side, 13.35),
                        (xpos + 1.59, 6.41 * side, 13.35),
                        (xpos + 1.59, 6.41 * side, 21.45),
                        (xpos, 6.41 * side, 21.45),
                    ][::-side],
                    tint,
                    shade=1,
                )
        if far:
            for side in (-1, 1):
                front = [
                    (x + dx, side * 6.03, z) for dx, z in [(-3.83, 2), (3.83, 2), (3.83, 10), (-3.83, 10)]
                ]
                k.quad_tile(*front[::(-side)], "stone_lit", 2)
                top = [
                    (x + dx, side * 6.03, z) for dx, z in [(-3.83, 13), (3.83, 13), (3.83, 20), (-3.83, 20)]
                ]
                k.quad_tile(*top[::(-side)], "stone_window", 2)
            for dx in (-4.18, 4.18):
                pad(k, x + dx, 0, 0.76, 0.92, 12.8, 21.8, "chalk")
        else:
            for side in (-1, 1):
                for dx in (-4.18, 4.18):
                    pad(k, x + dx, side * 6.13, 0.76, 0.84, 0.64, 21.8, "chalk")
                k.box((x, 6.07 * side, 6), (6.65, 0.42, 8.47), "sand")
                # Laurels and relief figures cast stepped shadows in sunshine.
                for j in (-1, 0, 1):
                    X = x + j * 1.6
                    k.cyl((X, 6.68 * side, 2.3), 1.05, 4.9 - abs(j), "stone", segs=6, r2=0.61)
                    k.sphere((X, 6.79 * side, 7.71 - abs(j)), 0.83, "white", segs=5, rings=3)
                k.box(
                    (x, side * 6.01, 17.29),
                    (6.7, 0.43, 6.74),
                    "cream",
                    tiles={"s": ("stone_lit", 2, 2), "n": ("stone_lit", 2, 2)},
                )
    arch(k, h, 6, 11.95, 21.5, 22.55, "cream", far)
    pad(k, 0, 0, 22.55, 43.7, 13.04, 1.24, "brass")
    pad(k, 0, 0, 23.79, 42.4, 12.83, 3.13, "sand")
    pad(k, 0, 0, 26.92, 44.46, 13.46, 0.63, "chalk")
    pad(k, 0, 0, 27.55, 41.76, 11.94, 1.61, "cream")
    for s in (-1, 1):
        k.quad_tile(
            (-20, 6.43 * s, 24),
            (20, 6.43 * s, 24),
            (20, 6.43 * s, 26.74),
            (-20, 6.43 * s, 26.74),
            "rail",
            6 if far else 12,
        )
        if not far:
            for j in range(-9, 10):
                pad(k, j * 2.21, 6.48 * s, 26.11, 0.85, 0.62, 0.81, "white")


def iron_tower(k, far):
    # Four separate rising legs with deep arch gaps, three observation decks
    # and crossed latticework visible through the ribs, even at road height.
    sections = [
        (0, 18.24, 2.75),
        (7, 13.6, 2.37),
        (15, 9.27, 1.72),
        (27, 5.2, 1.33),
        (38, 2.9, 0.9),
        (52, 1.52, 0.67),
        (56, 1.24, 0.43),
    ]
    if far:
        sections = [sections[i] for i in (0, 1, 2, 3, 5, 6)]
    for x in (-1, 1):
        for y in (-1, 1):
            for (z, w, r), (zz, ww, rr) in pairwise(sections):

                def loop(h, b, d, x=x, y=y):
                    return [
                        (b * x + dx * d, b * y + dy * d, h) for dx, dy in [(-1, -1), (1, -1), (1, 1), (-1, 1)]
                    ]

                band(k, loop(z, w, r), loop(zz, ww, rr), "wood")
                if not far:
                    for sign in (-1, 1):
                        k.tube(
                            [(x * w + r * sign, y * (w + r), z), (x * ww - rr * sign, y * (ww + rr), zz)],
                            0.096,
                            "iron",
                            4,
                        )
            if not far:
                pad(k, x * 16.4, y * 16.4, -0.56, 5.9, 5.9, 2.17, "stone")
    for h, r in [(15, 11.45), (27, 7.16), (53, 2.85)]:
        pad(k, 0, 0, h, r * 2, r * 2, 1.5, "brass_lit")
        if not far:
            k.box(
                (0, 0, h + 1.36),
                (2 * r + 0.15, 2 * r + 0.15, 1.1),
                "glass",
                tiles={f: ("rail", 2, 1) for f in "nsew"},
            )
    for i in range(4):
        a = i * pi / 2

        def pos(width, d, z, a=a):
            return (width * cos(a) - d * sin(a), width * sin(a) + d * cos(a), z)

        path = [
            pos(13.58 * cos(j * pi / 8), -13.43 + 4.17 * sin(j * pi / 8), 7 + 7.85 * sin(j * pi / 8))
            for j in range(9)
        ]
        if far:
            path = path[::2]
        k.tube(path, 0.68, "wood", 3 if far else 5)
        if far:
            for j in (2, 3):
                z, w, _ = sections[j]
                zz, ww, _ = sections[j + 1]
                for sign in (-1, 1):
                    k.face(
                        [
                            pos(w * sign - 0.71, w, z),
                            pos(w * sign + 0.71, w, z),
                            pos(-ww * sign + 0.51, ww, zz),
                            pos(-ww * sign - 0.51, ww, zz),
                        ][::-1],
                        "wood",
                    )
        else:
            for j in range(2, 6):
                z, w, _ = sections[j]
                zz, ww, _ = sections[j + 1]
                for s in (-1, 1):
                    k.tube([pos(w * s, w, z), pos(-ww * s, ww, zz)], 0.166, "brass_lit", 4)
    k.cyl((0, 0, 55), 1.17, 7.5, "gold", segs=5, r2=0.12)


def fountain(k, far):
    n = 10 if far else 16
    for z, r, h, top, tint in [
        (0, 21, 1.7, 21, "cream"),
        (1.6, 20, 1.2, 19, "aqua"),
        (2.6, 9, 4.3, 4, "biscuit"),
        (6.9, 5, 0.92, 8, "white"),
        (7.8, 7.6, 0.52, 7.2, "aqua"),
        (8.2, 1.4, 9.8, 0.54, "brass"),
    ]:
        k.cyl((0, 0, z), r, h, tint, segs=n, r2=top)
    if not far:
        for i in range(10):
            a = tau * i / 10
            water = [
                ((5 + 2 * u) * cos(a), (5 + 2 * u) * sin(a), 8 + 2.65 * u - 0.585 * u * u) for u in range(7)
            ]
            k.tube(water, 0.235, "cyan", 4)
    k.sphere((0, 0, 18.34), 1.48, "lamp", segs=7, rings=4)


def obelisk(k, far):
    pad(k, 0, 0, -0.39, 7.8, 7.8, 3.6, "stone")
    pad(k, 0, 0, 3.21, 6.7, 6.7, 2.0, "brass")
    roof(k, 0, 0, 5.21, 4.7, 4.7, 20, 0.57, "cream")
    roof(k, 0, 0, 25.21, 2.7, 2.7, 2.74, 0.03, "yellow")
    if not far:
        for i in range(3):
            pad(k, 0, 0, 0.23 + 0.47 * i, 11 - i, 11 - i, 0.49, "white")


def cafe(k, far):
    if far:
        facade(k, 0, 0, 0, 17, 9, 14, "stone_window", 3, 3)
        roof(k, 0, 0, 14, 18, 10, 2.6, 0.67, "lead")
        return
    shop(k, "paris", 0)
    for i in (-1, 0, 1):
        x = i * 5.4
        k.cyl((x, -7, 0), 0.21, 3.7, "brass", segs=5)
        k.cyl((x, -7, 0.89), 1.23, 0.19, "cream", segs=9)
        for j in range(10):
            ds = (j * tau / 10, (j + 1) * tau / 10)
            cap = [(x, -7, 4.45)] + [(x + 2.21 * cos(a), -7 + 2.21 * sin(a), 3.31) for a in ds]
            k.face(cap, "red" if j % 2 else "white")
            k.face(cap[::-1], "cream")
        for d in (-1, 1):
            pad(k, x + d * 1.63, -7, 0, 1.18, 0.98, 0.56, "iron")


def tower(k, far):
    # Twin limestone bridge towers stand outside the traffic and promenade.
    for s in (-1, 1):
        x = s * 15.35
        pad(k, x, 0, -5, 9.2, 17, 14.93, "stone")
        for y in (-5.8, 5.8):
            pad(k, x, y, 9.9, 7.0, 5, 25, "cream")
            k.box(
                (x, y, 23),
                (6.76, 5.17, 19),
                "cream",
                tiles={f: ("tracery", 1 if far else 2, 1 if far else 4) for f in "ns"},
            )
            roof(k, x, y, 35, 7.43, 5.77, 7, 0.12, "lead")
            if not far:
                for dx in (-3.24, 3.24):
                    pad(k, x + dx, y, 10, 0.97, 5.75, 26.48, "white")
                    roof(k, x + dx, y, 36.45, 1.43, 1.84, 4.2, 0.04, "brass_lit")
        pad(k, x, 0, 10, 6.4, 9, 23, "biscuit")
        for z in (11, 18, 33):
            pad(k, x, 0, z, 7.89, 16.91, 0.72, "brass")
    if far:
        arch(k, 11.92, 1.22, 20, 28.5, 29.5, "sand", True)
    for sign in (-1, 1):
        k.box(
            (0, 5.81 * sign, 30.8),
            (26, 2.9, 3.1),
            "pier",
            bottom=True,
            tiles={"n": ("rail", 2 if far else 5, 1), "s": ("rail", 2 if far else 5, 1)},
        )
        if not far:
            arch(k, 11.92, 1.22, 20, 28.5, 29.5, "sand", False, at=sign * 5.81)
            for x in (-10, 10):
                k.tube([(x, sign * 5.81, 22), (x, sign * 5.81, 29.3)], 0.27, "pier", 5)


def links(k, far):
    # Two long, genuinely suspended chains return to the banks. The central
    # crossing is open below the upper walks for the two moving bridge leaves.
    for x in (-13.75, 13.75):
        pad(k, x, 0, 29.11, 2.52, 108, 2.98, "pier")
        if not far:
            for i in range(14):
                y = i * 7.68 - 53.8
                for s in (-1, 1):
                    k.tube([(x - s * 1.3, y, 29.11), (x - s * 1.3, y + 7.68, 32.09)], 0.147, "chalk", 4)
            pad(k, x, 0, 32.1, 2.81, 110, 0.55, "white")
        for s in (-1, 1):
            pts = [(x, s * (56 + i * 7.9), 11.54 + 19.8 * (1 - i / 8) ** 2) for i in range(9)]
            k.tube(pts[::2] if far else pts, 0.57, "pier", 4)
            if not far:
                for pt in pts[1:-1]:
                    k.tube([(x, pt[1], 8.6), pt], 0.122, "white", 4)


def ben(k, far):
    # Gold clock tower over a row of perpendicular Gothic windows.
    for z, w, h in [(0, 11, 5), (5, 8.9, 9), (14, 8.3, 6.0)]:
        facade(k, 0, 0, z, w, w, h, "tracery", 2 if far else 4, 2, "gold")
        pad(k, 0, 0, z, w + 0.63, w + 0.63, 0.48, "brass")
    pad(k, 0, 0, 20, 7.36, 7.36, 7.75, "gold")
    for i in range(4):
        clock_face(k, i * pi / 2, far)
    for z in (19.37, 27.15):
        pad(k, 0, 0, z, 9.36, 9.36, 0.86, "brass_lit")
    roof(k, 0, 0, 27.99, 9.42, 9.42, 6.4, 0.47, "lead")
    facade(k, 0, 0, 34.39, 4.41, 4.41, 3.12, "tracery", 2, 1)
    roof(k, 0, 0, 37.51, 4.83, 4.83, 6.48, 0.045, "lead")
    if not far:
        for x in (-3.9, 3.9):
            for y in (-3.9, 3.9):
                pad(k, x, y, 4, 0.72, 0.72, 25.66, "brass_lit")
                roof(k, x, y, 29.6, 1.33, 1.33, 3.4, 0.02, "gold")
        k.cyl((0, 0, 43.9), 0.23, 2.67, "brass_lit", segs=6)
        k.sphere((0, 0, 46.5), 0.39, "gold", segs=6, rings=4)


def bus(k, far):
    pad(k, 0, 0, 0.33, 3.24, 10.49, 1.13, "bus_red")
    for z in (1.4, 3.09):
        facade(k, 0, 0, z, 3.22, 10.43, 1.69, "coach", 2, 1, "bus_red")
    roof(k, 0, 0, 4.75, 3.32, 10.64, 0.33, 0.9, "bus_red")
    k.board((0, -5.31, 2.96), 2.96, 0.63, 0.24, "shop3", ramp="prussian", both=False)
    for x in (-1.54, 1.54):
        for y in (-3.16, 3.25):
            if not far:
                k.tube([(x * 0.76, y, 0.59), (x * 1.1, y, 0.59)], 0.59, "black", 10)
                k.tube([(x * 1.08, y, 0.59), (x * 1.12, y, 0.59)], 0.30, "silver", 8)
            else:
                pad(k, x, y, 0, 0.29, 1.12, 0.77, "black")
    for x in (-1.1, 1.1):
        pad(k, x, -5.3, 0.67, 0.45, 0.24, 0.34, "lamp")


def wheel(k, far):
    count = 16 if far else 28
    outer = [(26 * cos(tau * i / count), 0, 29 + 26 * sin(tau * i / count)) for i in range(count)]
    k.tube(outer + [outer[0]], 0.65, "chalk", 4)
    if not far:
        k.tube(
            [(x * 0.944, y + 0.83, 29 + (z - 29) * 0.944) for x, y, z in outer + [outer[0]]], 0.47, "gold", 4
        )
    for j, p in enumerate(outer):
        if not far or j % 3 == 0:
            k.tube([(0, 0, 29), p], 0.081, "silver", 3)
        if not far or j % 2 == 0:
            k.box(p, (2.84, 2.5, 1.96), "brass_lit", tiles={"s": ("coach", 1, 1)}, bottom=True)
    for s in (-1, 1):
        k.tube([(11 * s, 2, 0), (0, 2, 29)], 1.26, "white", 5)
    k.tube([(0, -2, 29), (0, 4, 29)], 2.47, "brass", 8)


def terminal(k, far):
    facade(k, 0, 0, 0, 38, 14, 15.9, "night", 5 if far else 9, 3 if far else 5)
    roof(k, 0, 0, 15.9, 39, 14.8, 4.37, 0.76, "prussian")
    k.board((0, -7.2, 14.31), 20, 2, 0.6, "shop2", ramp="brass", both=False)
    if not far:
        for i in range(-3, 4):
            pad(k, i * 5.5, -8, 0, 0.85, 2, 13.86, "biscuit")
        pad(k, 0, -7, 13.65, 38, 4, 0.84, "brass")


def casino(k, far):
    # Magnificent entrance above the stone retaining wall of the switchback.
    facade(k, 0, 0, -25.5, 48, 18, 25, "stone_window", 3 if far else 8, 1 if far else 5)
    pad(k, 0, 0, -1.3, 49, 19, 1.2, "brass")
    facade(k, 0, 0, -0.5, 48, 18, 14.5, "stone_window", 5 if far else 11, 2 if far else 4)
    pad(k, 0, 0, 13.93, 49.6, 19.1, 0.78, "white")
    roof(k, 0, 0, 14.7, 49, 19, 5.5, 0.68, "copper")
    for s in (-1, 1):
        x = s * 14.31
        k.cyl((x, -9, 0), 4.91, 18, "chalk", segs=8)
        k.cyl((x, -9, 18), 5.43, 1.32, "brass", segs=8)
        k.sphere((x, -9, 19.3), 4.76, "copper", segs=7 if far else 12, rings=4 if far else 8)
        k.cyl((x, -9, 23.92), 0.51, 3.49, "gold", segs=5, r2=0.069)
        if not far:
            for h in (2.3, 7.27, 12.25):
                band(
                    k,
                    [(X + x, Y - 9, Z) for X, Y, Z in ring(8, h, 4.93)],
                    [(X + x, Y - 9, Z) for X, Y, Z in ring(8, h + 3.7, 4.93)],
                    "gold",
                    "stone_lit",
                )
    if not far:
        for x in (-8, -5.2, 5.2, 8):
            k.cyl((x, -11.84, 0), 0.69, 12.33, "cream", segs=7)
        pad(k, 0, -10.16, 12, 18.69, 7.1, 0.86, "gold")
        k.prism_y([(-8.84, 12.86), (8.84, 12.86), (0, 17.87)], -13.56, -9.3, "cream")
        k.board((0, -13, 11), 11.4, 2.3, 1.2, "shop5", ramp="brass", both=False)


def hotel(k, far):
    # The hairpin wraps tightly around this terraced seaside hotel.
    facade(k, 0, 0, -0.4, 35.15, 14.4, 26.4, "riviera", 5 if far else 10, 3 if far else 7)
    facade(k, 0, 0, 26, 32.62, 13, 13.3, "stone_lit", 5 if far else 10, 2 if far else 4)
    roof(k, 0, 0, 39.3, 33.16, 13.8, 3.87, 0.73, "terracotta")
    for z in (25.4, 39.18) if far else (3, 12, 24.91, 29.4, 32.8, 36.1, 39.18):
        k.box((0, 0, z), (36.4, 15.26, 0.68), "white", bottom=True)
        if not far:
            for s in (-1, 1):
                k.quad_tile(
                    (-17, s * 7.69, z),
                    (17, s * 7.69, z),
                    (17, s * 7.69, z + 1.35),
                    (-17, s * 7.69, z + 1.35),
                    "rail",
                    7,
                )
    if not far:
        for s in (-1, 1):
            k.board((0, s * 7.48, 36.9), 17, 3.9, 0.92, "shop1", ramp="brass")
        for x in (-11, 0, 11):
            pad(k, x, 0, 40, 4, 5, 3.7, "cream")
            roof(k, x, 0, 43.7, 4.8, 5.8, 2.8, 0.26, "terracotta")


def tunnel(k, far):
    # A 25.6 m clear portal shared by both detail levels. Roof and walls
    # have inward faces too, so the shell is solid from the driving view.
    k.box((0, 0, 11.18), (33.6, 98, 3.5), "lead", bottom=True)
    for s in (-1, 1):
        k.box((14.65 * s, 0, 1.25), (3.7, 98, 17.5), "iron", bottom=True)
        pad(k, 14.2 * s, 0, 12.93, 1.1, 98, 0.99, "white")
        pad(k, 12.65 * s, 0, 2, 0.39, 98, 0.382, "aqua")
        k.box((7.4 * s, 0, 9.37), (0.323, 98, 0.39), "lamp", bottom=True)
        at = s * 48.12
        arch(k, 12.79, 0.88, 6.85, 9.23, 9.44, "chalk", far, at)
        k.board((0, at, 10.9), 8.3, 1.97, 2.24, "shop4", ramp="brass")
        if not far:
            for i in range(-6, 7):
                pad(k, 12.64 * s, i * 7.78, -0.2, 0.61, 0.64, 8.09, "stone")
                k.box((12.28 * s, i * 7.78, 5.59), (0.29, 0.8, 2.1), "lamp")
                k.box((6.4 * s, i * 7.78, 9.18), (1.23, 1.28, 0.46), "lamp", bottom=True)


def yacht(k, far):
    # Tapered bow, chine and rail surround a raised teak deck.
    def outline(z, width, length):
        return [
            (x * width, y * length, z)
            for x, y in [
                (0, -1),
                (0.65, -0.78),
                (1, -0.29),
                (0.95, 0.83),
                (0.74, 1),
                (-0.74, 1),
                (-0.95, 0.83),
                (-1, -0.29),
                (-0.65, -0.78),
            ]
        ]

    keel = outline(-2.8, 3.61, 13.68)
    waist = outline(0.8, 5.16, 15.62)
    rail = outline(3.36, 5.83, 16.46)
    band(k, keel, waist, "prussian")
    band(k, waist, rail, "pure")
    k.face(rail, "brass")
    k.box((0, 1.21, 4.46), (9.33, 17, 2.2), "white", tiles={f: ("curtain_b", 2, 1) for f in "nsew"})
    pad(k, 0, 1.26, 5.51, 9.81, 18.22, 0.47, "pure")
    k.box((0, 2.4, 6.72), (6.42, 10.19, 1.69), "silver", tiles={f: ("curtain_a", 2, 1) for f in "nsew"})
    pad(k, 0, 2.4, 7.51, 7.02, 11, 0.38, "white")
    k.cyl((0, 2, 7.8), 0.34, 7.3, "white", segs=6, r2=0.104)
    # One coloured boot stripe follows the waterline.
    band(k, outline(0.91, 5.26, 15.71), outline(1.28, 5.36, 15.9), "pier")
    if not far:
        k.tube([(x, y, z + 0.61) for x, y, z in rail + [rail[0]]], 0.097, "white", 5)
        for x, y, z in rail:
            k.tube([(x, y, z), (x, y, z + 0.61)], 0.084, "white", 4)
        for s in (-1, 1):
            k.sphere((s * 1.6, 4, 8.5), 0.76, "pure", segs=7, rings=4)
            for i in range(5):
                pad(k, s * (5.34 - i * 0.04), i * 3 - 3, 1.47, 0.41, 1.57, 0.59, "glass")
        k.box((0, 2, 13.82), (4.55, 0.23, 0.32), "white")
        k.box((0, 3.19, 14.53), (0.094, 2.35, 1.12), "red")


def deck(k, far):
    facade(k, 0, 0, -0.4, 28, 11.5, 16.1, "riviera", 5 if far else 8, 2 if far else 4)
    roof(k, 0, 0, 15.7, 29, 12.6, 2.2, 0.68, "terracotta")
    for y in (-6.5, 6.5):
        k.box((0, y, 7.95), (29, 1.81, 0.66), "cream")
        k.quad_tile((-14, y, 8.4), (14, y, 8.4), (14, y, 10.2), (-14, y, 10.2), "rail", 5)
        if not far:
            for x in (-12, -7, -2, 2, 7, 12):
                k.cyl((x, y, 0), 0.56, 8.2, "white", segs=6)


def terrace(k, far):
    for i, (x, y, z, width, depth, height) in enumerate(
        [(-12, 1, -1, 14, 12, 38.1), (11, 1, -1, 13, 12, 29.2), (0, -0.74, -1, 14, 14, 50.1)]
    ):
        facade(
            k,
            x,
            y,
            z,
            width,
            depth,
            height,
            "stone_window" if i == 2 else "riviera",
            2 if far else 4,
            4 if far else 9,
        )
        roof(k, x, y, z + height, width + 0.7, depth + 0.7, 2.3, 0.73, "terracotta")
        if not far:
            for j in range(3):
                k.box((x, y, z + height - 4 * j), (width + 0.7, depth + 0.7, 0.7), "chalk", bottom=True)


def quay(k, far):
    # Mooring platform with a solid-faced railway arcade, brick towers and a
    # low projecting terrace. Its top aligns with the far-bank promenade.
    pad(k, 0, 0, -3, 54, 14, 4.2, "iron")
    facade(k, 0, 0, 1.2, 50, 11, 7.4, "night", 7 if far else 12, 1 if far else 2)
    pad(k, 0, 0, 8.6, 52, 12, 0.58, "brass")
    for x in (-17, 17):
        facade(k, x, 0, 9, 9, 10.9, 8.2, "brick_lit", 2, 2)
        roof(k, x, 0, 17, 10, 11, 3, 0.69, "prussian")
    if not far:
        for j in range(-4, 5):
            pad(k, j * 5.64, -5.88, 0.89, 0.65, 1.32, 8.45, "cream")
        for s in (-1, 1):
            k.cyl((s * 18, 0, 19.13), 0.92, 7.1, "brick", segs=7, r2=0.64)


HEROES = {
    "paris_arc": (triumph, 45, 14),
    "paris_eiffel": (iron_tower, 38, 38),
    "paris_fountain": (fountain, 42, 42),
    "paris_obelisk": (obelisk, 12, 12),
    "paris_cafe": (cafe, 17, 20),
    "london_tower": (tower, 42, 18),
    "london_links": (links, 32, 241),
    "london_ben": (ben, 11, 11),
    "london_bus": (bus, 3.5, 11),
    "london_wheel": (wheel, 56, 8),
    "london_terminal": (terminal, 39, 19),
    "monaco_casino": (casino, 50, 28),
    "monaco_hotel": (hotel, 37, 16),
    "monaco_tunnel": (tunnel, 34, 98),
    "monaco_yacht": (yacht, 12, 33),
    "monaco_deck": (deck, 29, 15),
    "monaco_spa": (terrace, 39, 17),
    "london_quay": (quay, 54, 15),
}


def main(out):
    out.mkdir(exist_ok=True, parents=True)
    m.write_png_rgba(str(out / "palette.png"), palette())
    manifest = [
        'id = "kit_euro_classic"',
        'name = "European Boulevards and Harbours"',
        'name_zh = "欧陆石砌与海港"',
        'palette = "palette.png"',
    ]

    def save(name, role, w, d, fn, far=False):
        L.reset()
        image = bpy.data.images.load(str(out / "palette.png"))
        material = L.tex_mat("Mat_Kit", image, roughness=0.55)
        k = m.Kit(10)
        fn(k)
        k.finish(name, material)
        tris = L.tri_count()
        if far:
            name += "_far"
        else:
            manifest.extend(
                [
                    "",
                    "[[blocks]]",
                    f'id = "{name}"',
                    f'role = "{role}"',
                    f'glb = "{name}.glb"',
                    "weight = 1",
                    f"footprint = [{float(w)}, {float(d)}]",
                ]
            )
        print("EURO", name, tris, flush=True)
        assert tris <= (340 if far else 1400), name
        L.export_glb(str(out / (name + ".glb")))

    save("london_leaf", "structure", 16, 14, leaf)
    save("coin", "pickup", 0.9, 0.9, m.build_coin)
    save("checkpoint_arch", "checkpoint", 18, 1.6, m.build_checkpoint_arch)
    save("streetlamp_tree", "prop", 2.4, 2.3, m.build_streetlamp_tree)
    for city in DISTRICTS:
        save(city + "_lamp", "prop", 2.4, 2.5, lambda k, city=city: lamp(k, city))
        for i in range(3):
            save(
                city + "_street_" + str(i),
                "roadside",
                16 + i * 0.24,
                9,
                lambda k, city=city, i=i: shop(k, city, i),
            )
    for name, (builder, w, d) in HEROES.items():
        for far in (False, True):
            save(name, "landmark", w, d, lambda k, builder=builder, far=far: builder(k, far), far)
    (out / "kit.toml").write_text("\n".join(manifest) + "\n", encoding="utf8")


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    main(Path(args[0]) if args else OUT)
