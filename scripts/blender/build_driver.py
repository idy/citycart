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

HELMET_C = Vector((0.0, 0.0, 0.645))
HELMET_R = 0.255
HELMET_S = Vector((1.0, 1.08, 0.97))
STRIPE = 0.058
HAND = Vector((0.19, -0.345, 0.50))


def helmet(M):
    # lathe around X: rings are planes x=const, so the centre stripe is an exact band of faces
    edges = [-1.0, -0.88, -0.68, -0.45, -0.24, -STRIPE / HELMET_R, STRIPE / HELMET_R, 0.24, 0.45, 0.68, 0.88, 1.0]
    prof = []
    for c in edges:
        c = max(-1.0, min(1.0, c))
        prof.append((HELMET_R * c, HELMET_R * math.sqrt(max(0.0, 1 - c * c))))
    o = L.lathe("Helmet", prof, 18, M["white"], axis="X", split=None)
    o.data.transform(Matrix.Diagonal((*HELMET_S, 1)))
    o.data.materials.append(M["red"])
    for p in o.data.polygons:
        if abs(p.center.x) < STRIPE * 0.99:
            p.material_index = 1
    L.transform(o, HELMET_C)
    return o


def helmet_patch(name, th0, th1, lat, nu, nv, off, material, rim=0.0):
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
            p = Vector((d.x * HELMET_S.x, d.y * HELMET_S.y, d.z * HELMET_S.z)) * (HELMET_R + off)
            row.append(bm.verts.new(p))
        grid.append(row)
    for i in range(nu):
        for j in range(nv):
            bm.faces.new((grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]))
    if rim > 0:
        # extrude the outline back into the shell so the visor has a visible lip, no hidden back faces
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        boundary = [e for e in bm.edges if e.is_boundary]
        ret = bmesh.ops.extrude_edge_only(bm, edges=boundary)
        for v in [g for g in ret["geom"] if isinstance(g, bmesh.types.BMVert)]:
            v.co = v.co * ((HELMET_R + off - rim) / (HELMET_R + off))
    o = L.obj_from_bm(name, bm, material, split=None)
    L.transform(o, HELMET_C)
    return L.finish(o, split=50)


def build():
    L.reset()
    M = {
        "white": L.mat("Helmet_White", L.hexc("#F7F8FA"), 0.05, 0.18, coat=0.8),
        "red": L.mat("Helmet_Stripe_Red", L.hexc("#E5262F"), 0.05, 0.2, coat=0.8),
        "visor": L.mat("Visor_Dark", L.hexc("#1B2740"), 0.6, 0.08, coat=1.0),
        "glint": L.mat("Visor_Glint", L.hexc("#EAF6FF"), 0.0, 0.1),
        "suit": L.mat("Suit_Blue", L.hexc("#2E67D6"), 0.0, 0.55),
        "suit2": L.mat("Suit_White", L.hexc("#F1F3F6"), 0.0, 0.5),
        "glove": L.mat("Glove_Red", L.hexc("#E23838"), 0.0, 0.5),
        "scarf": L.mat("Scarf_Yellow", L.hexc("#FFC53A"), 0.0, 0.55),
        "boot": L.mat("Boot_White", L.hexc("#EEF0F3"), 0.0, 0.45),
        "sole": L.mat("Boot_Sole", L.hexc("#2A2D33"), 0.0, 0.7),
        "belt": L.mat("Belt_Dark", L.hexc("#262A31"), 0.2, 0.5),
    }
    parts = []
    # --- helmet, visor, glint
    parts.append(helmet(M))
    parts.append(helmet_patch("Visor", -72, 72, lambda t: (-27 + 9 * t ** 4, 21 - 7 * t ** 4), 12, 3, 0.009,
                              M["visor"], rim=0.014))
    parts.append(helmet_patch("Glint", -50, -24, lambda t: (9 + 1.5 * t, 14 + 1.5 * t), 3, 1, 0.0135, M["glint"]))
    # --- torso (lathe around Z, flattened front/back) with a white chest/back stripe
    tprof = [(0.02, 0.0), (0.03, 0.145), (0.12, 0.172), (0.24, 0.178), (0.32, 0.160), (0.38, 0.118), (0.42, 0.0)]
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
    L.transform(torso, (0, 0.03, 0))
    parts.append(L.finish(torso, split=55))
    # --- scarf: collar ring + two draped tails down the back
    parts.append(L.torus("ScarfCollar", (0, 0.025, 0.415), 0.105, 0.038, M["scarf"], seg=12, mseg=4, axis="Z"))
    for s in (-1, 1):
        path = [Vector((s * 0.035, 0.11, 0.42)), Vector((s * 0.07, 0.19, 0.37)), Vector((s * 0.10, 0.235, 0.29)),
                Vector((s * 0.135, 0.255, 0.21))]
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
        sh = Vector((s * 0.165, 0.03, 0.335))
        el = Vector((s * 0.235, -0.16, 0.285))
        wr = Vector((s * HAND.x, HAND.y + 0.06, HAND.z - 0.035))
        parts.append(L.tube(f"Arm_{s}", [sh, el, wr], 0.05, M["suit"], sides=6, radii=[0.060, 0.050, 0.044],
                            smooth_pts=3, split=60))
        d = (Vector((s * HAND.x, HAND.y, HAND.z)) - wr).normalized()
        parts.append(L.tube(f"Cuff_{s}", [wr - d * 0.005, wr + d * 0.04], 0.052, M["glove"], sides=6, split=50))
        hand = Vector((s * HAND.x, HAND.y, HAND.z))
        parts.append(L.sphere(f"Mitt_{s}", hand, 0.064, M["glove"], segs=8, rings=6, scale=(0.95, 1.12, 0.92)))
        parts.append(L.sphere(f"Thumb_{s}", hand + Vector((-s * 0.045, -0.01, 0.035)), 0.026, M["glove"], segs=5, rings=3))
    # --- pelvis, legs, boots
    parts.append(L.sphere("Pelvis", (0, 0.0, 0.07), 0.15, M["suit"], segs=10, rings=5, scale=(1.0, 0.85, 0.55)))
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
