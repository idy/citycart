"""Modern Metro building kit: shared palette, asphalt, paving and block GLBs.

Usage: blender -b -P scripts/blender/build_metro_kit.py [-- <kit_dir>]

Every block samples the one palette texture (the renderer batches all blocks of
a 200 m stretch into one draw call with palette.png bound):
  * rows 0-63   : 64 colour RAMPS (16x16 cells). Each cell runs light (top) ->
                  dark (bottom); vertices pick their V by height / facing, which
                  bakes a cheap ambient-occlusion wash (the game ignores COLOR_0).
  * rows 64-255 : facade, sign and pattern TILES mapped per quad.
Blender axes: -Y = building front (glTF +Z faces the road), +Z up, Z=0 ground,
origin = footprint centre.
"""
import math
import os
import struct
import sys
import zlib

import bmesh
import bpy
import numpy as np
from mathutils import Vector

sys.dont_write_bytecode = True  # keep scripts/blender free of __pycache__
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L  # noqa: E402

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
KIT_DIR = os.path.abspath(argv[0]) if argv else os.path.join(L.ASSETS, "buildings", "modern_metro")
PAL = 256

# ----------------------------------------------------------------- palette: ramps
RAMPS = [
    # row 0: structure
    "#EDDBBA", "#C4D1BE", "#B8634B", "#A9CFEA", "#F7D774", "#E8DCC9", "#B7A68E", "#D7DCE3",
    "#A3ACB8", "#3B4351", "#2C313A", "#C8664A", "#4E7F86", "#8A5A3A", "#1E2128", "#2B4766",
    # row 1: accents
    "#E0353B", "#F28C28", "#FFD23A", "#8BD448", "#72AC67", "#378776", "#23B5A7", "#3EE6FF",
    "#2F6FE0", "#1E3A6E", "#7B4FD6", "#FF3FA4", "#CEAC76", "#614840", "#FFE9A8", "#FFFFFF",
    # row 2: more building colours
    "#F08A6E", "#C9B6E8", "#E6CFA1", "#9BA86A", "#B65C3E", "#E9EEF2", "#8EC5EE", "#5FB8B5",
    "#E9C46A", "#B8C2CC", "#2A2D33", "#EF7390", "#D23C8C", "#BBCED5", "#4A90C8", "#3FA76B",
    # row 3: ground-floor canopies and shadowed returns
    "#2B7778", "#B44932", "#313F49", "#A17255", "#DEB276",
]
R = {n: i for i, n in enumerate([
    "cream", "mint", "pink", "skyblue", "butter", "white", "stone", "conc",
    "conc_mid", "steel", "asphalt", "terracotta", "slate", "wood", "black", "glass",
    "red", "orange", "yellow", "lime", "leaf", "leaf_dark", "teal", "cyan",
    "blue", "navy", "purple", "magenta", "gold", "bark", "lamp", "pure",
    "coral", "lavender", "sand", "olive", "brick", "tile", "glass_light", "glass_teal",
    "glass_gold", "steel_light", "rubber", "pearl", "pearl_deep", "silver", "tank", "awning_green",
    "awning_jade", "awning_vermilion", "iron", "stone_shadow", "brass",
])}
DARK = 0.56  # bottom-of-ramp brightness


def srgb(h):
    return np.array(L.hex_srgb(h), np.float32)


def ramp_uv(name, shade):
    """UV inside ramp cell `name`; shade 1 = lit top, 0 = occluded bottom."""
    i = R[name]
    c, r = i % 16, i // 16
    u = (c * 16 + 8) / PAL
    row = r * 16 + 2.5 + (1.0 - max(0.0, min(1.0, shade))) * 11.0
    return (u, 1.0 - row / PAL)


# ----------------------------------------------------------------- palette: tiles
TILES = {}


def tile(name, x, y, w, h):
    TILES[name] = (x, y, w, h)
    return (x, y, w, h)


def tile_uv(name, fu, fv):
    """fu, fv in [0,1] across the tile (fv=0 bottom, 1 top) -> Blender UV."""
    x, y, w, h = TILES[name]
    u = (x + 0.5 + fu * (w - 1.0)) / PAL
    row = y + 0.5 + (1.0 - fv) * (h - 1.0)
    return (u, 1.0 - row / PAL)


def make_palette():
    img = np.zeros((PAL, PAL, 4), np.float32)
    img[..., 3] = 1.0
    img[..., :3] = srgb("#808080")
    # --- ramps
    for i, hx in enumerate(RAMPS):
        c, r = i % 16, i // 16
        base = srgb(hx)
        for k in range(16):
            t = min(1.0, max(0.0, (k - 2.5) / 11.0))
            f = 1.03 - t * (1.03 - DARK)
            img[r * 16 + k, c * 16:(c + 1) * 16, :3] = np.clip(base * f, 0, 1)

    def rect(x0, y0, x1, y1, col):
        img[y0:y1, x0:x1, :3] = srgb(col) if isinstance(col, str) else col

    def vgrad(x0, y0, x1, y1, a, b):
        a, b = srgb(a), srgb(b)
        for yy in range(y0, y1):
            t = (yy - y0) / max(1, y1 - y0 - 1)
            img[yy, x0:x1, :3] = a * (1 - t) + b * t

    def text(s, x, y, w, h, col, bold=0.6, size=64):
        cov = L.text_coverage(s, size, bold=bold)
        L.stamp(img, cov, x, y, srgb(col), fit=(w, h))

    def vtext(s, x, y, w, h, col, bold=0.6):
        n = len(s)
        ch = h // n
        for i, chs in enumerate(s):
            text(chs, x, y + i * ch, w, ch, col, bold)

    # band 64..95 -------------------------------------------------------------------
    # Histories of the two buildings read through continuous masonry, even
    # across the returns. A thin lintel shadow is baked into each window tile.
    def window(name, x, y, brick=False, lit=False):
        tile(name, x, y, 32, 32)
        wall = "#B76449" if brick else "#E2C9A5"
        mortar = "#CE8363" if brick else "#CFB38D"
        vgrad(x, y, x + 32, y + 32, "#83463A" if brick else "#988576", wall)
        rect(x, y + 4, x + 32, y + 32, wall)
        coursing = 3 if brick else 6
        for j in range(coursing, 32, coursing):
            rect(x, y + j, x + 32, y + j + 1, mortar)
            for k in range(4 * ((j // coursing) % 2), 32, 8 if brick else 16):
                rect(x + k, y + j - coursing + 1, x + k + 1, y + j, mortar)
        rect(x + 4, y + 23, x + 28, y + 30, "#88533E" if brick else "#AC9176")
        # Rounded arch for limestone, segmental brick arch for the red block.
        for i in range(22):
            dx = (i - 10.5) / 10.5
            arch = (1 - dx * dx) ** 0.5
            cap = round((9 - 6 * arch) if not brick else (6 - 2 * arch))
            rect(x + 5 + i, y + cap, x + 6 + i, y + 26, "#EFDDB9")
            if 2 <= i < 20:
                rect(x + 5 + i, y + cap + 2, x + 6 + i, y + 26, "#504737")
            if 4 <= i < 18:
                colors = ("#E7AE63", "#85573F") if lit else ("#71999B", "#223843")
                vgrad(x + 5 + i, y + cap + 4, x + 6 + i, y + 25, *colors)
        rect(x + 9, y + 12, x + 23, y + 13, "#3D4242")
        rect(x + 15, y + 7, x + 17, y + 25, "#3D4242")
        rect(x + 10, y + 14, x + 12, y + 21, "#FFD89D" if lit else "#96B8B6")
        rect(x + 14, y + 2, x + 18, y + 6, "#FFEDCF")
        rect(x + 4, y + 26, x + 28, y + 28, "#F0DDB7")
        rect(x + 5, y + 28, x + 27, y + 29, "#836047")

    window("stone_window", 0, 64)
    window("stone_lit", 32, 64, lit=True)
    window("brick_window", 64, 64, brick=True)
    window("brick_lit", 192, 208, brick=True, lit=True)

    # Behind the awnings, deep window shadows keep the interior visible.
    for x, name, glass, glow in [
        (96, "shop_a", "#30545A", "#DEAE64"),
        (160, "shop_b", "#51352E", "#EEA451"),
    ]:
        y = tile(name, x, 64, 64, 32)[1]
        rect(x, y, x + 64, y + 32, "#202E34")
        for panel in (3, 25, 47):
            right = min(panel + 18, 61)
            vgrad(x + panel, y + 4, x + right, y + 26, glass, glow)
            rect(x + panel, y + 9, x + right, y + 10, "#23353C")
            rect(x + panel + 2, y + 11, x + panel + 5, y + 22, "#F9D897")
            rect(x + panel + 6, y + 13, x + panel + 12, y + 16, "#FFE4A2")
            rect(x + panel, y + 22, x + right, y + 26, glass)
            for col in range(panel + 1, right - 2, 5):
                rect(x + col, y + 20, x + col + 3, y + 22, "#62452E")
        rect(x + 25, y + 25, x + 43, y + 31, "#4C352E")
        rect(x + 33, y + 9, x + 35, y + 30, "#322722")
        rect(x + 2, y + 7, x + 62, y + 8, "#C79D65")
        rect(x, y + 30, x + 64, y + 32, "#776351")

    for name, x, stripe in [("jade_canvas", 128, "#316F6B"), ("red_canvas", 160, "#A2422F")]:
        y = tile(name, x, 224, 32, 16)[1]
        for band in range(8):
            base = srgb(stripe if band % 2 == 0 else "#F8E1AF")
            for line in range(16):
                shade = 0.64 + 0.36 * math.sin((line + 1) * math.pi / 18.0)
                col = x + 4 * band
                rect(col, y + line, col + 4, y + line + 1, base * shade)
    # rooftop vent / AC grille
    x, y = tile("vent", 224, 64, 16, 16)[:2]
    rect(x, y, x + 16, y + 16, "#C9D1DA")
    for k in range(y + 2, y + 14, 2):
        rect(x + 2, k, x + 14, k + 1, "#6E7884")
    x, y = tile("ac", 240, 64, 16, 16)[:2]
    rect(x, y, x + 16, y + 16, "#E9EEF2")
    yy, xx = np.mgrid[0:12, 0:12]
    fan = ((xx - 5.5) ** 2 + (yy - 5.5) ** 2) < 25
    img[y + 2:y + 14, x + 2:x + 14][fan, :3] = srgb("#5B6573")
    rect(x + 7, y + 7, x + 9, y + 9, "#E9EEF2")
    # band 80..95 right: lit crown band + neon strip
    x, y = tile("crown", 224, 80, 32, 16)[:2]
    vgrad(x, y, x + 32, y + 16, "#9AF3FF", "#2FC6E8")
    rect(x, y + 7, x + 32, y + 9, "#FFFFFF")

    # band 96..127 ------------------------------------------------------------------
    # Tinted curtain glass. Wide reflections span multiple panes, so towers
    # hold together after reducing the texture to a few pixels at the horizon.
    for x, name, glass, mullion in [
        (0, "curtain_a", "#56829D", "#A4BAC4"),
        (32, "curtain_b", "#407B85", "#97B5AE"),
        (64, "curtain_c", "#405C73", "#AB916B"),
    ]:
        y = tile(name, x, 96, 32, 32)[1]
        base = srgb(glass)
        for j in range(32):
            for i in range(32):
                shine = 0.17 if (i - j // 2) % 32 < 8 else 0.0
                shade = 0.89 + 0.1 * ((i // 8 + j // 16) % 3)
                img[y + j, x + i, :3] = base * shade + shine
        for i in range(0, 32, 8):
            rect(x + i, y, x + i + 1, y + 32, mullion)
        for j in range(0, 32, 16):
            rect(x, y + j, x + 32, y + j + 2, "#38546A")
            rect(x, y + j + 2, x + 32, y + j + 3, mullion)
        if name == "curtain_c":
            rect(x + 17, y + 4, x + 23, y + 15, "#D8AD74")
    # coin face: gold disc with a raised star
    x, y = tile("coin", 96, 96, 32, 32)[:2]
    rect(x, y, x + 32, y + 32, "#E8B530")
    yy, xx = np.mgrid[0:32, 0:32]
    rr = np.hypot(xx - 15.5, yy - 15.5)
    img[y:y + 32, x:x + 32][rr < 15, :3] = srgb("#FFD54A")
    img[y:y + 32, x:x + 32][(rr < 13) & (rr > 11.5), :3] = srgb("#C9921C")
    ang = np.arctan2(yy - 15.5, xx - 15.5) + math.pi / 2
    star_r = 9.5 * (0.55 + 0.45 * np.cos(5 * ang) ** 2)
    img[y:y + 32, x:x + 32][rr < star_r, :3] = srgb("#FFF3B0")
    # vertical signs
    x, y = tile("sign_tea", 128, 96, 16, 48)[:2]
    rect(x, y, x + 16, y + 48, "#D8282E")
    rect(x + 1, y + 1, x + 15, y + 47, "#F7D774")
    rect(x + 2, y + 2, x + 14, y + 46, "#D8282E")
    vtext("茶餐厅", x + 2, y + 3, 12, 42, "#FFE76A", bold=0.3)
    x, y = tile("sign_rest", 144, 96, 16, 48)[:2]
    rect(x, y, x + 16, y + 48, "#1E5E46")
    rect(x + 1, y + 1, x + 15, y + 47, "#E8B530")
    rect(x + 2, y + 2, x + 14, y + 46, "#1E5E46")
    vtext("酒楼", x + 2, y + 4, 12, 40, "#FFD54A", bold=0.3)
    # balcony railing (white balusters over dark interior), barrier stripes, checker, chevrons
    x, y = tile("rail", 160, 96, 32, 16)[:2]
    rect(x, y, x + 32, y + 16, "#34414A")
    rect(x, y, x + 32, y + 2, "#C6AD86")
    rect(x, y + 13, x + 32, y + 16, "#7D7262")
    for k in range(x + 1, x + 32, 4):
        rect(k, y + 2, k + 1, y + 13, "#998D7B")
    x, y = tile("stripes", 160, 112, 32, 16)[:2]
    for k in range(-16, 32):
        for j in range(16):
            xx2 = x + k + j
            if x <= xx2 < x + 32:
                img[y + j, xx2, :3] = srgb("#E0353B") if ((k // 4) % 2 == 0) else srgb("#F6F4EE")
    x, y = tile("checker", 192, 96, 32, 16)[:2]
    for j in range(2):
        for k in range(8):
            rect(x + k * 4, y + j * 8, x + k * 4 + 4, y + j * 8 + 8, "#FFFFFF" if (j + k) % 2 == 0 else "#1E2128")
    x, y = tile("chevron", 192, 112, 32, 16)[:2]
    rect(x, y, x + 32, y + 16, "#1E3A6E")
    for k in range(3):
        for j in range(16):
            off = abs(j - 7.5) * 0.6
            x0 = int(x + 3 + k * 10 + off)
            rect(x0, y + j, x0 + 4, y + j + 1, "#3EE6FF" if k != 1 else "#FFD23A")
    x, y = tile("sign_speed", 224, 96, 32, 16)[:2]
    vgrad(x, y, x + 32, y + 16, "#3A1D6E", "#1E0E3E")
    rect(x, y, x + 32, y + 1, "#FF3FA4")
    rect(x, y + 15, x + 32, y + 16, "#FF3FA4")
    text("极速", x + 3, y + 2, 26, 12, "#FF8AD0", bold=0.5)
    x, y = tile("tank", 224, 112, 32, 16)[:2]
    vgrad(x, y, x + 32, y + 16, "#6FB2E6", "#2F6FA8")
    for k in (y + 4, y + 11):
        rect(x, k, x + 32, k + 1, "#24557F")

    # band 128..159 -----------------------------------------------------------------
    x, y = tile("sign_shop", 0, 128, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#173E43")
    rect(x + 2, y + 1, x + 62, y + 2, "#B99059")
    rect(x + 2, y + 14, x + 62, y + 15, "#B99059")
    text("海棠茶楼", x + 7, y + 2, 50, 12, "#FFE6A1", bold=0.55)
    x, y = tile("marquee", 64, 128, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#D1A160")
    rect(x, y + 2, x + 64, y + 14, "#FFF0BB")
    for lamp in range(x + 1, x + 64, 4):
        rect(lamp, y, lamp + 2, y + 2, "#FFDE7C")
        rect(lamp, y + 14, lamp + 2, y + 16, "#FFDE7C")
    text("CINEMA", x + 7, y + 3, 50, 10, "#622F25", bold=0.4)
    x, y = tile("sign_noodle", 160, 128, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#992D22")
    rect(x + 2, y + 1, x + 62, y + 2, "#EBCB7C")
    rect(x + 2, y + 14, x + 62, y + 15, "#EBCB7C")
    text("江畔面馆", x + 7, y + 2, 50, 12, "#FFEBBF", bold=0.6)
    x, y = tile("sign_cart", 0, 144, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#FFD23A")
    rect(x, y + 12, x + 64, y + 16, "#E0353B")
    text("CITYCART", x + 3, y + 1, 58, 11, "#1E2128", bold=0.8)
    x, y = tile("sign_gate", 64, 144, 128, 16)[:2]
    rect(x, y, x + 128, y + 16, "#1E2128")
    rect(x, y, x + 128, y + 2, "#FFD23A")
    rect(x, y + 14, x + 128, y + 16, "#FFD23A")
    text("检查点", x + 6, y + 2, 46, 12, "#FFFFFF", bold=0.6)
    text("CHECKPOINT", x + 56, y + 3, 68, 10, "#3EE6FF", bold=0.4)
    x, y = tile("sign_bund", 192, 144, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#E0353B")
    text("外滩赛道", x + 4, y + 2, 56, 12, "#FFF3B0", bold=0.6)

    # band 160..255 -----------------------------------------------------------------
    x, y = tile("billboard", 0, 160, 128, 64)[:2]
    # Vintage ferry poster, viewed broadside on a street corner.
    rect(x, y, x + 128, y + 64, "#D6AD71")
    rect(x + 2, y + 2, x + 126, y + 62, "#173B49")
    vgrad(x + 5, y + 5, x + 123, y + 45, "#397379", "#FFB673")
    yy, xx = np.mgrid[0:64, 0:128]
    sunset = (xx - 93) ** 2 + (yy - 26) ** 2 < 17 ** 2
    img[y:y + 64, x:x + 128][sunset, :3] = srgb("#FEE1A1")
    for center, width, height in [(68, 8, 14), (77, 6, 25), (82, 5, 12), (105, 9, 18), (114, 12, 14)]:
        rect(x + center - width // 2, y + 46 - height, x + center + width // 2, y + 46, "#163746")
    rect(x + 76, y + 13, x + 78, y + 30, "#163746")
    for j in range(3):
        rect(x + 70 + j * 6, y + 48 + j * 4, x + 115 - j * 8, y + 50 + j * 4, "#BE9963")
    text("浦江", x + 9, y + 10, 49, 27, "#FFF0BE", bold=0.95)
    text("FERRY", x + 11, y + 47, 43, 10, "#FFD89A", bold=0.6)
    x, y = tile("helipad", 128, 160, 64, 64)[:2]
    rect(x, y, x + 64, y + 64, "#5B6573")
    yy, xx = np.mgrid[0:64, 0:64]
    rr = np.hypot(xx - 31.5, yy - 31.5)
    img[y:y + 64, x:x + 64][(rr < 28) & (rr > 24), :3] = srgb("#FFD23A")
    rect(x + 20, y + 18, x + 26, y + 46, "#FFFFFF")
    rect(x + 38, y + 18, x + 44, y + 46, "#FFFFFF")
    rect(x + 26, y + 29, x + 38, y + 35, "#FFFFFF")
    x, y = tile("podium", 192, 160, 64, 32)[:2]
    rect(x, y, x + 64, y + 32, "#ABAEA9")
    vgrad(x + 3, y + 3, x + 61, y + 27, "#254C5A", "#6B929A")
    vgrad(x + 17, y + 11, x + 47, y + 27, "#785239", "#DDAE74")
    rect(x + 8, y + 8, x + 55, y + 11, "#223541")
    for k in range(x + 3, x + 61, 7):
        rect(k, y + 3, k + 1, y + 27, "#293E49")
    rect(x, y + 27, x + 64, y + 32, "#50616C")
    x, y = tile("lamp_face", 192, 192, 16, 16)[:2]
    rect(x, y, x + 16, y + 16, "#FFF6D6")
    rect(x + 3, y + 3, x + 13, y + 13, "#FFFFFF")
    x, y = tile("neon_cyan", 208, 192, 16, 16)[:2]
    vgrad(x, y, x + 16, y + 16, "#BFF8FF", "#3EE6FF")
    x, y = tile("neon_pink", 224, 192, 16, 16)[:2]
    vgrad(x, y, x + 16, y + 16, "#FFD0EA", "#FF3FA4")
    x, y = tile("hazard", 240, 192, 16, 16)[:2]
    for j in range(16):
        for k in range(16):
            img[y + j, x + k, :3] = srgb("#FFD23A") if ((j + k) // 4) % 2 == 0 else srgb("#1E2128")
    x, y = tile("sign_bank", 0, 224, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#F6F4EE")
    rect(x, y, x + 3, y + 16, "#E0353B")
    text("上海银行", x + 6, y + 2, 54, 12, "#B8232A", bold=0.6)
    x, y = tile("sign_mall", 64, 224, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#1E2128")
    text("陆家嘴中心", x + 3, y + 2, 58, 12, "#E8C36A", bold=0.5)
    x, y = tile("signal_tower", 224, 208, 16, 48)[:2]
    rect(x, y, x + 16, y + 48, "#CA8A55")
    rect(x + 1, y + 1, x + 15, y + 47, "#853430")
    vtext("星光影院", x + 2, y + 2, 12, 44, "#FFEDB2", bold=0.45)
    return img


def write_png_rgba(path, arr_u8):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    h, w, _ = arr_u8.shape
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        raw.extend(arr_u8[y].tobytes())

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(bytes(raw), 6)))
        f.write(chunk(b"IEND", b""))


def make_road(path, theme="metro"):
    """One seamless 18 m repeat. Cross sections use 512 normalized texture units."""
    size = 1024
    rng = np.random.default_rng(77)
    units = (np.arange(size, dtype=np.float32) + 0.5) * (512.0 / size)
    x, y = units[None, :], units[:, None]
    edge = np.minimum(x, 512.0 - x)

    def texture(rows, columns):
        # Wrapping on both axes keeps the aggregate continuous at the lap join.
        sample = rng.uniform(-1, 1, (rows, columns))
        px = units * (columns / 512)
        py = units * (rows / 512)
        strips = np.array([np.interp(px, np.arange(columns), row, period=columns) for row in sample])
        return np.array([np.interp(py, np.arange(rows), col, period=rows) for col in strips.T], np.float32).T

    # Three scales of stone, with occasional reflective chips and a coarser
    # binder. Mid-frequency variation still reads when mipmapped on handheld.
    grains = rng.uniform(-1, 1, (size, size)).astype(np.float32)
    stone = texture(310, 340)
    flecks = np.clip((stone + grains * 0.65 - 0.68) * 2.2, 0, 1)
    grit = 7 * grains + 8 * stone + 18 * flecks + 6 * texture(115, 130)
    grain_wash = texture(18, 23)
    asphalt = grit + 7 * texture(6, 10) + 6 * grain_wash + 4 * texture(8, 72)
    drift = texture(7, 6)
    # Rubber polishes the busy lines and stays patchier at the shoulders.
    for cx, phase in ((149, 1.8), (363, 3.1)):
        lane = x - cx - 6 * np.sin(math.tau * y / 512 + phase)
        tire = np.abs(lane) - 22 + 3 * drift
        asphalt -= (12 + 5 * grain_wash) * np.exp(-(tire / 17) ** 2)
        asphalt += 4 * np.exp(-(lane / 14) ** 2)
    skid = np.zeros_like(asphalt)
    for center, offset, slope in ((103, 143, -0.30), (317, 392, 0.80), (414, 187, -0.32)):
        dz = y - offset
        arc = x - center - slope * dz - 0.0018 * dz**2
        tread = np.abs(arc) - 17
        fade = np.maximum(0, 1 - (dz / 108) ** 2)
        streaks = 0.64 + 0.36 * np.sin(tread * 4.5)
        skid += (10 + 7 * streaks) * fade * np.exp(-(tread / 4.4) ** 2)
    asphalt -= skid

    # Narrow tar repairs fade before reaching the racing line. No transverse
    # seam across the whole road that could be confused with a timing line.
    asphalt -= 12 * np.exp(-np.maximum(edge - 38, 0) / 15)
    for seam_x, start_y, slope in ((86, 308, 0.27), (454, 91, -0.46)):
        dx = x - seam_x
        seam = y - start_y - dx * slope + grain_wash * 4 + stone * 0.95
        falloff = np.clip(1 - np.abs(dx / 66), 0, 1) * np.clip(1 - np.abs(seam / 52), 0, 1)
        asphalt += falloff * (3 * np.sign(seam) - 24 * np.exp(-(seam / 1.1) ** 2))
    # Fine aggregate blends into broader pressure bands at 448x336.
    # The two expansion joints along the lane follow the sealed wheel paths.
    for line in (68, 444):
        cut = np.abs(x - line - 1.2 * drift - .33 * stone)
        asphalt -= 13 * np.maximum(0, 1 - cut/1.6)
        asphalt += 4 * np.maximum(0, 1 - np.abs(cut - 2)/1.1)
    surface = {"metro":[63,70,79], "courtyard":[73,76,77], "viaduct":[54,62,80]}[theme]
    if theme == "viaduct":
        # Grooved friction coat at the outer shoulders of the sloping deck.
        channels = np.exp(-((edge - 89) / 26)**2)
        asphalt += channels * np.interp((y*96/512)%1,[0,.18,.42,.91,1],[-13,8,1,1,-13])
    rgb = np.array(surface, np.float32) + asphalt[..., None]
    # Paint is abraded irregularly along the edges and picked out by grit.
    worn = 0.94 - 0.20 * grain_wash + 0.15 * grains + 0.21 * stone
    wobble = stone * 0.40 + grains * 0.18
    dash = np.maximum(np.abs(x - 256) - 3.25, np.abs((y + 83) % 256 - 128) - 52)
    shoulder = np.abs(edge - 46) - 3
    for distance, pigment in ((dash, [218, 208, 177]), (shoulder, [233, 228, 207])):
        paint = np.clip(0.4 - distance + wobble, 0, 1) * np.clip(worn - skid * 0.015, 0.21, 1)
        rgb += paint[..., None] * (np.array(pigment) - rgb)

    # Resin studs set in a tar recess. The bright chamfer, twin glass
    # lenses and short cast shadow are baked at the same scale as the paint.
    for cx in (55, 457, 256):
        dx=x-cx
        dy=(y+(45 if cx==256 else 11))%(256 if cx==256 else 128)-6
        area=np.maximum(np.abs(dx),np.abs(dy))
        shade=np.maximum(np.abs(dx-1),np.abs(dy-1.5))
        rgb[shade<4.8]*=.52
        rgb[area<4.4]=[30,33,39]
        rgb[area<3.55]=[147,146,132]
        rgb[(area<3.5)&(dy<-2)]=[237,230,189]
        lens=(np.abs(np.abs(dx)-1.6)<1.25)&(np.abs(dy)<1.6)
        rgb[lens]=[255,187,45] if cx!=256 else [240,251,248]
    # Keep this cross-section aligned with the raised rumble strip in render3d.
    # Each three-metre painted span comprises four ridged concrete ribs.
    band = 40 * size // 512
    u = units[:band][None, :]
    span = y * (6.0 / 512)
    rib = (span * 4) % 1.0
    joints = np.minimum(span % 1, 1 - span % 1)
    slab = np.where((span // 1) % 2 > 0, [219, 209, 188], [201, 64, 43])
    face = np.interp(u, [0, 8, 9, 10, 12, 29, 31, 33, 35, 36, 40],
                     [0.6, 0.6, 0.46, 0.86, 1.09, 1.0, 1.07, 0.90, 0.58, 0.79, 0.88])
    groove = np.interp(rib, [0, 0.05, 0.105, 0.21, 0.91, 1],
                       [0.62, 0.73, 1.15, 1.04, 0.99, 0.79])
    fine = grit[:, :band]
    wear = texture(48, 72)[:, :band] + 0.25 * grains[:, :band]
    stroke = np.exp(-((u - 30 - 4 * drift[:, :band]) / 6) ** 2)
    edge_loss = np.clip(0.72 - np.abs(u - 33) * 0.16, 0, 1)
    chip = np.clip((wear + stroke * 0.28 + edge_loss - 0.82) * 1.6, 0, 0.88)
    coating = slab[:, None, :] * (1 - chip[..., None]) + chip[..., None] * [126, 126, 121]
    pigment = coating * (face * groove * (1 - 0.23 * stroke))[..., None] + fine[..., None] * 0.75
    pigment[joints[:, 0] < 0.011] *= 0.45
    gutter = np.interp(u, [0, 8, 9, 35, 36, 37, 39, 40], [49, 54, 22, 25, 74, 40, 51, 54])
    filler = (gutter + fine * 0.6)[..., None] + [0, 5, 10]
    rgb[:, :band] = np.where(((u > 9) & (u < 35))[..., None], pigment, filler)
    road = np.full((size, size, 4), 255, dtype=np.uint8)
    road[..., :3] = np.clip(rgb, 0, 255).astype(np.uint8)
    # The last 80 columns sit beyond the asphalt UVs. Store the paint and
    # boost-pad swatches here so all road markings use the same material.
    chip = np.clip(0.40 * grains[:, -80:] + stone[:, -80:] - 0.38, 0, 1)
    chalk = 228 + grit[:, -80:] * 1.1 - 16 * grain_wash[:, -80:] - 112 * chip
    road[:, -80:, :3] = np.clip(chalk[..., None], 40, 255).astype(np.uint8)
    make_pad(road[594:742, -80:], grit[594:742, -80:], chip[594:742])
    # Leave a dark guard band so the chalk swatch does not bleed into the
    # track at grazing angles when the GPU samples the smaller mip levels.
    road[:, -80:-76] = road[:, -81:-80]
    # Expansion joints use a rotated tile in the spare road atlas gutter.
    # Each repetition is a 92 cm galvanized plate with alternating teeth.
    plate=road[800:928, 948:1016, :3]
    z,q=np.mgrid[:128,:68]
    p=np.abs(q-33.5)
    steel=np.interp(p,[0,5,7,9,13,15,23,24,26,28,33],
                    [20,24,72,172,114,88,137,174,71,35,43])
    teeth=(p<10)&(((z//8)%2==0)==(q<34))
    steel[teeth]=154
    steel[(p>7)&(p<25)&(z%32<2)]*=.68
    rivets=(p-19)**2+((z%32)-15)**2
    steel[rivets<22]=39
    steel[rivets<10]=193
    steel[(rivets<6)&(z%32<15)]=238
    plate[:]=np.clip(steel[...,None]+[0,6,10]+grit[800:928,948:1016,None]*.46,0,255)
    write_png_rgba(path,road)
    make_paving(os.path.join(os.path.dirname(path),"paving.png"), road, theme)
    if theme=="metro":
        make_plaza(os.path.join(os.path.dirname(path),"plaza.png"))


def make_plaza(path):
    """Staggered setts across the 14-metre ground tile behind the pavement."""
    rng = np.random.default_rng(313)
    y, x = np.mgrid[:256, :256]
    row = y // 16
    along = (x + 16 * (row % 2)) % 256
    stone = rng.uniform(-17, 13, (16, 8))[row, along // 32]
    seams = np.minimum(np.minimum(along % 32, 31 - along % 32), np.minimum(y % 16, 15 - y % 16))
    value = 212 + stone + rng.normal(0, 6, x.shape)
    value += np.interp(seams, [0, 1, 2], [-54, 11, 0])
    value[(row % 8 == 0) | (row % 8 == 7)] -= 22
    tile = np.full((256, 256, 4), 255, dtype=np.uint8)
    tile[..., :3] = np.clip(value[..., None], 0, 255).astype(np.uint8)
    # Untiled faces in this batch (quay and tree line) use a white texel.
    tile[126:130, 126:130] = 255
    write_png_rgba(path, tile)


def make_pad(tile, grit, wear):
    """A ribbed inlaid boost panel. V increases along the direction of travel."""
    y, x = np.mgrid[:148, :80]
    side = np.minimum(x, 79 - x)
    end = np.minimum(y, 147 - y)
    surface = np.empty((*side.shape, 3), dtype=np.float32)
    surface[:] = [30, 45, 56]
    surface[y % 6 < 2] += 12
    frame = np.minimum(side, end)
    surface[frame < 11] = [78, 92, 103]
    surface[frame < 9] = [220, 147, 47]
    surface[frame < 6] = [35, 39, 48]
    for cy in [29, 71, 113]:
        ridge = y - cy - (side - 12) * 0.57
        arrow = (side >= 14) & (side <= 39)
        surface[arrow & (ridge >= -6) & (ridge < 7)] = [24, 108, 115]
        surface[arrow & (ridge >= -3) & (ridge < 5)] = [58, 223, 214]
        surface[arrow & (ridge >= 3) & (ridge < 5)] = [208, 255, 231]
    surface[(side >= 7) & (side < 10) & (y % 14 < 6) & (end > 11)] = [61, 66, 72]
    for row in (11, 73, 136):
        radius_sq = (side - 10) ** 2 + (y - row) ** 2
        surface[radius_sq < 11] = [29, 36, 40]
        surface[radius_sq < 5] = [212, 203, 175]
    tile[..., :3] = np.clip(surface + (grit * 0.45 - 35 * wear)[..., None], 0, 255).astype(np.uint8)


def make_paving(path, road, theme="metro"):
    """Cross-section atlas from the lane outwards. See render3d/paving.rs."""
    height, width = 1024, 512
    rng = np.random.default_rng(238)
    y, x = np.mgrid[:height, :width]
    grit = rng.normal(0, 4.7, (height, width))
    # Low-contrast grain in the stone persists below the texture's first mip.
    grain = rng.normal(0, 2.0, (height // 4, width // 4)).repeat(4, 0).repeat(4, 1)
    color = np.zeros((height, width, 3), dtype=np.float32)
    color[:] = [65, 68, 71]

    # A slanted strip brings the paint up to the drainage channel. Its edge
    # texels are duplicated so the mip chain stays dark at the asphalt seam.
    color[:, :64] = road[:, 79:15:-1, :3]
    color[:, 64:98] = [75, 78, 78]
    color[:, 64:98] += np.interp(
        np.arange(34), [0, 2, 4, 9, 20, 27, 33], [-35, 24, 4, 0, -5, -19, -45]
    )[None, :, None]

    # Kerb riser, bevel and cap share a continuous joint every 1.5 metres.
    joint = y * 12 / height
    variation = rng.uniform(-12, 11, 12)[joint.astype(int)]
    stone = np.interp(
        np.arange(98, 164), [98, 101, 117, 119, 122, 128, 130, 134, 155, 159, 162, 163],
        [45, 95, 154, 151, 200, 210, 229, 198, 195, 179, 109, 80],
    )
    color[:, 98:164] = stone[None, :, None] + variation[:, 98:164, None] + [4, 1, -6]
    phase = (joint % 1.0) * (height / 12)
    cut = np.interp(phase, [0, 1.2, 2.7, 4.6, 80, 83.2, 85.34], [0.36, 0.45, 1.15, 1.0, 1.0, 0.66, 0.36])
    color[:, 86:164] *= cut[:, 86:164, None]

    # Warm granite pavers, laid in offset courses. Dark joints have a narrow
    # sunward lip rather than a black outline around every stone.
    for row in range(5):
        start = 164 + row * 44
        local = np.s_[:, start:start + 44]
        along = ((y[local] + (32 if row % 2 else 0)) % height)
        tile = rng.uniform(-9, 10, 16)[along // 64]
        groove = np.interp(along % 64, [0, 1, 2, 3, 60, 62, 63], [0.53, 0.75, 1.12, 1, 1, 0.91, 0.60])
        course = np.interp(np.arange(44), [0, 1, 3, 40, 42, 43], [0.58, 1.16, 1, 1, 0.87, 0.65])
        tint = np.array([171, 160, 142]) - row * np.array([6, 5, 3])
        color[local] = (tint + tile[..., None]) * (course * groove)[..., None]

    if theme=="courtyard":
        # Stretcher-bond fired grey brick with blue limestone coping.
        i,j=x[:,164:384]-164,y[:,164:384]
        row=i//22
        along=(j+16*(row%2))%1024
        slab=rng.uniform(-10,10,(10,32))[row,along//32]
        bricks=np.interp(along%32,[0,1,2,28,30,31],[.42,1.12,1,1,.88,.55])
        side=np.interp(i%22,[0,1,2,18,20,21],[.48,1.13,1,1,.83,.48])
        color[:,164:384]=([140,151,152]+slab[...,None])*(bricks*side)[...,None]
        color[:,98:164]*=[.78,.89,.95]
    if theme=="viaduct":
        color[:,164:384]*=[.72,.85,1.04]
        spans=(x>=254)&(x<384)
        color[spans & (y%128<8)]=[46,62,77]
        color[spans & (y%128==6)]=[153,167,169]
    # Broken amber guide blocks along the pavement, scuffed at slab joints.
    guide = (x >= 209) & (x < 235)
    ribs = np.interp((x % 6), [0, 1, 2, 3, 5], [0.71, 1.00, 1.12, 0.97, 0.8])
    color[guide] = (ribs[guide, None] * [200, 149, 70]) * cut[guide, None]

    # Framed drain covers, crossbars, bolt heads and a recessed throat.
    for offset in (55, 558):
        color[offset:offset + 86, 64:99] = [33, 40, 45]
        color[offset + 2:offset + 84, 66:97] = [129, 132, 126]
        color[offset + 4:offset + 82, 68:95] = [58, 66, 70]
        for slot in range(offset + 9, offset + 79, 7):
            color[slot:slot + 3, 70:94] = [21, 29, 36]
            color[slot + 3:slot + 5, 70:94] = [129, 132, 129]
        color[offset + 5:offset + 81, 81:83] = [105, 114, 113]
        for row in (offset + 5, offset + 78):
            for col in (69, 91):
                color[row:row + 3, col:col + 2] = [194, 188, 168]
        color[offset + 5:offset + 81, 98:108] = [35, 41, 44]
        color[offset + 7:offset + 79, 108:110] = [146, 150, 147]

    # Water shutoff lid set into the paving. The asymmetric position helps
    # the eye follow the repeating slab course through the turn.
    radius = np.hypot(x - 288, y - 332)
    hatch = radius < 29
    surface = np.interp(radius[hatch], [0, 19, 20, 23, 24, 26, 28], [80, 85, 62, 53, 119, 130, 41])
    emboss = ((x[hatch] + y[hatch]) % 7 < 2) & (radius[hatch] < 18)
    color[hatch] = (surface + emboss * 20)[:, None] + [0, 5, 8]

    # Alternating amber reflectors in steel frames along the bevel,
    # embedded gutter channels and an iron lattice around the hatch.
    y0=(y+37)%256-13
    plate=np.maximum(np.abs(x-146)/10,np.abs(y0)/10)
    color[plate<1.2]=[59,64,69]
    color[plate<1.0]=[210,199,154]
    color[plate<.81]=[62,68,73]
    color[plate<.63]=[252,158,33]
    color[(plate<.55)&(y0<0)]=[255,232,127]
    color[(x>=66)&(x<=97)&((y%128)==18)]*=.62
    color[(radius<18)&((x-y)%9==0)]=[42,48,52]
    # Service apron uses the last quarter of the atlas. Weathered ivory lane
    # edges and expansion joints distinguish the pit from the through lane.
    lane = np.s_[:, 384:]
    lane_x = x[lane] - 384
    lane_y = y[lane]
    rubber = np.exp(-((np.abs(lane_x - 65) - 21) / 7) ** 2)
    panels = rng.uniform(-6, 5, 8)[lane_y // 128]
    color[lane] = [60, 108, 113] + (panels - rubber * 14)[..., None]
    color[lane][lane_y % 128 < 3] *= 0.63
    color[lane][(lane_x >= 6) & (lane_x <= 9)] = [235, 214, 164]
    color[lane][(lane_x > 112) & (lane_x < 117)] = [208, 215, 199]
    color[lane][(lane_x >= 100) & (lane_x <= 112) & (lane_y % 256 < 6)] = [208, 215, 199]
    color[lane][lane_x > 120] *= 0.59

    color[:, 64:] += (grit + grain)[:, 64:, None]
    atlas = np.full((height, width, 4), 255, dtype=np.uint8)
    atlas[..., :3] = np.clip(color, 0, 255).astype(np.uint8)
    write_png_rgba(path, atlas)


# ----------------------------------------------------------------- geometry builder
class Kit:
    """Accumulates one block's geometry in a single bmesh with palette UVs."""

    def __init__(self, ao_h):
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.ao_h = ao_h

    def shade_of(self, p, n, lift=0.0):
        if n.z < -0.5:
            return 0.05
        base = min(1.0, max(0.0, (p.z + lift) / self.ao_h)) ** 0.7
        if n.z > 0.5:
            base = max(base, 0.85)
        return 0.18 + 0.82 * base

    def face(self, pts, ramp=None, uvs=None, shade=None, lift=0.0, smooth=False):
        vs = [self.bm.verts.new(Vector(p)) for p in pts]
        f = self.bm.faces.new(vs)
        f.normal_update()
        f.smooth = smooth
        for i, loop in enumerate(f.loops):
            if uvs is not None:
                loop[self.uv].uv = uvs[i]
            else:
                s = shade if shade is not None else self.shade_of(Vector(pts[i]), f.normal, lift)
                loop[self.uv].uv = ramp_uv(ramp, s)
        return f

    def quad_tile(self, p0, p1, p2, p3, tile_name, n=1):
        """p0 bottom-left, p1 bottom-right, p2 top-right, p3 top-left (seen from the front).
        n > 1 repeats the tile n times across (the palette is clamped, so repeats are separate quads)."""
        p0, p1, p2, p3 = (Vector(p) for p in (p0, p1, p2, p3))
        for i in range(n):
            a, b = i / n, (i + 1) / n
            q = [p0.lerp(p1, a), p0.lerp(p1, b), p3.lerp(p2, b), p3.lerp(p2, a)]
            self.face([tuple(v) for v in q], uvs=[tile_uv(tile_name, 0, 0), tile_uv(tile_name, 1, 0),
                                                  tile_uv(tile_name, 1, 1), tile_uv(tile_name, 0, 1)])

    def box(self, c, s, ramp, top=True, bottom=False, sides="nsew", tiles=None, shade=None, lift=0.0):
        """Axis-aligned box. tiles: {'n'|'s'|'e'|'w': (tile, nx, ny)} replaces that side by a tiled grid.
        s = -Y (front, street side), n = +Y, e = +X, w = -X."""
        cx, cy, cz = c
        hx, hy, hz = s[0] / 2, s[1] / 2, s[2] / 2
        x0, x1, y0, y1, z0, z1 = cx - hx, cx + hx, cy - hy, cy + hy, cz - hz, cz + hz
        side_def = {
            "s": ((x0, y0), (x1, y0)), "e": ((x1, y0), (x1, y1)),
            "n": ((x1, y1), (x0, y1)), "w": ((x0, y1), (x0, y0)),
        }
        tiles = tiles or {}
        for k in sides:
            (ax, ay), (bx, by) = side_def[k]
            if k in tiles:
                tname, nx, ny = tiles[k]
                self.grid((ax, ay), (bx, by), z0, z1, nx, ny, tname)
            else:
                self.face([(ax, ay, z0), (bx, by, z0), (bx, by, z1), (ax, ay, z1)], ramp, shade=shade, lift=lift)
        if top:
            self.face([(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], ramp, shade=shade)
        if bottom:
            self.face([(x0, y1, z0), (x1, y1, z0), (x1, y0, z0), (x0, y0, z0)], ramp, shade=shade)

    def grid(self, a, b, z0, z1, nx, ny, tname):
        ax, ay = a
        bx, by = b
        for i in range(nx):
            t0, t1 = i / nx, (i + 1) / nx
            pa = (ax + (bx - ax) * t0, ay + (by - ay) * t0)
            pb = (ax + (bx - ax) * t1, ay + (by - ay) * t1)
            for j in range(ny):
                za = z0 + (z1 - z0) * j / ny
                zb = z0 + (z1 - z0) * (j + 1) / ny
                self.quad_tile((pa[0], pa[1], za), (pb[0], pb[1], za), (pb[0], pb[1], zb), (pa[0], pa[1], zb), tname)

    def board(self, c, w, h, d, tname, ramp="black", axis="y", both=True):
        """Sign board: textured on the front (and back) faces, ramp-coloured edges.
        axis='y': faces -Y/+Y (front to the street); axis='x': faces -X/+X (perpendicular to the facade)."""
        cx, cy, cz = c
        if axis == "y":
            self.box(c, (w, d, h), ramp, top=True, sides="ew")
            y0, y1 = cy - d / 2, cy + d / 2
            self.quad_tile((cx - w / 2, y0, cz - h / 2), (cx + w / 2, y0, cz - h / 2), (cx + w / 2, y0, cz + h / 2), (cx - w / 2, y0, cz + h / 2), tname)
            if both:
                self.quad_tile((cx + w / 2, y1, cz - h / 2), (cx - w / 2, y1, cz - h / 2), (cx - w / 2, y1, cz + h / 2), (cx + w / 2, y1, cz + h / 2), tname)
        else:
            self.box(c, (d, w, h), ramp, top=True, sides="ns")
            x0, x1 = cx - d / 2, cx + d / 2
            self.quad_tile((x1, cy - w / 2, cz - h / 2), (x1, cy + w / 2, cz - h / 2), (x1, cy + w / 2, cz + h / 2), (x1, cy - w / 2, cz + h / 2), tname)
            if both:
                self.quad_tile((x0, cy + w / 2, cz - h / 2), (x0, cy - w / 2, cz - h / 2), (x0, cy - w / 2, cz + h / 2), (x0, cy + w / 2, cz + h / 2), tname)

    def cyl(self, c, r, h, ramp, segs=8, r2=None, top=True, bottom=False, shade=None):
        cx, cy, cz = c
        r2 = r if r2 is None else r2
        ring0 = [(cx + r * math.cos(a), cy + r * math.sin(a), cz) for a in (k / segs * math.tau for k in range(segs))]
        ring1 = [(cx + r2 * math.cos(a), cy + r2 * math.sin(a), cz + h) for a in (k / segs * math.tau for k in range(segs))]
        for k in range(segs):
            j = (k + 1) % segs
            self.face([ring0[k], ring0[j], ring1[j], ring1[k]], ramp, shade=shade)
        if top and r2 > 1e-4:
            self.face(ring1, ramp, shade=shade)
        if bottom:
            self.face(list(reversed(ring0)), ramp, shade=shade)

    def sphere(self, c, r, ramp, segs=8, rings=5, scale=(1, 1, 1), shade_by_z=True):
        cx, cy, cz = c
        pts = []
        for i in range(rings + 1):
            ph = -math.pi / 2 + math.pi * i / rings
            ring = []
            for k in range(segs):
                a = k / segs * math.tau
                ring.append((cx + r * scale[0] * math.cos(ph) * math.cos(a), cy + r * scale[1] * math.cos(ph) * math.sin(a), cz + r * scale[2] * math.sin(ph)))
            pts.append(ring)
        for i in range(rings):
            for k in range(segs):
                j = (k + 1) % segs
                if i == 0:
                    quad = [pts[0][0], pts[1][j], pts[1][k]]
                elif i == rings - 1:
                    quad = [pts[i][k], pts[i][j], pts[i + 1][0]]
                else:
                    quad = [pts[i][k], pts[i][j], pts[i + 1][j], pts[i + 1][k]]
                # shade: lit on top, dark underneath (canopy / sphere AO)
                vs = [self.bm.verts.new(Vector(p)) for p in quad]
                f = self.bm.faces.new(vs)
                f.smooth = True
                for loop, p in zip(f.loops, quad):
                    t = (p[2] - (cz - r * scale[2])) / (2 * r * scale[2])
                    loop[self.uv].uv = ramp_uv(ramp, 0.15 + 0.85 * t)

    def prism_y(self, poly_xz, y0, y1, ramp, front_tile=None):
        """Polygon in XZ extruded along Y (front face at y0 = street side)."""
        n = len(poly_xz)
        front = [(x, y0, z) for (x, z) in poly_xz]
        back = [(x, y1, z) for (x, z) in reversed(poly_xz)]
        self.face(front, ramp)
        self.face(back, ramp)
        for i in range(n):
            (xa, za), (xb, zb) = poly_xz[i], poly_xz[(i + 1) % n]
            self.face([(xb, y0, zb), (xa, y0, za), (xa, y1, za), (xb, y1, zb)], ramp)

    def tube(self, pts, r, ramp, sides=5):
        o = L.tube("tmp", pts, r, bpy.data.materials.get("Mat_Kit"), sides=sides, caps=False, split=None)
        for poly in o.data.polygons:
            self.face([tuple(o.data.vertices[i].co) for i in poly.vertices], ramp, shade=0.9)
        bpy.data.objects.remove(o, do_unlink=True)

    def finish(self, name, mat):
        bmesh.ops.remove_doubles(self.bm, verts=self.bm.verts, dist=1e-5)
        me = bpy.data.meshes.new(name)
        self.bm.normal_update()
        self.bm.to_mesh(me)
        self.bm.free()
        o = L.link(bpy.data.objects.new(name, me))
        o.data.materials.append(mat)
        return o


# ----------------------------------------------------------------- blocks
def qilou(k, W, D, arcade_h, floors, floor_h, bays, body, trim, windows, shop_tile, canopy, vsign, balcony_floors,
          gable=True):
    """Lingnan/Shanghai arcade street house (qilou): colonnade at street level, floors above."""
    x0, x1 = -W / 2, W / 2
    yf, yb = -D / 2, D / 2
    deep = 2.2                     # arcade depth
    top = arcade_h + floors * floor_h
    bw = W / bays
    # Wrap the masonry tile around the upper storeys. The road shows the side
    # walls at grazing angles for longer than it shows the front.
    k.box((0, 0, (arcade_h + top) / 2), (W, D, top - arcade_h), body,
          tiles={"e": (windows[0], 3, floors), "w": (windows[0], 3, floors),
                 "n": (windows[0], bays, floors)}, sides="enw")
    for i in range(bays):
        for f in range(floors):
            xa, xb = x0 + i * bw, x0 + (i + 1) * bw
            za, zb = arcade_h + f * floor_h, arcade_h + (f + 1) * floor_h
            pane = windows[1] if (i + 2 * f) % 5 == 1 else windows[0]
            k.quad_tile((xa, yf, za), (xb, yf, za), (xb, yf, zb), (xa, yf, zb), pane)
    # soffit over the arcade (dark, occluded)
    k.face([(x0, yf + deep, arcade_h), (x1, yf + deep, arcade_h), (x1, yf, arcade_h), (x0, yf, arcade_h)], body, shade=0.0)
    # ground floor: back wall shopfronts + side walls of the arcade
    yr = yf + deep
    for i in range(bays):  # shopfront glazing on the arcade back wall
        xa, xb = x0 + i * bw, x0 + (i + 1) * bw
        k.quad_tile((xa, yr, 0), (xb, yr, 0), (xb, yr, arcade_h * 0.86), (xa, yr, arcade_h * 0.86), shop_tile)
        k.face([(xa, yr, arcade_h * 0.86), (xb, yr, arcade_h * 0.86), (xb, yr, arcade_h), (xa, yr, arcade_h)], trim, shade=0.25)
    k.box((0, (yr + yb) / 2, arcade_h / 2), (W, yb - yr, arcade_h), "stone",
          top=False, sides="enw", tiles={"e": (shop_tile, 2, 1), "w": (shop_tile, 2, 1)})
    # colonnade: square columns with capitals and bases
    for i in range(bays + 1):
        cx = x0 + 0.35 + i * (W - 0.7) / bays
        k.box((cx, yf + 0.35, arcade_h / 2), (0.62, 0.62, arcade_h), body, top=False)
        k.box((cx, yf + 0.35, 0.32), (0.78, 0.78, 0.64), "iron", sides="sew")
    # beam / fascia over the colonnade + horizontal shop sign
    k.box((0, yf - 0.08, arcade_h + 0.25), (W + 0.1, 0.16, 0.5), trim, top=True, bottom=True)
    # Broad striped awning with a parallel deep shadow under the fabric.
    eave = yf - 1.05
    edge = arcade_h - 0.63
    k.quad_tile((x0, eave, edge), (x1, eave, edge), (x1, yf, arcade_h), (x0, yf, arcade_h), canopy, n=bays)
    k.face([(x0, yf, arcade_h - 0.03), (x1, yf, arcade_h - 0.03),
            (x1, eave, edge - 0.03), (x0, eave, edge - 0.03)], "iron", shade=0.2)
    trim_color = "awning_jade" if canopy == "jade_canvas" else "awning_vermilion"
    k.box((0, eave, edge - 0.13), (W, 0.14, 0.28), trim_color, top=False, sides="sew")
    for x in (x0, x1):
        points = [(x, eave, edge), (x, yf, arcade_h), (x, yf, edge - 0.27), (x, eave, edge - 0.27)]
        k.face(points if x == x0 else points[::-1], trim_color)
    # pilasters between window bays and floor bands
    for i in range(bays + 1):
        px = x0 + i * bw
        k.box((px, yf - 0.1, (arcade_h + top) / 2), (0.34, 0.2, top - arcade_h), trim, top=False, sides="sew")
    for f in range(1, floors):
        k.box((0, yf - 0.09, arcade_h + f * floor_h), (W + 0.2, 0.18, 0.22), trim, top=True, bottom=True, sides="sew")
    # balconies with railings
    for f in balcony_floors:
        zb = arcade_h + f * floor_h
        bx0 = x0 + bw * 0.5
        bx1 = x1 - bw * 0.5
        k.box(((bx0 + bx1) / 2, yf - 0.45, zb + 0.08), (bx1 - bx0, 0.9, 0.16), trim, top=True, bottom=True)
        nr = max(1, int(round((bx1 - bx0) / 2.2)))
        k.quad_tile((bx0, yf - 0.88, zb + 0.16), (bx1, yf - 0.88, zb + 0.16), (bx1, yf - 0.88, zb + 1.1), (bx0, yf - 0.88, zb + 1.1), "rail", n=nr)
        k.quad_tile((bx1, yf - 0.86, zb + 0.16), (bx0, yf - 0.86, zb + 0.16), (bx0, yf - 0.86, zb + 1.1), (bx1, yf - 0.86, zb + 1.1), "rail", n=nr)
        for sx, sgn in ((bx0, -1), (bx1, 1)):
            k.face([(sx, yf, zb + 0.16), (sx, yf - 0.9, zb + 0.16), (sx, yf - 0.9, zb + 1.1), (sx, yf, zb + 1.1)] if sgn < 0 else
                   [(sx, yf - 0.9, zb + 0.16), (sx, yf, zb + 0.16), (sx, yf, zb + 1.1), (sx, yf - 0.9, zb + 1.1)], trim, shade=0.8)
    # cornice + parapet with an ornamental arched gable (qilou "female wall")
    k.box((0, 0, top + 0.15), (W + 0.5, D + 0.5, 0.3), trim, top=True, bottom=True)
    par_h = 0.76
    if gable:
        arc = [(-1.6 + 3.2 * (1 - math.cos(a)) / 2, par_h + 1.5 * math.sin(a)) for a in np.linspace(0, math.pi, 7)]
        poly = [(x0, 0.0), (x1, 0.0), (x1, par_h)] + [(1.6, par_h)] + [(x, z) for (x, z) in reversed(arc)][1:-1] + [(-1.6, par_h), (x0, par_h)]
        k.prism_y([(x, top + 0.3 + z) for (x, z) in poly], yf - 0.05, yf + 0.3, trim)
    else:
        k.box((0, yf + 0.12, top + 0.3 + par_h / 2), (W, 0.35, par_h), trim)
    for side in (-1, 1):
        k.box((side * (x1 - 0.15), 0, top + 0.3 + par_h * 0.5),
              (0.3, D - 0.4, par_h), trim, sides="ew")
    # vertical hanging sign perpendicular to the facade (reads while driving along the street)
    if vsign:
        vx = x1 - 0.9 if vsign[1] > 0 else x0 + 0.9
        k.board((vx, yf - 0.94, arcade_h + 2.45), 1.05, 3.45, 0.18, vsign[0], axis="x", ramp="iron")
        k.box((vx, yf - 0.57, arcade_h + 4.27), (0.12, 1.14, 0.18), "iron")
    return top


def build_street_low_a(k):
    top = qilou(k, W=10.0, D=8.0, arcade_h=4.0, floors=2, floor_h=3.2, bays=3, body="cream", trim="cream",
                windows=("stone_window", "stone_lit"), shop_tile="shop_a", canopy="jade_canvas",
                vsign=("sign_tea", 1), balcony_floors=[1])
    k.board((-0.5, -4.26, 4.36), 5.2, 0.99, 0.2, "sign_shop", ramp="brass", both=False)
    # roof: water tank on a stand + AC box
    k.cyl((2.4, 1.5, top + 0.3), 0.15, 1.0, "steel", segs=4, top=False)
    k.cyl((2.4, 1.5, top + 1.3), 0.95, 1.6, "tank", segs=8)
    k.box((-2.5, 2.0, top + 0.75), (1.4, 1.0, 0.9), "silver", tiles={"s": ("vent", 1, 1)})


def build_street_low_b(k):
    top = qilou(k, W=10.8, D=8.4, arcade_h=4.0, floors=3, floor_h=3.0, bays=4, body="pink", trim="white",
                windows=("brick_window", "brick_lit"), shop_tile="shop_b", canopy="red_canvas",
                vsign=("sign_rest", -1), balcony_floors=[1, 2], gable=False)
    k.board((0, -4.46, 4.39), 5.8, 1.0, 0.2, "sign_noodle", ramp="brass", both=False)
    # Rooftop ferry poster on a steel frame.
    for x in (-3.4, 3.4):
        k.box((x, 1.0, top + 1.5), (0.25, 0.25, 3.0), "steel", top=False)
        k.box((x, 1.35, top + 1.5), (0.18, 0.5, 0.18), "steel", top=False)
    k.board((0, 1.0, top + 3.32), 7.6, 3.45, 0.35, "billboard", ramp="iron")
    k.box((0, 1.0, top + 5.12), (7.8, 0.5, 0.16), "steel", bottom=True)


def build_street_low_c(k):
    """An Art Deco cinema with a stepped crown and a projecting blade sign."""
    # The lobby is set back under the broad marquee. Continue the glazing
    # around the corners so the ground floor reads from the chase camera.
    k.box((0, 0.5, 1.75), (10.0, 7.0, 3.5), "iron", top=False, tiles={
        "s": ("shop_a", 3, 1), "w": ("shop_a", 2, 1), "e": ("shop_a", 2, 1),
    })
    k.box((0, 0, 7.45), (10.0, 8.0, 7.9), "slate", bottom=True, tiles={
        "e": ("curtain_b", 2, 2), "w": ("curtain_b", 2, 2), "n": ("curtain_b", 2, 2),
    })
    for side in (-1, 1):
        k.box((side * 4.60, -3.52, 1.75), (0.80, 1.16, 3.5), "stone", top=False)
        k.box((side * 3.33, -4.11, 7.30), (2.57, 0.27, 5.9), "glass",
              sides="sew", tiles={"s": ("curtain_b", 1, 2)})
        for z in (5.20, 7.10, 9.0):
            k.box((side * 3.34, -4.31, z), (3.50, 0.22, 0.17), "brass",
                  sides="sew", bottom=True)
    # Embossed central fin and graduated shoulders.
    for extent, height, front, color in [
        (10.48, 0.42, 11.64, "cream"),
        (7.45, 0.63, 12.13, "slate"),
        (5.31, 0.48, 12.65, "brass"),
    ]:
        k.box((0, 0, front), (extent, 8.24, height), color, top=True)
    k.box((0, -3.87, 8.72), (3.51, 1.27, 9.95), "cream", sides="sew")
    for dx in (-1.38, 1.38):
        k.box((dx, -4.59, 8.82), (0.36, 0.21, 9.28), "brass", sides="sew")
    k.board((0, -4.65, 8.71), 1.78, 6.75, 0.22, "signal_tower", both=False)
    k.box((0, -4.6, 3.76), (10.52, 2.42, 0.89), "iron", bottom=True,
          tiles={"e": ("marquee", 1, 1), "w": ("marquee", 1, 1), "s": ("marquee", 2, 1)})
    k.box((0, -4.60, 4.31), (10.81, 2.55, 0.19), "brass", sides="sew")


def tower_shaft(k, w, d, z0, z1, tname, cols, rows, frame="silver"):
    k.box((0, 0, (z0 + z1) / 2), (w, d, z1 - z0), "glass", top=True,
          tiles={"s": (tname, cols, rows), "n": (tname, cols, rows), "e": (tname, max(1, int(cols * d // w)), rows), "w": (tname, max(1, int(cols * d // w)), rows)})
    # corner mullion frames give the shaft a crisp silhouette
    for sx in (-1, 1):
        for sy in (-1, 1):
            k.box((sx * w / 2, sy * d / 2, (z0 + z1) / 2), (0.55, 0.55, z1 - z0), frame, top=False)


def build_tower_glass_a(k):
    # podium with shopfronts + entrance canopy
    k.box((0, 0, 3.0), (14.0, 14.0, 6.0), "conc", tiles={"s": ("podium", 3, 1), "e": ("podium", 3, 1), "w": ("podium", 3, 1), "n": ("podium", 3, 1)})
    k.box((0, -7.6, 4.4), (6.0, 1.4, 0.35), "steel", bottom=True)
    k.board((0, -7.05, 5.4), 6.0, 0.9, 0.12, "sign_bank", ramp="white", both=False)
    tower_shaft(k, 12.0, 12.0, 6.0, 26.0, "curtain_a", 2, 3)
    k.box((0, 0, 26.3), (12.8, 12.8, 0.6), "white", bottom=True)
    k.box((0, 0, 26.9), (12.2, 12.2, 0.6), "cyan", top=True, tiles={"s": ("crown", 2, 1), "n": ("crown", 2, 1), "e": ("crown", 2, 1), "w": ("crown", 2, 1)})
    tower_shaft(k, 9.0, 9.0, 27.2, 39.0, "curtain_b", 2, 2, frame="gold")
    k.box((0, 0, 39.3), (9.6, 9.6, 0.6), "white", bottom=True)
    tower_shaft(k, 6.0, 6.0, 39.6, 45.0, "curtain_a", 1, 1)
    k.box((0, 0, 45.6), (6.6, 6.6, 1.2), "cyan", tiles={"s": ("crown", 1, 1), "n": ("crown", 1, 1), "e": ("crown", 1, 1), "w": ("crown", 1, 1)})
    # roof: helipad on top, cooling units on the first setback ring, antenna with a red beacon
    hp = 2.9
    k.quad_tile((-hp, -hp, 46.22), (hp, -hp, 46.22), (hp, hp, 46.22), (-hp, hp, 46.22), "helipad")
    for (x, y) in ((-3.0, 5.3), (3.0, 5.3), (5.3, -2.5)):
        k.box((x, y, 27.75), (1.6 if abs(y) > 5 else 1.0, 1.0 if abs(y) > 5 else 1.6, 1.1), "silver",
              tiles={"s": ("vent", 1, 1), "n": ("vent", 1, 1)})
    k.cyl((2.6, 2.6, 46.2), 0.18, 7.0, "steel", segs=4, r2=0.06, top=False)
    k.sphere((2.6, 2.6, 53.3), 0.3, "red", segs=5, rings=3)


def build_tower_glass_b(k):
    # octagonal glass tower with gold fins and a raked crown
    n = 8
    R0, R1 = 6.2, 5.0
    k.box((0, 0, 2.5), (15.0, 15.0, 5.0), "stone", tiles={"s": ("podium", 3, 1), "n": ("podium", 3, 1), "e": ("podium", 3, 1), "w": ("podium", 3, 1)})
    k.box((0, -7.9, 4.0), (5.0, 1.0, 0.3), "gold", bottom=True)
    k.board((0, -7.55, 4.7), 5.0, 0.8, 0.1, "sign_mall", ramp="black", both=False)

    def octa(r, z0, z1, tname, rows, raked=0.0):
        pts = [(r * math.cos(a), r * math.sin(a)) for a in ((i + 0.5) / n * math.tau for i in range(n))]
        tops = []
        for i in range(n):
            (xa, ya), (xb, yb) = pts[i], pts[(i + 1) % n]
            za1 = z1 + raked * (ya / r)
            zb1 = z1 + raked * (yb / r)
            for j in range(rows):
                f0, f1 = j / rows, (j + 1) / rows
                k.face([(xa, ya, z0 + (za1 - z0) * f0), (xb, yb, z0 + (zb1 - z0) * f0), (xb, yb, z0 + (zb1 - z0) * f1), (xa, ya, z0 + (za1 - z0) * f1)],
                       uvs=[tile_uv(tname, 0, 0), tile_uv(tname, 1, 0), tile_uv(tname, 1, 1), tile_uv(tname, 0, 1)])
            tops.append((xa, ya, za1))
            # gold fin at each corner
            fx, fy = xa * 1.04, ya * 1.04
            k.box((fx, fy, (z0 + za1) / 2), (0.4, 0.4, za1 - z0), "gold", top=False)
        k.face(tops, "glass_teal", shade=1.0)
    octa(R0, 5.0, 26.0, "curtain_c", 3)
    k.cyl((0, 0, 26.0), R0 * 1.08, 0.8, "gold", segs=8, bottom=True)
    octa(R1, 26.8, 42.0, "curtain_b", 2, raked=3.0)
    k.cyl((0, 2.0, 45.0), 0.25, 9.0, "silver", segs=4, r2=0.05, top=False)
    k.cyl((0, 0, 26.8), R1 * 1.05, 0.6, "cyan", segs=8)


def build_tower_pearl(k):
    k.cyl((0, 0, 0), 8.2, 4.0, "conc", segs=12, r2=7.2)
    k.cyl((0, 0, 4.0), 7.2, 0.5, "cyan", segs=12, r2=7.0)
    for i in range(3):
        a = i * math.tau / 3
        cx, cy = math.cos(a) * 4.8, math.sin(a) * 4.8
        k.tube([(cx * 1.05, cy * 1.05, 0.0), (cx * 0.45, cy * 0.45, 19.0)], 1.0, "conc", sides=6)
        k.cyl((math.cos(a) * 2.1, math.sin(a) * 2.1, 4.0), 0.85, 34.0, "silver", segs=6, top=False)
    k.sphere((0, 0, 18.5), 6.2, "pearl", segs=12, rings=8)
    k.cyl((0, 0, 18.0), 6.45, 1.0, "cyan", segs=12, bottom=True)
    k.sphere((0, 0, 39.0), 4.4, "pearl", segs=10, rings=7)
    k.cyl((0, 0, 38.6), 4.6, 0.8, "cyan", segs=10, bottom=True)
    k.cyl((0, 0, 43.0), 1.1, 6.0, "silver", segs=8, r2=0.8)
    k.sphere((0, 0, 49.5), 2.0, "pearl", segs=8, rings=5)
    k.cyl((0, 0, 51.0), 0.55, 15.0, "silver", segs=6, r2=0.08)


def build_viaduct_pillar(k):
    # stepped footing, chamfered octagonal column with recessed panels, hammerhead cap,
    # bearing pads, drain pipe and a hazard band on the street-facing faces
    k.box((0, 0, 0.2), (3.2, 2.8, 0.4), "conc_mid")
    k.box((0, 0, 0.5), (2.5, 2.1, 0.2), "conc")
    col = [(1.0, 0.55), (0.55, 0.85), (-0.55, 0.85), (-1.0, 0.55), (-1.0, -0.55), (-0.55, -0.85), (0.55, -0.85), (1.0, -0.55)]
    zc0, zc1 = 0.6, 8.3
    for i in range(8):
        (xa, ya), (xb, yb) = col[i], col[(i + 1) % 8]
        if i in (5, 6, 7):  # street-facing faces carry the hazard band near the ground
            k.quad_tile((xb, yb, zc0), (xa, ya, zc0), (xa, ya, 1.5), (xb, yb, 1.5), "hazard")
            k.face([(xb, yb, 1.5), (xa, ya, 1.5), (xa, ya, zc1), (xb, yb, zc1)], "conc")
        else:
            k.face([(xb, yb, zc0), (xa, ya, zc0), (xa, ya, zc1), (xb, yb, zc1)], "conc")
    # flared neck between column and cap
    neck = [(x * 1.35, y * 1.25) for (x, y) in col]
    for i in range(8):
        (xa, ya), (xb, yb) = col[i], col[(i + 1) % 8]
        (xc, yc), (xd, yd) = neck[i], neck[(i + 1) % 8]
        k.face([(xb, yb, zc1), (xa, ya, zc1), (xc, yc, 8.9), (xd, yd, 8.9)], "conc", shade=0.6)
    # recessed vertical panels on the long faces
    for sy in (-1, 1):
        k.box((0, sy * 0.86, 4.9), (0.7, 0.04, 6.0), "conc_mid", top=False, sides="s" if sy < 0 else "n")
    cap = [(-3.2, 9.1), (-3.2, 10.1), (3.2, 10.1), (3.2, 9.1), (1.5, 8.7), (-1.5, 8.7)]
    k.prism_y(cap, -1.2, 1.2, "conc")
    k.box((0, 0, 10.2), (6.6, 2.6, 0.2), "conc_mid", bottom=True)
    for x in (-2.2, 2.2):
        k.box((x, 0, 10.45), (0.8, 1.4, 0.3), "rubber")
    k.box((0, -1.25, 9.6), (6.2, 0.08, 0.25), "yellow", top=False, sides="s")
    k.tube([(0.95, 0.75, 0.6), (0.95, 0.75, 8.4), (1.3, 0.9, 9.4)], 0.09, "steel", sides=5)


def build_barrier_neon(k):
    # trackside sponsor board: plinth with feet, two posts, double-sided ad panel,
    # neon top tube, chevron end pylons that face the oncoming karts
    W = 4.2
    k.box((0, 0, 0.18), (W + 0.3, 0.62, 0.36), "conc", top=True)
    k.box((0, 0, 0.38), (W + 0.1, 0.5, 0.04), "steel", top=True)
    for x in (-W / 2 + 0.3, W / 2 - 0.3):
        k.box((x, 0.0, 0.8), (0.16, 0.16, 0.8), "steel", top=False, sides="sew")
    k.board((0, 0, 1.0), W - 0.3, 0.9, 0.12, "sign_cart", ramp="steel")
    k.box((0, 0, 1.5), (W - 0.3, 0.14, 0.1), "cyan", bottom=True, sides="sn")
    for sx in (-1, 1):
        x = sx * (W / 2 - 0.02)
        k.box((x, 0, 0.85), (0.28, 0.5, 1.0), "white", top=True,
              tiles={"e" if sx > 0 else "w": ("chevron", 1, 1), "s": ("stripes", 1, 1), "n": ("stripes", 1, 1)})
        k.box((x, 0, 1.4), (0.32, 0.54, 0.1), "cyan", bottom=True)


def build_checkpoint_arch(k):
    span = 17.0
    for sx in (-1, 1):
        x = sx * span / 2
        k.box((x, 0, 0.3), (1.8, 1.8, 0.6), "conc_mid")
        k.box((x, 0, 3.5), (1.2, 1.2, 5.8), "white", top=False,
              tiles={"s": ("chevron", 1, 3), "n": ("chevron", 1, 3)})
        k.box((x, 0, 6.6), (1.5, 1.5, 0.4), "black")
    k.box((0, 0, 7.45), (span + 1.6, 1.2, 1.3), "black", top=True, bottom=True, sides="ew",
          tiles={})
    z0, z1 = 6.8, 8.1
    xa, xb = -span / 2 - 0.8, span / 2 + 0.8
    # front & back banner: checker / gate sign / checker
    for (y, flip) in ((-0.6, False), (0.6, True)):
        segs = [(xa, xa + 3.0, "checker", 1), (xa + 3.0, xb - 3.0, "sign_gate", 1), (xb - 3.0, xb, "checker", 1)]
        for (a, b, t, n) in segs:
            if not flip:
                k.quad_tile((a, y, z0), (b, y, z0), (b, y, z1), (a, y, z1), t, n=n)
            else:
                k.quad_tile((b, y, z0), (a, y, z0), (a, y, z1), (b, y, z1), t, n=n)
    for y in (-0.62, 0.62):
        k.box((0, y, z1 + 0.06), (span + 1.6, 0.12, 0.12), "cyan", bottom=True)
        k.box((0, y, z0 - 0.06), (span + 1.6, 0.12, 0.12), "magenta", bottom=True)
    for sx in (-1, 1):
        k.cyl((sx * span / 2, 0, 8.1), 0.08, 1.4, "steel", segs=4, top=False)
        k.board((sx * span / 2 + sx * 0.5, 0, 9.0), 1.0, 0.6, 0.04, "sign_speed", ramp="purple")


def build_streetlamp_tree(k):
    # planter + trunk + three-puff canopy (ramped light top / dark underside)
    k.box((0, 0, 0.22), (1.4, 1.4, 0.44), "stone")
    k.box((0, 0, 0.46), (1.2, 1.2, 0.04), "bark")
    k.cyl((0, 0, 0.44), 0.24, 2.5, "bark", segs=5, r2=0.16, top=False)
    k.tube([(0, 0, 2.2), (0.55, 0.1, 2.8)], 0.1, "bark", sides=4)
    k.sphere((0, 0, 3.75), 1.5, "leaf", segs=7, rings=4, scale=(1, 1, 0.85))
    k.sphere((0.95, 0.25, 3.05), 1.05, "leaf", segs=5, rings=4, scale=(1, 1, 0.85))
    k.sphere((-0.85, -0.35, 3.2), 1.0, "leaf_dark", segs=5, rings=4, scale=(1, 1, 0.85))
    # streetlamp: base, tapered pole, curved arm, lamp head with a glowing face
    lx = 2.3
    k.cyl((lx, 0, 0), 0.24, 0.5, "steel", segs=6)
    k.cyl((lx, 0, 0.5), 0.12, 5.0, "steel", segs=5, r2=0.08, top=False)
    k.tube([(lx, 0, 5.4), (lx, 0, 5.75), (lx - 0.35, 0, 6.0), (lx - 1.1, 0, 6.0)], 0.07, "steel", sides=4)
    k.box((lx - 1.25, 0, 5.92), (0.6, 0.32, 0.18), "steel", bottom=False)
    k.quad_tile((lx - 1.55, 0.16, 5.83), (lx - 0.95, 0.16, 5.83), (lx - 0.95, -0.16, 5.83), (lx - 1.55, -0.16, 5.83), "lamp_face")


def build_coin(k):
    # upright coin (axis Y): bevelled gold rim, star faces on both sides
    r, t, n = 0.55, 0.16, 16
    ri = r * 0.86
    ring = [(math.cos(a), math.sin(a)) for a in (i / n * math.tau for i in range(n))]
    for i in range(n):
        (ca, sa), (cb, sb) = ring[i], ring[(i + 1) % n]
        k.face([(r * ca, -t * 0.3, r * sa), (r * cb, -t * 0.3, r * sb), (r * cb, t * 0.3, r * sb), (r * ca, t * 0.3, r * sa)], "gold", shade=0.9, smooth=True)
        for sy in (-1, 1):
            o = [(r * ca, sy * t * 0.3, r * sa), (r * cb, sy * t * 0.3, r * sb), (ri * cb, sy * t / 2, ri * sb), (ri * ca, sy * t / 2, ri * sa)]
            k.face(o if sy > 0 else [o[1], o[0], o[3], o[2]], "gold", shade=1.0)
    for sy in (-1, 1):
        pts = [(ri * c, sy * t / 2, ri * s_) for (c, s_) in ring]
        uvs = [tile_uv("coin", 0.5 - sy * 0.5 * c, 0.5 + 0.5 * s_) for (c, s_) in ring]
        if sy < 0:
            k.face(pts, uvs=uvs)
        else:
            k.face(list(reversed(pts)), uvs=list(reversed(uvs)))


BLOCKS = [
    ("street_low_a", build_street_low_a, 8.0),
    ("street_low_b", build_street_low_b, 8.0),
    ("street_low_c", build_street_low_c, 9.0),
    ("tower_glass_a", build_tower_glass_a, 14.0),
    ("tower_glass_b", build_tower_glass_b, 14.0),
    ("tower_pearl", build_tower_pearl, 20.0),
    ("viaduct_pillar", build_viaduct_pillar, 6.0),
    ("barrier_neon", build_barrier_neon, 1.4),
    ("checkpoint_arch", build_checkpoint_arch, 6.0),
    ("streetlamp_tree", build_streetlamp_tree, 3.5),
    ("coin", build_coin, 1.0),
]


def main():
    os.makedirs(KIT_DIR, exist_ok=True)
    pal = make_palette()
    pal_path = os.path.join(KIT_DIR, "palette.png")
    write_png_rgba(pal_path, (np.clip(pal, 0, 1) * 255 + 0.5).astype(np.uint8))
    make_road(os.path.join(KIT_DIR, "road.png"))
    for name, fn, ao_h in BLOCKS:
        L.reset()
        img = bpy.data.images.load(pal_path)
        mat = L.tex_mat("Mat_Kit", img, roughness=0.5)
        k = Kit(ao_h)
        fn(k)
        k.finish(name, mat)
        path = os.path.join(KIT_DIR, name + ".glb")
        size = L.export_glb(path)
        print(f"=== BLOCK {name:16s} {L.tri_count():5d} tris {size / 1024:6.1f} KB")


if __name__ == "__main__":
    main()
