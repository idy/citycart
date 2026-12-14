"""Portrait jackets fitted to the four pilots on the original colour sheet.

Jacket sections use sheet pixels (right, down, toward camera). Sleeves
and scarf folds continue over the back. The main torso uses a solid back
panel to keep the zipper on the front.
"""

from math import cos, pi, sin, sqrt

from mathutils import Vector
from racer_paint import sample


# Jacket centre, shoulders, silhouette half-width and zipper centre at hem.
# Offsets refer to clothing, which isn't quite centred under each head.
CUTS = {
    "blaze": (235, 613, 177, 258, "teal", "sky", "apricot"),
    "sprout": (634, 622, 176, 640, "fern", "gold", "skin"),
    "aya": (1082, 617, 168, 1085, "raspberry", "lilac", "ivory"),
    "rin": (1460, 615, 175, 1476, "blue", "red", "tan"),
}


def build_jacket(r, center_x, center_y, scale):
    cx, shoulder, half, zip_x, suit, scarf, skin = CUTS[r.name]

    def point(x, y, depth):
        return r.h + Vector(((x - center_x) * scale, -depth * scale, (center_y - y) * scale))

    def shell(label, rings, shade):
        """Rings run from left seam through front to right seam and back."""
        n = len(rings[0])
        mid = n // 2
        # Each ring point carries screen coordinates and a clean sample UV.
        xyz = [point(x, y, d) for row in rings for x, y, d, u, v in row]
        tex = [(u, v) for row in rings for x, y, d, u, v in row]
        front, reverse = [], []
        for j in range(len(rings) - 1):
            for i in range(n):
                a = j * n + i
                b = j * n + (i + 1) % n
                faces = front if i < mid else reverse
                faces.append((a, a + n, b + n, b))
        end = (len(rings) - 1) * n
        for i in range(1, n - 1):
            reverse.append((0, i, i + 1))
            reverse.append((end, end + i + 1, end + i))

        # Preserve one set of normals, UVs and lighting around each loop.
        # Only the torso needs a solid back to exclude the front zipper.
        r.surface(label, xyz, front + reverse, shade, tex)
        if label != "Racing jacket":
            return
        mesh = r.parts[-1].data
        # Pick the rear fabric from the same dyed cloth as the front.
        cloth = {"blaze": (300, 731), "sprout": (591, 739), "aya": (1033, 738), "rin": (1420, 730)}
        lining = sample(*cloth[r.name], 3)
        colors = {}
        for i in range(mesh.polygons[len(front)].loop_start, len(mesh.loops)):
            mesh.uv_layers.active.data[i].uv = (-1.0, -1.0)
            vertex = mesh.loops[i].vertex_index
            if vertex in colors:
                continue
            j, k = divmod(vertex, n)
            border = mid if abs(k - mid) < min(n - k, k) else 0
            u, v = tex[j * n + border]
            amount = min(1, abs(sin(2 * pi * k / n)) * 1.15)
            colors[vertex] = sample(round(u), round(v), 2).lerp(lining, amount)
        r.lining_colors[mesh] = colors

    def loft(label, rows, shade, n, neck=False):
        # Each row is [sheet height, centre, half-width, centre depth, half-depth].
        rings = []
        for y, axis, w, d, thick in rows:
            row = []
            for i in range(n):
                angle = 2 * pi * i / n
                dx, face = -cos(angle) * w, sin(angle)
                u = axis + dx * (1.0 - min(0.10, 3.0 / w) * abs(cos(angle)) ** 8)
                # Ease the last 38 px into a bevel below the frame using
                # the final opaque colour row, without sampling the sky.
                v = min(751.5, y)
                if neck:
                    # A uniform skin material keeps the zipper and scarf
                    # paint off the neck, especially in a side view.
                    u = v = -1
                elif label == "Sleeve" and r.name == "rin" and axis < cx:
                    # Avoid the dark ink contour folded onto the shoulder.
                    u = max(u, 1306 - 0.14 * (v - 684))
                elif label == "Standing collar":
                    # Source the flared shell from a clear strip of woven
                    # fabric, away from the zipper teeth and painted sky.
                    if r.name == "blaze":
                        u = 323 + 3.5 * face
                        v = 571 + (y - 563) * 0.43
                    else:
                        u = 1372 + 4 * face
                        v = 589 + (y - 563) * 0.42
                row.append((axis + dx, y, d + face * thick, u, v))
            rings.append(row)
        shell(label, rings, shade)
        if label == "Standing collar":
            # A horizontal woven edge follows the collar all the way
            # around, leaving the side panels uninterrupted.
            trim = []
            for i in range(n):
                for j in (1, 2):
                    x, y, z, _, _ = rings[j][i]
                    a = 2 * pi * i / n
                    trim.append(point(x - 1.1 * cos(a), y, z + 1.1 * sin(a)))
            # Keep the tape narrow, just beneath the top fold.
            for i in range(0, 2 * n, 2):
                trim[i + 1] = trim[i].lerp(trim[i + 1], 0.28)
            faces = [(i, i + 1, (i + 3) % (2 * n), (i + 2) % (2 * n)) for i in range(0, 2 * n, 2)]
            r.surface("Collar piping", trim, faces, suit)

    loft(
        "Neck",
        [
            (451, center_x, 32, 14, 34),
            (500, center_x, 35, 12, 33),
            (551, center_x, 36, 8, 34),
            (588, center_x, 34, 8, 34),
            (617, center_x, 41, 7, 38),
        ],
        "ivory",
        18,
        True,
    )

    # Layered shell and separate panels for rounded shoulder heads. Each sleeve
    # tapers in above its elbow, with a small crease near the bottom edge.
    start = shoulder
    chest = [
        (start - 18, cx, 57, 0, 42),
        (start, cx, 87, 0, 56),
        (start + 13, cx, 117, 0, 68),
        (start + 29, cx, 135, 0, 77),
        (680, cx, 130, 1, 84),
        (714, cx, 125, 0, 82),
        (749, cx, 121, -1, 78),
        (776, cx, 120, -2, 76),
        (788, cx, 114, -2, 71),
        (792, cx, 103, -2, 64),
    ]
    loft("Racing jacket", chest, suit, 24)
    for side in (-1, 1):
        prof = [
            (start + 13, 59, 11, 19),
            (start + 24, 42, 23, 33),
            (start + 42, 29, 29, 46),
            (684, 16, 32, 52),
            (712, 9, 34, 51),
            (733, 4, 36, 55),
            (750, 1, 37, 54),
            (778, 2, 36, 53),
            (789, 10, 30, 46),
            (792, 18, 24, 37),
        ]
        loft(
            "Sleeve",
            [(y, cx + side * (half - inset - w), w, -2, depth) for y, inset, w, depth in prof],
            suit,
            14,
        )

    # The two open team jackets have high, flared standing collars behind the wrap.
    if r.name in ("blaze", "rin"):
        outer = 113 if r.name == "blaze" else 116
        loft(
            "Standing collar",
            [
                (563, cx, outer - 22, -43, 45),
                (571, cx, outer, -43, 54),
                (586, cx, outer - 6, -33, 58),
                (624, cx, outer - 20, -14, 57),
                (642, cx, outer - 16, -10, 49),
            ],
            suit,
            20,
        )

    # The neckline dips toward the front. Offsetting two ridges in opposite
    # directions gives the cravat the look of crossed layers in profile.
    w, high, base = {
        "blaze": (84, 556, 647),
        "sprout": (86, 565, 658),
        "aya": (89, 559, 661),
        "rin": (89, 560, 670),
    }[r.name]
    rings = []
    for t, width, thick, slope in [
        (0, 0.42, 37, 0),
        (0.07, 0.94, 81, -8),
        (0.17, 1, 94, -12),
        (0.34, 1.02, 97, -9),
        (0.46, 0.96, 89, -6),
        (0.59, 1.04, 102, 7),
        (0.77, 1.05, 105, 8),
        (0.91, 0.92, 98, 4),
        (1, 0.76, 77, 0),
    ]:
        ring = []
        for i in range(24):
            a = 2 * pi * i / 24
            side, front = -cos(a), sin(a)
            x = center_x + side * w * width
            sag = max(front, 0.0) ** 2
            top = high + (601 - high) * sag
            bottom = base - (1 - sag) * 29
            y = top + t * (bottom - top) + slope * side * max(front, 0.0)
            if t == 0:
                # Tuck the lining into the neck, preserving the V visible below the chin.
                y = high + 4 + (590 - high) * sag
            # On high-neck jackets the rear silk sits inside the stand.
            if front < 0 and r.name in ("blaze", "rin"):
                front *= 0.54
            depth = 2 + front * thick
            u = x - side**9 * 4
            # Upper corners of the pink and yellow scarves are adjacent to
            # hair and sky. Sample the fold just inside the painted edge.
            v = max(y, high + 7)
            if r.name in ("aya", "sprout"):
                extent = 55 + min(30, (v - high) * 0.60)
                u = center_x + max(-extent, min(extent, u - center_x))
            ring.append((x, y, depth, u, v))
        # The whole loop carries the front folds, including the reverse
        # side where the fabric rises over the nape.
        for i in range(13, 24):
            ring[i] = (*ring[i][:3], *ring[24 - i][3:])
        rings.append(ring)
    shell("Crossed scarf", rings, scarf)

    def ribbon(label, cuts, shade, thickness, n=10):
        """A waved strip with a rounded return. Cuts run from root to tip."""
        x0, y0, x1, y1, _ = cuts[0]
        xe, ye, xf, yf, _ = cuts[-1]
        flip = (x1 - x0) * (ye + yf - y0 - y1) < (y1 - y0) * (xe + xf - x0 - x1)
        rings = []
        for x0, y0, x1, y1, depth in cuts:
            if flip:
                x0, x1, y0, y1 = x1, x0, y1, y0
            ring = []
            for i in range(n):
                a = 2 * pi * i / n
                t = (1 - cos(a)) * 0.5
                x, y = x0 + t * (x1 - x0), y0 + t * (y1 - y0)
                k = 0.06 + 0.88 * t
                u, v = x0 + k * (x1 - x0), y0 + k * (y1 - y0)
                ring.append((x, y, depth + sin(a) * thickness, u, min(751.5, v)))
            rings.append(ring)
        shell(label, rings, shade)

    if r.name == "blaze":
        ribbon(
            "Trailing scarf",
            [
                (207, 615, 195, 640, 95),
                (153, 620, 151, 650, 100),
                (105, 615, 115, 671, 89),
                (81, 618, 93, 665, 70),
                (55, 646, 64, 663, 53),
                (39, 675, 42, 677, 32),
            ],
            scarf,
            10,
        )
        ribbon(
            "Hanging scarf",
            [
                (177, 626, 209, 637, 99),
                (137, 659, 188, 661, 101),
                (122, 692, 172, 688, 93),
                (124, 725, 144, 721, 91),
                (130, 749, 132, 748, 86),
            ],
            scarf,
            9,
        )
        loft(
            "Knotted silk",
            [
                (605, 216, 10, 100, 8),
                (611, 216, 18, 101, 16),
                (625, 214, 20, 103, 19),
                (642, 212, 16, 100, 14),
                (648, 211, 8, 98, 7),
            ],
            scarf,
            12,
        )
    elif r.name == "sprout":
        ribbon(
            "Folded scarf tip",
            [
                (686, 644, 718, 628, 87),
                (696, 671, 755, 639, 83),
                (709, 706, 785, 670, 75),
                (734, 702, 790, 686, 63),
                (787, 703, 795, 710, 51),
            ],
            scarf,
            10,
        )
    elif r.name == "rin":
        ribbon(
            "Wind-swept scarf",
            [
                (1502, 610, 1518, 660, 61),
                (1524, 606, 1537, 665, 78),
                (1560, 591, 1582, 643, 83),
                (1591, 581, 1634, 655, 58),
                (1622, 590, 1653, 670, 32),
                (1653, 671, 1660, 680, 18),
            ],
            scarf,
            11,
        )
        ribbon(
            "Lifted fold",
            [
                (1555, 597, 1566, 632, 43),
                (1594, 583, 1604, 615, 27),
                (1634, 580, 1634, 608, 3),
                (1669, 593, 1669, 602, -16),
            ],
            scarf,
            7,
        )

    # Thin raised seams follow the widening chest and join at the zipper pull.
    lapels = {
        "blaze": ((200, 254, 255), (327, 268, 263)),
        "sprout": ((565, 620, 638), (709, 661, 645)),
        "aya": ((1012, 1067, 1083), (1165, 1115, 1088)),
        "rin": ((1396, 1456, 1473), (1584, 1509, 1480)),
    }[r.name]
    for top, mid, low in lapels:
        cuts = []
        for y, axis, width, d, thick in chest[3:-1]:
            t = max(0, min(1, (y - 640) / 100))
            x = (1 - t) ** 2 * top + 2 * (1 - t) * t * mid + t * t * low
            z = d + thick * sqrt(max(0, 1 - ((x - axis) / width) ** 2))
            cuts.append((x - 3, y, x + 3, y, z))
        ribbon("Piped zipper", cuts, suit, 2.5, 6)
