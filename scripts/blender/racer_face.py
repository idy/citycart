"""One reusable face sculpt in head space, independent of character identity.

Only UV registration varies. The same vertex and index buffers define the
silhouette, eyelids, nose, cheeks, lips, chin, and ears for every paint job.
Coordinates are expressed in reference pixels relative to the head pivot.
"""

from math import cos, exp, pi, sin, tau
from functools import lru_cache


def interpolate(keys, at):
    if at <= keys[0][0]:
        return keys[0][1:]
    for a, b in zip(keys, keys[1:]):
        if at <= b[0]:
            f = (at - a[0]) / (b[0] - a[0])
            return tuple(k + (l - k) * f for k, l in zip(a[1:], b[1:]))
    return keys[-1][1:]


def relief(x, y):
    """Local frontal relief including recessed orbits and an inset smile."""

    def bell(x, y, rx, ry):
        return exp(-((x / rx) ** 2 + (y / ry) ** 2))

    a = abs(x)
    u, v = a - 60, y - 46 + 0.045 * (a - 60)
    # A recessed orbital rim and a rounded cornea inside it.
    radius = ((u / 39) ** 2 + (v / 27) ** 2) ** 0.5
    height = -15 * bell(u, v, 50, 36) + 22 * bell(u, v, 32, 26)
    height += 3.5 * exp(-(((radius - 1.11) / 0.18) ** 2)) - 4 * exp(-(((radius - 0.93) / 0.14) ** 2))
    height += 8.0 * bell(u, v + 24 - 10 * (u / 39) ** 2, 38, 6)
    height += 3.0 * bell(u, v - 22 + 9 * (u / 39) ** 2, 34, 5)
    height += 5 * bell(u, v + 40, 42, 15)
    height += 10 * bell(a - 83, y - 91, 45, 30)
    height += 12 * bell(x, y - 61, 20, 36) + 10 * bell(x, y - 77, 12, 10)
    height -= 3 * bell(x, y - 87, 11, 5)
    height += 4 * bell(x, y - 100, 22, 6)
    height -= 5.5 * bell(x, y - 112 + 4 * (x / 22) ** 2, 23, 6)
    height += 4 * bell(x, y - 122, 25, 8)
    return height


@lru_cache(maxsize=3)
def face_form(lod):
    detailed = lod == "close"
    # Height, half-width, temple depth, frontal depth, nape.
    profile = [
        (-145, 0.1, 0, 0.1, 0.1),
        (-133, 61, 0, 70, 85),
        (-95, 112, 0, 105, 102),
        (-38, 130, 0, 131, 127),
        (14, 129, 0, 139, 136),
        (49, 121, 0, 140, 130),
        (85, 112, 7, 139, 118),
        (108, 98, 16, 133, 97),
        (124, 83, 25, 126, 71),
        (137, 62, 39, 119, 46),
        (148, 39, 51, 113, 20),
        (156, 16, 70, 99, -38),
        (160, 0.2, 82, 83, -81),
    ]
    levels = [
        -145,
        -133,
        -111,
        -73,
        -44,
        -25,
        -9,
        3,
        13,
        21,
        29,
        37,
        44,
        51,
        57,
        63,
        69,
        74,
        79,
        84,
        89,
        95,
        102,
        108,
        113,
        118,
        124,
        130,
        136,
        141,
        148,
        153,
        157,
        160,
    ]
    if not detailed:
        levels = [-145, -65, -18, 13, 31, 47, 65, 77, 92, 110, 135, 151, 160]
    n = 36 if detailed else 16
    m = 10 if detailed else 6
    if lod == "rival":
        levels = [-145, -40, 25, 77, 130, 160]
        n, m = 7, 4
    front, back = [], []
    for y in levels:
        width, mid, d, behind = interpolate(profile, y)
        row = []
        for i in range(n + 1):
            t = (i / n - 0.5) * pi
            t -= 0.175 * sin(2 * t)
            dx = width * sin(t)
            factor = max(0, cos(t)) ** 0.71
            row.append((dx, y, mid + (d - mid + relief(dx, y)) * factor))
        front.append(row)
        back.append(
            [(width * cos(pi * i / m), y, mid - (behind + mid) * sin(pi * i / m)) for i in range(m + 1)]
        )
    ears = []
    for sign in (-1, 1):
        ear = []
        for f, d in [(0.65, -8), (0.95, 4), (1.0, 17), (0.79, 26), (0.61, 23), (0.36, 12), (0.002, 13)]:
            row = []
            for i in range(14):
                t = tau * i / 14
                u = f * 24 * cos(t)
                v = f * 32 * sin(t)
                row.append((sign * 123 + u, 71 + v, d - sign * u * 0.36))
            ear.append(row)
        ears.append(ear)
    return front, back, ears
