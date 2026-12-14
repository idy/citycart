"""Build the three American city districts and their street props.

Run from Blender in background mode, with an optional output assets directory.
Shared meshes stay in buildings/modern_metro. Each track supplies a compatible
palette for its local windows, lettering, weather and illuminated advertising.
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

ASSETS = Path(sys.argv[sys.argv.index("--") + 1]).resolve() if "--" in sys.argv else Path(L.ASSETS)
KIT = ASSETS / "buildings" / "modern_metro"
TRACKS = {"ny": "nyc_times", "lv": "vegas_strip", "sf": "sf_goldengate"}

# All of these coordinates stay local to the district palette. The original
# 256-square city atlas still owns the glass tiles, coins and race markings.
SIGNS = {
    "ny": ["METRO", "ON STAGE", "5TH AVE", "BROADWAY", "SLICE", "TIMES SQ", "NYC", "HOTEL", "LIVE"],
    "lv": ["ORBIT", "SHOWTIME", "MIRAGE", "VEGAS", "HOTEL", "STARDUST", "GRAND", "NIGHT", "NEON"],
    "sf": ["PIER 8", "TROLLEY", "BAY CAFE", "HARBOR", "FLORA", "GOLDEN GATE", "PACIFIC", "CABLE", "WEST"],
}


def atlas(city):
    a = m.make_palette()

    def rect(x, y, w, h, color):
        a[y : y + h, x : x + w, :3] = m.srgb(color)

    def label(text, x, y, w, h, color):
        glyph = L.text_coverage(text, 64, bold=0.65)
        L.stamp(a, glyph, x, y, m.srgb(color), fit=(w, h))

    night = city == "lv"
    if night:
        for t in ("curtain_a", "curtain_b", "curtain_c", "podium"):
            x, y, w, h = m.TILES[t]
            a[y : y + h, x : x + w, :3] *= np.array([0.56, 0.34, 0.66])
            for col in range(4):
                for row in range(4):
                    ink = ("#ED89F7", "#4C63BD", "#F9A856", "#AC67DB")[(col + 2 * row) % 4]
                    rect(x + 3 + col * 7, y + 2 + row * 8, 3, 4, ink)
    # Three storey tiles, also used for windows on bridges and stepped towers.
    for i in range(3):
        x = i * 32
        key = ["ashlar", "curved", "neon_win"][i]
        m.tile(key, x, 64, 32, 32)
        if i == 0:
            rect(x, 64, 32, 32, "#655549")
            for r in range(5):
                for c in range(3):
                    p = x + c * 14 - 6 + (r % 2) * 7
                    rect(
                        max(x, p),
                        65 + r * 6,
                        min(p + 13, x + 32) - max(p, x),
                        5,
                        ("#C7AE89", "#B59877", "#DFC49A")[(r + c) % 3],
                    )
        elif i == 1:
            rect(x, 64, 32, 32, "#FEEAD6")
            for col in (1, 11, 21):
                rect(x + col, 65, 9, 28, "#326B7F")
                rect(x + col + 1, 66, 6, 26, "#73ABC5")
                rect(x + col + 1, 66, 5, 7, "#FFDF91")
                rect(x + col, 76, 9, 2, "#F5F2DD")
            rect(x, 93, 32, 2, "#766855")
        else:
            rect(x, 64, 32, 32, "#1A2040" if night else "#384056")
            for col in range(5):
                for row in range(4):
                    ink = ("#FFCA70", "#604175", "#F47E8C", "#F9C48A", "#22365C")[(col + row * 3) % 5]
                    rect(x + col * 6 + 2, 65 + row * 8, 4, 5, ink)
            rect(x, 78, 32, 1, "#876CA5" if night else "#B9B6AC")
    # Sign dimensions match the existing metro UVs throughout.
    keys = ["sign_bank", "marquee", "sign_noodle", "sign_bund", "sign_shop", "sign_mall"]
    colors = [
        ("#15464A", "#FFF08A"),
        ("#A52231", "#FFF9D6"),
        ("#17388F", "#D2FFFF"),
        ("#1D2936", "#FFC42F"),
        ("#461949", "#FF99D9"),
        ("#FCBD31", "#2A2546"),
    ]
    if night:
        colors = [
            ("#301474", "#D1F8FF"),
            ("#871E83", "#FFF5B9"),
            ("#112656", "#75F7FF"),
            ("#922650", "#FFF7B8"),
            ("#122A5F", "#FF59BF"),
            ("#452061", "#FBD669"),
        ]
    for i, key in enumerate(keys):
        x, y, w, h = m.TILES[key]
        bg, fg = colors[i]
        rect(x, y, w, h, bg)
        label(SIGNS[city][i], x + 4, y + 2, w - 8, h - 4, fg)
        for col in range(2, w - 1, 5):
            rect(x + col, y + 1, 2, 1, fg)
            rect(x + col, y + h - 2, 2, 1, fg)
    for i, key in enumerate(["sign_tea", "sign_rest", "signal_tower"]):
        x, y, w, h = m.TILES[key]
        bg, fg = colors[i + 1]
        rect(x, y, w, h, fg)
        rect(x + 1, y + 1, w - 2, h - 2, bg)
        word = SIGNS[city][i + 6]
        stride = (h - 4) / len(word)
        for j, letter in enumerate(word):
            label(letter, x + 3, y + 2 + int(j * stride), w - 6, int(stride) - 1, fg)
    if city == "ny":
        # Art-deco sunburst, illuminated theatre sign and two offset marquees.
        yy, xx = np.mgrid[:64, :128]
        panel = a[160:224, :128, :3]
        panel[:] = m.srgb("#C81858")
        panel[(np.floor(np.arctan2(yy - 30, xx - 60) * 8 / np.pi).astype(int) % 2) == 0] = m.srgb("#FB5148")
        for d in (3, 6):
            rect(d, 160 + d, 128 - 2 * d, 64 - 2 * d, "#FFE96A" if d == 3 else "#191A43")
        label("TIMES", 13, 173, 103, 20, "#3CE7FF")
        label("SQUARE", 13, 196, 103, 16, "#FFF6DA")
        for c in range(8, 122, 6):
            for y in (164, 218):
                rect(c, y, 2, 2, "#FFFEE7")
    elif night:
        # Dedicated LED sphere tile. The seamless longitude repeats every 128
        # pixels. Rust varies the light level across the sphere at race time.
        y, x = np.mgrid[:64, :128]
        u = x * (math.tau / 128)
        band = 2.5 * np.sin(2 * u + 0.12 * y) + y * 0.16
        rgb = np.stack(
            [0.58 + 0.40 * np.cos(band), 0.47 + 0.40 * np.cos(band - 2.1), 0.66 + 0.31 * np.cos(band - 4.2)], axis=-1
        )
        rgb[::3, ::2] *= 0.67
        rgb[(11 * x + 13 * y) % 71 == 1] = [1, 0.97, 0.88]
        a[160:224, :128, :3] = rgb
    else:
        rect(0, 160, 128, 64, "#275375")
        rect(3, 163, 122, 58, "#EDAA56")
        rect(4, 164, 120, 56, "#194768")
        label("BAY", 15, 167, 98, 27, "#FEAF4B")
        label("EXPRESS", 9, 196, 109, 19, "#E6FCFF")
    # Opaque white markers and checker fields are unchanged.
    return (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)


def tube(k, points, r, ink, sides=4):
    """Low-section tubes with a shared transform for bridge and tram wires."""
    k.tube(points, r, ink, sides=sides)


def store(k, kind):
    """Brownstones and theatres share the same continuous cornice height."""
    if kind == "ny_market":
        k.box((0, 0, 6.4), (14.9, 7.98, 14.55), "brick", tiles={s: ("stone_window", 3, 3) for s in "senw"})
        k.box((0, -4.13, 2.2), (14.7, 0.32, 4.45), "bark", tiles={"s": ("shop_a", 2, 1)})
        k.box((0, -4.79, 3.95), (14.96, 1.8, 0.42), "awning_vermilion", bottom=True, tiles={"s": ("red_canvas", 3, 1)})
        k.board((0, -4.44, 5.32), 11.08, 1.94, 0.78, "sign_noodle", both=False)
        for s in (-1, 1):
            k.box((s * 6.9, -4.5, 2.17), (0.39, 0.56, 4.72), "cream")
            k.box((s * 4.71, -4.97, 0.69), (3.6, 1.17, 1.38), "wood", tiles={"s": ("rail", 1, 1)})
            for j in range(3):
                k.sphere((4.71 * s + j - 1, -4.98, 1.37), 0.52, "leaf" if j % 2 else "orange", segs=5, rings=3)
        k.box((0, 0, 13.7), (15.41, 8.28, 0.56), "iron", bottom=True)
        return
    high = kind == "ny_stage"
    levels = 5 if high else 4
    height = 4 + levels * 3.1
    k.box((0, 0, 1.5), (15, 8, 5), "iron", tiles={"s": ("shop_a", 2, 1), "e": ("shop_b", 1, 1), "w": ("shop_b", 1, 1)})
    pane = "neon_win" if high else "brick_lit"
    k.box(
        (0, 0, 4 + levels * 1.55),
        (15, 8, levels * 3.1),
        "brick",
        tiles={"s": (pane, 3, levels), "w": (pane, 2, levels), "e": (pane, 2, levels)},
    )
    k.box((0, 0, height + 0.15), (15.6, 8.7, 0.56), "cream", bottom=True)
    k.box((0, 0, height + 0.55), (15.8, 9.1, 0.3), "iron", bottom=True)
    for s in [-1, 1]:
        k.box((s * 7.36, -4.16, height / 2), (0.40, 0.44, height), "stone", top=False)
    if high:
        k.board((0, -4.78, 4.25), 14, 2, 1.8, "marquee", both=False)
        k.board((5.96, -5.29, 10), 3.35, 10, 0.65, "signal_tower", axis="x")
        for s in [-1, 1]:
            k.box((s * 5.18, -4.68, 1.8), (0.3, 0.33, 4), "gold", top=False)
        k.board((-0.89, -4.17, 10), 10, 6, 0.45, "billboard", both=False)
        k.box((0, 0, height + 1.42), (7, 4, 1.68), "steel")
    else:
        # Zigzagging fire escape and the elevated slatted water tank.
        for i in range(3):
            z = 5.2 + 3.1 * i
            k.box((-1, -4.46, z), (5.24, 1.0, 0.18), "iron", bottom=True)
            k.grid((-3.62, -4.99), (1.62, -4.99), z, z + 0.93, 2, 1, "rail")
            d = 1 if i % 2 else -1
            tube(k, [(-1 + 2 * d, -4.87, z), (-1 - 2 * d, -4.87, z + 3.1)], 0.15, "steel")
        k.board((3, -4.17, 3.55), 7.8, 1.12, 0.4, "sign_shop", both=False)
        k.cyl((-4, 0, height + 0.6), 1.27, 1.55, "iron", segs=6, top=False)
        k.cyl((-4, 0, height + 2.12), 1.72, 3.4, "wood", segs=8)
        k.cyl((-4, 0, height + 5.48), 1.88, 0.91, "steel", segs=8, r2=0.12)


def taxi(k):
    """Kerbside yellow cab with a checker stripe and a roof light."""
    k.box((0, 0, 0.34), (3.55, 1.61, 0.48), "iron", bottom=True)
    k.box((0, 0, 0.73), (3.71, 1.61, 0.62), "yellow")
    k.box((0, 0, 0.85), (3.72, 1.62, 0.21), "black", tiles={"s": ("checker", 2, 1), "n": ("checker", 2, 1)})
    k.box((-0.12, 0, 1.35), (2.26, 1.42, 0.71), "glass")
    k.box((-0.12, 0, 1.7), (2.33, 1.48, 0.13), "yellow")
    k.box((0, 0, 1.86), (0.7, 0.4, 0.24), "lamp")
    for x in (-1.23, 1.23):
        for s in (-1, 1):
            k.box((x, s * 0.8, 0.33), (0.67, 0.11, 0.66), "rubber")
            k.box((x, s * 0.87, 0.33), (0.31, 0.04, 0.3), "silver", sides="sn", top=False)
    for x in (-1.22, 0, 0.98):
        k.box((x, 0, 1.35), (0.079, 1.46, 0.63), "yellow", top=False)
    for s in (-1, 1):
        k.box((1.86, s * 0.52, 0.79), (0.12, 0.40, 0.27), "lamp", top=False)
        k.box((-1.86, s * 0.53, 0.84), (0.12, 0.38, 0.20), "red", top=False)


def vault(k, half, spring, peak, depth, ink, far, trim):
    """Through opening with a continuous soffit and an inset band of voussoirs."""
    n = 6 if far else 16

    def edge(i):
        a = math.pi * i / n
        return -half * math.cos(a), spring + (peak - spring) * math.sin(a)

    for j in range(n):
        x, z = edge(j)
        q, h = edge(j + 1)
        k.face([(x, -depth, z), (x, depth, z), (q, depth, h), (q, -depth, h)], "iron", shade=0.14)
        for s in [-1, 1]:
            y = s * depth
            face = [(x, y, z), (q, y, h), (q, y, peak + 1.48), (x, y, peak + 1.48)]
            k.face(face if s < 0 else face[::-1], ink)
            if not far:
                y += s * 0.052
                band = [(x, y, z), (q, y, h), (q, y, h + 0.79), (x, y, z + 0.79)]
                k.face(band if s < 0 else band[::-1], trim if j % 2 else "stone")


def suspension(k, far, golden):
    """Two towers, catenary, blind end piers and droppers over the real deck.

    The model's Blender Y axis points toward the start. Heights are samples
    of the finished Catmull-Rom decks at the two tower centres and the crest.
    """
    ink = "red" if golden else "stone"
    span = 96
    side_offset = 12.8
    heights = (14, 26) if golden else (14, 29)
    for end, deck in zip([1, -1], heights):
        y = end * span
        height = deck + (37 if golden else 32)
        for side in [-1, 1]:
            x = side * side_offset
            panels = {}
            if not golden:
                panels = {d: ("ashlar", 1, 2 if far else 6) for d in ("sn" if far else "snew")}
            k.box((x, y, height / 2 - 1), (4, 5.8, height + 2), ink, tiles=panels)
            if not far:
                for z in [deck, deck + 17, height - 3]:
                    k.box((x, y, z), (4.5, 6.3, 1.3), ink if golden else "cream", bottom=True)
                for s in [-1, 1]:
                    k.box((x + 1.6 * s, y, deck + 16), (0.32, 6.3, 30), "terracotta" if golden else "sand")
                k.box((x, y, height + 0.65), (2.6, 3.5, 1.3), ink)
                k.box((x, y, height + 1.57), (1.1, 1.32, 0.55), "lamp")
        if golden:
            for z in [height - 3, height - 11, height - 19]:
                k.box((0, y, z), (22, 3.4, 2.2), ink, bottom=True)
                if not far:
                    k.box((0, y, z + 0.74), (22, 3.5, 0.26), "coral")
        else:
            # This is a true vault; no rectangular background spans the lane.
            # Move only newly authored vertices to the tower's station.
            start = len(k.bm.verts)
            vault(k, 10.8, deck + 12, deck + 24, 2.72, ink, far, "cream")
            k.bm.verts.ensure_lookup_table()
            for v in list(k.bm.verts)[start:]:
                v.co.y += y
            k.box((0, y, height - 3.4), (23, 5.9, 7.0), ink, tiles={d: ("ashlar", 3, 1) for d in "sn"})
            if not far:
                k.box((0, y, height), (31, 6.2, 1.36), "cream", bottom=True)
                k.board((0, y - 3.14, height - 4), 10.8, 3.5, 0.4, "sign_bank", both=False)
    cap = 37 if golden else 32
    n = 8 if far else 16
    for s in (-1, 1):
        x = s * side_offset
        points = [(x, 160, 8)]
        for j in range(n + 1):
            t = j / n
            y = span * (1 - 2 * t)
            z = cap + heights[0] * (1 - t) + heights[1] * t - (63 if golden else 48) * t * (1 - t)
            points.append((x, y, z))
            if not far and j not in (0, n):
                # The main chord follows the road crown without entering
                # the playable envelope. Droppers end just under the verge.
                floor = heights[0] * (1 - t) + heights[1] * t + (12 if golden else 32) * t * (1 - t)
                tube(k, [(x, y, z), (x * 0.88, y, floor - 1.3)], 0.15, ink, 3)
        # The hill curves in opposite directions on the mirrored lap. Flare
        # both anchorage towers out equally, beyond the wider of the two decks.
        if golden:
            anchor = s * 15.75
            points.append((anchor, -156, 25.4))
            k.box((anchor, -156, 11.8), (1.72, 2.4, 27.6), ink)
            if not far:
                k.box((anchor, -156, 25.22), (2.18, 3.42, 1.21), "terracotta")
        else:
            points.append((x, -160, 19))
        tube(k, points, 0.56, ink, 3 if far else 4)


def times(k, far):
    # The central stepped blade sets the line of sight for the right angle.
    for i in (-1, 0, 1):
        x = i * 14
        y = -4 * abs(i)
        top = 48 - 14 * abs(i)
        k.box(
            (x, y, top / 2),
            (13.8, 10, top),
            "navy",
            tiles={s: ("neon_win", 1 if far else 2, 2 if far else 6) for s in "nwe"},
        )
        k.box((x, y, top), (14.4, 10.6, 0.82), "silver", bottom=True)
        k.board((x, y - 5.25, 4.25), 13, 6, 0.63, "shop_a", both=False)
        for j, t in enumerate(("sign_bank", "sign_bund", "sign_shop", "sign_mall")):
            k.board((x, y - 5.58, 10.6 + j * 5.8), 12.85, 5.1, 1.26, t, both=False)
        if not far:
            for s in (-1, 1):
                k.box((x + 6.64 * s, y - 5.82, top * 0.48), (0.37, 0.72, top * 0.96), "magenta" if i else "cyan")
            k.board((x + 6.95, y, 18), 9.4, 20, 0.35, "signal_tower", axis="x")
    k.board((0, -6.1, 35.8), 26, 14, 2.7, "billboard", both=False)
    if not far:
        for x in [-11, -7.4, 7.4, 11]:
            k.cyl((x, -5.95, 42.78), 0.18, 6.2, "cyan", segs=6)
        k.cyl((0, -6.1, 40), 0.42, 14, "gold", segs=7)
        k.sphere((0, -6.1, 53.1), 2.95, "lamp", segs=10, rings=5)


def deco(k, far):
    # Vertical stone ribs, stepped parapets, a narrow luminous crown and spire.
    for level, (z, w, h) in enumerate([(0, 30, 12), (12, 24, 24), (36, 19, 14), (50, 12, 8)]):
        tiles = {s: ("curtain_b", 1 if far else 3, 1 if far else 2) for s in "snew"}
        k.box((0, 0, z + h / 2), (w, w, h), "stone", tiles=tiles)
        k.box((0, 0, z + h), (w + 0.92, w + 0.92, 0.85), "sand")
        if not far:
            for s in (-1, 1):
                for i in (-0.47, -0.21, 0, 0.21, 0.47):
                    k.box((i * w, s * w / 2, z + h / 2), (0.76, 1.3, h), "cream" if i else "brass")
                for i in (-0.21, 0, 0.21):
                    k.box((s * w / 2, i * w, z + h / 2), (1.3, 0.76, h), "cream")
    k.cyl((0, 0, 58), 6, 6.5, "gold", segs=8, r2=3)
    k.cyl((0, 0, 64.5), 3, 3, "lamp", segs=8, r2=1.2)
    k.cyl((0, 0, 67.5), 0.83, 10, "silver", segs=5, r2=0.13)


def park(k, far):
    # Broad arc and red promenade connecting two islands of clipped greenery.
    vault(k, 11.6, 5.6, 10.9, 4, "stone", far, "cream")
    for s in (-1, 1):
        k.box((20 * s, 0, 6.2), (16.8, 8, 12.4), "stone", tiles={d: ("ashlar", 2, 2 if not far else 1) for d in "sn"})
        if not far:
            for i in range(3):
                x = s * (15 + i * 5)
                k.cyl((x, 0, 14), 0.28, 4.6, "wood", segs=5, top=False)
                k.sphere((x, 0, 19 + i % 2), 3.7, "leaf_dark" if i != 1 else "leaf", segs=8, rings=4)
                k.sphere((x + 1, 1.71, 21 + i % 2), 2.48, "leaf", segs=6, rings=3)
    k.box((0, 0, 12.75), (58, 9, 0.97), "cream", bottom=True)
    k.box((0, 0, 13.97), (57.7, 8.2, 1.47), "iron", tiles={d: ("rail", 4 if far else 13, 1) for d in "sn"})
    k.board((0, 4.15, 12.2), 7.92, 1.89, 0.29, "sign_bund")


def hotel(k, kind):
    if kind == "lv_lounge":
        k.box((0, 0, 5), (15, 8, 12), "navy", tiles={s: ("curtain_b", 2, 2) for s in "swen"})
        for i in range(4):
            k.box((0, 0, 11 + i * 0.91), (15 - i * 2.25, 8 - i, 0.83), "magenta" if i % 2 else "lamp")
        for s in (-1, 1):
            k.cyl((s * 6, -3.9, 0), 1.41, 10.7, "purple", segs=8)
            for z in (1, 9.4):
                k.cyl((s * 6, -3.9, z), 1.52, 0.5, "lamp", segs=7)
        k.box((0, -4.24, 2.95), (10, 1.06, 5.8), "iron", tiles={"s": ("shop_a", 1, 1)})
        k.board((0, -4.91, 7.38), 10.75, 3.1, 1.05, "sign_mall", both=False)
        return
    hi = kind == "lv_spire"
    h = 34 if hi else 17.5
    light = "cyan" if hi else "magenta"
    k.box((0, 0, 2), (15, 8, 6), "iron", tiles={"s": ("shop_b", 2, 1), "e": ("podium", 1, 1), "w": ("podium", 1, 1)})
    k.box((0, 0, 5.25), (16, 10, 0.56), "glass", bottom=True)
    k.box((0, 0, h / 2 + 5), (14.5, 7.3, h), "iron", tiles={s: ("neon_win", 2, 5 if hi else 3) for s in "snew"})
    k.board((0, -4.82, 5.5), 14, 2.68, 0.86, "marquee" if hi else "sign_bank", both=False)
    for s in (-1, 1):
        k.box((6.14 * s, -4, 2.6), (0.51, 0.54, 5.2), light)
        k.box((7.14 * s, -3.81, h / 2 + 5), (0.44, 0.51, h), light)
        k.board((7.45 * s, 0, 9.0), 5.5, 9.6, 0.4, "signal_tower" if hi else "sign_rest", axis="x")
    for z in (5.81, h + 5.03, h + 4.15):
        k.box((0, 0, z), (15.1, 7.79, 0.42), light)
    k.box((0, 0, h + 6.0), (9.4, 5, 1.82), "iron")
    if hi:
        k.cyl((0, 0, h + 7), 0.18, 6.12, "gold", segs=5)
        k.sphere((0, 0, h + 13.2), 0.63, "magenta", segs=5, rings=3)
    else:
        k.board((-4, -4.18, 13.5), 3.66, 11, 0.6, "sign_tea")


def palm(k):
    k.box((0, 0, -0.28), (1.84, 1.56, 1.16), "steel")
    k.box((0, 0, 0.34), (1.95, 1.68, 0.18), "magenta")
    tube(k, [(0, 0, 0.32), (0.32, 0.04, 2), (0.14, 0.11, 4.1), (-0.28, 0, 6.28)], 0.25, "wood", 6)
    for j in range(8):
        a = j * math.tau / 8
        points = []
        for radius, w, height in [
            (0.05, 0.12, 6.09),
            (1.29, 0.59, 7.24 - 0.37 * (j % 2)),
            (2.24, 0.037, 6.14 - 1.3 * (j % 2)),
        ]:
            for dx in (-w, 0, w):
                points.append(
                    (
                        -0.28 + radius * math.cos(a) - dx * math.sin(a),
                        radius * math.sin(a) + dx * math.cos(a),
                        height + 0.25 * (dx == 0),
                    )
                )
        for row in (0, 3):
            for col in (0, 1):
                n = row + col
                pts = [points[i] for i in (n, n + 3, n + 4, n + 1)]
                k.face(pts, "teal" if col else "leaf_dark")
                k.face(pts[::-1], "leaf_dark" if col else "awning_green")
    k.box((1.51, 0, 1.27), (0.23, 0.29, 3.66), "iron")
    k.board((1.53, 0, 3.43), 1.92, 0.81, 0.29, "sign_noodle", axis="x")


def led_sphere(k, far):
    # Smooth normals and a true equirectangular mesh; UVs repeat only at
    # the rear seam. No other Vegas model samples this reserved rectangle.
    radius = 28
    n, h = (12, 7) if far else (28, 16)

    def vertex(x, y):
        a = x * math.tau / n
        b = (y / h - 0.5) * math.pi
        return (radius * math.cos(b) * math.sin(a), -radius * math.cos(b) * math.cos(a), 35 + radius * math.sin(b))

    for x in range(n):
        for y in range(h):
            q = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)]
            if y == 0:
                q = q[1:]
            elif y + 1 == h:
                q = q[:-1]
            k.face([vertex(i, j) for i, j in q], uvs=[m.tile_uv("billboard", i / n, j / h) for i, j in q], smooth=True)
    for z, r, height, ink in [(0, 25, 4, "iron"), (4, 24, 1, "magenta"), (5, 22, 5, "navy"), (10, 19, 0.9, "cyan")]:
        k.cyl((0, 0, z), r, height, ink, segs=8 if far else 16, top=True)
    if not far:
        for i in range(16):
            a = i * math.tau / 16
            k.cyl((21.98 * math.cos(a), 21.98 * math.sin(a), 5), 0.22, 4.98, "lamp", segs=4, top=False)


def arch(k, far):
    # The neon entrance spans the reference straight with 22.8 m clear.
    for s in (-1, 1):
        x = s * 12.6
        k.box((x, 0, 6.8), (2.36, 3.2, 15), "navy")
        k.box((x, 0, 0.60), (2.7, 3.5, 2.2), "steel")
        k.box((x, 0, 14.3), (2.77, 3.5, 1.7), "gold")
        for dx in (-1, 1):
            k.box((x + dx * 1.12, 0, 7.56), (0.34, 3.33, 13.8), "magenta", top=False)
        if not far:
            k.board((x, -1.76, 7.87), 1.78, 8.09, 0.48, "sign_rest", both=False)
            k.cyl((x, 0, 15.1), 0.28, 4.1, "cyan", segs=6)
            k.sphere((x, 0, 19.3), 1.22, "lamp", segs=8, rings=5)
    k.box((0, 0, 12.35), (25.5, 2.39, 4.7), "navy", bottom=True)
    k.board((0, 0, 12.99), 20.92, 6.52, 2.61, "sign_bund")
    for s in (-1, 1):
        k.box((0, 0, 12.99 + s * 3.42), (21.6, 2.7, 0.37), "cyan", bottom=True)
    if not far:
        for i in range(3):
            k.box((0, 0, 16.7 + i * 0.62), (13 - i * 2.1, 2.4, 0.46), "magenta" if i % 2 else "gold")
        for i in range(-9, 10):
            for h in (9.52, 16.46):
                k.box((i, -1.45, h), (0.23, 0.28, 0.34), "lamp", bottom=True)
        for ang in range(8):
            a = math.tau * ang / 8
            tube(k, [(0, -1.25, 19.2), (2.52 * math.sin(a), -1.25, 19.2 + 2.52 * math.cos(a))], 0.17, "gold")


def palace(k, far):
    for i in [-1, 0, 1]:
        x = i * 18
        h = 44 if not i else 31.6
        y = 5 if not i else 0
        k.box((x, y, h * 0.5), (17.85, 16, h), "navy", tiles={s: ("neon_win", 2, 2 if far else 7) for s in "snew"})
        k.box((x, y, h + 0.22), (18.47, 17, 0.9), "magenta", bottom=True)
        k.box((x, y, h + 2), (13.6, 13.2, 3.82), "iron")
        k.box((x, y, h + 4), (14, 14, 0.75), "cyan", bottom=True)
        for s in (-1, 1):
            k.box((x + s * 8.66, y - 8, h * 0.5), (0.46, 0.72, h), "lamp" if i else "cyan")
        if not far:
            for j in range(5):
                k.box((x, y - 8.5, 5 + j * 5.1), (17, 0.85, 0.25), "gold", bottom=True)
            k.board((x, y - 8.45, 11), 11, 3.6, 1.15, "sign_shop" if i else "sign_mall", both=False)
            k.cyl((x, y, h + 4), 1.1, 7.4, "glass", segs=6, r2=0.35)
            k.sphere((x, y, h + 11.4), 1.74, "gold", segs=7, rings=4)
    k.board((0, -4.21, 33.18), 27, 8.27, 3.6, "sign_mall", both=False)


def fountain(k, far):
    # Two reflecting pools flank the bridge. Curved cyan jets stay well
    # outside drivable space. The shortest arc crowns above the jump apex.
    for s in [-1, 1]:
        x = s * 19.5
        k.box((x, 0, 6), (12.6, 63, 13), "navy")
        k.box((x, 0, 12.35), (12.75, 63.4, 1.32), "cyan", bottom=True)
        k.box((x, 0, 13.13), (11.96, 62, 0.44), "glass_teal")
        count = 4 if far else 8
        for i in range(count):
            y = -27 + i * 54 / (count - 1)
            height = 10 + 9 * (1 - abs(y) / 27) + 2.8 * (i % 2)
            points = [
                (s * (22 - 8 * t), y, 13 + height * 4 * t * (1 - t))
                for t in ([0, 0.5, 1] if far else [0, 0.12, 0.25, 0.4, 0.5, 0.6, 0.75, 0.88, 1])
            ]
            tube(k, points, 0.71 if far else 0.47, "cyan" if i % 2 else "tile", 3)
            if not far:
                k.cyl((s * 22, y, 13), 0.68, 1.21, "magenta", segs=6)
                k.cyl((s * 17, y, 13), 0.22, height * 0.72, "glass_light", segs=5)
    for y in [-31, 31]:
        k.box((0, y, 32), (40.2, 0.67, 0.67), "cyan", bottom=True)
        for s in (-1, 1):
            k.box((s * 19.7, y, 22.6), (0.71, 0.78, 19.3), "magenta")


def victorian(k, kind):
    colors = {"sf_bay_house": "mint", "sf_painter": "butter", "sf_bakery": "coral"}
    body = colors[kind]
    levels = 3 if kind != "sf_painter" else 2
    h = levels * 3.47 + 3.8
    k.box(
        (0, 0, h / 2 - 0.5),
        (14.65, 8, h + 1),
        body,
        tiles={
            "s": ("stone_window", 3, levels + 1),
            "e": ("brick_window", 2, levels + 1),
            "w": ("brick_window", 2, levels + 1),
        },
    )
    for side in [-1, 1]:
        x = side * 4.0
        # Chamfered bay windows, timber trim and steep decorative gables.
        k.box((x, -4.51, (h + 3.8) / 2), (4.68, 1.4, h - 3.8), body, tiles={"s": ("curved", 1, levels)})
        for i in range(levels + 1):
            k.box((x, -4.54, 3.74 + 3.47 * i), (5.32, 1.64, 0.305), "cream", bottom=True)
        k.prism_y([(x - 3, h), (x + 3, h), (x, h + 3.2)], -5.6, 3.45, body)
        for s in (-1, 1):
            tube(k, [(x + s * 3, -5.71, h), (x, -5.71, h + 3.25)], 0.19, "tile")
        k.cyl((x, -4.91, 0), 0.24, 4, "tile", segs=5)
    k.board((0, -4.24, 3.21), 5.92, 1.47, 0.83, "sign_noodle" if levels == 3 else "sign_shop")
    k.box((0, -4.1, 1.27), (4.26, 0.39, 2.63), body, tiles={"s": ("shop_a", 1, 1)})
    k.box((0, 0, h), (15.15, 8.35, 0.34), "iron")


def flowers(k):
    k.box((0, 0, -0.26), (3.8, 1.08, 1.52), "wood")
    k.box((0, 0, 0.57), (3.91, 1.15, 0.28), "cream")
    k.box((0, 0, 0.75), (3.74, 0.97, 0.27), "leaf_dark")
    for i in range(6):
        x = -1.55 + i * 0.62
        k.sphere((x, 0.04, 1.07), 0.52, "leaf", segs=5, rings=3)
        k.sphere((x, -0.25, 1.22 + 0.18 * (i % 2)), 0.31, ("magenta", "lamp", "red")[i % 3], segs=5, rings=3)


def lombard(k, far):
    # A stepped row of narrow coloured bays overlooking the top switchback.
    k.box((0, 0, 11.3), (61, 19, 22.6), "iron", tiles={"s": ("ashlar", 4, 3)})
    for j, paint in enumerate(["coral", "mint", "butter", "skyblue", "lavender"]):
        x = (j - 2) * 11.9
        height = 21 + j * 2
        top = height + 22.5
        k.box((x, 0, 22.5 + height / 2), (11.7, 16, height), paint)
        k.prism_y([(x - 6, top), (x + 6, top), (x, top + 5.4)], -8.57, 8.57, paint)
        if not far:
            for s in (-1, 1):
                k.box(
                    (x + s * 2.56, -8.51, 23 + height / 2),
                    (3.92, 1.8, height - 1.35),
                    paint,
                    tiles={"s": ("curved", 1, 5)},
                )
                tube(k, [(x + s * 6, -8.72, top), (x, -8.72, top + 5.42)], 0.31, "white")
            for i in range(5):
                k.box((x, -8.56, 23 + i * (height / 5)), (11.64, 2, 0.22), "white")
        else:
            k.grid((x - 4, -8.16), (x + 4, -8.16), 23, top - 2, 1, 3, "curved")
    if not far:
        for x in (-24, -12, 0, 12, 24):
            k.sphere((x, -11, 22), 3.56, "leaf", segs=7, rings=4)
            k.sphere((x - 1, -12, 23.29), 2.34, "magenta", segs=5, rings=3)


def tram(k, far):
    k.box((0, 0, 12), (38, 12, 24), "stone", tiles={"s": ("ashlar", 4, 2 if far else 4)})
    k.box((0, -2, 24.57), (40, 10, 1.37), "iron")
    k.box((0, -2, 26.3), (18, 5, 2.05), "red")
    k.box((0, -2, 29.24), (17.42, 4.77, 4.45), "cream", tiles={"s": ("curved", 4, 1), "n": ("curved", 4, 1)})
    k.box((0, -2, 31.46), (19, 5.91, 0.79), "iron", bottom=True)
    k.box((0, -2, 32.49), (13, 4.1, 1.3), "red")
    k.board((0, -4.66, 27.18), 8.7, 2.08, 0.41, "marquee", both=False)
    for x in (-15, 15):
        k.cyl((x, -2, 24), 0.25, 14, "steel", segs=5)
    tube(k, [(-15, -2, 38), (0, -2, 36.87), (15, -2, 38)], 0.12, "iron", 3)
    if not far:
        for x in (-7.16, 7.16):
            k.box((x, -2, 25.45), (3.55, 5.6, 0.74), "rubber")
            for s in (-1, 1):
                k.cyl((x, s * 2 - 2, 30), 0.1, 1.46, "gold", segs=5)
        k.board((0, -6.6, 16), 19, 9, 1.4, "billboard")
        for s in (-1, 1):
            tube(k, [(s * 1.27, -2, 33.19), (s * 2.26, -2, 35), (0, -2, 36.87)], 0.14, "iron")
        for x in (-18.74, -11, 11, 18.74):
            k.box((x, -6.21, 10.9), (0.44, 0.63, 21.8), "cream")


def beacon(k, far):
    k.box((0, 0, 6.5), (33, 24, 13), "sand", tiles={"s": ("curved", 4, 2)})
    k.cyl((0, 0, 12), 8, 32, "cream", segs=12, r2=6)
    k.cyl((0, 0, 44), 8.29, 2.1, "brick", segs=12)
    k.cyl((0, 0, 46.1), 6.6, 4.2, "lamp", segs=10)
    k.cyl((0, 0, 50.4), 8.5, 4.6, "red", segs=10, r2=1.1)
    if not far:
        for j in range(8):
            a = j * math.tau / 8
            x, y = math.cos(a), math.sin(a)
            tube(k, [(x * 8, y * 8, 13), (x * 6, y * 6, 44)], 0.35, "stone")
            k.cyl((x * 6.7, y * 6.7, 46.0), 0.26, 4.3, "steel", segs=6)
        k.cyl((0, 0, 55), 0.37, 5.66, "gold", segs=6)
        k.board((0, -12.42, 6.8), 12, 5.45, 0.9, "sign_bund", both=False)


def main():
    KIT.mkdir(exist_ok=True, parents=True)
    for district, track in TRACKS.items():
        pal = ASSETS / "tracks" / track / "palette.png"
        m.write_png_rgba(str(pal), atlas(district))

        def save(name, fn, far=False, pal=pal):
            L.reset()
            tex = bpy.data.images.load(str(pal))
            mat = L.tex_mat("Mat_Kit", tex, roughness=0.52)
            k = m.Kit(7)
            fn(k)
            label = name + ("_far" if far else "")
            k.finish(label, mat)
            L.export_glb(str(KIT / (label + ".glb")))
            print("AMERICA", label, L.tri_count(), flush=True)

        for name, fn in [
            ("ny_stage", store),
            ("ny_loft", store),
            ("ny_market", store),
            ("lv_hotel", hotel),
            ("lv_spire", hotel),
            ("lv_lounge", hotel),
            ("sf_bay_house", victorian),
            ("sf_painter", victorian),
            ("sf_bakery", victorian),
        ]:
            if name.startswith(district + "_"):
                save(name, lambda k, fn=fn, name=name: fn(k, name))
        for name, fn in [("ny_taxi", taxi), ("lv_palm", palm), ("sf_flowers", flowers)]:
            if name.startswith(district + "_"):
                save(name, fn)
        for name, fn in [
            ("ny_bridge", lambda k, d: suspension(k, d, False)),
            ("ny_square", times),
            ("ny_deco", deco),
            ("ny_park", park),
            ("lv_arch", arch),
            ("lv_orb", led_sphere),
            ("lv_palace", palace),
            ("lv_fountain", fountain),
            ("sf_bridge", lambda k, d: suspension(k, d, True)),
            ("sf_lombard", lombard),
            ("sf_tram", tram),
            ("sf_tower", beacon),
        ]:
            if name.startswith(district + "_"):
                for far in (False, True):
                    save(name, lambda k, fn=fn, far=far: fn(k, far), far)


if __name__ == "__main__":
    main()
