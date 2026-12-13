"""OFO-199: yellow share-bike kart (the accepted CityCart hero benchmark).

Usage: blender -b -P scripts/blender/build_ofo199.py [-- <out_body_glb>]
Writes body.glb (desktop), body_lite.glb (handheld player) and body_ai.glb
(handheld AI karts, seen 8-100 m away) next to each other (default
assets/vehicles/ofo199/). All LODs come from the same modelling code with
different tube / torus / lathe resolutions and detail flags (no decimation),
so they keep the node names, sockets, clean shading, UVs and the 199 plate.

Blender axes: -Y forward (glTF +Z), +X right, +Z up, Z=0 ground.
"""
import bpy
import bmesh
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cclib as L

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
GLB_PATH = os.path.abspath(argv[0] if len(argv) >= 1 else os.path.join(REPO, "assets", "vehicles", "ofo199", "body.glb"))
LITE_PATH = os.path.join(os.path.dirname(GLB_PATH), "body_lite.glb")
AI_PATH = os.path.join(os.path.dirname(GLB_PATH), "body_ai.glb")
os.makedirs(os.path.dirname(GLB_PATH), exist_ok=True)

# Resolution knobs. res_u scales curve resolution, bevel_max caps curve bevel resolution
# (0 = 4-sided, 1 = 8-sided tube), cyl/sph scale primitive segment counts.
HI = dict(wheel=18, torus_major=16, torus_minor=3, res_u=0.4, bevel_max=1, cyl=0.85, sph=0.7, bike_torus=(12, 4, 10, 3),
          mud=0.75, nozzle=10, detail=True)
LITE = dict(wheel=10, torus_major=10, torus_minor=3, res_u=0.25, bevel_max=0, cyl=0.5, sph=0.5, bike_torus=(8, 3, 8, 3),
            mud=0.4, nozzle=8, detail=False)
# AI LOD: 8-segment wheels with flat spokes; hidden / sub-pixel bits (axles, calipers, chainring, bell...) dropped
AI = dict(wheel=8, torus_major=8, torus_minor=3, res_u=0.25, bevel_max=0, cyl=0.5, sph=0.5, bike_torus=(8, 3, 8, 3),
          mud=0.3, nozzle=8, detail=False, ai=True)
Q = HI

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

# Blender coords: -Y forward (-> +Z forward in glTF), +X right, +Z up (Z=0 ground)


def make_mat(name, color, metallic=0.0, roughness=0.4, emission=None, emission_strength=0.0,
             coat=0.0, alpha=1.0):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Metallic"].default_value = metallic
    bsdf.inputs["Roughness"].default_value = roughness
    if "Coat Weight" in bsdf.inputs and coat > 0:
        bsdf.inputs["Coat Weight"].default_value = coat
        bsdf.inputs["Coat Roughness"].default_value = 0.14
    if emission is not None:
        bsdf.inputs["Emission Color"].default_value = (*emission, 1.0)
        bsdf.inputs["Emission Strength"].default_value = emission_strength
    if alpha < 1.0:
        bsdf.inputs["Alpha"].default_value = alpha
        if hasattr(mat, "blend_method"):
            mat.blend_method = "BLEND"
    return mat


# Primary paintable material name contract: Mat_PaintPrimary
M_YELLOW      = make_mat("Mat_PaintPrimary", (0.96, 0.72, 0.03), metallic=0.10, roughness=0.25, coat=0.45)
M_CHARCOAL    = make_mat("Chassis_Charcoal", L.hexc("#29333C"), metallic=0.35, roughness=0.44)
M_FAIRING     = make_mat("Fairing_Lower",    L.hexc("#3D4B58"), metallic=0.26, roughness=0.38)
M_VENT        = make_mat("Intake_Recess",    L.hexc("#17222B"), metallic=0.18, roughness=0.56)
M_STRIPE      = make_mat("Race_Ivory",       L.hexc("#F7ECCF"), metallic=0.04, roughness=0.30)
M_DARK_METAL  = make_mat("Dark_Metal",       (0.17, 0.19, 0.23), metallic=0.68, roughness=0.34)
M_CHROME      = make_mat("Brushed_Chrome",   (0.76, 0.80, 0.85), metallic=0.92, roughness=0.22)
M_GUNMETAL    = make_mat("Rim_Gunmetal",     (0.26, 0.29, 0.34), metallic=0.80, roughness=0.28)
M_TIRE        = make_mat("Tire_Rubber",      (0.042, 0.046, 0.054), metallic=0.02, roughness=0.80)
M_SADDLE      = make_mat("Saddle_Leather",   (0.075, 0.08, 0.09), metallic=0.05, roughness=0.46)
M_CARBON      = make_mat("Matte_Carbon",     (0.08, 0.09, 0.11), metallic=0.28, roughness=0.36, coat=0.25)
M_CALIPER_RED = make_mat("Caliper_Red",      (0.84, 0.09, 0.07), metallic=0.35, roughness=0.26)
M_ROTOR       = make_mat("Brake_Rotor",      (0.55, 0.58, 0.62), metallic=0.88, roughness=0.26)
M_TAIL_RED    = make_mat("Tail_Red",         L.hexc("#FF4D36"), metallic=0.1, roughness=0.20,
                         emission=(0.95, 0.10, 0.06), emission_strength=2.2)
M_BRASS       = make_mat("Bell_Brass",       (0.90, 0.70, 0.18), metallic=0.92, roughness=0.18)
M_HEADLIGHT   = make_mat("Headlight_Glow",   (1.00, 0.96, 0.82), metallic=0.0,  roughness=0.10, emission=(1.0, 0.94, 0.75), emission_strength=3.6)
M_NITRO_BLUE  = make_mat("Nitro_Tank_Blue",  (0.03, 0.48, 0.78), metallic=0.84, roughness=0.20, coat=0.55)
M_CYAN_GLOW   = make_mat("Cyan_Plasma",      (0.16, 0.84, 1.00), metallic=0.0,  roughness=0.08, emission=(0.18, 0.86, 1.0), emission_strength=5.5)
M_BOBA_CUP    = make_mat("Boba_Cup",         (0.84, 0.70, 0.54), metallic=0.0,  roughness=0.22, coat=0.35)
M_BOBA_LID    = make_mat("Boba_Lid",         (0.92, 0.94, 0.96), metallic=0.0,  roughness=0.16, alpha=0.62)
M_BOBA_PEARL  = make_mat("Boba_Pearl",       (0.06, 0.035, 0.02), metallic=0.0, roughness=0.22)
M_STRAW       = make_mat("Straw_Beige",      (0.82, 0.72, 0.56), metallic=0.0,  roughness=0.52)
M_SCALLION_G  = make_mat("Scallion_Green",   (0.18, 0.62, 0.14), metallic=0.0,  roughness=0.42)
M_SCALLION_W  = make_mat("Scallion_White",   (0.90, 0.92, 0.86), metallic=0.0,  roughness=0.48)


def make_plate_199_material():
    W, H = 256, 176
    img = bpy.data.images.new("Plate199_Tex", width=W, height=H, alpha=False)
    pixels = [0.0] * (W * H * 4)

    def set_px(x, y, r, g, b):
        if 0 <= x < W and 0 <= y < H:
            idx = (y * W + x) * 4
            pixels[idx] = r; pixels[idx + 1] = g; pixels[idx + 2] = b; pixels[idx + 3] = 1.0
    for y in range(H):
        for x in range(W):
            border = (x < 12 or x >= W - 12 or y < 12 or y >= H - 12)
            pinstripe = (12 <= x < 16 or W - 16 <= x < W - 12 or 12 <= y < 16 or H - 16 <= y < H - 12)
            if border:
                set_px(x, y, 0.96, 0.72, 0.03)
            elif pinstripe:
                set_px(x, y, 0.16, 0.18, 0.22)
            else:
                set_px(x, y, 0.95, 0.94, 0.90)

    def fill_rect(x0, y0, x1, y1, r=0.09, g=0.11, b=0.14):
        for yy in range(int(y0), int(y1)):
            for xx in range(int(x0), int(x1)):
                set_px(xx, yy, r, g, b)
    fill_rect(50, 34, 68, 142); fill_rect(35, 118, 52, 134); fill_rect(34, 34, 82, 49)

    def draw_9(ox):
        fill_rect(ox + 0,  84, ox + 54, 142)
        fill_rect(ox + 15, 99, ox + 39, 127, 0.95, 0.94, 0.90)
        fill_rect(ox + 38, 34, ox + 54, 142)
        fill_rect(ox + 4,  34, ox + 54, 50)
    draw_9(98); draw_9(168)
    for rx, ry in [(24, 24), (W - 24, 24), (24, H - 24), (W - 24, H - 24)]:
        fill_rect(rx - 3, ry - 3, rx + 3, ry + 3, 0.45, 0.48, 0.52)
    img.pixels.foreach_set(pixels)
    img.pack()
    mat = bpy.data.materials.new("Plate_199_Mat")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    tex_node = nt.nodes.new("ShaderNodeTexImage")
    tex_node.image = img
    nt.links.new(tex_node.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = 0.26
    bsdf.inputs["Metallic"].default_value = 0.08
    return mat


M_PLATE_199 = make_plate_199_material()


def assign_mat(obj, mat):
    if obj.data.materials:
        obj.data.materials[0] = mat
    else:
        obj.data.materials.append(mat)


def finish_mesh(obj, mat, split_angle=40.0):
    assign_mat(obj, mat)
    if isinstance(obj.data, bpy.types.Mesh):
        for poly in obj.data.polygons:
            poly.use_smooth = True
        if split_angle is not None:
            mod = obj.modifiers.new("EdgeSplit", "EDGE_SPLIT")
            mod.split_angle = math.radians(split_angle)
            mod.use_edge_angle = True
            bpy.context.view_layer.objects.active = obj
            bpy.ops.object.modifier_apply(modifier=mod.name)
    return obj


def add_bevel(obj, width=0.010, segments=1):
    mod = obj.modifiers.new("Bevel", "BEVEL")
    mod.width = width
    mod.segments = segments
    mod.limit_method = "ANGLE"
    mod.angle_limit = math.radians(32)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.modifier_apply(modifier=mod.name)


def make_tube_curve(name, points, radius, mat, res_u=5, bevel_res=1, fill_caps=True, cyclic=False, poly=False):
    fill_caps = fill_caps and radius > 0.01  # thin wires: open ends are invisible, save the cap triangles
    curve_data = bpy.data.curves.new(name + "_Curve", type="CURVE")
    curve_data.dimensions = "3D"
    curve_data.resolution_u = max(1, int(round(res_u * Q["res_u"])))
    curve_data.bevel_depth = radius
    curve_data.bevel_resolution = min(bevel_res, Q["bevel_max"])
    curve_data.use_fill_caps = fill_caps
    use_poly = poly or len(points) == 2
    spline = curve_data.splines.new("POLY" if use_poly else "NURBS")
    spline.points.add(len(points) - 1)
    for i, p in enumerate(points):
        spline.points[i].co = (p[0], p[1], p[2], 1.0)
    if not use_poly:
        spline.use_endpoint_u = not cyclic
        spline.order_u = min(4, len(points))
    spline.use_cyclic_u = cyclic
    obj = bpy.data.objects.new(name, curve_data)
    scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.convert(target="MESH")
    obj = bpy.context.view_layer.objects.active
    obj.select_set(False)
    return finish_mesh(obj, mat, split_angle=45.0)


def qv(n, mul_key, lo=6):
    return max(lo, int(round(n * Q[mul_key] / 2.0)) * 2)


def make_cyl(name, loc, radius, depth, rot=(0, 0, 0), verts=12, mat=None, caps=True):
    bpy.ops.mesh.primitive_cylinder_add(vertices=qv(verts, "cyl", lo=min(6, verts)), radius=radius, depth=depth, location=loc,
                                        rotation=rot, end_fill_type="NGON" if caps else "NOTHING")
    obj = bpy.context.active_object
    obj.name = name
    return finish_mesh(obj, mat or M_CHARCOAL, split_angle=35.0)


def make_box(name, loc, scale, rot=(0, 0, 0), mat=None, bevel=0.008):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=loc, rotation=rot)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = scale
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if bevel > 0 and Q["detail"]:
        add_bevel(obj, width=bevel, segments=1)
    return finish_mesh(obj, mat or M_CHARCOAL, split_angle=38.0)


def make_sphere(name, loc, radius, scale=(1, 1, 1), segs=10, rings=6, mat=None):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=max(5, int(round(segs * Q["sph"]))),
                                         ring_count=max(3, int(round(rings * Q["sph"]))), radius=radius, location=loc)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = scale
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return finish_mesh(obj, mat or M_CHARCOAL, split_angle=None)


def make_torus(loc, major, minor, maj_seg, min_seg, rot, mat):
    bpy.ops.mesh.primitive_torus_add(major_radius=major, minor_radius=minor, major_segments=maj_seg,
                                     minor_segments=min_seg, location=loc, rotation=rot)
    return finish_mesh(bpy.context.active_object, mat, split_angle=None)


def make_lathe_x(name, profile_xr, segs, mat, cyclic_profile=False, split_angle=38.0):
    bm = bmesh.new()
    rings = []
    for s in range(segs):
        ang = (s / segs) * math.tau
        ca, sa = math.cos(ang), math.sin(ang)
        rings.append([bm.verts.new((px, pr * ca, pr * sa)) for px, pr in profile_xr])
    n = len(profile_xr)
    for s in range(segs):
        r0 = rings[s]; r1 = rings[(s + 1) % segs]
        for j in range(n - 1):
            bm.faces.new((r0[j], r0[j + 1], r1[j + 1], r1[j]))
        if cyclic_profile:
            bm.faces.new((r0[-1], r0[0], r1[0], r1[-1]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name + "_Mesh")
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    return finish_mesh(obj, mat, split_angle=split_angle)


def join_objects(name, objs, parent=None):
    objs = [o for o in objs if o is not None]
    if not objs:
        return None
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1:
        bpy.ops.object.join()
    res = bpy.context.view_layer.objects.active
    res.name = name
    if parent:
        res.parent = parent
    bpy.ops.object.select_all(action="DESELECT")
    return res


def add_socket(name, loc, parent):
    em = bpy.data.objects.new(name, None)
    em.empty_display_size = 0.10
    em.location = loc
    em.parent = parent
    scene.collection.objects.link(em)
    return em


FRONT_Y, REAR_Y = -0.66, 0.62
FRONT_X, REAR_X = 0.58, 0.63


# 1. FOUR DEEP-DISH 5-SPOKE RACING SLICK WHEELS (sharp concave dish + calipers)
def flat_poly(name, pts, mat, facing_pos_x):
    bm = bmesh.new()
    vs = [bm.verts.new(p) for p in (pts if facing_pos_x else list(reversed(pts)))]
    bm.faces.new(vs)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new(name, me)
    scene.collection.objects.link(o)
    return finish_mesh(o, mat, split_angle=None)


def build_kart_wheel_ai(root, name, center, radius, width, is_right=True):
    """AI LOD wheel: 3-edge tyre, flat yellow stripe annulus, dark dish, five flat spokes, hex hub."""
    hw = width * 0.5
    s = 1.0 if is_right else -1.0
    seg = Q["wheel"]
    parts = [make_lathe_x(name + "_Tire", [(-hw, radius * 0.58), (-hw * 0.8, radius), (hw * 0.8, radius), (hw, radius * 0.58)],
                          seg, M_TIRE, split_angle=55.0),
             make_lathe_x(name + "_Stripe", [(s * hw * 0.80, radius * 0.60), (s * hw * 0.80, radius * 0.52)], seg, M_YELLOW, split_angle=35.0)]
    x = s * hw * 0.40
    ring = lambda r, n, off=0.0: [(x + off, r * math.cos(a), r * math.sin(a)) for a in (k / n * math.tau for k in range(n))]  # noqa: E731
    parts.append(flat_poly(name + "_Dish", ring(radius * 0.53, seg, -s * 0.004), M_TIRE, s > 0))  # dark, so the spokes read
    for i in range(5):
        a = (i / 5.0) * math.tau + 0.15
        ca, sa = math.cos(a), math.sin(a)
        tan = (0.0, -sa, ca)
        p0 = (x, ca * radius * 0.08, sa * radius * 0.08)
        p1 = (x, ca * radius * 0.52, sa * radius * 0.52)
        w = radius * 0.072
        q4 = [(x, p0[1] - tan[1] * w, p0[2] - tan[2] * w), (x, p1[1] - tan[1] * w, p1[2] - tan[2] * w),
              (x, p1[1] + tan[1] * w, p1[2] + tan[2] * w), (x, p0[1] + tan[1] * w, p0[2] + tan[2] * w)]
        parts.append(flat_poly(f"{name}_Spoke_{i}", q4, M_GUNMETAL, s > 0))
    parts.append(flat_poly(name + "_Hub", ring(radius * 0.17, 6, s * 0.003), M_DARK_METAL, s > 0))
    wheel = join_objects(name, parts, parent=root)
    wheel.location = center
    return wheel


def build_kart_wheel(root, name, center, radius, width, is_right=True):
    if Q.get("ai"):
        return build_kart_wheel_ai(root, name, center, radius, width, is_right)
    parts = []
    hw = width * 0.5
    s = 1.0 if is_right else -1.0
    seg = Q["wheel"]
    tire_profile = [
        (-hw * 0.78, radius * 0.58),
        (-hw * 0.98, radius * 0.78),
        (-hw * 0.88, radius * 0.985),
        (-hw * 0.45, radius * 1.005),
        ( hw * 0.45, radius * 1.005),
        ( hw * 0.88, radius * 0.985),
        ( hw * 0.98, radius * 0.78),
        ( hw * 0.78, radius * 0.58),
    ]
    if not Q["detail"]:
        tire_profile = [(-hw * 0.90, radius * 0.56), (-hw * 0.98, radius * 0.80), (-hw * 0.62, radius * 1.0),
                        (hw * 0.62, radius * 1.0), (hw * 0.98, radius * 0.80), (hw * 0.90, radius * 0.56)]
    # the inner bead (closing edge) is hidden by the rim barrel, so the profile stays open
    parts.append(make_lathe_x(name + "_Tire", tire_profile, seg, M_TIRE, cyclic_profile=False, split_angle=55.0))
    if not Q["detail"]:
        # handheld: yellow rim stripe as a flat annulus + dark dish disc instead of torus + barrel
        parts.append(make_lathe_x(name + "_Stripe", [(s * hw * 0.80, radius * 0.60), (s * hw * 0.80, radius * 0.52)], seg, M_YELLOW, split_angle=35.0))
        bm = bmesh.new()
        ring = [bm.verts.new((s * hw * 0.30, radius * 0.53 * math.cos(a), radius * 0.53 * math.sin(a)))
                for a in (k / seg * math.tau for k in range(seg))]
        bm.faces.new(ring if s > 0 else list(reversed(ring)))
        me = bpy.data.meshes.new(name + "_Dish")
        bm.to_mesh(me); bm.free()
        dish = bpy.data.objects.new(name + "_Dish", me)
        scene.collection.objects.link(dish)
        parts.append(finish_mesh(dish, M_GUNMETAL, split_angle=None))

    if Q["detail"]:
        # outer barrel surface (hidden inside the tire) is skipped: lip -> dish -> inner barrel
        rim_profile = [
            ( s * hw * 0.78, radius * 0.58),
            ( s * hw * 0.78, radius * 0.53),
            ( s * hw * 0.02, radius * 0.48),
            (-s * hw * 0.74, radius * 0.52),
        ]
        parts.append(make_lathe_x(name + "_RimBarrel", rim_profile, seg, M_GUNMETAL, cyclic_profile=False, split_angle=35.0))
        parts.append(make_torus((s * hw * 0.79, 0, 0), radius * 0.565, radius * 0.030, Q["torus_major"], Q["torus_minor"],
                                (0, math.pi / 2, 0), M_YELLOW))
    if Q["detail"]:
        parts.append(make_cyl(name + "_Rotor", (-s * hw * 0.16, 0, 0), radius * 0.44, width * 0.06, rot=(0, math.pi / 2, 0), verts=12, mat=M_ROTOR))
    parts.append(make_box(
        name + "_Caliper",
        (s * hw * 0.02, -radius * 0.25, radius * 0.10),
        (width * 0.20, radius * 0.24, radius * 0.34),
        rot=(0.35, 0, 0), mat=M_CALIPER_RED, bevel=0.0
    ))
    for i in range(5):
        ang = (i / 5.0) * math.tau + 0.15
        parts.append(make_box(
            f"{name}_Spoke_{i}",
            (s * hw * 0.34, math.cos(ang) * radius * 0.28, math.sin(ang) * radius * 0.28),
            (width * 0.13, radius * 0.48, radius * 0.145),
            rot=(ang, 0, 0), mat=M_GUNMETAL, bevel=0.0
        ))
    parts.append(make_cyl(name + "_Hub", (s * hw * 0.32, 0, 0), radius * 0.18, width * 0.20, rot=(0, math.pi / 2, 0), verts=10, mat=M_DARK_METAL))
    if Q["detail"]:
        parts.append(make_cyl(name + "_Cap", (s * hw * 0.44, 0, 0), radius * 0.085, 0.024, rot=(0, math.pi / 2, 0), verts=8, mat=M_CHROME))
    wheel = join_objects(name, parts, parent=root)
    wheel.location = center
    return wheel


def make_mudguard_arc(name, cy, cz, r, a0_deg, a1_deg, half_w=0.068, thick=0.014, steps=7):
    steps = max(3, int(round(steps * Q["mud"])))
    bm = bmesh.new()
    rows = []
    for i in range(steps + 1):
        a = math.radians(a0_deg + (a1_deg - a0_deg) * (i / steps))
        ny, nz = -math.cos(a), math.sin(a)
        py, pz = cy + ny * r, cz + nz * r
        rows.append([
            bm.verts.new((-half_w, py - ny * 0.012, pz - nz * 0.012)),
            bm.verts.new((0.0,     py + ny * 0.010, pz + nz * 0.010)),
            bm.verts.new(( half_w, py - ny * 0.012, pz - nz * 0.012)),
        ])
    for i in range(steps):
        for j in range(2):
            bm.faces.new((rows[i][j], rows[i][j + 1], rows[i + 1][j + 1], rows[i + 1][j]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name + "_Mesh")
    bm.to_mesh(mesh); bm.free()
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    sol = obj.modifiers.new("Solidify", "SOLIDIFY")
    sol.thickness = thick
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.modifier_apply(modifier=sol.name)
    return finish_mesh(obj, M_YELLOW, split_angle=45.0)


def build_nitro_cannon(name, loc, rot):
    cp = []
    cp.append(make_cyl(name + "_Blue", (-0.18, 0, 0), 0.080, 0.16, rot=(0, math.pi / 2, 0), verts=12, mat=M_NITRO_BLUE))
    if Q["detail"]:
        cp.append(make_sphere(name + "_Cap", (-0.26, 0, 0), 0.080, scale=(0.65, 1.0, 1.0), segs=10, rings=5, mat=M_NITRO_BLUE))
    cp.append(make_cyl(name + "_Chrome", (0.04, 0, 0), 0.094, 0.30, rot=(0, math.pi / 2, 0), verts=12, mat=M_CHROME))
    for bx in ((0.12,) if Q["detail"] else ()):
        cp.append(make_cyl(f"{name}_Band_{bx}", (bx, 0, 0), 0.100, 0.024, rot=(0, math.pi / 2, 0), verts=12, mat=M_CHARCOAL))
    noz_prof = [(0.18, 0.094), (0.28, 0.078), (0.29, 0.068), (0.22, 0.056), (0.22, 0.005)]
    if not Q["detail"]:
        noz_prof = [(0.18, 0.094), (0.29, 0.072), (0.22, 0.04)]
    cp.append(make_lathe_x(name + "_Nozzle", noz_prof, Q["nozzle"], M_DARK_METAL, cyclic_profile=False, split_angle=35.0))
    cp.append(make_cyl(name + "_CoreGlow", (0.23, 0, 0), 0.052, 0.025, rot=(0, math.pi / 2, 0), verts=10, mat=M_CYAN_GLOW))
    obj = join_objects(name, cp)
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    obj.select_set(False)
    obj.location = loc
    obj.rotation_euler = rot
    return obj


def sculpted_sidepod(side):
    """Long taper, a shoulder carrying the paint, and a slightly tucked rocker."""
    silhouette = (
        (-0.38, 0.392, 0.482, 0.25),
        (-0.24, 0.346, 0.565, 0.33),
        ( 0.09, 0.347, 0.607, 0.365),
        ( 0.29, 0.377, 0.588, 0.334),
        ( 0.39, 0.417, 0.517, 0.252),
    )
    if Q.get("ai"):
        silhouette = silhouette[::2]
    elif not Q["detail"]:
        silhouette = (silhouette[0], *silhouette[2:])
    rings = [
        [(side*x, y, z) for x, z in (
            (inner, 0.185), (outer - 0.035, 0.169), (outer, 0.234),
            (outer - 0.028, top - 0.026), (outer - 0.08, top), (inner, top - 0.019),
        )]
        for y, inner, outer, top in silhouette
    ]
    fairing = L.loft(f"Side_Fairing_{side}", rings, M_YELLOW, split=None)
    fairing.data.materials.append(M_FAIRING)
    for face in fairing.data.polygons:
        if face.center.z < 0.216:
            face.material_index = 1
    return L.finish(fairing, split=43)


def race_nose():
    rings = [
        [(-width, y, 0.187), (width, y, 0.187), (width, y, crown - 0.046),
         (width * 0.63, y, crown), (-width * 0.63, y, crown), (-width, y, crown - 0.046)]
        for y, width, crown in (
            (-1.055, 0.315, 0.270), (-0.935, 0.390, 0.326),
            (-0.806, 0.32, 0.374), (-0.702, 0.20, 0.353),
        )
    ]
    return L.loft("Race_Nose", rings, M_YELLOW, split=41)


def tail_fairing():
    # Rear lens and panel sit above the tank, with the pipes and fenders clear.
    tail = []
    for side in (-1, 1):
        shell = [(side * x, y, z) for x, y, z in (
            (0.13, 0.866, 0.53), (0.35, 0.850, 0.53), (0.42, 0.773, 0.60),
            (0.367, 0.742, 0.724), (0.137, 0.824, 0.704),
        )]
        tail.append(L.prism(f"Tail_Cowling_{side}", shell, (0, 0.048, 0), M_YELLOW, split=36))
        tail.append(L.prism(f"Tail_Light_{side}", [
            (side * 0.147, 0.918, 0.565), (side * 0.303, 0.908, 0.565),
            (side * 0.354, 0.895, 0.630), (side * 0.147, 0.918, 0.630),
        ], (0, -0.034, 0), M_TAIL_RED, split=36))
    if not Q.get("ai"):
        tail.append(L.prism("Plate_Recess", [
            (-0.143, 0.912, 0.553), (0.143, 0.912, 0.553), (0.143, 0.912, 0.699), (-0.143, 0.912, 0.699),
        ], (0, -0.06, 0), M_CHARCOAL, split=36))
        tail.append(L.uv_quad("Plate_199_Rear", [
            (0.128, 0.920, 0.555), (-0.128, 0.920, 0.555),
            (-0.128, 0.920, 0.692), (0.128, 0.920, 0.692),
        ], M_PLATE_199))
    return tail


def build_model():
    root = bpy.data.objects.new("OFO199_Root", None)
    scene.collection.objects.link(root)

    # Standardized empty sockets for upgrade parts, driver & exhaust FX
    add_socket("socket_engine",  (0.0,  0.42, 0.56), root)
    add_socket("socket_exhaust", (0.0,  0.86, 0.44), root)
    add_socket("socket_wing",    (0.0,  0.78, 0.84), root)
    add_socket("socket_driver",  (0.0,  0.22, 1.04), root)
    add_socket("socket_fx_l",    (-0.34, 0.96, 0.68), root)
    add_socket("socket_fx_r",    ( 0.34, 0.96, 0.68), root)

    build_kart_wheel(root, "Wheel_FL", (-FRONT_X, FRONT_Y, 0.28), 0.28, 0.24, is_right=False)
    build_kart_wheel(root, "Wheel_FR", ( FRONT_X, FRONT_Y, 0.28), 0.28, 0.24, is_right=True)
    build_kart_wheel(root, "Wheel_RL", (-REAR_X,  REAR_Y,  0.36), 0.36, 0.37, is_right=False)
    build_kart_wheel(root, "Wheel_RR", ( REAR_X,  REAR_Y,  0.36), 0.36, 0.37, is_right=True)

    # 2. KART LOWER SUBFRAME, FRONT SPLITTER & SCULPTED SIDEPODS
    chassis_parts = []
    for side in (-1.0, 1.0):
        chassis_parts.append(make_tube_curve(f"Rail_{side}", [(side * 0.33, -0.92, 0.16), (side * 0.37, -0.52, 0.16), (side * 0.35, 0.56, 0.16), (side * 0.39, 0.88, 0.20)], 0.025, M_CHARCOAL, res_u=4, bevel_res=1))
        chassis_parts.append(make_tube_curve(f"FrontBar_{side}", [(side * 0.24, -0.96, 0.25), (side * 0.33, -0.78, 0.23), (side * 0.28, -0.45, 0.21)], 0.020, M_CHARCOAL, res_u=3, bevel_res=1))
        if Q["detail"]:
            chassis_parts.append(make_tube_curve(f"TieRod_{side}", [(side * 0.16, -0.66, 0.26), (side * 0.46, -0.66, 0.28)], 0.015, M_CHROME, res_u=1, bevel_res=0))
        if Q["detail"]:
            chassis_parts.append(make_tube_curve(f"LowArm_{side}", [(side * 0.26, -0.58, 0.17), (side * 0.46, -0.66, 0.22)], 0.017, M_DARK_METAL, res_u=1, bevel_res=0))

    if not Q.get("ai"):
        chassis_parts.append(make_cyl("Front_Axle", (0, FRONT_Y, 0.24), 0.021, FRONT_X * 1.82, rot=(0, math.pi / 2, 0), verts=8, mat=M_DARK_METAL))
        chassis_parts.append(make_cyl("Rear_Axle",  (0, REAR_Y,  0.34), 0.029, REAR_X * 1.86,  rot=(0, math.pi / 2, 0), verts=8, mat=M_DARK_METAL))
    chassis_parts.append(make_tube_curve("Rear_Hoop", [(-0.46, 0.72, 0.22), (-0.42, 0.96, 0.22), (0.0, 1.00, 0.22), (0.42, 0.96, 0.22), (0.46, 0.72, 0.22)], 0.025, M_CHARCOAL, res_u=4, bevel_res=1))
    chassis_parts.append(make_box("Floor_Pan", (0, 0.0, 0.145), (0.64, 1.24, 0.032), mat=M_CHARCOAL, bevel=0.0))
    chassis_parts.append(make_box("Front_Splitter", (0, -0.96, 0.125), (1.06, 0.22, 0.052), mat=M_CHARCOAL, bevel=0.012))
    chassis_parts.append(race_nose())
    if not Q.get("ai"):
        for side in (-1, 1):
            slit = [(side * x, -1.059, z)
                    for x, z in ((0.043, 0.212), (0.277, 0.212), (0.252, 0.234), (0.069, 0.234))]
            if side < 0:
                slit.reverse()
            chassis_parts.append(L.ngon(f"Front_Intake_{side}", slit, M_VENT))
    for side in (-1.0, 1.0):
        chassis_parts.append(sculpted_sidepod(side))
        if not Q.get("ai"):
            details = [
                (M_VENT, ((-0.18, 0.617, 0.223), (0.068, 0.615, 0.223), (0.158, 0.612, 0.283), (-0.155, 0.610, 0.283))),
                (M_STRIPE, ((0.13, 0.615, 0.222), (0.158, 0.613, 0.222), (0.246, 0.606, 0.284), (0.211, 0.610, 0.284))),
            ]
            for i, (material, points) in enumerate(details):
                verts = [(side * x, y, z) for y, x, z in points]
                chassis_parts.append(flat_poly(f"Fairing_Accent_{side}_{i}", verts, material, side > 0))
    join_objects("Chassis_Kart", chassis_parts, parent=root)

    # 3. ICONIC YELLOW OFO SHARED-BIKE FRAME, FORKS, MUDGUARDS, LOCK & PEDALS
    bike_parts = []
    bike_parts.append(make_tube_curve("Headtube", [(0, -0.50, 0.72), (0, -0.39, 1.04)], 0.039, M_YELLOW, res_u=2, bevel_res=2))
    bike_parts.append(make_tube_curve("Downtube_Main",  [(0, -0.45, 0.86), (0, -0.34, 0.58), (0, -0.14, 0.34), (0, 0.14, 0.32)], 0.037, M_YELLOW, res_u=6, bevel_res=2))
    bike_parts.append(make_tube_curve("Downtube_Upper", [(0, -0.43, 0.94), (0, -0.28, 0.64), (0, -0.06, 0.44), (0, 0.18, 0.45)], 0.023, M_YELLOW, res_u=6, bevel_res=1))
    bike_parts.append(make_tube_curve("Seattube",       [(0,  0.14, 0.30), (0,  0.21, 0.64), (0,  0.26, 0.86)], 0.033, M_YELLOW, res_u=3, bevel_res=2))
    bike_parts.append(make_box("Fork_Crown", (0, -0.51, 0.71), (0.14, 0.06, 0.045), rot=(0.3, 0, 0), mat=M_YELLOW, bevel=0.0))
    for side in (-1.0, 1.0):
        bike_parts.append(make_tube_curve(f"FrontFork_{side}", [(side * 0.05, -0.51, 0.71), (side * 0.12, -0.57, 0.52), (side * 0.16, -0.66, 0.27)], 0.021, M_YELLOW, res_u=4, bevel_res=1))
        if not Q.get("ai"):
            bike_parts.append(make_tube_curve(f"Seatstay_{side}",  [(side * 0.04,  0.24, 0.76), (side * 0.09,  0.46, 0.56), (side * 0.10,  0.62, 0.35)], 0.018, M_YELLOW, res_u=3, bevel_res=1))
        if Q["detail"]:
            bike_parts.append(make_tube_curve(f"Chainstay_{side}", [(side * 0.05,  0.14, 0.32), (side * 0.09,  0.38, 0.32), (side * 0.10,  0.62, 0.35)], 0.019, M_YELLOW, res_u=3, bevel_res=1))

    bike_parts.append(make_mudguard_arc("Front_Mudguard", -0.62, 0.34, 0.32, 48, 108, steps=6))
    bike_parts.append(make_mudguard_arc("Rear_Mudguard",   0.62, 0.36, 0.335, 22, 168, steps=8))
    bike_parts.append(make_box("ComboLock_Body",   (0, 0.40, 0.67), (0.21, 0.13, 0.068), rot=(-0.48, 0, 0), mat=M_YELLOW, bevel=0.008))
    if not Q.get("ai"):
        bike_parts.append(make_box("ComboLock_Keypad", (0, 0.40, 0.705), (0.13, 0.068, 0.018), rot=(-0.48, 0, 0), mat=M_CHARCOAL, bevel=0.0))
        bike_parts.append(make_cyl("BB_Shell",  (0, 0.14, 0.31), 0.046, 0.14, rot=(0, math.pi / 2, 0), verts=10, mat=M_YELLOW))
        bike_parts.append(make_cyl("Chainring", (0.075, 0.14, 0.31), 0.112, 0.016, rot=(0, math.pi / 2, 0), verts=12, mat=M_CHARCOAL))
    if Q["detail"]:
        bike_parts.append(make_box("Chain_Up",  (0.075, 0.38, 0.385), (0.014, 0.48, 0.016), rot=(-0.08, 0, 0), mat=M_DARK_METAL, bevel=0.0))
        bike_parts.append(make_box("Chain_Lo",  (0.075, 0.38, 0.245), (0.014, 0.48, 0.016), rot=( 0.08, 0, 0), mat=M_DARK_METAL, bevel=0.0))
    if Q["detail"]:
        bike_parts.append(make_box("Crank_R",   ( 0.105, 0.21, 0.31), (0.02, 0.17, 0.026), mat=M_CHARCOAL, bevel=0.0))
        bike_parts.append(make_box("Pedal_R",   ( 0.175, 0.29, 0.31), (0.11, 0.082, 0.024), mat=M_TIRE, bevel=0.0))
        bike_parts.append(make_box("Crank_L",   (-0.105, 0.07, 0.31), (0.02, 0.17, 0.026), mat=M_CHARCOAL, bevel=0.0))
        bike_parts.append(make_box("Pedal_L",   (-0.175, -0.01, 0.31), (0.11, 0.082, 0.024), mat=M_TIRE, bevel=0.0))
    join_objects("Frame_OFO_Bike", bike_parts, parent=root)

    # 4. NARROW SPOKED BICYCLE REAR WHEEL TUCKED INSIDE MUDGUARD
    t1, m1, t2, m2 = Q["bike_torus"]
    iw_parts = [make_torus((0, REAR_Y, 0.36), 0.285, 0.032, t1, m1, (0, math.pi / 2, 0), M_TIRE)]
    if not Q.get("ai"):
        iw_parts.append(make_torus((0, REAR_Y, 0.36), 0.255, 0.013, t2, m2, (0, math.pi / 2, 0), M_CHROME))
    for i in range(3 if Q["detail"] else 0):
        ang = (i / 3.0) * math.pi  # three full-diameter spokes read as six
        iw_parts.append(make_cyl(f"BikeSpoke_{i}", (0, REAR_Y, 0.36), 0.005, 0.50, rot=(ang + math.pi / 2, 0, 0), verts=4, mat=M_CHROME, caps=False))
    join_objects("Wheel_Bike_Rear", iw_parts, parent=root)

    # 5. SWEPT-BACK CITY HANDLEBAR (grips meet the shared driver's hands), BRASS BELL, HEADLIGHT & SADDLE
    cockpit_parts = []
    cockpit_parts.append(make_tube_curve("Stem", [(0, -0.39, 1.02), (0, -0.34, 1.18)], 0.023, M_DARK_METAL, res_u=1, bevel_res=1))
    if not Q.get("ai"):
        cockpit_parts.append(make_cyl("Stem_Clamp", (0, -0.34, 1.19), 0.033, 0.072, rot=(0, math.pi / 2, 0), verts=10, mat=M_CHARCOAL))
    cockpit_parts.append(make_tube_curve(
        "Handlebar",
        [(-0.17, -0.02, 1.29), (-0.21, -0.14, 1.31), (-0.17, -0.30, 1.27), (0.0, -0.345, 1.19),
         ( 0.17, -0.30, 1.27), ( 0.21, -0.14, 1.31), ( 0.17, -0.02, 1.29)],
        0.016, M_DARK_METAL, res_u=5, bevel_res=1
    ))
    for side in (-1.0, 1.0):
        cockpit_parts.append(make_tube_curve(f"Grip_{side}", [(side * 0.205, -0.125, 1.307), (side * 0.165, -0.005, 1.288)], 0.024, M_TIRE, res_u=1, bevel_res=1))
        if Q["detail"]:
            cockpit_parts.append(make_tube_curve(f"Brake_{side}", [(side * 0.20, -0.19, 1.29), (side * 0.26, -0.10, 1.25)], 0.0085, M_CHARCOAL, res_u=1, bevel_res=0))
    if Q["detail"]:
        cockpit_parts.append(make_cyl("Bell_Base", (0.13, -0.315, 1.262), 0.031, 0.016, verts=10, mat=M_CHARCOAL))
    if not Q.get("ai"):
        cockpit_parts.append(make_sphere("Bell_Dome", (0.13, -0.315, 1.282), 0.035, scale=(1.0, 1.0, 0.72), segs=10, rings=6, mat=M_BRASS))
    if Q["detail"]:
        cockpit_parts.append(make_cyl("HL_Mount", (0, -0.45, 1.02), 0.015, 0.085, rot=(math.pi / 2, 0, 0), verts=6, mat=M_CHARCOAL))
    cockpit_parts.append(make_cyl("HL_Housing", (0, -0.50, 1.04), 0.066, 0.090, rot=(math.pi / 2, 0, 0), verts=12, mat=M_YELLOW))
    if Q["detail"]:
        cockpit_parts.append(make_torus((0, -0.548, 1.04), 0.066, 0.011, 10, 3, (math.pi / 2, 0, 0), M_CHROME))
    cockpit_parts.append(make_sphere("HL_Lens", (0, -0.552, 1.04), 0.058, scale=(1.0, 0.32, 1.0), segs=10, rings=6, mat=M_HEADLIGHT))
    cockpit_parts.append(make_tube_curve("Seatpost", [(0, 0.25, 0.84), (0, 0.29, 1.02)], 0.021, M_CHROME, res_u=1, bevel_res=1))
    if Q["detail"]:
        cockpit_parts.append(make_cyl("Seat_Clamp", (0, 0.255, 0.865), 0.040, 0.034, rot=(0.24, 0, 0), verts=8, mat=M_CHARCOAL))
    cockpit_parts.append(make_sphere("Saddle_Rear", (0, 0.34, 1.07), 0.142, scale=(1.15, 0.94, 0.42), segs=12, rings=6, mat=M_SADDLE))
    if not Q.get("ai"):
        cockpit_parts.append(make_sphere("Saddle_Nose", (0, 0.20, 1.055), 0.074, scale=(0.82, 1.62, 0.44), segs=10, rings=6, mat=M_SADDLE))
    for side in ((-1.0, 1.0) if Q["detail"] else ()):
        cockpit_parts.append(make_cyl(f"SaddleSpring_{side}", (side * 0.075, 0.36, 1.00), 0.025, 0.072, verts=6, mat=M_CHROME))
    if not Q.get("ai"):
        for side in (-1.0, 1.0):
            cockpit_parts.append(make_tube_curve(f"Footrest_Brace_{side}", [
                (side * 0.025, 0.14, 0.65), (side * 0.071, -0.015, 0.777),
            ], 0.012, M_DARK_METAL, res_u=1, bevel_res=0))
            cockpit_parts.append(make_box(f"Footrest_Pad_{side}", (side * 0.087, -0.052, 0.781),
                                          (0.115, 0.145, 0.025), mat=M_VENT, bevel=0.007))
    join_objects("Handlebars_Cockpit", cockpit_parts, parent=root)

    # 6. RECTANGULAR WIRE BASKET + CRISP UV "199" PLATE + BOBA + SCALLIONS
    basket_parts = []
    BY_BACK = -0.52
    BZ_BOT, BZ_TOP = 0.68, 0.96

    def basket_rect_pts(frac, c=0.032 if Q["detail"] else 0.0):
        flare = 1.0 + frac * 0.14
        z = BZ_BOT + (BZ_TOP - BZ_BOT) * frac
        xh = 0.21 * flare
        yb = BY_BACK
        yf = BY_BACK - (0.275 + frac * 0.048)
        if c == 0.0:
            return [(-xh,yb,z),(xh,yb,z),(xh,yf,z),(-xh,yf,z)], xh, yb, yf, z
        return [(-xh+c,yb,z),(xh-c,yb,z),(xh,yb-c,z),(xh,yf+c,z),(xh-c,yf,z),(-xh+c,yf,z),(-xh,yf+c,z),(-xh,yb-c,z)], xh, yb, yf, z

    hoops = [(0.0, 0.0085), (0.34, 0.006), (0.68, 0.006), (1.0, 0.011)] if Q["detail"] else [(0.0, 0.0085), (1.0, 0.011)]
    for frac, rw in hoops:
        pts, _, _, _, _ = basket_rect_pts(frac)
        basket_parts.append(make_tube_curve(f"BHoop_{frac}", pts, rw, M_CHARCOAL, res_u=1, bevel_res=0, cyclic=True, poly=True))
    _, x0, yb0, yf0, z0 = basket_rect_pts(0.0)
    _, x1, yb1, yf1, z1 = basket_rect_pts(1.0)
    for t in ((-0.80, -0.40, 0.0, 0.40, 0.80) if Q["detail"] else (-0.70, 0.0, 0.70)):
        basket_parts.append(make_tube_curve(f"BVF_{t}", [(t*x0,yf0,z0),(t*x1,yf1,z1)], 0.0055, M_CHARCOAL, res_u=1, bevel_res=0, poly=True))
        basket_parts.append(make_tube_curve(f"BVB_{t}", [(t*x0,yb0,z0),(t*x1,yb1,z1)], 0.0055, M_CHARCOAL, res_u=1, bevel_res=0, poly=True))
    for side in (-1.0, 1.0):
        for j in ((0.20, 0.55, 0.85) if Q["detail"] else (0.5,)):
            basket_parts.append(make_tube_curve(f"BVS_{side}_{j}", [(side*x0,yb0+(yf0-yb0)*j,z0),(side*x1,yb1+(yf1-yb1)*j,z1)], 0.0055, M_CHARCOAL, res_u=1, bevel_res=0, poly=True))
        basket_parts.append(make_tube_curve(f"BStrut_{side}", [(side*0.12,-0.68,z0),(side*0.05,-0.50,0.72)], 0.0085, M_CHARCOAL, res_u=1, bevel_res=0, poly=True))
    for i in ((-1, 0, 1) if Q["detail"] else (0,)):
        basket_parts.append(make_tube_curve(f"BFloor_{i}", [(i*0.11,yb0,z0),(i*0.11,yf0,z0)], 0.0055, M_CHARCOAL, res_u=1, bevel_res=0, poly=True))

    # UV-mapped 199 plate
    PW, PH, d_half = 0.30, 0.20, 0.006
    bm = bmesh.new()
    vf = [bm.verts.new((-PW/2,-d_half,-PH/2)), bm.verts.new((PW/2,-d_half,-PH/2)), bm.verts.new((PW/2,-d_half,PH/2)), bm.verts.new((-PW/2,-d_half,PH/2))]
    vb = [bm.verts.new((-PW/2, d_half,-PH/2)), bm.verts.new((PW/2, d_half,-PH/2)), bm.verts.new((PW/2, d_half,PH/2)), bm.verts.new((-PW/2, d_half,PH/2))]
    f_front = bm.faces.new((vf[0], vf[1], vf[2], vf[3]))
    bm.faces.new((vb[3], vb[2], vb[1], vb[0]))
    for i in range(4):
        ni = (i + 1) % 4
        bm.faces.new((vf[i], vb[i], vb[ni], vf[ni]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    uv_lay = bm.loops.layers.uv.new("UVMap")
    for loop, uv in zip(f_front.loops, [(0.0,0.0),(1.0,0.0),(1.0,1.0),(0.0,1.0)]):
        loop[uv_lay].uv = uv
    for f in bm.faces:
        if f is not f_front:
            for loop in f.loops:
                loop[uv_lay].uv = (0.02, 0.02)
    plate_mesh = bpy.data.meshes.new("Plate199_Mesh")
    bm.to_mesh(plate_mesh); bm.free()
    plate_obj = bpy.data.objects.new("Plate_199", plate_mesh)
    scene.collection.objects.link(plate_obj)
    plate_obj.location = (0, yf1 + 0.005, 0.815)
    plate_obj.rotation_euler = (math.radians(-8), 0, 0)
    finish_mesh(plate_obj, M_PLATE_199, split_angle=35.0)
    basket_parts.append(plate_obj)

    # Boba Cup + Pearls + Lid + Straw + 3 Scallions
    CUP_X, CUP_Y = -0.015, -0.68
    bpy.ops.mesh.primitive_cone_add(vertices=qv(12, "cyl"), radius1=0.060, radius2=0.082, depth=0.25, location=(CUP_X, CUP_Y, 0.815))
    basket_parts.append(finish_mesh(bpy.context.active_object, M_BOBA_CUP, split_angle=45.0))
    for i in range(4 if Q["detail"] else 0):
        a = (i / 4.0) * math.tau + 0.4
        basket_parts.append(make_sphere(f"Pearl_{i}", (CUP_X + math.cos(a)*0.055, CUP_Y + math.sin(a)*0.055, 0.72 + (i % 2)*0.022), 0.015, segs=6, rings=4, mat=M_BOBA_PEARL))
    if not Q.get("ai"):
        basket_parts.append(make_cyl("Boba_Rim", (CUP_X, CUP_Y, 0.945), 0.088, 0.016, verts=12, mat=M_BOBA_LID))
    basket_parts.append(make_sphere("Boba_Dome", (CUP_X, CUP_Y, 0.95), 0.080, scale=(1.0, 1.0, 0.50), segs=10, rings=5, mat=M_BOBA_LID))
    if not Q.get("ai"):
        basket_parts.append(make_cyl("Boba_Straw", (CUP_X - 0.01, CUP_Y - 0.01, 1.04), 0.011, 0.16, rot=(0.12, -0.15, 0), verts=6, mat=M_STRAW))
    for i, (ox, oy, dx, dy) in enumerate([(-0.11, -0.66, -0.10, -0.05), (-0.135, -0.70, -0.14, -0.03), (-0.09, -0.72, -0.07, -0.06)]):
        if not Q.get("ai"):
            basket_parts.append(make_tube_curve(f"ScallW_{i}", [(ox + 0.04, oy, 0.73), (ox, oy - 0.015, 0.84)], 0.014, M_SCALLION_W, res_u=1, bevel_res=0))
        basket_parts.append(make_tube_curve(f"ScallG_{i}", [(ox, oy - 0.015, 0.83), (ox + dx*0.6, oy + dy*0.6, 0.98), (ox + dx, oy + dy, 1.08)], 0.013, M_SCALLION_G, res_u=3, bevel_res=0))
    join_objects("Basket_Props", basket_parts, parent=root)

    # 7. REAR RACK + CARBON MINI SPOILER + CYAN N2O TANK + TWIN RECESSED NITRO CANNONS
    mod_parts = []
    rack_pts = [(-0.16, 0.42, 0.80), (0.16, 0.42, 0.80), (0.16, 0.85, 0.80), (-0.16, 0.85, 0.80)]
    mod_parts.append(make_tube_curve("Rack_Loop", rack_pts, 0.009, M_CHARCOAL, res_u=1, bevel_res=0, cyclic=True, poly=True))
    for rx in ((0.0,) if Q["detail"] else ()):
        mod_parts.append(make_tube_curve(f"RackBar_{rx}", [(rx, 0.42, 0.80), (rx, 0.85, 0.80)], 0.007, M_CHARCOAL, res_u=1, bevel_res=0, poly=True))
    for side in (-1.0, 1.0):
        mod_parts.append(make_tube_curve(f"RackLeg_{side}", [(side*0.14, 0.78, 0.80), (side*0.12, 0.64, 0.36)], 0.009, M_CHARCOAL, res_u=1, bevel_res=0, poly=True))
    mod_parts.extend(tail_fairing())

    for side in (-1.0, 1.0):
        mod_parts.append(make_box(f"WingStrut_{side}", (side*0.13, 0.76, 0.88), (0.018, 0.065, 0.15), rot=(0.25, 0, 0), mat=M_DARK_METAL, bevel=0.0))
    mod_parts.append(make_box("Wing_Blade", (0, 0.79, 0.96), (0.58, 0.16, 0.020), rot=(-0.22, 0, 0), mat=M_CARBON, bevel=0.004))
    for side in (-1.0, 1.0):
        mod_parts.append(make_box(f"WingEnd_{side}", (side*0.295, 0.79, 0.97), (0.018, 0.20, 0.105), rot=(-0.14, 0, 0), mat=M_CARBON, bevel=0.0))

    mod_parts.append(make_cyl("N2O_Tank", (0, 0.94, 0.34), 0.086, 0.42, rot=(0, math.pi / 2, 0), verts=12, mat=M_NITRO_BLUE))
    for side in (-1.0, 1.0):
        if Q["detail"]:
            mod_parts.append(make_sphere(f"N2O_Cap_{side}",   (side*0.21, 0.94, 0.34), 0.086, scale=(0.65, 1.0, 1.0), segs=10, rings=5, mat=M_NITRO_BLUE))
        if False:
            mod_parts.append(make_cyl(f"N2O_Strap_{side}",    (side*0.11, 0.94, 0.34), 0.092, 0.024, rot=(0, math.pi / 2, 0), verts=12, mat=M_CHROME))

    for side in (-1.0, 1.0):
        mod_parts.append(build_nitro_cannon(
            f"NitroCannon_{side}",
            (side * 0.255, 0.73, 0.56),
            (0.0, math.radians(-28), math.radians(90) - side * math.radians(10))
        ))
    join_objects("Mod_Nitro_And_Wing", mod_parts, parent=root)
    return root


def count_tris():
    t = 0
    for obj in bpy.data.objects:
        if obj.type == "MESH":
            obj.data.calc_loop_triangles()
            t += len(obj.data.loop_triangles)
    return t


def export(path):
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        use_selection=False,
        export_apply=True,
        export_texcoords=True,
        export_normals=True,
        export_materials="EXPORT",
        export_image_format="AUTO"
    )


def clear_objects():
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)
    for coll in (bpy.data.meshes, bpy.data.curves):
        for d in list(coll):
            if d.users == 0:
                coll.remove(d)


for q, path in ((HI, GLB_PATH), (LITE, LITE_PATH), (AI, AI_PATH)):
    Q = q
    clear_objects()
    build_model()
    tris = count_tris()
    export(path)
    print(f"=== OFO-199 {os.path.basename(path)}: {tris} triangles ({os.path.getsize(path) / 1024:.1f} KB) ===")
    for o in sorted([o for o in bpy.data.objects if o.type == "MESH"], key=lambda o: o.name):
        o.data.calc_loop_triangles()
        print(f"      {o.name:22s} {len(o.data.loop_triangles):5d}")
