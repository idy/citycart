"""OFO-199 two-wheel share bike, in three levels of detail.

blender -b -P scripts/blender/build_ofo199.py [-- <out_body_glb>]

Blender forward is -Y, glTF forward is +Z. Both axles lie on X=0.
The rider, crank arms and pedals are animated by the renderer.
"""
import math
import os
from pathlib import Path
import sys

import numpy as np

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
out = Path(argv[0]).resolve() if argv else Path(L.ASSETS) / "vehicles/ofo199/body.glb"

RADIUS = 0.41
HALF_BASE = 0.67
CRANK = (0, 0.06, 0.405)


def number_plate():
    """Small black italic 199 and the four fasteners, baked onto one yellow badge."""
    y, x = np.mgrid[0:144, 0:256]
    img = np.ones((144, 256, 4), dtype=np.float32)
    img[:, :, :3] = [1.0, 0.75, 0.02]
    frame = np.minimum(np.minimum(x, 255 - x), np.minimum(y, 143 - y))
    img[frame < 5, :3] = [0.91, 0.57, 0.03]
    img[frame < 2, :3] = [1.0, 0.86, 0.34]
    bolts = np.hypot(np.abs(x - 128) - 112, np.abs(y - 72) - 56)
    for radius, shade in ((8, 0.35), (6, 0.92), (3, 0.46)):
        img[bolts <= radius, :3] = shade
    u = x + (y - 72) * 0.20
    ink = ((u > 47) & (u < 70) & (y > 23) & (y < 121))
    ink |= (u >= 29) & (u <= 60) & (y + 0.7 * u >= 60) & (y + 0.7 * u < 82)
    for left in (87, 159):
        a = u - left
        loop = (np.abs(a - 30) / 30)**4 + (np.abs(y - 53) / 32)**4 < 1
        hole = (np.abs(a - 30) / 10)**4 + (np.abs(y - 53) / 13)**4 < 1
        leg = (a > 39) & (a < 60) & (y > 54) & (y <= 102)
        toe = (np.abs(a - 30) / 30)**3 + (np.abs(y - 101) / 22)**3 < 1
        ink |= (loop & ~hole) | leg | (toe & ((y >= 101) | ((y > 91) & (a < 21))))
    img[ink, :3] = [0.065, 0.08, 0.11]
    return L.tex_mat("Plate_199", L.image_from_array("Number", img))


def wheel(parent, front, lod):
    """Shared tyre/rim profile. The wheel node origin, not its centre of mass, is the axle."""
    n = (28, 20, 12)[lod]
    spokes = (20, 12, 8)[lod]
    profile = (
        [(-.027, .337), (-.027, .358), (-.039, .369), (-.040, .390),
         (-.020, RADIUS), (.020, RADIUS), (.040, .390), (.039, .369), (.027, .358), (.027, .337)],
        [(-.027, .337), (-.036, .364), (-.023, RADIUS), (.023, RADIUS),
         (.036, .364), (.027, .337)],
        [(-.025, .337), (-.035, .363), (-.035, RADIUS), (.035, RADIUS),
         (.035, .363), (.025, .337)],
    )[lod]
    tyre = L.lathe("Tyre", profile, n, rubber, closed=True, split=68)
    tyre.data.materials.append(rim)
    for face in tyre.data.polygons:
        if max(math.hypot(*tyre.data.vertices[j].co.yz) for j in face.vertices) < .365:
            face.material_index = 1
    parts = [tyre, L.cyl("Hub", (0, 0, 0), .048, .126, silver, (10, 7, 5)[lod], axis="X")]
    for i in range(spokes):
        a = math.tau * i / spokes
        y, z = math.cos(a), math.sin(a)
        sign = 1 if i % 2 == 0 else -1
        start = (.038 * sign, .038 * y, .038 * z)
        end = (0, .344 * y, .344 * z)
        if lod == 2:
            # Back-to-back triangles keep distant spokes visible from either side.
            a = start
            b = (0, end[1] + z * .011, end[2] - y * .011)
            c = (0, end[1] - z * .011, end[2] + y * .011)
            parts.extend([L.ngon("Spoke", [a, b, c], silver), L.ngon("Spoke", [a, c, b], silver)])
        else:
            parts.append(L.tube("Spoke", [start, end], (.0047, .006)[lod],
                                chrome, sides=3, caps=False, split=None))
    if lod == 0:
        for sign in (-1, 1):
            parts.append(L.cyl("AxleNut", (.087 * sign, 0, 0), .024, .028, dark, 6, axis="X"))
            parts.append(L.cyl("AxleCap", (.102 * sign, 0, 0), .015, .006, silver, 6, axis="X"))
    pivot = L.join("Wheel_F" if front else "Wheel_R", parts, parent)
    pivot.location = (0, -HALF_BASE if front else HALF_BASE, RADIUS)


def frame(parent, lod):
    parts = []
    sides = (9, 6, 4)[lod]

    def pipe(points, radius, mat=paint, radii=None):
        parts.append(L.tube("FrameTube", points, radius, mat, sides=sides, radii=radii,
                            split=None, caps=False))

    # Step-through frame. Open space above the curved tubes is the most
    # important part of the silhouette at handheld resolution.
    for layer in range(2 if lod != 2 else 1):
        curve = [(0, .086, .43 + layer * .074), (0, -.045, .445 + layer * .095),
                 (0, -.13, .515 + layer * .104), (0, -.26, .751 + layer * .104),
                 (0, -.36, .897 + layer * .093), (0, -.431, .942 + layer * .098)]
        parts.append(L.tube("StepThrough", curve, .037 if layer == 0 else .024, paint,
                            sides=sides, split=None, smooth_pts=3 if lod == 0 else 0, caps=False))
    pipe([CRANK, (0, .25, .792)], .040)
    pipe([(0, .25, .783), (0, .306, .90)], .029, silver)
    pipe([(0, -.46, .868), (0, -.390, 1.108)], .052)
    pipe([(0, -.39, 1.086), (0, -.359, 1.185)], .029, silver)
    if lod == 0:
        for a, b in ((.863, .89), (1.071, 1.112)):
            end_points = [(0, -.46 + (h - .868) * .292, h) for h in (a, b)]
            parts.append(L.tube("Headset", end_points, .057, dark, sides=10))
        parts.append(L.tube("SeatClamp", [(0, .239, .765), (0, .26, .803)], .046, dark, sides=10))

    for sign in (-1, 1):
        s = sign * .075
        # Fork legs and rear stays straddle the two thin wheels.
        pipe([(0, -.446, .928), (s, -.497, .841), (s, -.604, .51), (s, -.67, .41)],
             .022, radii=[.045, .034, .022, .026])
        pipe([(0, .079, .405), (s, .298, .406), (s, .67, .41)], .025)
        pipe([(s, .67, .41), (s, .375, .636), (0, .212, .725)], .021)
        if lod == 0:
            for hub in (-HALF_BASE, HALF_BASE):
                parts.append(L.cyl("Dropout", (s, hub, RADIUS), .035, .028, paint, sides, axis="X"))
        if lod == 0:
            pipe([(s, .67, .41), (s, .944, .744)], .006, dark)

    # Tapered saddle with a broad rear pad, saddle top at socket_driver.
    seats = [(-.15, .19, .884, .018), (-.08, .302, .893, .032),
             (.055, .302, .90, .040), (.13, .16, .907, .021)]
    sections = []
    for y, width, z, r in seats:
        if lod == 2 and y == -.08:
            continue
        sections.append([(width * .5 * math.cos(t), .31 + y, z + r * math.sin(t))
                         for t in [i * math.tau / 8 for i in range(8)]])
    parts.append(L.loft("Saddle", sections, dark, split=65))

    # Fender and taillight follow the rear tyre curvature.
    profile = [(-.064, .423), (-.064, .447), (0, .462), (.064, .447), (.064, .423)]
    if lod == 2:
        profile = [(-.064, .433), (0, .46), (.064, .433)]
    parts.append(L.lathe("RearMudguard", profile, (18, 10, 7)[lod], paint, center=(0, .67, .41),
                         closed=True, split=62, arc=(.30, 2.56)))
    if lod == 2:
        parts.append(L.box("Reflector", (0, 1.029, .691), (.132, .034, .168), lamp,
                           rot=(.66, 0, 0)))
    else:
        # Separate gasket and convex lens. Both close at the ends of the sweep.
        for h, tint, width, arc in ((.440, dark, .074, .237), (.463, lamp, .061, .208)):
            sections = []
            for a in [-1, 0, 1] if lod else [-1, -.80, 0, .80, 1]:
                taper = .68 if abs(a) == 1 else 1
                t = .68 + a * arc
                sections.append([(x * width * taper, .67 + r * math.cos(t), .41 + r * math.sin(t))
                                 for x, r in ((-1, h), (-1, h + .018), (0, h + .035 * taper),
                                              (1, h + .018), (1, h))])
            parts.append(L.loft("RearLight", sections, tint))
    if lod < 2:
        # An open inverted U clears the moving tyre.
        lock = [(-.104, .288), (-.104, .492), (.104, .492), (.104, .288),
                (.066, .288), (.066, .461), (-.066, .461), (-.066, .288)]
        sections = [[(x, .67 + r * math.cos(t), .41 + r * math.sin(t)) for x, r in lock]
                    for t in (1.74, 1.98)]
        parts.append(L.loft("WheelLock", sections, dark))
    if lod == 0:
        for sign in (-1, 1):
            parts.append(L.cyl("LockBarrel", (.106 * sign, .55, .81), .034, .013, silver, 10, axis="X"))
            parts.append(L.box("Key", (.114 * sign, .55, .805), (.005, .01, .036), dark))
    L.join("StepThroughFrame", parts, parent)


def crank(parent, lod):
    parts = [L.cyl("BottomBracket", CRANK, .045, .207, dark, (10, 6, 5)[lod], axis="X")]
    if lod == 0:
        parts.append(L.lathe("CrankRing", [(-.012, .091), (-.012, .114), (.012, .114), (.012, .091)],
                             16, silver, center=(.09, .06, .405), closed=True))
        for i in range(5):
            t = math.tau * i / 5
            parts.append(L.tube("Spider", [(.09, .06, .405), (.09, .06 + .099 * math.cos(t),
                                                                    .405 + .099 * math.sin(t))],
                                .013, silver, sides=4, caps=False))
        parts.append(L.cyl("Cog", (.092, .67, .41), .046, .020, silver, 8, axis="X"))
    else:
        parts.append(L.cyl("CrankRing", (.09, .06, .405), .110, .018, silver,
                           7 if lod == 2 else 11, axis="X"))
    for sign in (-1, 1):
        parts.append(L.tube("Chain", [(.093, .06, .405 + .110 * sign), (.093, .67, .41 + .045 * sign)],
                            .011, dark, sides=4, caps=False))
    L.join("Drivetrain", parts, parent)


def handlebars(parent, lod):
    sides = (8, 6, 4)[lod]
    handle = [(-.34, -.34, 1.24), (-.165, -.34, 1.24), (-.083, -.36, 1.176),
              (.083, -.36, 1.176), (.165, -.34, 1.24), (.34, -.34, 1.24)]
    parts = [L.tube("Handlebar", handle, .021, chrome, sides=sides, caps=False,
                    split=None, smooth_pts=3 if lod == 0 else 0)]
    for sign in (-1, 1):
        parts.append(L.cyl("Grip", (sign * .27, -.34, 1.24), .036, .166, dark, sides, axis="X"))
    if lod < 2:
        parts.append(L.cyl("BellMount", (-.165, -.34, 1.265), .026, .055, dark, 6))
        parts.append(L.sphere("Bell", (-.165, -.34, 1.298), .060, chrome, (10, 6)[lod],
                              (6, 3)[lod], scale=(1, 1, .67)))
        parts.append(L.cyl("BellBase", (-.165, -.34, 1.291), .063, .014, dark, sides))
    L.join("Handlebars", parts, parent)


def basket(parent, lod):
    parts = []
    # Flared corners make room for the drink without hiding the fork.
    def corners(t):
        x, y = .205 + t * .036, .13 + t * .033
        return [(a*x, -.643 + b*y, .904 + .255*t)
                for a, b in [(1, 1), (-1, 1), (-1, -1), (1, -1)]]

    bottom, top = corners(0), corners(1)
    parts.append(L.box("BasketFloor", (0, -.643, .906), (.410, .26, .018), dark))
    for t in ([0, .25, .5, .75, 1], [0, .5, 1], [1])[lod]:
        parts.append(L.tube("BasketRim", corners(t), .012 if t == 1 else .006, dark,
                            sides=(5, 4, 3)[lod], closed=True, split=55))
    count = (6, 3, 2)[lod]
    for i in range(4):
        for j in range(count):
            def along(edge):
                a, b = edge[i], edge[(i+1) % 4]
                return tuple(x + (y - x) * j / count for x, y in zip(a, b))
            parts.append(L.tube("Wire", [along(bottom), along(top)], .006 if lod == 0 else .010,
                                dark, sides=3, caps=False))
    parts.append(L.box("BasketMount", (0, -.464, 1.032), (.122, .138, .094), dark))
    if lod != 2:
        for sign in (-1, 1):
            parts.append(L.tube("BasketSupport", [(sign * .08, -.442, .902), (sign * .14, -.637, .9)],
                                .012, silver, sides=4))
    parts.append(L.box("PlateSupport", (0, -.798, 1.045), (.288, .015, .167), rim,
                       bev=.006 if lod == 0 else 0, rot=(.13, 0, 0)))
    if lod < 2:
        parts.append(L.uv_quad("Plate", [(-.144, -.8, .963), (.144, -.8, .963),
                                          (.144, -.821, 1.127), (-.144, -.821, 1.127)], plate))
    n = (12, 7, 5)[lod]
    parts.append(L.cyl("LimeSoda", (.087, -.63, 1.073), .072, .321, green, n, r2=.096, split=None))
    if lod < 2:
        parts.append(L.cyl("Lid", (.087, -.63, 1.235), .101, .023, white, n))
        parts.append(L.sphere("Dome", (.087, -.63, 1.247), .09, ice, n, (5, 3)[lod], scale=(1, 1, .58)))
    parts.append(L.tube("Straw", [(.087, -.63, 1.243), (.143, -.658, 1.393)], .013, lime, sides=5))
    L.join("Basket", parts, parent)


def build(path, lod):
    root = L.empty("OFO199")
    for key, loc in {
        "driver": (0, .31, .94), "crank": CRANK, "handlebar": (0, -.34, 1.24),
        "fx": (0, 1.08, .39),
    }.items():
        L.empty("socket_" + key, loc, root)
    wheel(root, True, lod)
    wheel(root, False, lod)
    frame(root, lod)
    crank(root, lod)
    handlebars(root, lod)
    basket(root, lod)
    size = L.export_glb(str(path))
    print(f"=== {path.name}: {L.tri_count()} triangles, {size/1024:.1f} KiB")
    for o in sorted(L.scene().objects, key=lambda o: o.name):
        if o.type == "MESH":
            print(f"    {o.name}  {L.tri_count([o])}")


for lod, filepath in enumerate((out, out.with_name("body_lite.glb"), out.with_name("body_ai.glb"))):
    L.reset()
    paint = L.mat("Mat_PaintPrimary", L.hexc("#FFC400"), metallic=.14, roughness=.29, coat=.4)
    dark = L.mat("Black", L.hexc("#242938"), metallic=.12, roughness=.36)
    rubber = L.mat("Rubber", L.hexc("#161B27"), roughness=.64)
    rim = L.mat("YellowRim", L.hexc("#FFBC05"), metallic=.25, roughness=.27)
    silver = L.mat("Aluminium", L.hexc("#ABB9C9"), metallic=.6, roughness=.25)
    chrome = L.mat("Chrome", L.hexc("#E1E6EE"), metallic=.72, roughness=.19)
    green = L.mat("LimeSoda", L.hexc("#8DC815"), roughness=.22)
    lime = L.mat("Straw", L.hexc("#ADFF24"), roughness=.29)
    white = L.mat("Lid", L.hexc("#FFFFFF"))
    ice = L.mat("Glass", L.hexc("#E0F7BF"), roughness=.18)
    lamp = L.mat("Ruby", L.hexc("#FF243B"), emission=(1., .01, .02), strength=.65)
    plate = number_plate()
    build(filepath, lod)
