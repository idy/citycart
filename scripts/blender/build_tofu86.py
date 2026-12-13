"""TOFU-86: chibi PopKart-style widebody AE86 'panda' hatchback kart.

Usage: blender -b -P scripts/blender/build_tofu86.py [-- <out_dir>]
Writes body.glb (desktop), body_lite.glb (handheld player) and body_ai.glb
(handheld AI karts, seen 8-100 m away) into out_dir (default
assets/vehicles/tofu86). All three are built from the same code with
different segment counts / detail flags, so every LOD keeps the silhouette,
panda split, node names, sockets, UVs and decals instead of being decimated.

Blender axes: -Y forward (glTF +Z), +X right, +Z up, Z=0 ground.
The game reads only base colours: glass is opaque, emission is ignored.
"""
import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True  # keep scripts/blender free of __pycache__
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L  # noqa: E402

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
OUT_DIR = os.path.abspath(argv[0]) if argv else os.path.join(L.ASSETS, "vehicles", "tofu86")

HI = dict(name="body.glb", wheel_seg=18, arch_seg=18, flare_steps=10, body_bevel_segs=2, tube_sides=6,
          torus_seg=14, torus_mseg=4, cup_seg=10, detail=True, beam_bevel=1, pod_segs=1)
LITE = dict(name="body_lite.glb", wheel_seg=10, arch_seg=10, flare_steps=5, body_bevel_segs=1, tube_sides=4,
            torus_seg=10, torus_mseg=3, cup_seg=8, detail=False, beam_bevel=0, pod_segs=1)
# AI LOD: rounded shell/roof but sharp small panels, 10-segment wheels with flat spokes, no cabin props / calipers / small trim
AI = dict(name="body_ai.glb", wheel_seg=10, arch_seg=8, flare_steps=4, body_bevel_segs=1, tube_sides=4,
          torus_seg=8, torus_mseg=3, cup_seg=6, detail=False, beam_bevel=0, pod_segs=1, ai=True)

# ------------------------------------------------------------------ layout
FY, FZ, FR, FW, FX = -0.60, 0.285, 0.285, 0.27, 0.565   # front axle y, wheel radius/width, centre x
RY, RZ, RR, RW, RX = 0.56, 0.310, 0.310, 0.33, 0.595   # rear
BODY_W = 0.56          # half width of the main shell
SPLIT = 0.40           # panda split: black below, white above
CORE = 0.415           # arch inner wall x
COCKPIT = 0.39         # cockpit tub half width
DOOR = (-0.285, 0.205)  # door y range


def belt(y):
    """Beltline height along the cabin."""
    return 0.665 + (y + 0.34) * (0.70 - 0.665) / (0.86 + 0.34)


def side_x(z):
    """Greenhouse side plane (tumblehome): x at height z."""
    return 0.535 - (z - 0.665) * 0.27


# ------------------------------------------------------------------ materials
def materials():
    M = {}
    M["paint"] = L.mat("Mat_PaintPrimary", L.hexc("#F8FAFC"), 0.05, 0.22, coat=0.6)
    M["black"] = L.mat("Panda_Black", L.hexc("#1A1D23"), 0.10, 0.40, coat=0.3)
    M["carbon"] = L.mat("Carbon_Bonnet", L.hexc("#24272E"), 0.30, 0.28, coat=0.5)
    M["rubber"] = L.mat("Trim_Rubber", L.hexc("#0F1115"), 0.0, 0.65)
    M["interior"] = L.mat("Cabin_Dark", L.hexc("#2A2E36"), 0.05, 0.60)
    M["seat"] = L.mat("Seat_Red", L.hexc("#C8282E"), 0.0, 0.55)
    M["glass"] = L.mat("Glass_Tint", L.hexc("#294457"), 0.35, 0.08, coat=1.0)
    M["tire"] = L.mat("Tire_Rubber", L.hexc("#1B1D21"), 0.0, 0.78)
    M["gold"] = L.mat("Rim_Gold", L.hexc("#E8B530"), 0.85, 0.25)
    M["barrel"] = L.mat("Rim_Barrel", L.hexc("#3A3F48"), 0.75, 0.30)
    M["rotor"] = L.mat("Brake_Rotor", L.hexc("#9AA3AD"), 0.85, 0.30)
    M["caliper"] = L.mat("Caliper_Red", L.hexc("#E0262B"), 0.30, 0.30)
    M["chrome"] = L.mat("Chrome", L.hexc("#D5DBE2"), 0.95, 0.15)
    M["lamp"] = L.mat("Headlamp", L.hexc("#FFF6D8"), 0.0, 0.08, emission=L.hexc("#FFF1C4"), strength=3.0)
    M["amber"] = L.mat("Amber_Lamp", L.hexc("#FFA51F"), 0.0, 0.15, emission=L.hexc("#FF9A10"), strength=1.5)
    M["tail"] = L.mat("Tail_Coral", L.hexc("#F44C4A"), 0.0, 0.19, emission=L.hexc("#FF362F"), strength=1.3)
    M["aero"] = L.mat("Diffuser_Graphite", L.hexc("#353E4A"), 0.15, 0.43)
    M["cup"] = L.mat("Paper_Cup", L.hexc("#FFFFFF"), 0.0, 0.50)
    M["water"] = L.mat("Cup_Water", L.hexc("#5CC8F5"), 0.0, 0.05)
    M["decal"] = L.tex_mat("Tofu86_Decals", decal_image(), roughness=0.3)
    return M


def decal_image():
    """256x128 atlas: rows 0-87 door sign, rows 92-123 tail-light garnish with the plate."""
    W, H = 256, 128
    img = np.zeros((H, W, 4), np.float32)
    img[..., 3] = 1.0
    white = np.array(L.hex_srgb("#F8FAFC"))
    ink = np.array(L.hex_srgb("#16181D"))
    img[:, :, :3] = white
    # --- door sign: white panel, thin rounded frame, 藤原豆腐店 + (自家用)
    yy, xx = np.mgrid[0:88, 0:256]
    def rr(x0, y0, x1, y1, r):
        cx = np.clip(xx, x0 + r, x1 - r)
        cy = np.clip(yy, y0 + r, y1 - r)
        return ((xx - cx) ** 2 + (yy - cy) ** 2) <= r * r
    frame = rr(4, 4, 251, 83, 12) & ~rr(8, 8, 247, 79, 9)
    img[0:88][frame, :3] = ink
    big = L.text_coverage("藤原豆腐店", 64, bold=0.7)
    L.stamp(img, big, 14, 6, ink, fit=(228, 52))
    small = L.text_coverage("（自家用）", 32, bold=0.0)
    L.stamp(img, small, 78, 58, ink, fit=(100, 19))
    # --- tail garnish strip (rows 92..123)
    y0, y1 = 92, 124
    img[y0:y1, :, :3] = L.hex_srgb("#15171B")
    def fill(x0, x1, ya, yb, c):
        img[ya:yb, x0:x1, :3] = L.hex_srgb(c)
    for flip in (False, True):
        def X(a, b):
            return (256 - b, 256 - a) if flip else (a, b)
        a, b = X(3, 92)
        fill(a, b, y0 + 3, y1 - 3, "#54616C")
        a, b = X(5, 24)
        fill(a, b, y0 + 7, y1 - 7, "#E88524")
        a, b = X(25, 78)
        fill(a, b, y0 + 5, y1 - 5, "#7F2732")
        # Paired light pipes wrap toward the number plate. Keep strong contrast at racing distance.
        for x in range(28, 75):
            a, b = X(x, x + 1)
            climb = (x - 28) // 10
            fill(a, b, y0 + 8 + climb, y0 + 13 + climb, "#FF7060")
            fill(a, b, y0 + 17 + climb, y0 + 21 + climb, "#EC4643")
        a, b = X(79, 90)
        fill(a, b, y0 + 9, y1 - 9, "#D8E6E8")
    # plate in the centre of the garnish
    fill(84 + 6, 172 - 6, y0 + 2, y1 - 2, "#F2F1E6")
    fill(84 + 6, 172 - 6, y0 + 2, y0 + 3, "#2E7D4F")
    fill(84 + 6, 172 - 6, y1 - 3, y1 - 2, "#2E7D4F")
    fill(84 + 6, 84 + 7, y0 + 2, y1 - 2, "#2E7D4F")
    fill(172 - 7, 172 - 6, y0 + 2, y1 - 2, "#2E7D4F")
    num = L.text_coverage("86-239", 48, bold=0.4)
    L.stamp(img, num, 94, y0 + 6, L.hex_srgb("#1F6B40"), fit=(68, 20))
    return L.image_from_array("Tofu86_Decals_Tex", img)


def v_of(row, H=128):
    return 1.0 - row / H


# ------------------------------------------------------------------ parts
def beam(name, p0, p1, w, d, material, up=(0, 0, 1), bev=0.0):
    """Bevelled rectangular bar from p0 to p1; w across 'side' axis, d along 'up' axis."""
    p0, p1 = Vector(p0), Vector(p1)
    t = (p1 - p0).normalized()
    u = Vector(up)
    s = t.cross(u).normalized()
    u = s.cross(t).normalized()
    pts = [p0 + s * w / 2 + u * d / 2, p0 - s * w / 2 + u * d / 2, p0 - s * w / 2 - u * d / 2, p0 + s * w / 2 - u * d / 2]
    return L.prism(name, pts, p1 - p0, material, bev=bev, segs=1)


def build_wheel_ai(q, M, name, center, r, w, right):
    """AI LOD wheel: 3-edge tyre, flat gold lip annulus, dark dish, five flat gold spokes."""
    s = 1.0 if right else -1.0
    hw = w / 2
    seg = q["wheel_seg"]
    parts = [L.lathe(name + "_Tire", [(-hw, r * 0.62), (-hw * 0.8, r), (hw * 0.8, r), (hw, r * 0.62)], seg, M["tire"], split=50),
             L.lathe(name + "_Lip", [(s * hw * 0.88, r * 0.64), (s * hw * 0.88, r * 0.55)], seg, M["gold"], split=40)]
    disc = [(s * hw * 0.6, r * 0.56 * math.cos(a), r * 0.56 * math.sin(a)) for a in (k / seg * math.tau for k in range(seg))]
    parts.append(L.ngon(name + "_Disc", disc if s > 0 else list(reversed(disc)), M["barrel"]))
    x = s * hw * 0.75
    for i in range(5):
        a = i / 5 * math.tau + math.pi / 2
        ca, sa = math.cos(a), math.sin(a)
        tan = Vector((0, -sa, ca))
        p0, p1 = Vector((x, ca * r * 0.12, sa * r * 0.12)), Vector((x, ca * r * 0.56, sa * r * 0.56))
        q4 = [p0 - tan * r * 0.10, p1 - tan * r * 0.07, p1 + tan * r * 0.07, p0 + tan * r * 0.10]
        parts.append(L.ngon(f"{name}_Spoke{i}", q4 if s > 0 else list(reversed(q4)), M["gold"]))
    hub = [(x + s * 0.002, r * 0.16 * math.cos(a), r * 0.16 * math.sin(a)) for a in (k / 6 * math.tau for k in range(6))]
    parts.append(L.ngon(name + "_Hub", hub if s > 0 else list(reversed(hub)), M["gold"]))
    o = L.join(name, parts)
    o.location = center
    return o


def build_wheel(q, M, name, center, r, w, right):
    if q.get("ai"):
        return build_wheel_ai(q, M, name, center, r, w, right)
    s = 1.0 if right else -1.0
    hw = w / 2
    seg = q["wheel_seg"]
    parts = []
    if q["detail"]:
        tire = [(-hw * 0.80, r * 0.60), (-hw, r * 0.73), (-hw * 0.95, r * 0.90), (-hw * 0.76, r),
                (hw * 0.76, r), (hw * 0.95, r * 0.90), (hw, r * 0.73), (hw * 0.80, r * 0.60)]
    else:
        tire = [(-hw * 0.82, r * 0.60), (-hw, r * 0.80), (-hw * 0.80, r), (hw * 0.80, r), (hw, r * 0.80), (hw * 0.82, r * 0.60)]
    parts.append(L.lathe(name + "_Tire", tire, seg, M["tire"], split=50))
    # gold outer lip
    lip = [(s * hw * 0.62, r * 0.61), (s * hw * 0.86, r * 0.635), (s * hw * 0.88, r * 0.575), (s * hw * 0.70, r * 0.545)]
    parts.append(L.lathe(name + "_Lip", lip if q["detail"] else lip[1:], seg, M["gold"], closed=q["detail"], split=40))
    # dark barrel / dish back
    if q["detail"]:
        parts.append(L.lathe(name + "_Barrel", [(s * hw * 0.70, r * 0.55), (s * hw * 0.20, r * 0.53), (-s * hw * 0.55, r * 0.53)],
                             seg, M["barrel"], split=40))
        parts.append(L.cyl(name + "_Rotor", (-s * hw * 0.10, 0, 0), r * 0.44, w * 0.06, M["rotor"], verts=10, axis="X"))
    else:
        disc = [(r * 0.55 * math.cos(a), r * 0.55 * math.sin(a)) for a in (k / seg * math.tau for k in range(seg))]
        pts = [(s * hw * 0.45, y, z) for (y, z) in disc]
        parts.append(L.ngon(name + "_Disc", pts if s > 0 else list(reversed(pts)), M["barrel"]))
    parts.append(L.box(name + "_Caliper", (s * hw * 0.12, -r * 0.30, r * 0.18), (w * 0.20, r * 0.24, r * 0.36),
                       M["caliper"], rot=(0.55, 0, 0)))
    # five dished gold spokes
    for i in range(5):
        a = i / 5 * math.tau + math.pi / 2
        ca, sa = math.cos(a), math.sin(a)
        secs = []
        for rad, x, half in ((r * 0.15, s * hw * 0.62, r * 0.10), (r * 0.56, s * hw * 0.74, r * 0.07)):
            c = Vector((x, ca * rad, sa * rad))
            tan = Vector((0, -sa, ca)) * half
            dep = Vector((-s * 0.035, 0, 0))
            secs.append([c + tan, c - tan, c - tan + dep, c + tan + dep])
        parts.append(L.loft(f"{name}_Spoke{i}", secs, M["gold"], split=40))
    parts.append(L.cyl(name + "_Hub", (s * hw * 0.66, 0, 0), r * 0.17, 0.05, M["gold"], verts=8 if q["detail"] else 6, axis="X"))
    if q["detail"]:
        parts.append(L.cyl(name + "_Cap", (s * hw * 0.70, 0, 0), r * 0.09, 0.03, M["chrome"], verts=6, axis="X"))
    o = L.join(name, parts)
    o.location = center
    return o


def body_shell(q, M):
    yz = [(-1.000, 0.170), (-1.060, 0.235), (-1.075, 0.400), (-1.050, 0.500), (-0.970, 0.585),
          (-0.340, 0.665), (0.400, 0.682), (0.860, 0.700), (0.985, 0.690), (1.035, 0.600),
          (1.045, 0.360), (1.020, 0.180)]
    o = L.extrude_yz("Body_Shell", list(reversed(yz)), -BODY_W, BODY_W, M["paint"],
                     bev=0.032, segs=q["body_bevel_segs"], split=None, angle=28)
    # booleans: wheel arches (outer only) + cockpit tub
    cutters = []
    for (cy, cz, R) in ((FY, FZ, FR + 0.03), (RY, RZ, RR + 0.03)):
        for sx in (-1, 1):
            c = L.cyl("cut", (sx * (CORE + 0.25), cy, cz), R, 0.50, M["black"], verts=q["arch_seg"], axis="X")
            cutters.append(c)
    cutters.append(L.box("cut", (0, 0.175, 0.80), (2 * COCKPIT, 0.95, 1.16), M["black"]))
    for c in cutters:
        m = o.modifiers.new("BOOL", "BOOLEAN")
        m.operation = "DIFFERENCE"
        m.solver = "EXACT"
        m.object = c
        L.apply_mod(o, m)
        bpy.data.objects.remove(c, do_unlink=True)
    paint_split(o, M, cockpit=True)
    return L.finish(o, split=36)


def paint_split(o, M, cockpit=False, split=SPLIT):
    """Bisect at the panda line and assign paint / black / interior per face."""
    bm = bmesh.new()
    bm.from_mesh(o.data)
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], dist=1e-5,
                           plane_co=(0, 0, split), plane_no=(0, 0, 1))
    mats = [M["black"], M["paint"], M["interior"]]
    o.data.materials.clear()
    for m in mats:
        o.data.materials.append(m)
    for f in bm.faces:
        c = f.calc_center_median()
        n = f.normal
        idx = 1 if c.z > split else 0
        if n.z < -0.25:
            idx = 0
        if abs(abs(c.x) - CORE) < 0.01 and abs(n.x) > 0.9:
            idx = 0  # arch inner wall
        if cockpit and abs(c.x) < COCKPIT + 0.01 and -0.32 < c.y < 0.67 and c.z > 0.2 and c.z < 0.69:
            if (abs(n.x) > 0.9 and c.x * n.x < 0) or n.z > 0.9 or abs(n.y) > 0.9:
                idx = 2
        f.material_index = idx
    bm.to_mesh(o.data)
    bm.free()
    o.data.update()


def flare(q, M, name, cy, cz, R, x_in, x_out, side):
    steps = q["flare_steps"]
    a0, a1 = -0.12, math.pi + 0.12
    prof = [(x_in, R + 0.040), (x_in + (x_out - x_in) * 0.55, R + 0.052), (x_out, R + 0.018),
            (x_out - 0.012, R - 0.012), (x_in, R - 0.006)]
    if not q["detail"]:
        prof = [prof[0], prof[1], prof[2], prof[4]]
    secs = []
    for i in range(steps + 1):
        a = a0 + (a1 - a0) * i / steps
        secs.append([(side * x, cy + rr * math.cos(a), cz + rr * math.sin(a)) for (x, rr) in prof])
    o = L.loft(name, secs, M["paint"], split=None)
    paint_split(o, M)
    return L.finish(o, split=40)


def door(q, M, side):
    y0, y1 = DOOR
    z0 = 0.205
    pts = [(y0, z0 + 0.04), (y0 + 0.04, z0), (y1, z0), (y1, belt(y1) - 0.012), (y0, belt(y0) - 0.012)]
    x0 = BODY_W - 0.004
    o = L.prism(f"Door_{side}", [(side * x0, y, z) for (y, z) in pts], (side * 0.018, 0, 0), M["paint"],
                bev=0.007 if q["detail"] else 0.0, segs=1, split=None)
    paint_split(o, M)
    return L.finish(o, split=40)


def roof(q, M, base, crown):
    slices = ((-0.055, 0.420, -0.008), (0.015, 0.451, 0.0),
              (0.33, 0.452, 0.0), (0.465, 0.404, -0.012))
    return L.loft("Roof_Panel", [
        [(-width, y, base), (width, y, base), (width, y, crown + drop - 0.028),
         (0.63 * width, y, crown + drop), (-0.63 * width, y, crown + drop),
         (-width, y, crown + drop - 0.028)]
        for y, width, drop in slices
    ], M["paint"], split=38 if q["detail"] else 41)


def lower_aero(name, profiles, M):
    return L.loft(name, [
        [(-width, y, base + 0.035), (-width * 0.80, y, base), (width * 0.80, y, base),
         (width, y, base + 0.035), (width * 0.92, y, crown), (-width * 0.92, y, crown)]
        for y, width, base, crown in profiles
    ], M["aero"], split=37)


def build(q):
    L.reset()
    M = materials()
    ai = q.get("ai", False)
    root = L.empty("TOFU86_Root")
    for n, p in (("socket_engine", (0.0, -0.64, 0.64)), ("socket_exhaust", (0.0, 1.03, 0.24)),
                 ("socket_wing", (0.0, 0.92, 0.70)), ("socket_driver", (0.0, 0.06, 0.44)),
                 ("socket_fx_l", (-0.26, 1.10, 0.215)), ("socket_fx_r", (0.26, 1.10, 0.215))):
        L.empty(n, p, root)

    for nm, cx, cy, cz, r, w, right in (("Wheel_FL", -FX, FY, FZ, FR, FW, False), ("Wheel_FR", FX, FY, FZ, FR, FW, True),
                                        ("Wheel_RL", -RX, RY, RZ, RR, RW, False), ("Wheel_RR", RX, RY, RZ, RR, RW, True)):
        build_wheel(q, M, nm, (cx, cy, cz), r, w, right).parent = root

    # ---------------- shell, doors, flares, mouldings
    shell = [body_shell(q, M)]
    for side in (-1, 1):
        shell.append(door(q, M, side))
        shell.append(flare(q, M, f"Flare_F{side}", FY, FZ, FR + 0.03, BODY_W - 0.03, FX + FW / 2 + 0.012, side))
        shell.append(flare(q, M, f"Flare_R{side}", RY, RZ, RR + 0.03, BODY_W - 0.03, RX + RW / 2 + 0.012, side))
        if not ai:
            shell.append(L.box(f"Moulding_{side}", (side * (BODY_W + 0.018), -0.04, SPLIT + 0.005), (0.016, 0.50, 0.034),
                               M["rubber"], bev=0.005 if q["detail"] else 0))
            shell.append(L.box(f"Handle_{side}", (side * (BODY_W + 0.017), 0.13, 0.60), (0.014, 0.075, 0.022), M["black"], bev=0.004 if q["detail"] else 0))
        shell.append(L.box(f"Sill_{side}", (side * (BODY_W + 0.01), -0.04, 0.19), (0.05, 0.52, 0.05), M["black"], bev=0.012 if q["detail"] else 0))
    join_body = L.join("Body_Shell", shell, root)

    # ---------------- greenhouse
    gh = []
    zr0, zr1 = 1.02, 1.075   # roof underside / top
    ws_base = (-0.30, belt(-0.30))
    ws_top = (-0.035, zr0 + 0.01)
    gh.append(roof(q, M, zr0, zr1))
    for side in (-1, 1):
        sx = side
        # A-pillar (white)
        gh.append(beam(f"APillar_{side}", (sx * (side_x(ws_base[1]) - 0.02), ws_base[0] + 0.015, ws_base[1] - 0.02),
                       (sx * (side_x(ws_top[1]) - 0.025), ws_top[0] + 0.03, ws_top[1] + 0.02), 0.065, 0.05, M["paint"],
                       up=(0, 0, 1), bev=0.012 * q["beam_bevel"]))
        # B-pillar (black garnish)
        gh.append(beam(f"BPillar_{side}", (sx * (side_x(belt(0.205)) - 0.03), 0.205, belt(0.205) - 0.02),
                       (sx * (side_x(zr0) - 0.03), 0.205, zr0 + 0.01), 0.05, 0.075, M["black"], up=(0, 1, 0),
                       bev=0.01 * q["beam_bevel"]))
        # rear quarter glass (opaque tint) + C-pillar sail (white)
        qz0, qz1 = belt(0.25) + 0.015, zr0 - 0.02
        q_pts = [(0.245, qz0), (0.245, qz1), (0.40, qz1), (0.64, qz0)]
        gh.append(L.prism(f"QuarterGlass_{side}", [(sx * (side_x(z) - 0.018), y, z) for (y, z) in q_pts], (-sx * 0.012, 0, 0), M["glass"], split=None))
        c_pts = [(0.40, zr0 + 0.01), (0.47, zr0 + 0.01), (0.87, belt(0.87) + 0.005), (0.64, belt(0.64) + 0.005)]
        gh.append(L.prism(f"CPillar_{side}", [(sx * (side_x(z) + 0.004), y, z) for (y, z) in c_pts], (-sx * 0.07, 0, 0), M["paint"],
                          bev=0.012 * q["beam_bevel"], split=36))
        # window sash (black rubber) around the open front side window
        sash = [(-0.28, belt(-0.28) + 0.01), (ws_top[0] + 0.02, zr0 - 0.005), (0.19, zr0 - 0.005)]
        for k in range(len(sash) - 1 if q["detail"] else 0):
            (ya, za), (yb, zb) = sash[k], sash[k + 1]
            gh.append(beam(f"Sash_{side}_{k}", (sx * (side_x(za) - 0.012), ya, za), (sx * (side_x(zb) - 0.012), yb, zb), 0.028, 0.03,
                           M["rubber"], up=(sx, 0, 0.1)))
        # door top rubber at the beltline
        if not ai:
            gh.append(beam(f"BeltTrim_{side}", (sx * (side_x(belt(-0.30)) + 0.006), -0.30, belt(-0.30) + 0.005),
                           (sx * (side_x(belt(0.62)) + 0.006), 0.62, belt(0.62) + 0.005), 0.04, 0.028, M["rubber"], up=(0, 0, 1)))
        # door mirror
        if not ai:
            gh.append(L.box(f"MirrorStalk_{side}", (sx * 0.565, -0.22, belt(-0.22) + 0.04), (0.06, 0.03, 0.05), M["black"]))
        gh.append(L.box(f"Mirror_{side}", (sx * 0.615, -0.225, belt(-0.22) + 0.085), (0.11, 0.06, 0.075), M["black"],
                        bev=0.015 if q["detail"] else 0, segs=1))
        if q["detail"]:
            gh.append(L.box(f"MirrorGlass_{side}", (sx * 0.62, -0.193, belt(-0.22) + 0.085), (0.085, 0.006, 0.055), M["glass"]))
    # hatch glass (opaque tint) between the C-pillars
    hx_t, hx_b = side_x(zr0) - 0.05, side_x(0.70) - 0.06
    h_pts = [(-hx_t, 0.46, zr0 + 0.005), (hx_t, 0.46, zr0 + 0.005), (hx_b, 0.865, 0.712), (-hx_b, 0.865, 0.712)]
    nrm = (Vector(h_pts[1]) - Vector(h_pts[0])).cross(Vector(h_pts[3]) - Vector(h_pts[0])).normalized()
    gh.append(L.prism("HatchGlass", h_pts, -nrm * 0.03, M["glass"], bev=0.008 if q["detail"] else 0, split=None))
    # roof spoiler at the top of the hatch (AE86 hatch spoiler)
    sp_pts = [(-0.43, 0.43, zr1 - 0.005), (0.43, 0.43, zr1 - 0.005), (0.43, 0.60, zr1 - 0.035), (-0.43, 0.60, zr1 - 0.035)]
    gh.append(L.prism("RoofSpoiler", sp_pts, (0, 0, -0.03), M["black"], bev=0.01 if q["detail"] else 0, split=36))
    for side in (() if ai else (-1, 1)):
        gh.append(L.prism(f"SpoilerFin_{side}", [(side * 0.43, 0.45, zr1 - 0.01), (side * 0.43, 0.60, zr1 - 0.04),
                                                (side * 0.43, 0.60, zr1 - 0.075), (side * 0.43, 0.50, zr0 - 0.01)],
                          (-side * 0.025, 0, 0), M["black"], split=36))
    # windshield cowl strip + wipers, interior mirror
    if not ai:
        gh.append(beam("Cowl", (-0.47, -0.325, belt(-0.33) + 0.008), (0.47, -0.325, belt(-0.33) + 0.008), 0.05, 0.02, M["rubber"], up=(0, 0, 1)))
    if q["detail"]:
        for wx in (-0.30, 0.06):
            gh.append(beam(f"Wiper_{wx}", (wx, -0.31, belt(-0.31) + 0.02), (wx + 0.25, -0.25, belt(-0.25) + 0.085), 0.02, 0.012,
                           M["rubber"], up=(0, -0.5, 1)))
        gh.append(L.box("RearViewMirror", (0, -0.02, zr0 - 0.04), (0.16, 0.025, 0.05), M["black"], bev=0.01))
    L.join("Greenhouse", gh, root)

    # ---------------- bonnet, pop-ups, front fascia
    fr = []
    hz = lambda y: 0.585 + (y + 0.97) / (0.63) * 0.08 + 0.004  # noqa: E731
    hood = [(-0.44, -0.955, hz(-0.955)), (0.44, -0.955, hz(-0.955)), (0.46, -0.345, hz(-0.345)), (-0.46, -0.345, hz(-0.345))]
    fr.append(L.prism("Bonnet", hood, (0, 0, 0.022), M["carbon"], bev=0.0 if ai else 0.01, segs=1, split=40))
    if q["detail"]:
        for vx in (-0.17, 0.17):
            fr.append(L.box(f"HoodVent_{vx}", (vx, -0.55, hz(-0.55) + 0.024), (0.16, 0.11, 0.012), M["rubber"], bev=0.004))
    for side in (-1, 1):
        px, py0, py1 = side * 0.37, -0.955, -0.80
        zb = hz(-0.88) + 0.01
        pod = [(px - 0.12, py0, zb), (px + 0.12, py0, zb), (px + 0.12, py1, zb), (px - 0.12, py1, zb)]
        fr.append(L.prism(f"PopUp_{side}", pod, (0, 0.025, 0.13), M["paint"], bev=0.0 if ai else 0.014, segs=q["pod_segs"], split=36))
        # the black bezel is what makes the pale lens read on white paint: keep it on every LOD
        fr.append(L.box(f"PopBezel_{side}", (px, py0 - 0.004, zb + 0.065), (0.215, 0.02, 0.105), M["black"], bev=0.006 if q["detail"] else 0))
        fr.append(L.box(f"PopLens_{side}", (px, py0 - 0.014, zb + 0.065), (0.18, 0.012, 0.075), M["lamp"], bev=0.004 if q["detail"] else 0))
        fr.append(L.box(f"CornerLamp_{side}", (side * 0.49, -1.045, 0.455), (0.13, 0.05, 0.06), M["amber"], bev=0.01 if q["detail"] else 0))
        if not ai:
            fr.append(L.box(f"Signal_{side}", (side * 0.36, -1.082, 0.30), (0.14, 0.02, 0.045), M["amber"], bev=0.006 if q["detail"] else 0))
    fr.append(L.box("Grille", (0, -1.058, 0.455), (0.62, 0.03, 0.055), M["rubber"], bev=0.008 if q["detail"] else 0))
    if q["detail"]:
        for gz in (0.443, 0.467):
            fr.append(L.box(f"GrilleSlat_{gz}", (0, -1.075, gz), (0.58, 0.008, 0.008), M["black"]))
    fr.append(lower_aero("Front_Splitter", (
        (-1.14, 0.51, 0.145, 0.185), (-1.068, 0.615, 0.143, 0.204), (-0.954, 0.593, 0.155, 0.235),
    ), M))
    for side in (() if ai else (-1, 1)):
        fr.append(L.box(f"Canard_{side}", (side * 0.58, -1.02, 0.25), (0.10, 0.10, 0.02), M["black"], rot=(0, side * 0.35, 0), bev=0.005 if q["detail"] else 0))
    L.join("Front_Fascia", fr, root)

    # ---------------- rear: garnish, exhausts, diffuser
    rr = []
    rr.append(L.box("TailGarnish", (0, 1.042, 0.555), (1.02, 0.03, 0.15), M["black"], bev=0.01 if q["detail"] else 0))
    if ai:
        for side in (-1, 1):
            rr.append(L.box(f"Tail_Lens_{side}", (side * 0.335, 1.061, 0.563), (0.275, 0.019, 0.076), M["tail"]))
    for side in (-1, 1):
        rr.append(L.cyl(f"Exhaust_{side}", (side * 0.26, 1.055, 0.215), 0.042, 0.12, M["chrome"], verts=10 if q["detail"] else 6, axis="Y"))
        if not ai:
            rr.append(L.cyl(f"ExhaustIn_{side}", (side * 0.26, 1.112, 0.215), 0.030, 0.008, M["rubber"], verts=10 if q["detail"] else 6, axis="Y"))
    rr.append(lower_aero("Rear_Diffuser", (
        (0.925, 0.52, 0.149, 0.252), (1.025, 0.565, 0.136, 0.278), (1.095, 0.51, 0.154, 0.245),
    ), M))
    if q["detail"]:
        for fx in (-0.18, 0.0, 0.18):
            rr.append(L.box(f"DiffFin_{fx}", (fx, 1.02, 0.19), (0.015, 0.10, 0.06), M["black"]))
    L.join("Rear_Lights_Exhaust", rr, root)

    # ---------------- decals (one texture, one draw call)
    dec = []
    y0, y1 = -0.245, 0.185
    z0, z1 = 0.432, 0.432 + (y1 - y0) * 88 / 256
    vt, vb = v_of(0), v_of(88)
    xr = BODY_W + 0.0165
    dec.append(L.uv_quad("Decal_Door_R", [(xr, y0, z0), (xr, y1, z0), (xr, y1, z1), (xr, y0, z1)], M["decal"],
                         uv=((0, vb), (1, vb), (1, vt), (0, vt))))
    dec.append(L.uv_quad("Decal_Door_L", [(-xr, y1, z0), (-xr, y0, z0), (-xr, y0, z1), (-xr, y1, z1)], M["decal"],
                         uv=((0, vb), (1, vb), (1, vt), (0, vt))))
    ty = 1.061
    tz0, tz1 = 0.555 - 0.0625, 0.555 + 0.0625
    vt, vb = v_of(92), v_of(124)
    dec.append(L.uv_quad("Decal_Tail", [(0.50, ty, tz0), (-0.50, ty, tz0), (-0.50, ty, tz1), (0.50, ty, tz1)], M["decal"],
                         uv=((0, vb), (1, vb), (1, vt), (0, vt))))
    L.join("Decals", dec, root)

    # ---------------- cabin: dash, steering wheel, seat, water cup
    cab = []
    cab.append(L.box("Dash", (0, -0.225, 0.605), (0.92, 0.21, 0.13), M["interior"], bev=0.03 if q["detail"] else 0.0, segs=1))
    if ai:  # AI karts are seen from 8-100 m: keep only the dash and the red seat that fill the open cabin
        cab.append(L.box("SeatBase", (0, 0.14, 0.265), (0.44, 0.34, 0.09), M["seat"]))
        cab.append(L.box("SeatBack", (0, 0.36, 0.55), (0.44, 0.10, 0.56), M["seat"], rot=(-0.22, 0, 0)))
        L.join("Cabin_WaterCup", cab, root)
        return root
    cab.append(L.box("Binnacle", (0, -0.235, 0.675), (0.30, 0.09, 0.06), M["rubber"], bev=0.02 if q["detail"] else 0))
    wc, wn = Vector((0, -0.17, 0.63)), Vector((0, 0.82, 0.57)).normalized()
    orient = Matrix.Translation(wc) @ wn.to_track_quat("Z", "Y").to_matrix().to_4x4()
    sw = L.torus("SteerRim", (0, 0, 0), 0.15, 0.022, M["rubber"], seg=q["torus_seg"], mseg=q["torus_mseg"], axis="Z")
    sw.data.transform(orient)
    cab.append(sw)
    cab.append(L.tube("SteerSpokes", [wc + Vector((-0.14, 0, 0)), wc, wc + Vector((0.14, 0, 0))], 0.014, M["rubber"], sides=4))
    cab.append(L.tube("SteerCol", [wc - wn * 0.02, wc - wn * 0.16], 0.025, M["rubber"], sides=q["tube_sides"]))
    hub = L.cyl("SteerHub", (0, 0, 0.01), 0.04, 0.03, M["caliper"], verts=8)
    hub.data.transform(orient)
    cab.append(hub)
    # bucket seat
    cab.append(L.box("SeatBase", (0, 0.14, 0.265), (0.44, 0.34, 0.09), M["seat"], bev=0.03 if q["detail"] else 0))
    cab.append(L.box("SeatBack", (0, 0.36, 0.55), (0.44, 0.10, 0.56), M["seat"], rot=(-0.22, 0, 0), bev=0.035 if q["detail"] else 0, segs=1))
    for side in ((-1, 1) if q["detail"] else ()):
        cab.append(L.box(f"SeatWing_{side}", (side * 0.22, 0.31, 0.52), (0.07, 0.16, 0.42), M["interior"], rot=(-0.22, 0, 0), bev=0.02 if q["detail"] else 0))
    # Initial-D paper cup of water on the dash (slightly oversized so it reads in game)
    cx, cy, cz = 0.27, -0.185, 0.672
    cab.append(L.cyl("Cup", (cx, cy, cz + 0.05), 0.033, 0.10, M["cup"], verts=q["cup_seg"], r2=0.047, split=60))
    cab.append(L.cyl("CupWater", (cx, cy, cz + 0.088), 0.043, 0.012, M["water"], verts=q["cup_seg"]))
    L.join("Cabin_WaterCup", cab, root)
    return root


def main():
    os.makedirs(OUT_DIR, exist_ok=True)
    for q in (HI, LITE, AI):
        build(q)
        path = os.path.join(OUT_DIR, q["name"])
        size = L.export_glb(path)
        print(f"=== TOFU-86 {q['name']}: {L.tri_count()} tris, {size / 1024:.1f} KB -> {path}")
        for o in sorted([o for o in bpy.data.objects if o.type == 'MESH'], key=lambda o: o.name):
            print(f"      {o.name:24s} {L.tri_count([o]):5d}")


main()
