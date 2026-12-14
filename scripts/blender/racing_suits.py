"""Seat-relative racing jackets and scarves, shared by the two riding poses."""

from math import atan2, sqrt

from mathutils import Vector

import cclib as L


def _paint(r, obj, selector):
    """Colour panels on the existing loops rather than stacking decal geometry."""
    slots = {}
    for face in obj.data.polygons:
        shade = selector(face)
        if shade is None:
            continue
        if shade not in slots:
            slots[shade] = len(obj.data.materials)
            obj.data.materials.append(r.mat(shade))
        face.material_index = slots[shade]


def _jacket(r, suit, scarf, shoulder):
    # The first narrow ring is a waist seam. The higher rings distinguish the
    # straight team strip, shoulder yoke, crossed sash and side gussets.
    if r.small:
        profile = [(0, 0), (0.062, 0.192), (0.26, 0.20), (0.358, 0.153), (0.4, 0)]
    else:
        profile = [
            (0, 0),
            (0.059, 0.197),
            (0.107, 0.178),
            (0.234, 0.20),
            (0.307, 0.192),
            (0.367, 0.148),
            (0.392, 0),
        ]
    jacket = L.lathe(
        "Jacket", profile, 6 if r.small else 16 if r.close else 10, r.mat(suit), axis="Z", split=None
    )

    def panel(face):
        x, y, z = face.center
        across = abs(atan2(x, abs(y)))
        if z < 0.06:
            return "navy"
        if z < 0.107:
            return "white" if abs(x) < 0.046 else "navy"
        if r.close and y < 0 and across < 0.93:
            # Keep a clean body-colour field behind the checkered patches.
            return "cherry" if suit == "raspberry" else "ocean" if suit == "blue" else None
        if suit == "teal":
            if across < 0.27:
                return "white"
            if z > 0.23 and across > 0.7:
                return "blue"
        elif suit == "fern":
            if z > 0.307 or (z > 0.234 and across < 0.6):
                return "white"
            if across > 0.8:
                return "mint"
        elif suit == "raspberry":
            if z > 0.307:
                return scarf
            if abs(x - (z - 0.213) * 1.45) < 0.07:
                return "white"
        else:
            if 0.28 < across < 0.84:
                return "white"
            if z > 0.307 or across > 0.94:
                return "navy"
        return None

    _paint(r, jacket, panel)
    for v in jacket.data.vertices:
        v.co.y = v.co.y * 0.75 + shoulder * v.co.z / 0.32
    r.parts.append(jacket)
    if r.small:
        return
    # The zipper follows the bend of the chest including cycling lean.
    path = [(0, shoulder * z / 0.32 - 0.75 * radius - 0.002, z) for z, radius in profile[2:6]]
    if not r.close:
        r.stroke("navy", path, [0.007] * 4, 3)
    else:
        _lapels(r, suit, shoulder, profile)
        r.egg("white", (0, shoulder * 0.246 - 0.138, 0.082), (0.043, 0.011, 0.023), 6, 3)
        for s in (-1, 1):
            pts = [(s * radius * 0.709, shoulder * z / 0.32 - radius * 0.534, z) for z, radius in profile[2:6]]
            r.stroke(scarf, pts, [0.006] * 4, 4)


def _lapels(r, suit, shoulder, profile):
    """Project the undershirt and woven checker patches onto the bent jacket."""

    def chest(x, z, depth=0.003):
        for (a, before), (b, after) in zip(profile, profile[1:]):
            if a <= z <= b:
                radius = before + (after - before) * (z - a) / (b - a)
                return (x, shoulder * z / 0.32 - 0.75 * sqrt(radius * radius - x * x) - depth, z)
        raise ValueError(f"Lapels beyond jacket at {z}")

    fabric = "navy" if suit in ("teal", "blue") else "white"
    levels = [(0.006, 0.161), (0.029, 0.238), (0.066, 0.305), (0.113, 0.353)]
    bib = [chest(x, z) for w, z in levels for x in (-w, 0, w)]
    r.relief(fabric, bib, [(i, i + 1, i + 4, i + 3) for i in (0, 1, 3, 4, 6, 7)])
    r.stroke("ink", [chest(0, 0.105), chest(0, 0.162)], [0.008, 0.008], 4)
    r.egg("white", chest(0, 0.161, 0.012), (0.014, 0.009, 0.022), 6, 3)
    for side in (-1, 1):
        rail = [chest(side * w, z, 0.007) for w, z in levels]
        r.stroke("white", rail, [0.005, 0.005, 0.007, 0.009], 4)
        # Four small checks in two offset rows. Use the same winding on both sides.
        for row in range(2):
            for col in range(4):
                if (row + col) % 2:
                    continue
                x = (0.0625 + 0.019 * col) * side - 0.0095
                z = 0.207 + 0.021 * row
                pts = [chest(x + u, z + v, 0.004) for u, v in [(0, 0), (0.019, 0), (0.019, 0.021), (0, 0.021)]]
                r.relief("white", pts, [(0, 1, 2, 3)])


def _silk(r, suit, scarf, shoulder):
    """Angled scarf folds, plus the individual knot or streaming tie."""
    side = -1 if suit == "teal" else 1
    fold = [
        (-side * 0.164, shoulder - 0.065, 0.382),
        (0, shoulder - 0.154, 0.331),
        (side * 0.12, shoulder - 0.132, 0.334),
        (side * 0.178, shoulder - 0.035, 0.377),
    ]
    r.stroke(scarf, fold, [0.022, 0.034, 0.032, 0.026], 7)
    if suit == "raspberry":
        return
    r.egg(scarf, (0.129 * side, shoulder - 0.136, 0.341), (0.042, 0.042, 0.044), 7, 4)
    # Keep the end above the raised gloves. Rin's is longer and flares upward.
    path = [
        (0.138, 0.126, 0.344),
        (0.232, 0.082, 0.341),
        (0.343, -0.002, 0.406) if suit == "blue" else (0.297, 0.058, 0.289),
    ]
    loops = []
    for i, (x, y, z) in enumerate(path):
        w = (0.019, 0.041, 0.031)[i]
        loops.append(
            [
                (x * side, shoulder - y + t, z + e * w)
                for t, e in [(-0.014, -1), (0.009, -1), (0.009, 1), (-0.014, 1)]
            ]
        )
    r.parts.append(L.loft("Tie", loops, r.mat(scarf), cap_start=False, split=55))


def _neckerchief(r, suit, scarf, shoulder):
    collar = r.egg(
        scarf,
        (0, shoulder, 0.363),
        (0.207, 0.175, 0.068),
        6 if r.small else 12 if r.close else 6,
        2 if r.small else 5 if r.close else 3,
    )
    if r.small:
        return
    if r.close:
        _silk(r, suit, scarf, shoulder)
        _paint(r, collar, lambda p: "white" if p.center.z < 0.312 else None)
        r.egg(scarf, (0, shoulder + 0.147, 0.351), (0.065, 0.064, 0.054), 8, 4)
    # Two tapered ribbon ends trail behind the shoulders. Wide, asymmetric
    # silhouettes keep each suit readable from the chase camera.
    sweep, reach = {
        "teal": (0.095, 0.39),
        "fern": (-0.086, 0.355),
        "raspberry": (0.012, 0.38),
        "blue": (-0.064, 0.412),
    }[suit]
    for s in (-1, 1):
        path = [
            (s * 0.028, shoulder + 0.122, 0.362),
            (s * 0.077, shoulder + 0.233, 0.302),
            (s * 0.126 + sweep * 0.7, shoulder + reach * 0.87, 0.277 + s * sweep * 0.4),
            (s * 0.141 + sweep, shoulder + reach, 0.272 + s * sweep * 0.51),
        ]
        sections = []
        for i, (x, y, z) in enumerate(path):
            w = (0.032, 0.061, 0.053, 0.045)[i]
            sections.append(
                [
                    (x + sign * w, y, z + sign * s * 0.011 + h)
                    for sign, h in [(-1, -0.007), (1, -0.007), (1, 0.007), (-1, 0.007)]
                ]
            )
        tail = L.loft("Scarf", sections, r.mat(scarf), cap_start=False, split=50)
        _paint(r, tail, lambda p: "white" if p.center.y > shoulder + reach * 0.872 else None)
        r.parts.append(tail)


def _arm(r, s, suit, scarf, shoulder):
    hand = Vector((0.27 * s, -0.65, 0.30)) if r.bike else Vector((0.20 * s, -0.304, 0.314))
    elbow = Vector((0.26 * s, -0.406 if r.bike else -0.14, 0.212))
    start = Vector((s * 0.114, shoulder, 0.295))
    if r.small:
        r.stroke(suit, [start, elbow, hand], [0.09, 0.074, 0.061], 3)
        r.egg("navy", hand, (0.08, 0.078, 0.072), 4, 2)
        return
    wrist = hand.lerp(elbow, 0.19)
    if r.close:
        points = [
            start,
            start.lerp(elbow, 0.33),
            start.lerp(elbow, 0.52),
            elbow,
            hand.lerp(elbow, 0.55),
            hand.lerp(elbow, 0.33),
            wrist,
        ]
        radii = [0.091, 0.093, 0.081, 0.076, 0.071, 0.071, 0.063]
        shades = [suit, "white", suit, suit, "navy", scarf]
        sides = 8
    else:
        points = [start, start.lerp(elbow, 0.44), elbow, hand.lerp(elbow, 0.43), wrist]
        radii = [0.09, 0.089, 0.075, 0.07, 0.063]
        shades = [suit, "white", suit, scarf]
        sides = 5
    arm = L.tube("Sleeve", points, radii[0], r.mat(suit), radii=radii, caps=False, sides=sides, split=None)
    _paint(r, arm, lambda f: shades[f.index // sides] if shades[f.index // sides] != suit else None)
    r.parts.append(arm)
    mitt = r.egg("navy", hand, (0.08, 0.082, 0.071), 9 if r.close else 6, 5 if r.close else 3)
    _paint(r, mitt, lambda p: scarf if p.center.z > hand.z + 0.022 else None)
    if r.close:
        r.egg("white", hand + Vector((-s * 0.056, -0.019, 0.019)), (0.036, 0.045, 0.044), 6, 4)
        r.egg("navy", hand + Vector((0, -0.012, 0.060)), (0.041, 0.043, 0.014), 6, 3)
        r.egg(suit, start.lerp(elbow, 0.24), (0.09, 0.095, 0.094), 8, 4)


def _boot(r, s, scarf):
    hip = (s * 0.09, -0.015, 0.073)
    knee = (s * 0.107, -0.213, 0.112)
    ankle = (s * 0.107, -0.332, 0.041)
    r.stroke("navy", [hip, knee, ankle], [0.081, 0.069, 0.057], 7 if r.close else 4)
    boot = r.egg(
        "white", (s * 0.107, -0.348, 0.045), (0.077, 0.091, 0.055), 8 if r.close else 5, 5 if r.close else 3
    )
    _paint(r, boot, lambda f: "navy" if f.center.z < 0.027 else None)
    if r.close:
        r.egg(scarf, (s * 0.107, -0.365, 0.085), (0.059, 0.035, 0.017), 6, 3)
        r.egg("navy", (s * 0.107, -0.353, 0.012), (0.08, 0.091, 0.015), 7, 3)


def build_suit(r, suit, scarf):
    """Build the torso at the seat origin, reserving bicycle legs for runtime IK."""
    shoulder = -0.229 if r.bike else -0.01
    # Keep the lower ring inside the scarf and the top one inside the
    # skull. The cyclist leans further forward than the seated driver.
    r.stroke(
        "ivory",
        [(0, shoulder, 0.355), (0, r.h.y - 0.008, r.h.z - 0.110)],
        [0.073, 0.066],
        12 if r.close else 5,
    )
    _jacket(r, suit, scarf, shoulder)
    _neckerchief(r, suit, scarf, shoulder)
    for side in (-1, 1):
        _arm(r, side, suit, scarf, shoulder)
        if not r.bike and not r.small:
            _boot(r, side, scarf)
