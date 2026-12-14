"""Anime faces for the racing and portrait meshes.

The scalp and facial details use the same curved surface. The orbital rims,
nose, mouth corners, cheeks and jaw work in profile without UV images.
"""

from math import cos, sin, tau, sqrt, exp, pi

import bpy
from mathutils import Vector

import cclib as L


class Face:
    # skin, iris shadow, midtone, lower iris, highlight, eyebrow, eye width,
    # eye height, eye inclination, smile width, mouth opening, chin taper
    STYLES = {
        "blaze": (
            "apricot",
            "midnight",
            "ocean",
            "blue",
            "ice",
            "umber",
            0.083,
            0.064,
            0.100,
            0.072,
            0.069,
            0.50,
        ),
        "sprout": (
            "skin",
            "pine",
            "emerald",
            "turquoise",
            "foam",
            "fern",
            0.081,
            0.068,
            -0.01,
            0.058,
            0.062,
            0.45,
        ),
        "aya": (
            "ivory",
            "aubergine",
            "iris",
            "orchid",
            "lilac",
            "berry",
            0.082,
            0.069,
            0.060,
            0.048,
            0.008,
            0.49,
        ),
        "rin": ("tan", "umber", "amber", "gold", "butter", "ink", 0.084, 0.058, 0.14, 0.057, 0.008, 0.49),
    }

    def __init__(self, racer):
        self.r = racer
        self.name, self.close, self.h = racer.name, racer.close, racer.h
        (
            self.skin,
            self.limbus,
            self.mid,
            self.iris,
            self.glint,
            self.brow,
            self.w,
            self.height,
            self.angle,
            self.grin,
            self.opening,
            self.taper,
        ) = self.STYLES[self.name]
        self.eye_x = 0.139
        self.eye_z = -0.040
        self.long_lashes = self.name in ("aya", "sprout")

    def rows(self, label, layers, shades):
        """Join rings in winding order, allowing a single point at either pole."""
        verts, faces, indices = [], [], []
        for i, layer in enumerate(layers):
            base = len(verts)
            verts.extend(layer)
            if not i:
                continue
            last = len(layers[i - 1])
            for j in range(max(last, len(layer))):
                a, b = base - last + j % last, base - last + (j + 1) % last
                c, d = base + (j + 1) % len(layer), base + j % len(layer)
                faces.append((a, c, d) if a == b else (a, b, d) if c == d else (a, b, c, d))
                indices.append(shades[i - 1] if isinstance(shades, list) else shades)
        me = bpy.data.meshes.new(label)
        me.from_pydata(verts, [], faces)
        keys = list(dict.fromkeys(indices))
        for key in keys:
            me.materials.append(self.r.mat(key))
        for face, key in zip(me.polygons, indices):
            face.material_index = keys.index(key)
        self.r.parts.append(L.finish(L.link(bpy.data.objects.new(label, me)), split=None))

    @staticmethod
    def bump(x, z, cx, cz, width, height):
        return exp(-(((x - cx) / width) ** 2) - ((z - cz) / height) ** 2)

    def width(self, z):
        t = z / 0.32
        cheek = 1 - 0.07 * t - self.taper * max(0, -t - 0.30) ** 1.35
        return 0.343 * cheek * sqrt(max(0, 1 - t * t))

    def sculpture(self, x, z):
        x = abs(x)
        b = self.bump
        # Signed displacement, positive toward the viewer. Fine features
        # remain continuous with the skull even with all colours removed.
        socket = -0.023 * b(x, z, self.eye_x, self.eye_z, 0.072, 0.089)
        brow = 0.013 * b(x, z, 0.136, 0.077, 0.083, 0.052)
        cheek = 0.034 * b(x, z, 0.193, -0.105, 0.088, 0.076)
        chin = 0.049 * b(x, z, 0, -0.234, 0.137, 0.077)
        bridge = 0.023 * b(x, z, 0, -0.064, 0.044, 0.081)
        nose = 0.020 * b(x, z, 0, -0.103, 0.028, 0.022)
        lip = 0.019 * b(x, z, 0, -0.143, 0.089, 0.049) - 0.012 * b(x, z, 0, -0.150, 0.056, 0.018)
        return socket + brow + cheek + chin + bridge + nose + lip

    def surface(self, x, z, lift=0):
        lateral = sqrt(max(0, 1 - (x / max(0.0001, self.width(z))) ** 2))
        base = 0.316 * sqrt(max(0, 1 - (z / 0.32) ** 2)) * (1 - 0.027 * z / 0.32)
        y = base * lateral + lateral * lateral * self.sculpture(x, z)
        return self.h + Vector((x, -y - lift, z))

    def skull(self):
        # Front-biased angular sampling puts rings at the bridge, nose tip
        # and both lips. Back-of-head geometry sits beneath the hair.
        n = 40 if self.close else 20
        heights = [
            -0.32,
            -0.312,
            -0.294,
            -0.271,
            -0.246,
            -0.220,
            -0.195,
            -0.173,
            -0.159,
            -0.146,
            -0.134,
            -0.119,
            -0.107,
            -0.096,
            -0.086,
            -0.075,
            -0.061,
            -0.043,
            -0.018,
            0.012,
            0.043,
            0.070,
            0.098,
            0.133,
            0.180,
            0.239,
            0.29,
            0.32,
        ]
        if not self.close:
            heights = [-0.32, -0.291, -0.23, -0.18, -0.145, -0.113, -0.086, -0.052, 0, 0.07, 0.15, 0.24, 0.32]
        rows = []
        for z in heights:
            if abs(z) == 0.32:
                rows.append([self.h + Vector((0, 0, z))])
                continue
            row = []
            for i in range(n):
                a = tau * i / n
                a -= (0.57 if self.close else 0.38) * sin(a)
                x = self.width(z) * sin(a)
                if cos(a) > 0:
                    point = self.surface(x, z)
                else:
                    depth = 0.316 * sqrt(max(0, 1 - (z / 0.32) ** 2)) * (1 - 0.027 * z / 0.32)
                    point = self.h + Vector((x, -depth * cos(a), z))
                row.append(point)
            rows.append(row)
        self.rows("Jaw and bridge", rows, self.skin)

    def oval(self, label, shade, point, w, h, depth, sides):
        rows = []
        for radius, dz in [(1, 0), (0.74, 0.7 * depth)] if self.close else [(1, 0)]:
            rows.append(
                [
                    point(radius * w * cos(tau * i / sides), radius * h * sin(tau * i / sides), dz)
                    for i in range(sides)
                ]
            )
        rows.append([point(0, 0, depth)])
        self.rows(label, rows, shade)

    def eye(self, sign):
        x, z = self.eye_x * sign, self.eye_z
        w, h = self.w, self.height
        base = self.surface(x, z)

        def dome(u, v, depth=0):
            radius = (u / w) ** 2 + (v / h) ** 2
            return base + Vector((u, sign * 0.371 * u - 0.045 + 0.025 * radius - depth, v))

        # A tapered eye opening surrounds a slightly raised, round cornea.
        # The pupil sits high, leaving a crescent of colour below the iris.
        rings = [
            (1.16, -0.012, self.skin),
            (1.048, 0.001, "lid"),
            (0.996, 0.005, "ink"),
            (0.931, 0.004, "pearl"),
            (0.835, 0.002, self.limbus),
            (0.784, 0.002, self.mid),
            (0.678, 0.001, self.iris),
            (0.539, 0.001, "pupil"),
            (0.312, 0, "pupil"),
        ]
        if not self.close:
            rings = [
                (1.06, -0.008, "ink"),
                (0.94, 0.004, "pearl"),
                (0.83, 0.003, self.mid),
                (0.62, 0.001, "pupil"),
            ]
        rows, shades = [], []
        n = 24 if self.close else 10
        for index, (rad, lift, shade) in enumerate(rings):
            row = []
            for j in range(n):
                a = j * tau / n
                u, v = w * rad * cos(a), h * rad * sin(a)
                if index < (4 if self.close else 2):
                    v = v * (1 - 0.345 * cos(a) ** 2) + self.angle * u * sign
                else:
                    u = u * 0.819 - 0.005 * sign
                    v = v * 1.036 + (0.009 if rad < 0.61 else -0.001)
                if index == 0:
                    p = self.surface(x + u, z + v, lift)
                else:
                    p = dome(u, v, lift)
                row.append(p)
            rows.append(row)
            shades.append(shade)
        rows.append([dome(-0.003 * sign, 0.009)])
        self.rows("Lid and iris", rows, shades)
        if self.close:
            # Shade the upper arc of the iris under the lashes. Keep the
            # entire gradient in the mesh's normal material buckets.
            me = self.r.parts[-1].data
            palette = list(dict.fromkeys(shades))
            for poly in me.polygons:
                if poly.index // n in (5, 6) and poly.center.z > self.h.z + z - 0.005:
                    poly.material_index = palette.index(self.limbus)
        if self.close:
            for top in (False, True):
                line = []
                for i in range(11):
                    t = i / 10
                    if top:
                        a = (0.005 + 0.965 * t) * pi
                        u = w * cos(a)
                        v = h * sin(a) * (1 - 0.345 * cos(a) ** 2) + self.angle * u * sign
                        line.append(dome(u, v, 0.006))
                    else:
                        a = (1.246 + 0.51 * t) * pi
                        line.append(dome(w * 0.47 * cos(a) - 0.006 * sign, h * 0.677 * sin(a) + 0.003, 0.003))
                radius = (0.010 if self.long_lashes else 0.008) if top else 0.0035
                self.r.stroke(
                    "ink" if top else self.glint,
                    line,
                    [0.0015 + radius * sin(pi * i / 10) for i in range(11)],
                    5,
                )
            if self.long_lashes:
                for j in range(2):
                    u = w * (0.93 - j * 0.12) * sign
                    v = self.angle * u * sign + h * (0.24 + j * 0.24)
                    self.r.stroke(
                        "ink",
                        [
                            dome(u, v, 0.005),
                            dome(u + 0.011 * sign, v + 0.005, 0.006),
                            dome(u + 0.022 * sign, v + 0.018, 0.004),
                        ],
                        [0.005, 0.006, 0.0005],
                        5,
                    )
        for u, v, rad in [(-0.019, 0.024, 0.0165), (0.020, -0.022, 0.008)]:
            if not self.close and v < 0:
                continue
            self.oval(
                "Reflection",
                "white",
                lambda dx, dz, d: dome(dx + u, dz + v, 0.001 + d),
                rad,
                rad,
                0.004,
                12 if self.close else 6,
            )
        brow = []
        n = 10 if self.close else 4
        for i in range(n):
            t = i / (n - 1)
            slope = 0.026 if not self.long_lashes else -0.007
            rise = 0.014 * sin(pi * t) + slope * (t - 0.5)
            brow.append(self.surface(sign * (0.081 + t * 0.098), 0.062 + rise, 0.003))
        self.r.stroke(
            self.brow,
            brow,
            [0.002 + (0.008 if self.long_lashes else 0.011) * sin(pi * (i + 0.45) / n) for i in range(n)],
            5 if self.close else 3,
        )

    def cheek(self, sign):
        x = 0.203 * sign
        # Short diagonal cheek accents sit on the cheekbone, separate
        # from the inside edge of the ear.
        if not self.close:
            self.r.egg(self.skin, self.h + Vector((sign * 0.316, -0.087, -0.052)), (0.060, 0.046, 0.082), 5, 3)
            return
        for delta in (-0.012, 0, 0.012):
            u = x + delta
            if self.name == "blaze":
                self.oval(
                    "Freckle",
                    "freckle",
                    lambda a, b, d: self.surface(u + a, -0.101 + b + delta * 0.20, 0.001 + d),
                    0.0035,
                    0.0035,
                    0.001,
                    6,
                )
            else:
                a = self.surface(u - 0.004, -0.108, 0.002)
                b = self.surface(u + 0.004, -0.094, 0.002)
                self.r.stroke("blush" if self.long_lashes else "warm", [a, b], [0.0027, 0.0023], 4, True)
        ear = self.h + Vector((sign * 0.321, -0.094, -0.055))
        self.r.egg(self.skin, ear, (0.061, 0.046, 0.079), 10, 6, sign * 0.1)
        self.r.egg("lid", ear + Vector((sign * 0.020, -0.029, 0)), (0.027, 0.020, 0.047), 8, 4)
        if self.long_lashes:
            self.r.egg("gold", ear + Vector((sign * 0.024, -0.021, -0.057)), (0.015, 0.015, 0.018), 7, 4)

    def smile(self):
        def corner(u, t):
            top = -0.162 + 0.004 * u * u + (0.010 * u if self.name == "rin" else 0)
            return top - t * self.opening * (max(0, 1 - u * u) ** 0.58)

        def lip(u, t, d):
            return self.surface(self.grin * u, corner(u, t), d)

        bands = [(0, 0.003), (0.18, 0.003), (0.56, 0.004), (0.74, 0.006), (1, 0.005)]
        if not self.close:
            bands = [(0, 0.005), (0.62, 0.008), (1, 0.008)]
        n = 18 if self.close else 8
        for j in range(len(bands) - 1):
            pts = []
            faces = []
            for i in range(n + 1):
                u = -1 + 2 * i / n
                for t, lift in bands[j : j + 2]:
                    pts.append(lip(u, t, lift))
                if i:
                    k = 2 * i
                    faces.append((k - 2, k - 1, k + 1, k))
            self.r.relief("mouth" if bands[j][0] < 0.55 or self.opening < 0.015 else "tongue", pts, faces)
        if self.close:
            self.r.stroke(
                "mouth",
                [lip(i / 10, 0, 0.004) for i in range(-10, 11)],
                [0.001 + 0.0035 * sin(pi * i / 20) for i in range(21)],
                5,
                True,
            )
            self.r.stroke(
                "petal",
                [lip(i / 10, 1, 0.002) for i in range(-6, 7)],
                [0.001 + 0.0025 * sin(pi * i / 12) for i in range(13)],
                5,
                True,
            )
            if self.name in ("blaze", "sprout"):
                self.r.stroke(
                    "pearl",
                    [lip(i / 10, 0.115, 0.006) for i in range(-7, 8)],
                    [0.0005 + 0.006 * sin(pi * i / 14) for i in range(15)],
                    5,
                )
            for sign in [-1, 1]:
                self.oval(
                    "Nostril",
                    "lid",
                    lambda x, z, d: self.surface(x + 0.010 * sign, z - 0.114, 0.001 + d),
                    0.0045,
                    0.0022,
                    0.0005,
                    6,
                )

    def build(self):
        self.skull()
        self.smile()
        for side in (-1, 1):
            self.eye(side)
            self.cheek(side)
