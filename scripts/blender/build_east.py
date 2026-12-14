"""Generate the Eastern Cup's 256px atlas and static landmark/streetscape meshes.

blender -b --factory-startup -P scripts/blender/build_east.py [-- OUTPUT_DIR]
Front faces look toward Blender -Y, exported to glTF +Z. The distant versions
use the same anchors and arch clearances as the full buildings.
"""

import math
import sys
from pathlib import Path

import bpy
import numpy as np

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_metro_kit as m
import cclib as L

KIT = Path(L.ASSETS) / "buildings" / "kit_east_heritage"
OUT = Path(sys.argv[sys.argv.index("--") + 1]).resolve() if "--" in sys.argv else KIT


def palette():
    # Keep the ground-level shop, glass, race furniture and ramp UVs intact.
    # Replace the ferry billboard and the three unused arcade-house windows.
    for name, color in (
        ("ochre", "#CF8422"),
        ("amber", "#F4B42B"),
        ("canary", "#FEDA48"),
        ("pale", "#FFEA80"),
        ("moss", "#ADAE36"),
        ("trunk", "#624230"),
        ("jade", "#1A6862"),
        ("vermilion", "#A42923"),
        ("silk", "#FF5921"),
    ):
        if name not in m.R:
            m.R[name] = len(m.RAMPS)
            m.RAMPS.append(color)
    image = m.make_palette()

    def rect(x, y, w, h, ink):
        image[y : y + h, x : x + w, :3] = m.srgb(ink)

    for i, (key, frame, fill) in enumerate(
        [
            ("lattice", "#72322A", "#FFD689"),
            ("lanterns", "#5F261F", "#FFAB43"),
            ("brickwork", "#414F5E", "#77838D"),
        ]
    ):
        x = 32 * i
        m.tile(key, x, 64, 32, 32)
        rect(x, 64, 32, 32, frame)
        if i == 2:
            for row in range(6):
                for col in range(3):
                    a = x + col * 15 + (row % 2) * 7 - 6
                    rect(max(x, a), 66 + row * 5, min(a + 14, x + 32) - max(a, x), 4, fill)
        else:
            rect(x + 2, 66, 28, 28, "#A5482D")
            rect(x + 4, 67, 24, 24, fill)
            for j in range(3):
                rect(x + 4 + j * 8, 67, 2, 24, frame)
                rect(x + 3, 71 + j * 8, 26, 2, frame)
            rect(x + 4, 68, 24, 1, "#FFF7C9")
            rect(x + 2, 89, 28, 3, "#DE8E43")
            rect(x, 94, 32, 2, "#392835")

    for key, x, y in (("tiles", 0, 160), ("screen", 32, 160), ("coach", 64, 160)):
        m.tile(key, x, y, 32, 32)
        rect(x, y, 32, 32, "#243747")
    for col in range(4):
        x = col * 8
        rect(x + 1, 161, 6, 30, "#526877")
        rect(x + 1, 161, 1, 30, "#95A7A9")
        for j in range(3):
            rect(x + 1, 169 + 10 * j, 6, 1, "#334754")
        rect(x + 33, 162, 6, 21, "#FAD285")
        rect(x + 34, 165, 3, 16, "#FFEFB5")
    rect(32, 185, 32, 2, "#D25928")
    rect(64, 160, 32, 32, "#E3EFE9")
    rect(64, 164, 32, 16, "#1E3E57")
    rect(64, 182, 32, 4, "#0B87C0")
    for i in range(3):
        rect(66 + i * 10, 166, 8, 11, "#699DAC")
        rect(66 + i * 10, 166, 8, 2, "#B5EAE8")

    for i, (txt, key) in enumerate(
        [
            ("京华", "capital"),
            ("长安", "axis"),
            ("江畔", "quay"),
            ("鼓楼", "drum"),
            ("茶社", "tea"),
            ("山城", "hill"),
            ("火锅", "hotpot"),
            ("洪崖洞", "cliff"),
        ]
    ):
        x, y = (96, 160 + i * 16) if i < 2 else ((i - 2) % 4 * 32, 192 + (i - 2) // 4 * 16)
        m.tile(key, x, y, 32, 16)
        rect(x, y, 32, 16, "#DEAC4E")
        rect(x + 1, y + 1, 30, 14, "#8B191C" if i in (0, 5, 6) else "#103F47")
        L.stamp(image, L.text_coverage(txt, 64, bold=0.6), x + 3, y + 2, m.srgb("#FFF0B5"), fit=(26, 12))
    m.tile("grate", 64, 208, 32, 16)
    rect(64, 208, 32, 16, "#465358")
    for x in range(66, 95, 3):
        rect(x, 209, 2, 14, "#272C34")
    rect(65, 215, 30, 1, "#AFACA5")
    m.tile("knot", 96, 208, 32, 16)
    rect(96, 208, 32, 16, "#885136")
    rect(97, 209, 30, 14, "#205753")
    for x in range(100, 128, 8):
        for i in range(4):
            for s in [-1, 1]:
                rect(x + s * i, 212 + i, 1, 2, "#E5B951")
                rect(x + s * i, 218 - i, 1, 2, "#E5B951")
    for x, key, txt in ((0, "sign_bank", "都市银行"), (64, "sign_mall", "星光广场")):
        rect(x, 224, 64, 16, "#194155")
        L.stamp(image, L.text_coverage(txt, 64, bold=0.65), x + 4, 226, m.srgb("#FCE4AC"), fit=(56, 12))
    return (np.clip(image, 0, 1) * 255 + 0.5).astype(np.uint8)


def eave(k, x, y, z, w, d, rise, gold=False, far=False):
    """A swept hip roof. Curved eaves turn up at each of the four corners."""
    mat = "amber" if gold else "iron"
    w, d = w * 0.5, d * 0.5
    corners = [(-w, -d), (w, -d), (w, d), (-w, d)]
    # Hip seams connect the corners to a short ridge across the crown.
    for (a, b), (c, h) in zip(corners, corners[1:] + corners[:1]):

        def at(t, inner, a=a, b=b, c=c, h=h):
            xx = a + (c - a) * t
            yy = b + (h - b) * t
            if inner:
                return x + 0.63 * xx, y + 0.13 * yy, z + rise
            return x + xx, y + yy, z + rise * (0.39 if not far else 0.12) * abs(2 * t - 1) ** 3

        count = 1 if far else 4
        for j in range(count):
            t, u = j / count, (j + 1) / count
            a0, b0, b1, a1 = at(t, False), at(u, False), at(u, True), at(t, True)
            if gold or far:
                k.face([a0, b0, b1, a1], mat)
            else:
                k.quad_tile(a0, b0, b1, a1, "tiles")
            if not far:
                k.face(
                    [(a0[0], a0[1], a0[2] - 0.22), (b0[0], b0[1], b0[2] - 0.22), b0, a0],
                    "jade" if gold else "slate",
                    shade=0.88,
                )

                # Return the upturned tips to the soffit without a sky gap.
                def underside(p):
                    return x + (p[0] - x) * 0.82, y + (p[1] - y) * 0.82, z - 0.18

                k.face(
                    [(b0[0], b0[1], b0[2] - 0.22), (a0[0], a0[1], a0[2] - 0.22), underside(a0), underside(b0)],
                    "bark",
                    shade=0.18,
                )
    k.box((x, y, z + rise), (w * 1.30, d * 0.28, 0.28), mat, bottom=True)
    k.box((x, y, z - 0.18), (w * 1.85, d * 1.85, 0.32), "bark", bottom=True)
    if not far:
        for s in (-1, 1):
            k.cyl((x + s * 0.63 * w, y, z + rise), 0.19, 0.64, "gold", segs=5, r2=0.07)


def light(k, x, y, z, r=0.37):
    k.cyl((x, y, z - r * 0.81), r, r * 1.62, "silk", segs=5, top=False, bottom=True, shade=1)
    k.cyl((x, y, z - r * 1.31), r * 0.25, r * 0.5, "yellow", segs=3, top=False, shade=1)


def street(k, name):
    hill = name.startswith("cq")
    wall = name == "bj_palace_wall"
    floors = {
        "cq_terraces": 6,
        "cq_balcony": 7,
        "cq_teahouse": 3,
        "bj_courtyard": 1,
        "bj_market": 2,
        "bj_palace_wall": 1,
    }[name]
    width, depth = (18, 4) if wall else (15, 7)
    z = 4 * floors
    base = "vermilion" if wall else "bark" if hill else "stone"
    win = "lanterns" if hill else "lattice"
    side = "brickwork" if not hill else "screen"
    k.box(
        (0, 0, z * 0.5 - 0.5),
        (width, depth, z + 1),
        base,
        top=False,
        tiles={} if wall else {"s": (win, 4, floors), "w": (side, 2, floors), "e": (side, 2, floors)},
    )
    k.box((0, 0, 0.22), (width + 0.3, depth + 0.3, 2.08), "conc_mid", tiles={"s": ("brickwork", 5, 1)})
    eave(k, 0, 0, z + 0.26, width + 1, depth + 1.8, 1.6, wall, far=floors > 3)
    sy = -depth / 2
    if wall:
        k.box((0, sy - 0.32, 1.7), (3.4, 0.65, 3.4), "bark", tiles={"s": ("lattice", 1, 1)})
    else:
        k.box((0, sy - 0.14, 1.98), (6, 0.34, 3.80), "wood", tiles={"s": ("shop_b", 1, 1)})
    for x in (-6, -3.1, 3.1, 6):
        k.box((x, sy - 0.25, z / 2), (0.32, 0.38, z), "awning_vermilion" if hill else "bark", top=False)
    for level in range(1, floors):
        k.box((0, sy - 0.38, level * 4), (15, 1.38, 0.28), "iron", sides="sew", bottom=True)
        if not level % 2:
            k.grid((-7, sy - 1.09), (7, sy - 1.09), level * 4, level * 4 + 0.82, 2, 1, "rail")
    sign = {
        "bj_courtyard": "tea",
        "bj_market": "capital",
        "bj_palace_wall": "axis",
        "cq_terraces": "hill",
        "cq_teahouse": "hotpot",
        "cq_balcony": "quay",
    }[name]
    k.board((0, sy - 0.59, 3.22), 3.2, 1.36, 0.28, sign, both=False)
    for x in (-3.8, 3.8):
        light(k, x, sy - 0.6, 3.07)
    if hill and floors > 3:
        k.board((6.3, sy - 0.69, 8.25), 1.62, 5.61, 0.35, "sign_rest", axis="x")
    elif not wall:
        k.box((-5.1, sy - 0.49, 1.88), (1.42, 0.98, 1.22), "wood", tiles={"s": ("shop_a", 1, 1)})
        k.box((5.1, sy - 0.46, 2.1), (1.42, 0.98, 1.64), "stone", tiles={"s": ("ac", 1, 1)})


def pavilion(k, x, y, z, w, d, floors, far):
    for f in range(floors):
        h = z + f * 6.4
        k.box(
            (x, y, h + 2.30), (w, d, 4.6), "awning_vermilion", tiles={t: ("lattice", 2 if far else 5, 1) for t in "sn"}
        )
        k.box((x, y, h + 0.09), (w + 1, d + 0.82, 0.46), "stone", bottom=True)
        if not far:
            for s in (-1, 1):
                for i in range(7):
                    k.cyl((x + (i - 3) * w / 6, y + s * d * 0.52, h + 0.2), 0.31, 4.2, "red", segs=6, top=False)
                k.box((x, y + s * d * 0.55, h + 4.3), (w + 1.0, 0.5, 0.5), "teal")
            k.box((x, y, h + 0.6), (w + 0.84, d + 0.84, 0.24), "brass", bottom=True)
        eave(k, x, y, h + 4.8, w + 4, d + 3.2, 2.7 if f == floors - 1 else 1.7, True, far)
        w *= 0.8
        d *= 0.8


def gate(k, far):
    # A vaulted span extruded front to back; the lowest point of the
    # soffit is seven metres above the gutter, and the clear span is 22.5m.
    radius = 11.25
    for side in (-1, 1):
        x = side * (radius + 7)
        k.box((x, 0, 7), (14, 10, 14), "awning_vermilion", bottom=True)
        k.box(
            (side * (radius + 7.35), 0, 1.6),
            (14.3, 10.3, 3.2),
            "stone",
            tiles={"s": ("brickwork", 3, 1), "n": ("brickwork", 3, 1)},
        )
    n = 6 if far else 14
    for i in range(n):
        a, b = (math.pi * j / n for j in (i, i + 1))
        x0, x1 = (-radius * math.cos(t) for t in (a, b))
        h0, h1 = (7 + 4.8 * math.sin(t) for t in (a, b))
        k.face([(x0, -5, h0), (x0, 5, h0), (x1, 5, h1), (x1, -5, h1)], "bark", shade=0.2)
        for s in [-1, 1]:
            back = [(x0, s * 5, h0), (x1, s * 5, h1), (x1, s * 5, 14), (x0, s * 5, 14)]
            k.face(back if s < 0 else list(reversed(back)), "awning_vermilion")
            if not far:
                lip = [(x0, s * 5.04, h0), (x1, s * 5.04, h1), (x1, s * 5.04, h1 + 0.68), (x0, s * 5.04, h0 + 0.68)]
                k.face(lip if s < 0 else list(reversed(lip)), "cream")
    k.box((0, 0, 14.1), (51, 10.8, 0.65), "stone", bottom=True)
    k.board((0, -5.18, 13.15), 5.68, 1.41, 0.22, "axis", both=False)
    pavilion(k, 0, 0, 14.6, 30, 8, 2, far)
    if not far:
        for x in [-21, -16, -12, 12, 16, 21]:
            k.box((x, -5.18, 9.6), (1.7, 0.44, 2.16), "bark", tiles={"s": ("lattice", 1, 1)})
            light(k, x, -5.32, 6.0, 0.74)


def drum(k, far):
    k.box((0, 0, 5.3), (28, 19, 10.6), "stone", tiles={d: ("brickwork", 3, 1) for d in "sn"})
    for x in (-8, 0, 8):
        k.box((x, -9.6, 4.2), (5, 0.4, 8.4), "bark", tiles={"s": ("lattice", 2, 1)})
    pavilion(k, 0, 0, 10.8, 22, 15, 2 if far else 3, far)
    k.board((0, -8.1, 13.6), 4.2, 2.2, 0.62, "drum")
    if not far:
        for i in range(-6, 7):
            k.box((i * 2.15, -9.25, 11.48), (0.36, 0.36, 1.84), "white")
        k.box((0, -9.25, 11.94), (27, 0.42, 0.4), "white")


def cctv(k, far):
    # Stylised pair of inclined diamond towers supporting a broad sky lobby.
    for s in (-1, 1):
        for i in range(1 if far else 4):

            def section(t, s=s):
                x = s * (15 - 4 * t)
                y = s * (t - 0.5) * 8
                z = t * (57 + s * 4)
                return [(x + a, y + b, z) for a, b in [(-6, -7), (6, -7), (6, 7), (-6, 7)]]

            n = 1 if far else 4
            a, b = section(i / n), section((i + 1) / n)
            for j in range(4):
                l = (j + 1) % 4
                k.quad_tile(a[j], a[l], b[l], b[j], "curtain_a", 1 if far else 2)
                if not far:
                    k.tube([a[j], b[l]], 0.34, "silver", 4)
                    k.tube([a[l], b[j]], 0.21, "glass_teal", 4)
        for x in (-6, 6):
            for y in (-7, 7):
                k.tube([(s * 15 + x, -s * 4 + y, 0), (s * 11 + x, s * 4 + y, 57 + s * 4)], 0.42, "steel_light", 4)
    for x, z, w in [(-7, 58.5, 22), (9, 62, 18)]:
        d = 22 if x < 0 else 21.3
        k.box((x, 0, z), (w, d, 12), "steel", bottom=True, tiles={d: ("curtain_b", 2, 1 if far else 2) for d in "snwe"})
        k.box((x, 0, z + 6), (w + 0.3, d + 0.4, 0.65), "silver", bottom=True)
    k.box((0, 0, 2.6), (44, 24, 5.2), "iron", tiles={"s": ("podium", 3, 1)})


def interchange(k, far):
    # Three inhabited terraces wrap the service core of the main spiral.
    k.cyl((0, 0, 0), 7.2, 49, "steel", segs=8, r2=4.6)
    n = 10 if far else 22
    for i in range(3):
        z = 13 + i * 15
        rad = 25 - i * 3
        for j in range(n):

            def section(index, z=z, i=i, rad=rad):
                a = math.tau * index / n
                return [
                    (r * math.cos(a), r * math.sin(a), z + 4 * math.sin(2 * a + i) + bias)
                    for r, bias in ((rad, 0), (rad, 1.6), (rad - 6, 1.6), (rad - 6, 0))
                ]

            a, b = section(j), section(j + 1)
            for u in range(2 if far else 4):
                v = (u + 1) % 4
                k.face([a[u], b[u], b[v], a[v]], ("gold", "steel", "conc_mid", "iron")[u])
            if not far:
                p, q = a[1], b[1]
                k.face([p, q, (q[0], q[1], q[2] + 0.7), (p[0], p[1], p[2] + 0.7)], "lamp", shade=1)
        for s in (-1, 1):
            k.box((s * (rad - 2), 0, z * 0.5), (1.6, 2.2, z), "conc_mid")
            k.box((s * (rad - 2), 0, z - 3.8), (3.3, 2.5, 0.6), "teal")
        if not far:
            for s in (-1, 1):
                k.box((0, s * (rad - 2), z * 0.5), (1.6, 2.2, z), "conc")
    k.cyl((0, 0, 49), 5, 3, "lamp", segs=8)


def metro(k, far):
    k.box((0, 0, 5), (31, 16, 10), "conc_mid", tiles={"s": ("podium", 3, 1)})
    for x in (-13, 13):
        k.box((x, 0, 15), (5, 16, 10), "stone", tiles={"s": ("curtain_b", 1, 1)})
    k.box((0, 2, 15), (21, 8, 10), "iron")
    k.box((0, 0, 32), (31, 16, 24), "stone", tiles={s: ("screen", 3 if far else 5, 2 if far else 6) for s in "swen"})
    k.box((0, 0, 44.5), (32, 17, 1.3), "slate", bottom=True)
    k.box((0, -10, 11.6), (52, 4.8, 1.5), "conc", bottom=True)
    for s in (-1, 1):
        k.box((s * 20, -10, 5.6), (1.9, 2, 11.2), "steel")
    for j in range(4):
        x = j * 11.7 - 17.55
        k.box((x, -10, 14.55), (11.3, 3.8, 4.4), "tile", tiles={"s": ("coach", 2, 1)})
        if not far:
            k.box((x, -10, 16.9), (7, 3, 0.5), "iron")
            for dx in (-3.6, 3.6):
                k.box((x + dx, -10, 12.5), (2.1, 3.5, 0.7), "rubber")
    k.board((0, -8.45, 20.2), 10.6, 3.4, 0.7, "hill")
    if not far:
        for j in range(5):
            k.box((0, -8.68, 24 + j * 4), (32, 2.2, 0.28), "steel_light", bottom=True)
            k.grid((-15, -9.8), (15, -9.8), 24 + j * 4, 25 + j * 4, 5, 1, "rail")
        k.board((-13, -8.74, 30), 4, 11, 0.72, "sign_rest")


def hongya(k, far):
    # A timber hillside rising from stilts, receding at each level. Warm
    # window screens are repeated on the side walls as well as street fronts.
    for i in range(3):
        w = 65 - 10 * i
        y = 6 * i - 6
        z = i * 11
        k.box(
            (0, y, z + 5.4),
            (w, 13, 10.8),
            "bark",
            tiles={"s": ("lanterns", 4 if far else 11, 2), "w": ("screen", 2, 2), "e": ("screen", 2, 2)},
        )
        eave(k, 0, y, z + 11.1, w + 3, 15.8, 2.2, False, far)
        if not far:
            for j in range(10):
                x = (j - 4.5) * w * 0.097
                k.box((x, y - 6.7, z + 5), (0.5, 0.5, 10.2), "awning_vermilion", top=False)
                if j in (1, 3, 6, 8):
                    light(k, x, y - 7.5, z + 9.5, 0.59)
            k.box((0, y - 6.7, z + 4.7), (w, 2.2, 0.45), "brass", bottom=True)
            k.grid((-w * 0.5, y - 7.9), (w * 0.5, y - 7.9), z + 5, z + 6.2, 10, 1, "rail")
    k.box((0, 6, 36.7), (18, 12, 6), "wood", tiles={"s": ("lattice", 4, 1)})
    eave(k, 0, 6, 40, 22, 15, 4, True, far)
    k.board((0, -1.6, 36.9), 12, 4, 0.5, "cliff")


def bell(k, far):
    """Grey masonry bell house on the low return, with an open upper arcade."""
    k.box((0, 0, 7.8), (26, 20, 15.6), "conc_mid", tiles={d: ("brickwork", 2, 2) for d in "snew"})
    for side in (-1, 1):
        k.box((0, 10.1 * side, 5.68), (7.8, 0.45, 11.36), "bark", tiles={"s" if side < 0 else "n": ("lattice", 2, 2)})
    k.box((0, 0, 16), (27, 21, 0.75), "white", bottom=True)
    for x in (-10, -5, 0, 5, 10):
        for y in (-7, 7):
            k.cyl((x, y, 16.3), 0.55, 7.7, "vermilion", segs=4 if far else 7, top=False)
    k.cyl((0, 0, 17.15), 2.48, 5.26, "brass", segs=8, r2=1.48, bottom=True)
    k.cyl((0, 0, 17.12), 2.65, 0.42, "gold", segs=8)
    eave(k, 0, 0, 24, 28, 22, 5.8, False, far)
    if not far:
        k.board((0, -7.75, 22.5), 5.4, 2.1, 0.56, "capital")
        for x in (-10, -5, 5, 10):
            light(k, x, -8.2, 20.91, 0.64)
        for s in (-1, 1):
            k.box((s * 10.1, 0, 16.85), (0.45, 18, 0.77), "white")
            k.grid((-12, s * 9.2), (12, s * 9.2), 16.3, 17.85, 5, 1, "rail")


def canopy(k, c, radius, ink, phase):
    # A faceted cluster with a serrated lower silhouette. The shaded hem
    # recedes beneath the sunlit tips on the upper half of each branch.
    x, y, z = c
    n = 8
    outer = []
    for i in range(n):
        angle = i * math.tau / n + phase
        d = radius * (1 + 0.1 * math.sin(3 * angle) + 0.12 * (i % 2))
        outer.append((x + d * math.cos(angle), y + d * 0.8 * math.sin(angle), z + (0.11 - 0.21 * (i % 2)) * radius))
    tip = (x + 0.18 * radius, y - 0.07 * radius, z + radius * 0.92)
    base = (x - 0.07 * radius, y + 0.05 * radius, z - radius * 0.72)
    uv = m.ramp_uv
    for i, a in enumerate(outer):
        b = outer[(i + 1) % n]
        k.face((a, b, tip), uvs=[uv(ink, 0.55), uv(ink, 0.63), uv(ink, 1.0)])
        k.face((b, a, base), uvs=[uv(ink, 0.60), uv(ink, 0.44), uv(ink, 0.02)])


def tree(k):
    # The lower part of each planter and standard embeds into the paving
    # so its four corners stay grounded on downhill sections.
    k.box((0, 0, -0.15), (1.8, 1.34, 1.06), "iron")
    k.box((0, 0, 0.376), (1.95, 1.48, 0.16), "stone")
    k.quad_tile((-0.77, -0.56, 0.46), (0.77, -0.56, 0.46), (0.77, 0.56, 0.46), (-0.77, 0.56, 0.46), "grate")
    k.cyl((0, 0, 0.45), 0.204, 2.26, "trunk", segs=6, r2=0.108, top=False)
    for x, y, z in [(-1.08, -0.2, 3.26), (0.87, 0.05, 3.26), (-0.22, 0.39, 4.65)]:
        k.tube([(0, 0, 1.82), (0.74 * x, 0.65 * y, z - 0.72), (x, y, z)], 0.092, "trunk", 4)
    for index, (pos, r, color) in enumerate(
        [
            ((-1.05, -0.24, 3.36), 0.84, "ochre"),
            ((0.80, 0.13, 3.21), 0.88, "moss"),
            ((-0.47, 0.62, 3.91), 1.12, "amber"),
            ((-0.18, -0.61, 3.83), 0.89, "canary"),
            ((0.63, -0.25, 4.45), 0.89, "amber"),
            ((-0.9, -0.12, 4.48), 0.81, "canary"),
            ((-0.23, 0.14, 5.01), 0.83, "pale"),
        ]
    ):
        canopy(k, pos, r, color, index * 0.617)

    # Dark timber pole and side-hung lantern with a flared cap and tassel.
    x = 2.12
    k.box((x, 0, -0.12), (0.48, 0.48, 1.46), "iron")
    k.cyl((x, 0, 0.52), 0.115, 4.48, "trunk", segs=5, r2=0.078)
    k.box((x, -0.55, 4.69), (0.16, 1.55, 0.16), "jade")
    k.tube([(x, 0, 3.93), (x, -0.74, 4.67)], 0.053, "brass", 4)
    k.cyl((x, -1.07, 4.24), 0.406, 0.3, "iron", segs=5, r2=0.095)
    k.cyl((x, -1.07, 3.53), 0.292, 0.71, "silk", segs=6, top=False, bottom=True, shade=1)
    k.cyl((x, -1.07, 3.45), 0.281, 0.11, "gold", segs=5, top=False)
    k.cyl((x, -1.07, 3.17), 0.072, 0.28, "red", segs=4, r2=0.044, top=False)


def parapet(k):
    # Tinted stone rail sections with a bronze lattice and carved finials.
    for x in (-1.75, 1.75):
        k.box((x, 0, -0.2), (0.57, 0.51, 1.29), "conc_mid")
        k.box((x, 0, 0.8), (0.36, 0.37, 0.85), "stone")
        k.cyl((x, 0, 1.2), 0.28, 0.31, "brass", segs=5, r2=0.12)
    k.box((0, 0, 0.63), (3.38, 0.27, 0.56), "iron", tiles={"s": ("knot", 3, 1), "n": ("knot", 3, 1)})
    k.box((0, 0, 1), (3.4, 0.44, 0.20), "cream", bottom=True)


def main():
    OUT.mkdir(exist_ok=True, parents=True)
    image = palette()
    m.write_png_rgba(str(OUT / "palette.png"), image)

    def save(name, builder, ao=8):
        L.reset()
        img = bpy.data.images.load(str(OUT / "palette.png"))
        mat = L.tex_mat("Mat_Kit", img, roughness=0.56)
        k = m.Kit(ao)
        builder(k)
        k.finish(name, mat)
        L.export_glb(str(OUT / (name + ".glb")))
        print("EAST", name, L.tri_count(), flush=True)

    for name, fn, ao in m.BLOCKS:
        if name in ("tower_glass_a", "tower_glass_b", "viaduct_pillar", "coin", "checkpoint_arch"):
            save(name, fn, ao)
    save("barrier_neon", parapet, 1.4)
    save("streetlamp_tree", tree, 4)
    for name in ("bj_market", "bj_courtyard", "bj_palace_wall", "cq_terraces", "cq_teahouse", "cq_balcony"):
        save(name, lambda k, name=name: street(k, name), 8)
    for name, fn in (
        ("bj_gate", gate),
        ("bj_cctv", cctv),
        ("bj_drum", drum),
        ("bj_bell", bell),
        ("cq_hongya", hongya),
        ("cq_interchange", interchange),
        ("cq_metro", metro),
    ):
        for far in (False, True):
            save(name + ("_far" if far else ""), lambda k, fn=fn, far=far: fn(k, far), 10)


if __name__ == "__main__":
    main()
