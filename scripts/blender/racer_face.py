"""Shared head in reference pixels: X right, Y down and depth towards camera.

In the close mesh, loops around both eyes and the mouth replace rectangular
patches in the skin. The lip and lid returns fold into the openings. Their
shape is independent of the four UV registrations in portrait_head.py.
"""

from functools import lru_cache
from math import atan2, cos, exp, pi, sin, sqrt, tau

# Reference pixels to metres and the local Blender seat-to-head offset.
SCALE = 0.00208


def head_pivot(bike):
    return (0, -0.30 if bike else 0, 0.697)


def interpolate(keys, at):
    if at <= keys[0][0]:
        return keys[0][1:]
    for a, b in zip(keys, keys[1:]):
        if at <= b[0]:
            f = (at - a[0]) / (b[0] - a[0])
            return tuple(k + (l - k) * f for k, l in zip(a[1:], b[1:]))
    return keys[-1][1:]


# Height, half-width at temples, depth of widest point, brow/chin, nape.
# The lower jaw rounds back into the head before closing under the chin.
PROFILE = [
    (-155, 0.1, 0, 0.1, 0.1),
    (-153, 24, 0, 24, 25),
    (-149, 43, 0, 44, 45),
    (-131, 80, 0, 78, 83),
    (-96, 112, 0, 108, 111),
    (-53, 129, 0, 130, 131),
    (-13, 132, 0, 139, 137),
    (15, 129, 0, 141, 137),
    (49, 122, 0, 138, 130),
    (77, 118, 3, 136, 120),
    (93, 112, 6, 135, 110),
    (109, 104, 11, 133, 95),
    (124, 90, 17, 129, 73),
    (137, 72, 26, 125, 45),
    (148, 51, 43, 120, 15),
    (156, 26, 66, 112, -34),
    (160, 12, 84, 105, -66),
    (161, 0.1, 92, 92.1, -91.9),
]


@lru_cache(maxsize=128)
def section(y):
    """Cubic interpolation preserves the cheek and jaw silhouette."""
    if y <= PROFILE[0][0]:
        return PROFILE[0][1:]
    if y >= PROFILE[-1][0]:
        return PROFILE[-1][1:]
    i = next(j for j in range(len(PROFILE) - 1) if y <= PROFILE[j + 1][0])
    a, b = PROFILE[i : i + 2]
    duration = b[0] - a[0]
    t = (y - a[0]) / duration

    def tangent(k, j):
        p = PROFILE[max(0, k - 1)]
        q = PROFILE[min(len(PROFILE) - 1, k + 1)]
        return (q[j] - p[j]) / (q[0] - p[0])

    return tuple(
        a[j]
        + (b[j] - a[j]) * t * t * (3 - 2 * t)
        + duration * t * (1 - t) * ((1 - t) * tangent(i, j) - t * tangent(i + 1, j))
        for j in range(1, 5)
    )


def bell(x, y, w, h):
    return exp(-((x / w) ** 2 + (y / h) ** 2))


def profile_depth(x, y):
    """Cheek mass, brow ridge, nasal bridge, nostril wings and chin pad."""
    width, mid, front, _ = section(y)
    a = abs(x)
    side = max(0, 1 - (a / width) ** 2) ** 0.36
    height = 9 * bell(a - 60, y - 3, 51, 20) - 9 * bell(a - 59, y - 44, 51, 30)
    height += 13 * bell(a - 77, y - 88, 42, 25)
    height += 8 * bell(x, y - 103, 52, 25) + 7 * bell(x, y - 140, 32, 14)
    height -= 2.5 * bell(x, y - 127, 22, 6)
    # The rounded tip sits in front of the alae. The crease at the base
    # turns into the two narrow ridges either side of the philtrum.
    height += 11.5 * bell(x, y - 54, 18, 39) + 14.8 * bell(x, y - 75, 14.6, 12.5)
    height += 5 * bell(a - 12, y - 79, 6, 7.7) - 4 * bell(x, y - 87, 10, 4.5)
    height -= 6.5 * bell(a - 9.5, y - 84, 4.2, 3.1)
    height -= 2.7 * bell(a - 18, y - 80, 4.4, 8)
    height += 1.6 * bell(a - 4.6, y - 93, 3.5, 10)
    height -= 1.3 * bell(x, y - 94, 3.4, 9)
    return mid + (front - mid) * side + height * side**1.75


EYE_X, EYE_Y = 58, 46
IRIS_X, IRIS_Y = 56.75, 43


def eyelid(side, t, layer):
    """Sections from the brow crease through a rolled upper lid into the globe."""
    c, s = cos(t), sin(t)
    upper = max(-s, 0)
    lower = max(s, 0)
    scale, dy, rise = layer
    u = 35 * c * scale
    v = (25 if s < 0 else 22) * s * (1 - 0.22 * c * c) * scale - 0.073 * u * side + dy
    # The upper fold rises at the outside corner, tapering towards the nose.
    v -= max(0, c * side) ** 4 * (3 + 17 * (scale - 0.95))
    x, y = side * EYE_X + u, EYE_Y + v
    return x, y, profile_depth(x, y) + rise(upper, lower, c * side)


def globe_depth(x, y, side):
    u = x - side * EYE_X
    v = y - EYE_Y + 0.073 * u * side
    # Outer corners recede with the temple. The cornea is convex in
    # both directions, but stays behind the lip of the upper eyelid.
    return profile_depth(x, y) + 7.6 - 12.3 * ((u / 35) ** 2 + (v / (25 if v < 0 else 22)) ** 2)


def gaze(side, p):
    # Clip the iris to the aperture. Radiating from the same pupil centre
    # keeps each strip ordered even where the upper eyelid covers the iris.
    x0 = side * IRIS_X
    u, v = p[0] - x0, p[1] - IRIS_Y
    fraction = min(0.966, 1 / sqrt((u / 22.4) ** 2 + (v / 27) ** 2))
    x, y = x0 + u * fraction, IRIS_Y + v * fraction
    return x, y, globe_depth(x, y, side)


class Sculpt:
    """Indexed skin shared by the race and close models."""

    def __init__(self):
        self.points = []
        self.faces = []

    def point(self, xyz):
        self.points.append(xyz)
        return len(self.points) - 1

    def ring(self, outer, xyz):
        inner = [self.point(p) for p in xyz]
        assert len(inner) == len(outer)
        for i in range(len(inner)):
            self.faces.append((outer[i - 1], inner[i - 1], inner[i], outer[i]))
        return inner

    def close(self, ring, position):
        center = self.point(position)
        for i in range(len(ring)):
            self.faces.append((ring[i - 1], center, ring[i]))

    def orbit(self, side, edge):
        # The outside contour is rectangular to meet the forehead grid.
        # Transition to the almond rim with the same number of vertices.
        angle = [atan2((self.points[i][1] - EYE_Y) / 39, (self.points[i][0] - side * EYE_X) / 44) for i in edge]

        def lid(layer):
            return [eyelid(side, t, layer) for t in angle]

        outline = lid((1.16, -1, lambda a, b, c: 1.7 * a + 0.5 * b))
        blend = []
        for i, p in zip(edge, outline):
            x, y, _ = self.points[i]
            x, y = (x + p[0]) * 0.5, (y + p[1]) * 0.5
            blend.append((x, y, profile_depth(x, y)))
        loops = self.ring(edge, blend)
        loops = self.ring(loops, outline)
        for layer in [
            (1.114, -0.6, lambda a, b, c: -1.2 * a + 0.65 * b),
            (1.063, 0, lambda a, b, c: 2.8 * a + 1.2 * b),
            (1.01, 0.35, lambda a, b, c: 6.6 * a + 1.4 * b - 0.25 + 2.5 * max(c, 0)),
            (0.977, 0.55, lambda a, b, c: 5.6 * a + b - 1.15 + 2.0 * max(c, 0)),
            (0.955, 0.62, lambda a, b, c: 2 * a - 2.25),
        ]:
            loops = self.ring(loops, lid(layer))
        rim = []
        for t in angle:
            x, y, _ = eyelid(side, t, (0.946, 0.62, lambda *_: 0))
            rim.append((x, y, globe_depth(x, y, side)))
        loops = self.ring(loops, rim)
        iris = [gaze(side, p) for p in rim]
        sclera = []
        for p, q in zip(rim, iris):
            x, y = [(a + b) * 0.5 for a, b in zip(p[:2], q[:2])]
            sclera.append((x, y, globe_depth(x, y, side)))
        loops = self.ring(loops, sclera)
        loops = self.ring(loops, iris)
        # Tapered, vertical pupils and a small raised facet catching the key.
        for scale, inset in [(0.95, -1.4), (0.78, -0.45), (0.515, -0.1), (0.43, -3.7), (0.31, -7.8)]:
            strip = []
            for p in iris:
                u, v = p[0] - side * IRIS_X, p[1] - IRIS_Y
                # The lid clips the iris but not the oval pupil.
                if scale <= 0.515:
                    scale_xy = scale / sqrt((u / 15.8) ** 2 + (v / 24.8) ** 2)
                    x = side * IRIS_X + u * scale_xy
                    y = IRIS_Y + v * scale_xy
                else:
                    x = side * IRIS_X + u * scale
                    y = IRIS_Y + v * scale
                shine = 2.6 * bell(x - side * IRIS_X + 4.2, y - 33, 4.2, 4.2)
                strip.append((x, y, globe_depth(x, y, side) + inset + shine))
            loops = self.ring(loops, strip)
        x = side * IRIS_X
        self.close(loops, (x, IRIS_Y, globe_depth(x, IRIS_Y, side) - 8.35))

    def mouth(self, edge):
        # Both broad and closed smile paint jobs meet this shallow smile.
        # The centre of the lip seam is behind both raised, tapering rims.
        count = len(edge)
        angles = [tau * (i - 16) / count for i in range(count)]
        loops = edge
        for w, up, down, offset in [
            (31, 10, 14, 0.15),
            (30, 8, 10, 0.5),
            (28, 5, 7, 1.95),
            (27, 3, 4, 2.9),
            (26, 1.4, 2.1, 2.5),
            (25.5, 0.68, 0.86, -1.25),
            (25, 0.36, 0.46, -5),
        ]:
            ring = []
            for t in angles:
                c, s = cos(t), sin(t)
                x = w * c
                y = 112 - 5.45 * (x / 29) ** 2 + (up if s < 0 else down) * s * (1 - 0.27 * c * c)
                if s < 0:
                    y += 0.76 * bell(x, 0, 5, 1) * min(1, up / 3)
                d = profile_depth(x, y) + offset * (1 - 0.83 * c * c) - 1.05 * abs(c) ** 6
                ring.append((x, y, d))
            loops = self.ring(loops, ring)
        # Bridge the two sides along the curve, including the corners.
        rim = loops[16:] + loops[:16]
        for i in range(count // 2):
            quad = (rim[i], rim[-i], rim[-i - 1], rim[i + 1])
            self.faces.append(tuple(dict.fromkeys(quad)))

    def validate(self):
        # Each component closes on itself. Reject holes and reversed or
        # multiply used edges before they become visible in the exported GLB.
        edges = set()
        for face in self.faces:
            for a, b in zip(face, face[1:] + face[:1]):
                if a == b or (a, b) in edges:
                    raise ValueError(f"Folded sculpt edge {a} to {b}")
                edges.add((a, b))
        if any((b, a) not in edges for a, b in edges):
            raise ValueError("Open sculpt boundary")

    def ear(self, rows):
        rim = [self.point(p) for p in rows[1]]
        self.close(rim[::-1], rows[0][0])
        for row in rows[2:-1]:
            rim = self.ring(rim, row)
        self.close(rim, rows[-1][0])
        self.validate()

    def skin(self, front, nape, *, detailed=True):
        rows, back = front[1:-1], nape[1:-1]
        # Edge loops fit directly into the skin. No overlay discs or detached
        # eyelids. Unused grid points inside each opening are never exported.
        columns = len(rows[0]) - 1
        boxes = []
        if detailed:
            n = columns // 2
            ys = [row[0][1] for row in rows]
            eye_top, eye_end, lip_top, lip_end = [ys.index(t) for t in (0, 84, 95, 129)]
            boxes = [
                (n + 3, n + 14, eye_top, eye_end),
                (n - 14, n - 3, eye_top, eye_end),
                (n - 6, n + 6, lip_top, lip_end),
            ]
        grid = {}
        for j, row in enumerate(rows):
            for i, xyz in enumerate(row):
                if any(l < i < r and top < j < bottom for l, r, top, bottom in boxes):
                    continue
                grid[i, j] = self.point(xyz)
        for j in range(len(rows) - 1):
            for i in range(columns):
                if any(l <= i < r and top <= j < bottom for l, r, top, bottom in boxes):
                    continue
                self.faces.append((grid[i, j], grid[i, j + 1], grid[i + 1, j + 1], grid[i + 1, j]))
        for number, (l, r, top, bottom) in enumerate(boxes):
            edge = [grid[i, top] for i in range(l, r)] + [grid[r, j] for j in range(top, bottom)]
            edge += [grid[i, bottom] for i in range(r, l, -1)] + [grid[l, j] for j in range(bottom, top, -1)]
            if number < 2:
                self.orbit(1 if number == 0 else -1, edge)
            else:
                self.mouth(edge)
        # Weld both temples so the face and the back have a single normal
        # along the jaw. Record where the UVs wrap around to the nape.
        self.front_count = len(self.faces)
        for j, row in enumerate(back):
            ring = [grid[columns, j]] + [self.point(p) for p in row[1:-1]] + [grid[0, j]]
            if j:
                for i in range(1, len(ring)):
                    self.faces.append((last[i - 1], ring[i - 1], ring[i], last[i]))
            if j == 0 or j == len(back) - 1:
                rim = [grid[i, j] for i in range(columns)] + ring[:-1]
                y = front[-1 if j else 0][0][1]
                self.close(rim if j else rim[::-1], (0, y, section(y)[1]))
            last = ring
        self.validate()


@lru_cache(maxsize=3)
def face_form(lod):
    detailed = lod == "close"
    levels = [
        -155,
        -153,
        -149,
        -137,
        -120,
        -99,
        -74,
        -49,
        -24,
        -12,
        -8,
        -5,
        -2,
        0,
        9,
        17,
        25,
        33,
        41,
        49,
        57,
        65,
        71,
        75,
        79,
        82,
        84,
        88,
        95,
        100,
        104,
        108,
        111,
        114,
        118,
        123,
        129,
        136,
        142,
        148,
        153,
        157,
        160,
        161,
    ]
    if not detailed:
        levels = [-155, -65, -18, 13, 31, 47, 65, 77, 92, 110, 135, 151, 161]
    half = 18 if detailed else 8
    m = 10 if detailed else 6
    if lod == "rival":
        levels = [-155, -40, 25, 77, 130, 161]
        half, m = 3.5, 4
    rows, back = [], []
    for y in levels:
        width, mid, d, behind = section(y)
        row = []
        for i in range(int(half * 2) + 1):
            if detailed:
                # Frontal columns reserve a pair of 90 px eye openings, with
                # fine spacing at the nasal bridge and enough at the temples.
                fixed = (0, 5, 10, 16, 24, 32, 40, 48, 56, 64, 72, 80, 88, 96, 104)
                j = abs(i - 18)
                base = min(1, width / 114)
                if j <= 14:
                    u = fixed[j] * base
                else:
                    u = 104 * base + (width - 104 * base) * sin((j - 14) * pi / 8)
                dx = u if i >= 18 else -u
            else:
                t = (i / half - 1) * pi / 2
                t -= 0.175 * sin(2 * t)
                dx = width * sin(t)
            if detailed and y in (-12, -8, -5, -2, 0):
                # Sweep the front grid with the arch, then roll the ridge
                # back into the forehead at both ends of each eyebrow.
                q = abs(dx)
                taper = max(0, 1 - ((q - 58) / 39) ** 2)
                rise = interpolate([(-12, 0), (-8, 0.75), (-5, 3.95), (-2, 0.6), (0, 0)], y)[0]
                arch = -5 + 8 * ((q - 60) / 41) ** 2
                yy = y + arch * min(1, taper * 3)
                row.append((dx, yy, profile_depth(dx, yy) + rise * taper**0.62))
            else:
                row.append((dx, y, profile_depth(dx, y)))
        rows.append(row)
        back.append(
            [(width * cos(pi * i / m), y, mid - (behind + mid) * sin(pi * i / m)) for i in range(m + 1)]
        )
    ears = []
    if not detailed:
        return rows, back, ears
    for sign in (-1, 1):
        ear = []
        # Roll the outer edge of the ear back continuously, then fold
        # the helix over the bowl. Tilt the entire ear away from the head.
        for scale, depth in [
            (0, -12),
            (0.62, -9),
            (0.90, -3),
            (1, 5),
            (0.98, 11),
            (0.86, 16),
            (0.72, 17),
            (0.64, 14),
            (0.54, 7),
            (0.32, 7.5),
            (0, 8.5),
        ]:
            row = []
            for i in range(20):
                a = tau * i / 20
                u = scale * 26 * cos(a) * (1 - 0.20 * sin(a))
                v = scale * 32 * sin(a)
                d = depth + 6.5 * bell(u + 11, v - 4, 7, 10) + 3 * bell(u - 3, v + 7, 5, 13)
                row.append((sign * (122.0 + 0.68 * u + 0.733 * d), 71 + v, 0.68 * d - 0.733 * u))
            if sign < 0:
                row.reverse()
            ear.append(row)
        ears.append(ear)
    return rows, back, ears
