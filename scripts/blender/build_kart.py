"""Build CityCart's shared open chassis and interchangeable bodywork.

blender -b --factory-startup -P scripts/blender/build_kart.py -- [output_dir] [--studio preview_dir]

Blender -Y is forward. Keep the six mounts and the four wheel pivots fixed.
All kit geometry is authored in chassis space, then baked into one asset per
configuration and detail level. The optional studio links common mesh data
across four editable assemblies and includes an unpainted reference GLB.
"""

import argparse
import math
from pathlib import Path
import sys

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import cclib as L

PAINTS = {"Aurora": "#1452E6", "Gale": "#FFB51E", "Blaze": "#EC293F", "Base": "#F4F4F4"}
SOCKETS = {
    "engine": (0, -0.54, 0.56),
    "driver": (0, 0.13, 0.395),
    "wing": (0, 0.834, 0.68),
    "exhaust": (0, 0.999, 0.289),
    "fx_l": (-0.294, 1.105, 0.289),
    "fx_r": (0.294, 1.105, 0.289),
}


def section(y, w, low, high, dx=0):
    """Chamfered cross-section for a shell following the longitudinal axis."""
    return [
        (dx - w * 0.84, y, low),
        (dx + w * 0.84, y, low),
        (dx + w, y, low + 0.035),
        (dx + w * 0.93, y, high - 0.052),
        (dx + w * 0.67, y, high),
        (dx - w * 0.67, y, high),
        (dx - w * 0.93, y, high - 0.052),
        (dx - w, y, low + 0.035),
    ]


class Kart:
    def __init__(self, kit, level):
        self.kit = kit
        self.full, self.ai = level == 0, level == 2
        self.seg = (18, 12, 10)[level]
        self.trim = 0.014 if self.full else 0
        self.root = L.empty(kit)
        self.chunks = []
        self.paint = L.mat("Mat_PaintPrimary", L.hexc(PAINTS[kit]), 0.24, 0.26, coat=0.44)
        self.pearl = L.mat("Pearl", L.hexc("#F0F5FF"), 0.1, 0.32)
        self.black = L.mat("Carbon", L.hexc("#152237"))
        self.dark = L.mat("Rubber", L.hexc("#1B2030"))
        self.steel = L.mat("Titanium", L.hexc("#74829A"), 0.65, 0.26)
        self.light = L.mat("Optic", L.hexc("#A3F8FF"))
        self.core = L.mat("Electric", L.hexc("#00ADFF"))
        self.red = L.mat("Stop", L.hexc("#FF343A"))
        self.amber = L.mat("Amber", L.hexc("#FF9B1E"))

    def box(self, name, center, size, mat, bevel=0, rot=(0, 0, 0)):
        self.chunks.append(L.box(name, center, size, mat, bev=bevel, rot=rot))

    def tube(self, name, path, radius, mat):
        self.chunks.append(L.tube(name, path, radius, mat, sides=8 if self.full else 5))

    def shell(self, name, profile, mat, split=48):
        self.chunks.append(L.loft(name, [section(*row) for row in profile], mat, split=split))

    def ribbon(self, name, edges, mat):
        self.chunks.append(L.loft(name, edges, mat, closed_sections=False, cap_start=False, cap_end=False))

    def group(self, name):
        L.join(name, self.chunks, self.root)
        self.chunks = []

    def wheels(self):
        for side, label in [(-1, "L"), (1, "R")]:
            for axle, y in [("F", -0.605), ("R", 0.615)]:
                hub = L.empty("Wheel_" + axle + label, (side * 0.63, y, 0.303), self.root)
                w = 0.142 if axle == "F" else 0.169
                profile = [
                    (-w, 0.21),
                    (-w, 0.267),
                    (-w + 0.026, 0.303),
                    (w - 0.026, 0.303),
                    (w, 0.267),
                    (w, 0.21),
                ]
                if self.ai:
                    profile = [(-w, 0.248), (-w + 0.025, 0.303), (w - 0.027, 0.303), (w, 0.26)]
                tyre = L.lathe("Slick", profile, self.seg, self.dark, cap_start=True, cap_end=True, split=49)
                pieces = [tyre]
                if not self.ai:
                    face = side * (w + 0.004)
                    pieces.append(
                        L.lathe("Rim", [(face, 0.214), (face + side * 0.009, 0.185)], self.seg, self.steel)
                    )
                    pieces.append(
                        L.cyl("Centre", (side * (w + 0.019), 0, 0), 0.049, 0.038, self.light, verts=8, axis="X")
                    )
                    for k in range(5):
                        t = math.tau * k / 5
                        pieces.append(
                            L.box(
                                "Spoke",
                                (side * (w + 0.011), math.cos(t) * 0.110, math.sin(t) * 0.110),
                                (0.026, 0.169, 0.037),
                                self.steel,
                                rot=(t, 0, 0),
                            )
                        )
                    if self.full:
                        pieces.append(
                            L.torus(
                                "RimLine",
                                (side * (w + 0.012), 0, 0),
                                0.219,
                                0.012,
                                self.core,
                                seg=self.seg,
                                mseg=4,
                            )
                        )
                L.join("Tyre" + axle + label, pieces, hub)

    def chassis(self):
        for name, p in SOCKETS.items():
            L.empty("socket_" + name, p, self.root)
        self.wheels()
        self.shell(
            "Undertray",
            [
                (-1.11, 0.447, 0.10, 0.191),
                (-0.85, 0.603, 0.092, 0.21),
                (-0.36, 0.46, 0.085, 0.26),
                (0.48, 0.44, 0.085, 0.242),
                (0.97, 0.565, 0.134, 0.272),
            ],
            self.black,
            40,
        )
        for s in (-1, 1):
            self.box("Rocker", (s * 0.525, 0, 0.138), (0.354, 0.641, 0.084), self.black, self.trim)
        self.group("Frame")
        self.box("Seat", (0, 0.16, 0.344), (0.49, 0.436, 0.108), self.dark, self.trim)
        self.box("Back", (0, 0.42, 0.586), (0.50, 0.136, 0.49), self.black, self.trim, (-0.21, 0, 0))
        self.box("Harness", (0, 0.33, 0.706), (0.407, 0.07, 0.189), self.paint, self.trim, (-0.21, 0, 0))
        if not self.ai:
            for s in (-1, 1):
                self.tube(
                    "Hoop",
                    [(s * 0.284, 0.217, 0.374), (s * 0.284, 0.42, 0.764), (s * 0.177, 0.461, 0.812)],
                    0.045,
                    self.steel,
                )
            rim = L.torus(
                "Steering",
                (0, -0.205, 0.685),
                0.18,
                0.022,
                self.black,
                axis="Y",
                seg=16 if self.full else 10,
                mseg=4,
            )
            for vertex in rim.data.vertices:
                if vertex.co.z > 0.685:
                    vertex.co.z = 0.685 + 0.62 * (vertex.co.z - 0.685)
            self.chunks.append(rim)
            self.tube("Column", [(0, -0.32, 0.53), (0, -0.205, 0.685)], 0.034, self.steel)
            self.box("Spoke", (0, -0.205, 0.681), (0.417, 0.045, 0.056), self.black)
            self.box("Cluster", (0, -0.208, 0.705), (0.118, 0.052, 0.094), self.steel, self.trim)
        self.group("Cockpit")

    def nose(self):
        # The engine upgrade sits at the rear of the removable cowl.
        if self.kit == "Aurora":
            runs = [
                (-1.061, 0.29, 0.237),
                (-0.927, 0.38, 0.342),
                (-0.662, 0.35, 0.489),
                (-0.451, 0.305, 0.579),
                (-0.311, 0.33, 0.613),
                (-0.26, 0.35, 0.56),
            ]
            self.shell("Cowl", [(y, w, 0.153, h) for y, w, h in runs], self.pearl, 52)
            for s in (-1, 1):
                self.ribbon(
                    "Stripe", [[(s * x, y, h + 0.003) for x in (0.024, 0.125)] for y, w, h in runs], self.paint
                )
                self.box(
                    "Fender",
                    (s * 0.456, -0.934, 0.268),
                    (0.369, 0.197, 0.224),
                    self.pearl,
                    0.04 if not self.ai else 0,
                    (0.10, 0, s * 0.18),
                )
                self.box(
                    "Lightwell",
                    (s * 0.468, -1.022, 0.269),
                    (0.299, 0.079, 0.142),
                    self.black,
                    self.trim,
                    (0.1, 0, s * 0.18),
                )
                self.box(
                    "DRL", (s * 0.471, -1.067, 0.284), (0.241, 0.026, 0.042), self.light, 0, (0.1, 0, s * 0.18)
                )
                self.box(
                    "Splitter",
                    (s * 0.481, -0.931, 0.118),
                    (0.464, 0.321, 0.076),
                    self.black,
                    self.trim,
                    (0, 0, s * 0.14),
                )
                self.box(
                    "Blade",
                    (s * 0.657, -0.922, 0.184),
                    (0.045, 0.235, 0.141),
                    self.paint,
                    self.trim,
                    (0, -s * 0.2, 0),
                )
        elif self.kit == "Blaze":
            self.wedge()
        else:
            self.round_nose()
        self.group("Nose")

    def round_nose(self):
        # Curved club-racer apron with a wraparound black valance.
        contour = [
            (-1.079, 0.141, 0.227),
            (-1.043, 0.298, 0.278),
            (-0.969, 0.386, 0.353),
            (-0.832, 0.415, 0.419),
            (-0.62, 0.392, 0.51),
            (-0.435, 0.337, 0.579),
            (-0.301, 0.357, 0.6),
            (-0.262, 0.345, 0.54),
        ]
        self.shell("Dome", [(y, w, 0.13, h) for y, w, h in contour], self.paint, 64)
        if self.kit == "Gale":
            self.ribbon(
                "Ivory ribbon",
                [[(x, y, h + 0.004) for x in (-0.084, 0.084)] for y, w, h in contour],
                self.pearl,
            )
        for s in (-1, 1):
            # Pod-shaped lamp bezels are faired directly into the nose.
            self.shell(
                "Brow",
                [
                    (-1.058, 0.094, 0.144, 0.26, s * 0.396),
                    (-1.017, 0.176, 0.135, 0.334, s * 0.442),
                    (-0.94, 0.204, 0.139, 0.389, s * 0.46),
                    (-0.861, 0.150, 0.149, 0.365, s * 0.426),
                    (-0.815, 0.093, 0.17, 0.317, s * 0.358),
                ],
                self.paint,
                58,
            )
            self.box(
                "Beam housing",
                (s * 0.425, -1.047, 0.243),
                (0.313, 0.053, 0.118),
                self.black,
                0.025 if self.full else 0,
                (0.05, -s * 0.086, s * 0.19),
            )
            self.box(
                "Beam",
                (s * 0.428, -1.071, 0.248),
                (0.244, 0.031, 0.048),
                self.light,
                self.trim,
                (0.05, -s * 0.086, s * 0.19),
            )
            if self.full and self.kit == "Gale":
                self.tube(
                    "Amber marker", [(s * 0.552, -1.051, 0.234), (s * 0.57, -1.045, 0.286)], 0.014, self.amber
                )
        self.shell(
            "Apron",
            [
                (-1.124, 0.16, 0.093, 0.177),
                (-1.082, 0.52, 0.079, 0.178),
                (-0.988, 0.692, 0.076, 0.181),
                (-0.88, 0.68, 0.097, 0.185),
            ],
            self.black,
            59,
        )

    def wedge(self):
        runs = [
            (-1.177, 0.104, 0.213),
            (-1.023, 0.211, 0.307),
            (-0.781, 0.323, 0.44),
            (-0.533, 0.358, 0.532),
            (-0.31, 0.362, 0.612),
            (-0.251, 0.35, 0.564),
        ]
        self.shell("Point", [(y, w, 0.104, h) for y, w, h in runs], self.paint, 34)
        self.ribbon("Spine", [[(s * w * 0.31, y, h + 0.004) for s in (-1, 1)] for y, w, h in runs], self.black)
        for s in (-1, 1):
            self.shell(
                "Brow",
                [
                    (-1.128, 0.064, 0.12, 0.247, s * 0.196),
                    (-1.035, 0.161, 0.127, 0.354, s * 0.348),
                    (-0.958, 0.218, 0.101, 0.391, s * 0.423),
                    (-0.836, 0.14, 0.118, 0.437, s * 0.374),
                    (-0.682, 0.08, 0.185, 0.431, s * 0.335),
                ],
                self.paint,
                32,
            )
            self.box(
                "Lens",
                (s * 0.391, -1.053, 0.255),
                (0.457, 0.047, 0.133),
                self.black,
                self.trim,
                (0, -s * 0.224, s * 0.315),
            )
            self.box(
                "Fang",
                (s * 0.39, -1.083, 0.26),
                (0.402, 0.025, 0.039),
                self.amber,
                0.006 if self.full else 0,
                (0, -s * 0.224, s * 0.315),
            )
            self.chunks.append(
                L.prism(
                    "Chin",
                    [
                        (s * x, y, 0.098)
                        for x, y in [
                            (0.083, -1.19),
                            (0.49, -1.081),
                            (0.732, -0.979),
                            (0.619, -0.848),
                            (0.186, -0.832),
                        ]
                    ],
                    (0, 0, 0.067),
                    self.black,
                    bev=self.trim,
                )
            )
            self.chunks.append(
                L.extrude_yz(
                    "Canard",
                    [(-1.02, 0.133), (-0.914, 0.114), (-0.805, 0.352), (-0.932, 0.251)],
                    s * 0.65,
                    s * 0.697,
                    self.paint,
                    bev=self.trim,
                )
            )
            if self.full:
                self.ribbon(
                    "Pinstripe",
                    [[(s * w * x, y, h + 0.005) for x in (0.45, 0.52)] for y, w, h in runs[1:-1]],
                    self.pearl,
                )

    def pods(self):
        for s in (-1, 1):
            if self.kit == "Aurora":
                self.shell(
                    "Pod",
                    [
                        (-0.348, 0.138, 0.16, 0.356, s * 0.472),
                        (-0.153, 0.2, 0.132, 0.437, s * 0.479),
                        (0.169, 0.205, 0.138, 0.527, s * 0.485),
                        (0.318, 0.192, 0.147, 0.602, s * 0.475),
                        (0.502, 0.073, 0.184, 0.551, s * 0.371),
                    ],
                    self.paint,
                    40,
                )
                self.box(
                    "Flash",
                    (s * 0.673, 0.042, 0.309),
                    (0.018, 0.426, 0.088),
                    self.pearl,
                    self.trim,
                    (0.19, 0, 0),
                )
            elif self.kit == "Blaze":
                self.shell(
                    "Spear",
                    [
                        (-0.314, 0.092, 0.146, 0.242, s * 0.368),
                        (-0.092, 0.20, 0.137, 0.329, s * 0.496),
                        (0.193, 0.213, 0.152, 0.579, s * 0.487),
                        (0.303, 0.196, 0.175, 0.695, s * 0.472),
                        (0.557, 0.067, 0.263, 0.607, s * 0.354),
                    ],
                    self.paint,
                    32,
                )
                self.chunks.append(
                    L.extrude_yz(
                        "Intake",
                        [(-0.174, 0.192), (0.26, 0.235), (0.275, 0.56), (0.104, 0.396)],
                        s * 0.651,
                        s * 0.709,
                        self.black,
                        bev=self.trim,
                    )
                )
                self.chunks.append(
                    L.extrude_yz(
                        "Sill",
                        [(-0.289, 0.158), (0.168, 0.169), (0.221, 0.211), (-0.085, 0.20)],
                        s * 0.67,
                        s * 0.72,
                        self.paint,
                        bev=self.trim,
                    )
                )
                for j in range(3 if self.full else 1):
                    self.box(
                        "Strake",
                        (s * 0.713, 0.168 - j * 0.056, 0.326 - j * 0.023),
                        (0.026, 0.027, 0.145 - j * 0.022),
                        self.steel,
                        0.005 if self.full else 0,
                        (-0.476, 0, 0),
                    )
            else:
                self.shell(
                    "Pontoon",
                    [
                        (-0.32, 0.095, 0.163, 0.277, s * 0.421),
                        (-0.197, 0.168, 0.141, 0.389, s * 0.473),
                        (0.02, 0.214, 0.14, 0.442, s * 0.485),
                        (0.236, 0.196, 0.153, 0.478, s * 0.48),
                        (0.382, 0.14, 0.208, 0.464, s * 0.433),
                        (0.502, 0.064, 0.234, 0.437, s * 0.34),
                    ],
                    self.paint,
                    62,
                )
                if self.kit == "Gale":
                    self.chunks.append(
                        L.extrude_yz(
                            "Side scoop",
                            [(-0.163, 0.201), (0.124, 0.187), (0.214, 0.311), (0.089, 0.365), (-0.065, 0.298)],
                            s * 0.654,
                            s * 0.695,
                            self.black,
                            bev=self.trim,
                        )
                    )
                    self.tube(
                        "Scoop rim",
                        [(s * 0.695, -0.113, 0.275), (s * 0.698, 0.107, 0.366), (s * 0.691, 0.223, 0.339)],
                        0.019,
                        self.pearl,
                    )
                    if self.full:
                        for i in range(3):
                            self.box(
                                "Vent",
                                (s * 0.699, 0.075 - i * 0.056, 0.263),
                                (0.013, 0.016, 0.098 - 0.018 * i),
                                self.steel,
                                0.004,
                                (-0.25, 0, 0),
                            )
        self.group("Sidepods")

    def jets(self, s):
        # The outlets stay concentric with the two boost anchors for every kit.
        if self.kit == "Aurora":
            for depth, r, mat in [
                (0.996, 0.127, self.steel),
                (1.065, 0.107, self.black),
                (1.082, 0.075, self.core),
            ]:
                self.chunks.append(
                    L.cyl(
                        "Jet",
                        (s * 0.294, depth, 0.289),
                        r,
                        0.051 if depth > 1 else 0.121,
                        mat,
                        verts=self.seg,
                        axis="Y",
                    )
                )
            if not self.ai:
                self.chunks.append(
                    L.cyl(
                        "Throat", (s * 0.294, 1.108, 0.289), 0.052, 0.012, self.black, verts=self.seg, axis="Y"
                    )
                )
            return
        # One turned profile with a genuinely recessed core. The hot variant
        # uses a hexagonal tip while Gale keeps the classic rolled round edge.
        nozzle = L.lathe(
            "Outlet",
            [
                (0.931, 0.127),
                (1.047, 0.141),
                (1.097, 0.111),
                (1.108, 0.092),
                (1.101, 0.073),
                (1.067, 0.056),
                (1.064, 0),
            ],
            6 if self.kit == "Blaze" else (self.seg if self.full else 8),
            self.steel,
            axis="Y",
            center=(s * 0.294, 0, 0.289),
            split=42,
        )
        nozzle.data.materials.append(self.black)
        nozzle.data.materials.append(self.amber if self.kit == "Gale" else self.core)
        for face in nozzle.data.polygons:
            r = math.hypot(face.center.x - s * 0.294, face.center.z - 0.289)
            face.material_index = 1 if r < 0.061 else 2 if face.center.y > 1.099 else 0
        self.chunks.append(nozzle)

    def tail(self):
        if self.kit == "Blaze":
            runs = [
                (0.451, 0.363, 0.211, 0.552),
                (0.596, 0.413, 0.204, 0.769),
                (0.804, 0.536, 0.223, 0.699),
                (0.929, 0.579, 0.237, 0.617),
                (0.999, 0.467, 0.247, 0.529),
            ]
        elif self.kit == "Aurora":
            runs = [
                (0.46, 0.419, 0.236, 0.601),
                (0.635, 0.429, 0.243, 0.72),
                (0.863, 0.557, 0.245, 0.673),
                (0.987, 0.496, 0.237, 0.559),
            ]
        else:
            runs = [
                (0.457, 0.371, 0.239, 0.567),
                (0.622, 0.418, 0.24, 0.623),
                (0.786, 0.465, 0.25, 0.654),
                (0.934, 0.542, 0.247, 0.601),
                (0.998, 0.438, 0.229, 0.551),
            ]
        self.shell("Deck", runs, self.pearl if self.kit == "Aurora" else self.paint, 40)
        self.box("Panel", (0, 0.989, 0.398), (0.922, 0.057, 0.28), self.black, self.trim)
        for s in (-1, 1):
            if self.kit == "Aurora":
                self.box(
                    "Lamp", (s * 0.307, 1.021, 0.489), (0.269, 0.031, 0.051), self.red, 0, (0, s * 0.11, 0)
                )
                self.box("Ribbon", (s * 0.077, 1.024, 0.493), (0.073, 0.022, 0.138), self.paint)
            elif self.kit == "Blaze":
                # Nested V lamps with two white-hot insets at the apex.
                for sign in (-1, 1):
                    self.box(
                        "Chevron lamp",
                        (s * (0.275 + sign * 0.08), 1.028, 0.52),
                        (0.206, 0.031, 0.052),
                        self.red,
                        self.trim,
                        (0, -s * sign * 0.527, 0),
                    )
                if self.full:
                    self.box("Apex", (s * 0.275, 1.045, 0.48), (0.055, 0.018, 0.023), self.amber)
                self.box(
                    "Vent", (s * 0.058, 1.023, 0.436), (0.037, 0.027, 0.129), self.steel, 0, (0, -s * 0.33, 0)
                )
            else:
                self.box(
                    "Lamp",
                    (s * 0.282, 1.021, 0.48),
                    (0.319, 0.046, 0.073),
                    self.red,
                    0.021 if self.full else 0,
                    (0, -s * 0.037, 0),
                )
                if self.full:
                    self.box("Tail beam", (s * 0.282, 1.046, 0.485), (0.263, 0.017, 0.018), self.amber)
                if s < 0:
                    self.box("Central spine", (0, 1.024, 0.411), (0.135, 0.024, 0.204), self.paint, self.trim)
            self.jets(s)
            if not self.ai:
                for k in range(3 if self.full or self.kit == "Aurora" else 1):
                    self.box(
                        "Diffuser",
                        (s * (0.061 + k * 0.073), 0.929, 0.159),
                        (0.023, 0.259, 0.116),
                        self.steel,
                        0,
                        (0.18, 0, 0),
                    )
        self.group("Tail")

    def aero(self):
        if self.kit == "Aurora":
            for s in (-1, 1):
                self.tube("Mount", [(s * 0.197, 0.776, 0.586), (s * 0.369, 0.867, 0.891)], 0.034, self.black)
                self.box(
                    "Endplate",
                    (s * 0.714, 0.845, 0.905),
                    (0.042, 0.314, 0.188),
                    self.pearl,
                    self.trim,
                    (0.095, 0, 0),
                )
                self.box("Tip", (s * 0.736, 0.846, 0.951), (0.013, 0.244, 0.033), self.paint)
            self.box("Wing", (0, 0.846, 0.909), (1.427, 0.223, 0.071), self.paint, self.trim, (0.069, 0, 0))
            if not self.ai:
                self.box("Lip", (0, 0.962, 0.929), (1.345, 0.025, 0.043), self.black)
        elif self.kit == "Gale":
            # Raised lip with swept flanks, opening over the rear deck.
            for s in (-1, 1):
                self.tube(
                    "Ducktail",
                    [
                        (s * 0.424, 0.752, 0.572),
                        (s * 0.448, 0.813, 0.672),
                        (s * 0.381, 0.926, 0.747),
                        (s * 0.235, 0.961, 0.776),
                        (0, 0.963, 0.777),
                    ],
                    0.048,
                    self.paint,
                )
            self.box("Airfoil", (0, 0.93, 0.77), (0.529, 0.135, 0.058), self.paint, self.trim, (0.17, 0, 0))
            self.box("Ivory trailing edge", (0, 1.0, 0.78), (0.265, 0.018, 0.044), self.pearl)
        elif self.kit == "Blaze":
            for s in (-1, 1):
                # Twin swept fins separated by a central channel for the upgrade wing.
                self.shell(
                    "Fin",
                    [
                        (0.576, 0.073, 0.544, 0.711, s * 0.29),
                        (0.712, 0.093, 0.621, 0.792, s * 0.368),
                        (0.896, 0.058, 0.694, 0.979, s * 0.518),
                        (0.995, 0.026, 0.858, 1.053, s * 0.626),
                    ],
                    self.paint,
                    34,
                )
                self.tube(
                    "Fin edge",
                    [(s * 0.372, 0.715, 0.629), (s * 0.52, 0.882, 0.696), (s * 0.629, 0.991, 0.853)],
                    0.032,
                    self.black,
                )
                if self.full:
                    self.tube(
                        "Fin accent",
                        [(s * 0.447, 0.786, 0.868), (s * 0.528, 0.895, 0.967), (s * 0.624, 0.984, 1.053)],
                        0.014,
                        self.amber,
                    )
        if self.chunks:
            self.group("Aero")

    def assemble(self):
        self.chassis()
        self.nose()
        self.pods()
        self.tail()
        self.aero()


def build_studio(folder):
    """Four assemblies in one .blend. Edit a shared mesh and all four update."""
    folder.mkdir(exist_ok=True, parents=True)
    L.reset()
    scene = L.scene()
    scene.name = "CityCart | Body shop"
    shared = {}
    shared_paint = None
    clay = L.mat("White prototype", L.hexc("#FFFFFF"), roughness=0.52)
    for index, name in enumerate(("Base", "Gale", "Aurora", "Blaze")):
        kart = Kart(name, 0)
        kart.paint = L.mat(name + " paint", L.hexc(PAINTS[name]), 0.24, 0.26, coat=0.44)
        kart.assemble()
        collection = bpy.data.collections.new(f"{index:02d} | {name}")
        scene.collection.children.link(collection)
        common = bpy.data.collections.new(f"{name} | Shared chassis")
        panels = bpy.data.collections.new(f"{name} | Interchangeable trim")
        collection.children.link(common)
        collection.children.link(panels)
        for obj in [kart.root, *kart.root.children_recursive]:
            part = obj.name.split(".")[0]
            custom = part in ("Nose", "Sidepods", "Tail", "Aero")
            destination = panels if custom else common
            for owner in list(obj.users_collection):
                owner.objects.unlink(obj)
            destination.objects.link(obj)
            if obj.type != "MESH":
                obj.empty_display_size = 0.044
                continue
            if not custom:
                if index == 0:
                    shared[part] = obj.data
                else:
                    old = obj.data
                    obj.data = shared[part]
                    bpy.data.meshes.remove(old)
            for slot in obj.material_slots:
                if index == 0:
                    slot.link = "OBJECT"
                    slot.material = clay
                elif slot.material == shared_paint:
                    slot.link = "OBJECT"
                    slot.material = kart.paint
        if index == 0:
            shared_paint = kart.paint
            L.export_glb(str(folder / "CityCart-kart-base.glb"))
        kart.root.location = ((index % 2 - 0.5) * 2.62, (index // 2 - 0.5) * 3.31, 0)
        kart.root["Assembly"] = "Linked wheels, frame and cockpit. Exchange bodywork in local space."
        for obj in kart.root.children_recursive:
            obj.name = name + " | " + obj.name.split(".")[0]

    # Show all four configurations in material colours immediately on opening.
    camera = bpy.data.cameras.new("Comparison")
    camera.type = "ORTHO"
    camera.ortho_scale = 8.31
    obj = L.link(bpy.data.objects.new(camera.name, camera))
    scene.camera = obj
    obj.location = (-4.85, -10.8, 10.8)
    target = Vector((0, 0, 0.30))
    obj.rotation_euler = (target - obj.location).to_track_quat("-Z", "Y").to_euler()
    obj.hide_set(True)
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            view = area.spaces.active
            view.overlay.show_overlays = False
            view.shading.color_type = "MATERIAL"
            view.shading.show_cavity = True
            view.region_3d.view_rotation = obj.rotation_euler.to_quaternion()
            view.region_3d.view_distance = 7.5
            view.region_3d.view_location = target
            view.region_3d.view_perspective = "ORTHO"
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 24
    scene.cycles.use_denoising = True
    scene.world = bpy.data.worlds.new("Workshop")
    scene.world.color = (0.26, 0.32, 0.41)
    scene.view_settings.exposure = -0.57
    scene.render.resolution_x, scene.render.resolution_y = 1560, 1180
    scene.view_settings.view_transform = "Khronos PBR Neutral"
    bpy.ops.mesh.primitive_plane_add(size=40)
    floor = bpy.context.object
    floor.name = "Studio floor"
    floor.data.materials.append(L.mat("Studio floor", L.hexc("#9BB6D4")))
    floor.hide_set(True)
    for pos, energy, size in [((-3, -4, 6), 510, 5), ((4, 3, 5), 475, 4), ((3, -4, 2), 155, 3)]:
        light = bpy.data.lights.new("Softbox", "AREA")
        light.energy, light.size = energy, size
        obj = L.link(bpy.data.objects.new(light.name, light))
        obj.location = pos
        obj.rotation_euler = (target - obj.location).to_track_quat("-Z", "Y").to_euler()
        obj.hide_set(True)
    for material in bpy.data.materials:
        if material.use_nodes:
            material.diffuse_color = (
                material.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value
            )
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=str(folder / "CityCart-kart.blend"), compress=True)


def generate(out, studio=None):
    out.mkdir(exist_ok=True, parents=True)
    kit_files = {"Aurora": "body", "Gale": "body_gale", "Blaze": "body_blaze"}
    for kit, stem in kit_files.items():
        for level, suffix in enumerate(("", "_lite", "_ai")):
            if level == 2 and kit != "Aurora":
                continue
            L.reset()
            Kart(kit, level).assemble()
            file = out / f"{stem}{suffix}.glb"
            limit = (6200, 2436, 1800)[level]
            if L.tri_count() > limit:
                raise ValueError(f"{file.name} exceeds {limit} triangles")
            L.export_glb(str(file))
            print(f"PRESET {kit} {file.name} {L.tri_count()} triangles")
    if studio:
        build_studio(studio)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_dir", type=Path, nargs="?", default=Path(L.ASSETS) / "vehicles" / "kart_base")
    parser.add_argument("--studio", type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
    generate(args.output_dir, args.studio)
