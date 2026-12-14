"""CityCart racers. Run blender -b -P scripts/blender/build_driver.py [-- <output directory>].

Each racer shares an origin at the seat or saddle, in metres. Blender -Y is
forward, +Z up. The game moves the cycling legs independently. Generate the
small distant-rival meshes from the same profiles with fewer rings.
"""
import os
import sys
from math import cos, pi, sin, sqrt, tau

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L  # noqa: E402

PALETTE = {
    "cream": "#FFF2D2", "white": "#FFFCF8", "ink": "#231D32", "blue": "#2875DA",
    "navy": "#222E4C", "teal": "#00A9BB", "sky": "#67F1F0", "gold": "#FFC42E",
    "sienna": "#AE4231", "tangerine": "#FF8832", "blush": "#FE837D",
    "skin": "#FFCE9F", "mint": "#46CAA8", "fern": "#147A72", "lime": "#B4EC68",
    "rose": "#FE899F", "raspberry": "#D73A67", "berry": "#9E365B",
    "red": "#F6423A", "fur": "#373145", "plum": "#5E3851", "lilac": "#A187ED",
}


class Racer:
    def __init__(self, name, bike, small):
        self.name, self.bike, self.small = name, bike, small
        self.h = Vector((0, -.30 if bike else 0, .68))
        self.parts = []
        self.materials = {}

    def mat(self, shade):
        if shade not in self.materials:
            self.materials[shade] = L.mat(shade, L.hexc(PALETTE[shade]), roughness=.62)
        return self.materials[shade]

    def egg(self, shade, center, radii, n=8, rings=4, rot=0):
        # An ellipsoid rotated in the plane of the face.
        profile = [(-cos(pi*i/rings), sin(pi*i/rings)) for i in range(rings + 1)]
        o = L.lathe(shade, profile, n, self.mat(shade), axis="Z", split=None)
        self.parts.append(L.transform(o, center, (0, rot, 0), radii))
        return o

    def stroke(self, shade, pts, radii, sides=5, caps=False):
        self.parts.append(L.tube(shade, pts, radii[0], self.mat(shade), radii=radii,
                                 caps=caps, sides=sides, split=None))

    def relief(self, shade, points, tris):
        # Thin curved appliqués follow the head. Explicit winding keeps glints
        # and stripes visible on a single-sided renderer.
        me = bpy.data.meshes.new(shade)
        me.from_pydata(points, [], tris)
        me.materials.append(self.mat(shade))
        self.parts.append(L.finish(L.link(bpy.data.objects.new(shade, me)), split=None))

    def cheek(self, x, z, lift=0):
        r = sqrt(max(0, 1 - (z/.31)**2)) * (1 - .055*z/.31)
        return self.h + Vector((x, -.314*sqrt(max(0, r*r - (x/.38)**2))-lift, z))

    def dot(self, shade, x, z, w, h, lift, bulge=0, tilt=0, sides=12):
        points = [self.cheek(x, z, lift + bulge)]
        for i in range(sides):
            a = i*tau/sides
            points.append(self.cheek(x + w*cos(a)*cos(tilt)-h*sin(a)*sin(tilt),
                                     z + w*cos(a)*sin(tilt)+h*sin(a)*cos(tilt), lift))
        self.relief(shade, points, [(0, i + 1, (i + 1) % sides + 1) for i in range(sides)])

    def stripe(self, shade, az, start, end, width, rows=4):
        # Azimuth zero is the face. A ribbon can continue over the crown.
        pts, tris = [], []
        for j in range(rows + 1):
            t = start + (end - start)*j/rows
            for a in (az - width, az, az + width):
                r = cos(t)*(1 - .055*sin(t))
                pts.append(self.h + Vector((.387*r*sin(a), -.322*r*cos(a), .317*sin(t))))
            if j:
                k = (j - 1)*3
                tris.extend([(k + i, k + i + 1, k + i + 4, k + i + 3) for i in range(2)])
        self.relief(shade, pts, tris)

    def body(self, suit, scarf):
        bike, small = self.bike, self.small
        shoulder = -.229 if bike else -.01
        # Keep hip centred on the saddle while shoulders reach toward the bars.
        o = L.lathe("Jacket", [(0, 0), (.063, .199), (.259, .197), (.354, .153), (.408, 0)],
                    6 if small else 10, self.mat(suit), axis="Z", split=None)
        o.data.materials.append(self.mat("navy"))
        o.data.materials.append(self.mat("white"))
        for p in o.data.polygons:
            if p.center.z < .063:
                p.material_index = 1
            elif abs(p.center.x) < .058 and not small:
                p.material_index = 2
        for v in o.data.vertices:
            v.co.y = v.co.y*.75 + shoulder*v.co.z/.32
        self.parts.append(o)
        self.egg(scarf, (0, shoulder, .369), (.207, .177, .065), 6 if small else 10, 2 if small else 4)
        for s in [-1, 1]:
            hand = Vector((.27*s, -.65, .30)) if bike else Vector((.20*s, -.304, .314))
            elbow = Vector((.265*s, -.406 if bike else -.14, .212))
            wrist = hand.lerp(elbow, .21)
            sleeve = [(s*.118, shoulder, .296), elbow, wrist]
            self.stroke(suit, sleeve, [.09, .073, .061], 3 if small else 6, caps=True)
            if small:
                continue
            self.stroke("white", [hand.lerp(elbow, .35), wrist], [.072, .065], 6)
            self.egg("navy", hand, (.080, .079, .073), 7, 4)
            self.egg(scarf, hand + Vector((0, .003, .048)), (.064, .054, .031), 5, 3)
            if not bike:
                self.stroke("navy", [(s*.09, -.015, .073), (s*.107, -.213, .112),
                                     (s*.107, -.334, .041)], [.081, .069, .06])
                self.egg("white", (s*.107, -.348, .04), (.077, .085, .054), 6, 3)
            # Bright scarf tails flying slightly off-centre mark the back.
            tail = [(s*.018, shoulder + .11, .365), (s*.088, shoulder + .237, .298),
                    (.091 + s*.115, shoulder + .368, .285 + s*.048),
                    (.094 + s*.115, shoulder + .371, .284 + s*.048)]
            self.stroke(scarf, tail, [.044, .057, .018, .001], 4)

    def face(self, shade, muzzle=False, panda=False):
        small = self.small
        head = self.egg(shade, self.h, (.38, .314, .31), 10 if small else 20, 6 if small else 10)
        for v in head.data.vertices:
            k = 1 - .055*(v.co.z - self.h.z)/.31
            v.co.x *= k
            v.co.y = self.h.y + (v.co.y - self.h.y)*k
        if muzzle:
            for s in [-1, 1]:
                self.egg("cream", self.h + Vector((s*.059, -.238, -.14)),
                         (.125, .105, .090), 6 if small else 10, 3 if small else 5)
        for s in [-1, 1]:
            x = .144*s
            if panda:
                self.dot("fur", x, -.025, .095, .13, .006, .012, -.47*s, 8 if small else 14)
            lifted = .022 if panda else .011
            self.dot("ink", x, -.003, .056, .070, lifted, .022, sides=7 if small else 14)
            self.dot("white", x - .015, .023, .018, .018, lifted + .022, sides=5 if small else 9)
            if small:
                continue
            self.dot("teal" if self.name == "pip" else "plum", x, -.037, .038, .024,
                     lifted + .016, .006, sides=9)
            self.dot("white", x + .020, -.033, .010, .010, lifted + .023, sides=6)
            self.dot("blush", s*.230, -.090, .038, .018, .018, .007, sides=9)
            if self.name == "driver":
                brow = [self.cheek(s*u, v, .011) for (u, v) in [(.103, .084), (.135, .099), (.167, .092)]]
                self.stroke("sienna", brow, [.004, .010, .004], 4)
        if small:
            return
        if self.name == "pip":
            self.egg("skin", self.cheek(0, -.082, .002), (.018, .017, .013), 6, 3)
            self.dot("berry", 0, -.128, .034, .024, .005, .008)
            self.dot("blush", 0, -.139, .023, .012, .016, sides=8)
        else:
            self.egg("ink" if panda else "berry", self.h + Vector((0, -.329 if muzzle else -.312, -.093)),
                     (.033, .022, .020), 7, 4)
            for s in [-1, 1]:
                smile = [(0, -.125), (.021, -.141), (.044, -.141), (.062, -.125)]
                if muzzle:
                    p = [self.h + Vector((s*x, -.344 + 4*(x - .059)**2, z)) for x, z in smile]
                else:
                    p = [self.cheek(s*x, z, .010) for x, z in smile]
                self.stroke("ink", p, [.007, .008, .008, .004], 4)

    def cat(self):
        self.body("teal", "sky")
        self.face("tangerine", muzzle=True)
        for s in [-1, 1]:
            # Triangular ears with rounded tips and recessed coral pinnae.
            base = self.h + Vector((s*.235, .047, .196))
            profile = [(-.14, 0), (-.05, .142), (.202, .034), (.217, 0)]
            ear = L.lathe("Ear", profile, 6 if self.small else 10, self.mat("tangerine"),
                          axis="Z", split=None)
            for v in ear.data.vertices:
                v.co.y *= .66
                v.co.x += s*v.co.z*.32
            self.parts.append(L.transform(ear, base))
            if self.small:
                continue
            self.egg("blush", base + Vector((s*.028, -.054, .086)), (.051, .024, .076), 7, 4, s*.40)
            self.stripe("sienna", pi + s*.48, .16, .94, .11)
            self.stripe("sienna", s*.41, .53, .94, .084)
            for a in [.19, -.038]:
                self.stripe("sienna", s*1.51, a, a + .083, .276, 2)
        if self.small:
            self.stripe("sienna", pi, .10, .93, .15, 2)
            self.stripe("sienna", 0, .39, 1., .15, 2)
        else:
            self.stripe("sienna", pi, .091, .93, .12)
            self.stripe("sienna", 0, .40, 1.11, .11)

    def sprout(self):
        self.body("fern", "gold")
        self.face("skin")
        # Scalloped hairline at the brow curves around the ears to the nape.
        n, rows = (8, 2) if self.small else (20, 5)
        points, faces = [], []
        for j in range(rows + 1):
            for i in range(n):
                a = tau*i/n
                bangs = .40 + .096*cos(a*9) if cos(a) > .5 else -.24 + .61*cos(a)
                t = bangs + (pi/2 - .19 - bangs)*j/rows
                points.append(self.h + Vector((.405*cos(t)*sin(a), -.354*cos(t)*cos(a), .353*sin(t))))
                if j:
                    k, q = (j - 1)*n + i, (j - 1)*n + (i + 1) % n
                    faces.append((k, q, q + n, k + n))
        faces.append(tuple(range(n*rows, n*(rows + 1))))
        self.relief("mint", points, faces)
        for s in [-1, 1]:
            self.egg("mint", self.h + Vector((s*.294, .099, .248)),
                     (.14, .149, .145), 5 if self.small else 9, 3 if self.small else 5)
            if not self.small:
                self.egg("mint", self.h + Vector((s*.315, -.18, .013)), (.067, .072, .181), 7, 4, -s*.14)
                self.egg("gold", self.h + Vector((s*.242, .087, .195)), (.117, .153, .068), 7, 4, -s*.65)
            self.egg("lime", self.h + Vector((s*.076, 0, .386)),
                     (.043, .048, .108), 4 if self.small else 6, 3 if self.small else 4, s*1.08)
        if not self.small:
            # Two overlapping locks and a gold star pin.
            self.egg("mint", self.h + Vector((-.047, -.291, .194)), (.185, .057, .067), 8, 4, -.52)
            self.egg("mint", self.h + Vector((.138, -.247, .201)), (.138, .064, .074), 8, 4, .65)
            self.star("gold", .183, .176, .049, front=True)

    def bunny(self):
        self.body("raspberry", "lilac")
        self.face("rose", muzzle=True)
        for s in [-1, 1]:
            z = .295 if s == -1 else .329
            mid = self.h + Vector((s*.199, .103, z))
            tilt = s*.43
            self.egg("rose", mid, (.112, .086, .193), 6 if self.small else 10, 4 if self.small else 6, tilt)
            if not self.small:
                self.egg("raspberry", mid+Vector((0, -.066, .017)), (.059, .028, .143), 7, 4, tilt)
                self.egg("berry", self.h+Vector((s*.077, .308, .043)), (.087, .033, .082), 7, 4, s*.46)
        if self.small:
            self.egg("berry", self.h+Vector((0, .304, .043)), (.135, .037, .072), 5, 3)
        else:
            self.egg("gold", self.h+Vector((0, .329, .049)), (.047, .036, .05), 7, 4)

    def star(self, shade, x, z, radius, front=False, lift=.007):
        p = []
        for i in range(10):
            a, r = i*tau/10, radius*(.54 if i % 2 else 1)
            p.append(self.cheek(x + r*sin(a), z + r*cos(a), lift))
        p.append(self.cheek(x, z, lift + .012))
        if front:
            # Face the pin out from the fringe, not the underlying skull.
            for point in p:
                point.y = self.h.y - .311 + .23*(point.x - x)
            p[-1].y -= .009
        else:
            for point in p:
                point.y = 2*self.h.y - point.y
        tris = [(i, (i + 1) % 10, 10) for i in range(10)]
        self.relief(shade, p, [tuple(reversed(tri)) for tri in tris] if front else tris)

    def panda(self):
        self.body("blue","red")
        self.face("white", panda=True)
        for s in [-1, 1]:
            ear = self.h + Vector((s*.261, .063, .228))
            self.egg("fur", ear, (.132, .101, .138), 6 if self.small else 10, 4 if self.small else 6)
            if not self.small:
                self.egg("plum", ear+Vector((s*.008, -.071, .009)), (.077, .039, .088), 8, 4)

        self.star("blue", 0, 0, .124, lift=.007)
        if not self.small:
            self.star("gold", 0, 0, .083, lift=.019)

    def export(self, path):
        L.reset()
        {"driver": self.cat, "pip": self.sprout, "momo": self.bunny, "bao": self.panda}[self.name]()
        L.join(self.name, self.parts)
        tris = L.tri_count()
        limit = 340 if self.small else 1800
        if tris > limit:
            raise ValueError(f"{path}: {tris} triangles exceed budget of {limit}")
        size = L.export_glb(path)
        print(f"=== {self.name}: {tris} tris, {size/1024:.1f} KB -> {path}")


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    out = argv[0] if argv else os.path.join(L.ASSETS, "vehicles", "common")
    for name in ("driver", "pip", "momo", "bao"):
        for bike in (False, True):
            for small in (False, True):
                file = name + ("_bike" if bike else "") + ("_ai" if small else "") + ".glb"
                Racer(name, bike, small).export(os.path.join(out, file))
