"""Aurora 02. Open single-seater with colour-matched splitters, cowl and wing.
Run blender -b -P scripts/blender/build_kart.py [-- output_directory].
The frame has a shared wheel/seat layout across all three meshes.
"""
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L

args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
OUT = args[0] if args else os.path.join(L.ASSETS, "vehicles", "kart_base")


def build(level):
    L.reset()
    root = L.empty("Aurora")
    full, ai = level == 0, level == 2
    seg = (18, 12, 10)[level]
    trim = .014 if full else 0
    paint = L.mat("Mat_PaintPrimary", L.hexc("#1452E6"), .24, .26, coat=.44)
    shell = L.mat("Pearl", L.hexc("#F0F5FF"), .1, .32)
    black = L.mat("Carbon", L.hexc("#152237"))
    dark = L.mat("Rubber", L.hexc("#1B2030"))
    steel = L.mat("Titanium", L.hexc("#74829A"), .65, .26)
    light = L.mat("Optic", L.hexc("#A3F8FF"))
    core = L.mat("Electric", L.hexc("#00ADFF"))
    tail = L.mat("Stop", L.hexc("#FF343A"))
    for name, p in (("engine", (0, -.54, .56)), ("driver", (0, .13, .395)),
                    ("wing", (0, .834, .68)), ("exhaust", (0, .999, .289)),
                    ("fx_l", (-.294, 1.105, .289)), ("fx_r", (.294, 1.105, .289))):
        L.empty("socket_" + name, p, root)

    body = []
    def box(name, center, size, mat, bevel=0.0, rot=(0, 0, 0)):
        body.append(L.box(name, center, size, mat, bev=bevel, rot=rot))
    def tube(name, path, r, mat):
        body.append(L.tube(name, path, r, mat, sides=(8 if full else 5)))
    def section(y, w, low, high, dx=0):
        return [(dx-w*.84,y,low), (dx+w*.84,y,low), (dx+w,y,low+.035),
                (dx+w*.93,y,high-.052), (dx+w*.67,y,high), (dx-w*.67,y,high),
                (dx-w*.93,y,high-.052), (dx-w,y,low+.035)]

    # Four very short slicks with a turned shoulder and recessed hub.
    for side, label in [(-1, "L"), (1, "R")]:
        for axle, y in [("F", -.605), ("R", .615)]:
            loc = (side*.63, y, .303)
            hub = L.empty("Wheel_"+axle+label, loc, root)
            w = .142 if axle == "F" else .169
            profile = [(-w,.21),(-w,.267),(-w+.026,.303),(w-.026,.303),(w,.267),(w,.21)]
            if ai:
                profile = [(-w,.248),(-w+.025,.303),(w-.027,.303),(w,.26)]
            pieces = [L.lathe("Slick",profile,seg,dark,cap_start=True,cap_end=True,split=49)]
            if not ai:
                face = side*(w+.004)
                pieces.append(L.lathe("Rim",[(face,.214),(face+side*.009,.185)],seg,steel))
                pieces.append(L.cyl("Centre",(side*(w+.019),0,0),.049,.038,light,verts=8,axis="X"))
                for k in range(5):
                    t=math.tau*k/5
                    pieces.append(L.box("Spoke",(side*(w+.011),math.cos(t)*.110,math.sin(t)*.110),
                                      (.026,.169,.037),steel,rot=(t,0,0)))
                if full:
                    pieces.append(L.torus("RimLine",(side*(w+.012),0,0),.219,.012,core,seg=seg,mseg=4))
            L.join("Tyre"+axle+label,pieces,hub)

    body.append(L.loft("Undertray",[section(*p) for p in
         [(-1.11,.447,.10,.191),(-.85,.603,.092,.21),(-.36,.46,.085,.26),
          (.48,.44,.085,.242),(.97,.565,.134,.272)]] ,black))
    box("Seat",(0,.16,.344),(.49,.436,.108),dark,trim)
    box("Back",(0,.42,.586),(.50,.136,.49),black,trim,(-.21,0,0))
    box("Harness",(0,.33,.706),(.407,.07,.189),paint,trim,(-.21,0,0))

    # Twin inlaid stripes follow the swept upper hood, no floating plane.
    runs=[(-1.061,.29,.237),(-.927,.38,.342),(-.662,.35,.489),
          (-.451,.305,.579),(-.311,.33,.613),(-.26,.35,.56)]
    body.append(L.loft("Nose",[section(y,w,.153,h) for y,w,h in runs],shell,split=52))
    for side in (-1,1):
        body.append(L.loft("Stripe", [[(side*x,y,h+.003) for x in (.024,.125)]
            for y,w,h in runs],paint,closed_sections=False,cap_start=False,cap_end=False))
        body.append(L.loft("Pod",[section(y,w,z,h,side*dx) for y,w,z,h,dx in [
            (-.348,.138,.16,.356,.472),(-.153,.2,.132,.437,.479),
            (.169,.205,.138,.527,.485),(.318,.192,.147,.602,.475),
            (.502,.073,.184,.551,.371)]],paint))
        box("Rocker",(side*.525,0,.138),(.354,.641,.084),black,trim)
        box("SideFlash",(side*.673,.042,.309),(.018,.426,.088),shell,trim, (.19,0,0))
        if not ai:
            tube("Hoop",[(side*.284,.217,.374),(side*.284,.42,.764),
                (side*.177,.461,.812)],.045,steel)
        # Headlamp and aero lip inboard of the tyre.
        box("Fender",(side*.456,-.934,.268),(.369,.197,.224),shell,.04 if not ai else 0,(.10,0,side*.18))
        box("Lightwell",(side*.468,-1.022,.269),(.299,.079,.142),black,trim,(.1,0,side*.18))
        box("DRL",(side*.471,-1.067,.284),(.241,.026,.042),light,0,(.1,0,side*.18))
        box("Splitter",(side*.481,-.931,.118),(.464,.321,.076),black,trim, (0,0,side*.14))
        box("Blade",(side*.657,-.922,.184),(.045,.235,.141),paint,trim,(0,-side*.2,0))

    # The rear fascia is the most visible surface in a race.
    body.append(L.loft("Tail",[section(*p) for p in
        [(.46,.419,.236,.601),(.635,.429,.243,.72),(.863,.557,.245,.673),(.987,.496,.237,.559)]],shell))
    box("TailPanel",(0,.989,.398),(.922,.057,.28),black,trim)
    for side in (-1,1):
        box("Lamp",(side*.307,1.021,.489),(.269,.031,.051),tail,0,(0,side*.11,0))
        box("Ribbon",(side*.077,1.024,.493),(.073,.022,.138),paint)
        for depth,r,mat in [(.996,.127,steel),(1.065,.107,black),(1.082,.075,core)]:
            body.append(L.cyl("Jet",(side*.294,depth,.289),r,.051 if depth>1 else .121,mat,
                              verts=seg,axis="Y"))
        if not ai:
            body.append(L.cyl("JetInner",(side*.294,1.108,.289),.052,.012,black,verts=seg,axis="Y"))
        tube("WingMount",[(side*.197,.776,.586),(side*.369,.867,.891)],.034,black)
        box("Endplate",(side*.714,.845,.905),(.042,.314,.188),shell,trim,(.095,0,0))
        box("Tip",(side*.736,.846,.951),(.013,.244,.033),paint)
        if not ai:
            for k in range(3):
                box("Diffuser",(side*(.061+k*.073),.929,.159),(.023,.259,.116),steel,0,(.18,0,0))
    box("Wing",(0,.846,.909),(1.427,.223,.071),paint,trim,(.069,0,0))
    if not ai:
        box("Lip",(0,.962,.929),(1.345,.025,.043),black)
        # Flat upper rim keeps the driver's smile clear in the garage.
        rim = L.torus("Steering",(0,-.205,.685),.18,.022,black,axis="Y",seg=16 if full else 10,mseg=4)
        for vertex in rim.data.vertices:
            if vertex.co.z > .685:
                vertex.co.z = .685 + .62 * (vertex.co.z - .685)
        body.append(rim)
        tube("Column",[(0,-.32,.53),(0,-.205,.685)],.034,steel)
        box("SteeringSpoke",(0,-.205,.681),(.417,.045,.056),black)
        box("Cluster",(0,-.208,.705),(.118,.052,.094),steel,trim)
    L.join("Monocoque",body,root)


os.makedirs(OUT, exist_ok=True)
for level, file in enumerate(("body.glb","body_lite.glb","body_ai.glb")):
    build(level)
    L.export_glb(os.path.join(OUT,file))
    print("AURORA",file,L.tri_count())
