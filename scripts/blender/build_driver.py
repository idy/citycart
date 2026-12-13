"""Shared chibi kart driver (assets/vehicles/common/driver.glb).

Usage: blender -b -P scripts/blender/build_driver.py [-- <out.glb>]

Origin = seat contact point, -Y forward, +Z up. src/render3d.rs draws it at
socket_driver - 0.14 (up) scaled 0.78, so in vehicle space:
  helmet top  = socket.z - 0.14 + 0.70
  hands (fist centres, both sides) = socket + (+-0.15, -0.27, -0.14 + 0.39)
Vehicles put their steering wheel / handlebar grips at those hand points.
"""
import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True  # keep scripts/blender free of __pycache__
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L  # noqa: E402

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
OUT = os.path.abspath(argv[0]) if argv else os.path.join(L.ASSETS, "vehicles", "common", "driver.glb")

HELMET_C = Vector((0.0, -0.018, 0.630))
HELMET_R = 0.255
HAND = Vector((0.19, -0.345, 0.50))


def helmet_point(direction, offset=0.0):
    """The same shell surface for the helmet and its visor, vents, and trim."""
    x, y, z = direction
    lower = max(-z, 0.0)
    r = HELMET_R + offset
    return Vector((
        r * x * (1.0 - lower * 0.12),
        r * y * 1.08 - lower * max(-y, 0.0) * 0.075,
        r * z * (0.93 if z > 0.0 else 0.97),
    ))


def helmet(M):
    # Rings are X planes, allowing an ink-edged longitudinal stripe on the shell.
    edges = [-1.0, -0.94, -0.79, -0.58, -0.34, -0.22, -0.17, 0.17, 0.22, 0.34, 0.58, 0.79, 0.94, 1.0]
    prof = [(c, math.sqrt(max(0.0, 1 - c * c))) for c in edges]
    o = L.lathe("Helmet", prof, 16, M["white"], axis="X", split=None)
    o.data.materials.append(M["red"])
    o.data.materials.append(M["ink"])
    for p in o.data.polygons:
        if p.center.z < -0.46:
            p.material_index = 2
        elif abs(p.center.x) < 0.17:
            p.material_index = 1
        elif abs(p.center.x) < 0.22:
            p.material_index = 2
    for vertex in o.data.vertices:
        vertex.co = HELMET_C + helmet_point(vertex.co)
    o.data.update()
    return o


def helmet_patch(name, th0, th1, lat, nu, nv, off, material):
    """Smooth patch on the helmet ellipsoid. th = longitude from the front (deg, +x = right),
    lat(t) -> (lo, hi) latitude range (deg) at normalised position t in [-1, 1]."""
    bm = bmesh.new()
    grid = []
    for i in range(nu + 1):
        t = -1 + 2 * i / nu
        th = math.radians(th0 + (th1 - th0) * i / nu)
        lo, hi = lat(t)
        row = []
        for j in range(nv + 1):
            ph = math.radians(lo + (hi - lo) * j / nv)
            d = Vector((math.sin(th) * math.cos(ph), -math.cos(th) * math.cos(ph), math.sin(ph)))
            row.append(bm.verts.new(helmet_point(d, off)))
        grid.append(row)
    for i in range(nu):
        for j in range(nv):
            bm.faces.new((grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]))
    o = L.obj_from_bm(name, bm, material, split=None)
    L.transform(o, HELMET_C)
    return L.finish(o, split=50)


def build():
    L.reset()
    M = {
        "white": L.mat("Helmet_Porcelain", L.hexc("#F7F1DF"), 0.05, 0.18, coat=0.8),
        "red": L.mat("Helmet_Stripe_Red", L.hexc("#F04D34"), 0.05, 0.2, coat=0.8),
        "ink": L.mat("Helmet_Trim", L.hexc("#23334B"), 0.1, 0.42),
        "visor": L.mat("Visor_Dark", L.hexc("#192E48"), 0.6, 0.08, coat=1.0),
        "mid": L.mat("Visor_Reflection", L.hexc("#477B9A"), 0.1, 0.18),
        "glint": L.mat("Visor_Glint", L.hexc("#C9F2EF"), 0.0, 0.1),
        "suit": L.mat("Suit_Blue", L.hexc("#235C9F"), 0.0, 0.55),
        "suit2": L.mat("Suit_White", L.hexc("#F6EDDB"), 0.0, 0.5),
        "glove": L.mat("Glove_Orange", L.hexc("#F55339"), 0.0, 0.5),
        "scarf": L.mat("Scarf_Yellow", L.hexc("#FFC53A"), 0.0, 0.55),
        "boot": L.mat("Boot_White", L.hexc("#EEF0F3"), 0.0, 0.45),
        "sole": L.mat("Boot_Sole", L.hexc("#2A2D33"), 0.0, 0.7),
        "belt": L.mat("Belt_Dark", L.hexc("#262A31"), 0.2, 0.5),
    }
    parts = []
    # --- helmet, visor, glint
    parts.append(helmet(M))
    parts.append(helmet_patch("Visor_Gasket", -79, 79, lambda t: (-26 + 10 * t ** 4, 29 - 10 * t ** 4), 12, 2, 0.011,
                              M["ink"]))
    parts.append(helmet_patch("Visor", -73, 73, lambda t: (-21 + 10 * t ** 4, 24 - 9 * t ** 4), 12, 3, 0.017,
                              M["visor"]))
    parts.append(helmet_patch("Visor_Reflection", -59, 48, lambda t: (3 + 9 * t, 12 + 6 * t), 9, 2, 0.021, M["mid"]))
    parts.append(helmet_patch("Visor_Bright_Edge", -58, -16, lambda t: (1 + 4 * t, 5 + 4 * t), 4, 1, 0.025, M["glint"]))
    parts.append(helmet_patch("Chin_Vent", -32, 32, lambda t: (-35 + 6 * t * t, -28 + 4 * t * t), 6, 1, 0.012, M["ink"]))
    for left, right in ((143, 161), (199, 217)):
        parts.append(helmet_patch(f"Rear_Vent_{left}", left, right, lambda t: (-11 + 4 * t, -1 + 4 * t), 2, 1, 0.013, M["ink"]))
    # --- torso (lathe around Z, flattened front/back) with a white chest/back stripe
    tprof = [(0.00, 0.0), (0.02, 0.15), (0.12, 0.172), (0.24, 0.178), (0.32, 0.160), (0.38, 0.118), (0.42, 0.0)]
    torso = L.lathe("Torso", tprof, 12, M["suit"], axis="Z", split=None)
    torso.data.transform(Matrix.Diagonal((1.0, 0.80, 1.0, 1)))
    torso.data.materials.append(M["suit2"])
    torso.data.materials.append(M["belt"])
    for p in torso.data.polygons:
        c = p.center
        ang = math.atan2(c.y, c.x)
        if abs(abs(ang) - math.pi / 2) < 0.30 and 0.05 < c.z < 0.39:
            p.material_index = 1
        if 0.03 < c.z < 0.075:
            p.material_index = 2  # belt
    L.transform(torso, (0, 0.029, 0), (0.16, 0, 0))
    parts.append(L.finish(torso, split=55))
    # --- scarf: collar ring + two draped tails down the back
    parts.append(L.torus("ScarfCollar", (0, 0.025, 0.415), 0.105, 0.038, M["scarf"], seg=12, mseg=4, axis="Z"))
    for s in (-1, 1):
        path = [Vector((s * 0.035, 0.11, 0.42)), Vector((s * 0.085, 0.20, 0.39)), Vector((s * 0.128, 0.26, 0.33)),
                Vector((s * 0.159, 0.30, 0.28))]
        secs = []
        for i, p in enumerate(path):
            w = 0.055 - i * 0.004
            t = (path[min(i + 1, 3)] - path[max(i - 1, 0)]).normalized()
            side = Vector((1, 0, 0))
            nrm = t.cross(side).normalized()
            side = nrm.cross(t).normalized()
            th = 0.012
            secs.append([p + side * w + nrm * th, p - side * w + nrm * th, p - side * w - nrm * th, p + side * w - nrm * th])
        parts.append(L.loft(f"ScarfTail_{s}", secs, M["scarf"], split=50))
    # --- arms: shoulder -> elbow -> wrist, mitts with cuffs
    for s in (-1, 1):
        sh = Vector((s * 0.155, -0.026, 0.344))
        el = Vector((s * 0.232, -0.152, 0.324))
        wr = Vector((s * HAND.x, HAND.y + 0.06, HAND.z - 0.035))
        parts.append(L.tube(f"Arm_{s}", [sh, el, wr], 0.05, M["suit"], sides=6, radii=[0.065, 0.049, 0.044],
                            smooth_pts=3, split=60))
        d = (Vector((s * HAND.x, HAND.y, HAND.z)) - wr).normalized()
        parts.append(L.tube(f"Cuff_{s}", [wr - d * 0.018, wr + d * 0.026], 0.052, M["suit2"], sides=6, split=50))
        hand = Vector((s * HAND.x, HAND.y, HAND.z))
        parts.append(L.sphere(f"Mitt_{s}", hand, 0.064, M["glove"], segs=8, rings=6, scale=(0.95, 1.12, 0.92)))
        parts.append(L.sphere(f"Thumb_{s}", hand + Vector((-s * 0.045, -0.01, 0.035)), 0.026, M["glove"], segs=5, rings=3))
    # --- legs and boots
    for s in (-1, 1):
        hip = Vector((s * 0.085, -0.04, 0.07))
        knee = Vector((s * 0.10, -0.23, 0.11))
        ank = Vector((s * 0.105, -0.30, -0.06))
        parts.append(L.tube(f"Leg_{s}", [hip, knee, ank], 0.06, M["suit"], sides=6, radii=[0.075, 0.062, 0.052],
                            split=60))
        parts.append(L.box(f"Boot_{s}", (s * 0.105, -0.345, -0.085), (0.10, 0.17, 0.08), M["boot"], bev=0.03, segs=1))
        parts.append(L.box(f"Sole_{s}", (s * 0.105, -0.345, -0.126), (0.105, 0.175, 0.02), M["sole"]))
    L.join("Driver", parts)


build()
size = L.export_glb(OUT)
print(f"=== DRIVER: {L.tri_count()} tris, {size / 1024:.1f} KB -> {OUT}")
