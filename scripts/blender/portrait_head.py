"""CityCart sculpted portrait heads, measured in the coordinate system of racers.png.

The texture is shared by all four racers. Each head has a continuous skull,
orbital depressions, corneal and lid volume, a shaped philtrum and mouth,
a separate scalp and a series of swept locks with independent cross sections.
Source coordinates use the top-left of the concept sheet as the origin.
"""

from math import cos, sin, pi, sqrt, tau
from mathutils import Vector
from racer_face import IRIS_X, IRIS_Y, SCALE, Sculpt, face_form, interpolate as lerp, section

# X pivot, Y pivot, eyes, tip of nose, upper lip, lower lip, chin
PROFILES = {
    "blaze": (237, 408, ((173, 450), (294, 448)), 480, 503, 546, 570),
    "sprout": (640, 414, ((579, 464), (695, 461)), 493, 516, 550, 575),
    "aya": (1084, 411, ((1021, 465), (1139, 457)), 493, 523, 529, 571),
    "rin": (1476, 411, ((1411, 457), (1531, 454)), 491, 520, 525, 570),
}


class Portrait:
    def __init__(self, r):
        self.r = r
        self.cx, self.cy, self.eyes, self.nose, self.lip, self.lower, self.chin = PROFILES[r.name]
        self.size = SCALE
        self.skin = {"blaze": "apricot", "sprout": "skin", "aya": "ivory", "rin": "tan"}[r.name]
        self.y0 = {"blaze": 196, "sprout": 237, "aya": 212, "rin": 193}[r.name]
        self.radius = {"blaze": 172, "sprout": 157, "aya": 160, "rin": 176}[r.name]

    def vertex(self, x, y, depth):
        return self.r.h + Vector(((x - self.cx) * self.size, -depth * self.size, (self.cy - y) * self.size))

    def grid(self, name, rows, shade, *, reverse=False, loop=False):
        verts, faces, uvs = [], [], []
        n = len(rows[0])
        for j, row in enumerate(rows):
            for i, (x, y, d, u, v) in enumerate(row):
                verts.append(self.vertex(x, y, d))
                uvs.append((u, v))
                if j and (loop or i + 1 < n):
                    k = (j - 1) * n + i
                    l = (j - 1) * n + (i + 1) % n
                    q = (k, k + n, l + n, l)
                    faces.append(q[::-1] if reverse else q)
        self.r.surface(name, verts, faces, shade, uvs)

    def skull(self):
        # Every character uses the same 3D face, including the lip and ear
        # loops. Only the registration between UV landmarks varies.
        front, back, ears = face_form("rival" if self.r.small else "close" if self.r.close else "race")
        eye_y = (self.eyes[0][1] + self.eyes[1][1]) * 0.5
        warp = [
            (-145, self.cy - 145),
            (-8, self.cy - 8),
            (IRIS_Y, eye_y),
            (77, self.nose),
            (112, self.lip + (self.lower - self.lip) * (0.34 if self.lower - self.lip > 12 else 0.5)),
            (160, self.chin),
        ]

        def row(coords):
            out = []
            for dx, t, d in coords:
                u = v = -1
                if not self.r.small:
                    # Compress only the final contour texels at the temples.
                    # The iris, lashes and mouth sample the exact drawing.
                    v = lerp(warp, t)[0]
                    limit = lerp(
                        [
                            (-145, 123),
                            (15, 115),
                            (46, 109),
                            (67, 106),
                            (80, 99),
                            (95, 86),
                            (110, 74),
                            (123, 65),
                            (136, 51),
                            (147, 31),
                            (156, 11),
                            (160, 1),
                        ],
                        t,
                    )[0]
                    span = max(0, abs(dx) - limit)
                    # The last few pixels below the outer eye are skin.
                    # Ease to a neutral shade here without folding the iris.
                    u = self.cx + (abs(dx) - 0.95 * span) * (1 if dx >= 0 else -1)
                    # Small lateral offsets in the painting should not
                    # displace the painted pupils from their sculpted cups.
                    eye = self.eyes[int(dx > 0)]
                    weight = max(
                        0, min(1, (abs(dx) - 13) / 16, (104 - abs(dx)) / 14, (t + 5) / 22, (80 - t) / 13)
                    )
                    u += weight * (eye[0] - self.cx - (IRIS_X if dx > 0 else -IRIS_X))
                    v += weight * (eye[1] - eye_y)
                    if t >= 68:
                        v += min(1, span / 12) * max(0, 76 - t)
                    v = min(self.chin - 4, v)
                out.append((self.cx + dx, self.cy + t, d, u, v))
            return out

        patch = Sculpt()
        patch.skin(front, back, detailed=self.r.close)
        points = row(patch.points)
        self.r.surface(
            "Face form",
            [self.vertex(x, y, z) for x, y, z, _, _ in points],
            patch.faces,
            self.skin,
            [(u, v) for _, _, _, u, v in points],
        )
        if self.r.small:
            # Rival faces are uniformly vertex coloured on both sides.
            return
        self.paint_cheeks(self.r.parts[-1].data, patch)
        for side in range(2):
            self.ear(side, ears)

    def paint_cheeks(self, mesh, patch):
        # Separate the temples from the front drawing. The front sheet
        # has locks over the cheeks, ending directly beside the lashes.
        uv = mesh.uv_layers.active.data
        for polygon in mesh.polygons[: patch.front_count]:
            x, _, z = polygon.center - self.r.h
            y = -z / self.size
            edge = lerp(
                [
                    (-42, 143) if self.r.close else (16, 143),
                    (0, 116) if self.r.close else (37, 107),
                    (53, 104),
                    (64, 96),
                    (74, 85),
                    (81, 77),
                    (110, 70),
                    (130, 62),
                    (145, 45),
                ],
                y,
            )[0]
            if abs(x) / self.size < edge:
                continue
            for i in polygon.loop_indices:
                dx, t, _ = patch.points[mesh.loops[i].vertex_index]
                # Sample the skin between the lower lash and the jaw.
                # Follow the original UV at the front edge of the blush.
                fade = min(1, max(0, (abs(dx) - 70) / 46))
                v = (
                    lerp(
                        [
                            (38, self.nose + 15),
                            (75, self.nose + 9),
                            (90, self.nose + 13),
                            (112, self.lip + 10),
                            (156, self.chin - 6),
                        ],
                        t,
                    )[0]
                    + fade * 7
                )
                width = lerp([(0, 61), (92, 62), (122, 49), (151, 16), (161, 1)], t)[0]
                u = self.cx + min(abs(dx), width - 14 * fade) * (1 if dx >= 0 else -1)
                weight = min(1, max((87 - t) / 9, (abs(dx) - 73) / 13, 0))
                a, b = uv[i].uv
                uv[i].uv = (a + (u / 1672 - a) * weight, b + (1 - v / 941 - b) * weight)
        self.wrap_nape(mesh, patch)

    def ear(self, side, ears):
        sign = side * 2 - 1
        # Reuse one clean ear swatch. The other three painted ears
        # have locks across their upper edge.
        if self.r.close:
            ear = Sculpt()
            ear.ear(ears[side])
            self.r.surface(
                "Ear",
                [self.vertex(self.cx + x, self.cy + y, d + 25) for x, y, d in ear.points],
                ear.faces,
                self.skin,
                [(363 + (x * sign - 126) * 0.53, 484 + (y - 71) * 0.54) for x, y, d in ear.points],
            )
            return
        self.r.egg(
            self.skin,
            self.vertex(self.cx + 123 * sign, self.cy + 71, 18),
            (0.048, 0.032, 0.062),
            5,
            3,
        )

    def wrap_nape(self, mesh, patch):
        """Continue the cheek island across the welded jaw and nape."""
        uv = mesh.uv_layers.active.data
        start = mesh.polygons[patch.front_count].loop_start
        # Reuse each boundary UV exactly, so normals, texture and paint
        # lighting agree even where the profile rolls under the chin.
        front = {loop.vertex_index: uv[loop.index].uv[:] for loop in mesh.loops[:start]}
        for loop in mesh.loops[start:]:
            i = loop.vertex_index
            if i in front:
                uv[loop.index].uv = front[i]
                continue
            x, y, _ = patch.points[i]
            # Bend each half of the return around the mouth in the atlas,
            # meeting in a small strip of unmarked skin below the lower lip.
            q = min(1, abs(x) / section(y)[0])
            width = lerp([(40, 46), (90, 45), (118, 40), (145, 17), (161, 0)], y)[0]
            v = lerp(
                [
                    (40, self.nose + 18),
                    (85, self.nose + 20),
                    (112, self.lip + 16),
                    (150, self.chin - 9),
                    (161, self.chin - 4),
                ],
                y,
            )[0]
            v += max(0, self.chin - 13 - v) * min(1, (1 - q) / 0.61)
            u = self.cx + (1 if x > 0 else -1) * width * min(1, q / 0.58)
            uv[loop.index].uv = (u / 1672, 1 - v / 941)

        # The last few rows of the reference contain a dark painted outline.
        # Stop short of it across the whole underside, including the chin fan.
        # The renderer should cast the shadow here as the head turns.
        jaw = {}
        for loop in mesh.loops:
            i = loop.vertex_index
            if patch.points[i][1] < 91:
                continue
            if i not in jaw:
                u, v = uv[loop.index].uv
                x = abs(u * 1672 - self.cx)
                margin = lerp([(0, 13), (14, 14), (30, 19), (54, 29), (80, 48)], x)[0]
                jaw[i] = (u, max(v, 1 - (self.chin - margin) / 941))
            uv[loop.index].uv = jaw[i]

    def swatch(self, u, v):
        # Clean colour ribbons on the crown for surfaces facing away from
        # the original view. This avoids smearing a cheek or ear around it.
        # Follow an actual curved painted tress from root to tip.
        curves = {
            "blaze": [(0, 248, 281, 242), (0.32, 203, 255, 277), (0.70, 167, 217, 333), (1, 181, 221, 378)],
            "sprout": [(0, 609, 641, 279), (0.35, 569, 629, 306), (0.66, 542, 603, 336), (1, 530, 588, 365)],
            "aya": [(0, 1042, 1093, 262), (0.35, 1011, 1070, 293), (0.66, 995, 1049, 326), (1, 975, 1036, 361)],
            "rin": [
                (0, 1477, 1501, 263),
                (0.35, 1455, 1501, 288),
                (0.65, 1430, 1480, 316),
                (1, 1424, 1463, 346),
            ],
        }
        x, x1, y = lerp(curves[self.r.name], v)
        return x + (x1 - x) * u, y

    def scalp(self):
        # Only the frontal arc samples the bangs and headband.
        n, mid = 44, 7
        rows = []
        top = self.y0
        for j in range(13):
            row = []
            for i in range(-mid, mid + 1):
                a = tau * (i % n) / n
                front = max(0, min(1, (cos(a) - 0.31) / 0.39))
                edge = 501 - 149 * front + 10 * cos(8 * a)
                angle = 0.012 + (1.57 + (edge - 385) / 204) * j / 12
                y = top + (sin(angle - pi / 2) + 1) * (376 - top)
                w = self.radius * sin(angle) * (1 - 0.20 * max(0, (y - 351) / 121)) * (1 - 0.07 * sin(a) ** 2)
                dx = w * sin(a)
                depth = 157 * cos(a) * sin(angle) - 7
                # Separate rear locks take over the colour past the crown.
                u = self.cx + dx * 0.967
                v = max(top + 23, y)
                if self.r.name == "aya":
                    u = max(930, min(1227, u))
                if self.r.name == "sprout":
                    u = max(519, min(765, u))
                if self.r.name == "rin":
                    u = max(1335, min(1612, u))
                row.append((self.cx + dx, y, depth, u, v))
            rows.append(row)
        self.grid("Fringe roots", rows, self.r.hair)
        self.hair_locks()

    def hair_locks(self):
        # Sweep the same sections from the crown to the ends. Adjacent
        # locks meet along the whole dome, then separate below the ears.
        count = 12
        short = self.r.name in ("blaze", "rin")
        start = 0.78 if short else 0.62
        step = (tau - 2 * start) / count
        levels = (0, 0.085, 0.17, 0.255, 0.34, 0.43, 0.52, 0.61, 0.70, 0.775, 0.845, 0.905, 0.965, 1)
        for j in range(count):
            mid = start + (j + 0.5) * step
            side = abs(sin(mid))
            wave = sin(j * 2.4 + 0.8)
            taper = 1 if j in (0, count - 1) else 0.5 if j in (1, count - 2) else 0
            rows = []
            for t in levels:
                row = []
                split = max(0, (t - 0.775) / 0.225)
                angle = 0.005 + 2.51 * t
                for k in range(7):
                    s = k / 6
                    # The outer surface is round across the lock and
                    # rolls back underneath at each end of the arc.
                    dome = sin(s * pi)
                    a = mid + (s - 0.5) * step * (1.014 - 0.99 * split**1.55)
                    a += sin(a) * (-0.035 + 0.83 * t * t) + 0.12 * sin(t * pi) * sin(2 * a - 0.6)
                    a += 0.075 * wave * split + 0.065 * sin(0.8 + 5 * t)
                    y = 376 - (376 - self.y0) * max(cos(angle), 0)
                    y += max(0, -cos(angle)) * (191 - 29 * side**4)
                    y += split * (10 * wave - 31 * taper + 9)
                    radial = sin(angle) if angle <= pi / 2 else 1 - 0.33 * ((angle - pi / 2) / 0.95) ** 1.65
                    radius = self.radius * (1 - 0.065 * sin(a) ** 2) * radial
                    temple = max(0, min(1, (cos(a) + 0.58) / 0.46))
                    roll = 16 * dome - 5 + 6 * wave * dome
                    if short:
                        roll = roll * (1 - 0.9 * temple) - 23 * temple
                    else:
                        roll += 13 * temple
                    radius += sin(t * pi) * roll
                    radius += split * (4 + 6 * wave) - 2 * taper * split
                    depth = -9 + cos(a) * radius
                    x = self.cx + sin(a) * radius
                    # Follow the grain of a single painted tress. Stagger
                    # highlight heights without repeating a row of roots.
                    v = t + (0.043 * wave - 0.055 * cos(mid)) * sin(pi * t)
                    u = 0.10 + 0.8 * (s if j % 2 == 0 else 1 - s)
                    tx, ty = self.swatch(u, v)
                    row.append((x, y, depth, tx, ty))
                rows.append(row)
            self.grid("Nape", rows, self.r.hair)
            underside = []
            for row in rows[-6:]:
                a, b, c = row[0], row[3], row[-1]
                x, y, z, u, v = b
                inset = min(1, ((a[0] - c[0]) ** 2 + (a[2] - c[2]) ** 2) ** 0.5 / 34)
                underside.append(
                    [a, (x - (x - self.cx) * 0.23 * inset, y - 8 * inset, z * (1 - 0.23 * inset), u, v), c]
                )
            self.grid("Lock underside", underside, self.r.hair, reverse=True)
        # The underlayer only shows between tapered ends.
        under = []
        for y, width, deep in [
            (291, 83, 92),
            (357, 130, 139),
            (419, 135, 146),
            (463, 124, 142),
            (484, 114, 129),
            (508, 103, 106),
            (527, 87, 78),
            (540, 58, 45),
        ]:
            row = []
            for i in range(17):
                a = 1.34 + (tau - 2 * 1.34) * i / 16
                drop = max(0, (y - 445) / 84)
                h = y - drop * (37 * sin(a) ** 4 + 6 * cos(7 * a))
                tx, ty = self.swatch(0.48 + 0.28 * cos(i * 2.3), min(1, 0.62 + (y - 290) / 610))
                row.append((self.cx + width * sin(a), h, cos(a) * deep - 9, tx, ty))
            under.append(row)
        self.grid("Lock underside", under, self.r.hair)

    def hair_depth(self, x, y):
        middle = (self.y0 + 535) * 0.5
        a = (x - self.cx) / self.radius
        b = (y - middle) / (middle - self.y0)
        return 152 * sqrt(max(0.025, 1 - 0.88 * a * a - 0.86 * b * b))

    def lock(self, keys, depth=0, bulge=12, shade=None, turn=False):
        """Solid sectioned lock. Keys are (height, left, right[, centre depth]).
        Turn swaps the axes for bangs sweeping horizontally over the brow.
        """
        rows = []
        keys = sorted(keys)
        wing = turn and shade is None and self.r.name in ("blaze", "rin") and len(keys[0]) == 3
        tip = max((keys[0], keys[-1]), key=lambda row: abs(row[0] - self.cx))
        extent = abs(tip[0] - self.cx) if wing else 0
        lateral = extent > self.radius * (0.83 if self.r.name == "blaze" else 0.96)
        for j, key in enumerate(keys):
            h, left, right = key[:3]
            if j:
                a = keys[j - 1]
                if h - a[0] > 21:
                    rows.append(tuple(0.5 * (x + y) for x, y in zip(a, key)))
            rows.append(key)
        front, back = [], []
        for j, key in enumerate(rows):
            h, left, right = key[:3]
            face, reverse = [], []
            half_width = max(0.32, (right - left) * 0.5)
            for k in range(7):
                radius = half_width
                a = (k / 6 - 0.5) * pi
                width = sin(a)
                u = (left + right) * 0.5 + width * radius
                x, y = (h, u) if turn else (u, h)
                center = key[3] if len(key) > 3 else self.hair_depth(x, y)
                if lateral:
                    # Bend the ends around the temple. The flat projection
                    # used at the front would stack every tip in one plane.
                    reach = max(0, (abs(x - self.cx) - self.radius * 0.60) / (extent - self.radius * 0.60))
                    target = -min(104, (extent - self.radius * 0.82) * 1.37) + 22 * sin(tip[1] * 0.043)
                    if reach > 0:
                        sweep = 0.73 * reach * reach * (3 - 2 * reach) + 0.27 * reach
                        center = center * (1 - sweep) + (0.58 * target + 6) * sweep - 17 * reach**5
                        # Give each feather a rising end instead of a flat
                        # triangle in profile.
                        radius *= 1 - 0.39 * reach**4
                        y = (left + right) * 0.5 + width * radius + 5 * sin(pi * reach) - 4 * reach**3
                    # Keep a rounded root around the temple before the swept tip.
                    x += (1 if x > self.cx else -1) * (6 * sin(pi * reach) + 10 * reach**4)
                volume = min(bulge, radius * 0.9) * max(0, cos(a))
                cu = (left + right) * 0.5 + width * max(0.15, radius - 2.6)
                tx, ty = (h, cu) if turn else (cu, h)
                if self.r.name == "aya" and tx < 943 and y > 412 and center < 0:
                    tx = lerp(
                        [
                            (410, 869),
                            (470, 881),
                            (516, 865),
                            (558, 899),
                            (598, 918),
                            (637, 889),
                            (674, 878),
                            (693, 895),
                        ],
                        ty,
                    )[0] + width * (17 if ty < 630 else 8)
                if wing and self.r.name == "rin" and extent > 165:
                    tx, ty = self.swatch(0.5 + 0.38 * width, 0.19 + 0.76 * min(1, abs(h - self.cx) / extent))
                if wing and self.r.name == "blaze" and extent > 140:
                    # Sample within one feather on the concept sheet, even
                    # where the projected tip crosses the sky in front view.
                    along = max(0, min(1, (abs(h - self.cx) - 85) / (extent - 85)))
                    if h > self.cx:
                        tx, lower, upper = lerp(
                            [
                                (0, 149, 236, 279),
                                (0.38, 111, 261, 296),
                                (0.73, 80, 276, 299),
                                (1, 58, 283, 294),
                            ],
                            along,
                        )
                        ty = lower + (upper - lower) * (0.5 + width * 0.42)
                    elif along > 0.8:
                        tx += 9 * (along - 0.8) / 0.2
                        ty += 5 * along
                if self.r.name == "blaze" and turn and len(key) > 3 and h < 191:
                    tx = 212
                    ty = 151 + width * 2.2
                # On the head with separate eyes, the painted eyebrow and
                # lash shouldn't be projected onto the tip of the fringe.
                if not turn and len(key) == 3 and keys[-1][0] >= 425:
                    offset = sum(keys[-1][1:3]) * 0.5 - self.cx
                    if keys[0][0] < 285 and -100 < offset < 26 and self.r.name != "blaze":
                        # Keep the root and its glints, remap only the tip.
                        t = max(0, (h - 305) / (keys[-1][0] - 305))
                        y -= (38 if offset < -48 else 16) * t ** 1.6
                        ty -= t * (keys[-1][0] - 374)
                        tx += t * ({"aya": 1031, "sprout": 587, "rin": 1462}[self.r.name]
                                   + width * 10 - tx)
                    elif self.r.name in ("sprout", "rin") and abs(offset) > 91:
                        # Side locks cross the outline of the ear in the painting.
                        tx, ty = self.swatch(0.5 + width * 0.37, 0.1 + 0.89*j/(len(rows)-1))
                face.append((x, y, center + depth + volume, tx, ty))
                reverse.append((x, y, center + depth - volume * 1.7, tx, ty))
            front.append(face)
            back.append(reverse)
        self.grid("Swept hair", front, shade or self.r.hair, reverse=turn)
        # Two rows on the underside complete the return to the scalp.
        self.grid("Lock underside", [row[::3] for row in back], shade or self.r.hair, reverse=not turn)

    def blaze(self):
        # A deep blue fabric band behind the bangs.
        self.lock(
            [
                (116, 378, 397),
                (143, 325, 386),
                (177, 299, 367),
                (221, 289, 359),
                (253, 290, 357),
                (301, 305, 361),
                (335, 332, 372),
                (372, 393, 408),
            ],
            4,
            6,
            "cobalt",
            True,
        )
        # Continue the fabric under the swept temple locks.
        for side in (-1, 1):
            wrap = []
            for h in (0, 0.12, 0.87, 1):
                row = []
                for i in range(10):
                    t = i / 9
                    a = 0.52 + t * 1.49
                    r = 144 + 4 * sin(pi * h) - 24 * t**2.4 - 20 * t**6
                    y = 309 + 46 * h + 43 * t
                    row.append((self.cx + side * r * sin(a), y, 149 * cos(a), 232 + 14 * t, 315 + 31 * h))
                wrap.append(row)
            self.grid("Band return", wrap, "cobalt", reverse=side < 0)
        # Orange feathered layers sweep outwards from the part.
        self.lock(
            [
                (92, 193, 198),
                (110, 205, 236),
                (147, 200, 253),
                (205, 182, 223),
                (259, 205, 227),
                (277, 232, 234),
            ],
            0,
            12,
            turn=True,
        )
        self.lock(
            [
                (34, 252, 256),
                (58, 260, 295),
                (92, 252, 307),
                (142, 227, 283),
                (200, 203, 235),
                (243, 211, 232),
                (273, 232, 242),
            ],
            3,
            14,
            turn=True,
        )
        self.lock(
            [(12, 338, 340), (41, 341, 362), (84, 301, 363), (111, 284, 355), (147, 239, 301)], 2, 11, turn=True
        )
        self.lock(
            [(10, 405, 408), (34, 403, 422), (65, 366, 430), (91, 337, 413), (106, 355, 392)], 2, 12, turn=True
        )
        self.lock([(40, 466, 468), (63, 445, 466), (85, 412, 459), (105, 399, 440)], 1, 10, turn=True)
        self.lock(
            [
                (275, 237, 256),
                (305, 215, 258),
                (345, 218, 279),
                (380, 238, 296),
                (404, 275, 310),
                (420, 278, 283),
            ],
            2,
            14,
            turn=True,
        )
        self.lock([(294, 249, 259), (351, 262, 313), (404, 321, 373), (442, 350, 352)], 3, 14, turn=True)
        self.lock([(342, 309, 343), (382, 352, 402), (407, 403, 429), (429, 425, 427)], -4, 12, turn=True)
        self.lock([(350, 357, 393), (391, 422, 447), (413, 444, 445)], 0, 10, turn=True)
        # Tapered cheek-side locks return behind each ear.
        self.lock(
            [(285, 123, 147), (325, 86, 127), (371, 79, 124), (418, 82, 129), (458, 108, 136), (481, 131, 135)],
            4,
            16,
        )
        self.lock(
            [
                (275, 350, 357),
                (312, 353, 391),
                (352, 350, 400),
                (412, 341, 377),
                (446, 344, 369),
                (478, 332, 333),
            ],
            6,
            13,
        )
        self.lock(
            [
                (235, 254, 276),
                (252, 214, 282),
                (285, 190, 264),
                (314, 180, 240),
                (366, 187, 219),
                (422, 214, 232),
                (446, 248, 253),
            ],
            15,
            17,
        )
        self.lock([(250, 277, 286), (259, 280, 320), (309, 307, 338), (350, 323, 334), (378, 328, 329)], 15, 11)
        self.lock(
            [
                (238, 273, 281),
                (243, 292, 337),
                (267, 335, 376),
                (300, 360, 384),
                (320, 337, 356),
                (344, 376, 378),
            ],
            9,
            13,
        )
        self.lock(
            [
                (95, 300, 302),
                (122, 302, 313),
                (166, 245, 294),
                (203, 223, 266),
                (238, 218, 244),
                (267, 227, 242),
            ],
            18,
            9,
            turn=True,
        )
        self.lock(
            [
                (170, 155, 156, -19),
                (187, 146, 150, -4),
                (202, 141, 151, 12),
                (241, 142, 161, 49),
                (266, 151, 195, 57),
                (280, 160, 239, 62),
                (291, 173, 213, 68),
                (299, 187, 201, 65),
            ],
            0,
            11,
            turn=True,
        )

    def sprout(self):
        # Rounded braided coils, behind the scalp.
        self.lock(
            [
                (207, 499, 525, -37),
                (217, 468, 548, -37),
                (239, 447, 562, -35),
                (275, 437, 552, -35),
                (308, 445, 521, -36),
                (334, 462, 505, -41),
                (342, 476, 497, -44),
            ],
            0,
            62,
        )
        self.lock(
            [
                (203, 738, 750, -38),
                (213, 712, 781, -38),
                (238, 697, 806, -38),
                (267, 713, 821, -34),
                (299, 747, 823, -34),
                (321, 758, 814, -34),
                (342, 776, 799, -34),
            ],
            0,
            66,
        )
        self.r.stroke(
            "lime",
            [self.vertex(639, 265, -3), self.vertex(632, 225, 8), self.vertex(625, 211, 8)],
            [0.005, 0.005, 0.004],
            5,
        )
        self.lock(
            [(579, 209, 213, 8), (597, 200, 224, 8), (615, 202, 226, 8), (628, 214, 221, 8)], 0, 7, turn=True
        )
        self.lock([(630, 208, 218, 7), (642, 188, 211, 7), (662, 181, 192, 8)], 0, 6, turn=True)
        self.lock(
            [
                (252, 603, 638),
                (276, 553, 629),
                (306, 528, 621),
                (349, 499, 592),
                (389, 475, 557),
                (425, 465, 495),
                (460, 451, 473),
                (493, 455, 469),
                (527, 470, 473),
            ],
            4,
            13,
        )
        self.lock(
            [
                (267, 630, 640),
                (291, 579, 650),
                (339, 566, 634),
                (393, 582, 622),
                (437, 581, 603),
                (450, 562, 566),
            ],
            14,
            16,
        )
        self.lock(
            [
                (260, 640, 651),
                (274, 636, 672),
                (320, 646, 682),
                (375, 635, 678),
                (421, 628, 659),
                (456, 610, 613),
            ],
            19,
            14,
        )
        self.lock(
            [
                (267, 644, 656),
                (283, 577, 639),
                (325, 544, 609),
                (361, 505, 583),
                (376, 493, 555),
                (386, 519, 537),
            ],
            22,
            12,
        )
        self.lock(
            [
                (250, 643, 664),
                (270, 659, 717),
                (320, 685, 766),
                (362, 718, 796),
                (415, 743, 795),
                (464, 748, 777),
                (511, 730, 751),
                (527, 704, 711),
            ],
            9,
            15,
        )
        self.lock([(351, 518, 533), (390, 491, 520), (446, 483, 510), (494, 496, 539), (529, 536, 540)], 17, 11)
        self.lock(
            [
                (401, 516, 527),
                (449, 496, 517),
                (497, 501, 532),
                (530, 492, 515),
                (565, 485, 502),
                (588, 496, 507),
                (605, 520, 526),
            ],
            9,
            7,
        )
        self.lock([(441, 747, 762), (490, 740, 764), (530, 737, 754), (571, 749, 760), (605, 732, 742)], 9, 8)
        self.r.egg("gold", self.vertex(735, 339, 134), (0.029, 0.052, 0.028), 7, 4)
        self.lock(
            [
                (314, 733, 734),
                (329, 727, 746),
                (337, 713, 756),
                (347, 725, 752),
                (362, 721, 754),
                (366, 726, 732),
            ],
            31,
            7,
            "gold",
        )

    def aya(self):
        # Ponytail curls back past the neck. Two ribbons sit on its root.
        # Seat the knot across the crown and both lobes of the tied ribbon.
        self.r.egg("violet", self.vertex(960, 245, 66), (0.042, 0.054, 0.039), 7, 4)
        self.r.egg("lilac", self.vertex(956, 249, 25), (0.103, 0.138, 0.067), 9, 5, 0.42)
        self.lock(
            [
                (214, 916, 936, -35),
                (228, 889, 953, -42),
                (273, 854, 925, -42),
                (330, 837, 918, -48),
                (420, 868, 940, -52),
                (464, 855, 924, -52),
                (492, 845, 932, -56),
                (551, 848, 953, -62),
                (601, 867, 944, -63),
                (650, 846, 920, -64),
                (683, 880, 889, -63),
            ],
            0,
            58,
        )
        self.lock(
            [
                (275, 898, 907, -10),
                (315, 858, 913, -12),
                (389, 842, 906, -12),
                (448, 854, 913, -20),
                (493, 903, 945, -22),
                (538, 919, 944, -25),
                (598, 886, 943, -27),
                (647, 868, 894, -29),
                (688, 880, 918, -32),
                (701, 899, 909, -34),
            ],
            0,
            23,
        )
        self.lock(
            [
                (233, 1004, 1069),
                (259, 963, 1076),
                (312, 933, 1037),
                (394, 903, 975),
                (445, 921, 963),
                (478, 947, 971),
                (513, 995, 999),
            ],
            3,
            20,
        )
        self.lock(
            [
                (245, 1085, 1096),
                (272, 1060, 1125),
                (322, 1087, 1130),
                (383, 1076, 1117),
                (432, 1073, 1099),
                (454, 1064, 1067),
            ],
            15,
            15,
        )
        self.lock(
            [
                (248, 1067, 1092),
                (269, 1013, 1097),
                (321, 988, 1089),
                (367, 1005, 1070),
                (413, 1025, 1055),
                (450, 1007, 1010),
            ],
            11,
            12,
        )
        self.lock(
            [(243, 1069, 1083), (259, 1026, 1094), (295, 1003, 1075), (345, 999, 1055), (382, 1016, 1021)],
            23,
            10,
        )
        self.lock(
            [
                (241, 1100, 1125),
                (266, 1104, 1190),
                (326, 1131, 1231),
                (378, 1162, 1241),
                (435, 1191, 1220),
                (476, 1171, 1205),
                (528, 1145, 1150),
            ],
            10,
            16,
        )
        self.lock(
            [(413, 1186, 1194), (457, 1187, 1214), (528, 1200, 1220), (571, 1191, 1207), (595, 1170, 1175)],
            11,
            9,
        )
        self.lock([(413, 965, 971), (468, 949, 966), (517, 959, 977), (575, 965, 987), (594, 1000, 1004)], 8, 8)
        self.lock(
            [
                (189, 987, 990, 61),
                (204, 970, 1015, 68),
                (218, 962, 1004, 70),
                (234, 952, 987, 73),
                (250, 938, 971, 82),
                (265, 906, 953, 78),
                (276, 895, 930, 68),
                (302, 906, 914, 57),
            ],
            0,
            12,
            "lilac",
        )
        self.lock(
            [
                (227, 906, 940, 35),
                (250, 894, 963, 49),
                (308, 899, 938, 56),
                (359, 881, 915, 69),
                (373, 892, 904, 72),
            ],
            0,
            16,
            "lilac",
        )
        for x, y in [(1160, 350), (1170, 374)]:
            self.lock(
                [(x, y - 3, y + 3), (x + 41, y - 24, y - 16), (x + 45, y - 21, y - 19)], 30, 4, "pearl", True
            )

    def rin(self):
        self.lock(
            [
                (1406, 190, 191, 62),
                (1432, 174, 178, 63),
                (1472, 169, 193, 65),
                (1501, 180, 235, 77),
                (1519, 202, 241, 76),
                (1527, 214, 226, 76),
            ],
            0,
            14,
            turn=True,
        )
        self.lock(
            [
                (1268, 257, 258),
                (1283, 264, 288),
                (1315, 258, 302),
                (1369, 211, 285),
                (1438, 191, 261),
                (1488, 209, 244),
                (1508, 238, 242),
            ],
            4,
            15,
            turn=True,
        )
        self.lock(
            [(1250, 398, 399), (1278, 378, 402), (1323, 271, 392), (1370, 250, 324), (1406, 260, 270)],
            2,
            17,
            turn=True,
        )
        self.lock([(1266, 463, 464), (1287, 442, 466), (1321, 377, 449), (1353, 329, 396)], 7, 11, turn=True)
        self.lock(
            [(1523, 226, 251), (1556, 211, 284), (1600, 250, 315), (1636, 281, 308), (1655, 276, 277)],
            1,
            13,
            turn=True,
        )
        self.lock([(1576, 251, 318), (1619, 293, 347), (1658, 350, 363), (1670, 352, 354)], 1, 13, turn=True)
        self.lock([(1595, 300, 360), (1625, 370, 395), (1669, 405, 406)], 6, 13, turn=True)
        self.lock(
            [
                (1512, 244, 251),
                (1560, 224, 315),
                (1592, 261, 372),
                (1607, 319, 419),
                (1624, 351, 426),
                (1651, 400, 402),
            ],
            4,
            16,
            turn=True,
        )
        self.lock(
            [
                (270, 1384, 1422),
                (306, 1330, 1387),
                (358, 1303, 1369),
                (431, 1305, 1350),
                (476, 1332, 1357),
                (501, 1371, 1379),
            ],
            7,
            17,
        )
        self.lock(
            [
                (249, 1515, 1534),
                (280, 1523, 1581),
                (333, 1557, 1608),
                (390, 1571, 1620),
                (456, 1570, 1600),
                (490, 1551, 1553),
            ],
            10,
            19,
        )
        self.lock(
            [
                (233, 1481, 1512),
                (281, 1438, 1535),
                (350, 1401, 1538),
                (402, 1436, 1515),
                (441, 1444, 1485),
                (465, 1443, 1446),
            ],
            12,
            21,
        )
        self.lock(
            [(240, 1493, 1513), (257, 1460, 1517), (313, 1436, 1502), (344, 1404, 1446), (358, 1390, 1393)],
            24,
            13,
        )
        self.lock(
            [
                (318, 1367, 1394),
                (343, 1346, 1372),
                (370, 1337, 1364),
                (410, 1331, 1359),
                (455, 1334, 1359),
                (492, 1366, 1368),
            ],
            14,
            9,
            "aqua",
        )
        self.lock(
            [
                (1283, 343, 346),
                (1304, 349, 357),
                (1329, 346, 357),
                (1353, 338, 352),
                (1387, 309, 338),
                (1403, 293, 315),
                (1430, 273, 288),
                (1449, 253, 267),
                (1467, 242, 246),
            ],
            24,
            5,
            "aqua",
            True,
        )

    def build(self):
        self.skull()
        self.scalp()
        getattr(self, self.r.name)()
