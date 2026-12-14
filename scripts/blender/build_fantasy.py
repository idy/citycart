"""Build the three fantasy circuits' original architectural kits and LODs.

blender -b --factory-startup -P scripts/blender/build_fantasy.py [-- assets_dir]

All locations share the metro palette coordinates used by the track renderer.
The cloud district has an independent palette, including paper lanterns and
ceramic roof tiles. The other two districts share the dark architectural kit.
"""

import math
import sys
from pathlib import Path

import bpy
import numpy as np

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import itertools

import build_metro_kit as metro
import cclib as L

OUT = Path(sys.argv[sys.argv.index("--") + 1]).resolve() if "--" in sys.argv else Path(L.ASSETS)
TAU = math.tau


def atlas(cloud):
    # Add palette ramps in the unused cells of the fourth row.
    for name, hx in [
        ("shale", "#263648"),
        ("lightstone", "#687685"),
        ("basalt", "#111C2B"),
        ("wet_brass", "#CF9555"),
        ("linen", "#FFE9B1"),
        ("coral_red", "#D13724"),
        ("sake", "#FEB847"),
        ("prism", "#672FE0"),
        ("aqua", "#37FFF0"),
        ("pink_led", "#FF3799"),
        ("tangerine", "#FD682C"),
    ]:
        if name not in metro.R:
            metro.R[name] = len(metro.RAMPS)
            metro.RAMPS.append(hx)
    img = metro.make_palette()

    def rect(x, y, w, h, color):
        img[y : y + h, x : x + w, :3] = metro.srgb(color)

    def label(x, y, w, h, text, ink):
        L.stamp(img, L.text_coverage(text, 70, bold=0.6), x, y, metro.srgb(ink), fit=(w, h))

    # A leaded lancet, rock-cut stone and a stacked office window tile.
    for i, t in enumerate(["lancet", "block", "matrix"]):
        metro.tile(t, i * 32, 64, 32, 32)
    rect(0, 64, 32, 32, "#1A2031")
    for y in range(31):
        w = min(12, int(1.55 * y))
        if w:
            rect(16 - w, y + 65, 2 * w, 1, "#8D754E")
        if w > 2:
            rect(18 - w, y + 65, 2 * w - 4, 1, "#441F2A" if y > 27 else "#F5B267")
    for x in (10, 15, 20):
        rect(x, 74, 2, 20, "#463146")
    for y in (79, 88, 94):
        rect(4, y, 24, 1, "#634338")
    rect(32, 64, 32, 32, "#242332")
    for j in range(6):
        for i in range(3):
            x = i * 14 + j % 2 * 7 - 6
            rect(
                32 + max(0, x),
                65 + j * 5,
                min(32, x + 13) - max(0, x),
                4,
                ["#465570", "#41475A", "#505971"][(i + j) % 3],
            )
    rect(64, 64, 32, 32, "#0E132C")
    for r in range(6):
        for c in range(6):
            ink = ("#274D8B", "#70ECF5", "#22375F", "#5257A0", "#EB66DA")[(r * 3 + c * 2 + r * c) % 5]
            rect(65 + c * 5, 65 + r * 5, 3, 3, ink)
    if cloud:
        # Backlit shoji with deep timber mullions and two depths of shadow.
        rect(0, 64, 32, 32, "#7E2B1D")
        rect(2, 67, 28, 26, "#FFDC7B")
        for i in range(4):
            rect(3 + 7 * i, 65, 2, 27, "#9D3920")
            rect(2, 69 + 6 * i, 28, 1, "#C86633")
        rect(32, 64, 32, 32, "#1A474A")
        for i in range(4):
            rect(33 + i * 8, 65, 6, 30, "#387567")
            rect(33 + i * 8, 65, 2, 30, "#57A07B")
            rect(32, 69 + i * 8, 32, 1, "#17364A")
        rect(64, 64, 32, 32, "#401C19")
        for i in range(4):
            for j in range(3):
                rect(66 + i * 8, 65 + j * 10, 5, 8, ["#F78821", "#FBDD86", "#AC3B1E"][(i + j) % 3])
    for name, title, bg, fg in [
        ("sign_bank", "云汐汤泉" if cloud else "NORTH BANK", "#303949", "#FFF3A9"),
        ("sign_mall", "潮见" if cloud else "AETHER", "#32174D", "#FFB5EA"),
        ("marquee", "茶室" if cloud else "NIGHTLINE", "#123E54", "#84F8FA"),
        ("sign_shop", "渡口" if cloud else "STEAM WORKS", "#5C161C", "#F6B755"),
        ("sign_noodle", "温泉街" if cloud else "NEON 77", "#0B1336", "#9CF2F7"),
        ("sign_bund", "海风驿" if cloud else "CLOCK QUAY", "#913B22", "#FFE5AD"),
    ]:
        x, y, w, h = metro.TILES[name]
        rect(x, y, w, h, fg)
        rect(x + 1, y + 1, w - 2, h - 2, bg)
        label(x + 4, y + 2, w - 8, h - 4, title, fg)
    # Clear the old heliport. This region is used only by the glass guard
    # strips on the magnetic spiral, aerial viaduct and scanning tunnel.
    y, x = np.mgrid[:64, :64]
    bands = 0.54 + 0.32 * np.cos(y * math.pi / 9) + 0.07 * np.cos((x + y) * 1.2)
    img[160:224, 128:192, :3] = np.stack((bands * 0.42, 0.34 + bands * 0.58, 0.78 + bands * 0.21), axis=-1)
    # Reserved billboard, x=0..127 / y=160..223, is the animated display
    # on cyber_array. No signs outside that building use these UVs.
    y, x = np.mgrid[:64, :128]
    wave = np.cos(0.052 * x + 0.18 * y)
    rgb = np.stack((0.32 + wave * 0.23, 0.19 + 0.14 * wave, 0.64 + 0.24 * wave), axis=-1)
    ring = np.hypot(x - 64, y - 29)
    rgb[(ring > 19) & (ring < 22)] = [0.28, 0.97, 1.0]
    rgb[(ring > 23) & (ring < 24)] = [0.94, 0.28, 0.73]
    rgb[(ring < 16) & (y % 5 != 4)] = [1.0, 0.49, 0.58]
    rgb[(x + 3 * y) % 47 == 3] = [0.93, 0.91, 1.0]
    rgb[(y > 48) & ((x % 9 == 1) | (y % 4 == 1))] = [0.89, 0.18, 0.64]
    img[160:224, :128, :3] = rgb
    # Brass clock. The chapter houses have a separate dial and hands.
    metro.tile("dial", 192, 160, 32, 32)
    y, x = np.mgrid[:32, :32]
    r = np.hypot(x - 15.5, y - 15.5)
    dial = img[160:192, 192:224, :3]
    dial[:] = metro.srgb("#253246")
    dial[r < 15] = metro.srgb("#DB9C42")
    dial[r < 13.7] = metro.srgb("#FFF4B1")
    tick = (np.cos(np.arctan2(y - 15.5, x - 15.5) * 12) > 0.67) & (r > 10) & (r < 13.6)
    dial[tick] = metro.srgb("#38272A")
    dial[((abs(y - x) < 1.6) & (x <= 16) & (r < 10)) | ((abs(y + 1.7 * x - 43) < 1.65) & (x > 15) & (r < 12))] = (
        metro.srgb("#37263A")
    )
    return (np.clip(img, 0, 1) * 255 + 0.5).astype(np.uint8)


def wall(k, x, y, bottom, w, d, h, tile, nx, ny, shade="shale"):
    k.box((x, y, bottom + h * 0.5), (w, d, h), shade, tiles={s: (tile, nx, ny) for s in "nswe"})


def spire(k, x, y, z, r, h, far):
    k.cyl((x, y, z), r, h, "shale", segs=5 if far else 8, r2=0.08, top=False)
    if not far:
        k.cyl((x, y, z - 0.32), r * 1.09, 0.53, "wet_brass", segs=8)
        k.cyl((x, y, z + h - 0.5), 0.17, 1.44, "lamp", segs=4, r2=0.09)


def clock(k, far):
    wall(k, 0, 0, -1, 38, 18, 11, "block", 2 if far else 6, 2)
    wall(k, 0, 0, 10, 31, 16, 12, "lancet", 2 if far else 5, 1)
    wall(k, 0, 0, 22, 10, 10, 19, "block", 1 if far else 2, 1 if far else 3)
    k.box((0, 0, 39), (11, 11, 10), "wet_brass", tiles={s: ("dial", 1, 1) for s in "nswe"})
    spire(k, 0, 0, 44, 8, 18, far)
    for s in (-1, 1):
        x = s * 15
        k.cyl((x, 0, 10), 5, 15, "lightstone", segs=6 if far else 10)
        spire(k, x, 0, 25, 5.6, 12, far)
        if not far:
            for j in range(4):
                xx = s * (2.4 + j * 3.5)
                k.box((xx, -9.54, 5.42), (1.1, 2.54, 11.7), "lightstone")
                spire(k, xx, -9.54, 11.1, 1.07, 4, False)
    if not far:
        k.board((0, -9.44, 7.54), 14.2, 3.9, 1.31, "sign_bund", both=False)
        for z, w, d in [(10.2, 40, 20), (21.4, 33, 18), (33.7, 11.8, 11.8), (44, 12, 12)]:
            k.box((0, 0, z), (w, d, 0.86), "wet_brass", bottom=True)
        for x in (-4.9, 4.9):
            for y in (-4.9, 4.9):
                k.box((x, y, 28.4), (0.86, 0.86, 12.7), "lightstone")
                spire(k, x, y, 44, 1.3, 6.73, False)


def beam_tower(k, far):
    # The light cone itself is drawn by the game from y=51.4.
    for i in range(3):
        w = 22 - 5 * i
        z = i * 12
        wall(k, 0, 0, z, w, w - 1.6, 12, "lancet", 2 if far else 4, 1)
        k.box((0, 0, z + 11.9), (w + 2, w, 0.82), "wet_brass", bottom=True)
        if not far:
            for s in (-1, 1):
                for t in (-1, 1):
                    k.box((s * w / 2, t * (w / 2 - 0.8), z + 6), (0.94, 1.16, 13.2), "shale")
    k.cyl((0, 0, 36), 7, 5, "shale", segs=8, r2=5)
    k.cyl((0, 0, 41), 8, 1.8, "wet_brass", segs=10)
    for s in (-1, 1):
        k.box((s * 4.94, 0, 45), (0.91, 2.86, 8.6), "iron")
    k.cyl((0, 0, 44), 4.63, 7.2, "basalt", segs=8 if far else 16, r2=5.32)
    k.cyl((0, 0, 51.2), 5.05, 0.23, "lamp", segs=8 if far else 16)
    if not far:
        for j in range(10):
            a = TAU * j / 10
            k.tube(
                [(4.54 * math.sin(a), 4.54 * math.cos(a), 44), (5.24 * math.sin(a), 5.24 * math.cos(a), 51)],
                0.18,
                "steel_light",
                4,
            )


def arch(k, y, h, far):
    # Recessed Gothic arch. Its lowest overhang starts 11 m out from
    # the centreline. The keystone sits 18 m above the driving plane.
    pts = [(-11, h + 8), (-10, h + 12), (-7, h + 15), (0, h + 18), (7, h + 15), (10, h + 12), (11, h + 8)]
    for (x, a), (u, b) in itertools.pairwise(pts):
        for s in (1, -1):
            q = y + s * 1.87
            wall_face = [(x, q, a), (u, q, b), (u, q, h + 19), (x, q, h + 19)]
            k.face(wall_face if s < 0 else wall_face[::-1], "lightstone")
        k.face([(x, y - 1.87, a), (x, y + 1.87, a), (u, y + 1.87, b), (u, y - 1.87, b)], "basalt")
    if not far:
        for s in (-1, 1):
            k.tube([(x, y + s * 1.97, z + 0.18) for x, z in pts], 0.29, "wet_brass", 4)


def bridge(k, far):
    for y, deck in ((89, 14), (-89, 38)):
        arch(k, y, deck, far)
        k.box((0, y, deck + 19), (31, 4.6, 0.94), "basalt", bottom=True)
        for s in (-1, 1):
            h = deck + 23
            x = s * 13.2
            k.box((x, y, h / 2 - 1), (4.52, 5, h + 2), "shale")
            spire(k, x, y, h, 3.92, 10, far)
            if not far:
                k.box((x, y, h - 6), (5.52, 5.64, 1.18), "wet_brass", bottom=True)
                k.board((x, y, h - 12), 2.52, 8.45, 5.17, "lancet")
                # Winged stone drainspouts crop up on the bridge and abbey.
                for side in (-1, 1):
                    z = deck + 13.3
                    k.box((x, y + side * 3.64, z), (1.28, 4.5, 1.25), "stone")
                    for dx in (-1, 1):
                        k.prism_y(
                            [(x, z), (x + dx * 3.25, z + 4.72), (x + dx * 0.78, z + 3.3)],
                            y + side * 3.71,
                            y + side * 3.71 + 0.4,
                            "shale",
                        )
    for s in (-1, 1):
        x = s * 13.26
        k.tube([(x, 145, 8), (x, 89, 36), (x, 0, 42), (x, -89, 60), (x, -145, 31)], 0.49, "wet_brass", 3)
        if not far:
            for j in range(11):
                y = 90 - 18 * j
                deck = 14 + j * 2.6
                k.tube([(x, y, deck), (x, y, 36 + 24 * j / 10)], 0.18, "lightstone", 3)


def conduit(k, far):
    for s in (-1, 1):
        k.box(
            (s * 14.55, 0, 5.6),
            (3.0, 128, 15.2),
            "shale",
            tiles={("e" if s < 0 else "w"): ("block", 4 if far else 14, 2)},
        )
        k.box((s * 12.79, 0, 2.45), (0.58, 128, 0.43), "sake")
    k.box((0, 0, 13.78), (32, 128, 2.66), "shale", bottom=True)
    k.box((0, 0, 17), (24, 128, 4.25), "basalt")
    for y in (-63.8, 63.8):
        k.board((0, y, 14.25), 19.5, 3.62, 0.93, "sign_shop")
        if not far:
            for s in (-1, 1):
                k.cyl((s * 12.5, y, 11.2), 1.33, 11.8, "iron", segs=8)
                k.cyl((s * 12.5, y, 22.62), 1.53, 1.15, "wet_brass", segs=8)
    if not far:
        for j in range(9):
            y = j * 15.5 - 62
            k.box((0, y, 12.28), (25, 0.92, 0.61), "wet_brass", bottom=True)
            k.box((0, y, 11.82), (4.2, 0.68, 0.28), "lamp", bottom=True)
            for s in (-1, 1):
                k.box((s * 12.6, y, 5.93), (1.05, 1.66, 12.45), "lightstone")
                k.tube([(s * 12.7, y, 9.7), (s * 9, y, 12.45)], 0.39, "steel", 4)
        for s in (-1, 1):
            k.tube([(s * 11.36, -65, 5.21), (s * 11.36, 65, 5.21)], 0.48, "wet_brass", 7)
            k.tube([(s * 10.93, -65, 6.23), (s * 10.93, 65, 6.23)], 0.29, "teal", 6)


def dark_block(k, name):
    if name == "gotham_vent":
        k.box((0, 0, -0.26), (2.86, 1.81, 1.55), "basalt")
        for s in (-1, 1):
            x = s * 0.61
            k.cyl((x, 0, 0.5), 0.47, 0.54, "lightstone", segs=8)
            k.cyl((x, 0, 1.04), 0.35, 0.035, "black", segs=8)
            for j in (-1, 0, 1):
                k.box((x + j * 0.16, 0, 1.07), (0.062, 0.72, 0.06), "iron")
        return
    if name == "cyber_pylon":
        k.box((0, 0, 0.13), (3.66, 0.62, 1.03), "navy")
        k.board((0, 0, 1.32), 3.6, 1.23, 0.37, "chevron")
        k.box((0, 0, 2.02), (3.55, 0.38, 0.14), "pink_led")
        for sign in (-1, 1):
            k.box((1.67 * sign, 0, 1.38), (0.2, 0.45, 2.34), "aqua")
        return
    if name == "streetlamp_tree":
        # A hanging enamel streetlight on an ornamental metal post.
        k.box((0, 0, 0), (1.4, 1.34, 1.35), "lightstone")
        k.cyl((0, 0, 0.4), 0.21, 6.21, "basalt", segs=6, r2=0.12)
        for s in (-1, 1):
            k.tube([(0, 0, 5.76), (s * 0.75, 0, 6.46), (s * 1.5, 0, 6.04)], 0.12, "wet_brass", 4)
            k.cyl((s * 1.5, 0, 4.95), 0.34, 1.12, "lamp", segs=6, r2=0.41)
            k.cyl((s * 1.5, 0, 6.07), 0.54, 0.53, "basalt", segs=6, r2=0.074)
            k.cyl((s * 1.5, 0, 4.66), 0.061, 0.29, "iron", segs=5, r2=0.37)
        return
    gothic = name.startswith("gotham")
    h = {
        "gotham_row": 19,
        "gotham_works": 12,
        "gotham_abbey": 28,
        "cyber_spine": 51,
        "cyber_plinth": 25,
        "cyber_hotel": 36,
    }[name]
    stone = "shale" if gothic else "basalt"
    wall(k, 0, 0, -1, 15, 8, 5, "block" if gothic else "podium", 2, 1, stone)
    tile, rows = {
        "gotham_row": ("stone_lit", 4),
        "gotham_works": ("block", 2),
        "gotham_abbey": ("lancet", 2),
        "cyber_plinth": ("curtain_b", 3),
        "cyber_hotel": ("matrix", 3),
        "cyber_spine": ("matrix", 6),
    }[name]
    wall(k, 0, 0, 4, 14.4, 7.8, h - 4, tile, 3, rows, stone)
    k.box((0, 0, 4.25), (16.1, 9.54, 0.44), "wet_brass" if gothic else "aqua", bottom=True)
    k.box((0, 0, h), (15.54, 8.51, 0.67), stone, bottom=True)
    sign = {
        "gotham_row": "sign_bank",
        "gotham_works": "sign_shop",
        "gotham_abbey": "sign_bund",
        "cyber_plinth": "marquee",
        "cyber_hotel": "sign_mall",
        "cyber_spine": "sign_noodle",
    }[name]
    k.board((0, -4.61, 3.16), 7.86, 1.63, 0.6, sign, both=False)
    if gothic:
        for x in (-6.72, -2.25, 2.25, 6.72):
            k.box((x, -4, h * 0.5), (0.52, 0.83, h), "lightstone", top=False)
        if name == "gotham_abbey":
            for x in (-6, 6):
                spire(k, x, -2, h + 0.25, 2.6, 10.6, False)
            k.grid((-7.2, -4.04), (7.2, -4.04), 14.2, 15.7, 3, 1, "rail")
            k.grid((-2.1, -4.05), (2.1, -4.05), 0.3, 2.6, 1, 1, "lancet")
        elif name == "gotham_works":
            for y in (-3.78, 3.78):
                k.box((0, y, 8.1), (14.52, 0.89, 3.55), "basalt", tiles={"s" if y < 0 else "n": ("lancet", 5, 1)})
            for x in [-5.15, -3.57, 3.57, 5.15]:
                k.cyl((x, -4.47, 0), 0.38, 6.2, "wet_brass", segs=5)
            k.cyl((3.95, 0, h), 1.72, 7.72, "iron", segs=6, r2=1.02)
            k.cyl((3.95, 0, h + 7.72), 1.28, 0.87, "wet_brass", segs=6)
            k.tube([(-4, -4.61, 0.21), (-4, -4.61, 9.26), (-4, -2, 13)], 0.31, "wet_brass")
        else:
            k.box((0, -4.12, 1.47), (8.1, 0.35, 2.92), "iron", tiles={"s": ("shop_a", 1, 1)})
            for i in range(3):
                k.box((0, -4.34, 6.2 + i * 4.08), (14.88, 1.26, 0.43), "iron", bottom=True)
                k.grid((-7.44, -5.04), (7.44, -5.04), 6.32 + i * 4.08, 7.31 + i * 4.08, 4, 1, "rail")
            k.prism_y([(-7.2, h), (7.2, h), (0, h + 6.5)], -4.37, 4.37, "iron")
            k.board((0, -4.6, h + 2.6), 3.71, 3.71, 0.66, "dial", both=False)
    else:
        for s in (-1, 1):
            k.box((s * 7, -3.93, h * 0.5), (0.38, 0.27, h), "pink_led" if s < 0 else "aqua")
            k.box((s * 7.21, 0.62, h * 0.49), (0.36, 1.1, h * 0.94), "prism")
        k.board((-5.68, -4.28, h * 0.48), 4.74, h * 0.43, 0.68, "marquee", axis="x")
        for t in (0.47, 0.82, 0.98):
            k.box((0, 0, h * t), (15, 8.21, 0.38), "magenta" if name == "cyber_hotel" else "cyan")
        k.box((0, 0, h + 0.65), (10, 6, 1.3), "prism")


def array(k, far):
    """One 100 m landmark with a separate LED facade on the front."""
    for i in range(3):
        x = (i - 1) * 19
        h = (63, 98, 73)[i]
        wall(k, x, 0, -1, 18.2, 20, h + 1, "matrix", 1 if far else 3, 3 if far else 9, "navy")
        for s in (-1, 1):
            k.box((x + s * 8.95, -10, h * 0.5), (0.71, 0.82, h), "cyan" if i != 1 else "pink_led")
        k.box((x, 0, h + 0.58), (19.1, 20.6, 1.65), "prism", bottom=True)
    for h, w in [(23.1, 43), (53.4, 50)]:
        k.board((0, -12.18, h), w, w * 0.55, 3.26, "billboard", both=False)
        for s in [-1, 1]:
            k.box((0, -13.77, h + s * w * 0.284), (w + 0.4, 0.87, 0.65), "aqua")
    if not far:
        k.board((0, -11, 80.5), 26.45, 10, 3.74, "sign_noodle")
        for x in (-16, 16):
            for j in range(3):
                k.box((x, 0, 24 + j * 15), (23.6, 23, 0.67), "pink_led")
        for s in [-1, 1]:
            k.tube([(s * 8, 0, 100), (s * 24, 0, 65)], 0.63, "silver")
        k.box((0, 0, 99.45), (18.48, 20.25, 1.1), "aqua")


def ribbon(k, a, b, width):
    x, y, z = a
    i, j, h = b
    k.quad_tile((x, y, z), (i, j, h), (i, j, h + width), (x, y, z + width), "helipad")


def spiral(k, far):
    """Glass-finned helical rail wrapping a lit central lift core."""
    k.cyl((0, 0, -1), 6.2, 64, "navy", segs=8 if far else 14, r2=4)
    k.cyl((0, 0, 62.71), 6.4, 2.1, "magenta", segs=8 if far else 14)
    steps = 28 if far else 76

    def point(i, r, bias):
        a = TAU * i * 2.75 / steps
        return r * math.sin(a), -r * math.cos(a), 4 + 57 * i / steps + bias

    for i in range(steps):
        a, b = point(i, 25, 0), point(i + 1, 25, 0)
        c, d = point(i + 1, 20, 0), point(i, 20, 0)
        k.face([a, b, c, d], "prism")
        ribbon(k, a, b, 2.55)
        k.face([a, point(i, 25, -0.63), point(i + 1, 25, -0.63), b], "aqua")
        if not far:
            k.face([d, c, b, a], "navy")
            k.face([point(i, 25, 2.56), point(i + 1, 25, 2.56), point(i + 1, 25, 3.03), point(i, 25, 3.03)], "pink_led")
            if not i % 5:
                k.tube([point(i, 22, 0), point(i, 5, -3.5)], 0.35, "silver", 4)
    for s in (-1, 1):
        k.box((s * 4.96, 0, 31), (1.1, 2, 61), "aqua")


def portal(k, far):
    # The laser tunnel sits along a flat street for 94 m. Lit bands
    # are behind the sidewalk, above the edge rails and away from the racing line.
    for s in [-1, 1]:
        x = s * 14.4
        k.box((x, 0, 5.5), (1.43, 96, 14.4), "basalt", tiles={("w" if s > 0 else "e"): ("matrix", 4 if far else 13, 2)})
        for h in (1.4, 5.8):
            k.box((s * 13.55, 0, h), (0.42, 96, 0.46), "magenta")
        ribbon(k, (s * 13.31, -47 * s, 2), (s * 13.31, 47 * s, 2), 2.05)
    k.box((0, 0, 13.98), (30.75, 96, 2.73), "navy", bottom=True)
    rows = 4 if far else 11
    for i in range(rows):
        y = i * 95.84 / (rows - 1) - 47.92
        k.tube(
            [(-12.6, y, 0.28), (-12.6, y, 8.1), (-8.32, y, 12.14), (8.32, y, 12.14), (12.6, y, 8.1), (12.6, y, 0.28)],
            0.43,
            "red" if i % 2 else "pink_led",
            4,
        )
        if not far:
            k.box((0, y, 12.38), (6.3, 0.6, 0.38), "lamp", bottom=True)
            for s in (-1, 1):
                k.board((11.79 * s, y, 3.34), 2.01, 2.63, 0.49, "chevron")


def rail(k, far):
    # Side-by-side illuminated fin rails follow the eastbound incline.
    for s in [-1, 1]:
        x = 14 * s
        for i in range(8):
            y = 80 - 20 * i
            a = 3.26 + 4.3 * i
            ribbon(k, (x, y, a), (x, y - 20, a + 4.3), 2.1)
            k.tube([(x, y, a + 2.1), (x, y - 20, a + 6.4)], 0.22, "aqua", 3)
            if not far:
                k.cyl((x, y, -1), 0.62, a + 4.35, "prism", segs=5)
        for i in range(3 if far else 6):
            y = 74 - 148 * i / (2 if far else 5)
            z = 3.26 + (80 - y) * 0.215
            if far and i == 1:
                continue
            if not far:
                k.box((14 * s, y, z + 7.3), (1.5, 1.8, 16.6), "navy")
            k.tube(
                [(s * 13.65, y, z + 3.3), (s * 13.65, y, z + 13.9), (s * 9.4, y, z + 17.3), (0, y, z + 17.3)],
                0.44,
                "pink_led",
                4,
            )
    if not far:
        k.board((0, 74.52, 20.15), 15, 3, 2, "sign_noodle")


def roof(k, x, y, z, w, d, h, far=False):
    """Sea-green glazed tiles, upswept eaves and copper ridge crests."""
    a = w / 2
    b = d / 2
    outline = [(-a, -b), (a, -b), (a, b), (-a, b)]
    steps = 1 if far else 4
    for j, (u, v) in enumerate(outline):
        p, q = outline[(j + 1) % 4]
        lower, upper = [], []
        for i in range(steps + 1):
            t = i / steps
            xx = u + (p - u) * t
            yy = v + (q - v) * t
            lower.append((x + xx, y + yy, z + (0.07 if far else abs(2 * t - 1) ** 3 * 0.31) * h))
            upper.append((x + 0.58 * xx, y + 0.18 * yy, z + h))
        for i in range(steps):
            k.quad_tile(lower[i], lower[i + 1], upper[i + 1], upper[i], "block")
            if not far:
                a0, b0 = lower[i], lower[i + 1]
                k.face([(a0[0], a0[1], z - 0.12), (b0[0], b0[1], z - 0.12), b0, a0], "sake", shade=0.96)
    k.box((x, y, z - 0.27), (w * 0.96, d * 0.96, 0.63), "wood", bottom=True)
    k.box((x, y, z + h), (w * 0.61, d * 0.19, 0.47), "wet_brass", bottom=True)


def lantern(k, x, y, z, r):
    k.cyl((x, y, z - r), r, 2 * r, "tangerine", segs=6, r2=0.87 * r, top=False, bottom=True, shade=1)
    k.cyl((x, y, z + r * 0.91), r * 0.87, 0.33 * r, "gold", segs=5, top=False)
    k.cyl((x, y, z - r * 1.79), r * 0.15, 0.91 * r, "red", segs=4, top=False)


def house(k, far):
    """A cedar bathhouse with two inset wings rising above a tide pool."""
    for x in (-19, 19):
        wall(k, x, 0, -1, 26, 18, 19, "matrix", 1 if far else 4, 1 if far else 3, "bark")
        k.box((x, 0, 19), (27, 19, 0.88), "coral_red")
        roof(k, x, 0, 19.6, 28, 21, 4, far)
        if not far:
            for s in (-1, 1):
                k.cyl((x + s * 10, -9.73, 0), 0.85, 19.2, "coral_red", segs=6)
    for i, (w, d) in enumerate([(28, 23), (25, 21), (22, 19), (16, 15)]):
        z = i * 11
        if far:
            k.box(
                (0, -4, z + 5.22),
                (w, d, 11),
                "coral_red",
                top=False,
                tiles={"s": ("lancet", 2, 1), "n": ("matrix", 1, 1)},
            )
            k.box((0, -4, z + 10.7), (w + 6, d + 4, 1.45), "slate", bottom=True)
            k.box((0, -4, z + 9.62), (w + 4, d + 3, 0.71), "sake", sides="sew", top=False)
        else:
            wall(k, 0, -4, z, w, d, 10.7, "lancet", 3, 2, "coral_red")
            roof(k, 0, -4, z + 10.75, w + 8, d + 4, 4.47)
            for sx in (-0.46, -0.24, 0.24, 0.46):
                k.box((w * sx, -4.29 - d / 2, z + 5.24), (0.63, 0.79, 10.57), "awning_vermilion", top=False)
            k.box((0, -4 - d / 2, z + 1.02), (w + 1.8, 3, 0.52), "wet_brass")
    k.board((0, -16.17, 14.87), 17.5, 5.4, 0.86, "sign_bank", both=False)
    if far:
        roof(k, 0, -4, 44.1, 23, 19, 4.6, True)
        for x in [-9.5, 9.5]:
            k.box((x, -15.58, 5.76), (1.28, 1.28, 11.85), "coral_red")
    else:
        for x in (-10, -5, 5, 10):
            lantern(k, x, -16.28, 7.25, 1.07)
        k.cyl((0, -4, 48.7), 0.71, 3.46, "gold", segs=7, r2=0.17)
        k.sphere((0, -4, 51.7), 1.01, "lamp", segs=7, rings=4)


def boiler(k, far):
    for j in (-1, 1):
        x = j * 9.6
        h = 35 + 6 * j
        k.cyl((x, 3, 0), 5.35, h, "coral_red", segs=8 if far else 12, r2=3.16)
        k.cyl((x, 3, h), 3.8, 2.4, "gold", segs=8 if far else 12)
        if not far:
            for z in [18, 22, h - 4]:
                k.cyl((x, 3, z), 4.64, 0.87, "cream", segs=10)
            k.cyl((x, 3, h + 2.38), 3, 0.35, "basalt", segs=8)
            k.tube([(x, -1, 19.3), (x, -7, 13.7), (x, -12, 13.7)], 0.85, "wet_brass", 7)
    wall(k, 0, -4, -1, 36, 16, 14, "lancet", 3 if far else 7, 1 if far else 2, "wood")
    roof(k, 0, -4, 13.06, 39, 19, 3.8, far)
    k.board((0, -12.62, 9.43), 13.46, 4.46, 1.42, "sign_bund")
    if not far:
        for x in (-14, -7, 7, 14):
            k.box((x, -12.5, 6.6), (0.93, 1.03, 13.3), "coral_red")
            lantern(k, x, -13.51, 7.51, 0.81)


def timber(k, far):
    # Smooth interpolation of the arched deck. This sits astride the straight
    # section that runs along world -X. Keep overhead beams 12 m above the rail.
    def height(y):
        return float(np.interp(y, [-100, -22, 6.5, 55, 72], [25, 41, 44, 38, 35.2]))

    for s in [-1, 1]:
        x = s * 13.44
        pos = [-96, -52, -8, 36, 72]
        for y in pos:
            h = height(y)
            k.box((x, y, h / 2 - 1), (1.58, 1.8, h + 2), "coral_red", top=False)
            if not far:
                k.box((x, y, h + 6), (1.32, 1.36, 13.6), "coral_red", bottom=True)
                k.box((x, y, h + 1.36), (1.82, 1.86, 0.85), "gold")
                lantern(k, x - s * 1.97, y, h + 9.25, 0.94)
        for a, b in itertools.pairwise(pos):
            k.tube([(x, a, height(a) + 1.1), (x, b, height(b) + 1.1)], 0.47, "coral_red", 4)
            if not far:
                k.tube([(x, a, height(a) - 1.08), (x, b, height(b) - 1.08)], 0.61, "bark", 4)
                k.tube([(x, a, height(a) * 0.47), (x, b, height(b) - 1.46)], 0.48, "awning_vermilion", 4)
                k.tube([(x, b, height(b) * 0.47), (x, a, height(a) - 1.46)], 0.48, "awning_vermilion", 4)
    for i, y in enumerate([-96, -52, -8, 36, 72]):
        h = height(y) + 12.2
        if not far:
            k.box((0, y, h), (34.24, 1.58, 1.54), "coral_red", bottom=True)
            k.box((0, y, h + 1.1), (35.1, 1.62, 0.61), "gold", bottom=True)
            if i % 2 == 0:
                roof(k, 0, y, h + 1.68, 36.88, 6.31, 2.27)
        elif i % 2 == 0:
            k.box((0, y, h), (34.24, 1.58, 1.54), "coral_red", bottom=True)
            for x in (-13.44, 13.44):
                k.box((x, y, h - 6.4), (1.32, 1.36, 13.6), "coral_red", top=False)


def isle(k, far):
    # Floating stone outlined against the sea. The lower tip remains above
    # the tide; each placement may be yawed and lifted independently.
    n = 9 if far else 15

    def band(h, r, offset):
        pts = []
        for j in range(n):
            a = TAU * j / n
            rad = r * (1 + 0.08 * math.sin(5 * a + 0.27))
            pts.append((rad * math.cos(a) + offset, 0.82 * rad * math.sin(a), h))
        return pts

    base = band(0, 1.52, 5)
    for height, radius, offset, material in [
        (8, 12, 1, "iron"),
        (15, 21, -1, "lightstone"),
        (21, 22, -1, "leaf_dark"),
        (22, 19, -1, "leaf"),
    ]:
        top = band(height, radius, offset)
        for j in range(n):
            i = (j + 1) % n
            k.face([base[j], base[i], top[i], top[j]], material)
        base = top
    k.face(base, "leaf")
    wall(k, 0, 0, 22, 10, 8, 6.2, "lancet", 1 if far else 3, 1, "wood")
    roof(k, 0, 0, 28.4, 14, 11, 3, far)
    for x, y, z in [(10, 2, 7), (-10, -1, 9), (-6, 5, 12)]:
        k.cyl((x, y, 21.5), 0.6, z, "wood", segs=5, r2=0.32, top=False)
        k.sphere((x, y, 22 + z), 3.61, "leaf", segs=5 if far else 8, rings=3 if far else 5)
        if not far:
            k.sphere((x + 2, y, 23 + z), 2.61, "lime", segs=6, rings=3)
    if not far:
        for x in (-10, -8, -6):
            k.tube([(x, -13, 21), (x, -16, 18), (x, -17, 8), (x, -17.5, 4)], 0.39, "glass_light", 4)


def spring(k, name):
    if name == "streetlamp_tree":
        k.box((0, 0, -0.2), (1.87, 1.42, 1.17), "stone")
        k.cyl((0, 0, 0), 0.22, 3.28, "wood", segs=5, r2=0.15, top=False)
        for x, y, h, r in [
            (-1, 0.1, 3.44, 1.22),
            (0.61, -0.34, 3.52, 1.27),
            (0, 0.2, 4.26, 1.36),
            (0.86, 0.32, 4.05, 0.64),
        ]:
            k.sphere((x, y, h), r, "pearl" if x < 0 else "coral", segs=7, rings=4)
        return
    if name == "cloud_light":
        k.box((0, 0, -0.28), (2.86, 0.92, 1.17), "bark")
        for x in (-1, 1):
            k.cyl((x, 0, 0), 0.13, 3, "coral_red", segs=5)
        k.box((0, 0, 3.02), (3.14, 0.38, 0.31), "wood", bottom=True)
        for x in (-0.46, 0.46):
            lantern(k, x, 0, 2.48, 0.39)
        return
    levels = {"cloud_lodge": 2, "cloud_inn": 3, "cloud_dock": 1}[name]
    h = 4.2 * levels
    wall(k, 0, 0, -1, 14.8, 7.4, h + 1, "matrix" if levels == 3 else "lancet", 3, levels, "bark")
    roof(k, 0, 0, h + 0.36, 16.8, 9.1, 2.43)
    for x in (-6.5, -3.6, 3.6, 6.5):
        k.box((x, -3.93, h / 2), (0.36, 0.39, h), "coral_red", top=False)
    k.board((0, -4.02, 3.02), 4.7, 1.49, 0.4, ("sign_shop", "marquee", "sign_noodle")[levels - 1], both=False)
    for x in (-4.27, 4.27):
        lantern(k, x, -4.25, 3.41, 0.47)
    if levels >= 2:
        k.box((0, -3.8, 4.32), (15, 2.11, 0.38), "wood")
        k.grid((-7.5, -4.96), (7.5, -4.96), 4.49, 5.47, 4, 1, "rail")


DARK = {
    "gotham_bridge": bridge,
    "gotham_hall": clock,
    "gotham_beacon": beam_tower,
    "gotham_conduit": conduit,
    "cyber_array": array,
    "cyber_loop": spiral,
    "cyber_portal": portal,
    "cyber_rail": rail,
}
CLOUD = {
    "cloud_house": house,
    "cloud_boiler": boiler,
    "cloud_isle": isle,
    "cloud_bridge": timber,
}


def build(name, landmarks, props, fn):
    kit = OUT / "buildings" / name
    kit.mkdir(parents=True, exist_ok=True)
    pal = kit / "palette.png"
    metro.write_png_rgba(str(pal), atlas(name == "kit_cloud_bathhouse"))

    def export(id, make):
        L.reset()
        tex = bpy.data.images.load(str(pal))
        mat = L.tex_mat("Mat_Kit", tex, roughness=0.52)
        k = metro.Kit(8)
        make(k)
        k.finish(id, mat)
        L.export_glb(str(kit / (id + ".glb")))
        print("FANTASY", id, L.tri_count(), flush=True)

    for prop in props:
        export(prop, lambda k, prop=prop: fn(k, prop))
    for key, builder in landmarks.items():
        for far in (False, True):
            export(key + ("_far" if far else ""), lambda k, far=far, builder=builder: builder(k, far))


if __name__ == "__main__":
    build(
        "kit_dark_cyber",
        DARK,
        [
            "streetlamp_tree",
            "gotham_row",
            "gotham_works",
            "gotham_abbey",
            "gotham_vent",
            "cyber_plinth",
            "cyber_hotel",
            "cyber_spine",
            "cyber_pylon",
        ],
        dark_block,
    )
    build(
        "kit_cloud_bathhouse",
        CLOUD,
        ["streetlamp_tree", "cloud_lodge", "cloud_inn", "cloud_dock", "cloud_light"],
        spring,
    )
