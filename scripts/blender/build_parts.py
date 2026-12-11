"""The 8 upgrade parts (assets/parts/<slot>/<id>/part.glb).

Usage: blender -b -P scripts/blender/build_parts.py [-- <parts_dir>]

Origin = socket point, -Y forward (glTF +Z), +Z up. src/render3d.rs draws
attach parts at their socket scaled 0.78 (wing parts pivot on the origin for
DRS). Engine parts sit on top of the socket, nitro parts point backwards
(+Y) from socket_exhaust, wings rise from socket_wing. Wheel parts are
centred on the axle (axis X) and symmetric so they work on either side.
Parts are untextured: the static loader bakes base colours to vertex colours.
"""
import math
import os
import sys

import bmesh
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True  # keep scripts/blender free of __pycache__
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L  # noqa: E402

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
OUT = os.path.abspath(argv[0]) if argv else os.path.join(L.ASSETS, "parts")


def mats():
    return {
        "alu": L.mat("Alu_Block", L.hexc("#A9B3BF"), 0.75, 0.35),
        "alu_dark": L.mat("Alu_Dark", L.hexc("#6E7884"), 0.7, 0.4),
        "red": L.mat("Cam_Red", L.hexc("#D9262D"), 0.2, 0.3, coat=0.6),
        "black": L.mat("Black_Satin", L.hexc("#1D2026"), 0.2, 0.45),
        "chrome": L.mat("Chrome", L.hexc("#DCE2E8"), 0.95, 0.12),
        "bronze": L.mat("Header_Bronze", L.hexc("#B07A45"), 0.85, 0.3),
        "turbo": L.mat("Turbo_Steel", L.hexc("#8C939C"), 0.85, 0.3),
        "turbo_hot": L.mat("Turbo_Hot", L.hexc("#5B4A44"), 0.6, 0.5),
        "blue": L.mat("Nitro_Blue", L.hexc("#1673D9"), 0.6, 0.2, coat=0.8),
        "cyan": L.mat("Nitro_Core", L.hexc("#4FE3FF"), 0.0, 0.1, emission=L.hexc("#4FE3FF"), strength=4.0),
        "gold": L.mat("Gold", L.hexc("#F0B92E"), 0.85, 0.22),
        "tire": L.mat("Tire", L.hexc("#1E2025"), 0.0, 0.8),
        "gunmetal": L.mat("Gunmetal", L.hexc("#3E454F"), 0.8, 0.3),
        "silver": L.mat("Silver_Lip", L.hexc("#C9D0D8"), 0.9, 0.2),
        "yellow": L.mat("Slick_Stripe", L.hexc("#FFD23A"), 0.0, 0.4),
        "carbon": L.mat("Carbon", L.hexc("#22262D"), 0.35, 0.28, coat=0.7),
        "accent": L.mat("Accent_Red", L.hexc("#E3262E"), 0.2, 0.3, coat=0.5),
        "label": L.mat("Bottle_Label", L.hexc("#F2F4F7"), 0.0, 0.4),
    }


def orient(o, origin, direction):
    """Rotate object data so local +Z points along direction, then move to origin."""
    d = Vector(direction).normalized()
    o.data.transform(Matrix.Translation(Vector(origin)) @ d.to_track_quat("Z", "Y").to_matrix().to_4x4())
    return o


def engine_core(M, cover_mat, parts, light=False):
    """Shared inline-four block: sump, block, head, ribbed cam cover, timing cover."""
    bev = 0.0 if light else 0.015
    parts.append(L.box("Sump", (0, 0.0, 0.035), (0.30, 0.30, 0.07), M["alu_dark"], bev=bev))
    parts.append(L.box("Block", (0, 0.0, 0.12), (0.36, 0.36, 0.11), M["alu"], bev=0.02))
    parts.append(L.box("Head", (0, 0.0, 0.205), (0.34, 0.33, 0.065), M["alu"], bev=bev))
    parts.append(L.box("CamCover", (0, 0.0, 0.265), (0.30, 0.29, 0.06), cover_mat, bev=0.024))
    if not light:
        for y in (-0.07, 0.07):
            parts.append(L.box(f"Rib_{y}", (0, y, 0.299), (0.22, 0.026, 0.014), M["black"]))
    # front timing-belt cover with the crank pulley tucked high inside it
    parts.append(L.box("BeltCover", (0.04, -0.192, 0.17), (0.22, 0.03, 0.24), M["black"], bev=bev))
    parts.append(L.cyl("Pulley", (0.04, -0.212, 0.20), 0.05, 0.018, M["alu_dark"], verts=8 if light else 10, axis="Y"))


def engine_stock(M):
    parts = []
    engine_core(M, M["red"], parts)
    # intake runners (right) into a plenum with a round air filter
    for i, y in enumerate((-0.10, -0.035, 0.035, 0.10)):
        parts.append(L.tube(f"Runner_{i}", [(0.16, y, 0.20), (0.225, y, 0.225), (0.24, y * 0.6, 0.30)], 0.019, M["alu"], sides=5,
                            caps=False, split=50))
    parts.append(L.box("Plenum", (0.245, 0.0, 0.32), (0.07, 0.26, 0.06), M["alu"], bev=0.015))
    parts.append(L.lathe("AirFilter", [(0.0, 0.085), (0.012, 0.095), (0.055, 0.095), (0.065, 0.085)],
                         10, M["black"], axis="Z", center=(0.245, 0.0, 0.35), split=50))
    parts.append(L.cyl("FilterLid", (0.245, 0.0, 0.418), 0.07, 0.012, M["chrome"], verts=10))
    # exhaust header (left): four bronze pipes merging backwards
    for i, y in enumerate((-0.10, -0.035, 0.035, 0.10)):
        parts.append(L.tube(f"Header_{i}", [(-0.17, y, 0.19), (-0.235, y, 0.15), (-0.24, y * 0.4 + 0.10, 0.07), (-0.22, 0.22, 0.05)],
                            0.017, M["bronze"], sides=5, caps=False, split=50))
    return parts


def turbo_unit(M, side, parts):
    """Big exposed snail turbo high on one side (reads from the chase camera):
    growing compressor scroll, chrome bell-mouth inlet facing outwards, hot turbine, charge pipe."""
    c = Vector((side * 0.27, 0.05, 0.34))
    scroll = L.torus(f"Scroll_{side}", (0, 0, 0), 0.085, 0.052, M["turbo"], seg=9, mseg=5, axis="X")
    bm = bmesh.new()
    bm.from_mesh(scroll.data)
    for v in bm.verts:
        a = math.atan2(v.co.z, v.co.y)
        grow = 0.78 + 0.38 * ((a + math.pi) / math.tau)
        v.co.y *= grow
        v.co.z *= grow
    bm.to_mesh(scroll.data)
    bm.free()
    L.transform(scroll, c)
    parts.append(scroll)
    face = [(c.x + side * 0.045, c.y + 0.085 * math.cos(a), c.z + 0.085 * math.sin(a)) for a in (k / 9 * math.tau for k in range(9))]
    parts.append(L.ngon(f"ScrollFace_{side}", face if side > 0 else list(reversed(face)), M["turbo"]))
    parts.append(L.cyl(f"Turbine_{side}", tuple(c + Vector((-side * 0.075, 0, 0))), 0.075, 0.07, M["turbo_hot"], verts=8, axis="X"))
    inl = L.lathe(f"Inlet_{side}", [(0.0, 0.058), (0.05, 0.052), (0.085, 0.078)], 9, M["chrome"], axis="X", split=50)
    if side < 0:
        inl.data.transform(Matrix.Scale(-1, 4, (1, 0, 0)))
        inl.data.flip_normals()
    L.transform(inl, tuple(c + Vector((side * 0.045, 0, 0))))
    parts.append(inl)
    mesh_pts = [(c.x + side * 0.095, c.y + 0.054 * math.cos(a), c.z + 0.054 * math.sin(a)) for a in (k / 9 * math.tau for k in range(9))]
    parts.append(L.ngon(f"Mesh_{side}", mesh_pts if side > 0 else list(reversed(mesh_pts)), M["black"]))
    # compressor outlet -> chrome charge pipe arching over to the central plenum
    p0 = c + Vector((-side * 0.01, -0.03, 0.10))
    parts.append(L.tube(f"Charge_{side}", [p0, p0 + Vector((0, -0.05, 0.06)), Vector((side * 0.10, -0.12, 0.47))],
                        0.028, M["chrome"], sides=6, smooth_pts=2, caps=False, split=50))
    # exhaust feed from the manifold (hot)
    parts.append(L.tube(f"Feed_{side}", [Vector((side * 0.17, 0.08, 0.18)), c + Vector((-side * 0.09, 0.02, -0.05))], 0.022,
                        M["turbo_hot"], sides=5, caps=False))


def engine_turbo(M):
    parts = []
    engine_core(M, M["carbon"], parts, light=True)
    parts.append(L.box("CoverStripe", (0, 0.0, 0.297), (0.05, 0.27, 0.012), M["red"]))
    for s in (-1, 1):
        turbo_unit(M, s, parts)
    # intake plenum on top-front fed by both charge pipes, throttle + red blow-off valve
    parts.append(L.box("Plenum", (0, -0.12, 0.46), (0.22, 0.10, 0.08), M["alu"], bev=0.02))
    parts.append(L.cyl("Throttle", (0, -0.17, 0.46), 0.045, 0.05, M["chrome"], verts=8, axis="Y"))
    parts.append(L.cyl("BOV", (0.06, -0.10, 0.52), 0.026, 0.06, M["red"], verts=8))
    parts.append(L.box("PlenumStrut", (0, -0.12, 0.36), (0.04, 0.04, 0.12), M["black"]))
    return parts


def wheel(M, rim_mat, lip_mat, spokes, slick=False):
    parts = []
    r, w = 0.32, 0.28 if slick else 0.26
    hw = w / 2
    seg = 14
    tire = [(-hw * 0.82, r * 0.60), (-hw, r * 0.74), (-hw * 0.95, r * 0.91), (-hw * 0.74, r),
            (hw * 0.74, r), (hw * 0.95, r * 0.91), (hw, r * 0.74), (hw * 0.82, r * 0.60)]
    if slick:
        tire = [(-hw * 0.84, r * 0.60), (-hw, r * 0.76), (-hw * 0.98, r * 0.94), (-hw * 0.86, r),
                (hw * 0.86, r), (hw * 0.98, r * 0.94), (hw, r * 0.76), (hw * 0.84, r * 0.60)]
    parts.append(L.lathe("Tire", tire, seg, M["tire"], split=50))
    if slick:
        for s in (-1, 1):  # hot-slick sidewall stripe on both sides
            parts.append(L.lathe(f"Stripe_{s}", [(s * hw * 1.002, r * 0.70), (s * hw * 1.002, r * 0.78)], seg, M["yellow"], split=30))
    for s in (-1, 1):
        parts.append(L.lathe(f"Lip_{s}", [(s * hw * 0.62, r * 0.60), (s * hw * 0.86, r * 0.625), (s * hw * 0.86, r * 0.56),
                                          (s * hw * 0.62, r * 0.545)], seg, lip_mat, split=40))
    parts.append(L.lathe("Barrel", [(-hw * 0.64, r * 0.55), (hw * 0.64, r * 0.55)], seg, M["black"], split=40))
    for i in range(spokes):
        a = i / spokes * math.tau + math.pi / 2
        ca, sa = math.cos(a), math.sin(a)
        secs = []
        for rad, half in ((r * 0.14, r * 0.085), (r * 0.56, r * (0.06 if spokes > 5 else 0.075))):
            cpt = Vector((0, ca * rad, sa * rad))
            tan = Vector((0, -sa, ca)) * half
            dep = Vector((hw * 0.32, 0, 0))
            secs.append([cpt + tan + dep, cpt - tan + dep, cpt - tan - dep, cpt + tan - dep])
        parts.append(L.loft(f"Spoke_{i}", secs, rim_mat, split=40))
    parts.append(L.cyl("Hub", (0, 0, 0), r * 0.17, hw * 0.75, rim_mat, verts=8, axis="X"))
    for s in (-1, 1):
        parts.append(L.cyl(f"Cap_{s}", (s * hw * 0.40, 0, 0), r * 0.08, 0.03, M["chrome"], verts=8, axis="X"))
    return parts


def bottle(M, name, center, length, radius, parts, label=True, seg=12):
    """N2O bottle lying along Y: domed back end (-Y), chrome valve, blue body with a white label band."""
    cx, cy, cz = center
    y0, y1 = cy - length / 2, cy + length / 2
    prof = [(-length / 2 - radius * 0.55, 0.0), (-length / 2 - radius * 0.45, radius * 0.55), (-length / 2 - radius * 0.2, radius * 0.9),
            (-length / 2, radius), (length / 2, radius), (length / 2 + radius * 0.25, radius * 0.75), (length / 2 + radius * 0.35, 0.0)]
    b = L.lathe(name, [(-p[0], p[1]) for p in prof], seg, M["blue"], axis="Y", split=None)
    L.transform(b, (cx, cy, cz))
    parts.append(L.finish(b, split=50))
    if label:
        parts.append(L.lathe(name + "_Label", [(cy - length * 0.12, radius * 1.006), (cy + length * 0.12, radius * 1.006)], seg, M["label"],
                             axis="Y", split=30))
        L.transform(parts[-1], (cx, 0, cz))
    # valve + knob at the front end (-Y)
    parts.append(L.cyl(name + "_Valve", (cx, y0 - radius * 0.65, cz), radius * 0.28, radius * 0.5, M["chrome"], verts=6, axis="Y"))
    parts.append(L.cyl(name + "_Knob", (cx, y0 - radius * 0.65, cz + radius * 0.35), radius * 0.22, radius * 0.18, M["accent"], verts=6))
    return y1


def nozzle(M, name, base_y, cx, cz, radius, parts, length=0.16, seg=12):
    prof = [(0.0, radius * 0.95), (length * 0.55, radius * 0.9), (length, radius * 1.22), (length * 1.02, radius * 1.12),
            (length * 0.6, radius * 0.72), (length * 0.6, radius * 0.1)]
    n = L.lathe(name, prof, seg, M["chrome"], axis="Y", split=45)
    L.transform(n, (cx, base_y, cz))
    parts.append(n)
    core = [(cx + radius * 0.72 * math.cos(a), base_y + length * 0.62, cz + radius * 0.72 * math.sin(a)) for a in (k / seg * math.tau for k in range(seg))]
    parts.append(L.ngon(name + "_Core", list(reversed(core)), M["cyan"]))


def nitro_single(M):
    parts = []
    end = bottle(M, "Bottle", (0, 0.02, 0.0), 0.34, 0.085, parts)
    for y in (-0.08, 0.10):
        parts.append(L.lathe(f"Strap_{y}", [(y - 0.012, 0.092), (y + 0.012, 0.092)], 12, M["black"], axis="Y", split=30))
    parts.append(L.box("Bracket", (0, 0.01, -0.09), (0.06, 0.26, 0.03), M["black"], bev=0.008))
    nozzle(M, "Nozzle", end + 0.02, 0, 0, 0.07, parts, length=0.14)
    return parts


def nitro_twin(M):
    parts = []
    for s in (-1, 1):
        x = s * 0.33
        parts.append(L.lathe(f"Barrel_{s}", [(-0.02, 0.078), (0.0, 0.088), (0.22, 0.088), (0.24, 0.078)], 10, M["chrome"],
                             axis="Y", split=45))
        L.transform(parts[-1], (x, 0.03, 0.0))
        for y in (0.12,):
            parts.append(L.lathe(f"Band_{s}_{y}", [(y - 0.014, 0.093), (y + 0.014, 0.093)], 10, M["black"], axis="Y", split=30))
            L.transform(parts[-1], (x, 0.03, 0.0))
        nozzle(M, f"Nozzle_{s}", 0.27, x, 0.0, 0.08, parts, length=0.16, seg=10)
        bottle(M, f"Bottle_{s}", (x, -0.16, 0.02), 0.20, 0.072, parts, label=False, seg=8)
        parts.append(L.tube(f"Feed_{s}", [(x * 0.82, -0.27, 0.07), (x * 0.5, -0.30, 0.12), (0.0, -0.28, 0.12)], 0.014, M["accent"], sides=5,
                            caps=False))
    parts.append(L.box("CrossBar", (0, 0.10, -0.02), (0.62, 0.05, 0.05), M["black"], bev=0.012))
    parts.append(L.box("Mount", (0, 0.02, -0.04), (0.10, 0.20, 0.05), M["black"], bev=0.012))
    parts.append(L.cyl("Solenoid", (0, -0.28, 0.12), 0.03, 0.08, M["blue"], verts=8, axis="X"))
    return parts


def airfoil(chord, thick, n=7):
    """Closed cambered airfoil section in (y, z), leading edge at -chord/2 (forward)."""
    up, lo = [], []
    for i in range(n):
        t = i / (n - 1)
        y = -chord / 2 + chord * (1 - math.cos(t * math.pi)) / 2
        th = thick * 5 * (0.2969 * math.sqrt(max(t, 1e-6)) - 0.126 * t - 0.3516 * t * t + 0.2843 * t ** 3 - 0.1036 * t ** 4)
        camber = 0.05 * chord * math.sin(t * math.pi) * 0.8
        up.append((y, camber + th * chord))
        lo.append((y, camber - th * chord * 0.6))
    return up + list(reversed(lo[1:-1]))


def ducktail(M):
    parts = []
    span = 1.04
    # closed section (y, z): flat base, then a concave ramp that kicks up into a thick lip
    sec = [(-0.13, 0.0), (0.10, 0.0), (0.15, 0.03), (0.17, 0.11), (0.15, 0.125), (0.09, 0.075), (0.0, 0.045), (-0.13, 0.03)]
    secs = []
    n = 8
    for i in range(n + 1):
        t = -1 + 2 * i / n
        k = 1.0 - 0.25 * t ** 4   # lip tapers down at the tips
        secs.append([(t * span / 2, y - 0.02 * t * t, z * k) for (y, z) in sec])
    parts.append(L.loft("Lip", secs, M["carbon"], split=35))
    parts.append(L.box("Gurney", (0, 0.168, 0.12), (span * 0.86, 0.012, 0.024), M["accent"], bev=0.004))
    return parts


def wing_element(name, span, chord, thick, h, y_off, aoa_deg, mat, stations=5, n=6):
    base = airfoil(chord, thick, n)
    aoa = math.radians(aoa_deg)
    secs = []
    for i in range(stations):
        t = -1 + 2 * i / (stations - 1)
        secs.append([(t * span / 2, y_off + y * math.cos(aoa) - z * math.sin(aoa), h + y * math.sin(aoa) + z * math.cos(aoa) + 0.014 * t * t)
                     for (y, z) in base])
    return L.loft(name, secs, mat, split=35)


def gt_wing(M):
    parts = []
    span, h = 1.30, 0.42
    parts.append(wing_element("MainPlane", span, 0.28, 0.12, h, -0.02, -8, M["carbon"]))
    parts.append(wing_element("Flap", span, 0.13, 0.10, h + 0.07, 0.15, -24, M["carbon"]))
    parts.append(L.box("Gurney", (0, 0.205, h + 0.115), (span * 0.96, 0.010, 0.026), M["accent"], rot=(-0.4, 0, 0)))
    for s in (-1, 1):
        x = s * (span / 2 + 0.008)
        ep = [(-0.17, h - 0.09), (0.25, h - 0.10), (0.27, h + 0.17), (0.10, h + 0.19), (-0.15, h + 0.07)]
        parts.append(L.prism(f"Endplate_{s}", [(x, y, z) for (y, z) in ep], (s * 0.016, 0, 0), M["carbon"], bev=0.006, split=40))
        parts.append(L.prism(f"EndAccent_{s}", [(x + s * 0.0165, y, z) for (y, z) in [(0.08, h + 0.14), (0.26, h + 0.12), (0.265, h + 0.16), (0.10, h + 0.18)]],
                             (s * 0.002, 0, 0), M["accent"], split=40))
    # swan-neck struts: rise behind the main plane and hook over its top surface
    for s in (-1, 1):
        x = s * 0.30
        path = [Vector((x, 0.0, 0.0)), Vector((x, 0.10, 0.16)), Vector((x, 0.12, 0.36)), Vector((x, 0.05, h + 0.07)), Vector((x, -0.03, h + 0.045))]
        pts = L.catmull(path, 2)
        secs = []
        for i, p in enumerate(pts):
            j0, j1 = max(i - 1, 0), min(i + 1, len(pts) - 1)
            t = (pts[j1] - pts[j0]).normalized()
            side = Vector((1, 0, 0))
            nrm = t.cross(side).normalized()
            wdt = 0.06 - 0.025 * i / (len(pts) - 1)
            secs.append([p + side * 0.012 + nrm * wdt / 2, p - side * 0.012 + nrm * wdt / 2, p - side * 0.012 - nrm * wdt / 2, p + side * 0.012 - nrm * wdt / 2])
        parts.append(L.loft(f"SwanNeck_{s}", secs, M["black"], split=45))
        parts.append(L.box(f"Foot_{s}", (x, 0.0, 0.008), (0.06, 0.10, 0.016), M["black"], bev=0.005))
    return parts


SPECS = [
    ("engine/stock/part.glb", engine_stock),
    ("engine/turbo/part.glb", engine_turbo),
    ("wheels/stock/part.glb", lambda M: wheel(M, M["gunmetal"], M["silver"], 5)),
    ("wheels/slick_gold/part.glb", lambda M: wheel(M, M["gold"], M["gold"], 6, slick=True)),
    ("nitro/single/part.glb", nitro_single),
    ("nitro/twin_chrome/part.glb", nitro_twin),
    ("wing/ducktail/part.glb", ducktail),
    ("wing/carbon_gt/part.glb", gt_wing),
]


def main():
    for rel, fn in SPECS:
        L.reset()
        M = mats()
        parts = fn(M)
        L.join("Part", parts)
        path = os.path.join(OUT, rel)
        size = L.export_glb(path)
        print(f"=== PART {rel:28s} {L.tri_count():5d} tris {size / 1024:6.1f} KB")


main()
