"""Four human racers. Run blender -b -P scripts/blender/build_driver.py [-- <output directory>].

The seated and cycling meshes share the same head offsets in both the race
and the showroom. All positions are relative to the seat. Blender -Y forward,
+Z up. Pedalling legs and cranks are animated at runtime.
"""

import os
import sys
from math import cos, pi, sin, sqrt, tau

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L
from portrait_head import Portrait
from portrait_jacket import build_jacket
from racer_face import head_pivot
from racer_paint import bake
from racing_suits import build_suit

PALETTE = {
    "cream": "#FFF2D2",
    "white": "#FFFCF8",
    "ink": "#231D32",
    "blue": "#2875DA",
    "navy": "#222E4C",
    "teal": "#00A9BB",
    "sky": "#67F1F0",
    "gold": "#FFC42E",
    "blush": "#FC9295",
    "warm": "#EC8D68",
    "freckle": "#A1522F",
    "petal": "#FF9B98",
    "skin": "#FFE0C3",
    "apricot": "#FFCC9E",
    "ivory": "#FFE1CE",
    "tan": "#FFD1AE",
    "pearl": "#FFF6EF",
    "mouth": "#763044",
    "tongue": "#FF8799",
    "lid": "#C76D60",
    "midnight": "#141C46",
    "ocean": "#2853B8",
    "ice": "#8DF0FF",
    "pupil": "#17152F",
    "mint": "#79D7B5",
    "fern": "#137969",
    "lime": "#AEEC5F",
    "turquoise": "#34DACC",
    "emerald": "#068588",
    "foam": "#9EFFF0",
    "pine": "#064845",
    "rose": "#FF9BC2",
    "raspberry": "#D73A67",
    "berry": "#993657",
    "iris": "#8B52CD",
    "aubergine": "#472568",
    "orchid": "#D077EE",
    "lilac": "#C598FF",
    "red": "#F6423A",
    "amber": "#C25C18",
    "umber": "#7D3824",
    "butter": "#FFED96",
    "copper": "#CE4720",
    "flame": "#FA6729",
    "tangerine": "#FF9044",
    "sun": "#FFCE6A",
    "lagoon": "#3AAB8A",
    "seafoam": "#82F1D0",
    "sakura": "#FFB5CD",
    "cherry": "#F47CA2",
    "violet": "#6338A3",
    "indigo": "#20294A",
    "slate": "#343D69",
    "storm": "#4B5981",
    "aqua": "#1BBFEE",
    "cobalt": "#185AE7",
}
# suit, scarf, hair shadow, hair body, top light, detail
TEAMS = {
    "blaze": ("teal", "sky", "copper", "flame", "tangerine", "sun"),
    "sprout": ("fern", "gold", "fern", "lagoon", "mint", "seafoam"),
    "aya": ("raspberry", "lilac", "raspberry", "cherry", "rose", "sakura"),
    "rin": ("blue", "red", "midnight", "indigo", "slate", "storm"),
}


class Racer:
    def __init__(self, name, bike, lod):
        self.name, self.bike = name, bike
        self.close, self.small = lod in ("_close", "_studio"), lod == "_ai"
        self.studio = lod == "_studio"
        self.h = Vector(head_pivot(bike))
        self.parts, self.materials = [], {}
        self.lining_colors = {}
        self.suit, self.scarf, self.shadow, self.hair, self.light, self.spark = TEAMS[name]

    def mat(self, shade):
        if shade not in self.materials:
            self.materials[shade] = L.mat(shade, L.hexc(PALETTE[shade]), roughness=0.59)
        return self.materials[shade]

    def egg(self, shade, center, radii, n=8, rings=4, rot=0):
        profile = [(-cos(pi * i / rings), sin(pi * i / rings)) for i in range(rings + 1)]
        o = L.lathe(shade, profile, n, self.mat(shade), axis="Z", split=None)
        self.parts.append(L.transform(o, center, (0, rot, 0), radii))
        return o

    def stroke(self, shade, pts, radii, sides=5, caps=False):
        self.parts.append(
            L.tube(shade, pts, radii[0], self.mat(shade), radii=radii, caps=caps, sides=sides, split=None)
        )

    def surface(self, label, verts, faces, shade, uvs=None):
        mesh = bpy.data.meshes.new(label)
        mesh.from_pydata(verts, [], faces)
        mesh.materials.append(self.mat(shade))
        if uvs:
            layer = mesh.uv_layers.new(name="UVMap")
            for i, loop in enumerate(mesh.loops):
                u, v = uvs[loop.vertex_index]
                layer.data[i].uv = (u / 1672, 1 - v / 941) if u >= 0 else (-1.0, -1.0)
        self.parts.append(L.finish(L.link(bpy.data.objects.new(label, mesh)), split=None))

    def relief(self, shade, points, faces):
        me = bpy.data.meshes.new(shade)
        me.from_pydata(points, [], faces)
        me.materials.append(self.mat(shade))
        self.parts.append(L.finish(L.link(bpy.data.objects.new(shade, me)), split=None))

    def distant(self):
        # The mesh baked into a rival only needs the silhouette and eyes.
        Portrait(self).skull()
        for s in (-1, 1):
            self.egg("ink", self.h + Vector((0.128 * s, -0.265, -0.088)), (0.059, 0.049, 0.079), 5, 2)

    def cap(self):
        n, rows = (10, 2) if self.small else (34, 7) if self.close else (16, 4)
        points, faces = [], []
        for j in range(rows + 1):
            for i in range(n):
                a = tau * i / n
                f = max(0, min(1, (cos(a) - 0.31) / 0.48))
                line = (
                    -0.85
                    + f * f * (3 - 2 * f) * 1.25
                    + 0.052 * cos(a * 9)
                    + 0.487 * max(0, cos(a * 2 - pi)) ** 3
                )
                t = line + (pi / 2 - 0.115 - line) * j / rows
                width = 0.93 if not j else 1.0
                points.append(
                    self.h
                    + Vector(
                        (
                            0.377 * width * cos(t) * sin(a),
                            -0.348 * width * cos(t) * cos(a) + 0.024,
                            0.372 * sin(t),
                        )
                    )
                )
                if j:
                    k, q = (j - 1) * n + i, (j - 1) * n + (i + 1) % n
                    faces.append((k, q, q + n, k + n))
        faces.append(tuple(range(n * rows, n * (rows + 1))))
        self.relief(self.hair, points, faces)

    def lock(self, start, control, end, width, depth, shade=None, normal=(0, -1, 0), gleam=False):
        """Sculpt a tapered lock along a quadratic arc, with a rounded crest."""
        a, b, c = map(Vector, (start, control, end))
        normal = Vector(normal)
        n = 7 if self.close else 5
        phases = (
            [(0, 0.16), (0.19, 0.79), (0.42, 1), (0.62, 0.82), (0.84, 0.40), (1, 0.01)]
            if self.close
            else [(0, 0.40), (0.38, 1), (0.74, 0.78), (1, 0.01)]
        )
        rings = []
        for t, size in phases:
            center = self.h + a * (1 - t) ** 2 + b * (2 * t * (1 - t)) + c * t * t
            along = ((b - a) * (1 - t) + (c - b) * t).normalized()
            u = along.cross(normal).normalized()
            v = u.cross(along).normalized()
            rings.append(
                [
                    center + (u * (width * cos(tau * i / n)) + v * (depth * sin(tau * i / n))) * size
                    for i in range(n)
                ]
            )
        obj = L.loft("Lock", rings, self.mat(shade or self.light), split=None)
        if gleam and self.close:
            # A raised, tapered line follows a highlight ridge.
            path = [ring[2] for ring in rings[1:-1]]
            off = normal * 0.001
            self.stroke(self.spark, [p + off for p in path], [0.001, 0.008, 0.006, 0.001], 4)
        self.parts.append(obj)

    def band(self):
        points, faces = [], []
        n = 20 if self.close else 10
        for i in range(n + 1):
            a = -1.30 + 2.60 * i / n
            for z in (0.125, 0.192, 0.209):
                t = z - 0.018 * abs(a)
                r = sqrt(1 - (t / 0.33) ** 2)
                points.append(self.h + Vector((0.365 * r * sin(a), -0.334 * r * cos(a), t)))
            if i:
                k = i * 3
                for row in (k - 3, k - 2):
                    faces.append((row, row + 3, row + 4, row + 1))
        self.relief("cobalt", points, faces)
        self.parts[-1].data.materials.append(self.mat("ice"))
        for i, f in enumerate(self.parts[-1].data.polygons):
            f.material_index = i % 2

    def temples(self):
        for s in (-1, 1):
            low = -0.16 if self.name in ("sprout", "aya") else -0.06
            self.lock(
                (0.20 * s, -0.12, 0.25),
                (0.324 * s, -0.258, 0.10),
                (0.284 * s, -0.210, low),
                0.071,
                0.054,
                gleam=s < 0,
            )
            self.lock(
                (0.265 * s, 0.04, 0.20),
                (0.423 * s, 0.113, -0.035),
                (0.266 * s, 0.20, -0.228),
                0.087,
                0.055,
                self.hair,
                normal=(s, 0, 0),
            )
        if self.close:
            # Layered nape visible over the steering wheel in the chase view.
            for i in range(-2, 3):
                x = i * 0.108
                self.lock(
                    (x, 0.225, 0.201),
                    (x + 0.059, 0.512 - abs(x) * 0.35, 0.013),
                    (x - 0.027, 0.254 - abs(x) * 0.24, -0.273 + 0.032 * (i % 2)),
                    0.088,
                    0.034,
                    self.light if i % 2 else self.hair,
                    normal=(0, 1, 0),
                )

    def blaze(self):
        if self.small:
            self.egg(self.light, self.h + Vector((0.040, -0.169, 0.242)), (0.272, 0.145, 0.138), 6, 3, 0.26)
            self.egg("cobalt", self.h + Vector((0, -0.270, 0.144)), (0.262, 0.05, 0.040), 5, 2)
            return
        self.band()
        if self.close:
            self.lock(
                (0.086, -0.164, 0.285),
                (-0.186, -0.398, 0.192),
                (0.025, -0.376, -0.005),
                0.062,
                0.053,
                self.light,
                gleam=True,
            )
            for sign in (-1, 1):
                for i in range(3):
                    z = 0.224 - 0.121 * i
                    self.lock(
                        (sign * 0.206, -0.106, z + 0.052),
                        (sign * 0.361, -0.133, z - 0.080),
                        (sign * (0.433 - 0.010 * i), -0.097, z + 0.012),
                        0.048,
                        0.043,
                        self.light if i == 0 else self.hair,
                    )
        # A knot and two asymmetric tails on the back of the headband.
        knot = self.h + Vector((-0.121, 0.365, 0.042))
        self.egg("cobalt", knot, (0.046, 0.042, 0.053), 8 if self.close else 5, 4 if self.close else 2)
        for end in ((-0.302, 0.385, -0.065), (-0.181, 0.404, -0.154)):
            self.lock(
                (-0.121, 0.365, 0.042), (-0.172, 0.402, 0.027), end, 0.032, 0.017, "cobalt", normal=(0, 1, 0)
            )
        # A swept forelock above a slim blue racing band.
        self.lock(
            (0.165, -0.120, 0.298), (-0.107, -0.324, 0.302), (-0.312, -0.228, 0.144), 0.095, 0.074, gleam=True
        )
        self.lock(
            (0.176, -0.082, 0.296), (0.101, -0.302, 0.237), (-0.129, -0.348, 0.102), 0.075, 0.050, self.light
        )
        self.lock(
            (0.190, -0.098, 0.291), (0.308, -0.208, 0.212), (0.328, -0.213, 0.081), 0.079, 0.054, self.hair
        )
        self.lock(
            (0.102, -0.118, 0.279), (-0.038, -0.123, 0.454), (-0.276, -0.009, 0.366), 0.075, 0.095, gleam=True
        )
        self.lock(
            (0.089, 0.089, 0.280), (-0.057, 0.184, 0.417), (-0.318, 0.204, 0.267), 0.072, 0.089, self.hair
        )
        self.lock((0.14, -0.052, 0.246), (0.306, -0.110, 0.352), (0.368, 0.012, 0.197), 0.080, 0.065)
        self.lock(
            (0.054, -0.003, 0.291), (0.113, -0.157, 0.476), (0.210, -0.156, 0.427), 0.057, 0.046, self.hair
        )
        self.lock(
            (-0.047, -0.062, 0.289), (-0.233, -0.224, 0.310), (-0.335, -0.167, 0.231), 0.056, 0.053, self.light
        )

    def sprout(self):
        for s in (-1, 1):
            center = self.h + Vector((s * 0.285, 0.106, 0.240))
            self.egg(
                self.light,
                center,
                (0.142, 0.154, 0.149),
                5 if self.small else 12 if self.close else 8,
                3 if self.small else 8 if self.close else 4,
            )
            if not self.small:
                self.egg(
                    "gold",
                    center + Vector((-s * 0.043, -0.028, -0.061)),
                    (0.122, 0.142, 0.059),
                    9 if self.close else 6,
                    4 if self.close else 3,
                    -s * 0.73,
                )
            self.egg(
                "lime",
                self.h + Vector((s * 0.075, 0, 0.386)),
                (0.040, 0.048, 0.103),
                4 if self.small else 7,
                2 if self.small else 4,
                s * 1.08,
            )
        if self.small:
            return
        self.lock(
            (0.059, -0.138, 0.283), (-0.015, -0.319, 0.188), (-0.240, -0.283, 0.087), 0.091, 0.067, gleam=True
        )
        self.lock((0.086, -0.108, 0.293), (0.139, -0.318, 0.162), (0.272, -0.232, 0.115), 0.080, 0.059)
        self.lock(
            (0.055, -0.134, 0.32), (-0.157, -0.272, 0.26), (-0.293, -0.192, 0.130), 0.065, 0.053, self.hair
        )
        if self.close:
            self.lock(
                (0.067, -0.198, 0.293),
                (0.065, -0.354, 0.078),
                (-0.066, -0.339, -0.015),
                0.050,
                0.044,
                gleam=True,
            )
            for sign in (-1, 1):
                self.lock(
                    (sign * 0.27, -0.142, 0.067),
                    (sign * 0.356, -0.197, -0.193),
                    (sign * 0.273, -0.144, -0.280),
                    0.027,
                    0.028,
                    self.light,
                )
        star = self.h + Vector((0.193, -0.322, 0.179))
        outline = [
            star + Vector((sin(i * pi / 5), 0, cos(i * pi / 5))) * (0.026 if i % 2 else 0.050)
            for i in range(10)
        ]
        self.parts.append(L.prism("Star", outline, (0, 0.041, 0), self.mat("gold")))

    def aya(self):
        # Tie the ponytail at one side. Rhythmic curls read from the rear.
        self.egg(
            "violet",
            self.h + Vector((-0.268, 0.169, 0.226)),
            (0.106, 0.100, 0.099),
            5 if self.small else 9,
            2 if self.small else 5,
        )
        if self.small:
            self.egg(self.light, self.h + Vector((-0.388, 0.207, 0.107)), (0.12, 0.13, 0.257), 6, 4, -0.26)
            return
        self.egg(
            "lilac",
            self.h + Vector((-0.291, 0.302, 0.224)),
            (0.082, 0.061, 0.048),
            8 if self.close else 5,
            4 if self.close else 2,
            -0.38,
        )
        self.lock(
            (-0.27, 0.171, 0.255),
            (-0.482, 0.247, 0.331),
            (-0.388, 0.306, -0.225),
            0.139,
            0.14,
            self.hair,
            gleam=True,
        )
        self.lock(
            (-0.278, 0.178, 0.234), (-0.463, 0.030, 0.24), (-0.402, 0.043, -0.233), 0.105, 0.096, gleam=True
        )
        self.lock(
            (0.122, -0.111, 0.302), (0.003, -0.331, 0.193), (-0.211, -0.305, 0.062), 0.094, 0.063, gleam=True
        )
        self.lock((0.165, -0.142, 0.248), (0.240, -0.305, 0.13), (0.281, -0.239, -0.001), 0.068, 0.056)
        self.lock((0.091, -0.193, 0.247), (-0.002, -0.307, 0.179), (-0.038, -0.347, 0.077), 0.044, 0.032)
        self.lock(
            (-0.276, 0.2, 0.197), (-0.459, 0.29, 0.126), (-0.347, 0.391, -0.105), 0.067, 0.078, self.light
        )
        if self.close:
            self.lock(
                (-0.361, 0.102, -0.049),
                (-0.547, 0.147, -0.264),
                (-0.348, 0.139, -0.392),
                0.081,
                0.061,
                gleam=True,
            )
            self.lock(
                (-0.375, 0.19, -0.108), (-0.248, 0.18, -0.277), (-0.422, 0.201, -0.317), 0.045, 0.042, self.hair
            )
            for sign in (-1, 1):
                self.egg(
                    "lilac",
                    self.h + Vector((-0.267 + sign * 0.07, -0.022, 0.284 + sign * 0.041)),
                    (0.048, 0.05, 0.089),
                    9,
                    5,
                    0.87,
                )
            self.egg("violet", self.h + Vector((-0.267, -0.061, 0.284)), (0.042, 0.044, 0.042), 8, 4)
            self.lock(
                (0.104, -0.192, 0.242),
                (0.141, -0.373, 0.099),
                (-0.014, -0.358, -0.009),
                0.056,
                0.041,
                gleam=True,
            )
        for i in range(2):
            self.stroke(
                "pearl",
                [
                    self.h + Vector((0.148 + i * 0.034, -0.322, 0.136)),
                    self.h + Vector((0.190 + i * 0.034, -0.292, 0.198)),
                ],
                [0.010, 0.010],
                6,
                True,
            )

    def rin(self):
        if self.small:
            self.egg(self.hair, self.h + Vector((-0.118, -0.21, 0.172)), (0.21, 0.131, 0.127), 6, 3, -0.39)
            self.egg("aqua", self.h + Vector((-0.097, -0.321, 0.167)), (0.037, 0.018, 0.123), 5, 2, -0.51)
            return
        if self.close:
            self.lock(
                (0.076, -0.181, 0.268),
                (0.071, -0.377, 0.142),
                (-0.052, -0.369, -0.041),
                0.060,
                0.049,
                self.light,
                gleam=True,
            )
            self.lock(
                (0.073, -0.204, 0.306), (-0.105, -0.423, 0.088), (-0.314, -0.264, 0.112), 0.029, 0.020, "aqua"
            )
            for sign in (-1, 1):
                self.lock(
                    (sign * 0.21, -0.06, 0.178),
                    (sign * 0.350, -0.098, 0.057),
                    (sign * 0.431, -0.108, 0.117),
                    0.070,
                    0.05,
                    self.hair,
                )
        for x in (0.054, 0.108):
            self.stroke(
                "aqua",
                [self.h + Vector((x, 0.383, 0.109)), self.h + Vector((x + 0.051, 0.371, -0.035))],
                [0.012, 0.007],
                5,
                True,
            )
        for x, end in [(-0.184, -0.262), (-0.117, -0.045), (-0.023, 0.053), (0.076, 0.149), (0.18, 0.295)]:
            depth = 0.09 if abs(x) > 0.17 else 0.05
            self.lock(
                (x - 0.07, -0.098, 0.274),
                (x - 0.016, -0.318, 0.226),
                (end, -0.304 + abs(end) * 0.09, depth),
                0.082,
                0.062,
                self.hair if x > 0 else self.light,
                gleam=x < -0.1,
            )
        if not self.close:
            self.lock(
                (-0.185, -0.216, 0.275), (-0.146, -0.398, 0.184), (-0.019, -0.344, 0.059), 0.026, 0.018, "aqua"
            )
        self.lock(
            (-0.164, -0.041, 0.23), (0.001, -0.180, 0.440), (0.233, -0.145, 0.311), 0.080, 0.066, self.light
        )
        self.lock(
            (-0.030, 0.001, 0.294), (0.224, 0.049, 0.367), (0.371, -0.013, 0.180), 0.098, 0.078, self.hair
        )
        self.lock(
            (0.174, -0.069, 0.217), (0.363, -0.164, 0.239), (0.378, -0.199, 0.091), 0.063, 0.055, self.light
        )
        self.lock(
            (-0.045, 0.030, 0.265), (-0.223, -0.115, 0.400), (-0.331, -0.068, 0.258), 0.067, 0.059, self.hair
        )

    def export(self, path):
        L.reset()
        if self.close:
            portrait = Portrait(self)
            if self.studio:
                build_jacket(self, portrait.cx, portrait.cy, portrait.size)
            else:
                build_suit(self, self.suit, self.scarf)
            portrait.build()
        else:
            build_suit(self, self.suit, self.scarf)
            if self.small:
                self.distant()
            else:
                Portrait(self).skull()
            self.cap()
            if not self.small:
                self.temples()
            getattr(self, self.name)()
        bake(self)
        L.join(self.name, self.parts)
        tris = L.tri_count()
        limit = 340 if self.small else 15000 if self.studio else 14000 if self.close else 1800
        if tris > limit:
            raise ValueError(f"{path}: {tris} triangles exceed budget of {limit}")
        size = L.export_glb(path)
        print(f"=== {self.name}: {tris} tris, {size / 1024:.1f} KB -> {path}")


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = argv[0] if argv else os.path.join(L.ASSETS, "vehicles", "common")
    for name in TEAMS:
        Racer(name, False, "_studio").export(os.path.join(out, name + "_studio.glb"))
        for bike in (False, True):
            for lod in ("_close", "", "_ai"):
                file = name + ("_bike" if bike else "") + lod + ".glb"
                Racer(name, bike, lod).export(os.path.join(out, file))
