"""Modern Metro building kit: 256x256 shared palette.png + road.png + block GLBs.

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
    "#F3E3C3", "#A8DCC8", "#F4B9B2", "#A9CFEA", "#F7D774", "#F6F4EE", "#CDBFAF", "#D7DCE3",
    "#A3ACB8", "#3B4351", "#2C313A", "#C8664A", "#4E7F86", "#8A5A3A", "#1E2128", "#2B4766",
    # row 1: accents
    "#E0353B", "#F28C28", "#FFD23A", "#8BD448", "#5DBB4F", "#2F8B4E", "#23B5A7", "#3EE6FF",
    "#2F6FE0", "#1E3A6E", "#7B4FD6", "#FF3FA4", "#E8B530", "#6B4A33", "#FFE9A8", "#FFFFFF",
    # row 2: more building colours
    "#F08A6E", "#C9B6E8", "#E6CFA1", "#9BA86A", "#B65C3E", "#E9EEF2", "#8EC5EE", "#5FB8B5",
    "#E9C46A", "#B8C2CC", "#2A2D33", "#FF7DB8", "#D23C8C", "#DCE3EA", "#4A90C8", "#3FA76B",
]
R = {n: i for i, n in enumerate([
    "cream", "mint", "pink", "skyblue", "butter", "white", "stone", "conc",
    "conc_mid", "steel", "asphalt", "terracotta", "slate", "wood", "black", "glass",
    "red", "orange", "yellow", "lime", "leaf", "leaf_dark", "teal", "cyan",
    "blue", "navy", "purple", "magenta", "gold", "bark", "lamp", "pure",
    "coral", "lavender", "sand", "olive", "brick", "tile", "glass_light", "glass_teal",
    "glass_gold", "steel_light", "rubber", "pearl", "pearl_deep", "silver", "tank", "awning_green",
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
    # qilou window A: cream frame, teal shutters, dark glass with a sky glint
    x, y = tile("win_a", 0, 64, 32, 32)[:2]
    rect(x, y, x + 32, y + 32, "#F3E3C3")
    rect(x + 6, y + 5, x + 26, y + 27, "#FFFFFF")
    vgrad(x + 8, y + 7, x + 24, y + 25, "#5D8DB8", "#243A57")
    rect(x + 15, y + 7, x + 17, y + 25, "#F6F4EE")
    rect(x + 9, y + 8, x + 12, y + 14, "#BFE3FF")
    rect(x + 2, y + 6, x + 6, y + 26, "#2F9C8E")
    rect(x + 26, y + 6, x + 30, y + 26, "#2F9C8E")
    for k in range(y + 8, y + 25, 3):
        rect(x + 2, k, x + 6, k + 1, "#1F6F66")
        rect(x + 26, k, x + 30, k + 1, "#1F6F66")
    rect(x + 4, y + 27, x + 28, y + 30, "#D8C7A5")
    # window B: tall balcony door, warm lit interior
    x, y = tile("win_b", 32, 64, 32, 32)[:2]
    rect(x, y, x + 32, y + 32, "#F4B9B2")
    rect(x + 6, y + 3, x + 26, y + 30, "#FFFFFF")
    vgrad(x + 8, y + 5, x + 24, y + 30, "#FFE4A0", "#F0A64A")
    rect(x + 15, y + 5, x + 17, y + 30, "#FFFFFF")
    rect(x + 8, y + 14, x + 24, y + 15, "#FFFFFF")
    rect(x + 10, y + 6, x + 14, y + 12, "#FFF6D6")
    # window C: blue-grey frame, dark glass, curtains
    x, y = tile("win_c", 64, 64, 32, 32)[:2]
    rect(x, y, x + 32, y + 32, "#A9CFEA")
    rect(x + 5, y + 5, x + 27, y + 27, "#F6F4EE")
    vgrad(x + 7, y + 7, x + 25, y + 25, "#3C5F86", "#1E2E46")
    rect(x + 7, y + 7, x + 11, y + 25, "#E86A6A")
    rect(x + 21, y + 7, x + 25, y + 25, "#E86A6A")
    rect(x + 13, y + 9, x + 16, y + 14, "#9FD2FF")
    rect(x + 3, y + 27, x + 29, y + 30, "#7FA6C4")
    # shopfront A: lit glass, mullions, dark kick plate, door
    x, y = tile("shop_a", 96, 64, 64, 32)[:2]
    rect(x, y, x + 64, y + 32, "#2A2D33")
    vgrad(x + 2, y + 2, x + 62, y + 26, "#FFF1C2", "#F7B955")
    for k in (x + 16, x + 32, x + 48):
        rect(k - 1, y + 2, k + 1, y + 26, "#3B4351")
    rect(x + 34, y + 8, x + 46, y + 26, "#7A4E2F")
    rect(x + 4, y + 10, x + 14, y + 22, "#E8735A")
    rect(x + 18, y + 12, x + 28, y + 22, "#6CC3A0")
    rect(x + 50, y + 11, x + 60, y + 22, "#7DB6F0")
    rect(x, y + 26, x + 64, y + 32, "#3B4351")
    # shopfront B: half-open roller shutter
    x, y = tile("shop_b", 160, 64, 64, 32)[:2]
    rect(x, y, x + 64, y + 32, "#3B4351")
    for k in range(y + 2, y + 16, 2):
        rect(x + 2, k, x + 62, k + 1, "#C3CAD3")
        rect(x + 2, k + 1, x + 62, k + 2, "#9AA4B0")
    vgrad(x + 2, y + 16, x + 62, y + 30, "#FFE7A8", "#F2A24A")
    rect(x + 10, y + 20, x + 22, y + 30, "#D2553F")
    rect(x + 40, y + 21, x + 54, y + 30, "#4FA3D8")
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
    # curtain wall A: blue glass, 2x2 panels, silver mullions, one lit floor
    x, y = tile("curtain_a", 0, 96, 32, 32)[:2]
    vgrad(x, y, x + 32, y + 32, "#7CC0F2", "#2C6BB0")
    for k in range(32):
        d = k
        rect(x + max(0, d - 5), y + k, x + min(32, d), y + k + 1, np.clip(img[y + k, x + 2, :3] + 0.16, 0, 1))
    for k in (0, 15, 16, 31):
        rect(x, y + k, x + 32, y + k + 1, "#E3EEF8")
        rect(x + k, y, x + k + 1, y + 32, "#E3EEF8")
    rect(x + 1, y + 18, x + 31, y + 22, "#FFE6A0")
    # curtain wall B: teal glass with gold mullions
    x, y = tile("curtain_b", 32, 96, 32, 32)[:2]
    vgrad(x, y, x + 32, y + 32, "#7FE0D6", "#1D7F86")
    for k in range(0, 32, 8):
        rect(x + k, y, x + k + 2, y + 32, "#E8C36A")
    for k in (0, 16):
        rect(x, y + k, x + 32, y + k + 2, "#E8C36A")
    rect(x + 2, y + 4, x + 8, y + 12, "#C8FFF6")
    # curtain wall C: warm evening grid
    x, y = tile("curtain_c", 64, 96, 32, 32)[:2]
    rect(x, y, x + 32, y + 32, "#28405F")
    rng = np.random.default_rng(7)
    for ry in range(4):
        for cx in range(4):
            col = "#FFD98A" if rng.random() < 0.45 else ("#6FA4D8" if rng.random() < 0.6 else "#34557D")
            rect(x + 1 + cx * 8, y + 1 + ry * 8, x + 7 + cx * 8, y + 7 + ry * 8, col)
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
    rect(x, y, x + 32, y + 16, "#3A4250")
    rect(x, y, x + 32, y + 3, "#F6F4EE")
    rect(x, y + 13, x + 32, y + 16, "#F6F4EE")
    for k in range(x + 1, x + 32, 4):
        rect(k, y + 3, k + 2, y + 13, "#F6F4EE")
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
    rect(x, y, x + 64, y + 16, "#1F5FC8")
    rect(x, y + 13, x + 64, y + 16, "#FFFFFF")
    rect(x + 2, y + 2, x + 13, y + 12, "#FFD23A")
    rect(x + 5, y + 4, x + 10, y + 10, "#1F5FC8")
    text("便利店", x + 16, y + 1, 46, 12, "#FFFFFF", bold=0.6)
    x, y = tile("sign_pharm", 64, 128, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#1F8F5A")
    rect(x + 4, y + 6, x + 14, y + 10, "#FFFFFF")
    rect(x + 7, y + 3, x + 11, y + 13, "#FFFFFF")
    text("大药房", x + 18, y + 2, 44, 12, "#FFFFFF", bold=0.6)
    x, y = tile("sign_noodle", 160, 128, 64, 16)[:2]
    rect(x, y, x + 64, y + 16, "#F28C28")
    rect(x, y, x + 64, y + 2, "#FFFFFF")
    text("牛肉面馆", x + 4, y + 3, 56, 12, "#3A1A0A", bold=0.6)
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
    vgrad(x, y, x + 128, y + 64, "#2B1060", "#0F2A6E")
    rect(x, y, x + 128, y + 3, "#3EE6FF")
    rect(x, y + 61, x + 128, y + 64, "#3EE6FF")
    rect(x, y, x + 3, y + 64, "#3EE6FF")
    rect(x + 125, y, x + 128, y + 64, "#3EE6FF")
    text("飞车", x + 8, y + 6, 72, 38, "#FF4FB0", bold=1.2)
    text("CITYCART", x + 10, y + 46, 70, 13, "#FFD23A", bold=0.6)
    for k in range(4):
        rect(x + 90 + k * 8, y + 12 + k * 6, x + 120, y + 16 + k * 6, ["#FFD23A", "#3EE6FF", "#FF4FB0", "#8BD448"][k])
    x, y = tile("helipad", 128, 160, 64, 64)[:2]
    rect(x, y, x + 64, y + 64, "#5B6573")
    yy, xx = np.mgrid[0:64, 0:64]
    rr = np.hypot(xx - 31.5, yy - 31.5)
    img[y:y + 64, x:x + 64][(rr < 28) & (rr > 24), :3] = srgb("#FFD23A")
    rect(x + 20, y + 18, x + 26, y + 46, "#FFFFFF")
    rect(x + 38, y + 18, x + 44, y + 46, "#FFFFFF")
    rect(x + 26, y + 29, x + 38, y + 35, "#FFFFFF")
    x, y = tile("podium", 192, 160, 64, 32)[:2]
    rect(x, y, x + 64, y + 32, "#D7DCE3")
    vgrad(x + 3, y + 3, x + 61, y + 24, "#BFE6FF", "#4D8CC8")
    for k in range(x + 3, x + 61, 9):
        rect(k, y + 3, k + 1, y + 24, "#F6F4EE")
    rect(x + 24, y + 10, x + 40, y + 24, "#FFE9A8")
    rect(x, y + 26, x + 64, y + 32, "#A3ACB8")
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


def make_road(path):
    """A repeatable asphalt strip with rubbed-in lane paint and cast concrete kerbs."""
    size = 512
    road = np.empty((size, size, 4), dtype=np.uint8)
    road[:, :, 3] = 255
    x = np.arange(size)[None, :] / size
    y = np.arange(size)[:, None] / size
    grain = np.random.default_rng(77).integers(-5, 6, size=(size, size))
    wear = -6 * (np.exp(-((x - 0.30) / 0.08) ** 2) + np.exp(-((x - 0.70) / 0.08) ** 2))
    mottling = 2.0 * np.sin(math.tau * (4 * x + 3 * y)) + 1.3 * np.cos(math.tau * (7 * x - 5 * y))
    road[:, :, :3] = np.clip(
        np.array([66, 69, 76]) + (grain + wear + mottling)[:, :, None], 0, 255
    ).astype(np.uint8)
    for line in (slice(42, 49), slice(463, 470)):
        road[:, line, :3] = np.array([213, 202, 179]) + grain[:, line, None] // 2
    for y0 in (24, 280):
        lane = slice(y0, y0 + 116)
        road[lane, 253:259, :3] = np.array([157, 148, 131]) + grain[lane, 253:259, None]
    for curb in (slice(0, 38), slice(474, 512)):
        for start in range(0, size, 128):
            slab = slice(start, start + 128)
            color = np.array([183, 67, 55] if start % 256 == 0 else [204, 195, 177])
            road[slab, curb, :3] = color + grain[slab, curb, None] // 2
            road[start:start + 2, curb, :3] = color * 0.55
        # The molded grooves read softly at speed instead of aliasing into high-contrast stripes.
        grooves = road[7::16, curb, :3]
        grooves[:] = (grooves * 0.83).astype(np.uint8)
    road[:, 37:40, :3] = (44, 47, 54)
    road[:, 472:475, :3] = (44, 47, 54)
    write_png_rgba(path, road)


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
def qilou(k, W, D, arcade_h, floors, floor_h, bays, body, trim, win_tiles, shop_tiles, sign_h, vsign, balcony_floors,
          gable=True):
    """Lingnan/Shanghai arcade street house (qilou): colonnade at street level, floors above."""
    x0, x1 = -W / 2, W / 2
    yf, yb = -D / 2, D / 2
    deep = 2.2                     # arcade depth
    top = arcade_h + floors * floor_h
    bw = W / bays
    # upper mass (front face tiled with windows), sits on the colonnade
    k.box((0, (yf + yb) / 2, (arcade_h + top) / 2), (W, D, top - arcade_h), body, top=True, bottom=False, sides="enw")
    for i in range(bays):
        for f in range(floors):
            xa, xb = x0 + i * bw, x0 + (i + 1) * bw
            za, zb = arcade_h + f * floor_h, arcade_h + (f + 1) * floor_h
            k.quad_tile((xa, yf, za), (xb, yf, za), (xb, yf, zb), (xa, yf, zb), win_tiles[(i + f * 2) % len(win_tiles)])
    # side windows on the upper floors (proud quads over the plain plaster)
    for f in range(floors):
        za, zb = arcade_h + f * floor_h + 0.35, arcade_h + (f + 1) * floor_h - 0.25
        for yc in (-D / 6, D / 4):
            w2 = 0.75
            k.quad_tile((x1 + 0.04, yc - w2, za), (x1 + 0.04, yc + w2, za), (x1 + 0.04, yc + w2, zb), (x1 + 0.04, yc - w2, zb), win_tiles[(f + 1) % len(win_tiles)])
            k.quad_tile((x0 - 0.04, yc + w2, za), (x0 - 0.04, yc - w2, za), (x0 - 0.04, yc - w2, zb), (x0 - 0.04, yc + w2, zb), win_tiles[f % len(win_tiles)])
    # soffit over the arcade (dark, occluded)
    k.face([(x0, yf + deep, arcade_h), (x1, yf + deep, arcade_h), (x1, yf, arcade_h), (x0, yf, arcade_h)], body, shade=0.0)
    # ground floor: back wall shopfronts + side walls of the arcade
    yr = yf + deep
    for i in range(bays):  # shopfront glazing on the arcade back wall
        xa, xb = x0 + i * bw, x0 + (i + 1) * bw
        k.quad_tile((xa, yr, 0), (xb, yr, 0), (xb, yr, arcade_h * 0.86), (xa, yr, arcade_h * 0.86), shop_tiles[i % len(shop_tiles)])
        k.face([(xa, yr, arcade_h * 0.86), (xb, yr, arcade_h * 0.86), (xb, yr, arcade_h), (xa, yr, arcade_h)], trim, shade=0.25)
    k.box((0, (yr + yb) / 2, arcade_h / 2), (W, yb - yr, arcade_h), body, top=False, sides="enw")
    # colonnade: square columns with capitals and bases
    for i in range(bays + 1):
        cx = x0 + 0.35 + i * (W - 0.7) / bays
        k.box((cx, yf + 0.35, arcade_h / 2), (0.62, 0.62, arcade_h), body, top=False)
        k.box((cx, yf + 0.35, arcade_h - 0.18), (0.82, 0.82, 0.36), trim, top=False, bottom=True)
        k.box((cx, yf + 0.35, 0.2), (0.78, 0.78, 0.4), "stone", top=True)
    # beam / fascia over the colonnade + horizontal shop sign
    k.box((0, yf - 0.08, arcade_h + 0.25), (W + 0.1, 0.16, 0.5), trim, top=True, bottom=True)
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
    par_h = 1.0
    if gable:
        arc = [(-1.6 + 3.2 * (1 - math.cos(a)) / 2, par_h + 1.5 * math.sin(a)) for a in np.linspace(0, math.pi, 7)]
        poly = [(x0, 0.0), (x1, 0.0), (x1, par_h)] + [(1.6, par_h)] + [(x, z) for (x, z) in reversed(arc)][1:-1] + [(-1.6, par_h), (x0, par_h)]
        k.prism_y([(x, top + 0.3 + z) for (x, z) in poly], yf - 0.05, yf + 0.3, trim)
    else:
        k.box((0, yf + 0.12, top + 0.3 + par_h / 2), (W, 0.35, par_h), trim)
    k.box((x0 + 0.15, 0, top + 0.3 + 0.45), (0.3, D - 0.4, 0.9), trim, top=True, sides="nsew")
    k.box((x1 - 0.15, 0, top + 0.3 + 0.45), (0.3, D - 0.4, 0.9), trim, top=True, sides="nsew")
    k.box((0, yb - 0.15, top + 0.3 + 0.45), (W - 0.6, 0.3, 0.9), trim, top=True, sides="nsew")
    # vertical hanging sign perpendicular to the facade (reads while driving along the street)
    if vsign:
        vx = x1 - 0.9 if vsign[1] > 0 else x0 + 0.9
        k.board((vx, yf - 0.7, arcade_h + 2.6), 1.0, 3.6, 0.18, vsign[0], axis="x", ramp=trim)
        k.box((vx, yf - 0.35, arcade_h + 4.5), (0.1, 0.7, 0.1), "steel")
    return top


def build_street_low_a(k):
    top = qilou(k, W=10.0, D=8.0, arcade_h=4.0, floors=2, floor_h=3.2, bays=3, body="mint", trim="cream",
                win_tiles=["win_a", "win_b", "win_a"], shop_tiles=["shop_a", "shop_b", "shop_a"],
                sign_h=0.9, vsign=("sign_tea", 1), balcony_floors=[1])
    k.board((-0.5, -4.26, 4.25), 5.2, 0.9, 0.2, "sign_shop")
    # roof: water tank on a stand + AC box
    k.cyl((2.4, 1.5, top + 0.3), 0.15, 1.0, "steel", segs=4, top=False)
    k.cyl((2.4, 1.5, top + 1.3), 0.95, 1.6, "tank", segs=8)
    k.box((-2.5, 2.0, top + 0.75), (1.4, 1.0, 0.9), "silver", tiles={"s": ("vent", 1, 1)})


def build_street_low_b(k):
    top = qilou(k, W=10.8, D=8.4, arcade_h=4.0, floors=3, floor_h=3.0, bays=4, body="pink", trim="white",
                win_tiles=["win_c", "win_b", "win_a", "win_c"], shop_tiles=["shop_b", "shop_a"],
                sign_h=0.9, vsign=("sign_rest", -1), balcony_floors=[1, 2], gable=False)
    k.board((2.2, -4.46, 4.25), 5.0, 0.9, 0.2, "sign_pharm")
    k.board((-3.0, -4.46, 4.25), 3.6, 0.9, 0.2, "sign_noodle")
    # AC units hanging under some windows
    for (x, z) in ((-4.0, 5.2), (1.35, 8.2), (4.05, 11.2)):
        k.box((x, -4.55, z), (0.9, 0.5, 0.6), "white", tiles={"s": ("ac", 1, 1)})
    # rooftop neon billboard on a steel frame
    for x in (-3.4, 3.4):
        k.box((x, 1.0, top + 1.5), (0.25, 0.25, 3.0), "steel", top=False)
        k.box((x, 1.35, top + 1.5), (0.18, 0.5, 0.18), "steel", top=False)
    k.board((0, 1.0, top + 4.2), 8.6, 4.2, 0.35, "billboard", ramp="navy")
    k.box((0, 1.0, top + 6.42), (8.9, 0.5, 0.2), "steel", bottom=True)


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
