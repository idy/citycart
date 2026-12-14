"""Build Shanghai's five race landmarks using the shared Modern Metro atlas.

blender -b --factory-startup -P scripts/blender/build_shanghai.py [-- output_directory]

Run after build_metro_kit.py (which also writes the generic tower_pearl).
Each pair shares a footprint, entrance orientation and silhouette. The view
from a kart makes the roof profile and gaps between supports more important
than additional windows on the back. In Blender, -Y faces the viewer.
"""
import sys
from math import cos, pi, sin, tau
from pathlib import Path

import bpy

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import cclib as L
from build_metro_kit import Kit, make_palette

METRO = Path(L.ASSETS) / "buildings" / "modern_metro"


def ring(n, z, radius, phase=0.0):
    return [(radius * cos(tau * i / n + phase), radius * sin(tau * i / n + phase), z) for i in range(n)]


def band(k, a, b, color, tile=None, shade=None):
    """A continuous course of cladding between two CCW rings."""
    for i in range(len(a)):
        j = (i + 1) % len(a)
        if tile:
            k.quad_tile(a[i], a[j], b[j], b[i], tile)
        else:
            k.face([a[i], a[j], b[j], b[i]], color, shade=shade)


def plinth(k, w, d, height, far):
    sides = {face: ("podium", 1 if far else 2, 1) for face in "nsew"}
    k.box((0, 0, height / 2), (w, d, height), "conc", tiles=sides)
    if not far:
        for i, margin in enumerate((1.0, 0.56)):
            k.box((0, 0, .12 + .24 * i), (w + margin, d + margin, .24), "stone" if i == 0 else "cream")
        k.box((0, 0, height), (w + .64, d + .64, .34), "cream", bottom=True)
        for side in (-1, 1):
            k.box((0, side * d * .53, height * .69), (w * .49, 2.15, .26), "brass", bottom=True)


def observatory(k, center, r, n, far, top=False):
    # Two metal bands, a dark glazed gallery, and contrasting enamel panels.
    if far:
        levels = [(-.93, .36), (-.48, .88), (-.14, 1.0), (.14, 1.0), (.65, .76), (.93, .36)]
        colors = ["pearl_deep", "pearl_deep", "navy", "magenta", "pearl"]
    else:
        levels = [(-.98,.20), (-.81,.586), (-.57,.822), (-.25,.968), (-.145,1.0),
                  (-.105,1.02), (.106,1.02), (.157,1.0), (.34,.94), (.635,.774), (.878,.49), (.975,.218)]
        colors = ["pearl_deep", "pearl_deep", "pearl", "pearl_deep", "silver", "glass",
                  "pure", "pearl_deep", "pearl", "pearl", "pearl"]
    if top:
        levels = [(-.94,.34), (-.38,.92), (.24,.98), (.86,.51)]
        colors = ["pearl_deep", "glass", "pearl"]
    rows = [ring(n, center + h * r, w * r) for h, w in levels]
    for i, color in enumerate(colors):
        gallery = color == "glass" and not far
        band(k, rows[i], rows[i + 1], color, "curtain_b" if gallery else None,
             shade=.64 + .35 * (i / len(colors)))
    k.face(rows[0][::-1], "pearl_deep")
    k.face(rows[-1], "pearl")
    if not far and not top:
        # Narrow alternating sunlit inlays distinguish the observation ring.
        for i in range(0, n, 2):
            a = tau * i / n
            xy = (r * cos(a), r * sin(a))
            k.tube([(u * xy[0], u * xy[1], center + z * r) for u, z in
                    [(1.024, -.11), (1.024, .11)]], .073, "brass", sides=3)


def pearl(k, far):
    n = 6 if far else 16
    k.cyl((0,0,0), 8.7, 2.4, "stone", segs=n, r2=7.2)
    if not far:
        band(k, ring(n, 2.35, 7.15), ring(n, 4.1, 6.0), "steel", "podium")
        k.cyl((0,0,4.08), 6.38, .42, "tile", segs=n, r2=6.08, bottom=True)
        k.cyl((0,0,.12), 8.95, .32, "gold", segs=n, top=False)
    # The three long upright columns pass through both observation spheres.
    for i in range(3):
        a = tau * i / 3 + .48
        s, c = sin(a), cos(a)
        k.tube([(9.7*c, 9.7*s, .03), (2.31*c,2.31*s,17)], 1.22, "white", sides=4 if far else 8)
        k.tube([(2.0*c,2.0*s,1.6), (2.0*c,2.0*s,39)], .84, "silver", sides=4 if far else 8)
        if not far:
            k.cyl((9.7*c,9.7*s,0), 1.65, .87, "steel", segs=7)
            k.tube([(7.0*c,7.0*s,3.4), (2*c,2*s,7.76)], .52, "steel_light", sides=5)
    observatory(k, 16.1, 7.17, 8 if far else 14, far)
    observatory(k, 37.8, 5.03, 7 if far else 12, far)
    if not far:
        for z in (24.8, 28.1, 31.4):
            k.cyl((0,0,z), 2.64, .44, "pearl_deep", segs=9, bottom=True)
            k.sphere((0,0,z+.15), 1.9, "pearl", segs=7, rings=3)
    k.cyl((0,0,41.6), 1.05, 6.2, "white", segs=5 if far else 10, r2=.72, top=False)
    observatory(k, 47.6, 2.07, 6 if far else 8, far, top=True)
    if far:
        k.cyl((0,0,49), .53, 12.5, "red", segs=4, r2=.10, top=False)
    else:
        for i in range(5):
            k.cyl((0,0,49+2.5*i), .58-.096*i, 2.51, "red" if i%2==0 else "white",
                  segs=6, r2=.49-.096*i, top=False)
        k.sphere((0,0,61.5), .22, "red", segs=5, rings=3)


def clock_face(k, side, far):
    # Architectural dial details come from the existing ramp cells; no
    # new texture or extra draw is needed. Four clocks read 10:10.
    n = 10 if far else 24
    def point(x, z, out):
        return (x * cos(side) + out * sin(side), x * sin(side) - out * cos(side), 23.8 + z)
    def disc(r, out, color):
        k.face([point(r*cos(tau*i/n),r*sin(tau*i/n),out) for i in range(n)], color, shade=1)
    def bar(a, inner, outer, width, out, color):
        k.face([point(u*cos(a)-v*sin(a),u*sin(a)+v*cos(a),out) for u,v in
                [(inner,-width),(outer,-width),(outer,width),(inner,width)]],color,shade=1)
    disc(3.18, 3.72, "steel")
    if not far:
        disc(2.99, 3.82, "brass")
    disc(2.70, 3.95, "lamp")
    if not far:
        for i in range(12):
            bar(tau*i/12, 1.93 if i%3==0 else 2.12, 2.53, .14 if i%3==0 else .10, 4.0, "steel")
    bar(.52, -.23, 2.26, .134, 4.04, "black")
    bar(2.53, -.23, 1.77, .17, 4.06, "black")


def customs(k, far):
    # Recessed colonnade, paired wings and the upper bell chamber.
    wall = {s: ("stone_window", 9, 3) for s in "sn"}
    wall.update({s: ("stone_lit", 4, 3) for s in "ew"})
    if far:
        wall = {"s":("stone_window", 7, 3), "n":("stone_window", 5, 2),
                "e":("stone_lit", 3, 2), "w":("stone_lit", 3, 2)}
    k.box((0,0,7.1), (31,12.5,14.2), "cream", tiles=wall)
    k.box((0,0,14.36), (32,13.6,.86), "brass", bottom=not far)
    if far:
        k.quad_tile((-8,-6.4,.3), (8,-6.4,.3), (8,-6.4,10.1), (-8,-6.4,10.1), "shop_a", 2)
        for x in (-7.5, -4.5, -1.5, 1.5, 4.5, 7.5):
            k.face([(x-.68,-7.5,.45),(x+.68,-7.5,.45),(x+.68,-7.5,10.2),(x-.68,-7.5,10.2)], "cream", shade=1)
        k.box((0,-7.1,10.85),(17.4,2.8,1.26),"sand")
    else:
        k.box((0,0,1.0), (32,13,2), "stone")
        for z in (4.4,12.94,14.94):
            k.box((0,0,z), (31.8,13.22,.34), "white", bottom=True)
        for s in (-1,1):
            k.box((s*12.75,-6.36,7.15), (4.9,1.12,14.4), "sand",
                  tiles={"s":("stone_lit",2,4)})
            k.box((s*12.75,-6.33,14.14), (5.2,1.42,.66), "cream", bottom=True)
        k.box((0,-6.37,4.9), (16.2,.42,9.75), "glass", tiles={"s":("shop_a", 3, 2)})
        for i in range(6):
            x=i*3.0-7.5
            k.cyl((x,-7.46,.4), .57, 9.9, "cream", segs=8, top=False)
            for z in (.93,9.91):
                k.box((x,-7.46,z), (1.45,1.46,.79), "white")
        k.box((0,-7.1,10.84), (17.2,2.91,1.13), "sand", bottom=True)
        k.box((0,-7.1,11.53), (17.74,3.09,.28), "cream")
        for i in range(3):
            k.box((0,-7.8-i*.33,.52-i*.16), (18+i*.7, 3.1,.26), "stone")
    port = {s:("stone_lit", 2 if far else 3, 1) for s in "nsew"}
    k.box((0,0,17.34), (8.4,8.4,5.3), "stone", tiles=port)
    k.box((0,0,20.22), (9.13,9.13,.58), "gold", bottom=not far)
    k.box((0,0,23.84), (7.36,7.36,7.1), "cream")
    for i in range(4):
        clock_face(k, i*pi/2, far)
    if not far:
        for x in (-3.56,3.56):
            for y in (-3.56,3.56):
                k.box((x,y,23.88), (.54,.54,7.24), "white")
    k.box((0,0,27.45), (8.64,8.64,.75), "brass", bottom=not far)
    # Stepped copper crown and lantern.
    for z,rad,h,cap in [(27.8,5.1,1.88,3.16),(29.68,3.15,.93,2.9),(30.61,3.5,1.92,.62)]:
        band(k,ring(4,z,rad,pi/4),ring(4,z+h,cap,pi/4),"slate" if h>1 else "glass")
    if far:
        k.cyl((0,0,32.48), .56, 3.32, "brass", segs=4, r2=.16,top=False)
    else:
        k.cyl((0,0,32.48), .52, 3.17, "brass", segs=6, r2=.10)
        k.sphere((0,0,35.7), .36, "lamp", segs=6, rings=4)

def shanghai(k, far):
    # A rounded triangular shell twists 120 degrees. One broad mullion on
    # each corner follows that helix all the way to the sloping crown.
    plinth(k, 15.5, 14, 3.4, far)
    n = 12 if far else 18
    count = 10 if far else 19
    def row(t, lift=0, grow=0):
        r = 8.32 - 3.56*t + grow
        contour = []
        for i in range(n):
            a = tau*i/n
            h = 3.32 + t*44.1 + lift + t**10*1.90*cos(a+.79)
            d = r * (1+.112*cos(3*a))
            turn = a + 2.09*t
            contour.append((d*cos(turn), d*sin(turn), h))
        return contour
    for j in range(count):
        lo, hi = row(j/count), row((j+1)/count)
        for i in range(n):
            nxt = (i + 1) % n
            pts = (lo[i], lo[nxt], hi[nxt], hi[i])
            if i % (n//3) == 0:
                k.face(pts, "glass_light" if j<count-1 else "white", shade=1)
            else:
                k.quad_tile(*pts, "crown" if j==count-1 else "curtain_b")
    if not far:
        for i in range(0,n,n//3):
            k.tube([row(j/count, grow=.05)[i] for j in range(count+1)], .175, "pure", sides=4)
        for j in (4,9,14):
            band(k,row(j/count,-.17,.093),row(j/count,.14,.093),"silver")
    band(k,row(1),row(1,.48,-.2),"pure")
    k.face(row(1,.48,-.2),"glass_teal")


def swfc(k, far):
    # The bevels on both sides turn inward to form the two legs of a
    # trapezoid. Sill, header and returns leave the centre fully open.
    plinth(k, 15.75, 11, 3.4, far)
    def rect(z,w,d):
        return [(-w,-d,z),(w,-d,z),(w,d,z),(-w,d,z)]
    rows = [(3.2,7.33,5.16),(12,7,4.53),(22,6.73,3.52),(30.8,6.24,2.2)]
    for (z,w,d),(zz,ww,dd) in zip(rows,rows[1:]):
        n = 2 if far else 4
        for j in range(n):
            a,b = j/n,(j+1)/n
            base = rect(z+(zz-z)*a,w+(ww-w)*a,d+(dd-d)*a)
            top = rect(z+(zz-z)*b,w+(ww-w)*b,d+(dd-d)*b)
            for i in range(4):
                nxt=(i+1)%4
                k.quad_tile(base[i],base[nxt],top[nxt],top[i],"curtain_a" if i%2==0 else "curtain_b", n=2 if far else 3)
    for s in (-1,1):
        for side in (-1,1):
            k.tube([(w*s,d*side,z) for z,w,d in rows], .18,"silver", sides=3 if far else 5)
            if not far:
                k.tube([(6.7*s,5.16*side,4),(3.4*s,side*3.67,22),(2.8*s,2.2*side,30.8)],.12,"tile",sides=4)
        def leg(z,outer,inner,d):
            left,right = (inner,outer) if s==1 else (-outer,-inner)
            return [(left,-d,z),(right,-d,z),(right,d,z),(left,d,z)]
        bottom = leg(30.8,6.24,2.8,2.20)
        top = leg(39,5.88,4.38,1.73)
        band(k,bottom,top,"glass_light", "curtain_a")
        for sign in (-1,1):
            k.tube([(s*2.8,sign*2.2,30.8),(s*4.38,sign*1.73,39)],.212,"pure",sides=4)
            if not far:
                k.tube([(s*6.24,sign*2.2,30.8),(s*5.88,sign*1.73,39)],.17,"silver",sides=4)
    k.box((0,0,30.81), (12.68,4.55,.40),"tile")
    k.box((0,0,39.74), (11.77,3.54,1.53),"silver",bottom=True,tiles={"s":("crown",2,1),"n":("crown",2,1)})
    if not far:
        for i in range(5):
            z=5+i*5.4
            d=5.16-.093*(z-3.0)
            for sign in (-1,1):
                k.box((0,sign*d,z), (11.36,.30,.17),"steel_light")


def jin_mao(k, far):
    plinth(k, 13.8, 13.8, 3.75, far)
    # Octagonal setbacks, shingled brass eaves and four vertical silver
    # spines. Wider shoulders at the foot lead up to the lantern.
    n = 8
    levels = [(3.67,7.2),(9.7,6.71),(15,6.09),(19.5,5.52),(23.3,4.74),
              (26.54,4.07),(29.16,3.45),(31.13,2.64),(32.54,1.72)]
    for j,((z,r),(top,next_r)) in enumerate(zip(levels,levels[1:])):
        band(k,ring(n,z,r,pi/8),ring(n,top-.22,r,pi/8),"glass","curtain_c")
        band(k,ring(n,top-.22,r,pi/8),ring(n,top,next_r,pi/8),"brass",shade=1)
        if not far:
            band(k,ring(n,top-.53,r+.09,pi/8),ring(n,top-.24,r+.09,pi/8),"lamp")
            for i in range(4):
                a = tau*i/4
                k.tube([(.925*r*cos(a),.925*r*sin(a),z),(.925*r*cos(a),.925*r*sin(a),top)],
                       .25,"silver",sides=4)
    k.cyl((0,0,32.54),1.75,1.58,"cream",segs=6,r2=.72,top=False)
    k.cyl((0,0,34.1),.51,3.96,"gold",segs=5,r2=.09,top=False)
    if not far:
        k.sphere((0,0,38.08),.25,"lamp",segs=6,rings=3)


def main(out):
    out.mkdir(parents=True,exist_ok=True)
    # Populate tile coordinates from the palette's own layout. Reuse its
    # shipped PNG byte for byte without regenerating any global textures.
    make_palette()
    for name,build in (("tower_pearl",pearl),("customs_clock",customs),
                       ("shanghai_tower",shanghai),("swfc",swfc),("jin_mao",jin_mao)):
        for far in (False,True):
            L.reset()
            mat = L.tex_mat("Mat_Kit",bpy.data.images.load(str(METRO / "palette.png")),roughness=.50)
            k = Kit(14)
            build(k,far)
            model = name + ("_far" if far else "")
            k.finish(model,mat)
            assert L.tri_count() <= (300 if far else 1400), model
            print("LANDMARK",model,L.tri_count())
            L.export_glb(str(out / (model+".glb")))


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--")+1:] if "--" in sys.argv else []
    main(Path(args[0]) if args else METRO)
