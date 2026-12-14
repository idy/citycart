"""Build the CityCart upgrade library directly in local glTF coordinates.

Run python3 scripts/blender/build_parts.py [output_directory] or use Blender's
background -P mode with -- [output_directory]. No scene or add-ons required.
One indexed primitive per part keeps triangle order stable. Dynamic sections
are appended at the end so the renderer can draw a range of the same VBO.
Units are metres. +Y is up, +Z forward. A wheel's outside face points to +X.
"""

import json
import math
import struct
import sys
from pathlib import Path

BLACK = "10172B"
CARBON = "24324D"
STEEL = "60799A"
CHROME = "C5D7E4"
PEARL = "F6FBFF"
RED = "F22B45"
GOLD = "FFA91B"
BRASS = "B35619"
YELLOW = "FFE379"
BLUE = "1763F0"
ICE = "50F3FF"
TEAL = "0A90BD"
VIOLET = "824DF2"
X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)


def add(a, b):
    return tuple(p + q for p, q in zip(a, b))


def sub(a, b):
    return tuple(p - q for p, q in zip(a, b))


def mul(a, k):
    return tuple(p * k for p in a)


def dot(a, b):
    return sum(p * q for p, q in zip(a, b))


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return y * w - z * v, z * u - x * w, x * v - y * u


def unit(a):
    return mul(a, 1 / math.sqrt(dot(a, a)))


def centre(points):
    return tuple(sum(coords) / len(points) for coords in zip(*points))


def rgb(hex_color):
    def channel(c):
        c /= 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    return tuple(channel(v) for v in bytes.fromhex(hex_color))


class Mesh:
    def __init__(self):
        self.vertices = {}
        self.indices = []
        self.move_from = None

    @property
    def tris(self):
        return len(self.indices) // 3

    def moving(self):
        self.move_from = self.tris

    def face(self, points, color, outside, normals=None):
        # Convex polygons. Reversing the fan here makes mirrored details
        # survive backface culling without duplicate triangles.
        n = unit(cross(sub(points[1], points[0]), sub(points[2], points[0])))
        reverse = dot(n, outside) < 0
        if normals is None:
            normals = [mul(n, -1) if reverse else n] * len(points)
        indices = []
        for p, normal in zip(points, normals):
            key = (tuple(p), tuple(normal), rgb(color))
            indices.append(self.vertices.setdefault(key, len(self.vertices)))
        if reverse:
            indices.reverse()
        for i in range(1, len(indices) - 1):
            self.indices.extend((indices[0], indices[i], indices[i + 1]))

    def prism(self, section, delta, color, edge=None):
        other = [add(p, delta) for p in section]
        mid = centre(section + other)
        self.face(section, color, mul(delta, -1))
        self.face(other, color, delta)
        for i in range(len(section)):
            side = [section[i - 1], section[i], other[i], other[i - 1]]
            self.face(side, edge or color, sub(centre(side), mid))

    def box(self, p, size, color, edge=None):
        x, y, z = p
        a, b, c = mul(size, 0.5)
        self.prism(
            [(x + i * a, y - b, z + k * c) for i, k in ((-1, -1), (1, -1), (1, 1), (-1, 1))],
            (0, b * 2, 0),
            color,
            edge,
        )

    def rings(self, axis, origin, profile, colors, n):
        # Surface of revolution. Each pair is axial position and radius.
        # Ascending axial coordinates face outwards, returning pairs face in.
        a = (X, Y, Z)[axis]
        b = (Y, Z, X)[axis]
        c = (Z, X, Y)[axis]
        radial = [add(mul(b, math.cos(math.tau * k / n)), mul(c, math.sin(math.tau * k / n))) for k in range(n)]
        assert len(colors) == len(profile) - 1
        for (s, r), (t, q), color in zip(profile, profile[1:], colors):
            normal = [unit(sub(mul(v, t - s), mul(a, q - r))) for v in radial]
            for i in range(n):
                coords = [(s, r, i - 1), (t, q, i - 1), (t, q, i), (s, r, i)]
                if not q:
                    coords.pop(2)
                if not r:
                    coords.pop()
                pts = [add(origin, add(mul(a, h), mul(radial[j], w))) for h, w, j in coords]
                self.face(pts, color, add(normal[i - 1], normal[i]), [normal[j] for _, _, j in coords])

    def save(self, path, name):
        buf = bytearray()
        views, accessors = [], []

        def array(rows, kind, width, component):
            start = len(buf)
            for row in rows:
                buf.extend(struct.pack("<" + kind * width, *row))
            views.append(
                {
                    "buffer": 0,
                    "byteOffset": start,
                    "byteLength": len(buf) - start,
                    "target": 34963 if width == 1 else 34962,
                }
            )
            acc = {
                "bufferView": len(views) - 1,
                "componentType": component,
                "count": len(rows),
                "type": "SCALAR" if width == 1 else "VEC3",
            }
            if not accessors:
                acc.update(min=list(map(min, zip(*rows))), max=list(map(max, zip(*rows))))
            accessors.append(acc)
            buf.extend(bytes(-len(buf) % 4))

        for values in zip(*self.vertices):
            array(values, "f", 3, 5126)
        array([(i,) for i in self.indices], "H", 1, 5123)
        dynamic = 0 if self.move_from is None else self.tris - self.move_from
        prim = {"attributes": {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2}, "indices": 3}
        doc = {
            "asset": {"version": "2.0", "generator": "CityCart parts"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": name, "mesh": 0, "extras": {"moving_triangles": dynamic}}],
            "meshes": [{"name": name, "primitives": [prim]}],
            "buffers": [{"byteLength": len(buf)}],
            "bufferViews": views,
            "accessors": accessors,
        }
        text = json.dumps(doc, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(
            struct.pack("<4sIIII", b"glTF", 2, 28 + len(text) + len(buf), len(text), 0x4E4F534A)
            + text
            + struct.pack("<I4s", len(buf), b"BIN\x00")
            + buf
        )
        print(f"{name:24s} {self.tris:3d} tris, {dynamic:3d} movable")


def engine(level):
    m = Mesh()
    # Recess the bracket into both the flat hood and the three curved cowls.
    m.prism(
        [
            (-0.202, -0.104, -0.104),
            (-0.202, -0.104, 0.174),
            (-0.202, -0.004, 0.174),
            (-0.202, 0.045, 0.104),
            (-0.202, 0.045, -0.106),
        ],
        (0.404, 0, 0),
        CARBON,
        BLACK,
    )
    m.box((0, 0.062, 0.005), (0.44, 0.045, 0.26), STEEL, CARBON)
    if level == 1:
        m.box((0, 0.106, 0.0), (0.34, 0.07, 0.236), RED, BRASS)
        for x in (-0.105, -0.035, 0.035, 0.105):
            m.box((x, 0.146, 0), (0.023, 0.012, 0.198), CHROME)
        for s in (-1, 1):
            m.rings(0, (s * 0.186, 0.11, 0.02), [(-0.022, 0.025), (0.022, 0.025), (0.022, 0)], [STEEL, CHROME], 8)
    elif level in (2, 3):
        for s in (-1, 1):
            x = s * (0.117 if level == 2 else 0.137)
            y = 0.117 if level == 2 else 0.128
            trim = CHROME if level == 2 else GOLD
            # A conical inlet with split vanes and an exposed relief valve.
            m.rings(
                2,
                (x, y, 0),
                [(-0.105, 0.071), (0.062, 0.102), (0.12, 0.092), (0.124, 0.064), (0.074, 0.048), (0.074, 0)],
                [STEEL, CHROME, trim, BLACK, CARBON],
                8,
            )
            for i in range(4):
                a = math.tau * i / 4
                m.face(
                    [
                        (x, y, 0.08),
                        (x + 0.05 * math.cos(a), y + 0.05 * math.sin(a), 0.086),
                        (x + 0.05 * math.cos(a + 0.65), y + 0.05 * math.sin(a + 0.65), 0.086),
                    ],
                    trim,
                    Z,
                )
            if level == 3:
                m.rings(
                    1,
                    (x + s * 0.033, 0.175, -0.012),
                    [(0, 0.031), (0.053, 0.045), (0.064, 0)],
                    [RED if s > 0 else BLUE, CHROME],
                    6,
                )
        accent = RED if level == 2 else GOLD
        m.prism(
            [(-0.131, 0.004, 0.175), (0.131, 0.004, 0.175), (0.108, 0.026, 0.147), (-0.108, 0.026, 0.147)],
            (0, 0.005, 0.004),
            accent,
        )
        m.box((0, 0.126, 0), (0.08, 0.068, 0.25), RED if level == 2 else CARBON)
        if level == 3:
            m.box((0, 0.171, 0.006), (0.046, 0.02, 0.19), YELLOW)
    else:
        # The blue bands face forward, the halo stack stays readable from above.
        m.rings(
            1,
            (0, 0.073, 0),
            [
                (0, 0.137),
                (0.042, 0.16),
                (0.071, 0.16),
                (0.091, 0.135),
                (0.12, 0.15),
                (0.139, 0.119),
                (0.139, 0.086),
                (0.129, 0),
            ],
            [BLACK, TEAL, ICE, BLUE, CHROME, ICE, TEAL],
            10,
        )
        for x in (-0.19, 0.19):
            m.box((x, 0.124, 0), (0.066, 0.081, 0.245), BLUE, CARBON)
            for z in (-0.08, 0.0, 0.08):
                m.box((x, 0.165, z), (0.069, 0.018, 0.032), ICE, TEAL)
        m.rings(1, (0, 0.202, 0), [(0, 0.069), (0.023, 0.048), (0.023, 0)], [VIOLET, PEARL], 8)
    return m


def wheel(level):
    m = Mesh()
    # A single outboard face. The renderer flips the left wheel around Y,
    # so the tread and inner disc need no duplicated spokes or brake rotor.
    w = 0.195 if level == 3 else 0.15
    lip = (CHROME, YELLOW, GOLD, ICE)[level - 1]
    spokes = (STEEL, GOLD, YELLOW, CHROME)[level - 1]
    m.rings(
        0,
        (0, 0, 0),
        [
            (-0.15, 0),
            (-0.15, 0.261),
            (-0.116, 0.303),
            (w - 0.018, 0.303),
            (w, 0.213),
            (w + 0.006, 0.19),
            (w - 0.024, 0.153),
            (w - 0.024, 0),
        ],
        [CARBON, BLACK, BLACK, BLACK, lip, BRASS if level == 3 else STEEL, CARBON],
        16,
    )

    def point(x, r, a):
        return x, r * math.cos(a), r * math.sin(a)

    if level in (2, 3):
        m.face(
            [
                point(w - 0.021, 0.078, -0.44),
                point(w - 0.021, 0.146, -0.36),
                point(w - 0.021, 0.146, 0.36),
                point(w - 0.021, 0.078, 0.44),
            ],
            RED,
            X,
        )
    n = 8 if level == 4 else 5
    for i in range(n):
        t = math.tau * i / n
        width = 0.34 if level == 4 else 0.135
        m.face(
            [
                point(w - 0.014, 0.038, t - 0.27),
                point(w + 0.003, 0.195, t + 0.19 - width),
                point(w + 0.003, 0.195, t + 0.19 + width),
                point(w - 0.014, 0.038, t + 0.27),
            ],
            spokes,
            X,
        )
        m.face(
            [
                point(w - 0.012, 0.04, t + 0.21),
                point(w + 0.005, 0.192, t + 0.175),
                point(w + 0.005, 0.192, t + 0.19 + width),
            ],
            BLUE if level == 4 else BRASS,
            X,
        )
    m.rings(
        0,
        (0, 0, 0),
        [(w - 0.02, 0.06), (w + 0.011, 0.052), (w + 0.011, 0)],
        [lip, RED if level == 2 else BLACK],
        8,
    )
    if level == 3:
        for i in range(5):
            t = math.tau * i / 5
            m.face(
                [
                    point(w + 0.014, 0.017, t - 0.1),
                    point(w + 0.014, 0.047, t - 0.3),
                    point(w + 0.014, 0.047, t + 0.3),
                ],
                PEARL,
                X,
            )
    return m


def nitro(level):
    m = Mesh()
    # Both nozzles align to the unmodified socket_fx_l/r offset from the
    # centre socket_exhaust. Tailward is negative Z.
    m.box((0, -0.006, -0.024), (0.609, 0.073, 0.072), STEEL, BLACK)
    xs = [0] if level == 1 else [-0.294, 0.294]
    for x in xs:
        finish = [STEEL, CHROME, GOLD, PEARL][level - 1]
        m.rings(
            2,
            (x, 0, 0),
            [(-0.149, 0), (-0.149, 0.064), (-0.18, 0.080), (-0.18, 0.108), (-0.077, 0.118), (0.018, 0.093)],
            [BLACK, TEAL if level != 3 else BRASS, finish, CARBON, STEEL],
            8 if level != 1 else 12,
        )
        if level > 1:
            m.rings(2, (x, 0, 0), [(-0.153, 0), (-0.153, 0.029)], [GOLD if level == 3 else ICE], 8)
    if level >= 3:
        m.moving()
    if level == 3:
        # A fixed lower shroud and eight splayed petals per nozzle.
        for x in xs:
            for i in range(8):

                def tip(r, d, angle, i=i, x=x):
                    t = math.tau * (i + angle) / 8
                    return x + r * math.cos(t), r * math.sin(t), d

                a, b = tip(0.112, -0.109, 0.035), tip(0.112, -0.109, 0.965)
                c, d = tip(0.142, -0.217, 0.77), tip(0.142, -0.217, 0.23)
                m.face([a, b, c, d], CHROME, (0, 0, -1))
                m.face([a, b, c, d], TEAL, Z)
                m.face([c, d, tip(0.118, -0.195, 0.5)], ICE, (0, 0, -1))
    if level == 4:
        # Each group adds one lit ceramic ring to both outlets.
        for k, col in enumerate((PEARL, ICE, TEAL)):
            r = 0.023 + 0.02 * k
            for x in xs:
                m.rings(2, (x, 0, 0), [(-0.16, r - 0.011), (-0.16, r)], [col], 8)
    return m


def wing(level):
    m = Mesh()
    if level == 1:
        m.box((0, 0.03, -0.036), (1.06, 0.06, 0.19), CARBON)
        m.box((0, 0.059, -0.125), (1.08, 0.029, 0.027), RED)
        return m
    # The factory spoiler remains under the upper wing on Aurora.
    for s in (-1, 1):
        x = s * 0.267
        m.prism(
            [(x, -0.072, 0.028), (x, -0.052, -0.061), (x, 0.326, -0.081), (x, 0.326, 0.003)],
            (s * 0.038, 0, 0),
            CARBON,
            STEEL,
        )
        m.box((x, 0.004, 0), (0.121, 0.07, 0.14), BLACK)
        x = s * 0.722
        m.prism(
            [(x, 0.241, 0.133), (x, 0.241, -0.154), (x, 0.404, -0.158), (x, 0.395, 0.049), (x, 0.325, 0.133)],
            (s * 0.022, 0, 0),
            CARBON,
            STEEL,
        )
    m.prism(
        [(-0.724, 0.275, 0.11), (-0.724, 0.28, -0.147), (-0.724, 0.317, -0.141), (-0.724, 0.298, 0.091)],
        (1.448, 0, 0),
        BLACK,
        CARBON,
    )
    if level == 2:
        m.box((0, 0.354, -0.122), (1.45, 0.028, 0.089), CARBON, RED)
        m.box((0, 0.373, -0.155), (1.45, 0.012, 0.033), RED)
    elif level == 3:
        for side in (-1, 1):
            x = side * 0.753
            m.prism(
                [(x, 0.264, -0.151), (x, 0.300, -0.151), (x, 0.372, 0.045), (x, 0.337, 0.045)],
                (side * 0.006, 0, 0),
                GOLD,
            )
        # Twin carbon canards in front of the wheel arches.
        for side in (-1, 1):
            x = side * 0.18
            m.prism(
                [
                    (x, -0.584, 1.906),
                    (side * 0.713, -0.568, 1.874),
                    (side * 0.67, -0.574, 1.675),
                    (x, -0.59, 1.714),
                ],
                (0, 0.035, 0),
                CARBON,
                STEEL,
            )
        m.moving()
        # Horizontal hinge (y=.35, z=-.02); flattened by the renderer on DRS.
        m.prism(
            [(-0.70, 0.332, 0.011), (-0.70, 0.401, -0.133), (-0.70, 0.431, -0.129), (-0.70, 0.353, 0.014)],
            (1.4, 0, 0),
            GOLD,
            CARBON,
        )
        m.box((0, 0.418, -0.14), (1.408, 0.025, 0.017), YELLOW)
        m.box((0, 0.354, -0.01), (1.406, 0.023, 0.045), GOLD)
    else:
        m.box((0, 0.349, -0.102), (1.471, 0.036, 0.156), TEAL, CARBON)
        m.moving()
        # Vertex colours are neutral on this range. The mount tints it with
        # the player's selected flame while enabling alpha blending.
        for side in (-1, 1):
            x = side * 0.75
            m.prism(
                [(x, 0.295, 0.12), (x, 0.293, -0.167), (x, 0.532, -0.253), (x, 0.459, -0.024), (x, 0.382, 0.087)],
                (side * 0.014, 0, 0),
                CHROME,
                PEARL,
            )
            m.box((side * 0.523, -0.595, 0.837), (0.052, 0.032, 0.837), PEARL)
        m.box((0, 0.356, -0.186), (1.487, 0.026, 0.018), PEARL)
        m.box((0, -0.595, 0.409), (1.074, 0.032, 0.042), PEARL)
        m.box((0, -0.595, 1.264), (1.074, 0.032, 0.042), PEARL)
    return m


BUILD = {"engine": engine, "wheels": wheel, "nitro": nitro, "wing": wing}
BUDGET = {
    "engine": [220, 220, 260, 280],
    "wheels": [240, 240, 260, 240],
    "nitro": [220, 220, 260, 280],
    "wing": [180, 180, 240, 220],
}


def main():
    import tomllib

    args = sys.argv[1:] if Path(sys.argv[0]).stem == "build_parts" else []
    if "--" in sys.argv:
        args = sys.argv[sys.argv.index("--") + 1 :]
    out = Path(args[0]) if args else Path(__file__).resolve().parents[2] / "assets/parts"
    root = Path(__file__).resolve().parents[2] / "assets/parts"
    for entry in tomllib.loads((root / "parts.toml").read_text())["parts"]:
        slot = entry["slot"]
        level = entry["min_level"]
        m = BUILD[slot](level)
        if m.tris > BUDGET[slot][level - 1]:
            raise ValueError(f"{slot} {level} too many triangles: {m.tris}")
        actual = m.tris - m.move_from if m.move_from is not None else 0
        if entry.get("moving_triangles", 0) != actual:
            raise ValueError(f"{slot} {level} motion range changed to {actual} triangles")
        m.save(out / entry["glb"], entry["id"])


if __name__ == "__main__":
    main()
