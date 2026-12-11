import bpy
import bmesh
import math
import os
import sys
from mathutils import Vector

# Usage: blender -b -P scripts/blender/build_tofu86.py -- <out_glb> [render_dir]
argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
GLB_PATH = argv[0] if len(argv) >= 1 else "assets/vehicles/tofu86/body.glb"
RENDER_DIR = argv[1] if len(argv) >= 2 else ""
os.makedirs(os.path.dirname(os.path.abspath(GLB_PATH)), exist_ok=True)

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

# Coordinate convention: -Y = Forward (-> +Z in glTF), +X = Right, +Z = Up (Z=0 ground)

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
        bsdf.inputs["Coat Roughness"].default_value = 0.12
    if emission is not None:
        bsdf.inputs["Emission Color"].default_value = (*emission, 1.0)
        bsdf.inputs["Emission Strength"].default_value = emission_strength
    if alpha < 1.0:
        bsdf.inputs["Alpha"].default_value = alpha
        if hasattr(mat, "blend_method"):
            mat.blend_method = "BLEND"
    return mat

# Standardized paintable primary material name: Mat_PaintPrimary (Panda White)
M_WHITE       = make_mat("Mat_PaintPrimary", (0.93, 0.94, 0.96), metallic=0.08, roughness=0.22, coat=0.55)
M_BLACK_TRIM  = make_mat("Panda_Black_Trim", (0.06, 0.07, 0.085), metallic=0.18, roughness=0.42)
M_CARBON      = make_mat("Carbon_Hood",      (0.09, 0.10, 0.12), metallic=0.32, roughness=0.30, coat=0.35)
M_INTERIOR    = make_mat("Cockpit_Dark",     (0.08, 0.09, 0.11), metallic=0.08, roughness=0.55)
M_GLASS       = make_mat("Windshield_Glass", (0.12, 0.22, 0.34), metallic=0.25, roughness=0.08, alpha=0.45)
M_TIRE        = make_mat("Tire_Rubber",      (0.04, 0.045, 0.052), metallic=0.02, roughness=0.80)
M_GUNMETAL    = make_mat("Rim_Gunmetal",     (0.24, 0.27, 0.32), metallic=0.82, roughness=0.26)
M_GOLD_RIM    = make_mat("Rim_Gold_Stripe",  (0.92, 0.70, 0.16), metallic=0.88, roughness=0.22)
M_CALIPER_RED = make_mat("Caliper_Red",      (0.86, 0.09, 0.07), metallic=0.35, roughness=0.25)
M_ROTOR       = make_mat("Brake_Rotor",      (0.56, 0.60, 0.64), metallic=0.88, roughness=0.25)
M_CHROME      = make_mat("Brushed_Chrome",   (0.80, 0.84, 0.88), metallic=0.92, roughness=0.18)
M_HEADLIGHT   = make_mat("Popup_LED",        (1.00, 0.95, 0.80), metallic=0.0,  roughness=0.10, emission=(1.0, 0.93, 0.72), emission_strength=4.2)
M_AMBER_LED   = make_mat("Amber_Signal",     (1.00, 0.56, 0.06), metallic=0.0,  roughness=0.15, emission=(1.0, 0.52, 0.04), emission_strength=3.0)
M_TAIL_RED    = make_mat("Tail_Red_Glow",    (0.95, 0.08, 0.06), metallic=0.1,  roughness=0.18, emission=(0.95, 0.10, 0.05), emission_strength=3.2)
M_CUP_WHITE   = make_mat("Water_Cup",        (0.95, 0.96, 0.98), metallic=0.0,  roughness=0.35)
M_WATER_BLUE  = make_mat("Cup_Water",        (0.16, 0.76, 0.98), metallic=0.1,  roughness=0.08, emission=(0.14, 0.68, 0.95), emission_strength=1.4)
M_EXHAUST_GLOW= make_mat("Nitro_AmberCyan",  (0.42, 0.86, 1.00), metallic=0.0,  roughness=0.08, emission=(0.45, 0.88, 1.0), emission_strength=5.2)

# Packed crisp UV decal texture for side door ("TOFU 86") + rear plate ("86-239")
def make_decal_material():
    # Atlas: top half = Door Panda Stripe + bold TOFU-86 kanji-style emblem; bottom half = rear plate "86-239"
    W, H = 256, 256
    img = bpy.data.images.new("Tofu86_Decals", width=W, height=H, alpha=False)
    px = [0.0] * (W * H * 4)
    def sp(x, y, r, g, b):
        if 0 <= x < W and 0 <= y < H:
            i = (y * W + x) * 4
            px[i] = r; px[i+1] = g; px[i+2] = b; px[i+3] = 1.0
    def rect(x0, y0, x1, y1, r, g, b):
        for yy in range(int(y0), int(y1)):
            for xx in range(int(x0), int(x1)):
                sp(xx, yy, r, g, b)
    # Fill white background
    rect(0, 0, W, H, 0.94, 0.95, 0.96)
    # Bottom half (y = 0..127): Rear license plate "86-239" with dark frame & green border
    rect(0, 0, W, 128, 0.94, 0.95, 0.93)
    rect(0, 0, W, 10, 0.12, 0.42, 0.24)
    rect(0, 118, W, 128, 0.12, 0.42, 0.24)
    rect(0, 0, 10, 128, 0.12, 0.42, 0.24)
    rect(W-10, 0, W, 128, 0.12, 0.42, 0.24)
    # 7-seg crisp digit renderer for "86-239"
    SEGS = {
        "8": [1,1,1,1,1,1,1], "6": [1,0,1,1,1,1,1], "2": [1,1,0,1,1,0,1],
        "3": [1,1,1,1,0,0,1], "9": [1,1,1,1,0,1,1], "-": [0,0,0,0,0,0,1],
    }
    def draw_dig(ch, ox, oy, dw=26, dh=64, t=7, col=(0.08, 0.26, 0.16)):
        s = SEGS[ch]
        if s[0]: rect(ox, oy+dh-t, ox+dw, oy+dh, *col)      # top
        if s[1]: rect(ox+dw-t, oy+dh//2, ox+dw, oy+dh, *col) # top-right
        if s[2]: rect(ox+dw-t, oy, ox+dw, oy+dh//2, *col)   # bot-right
        if s[3]: rect(ox, oy, ox+dw, oy+t, *col)            # bottom
        if s[4]: rect(ox, oy, ox+t, oy+dh//2, *col)         # bot-left
        if s[5]: rect(ox, oy+dh//2, ox+t, oy+dh, *col)      # top-left
        if s[6]: rect(ox, oy+dh//2-t//2, ox+dw, oy+dh//2+t//2, *col) # mid
    for idx, ch in enumerate("86-239"):
        draw_dig(ch, 24 + idx * 36, 30, dw=26, dh=66, t=7)
    # Top half (y = 128..255): Door panel with panda black trim bottom + crisp "藤原豆腐" block-glyph calligraphy
    rect(0, 128, W, 148, 0.06, 0.07, 0.085) # panda waist line
    c_ink = (0.06, 0.07, 0.09)
    # Stylized crisp 4-character kanji calligraphy blocks ("藤 原 豆 腐") readable at game scale!
    # Char 1: 藤
    ox = 22
    rect(ox, 224, ox+42, 231, *c_ink); rect(ox+10, 220, ox+16, 236, *c_ink); rect(ox+27, 220, ox+33, 236, *c_ink)
    rect(ox+2, 168, ox+12, 218, *c_ink); rect(ox+16, 198, ox+42, 204, *c_ink); rect(ox+16, 184, ox+42, 190, *c_ink)
    rect(ox+25, 166, ox+32, 216, *c_ink); rect(ox+16, 166, ox+42, 173, *c_ink)
    # Char 2: 原
    ox = 78
    rect(ox, 224, ox+44, 232, *c_ink); rect(ox, 166, ox+8, 232, *c_ink)
    rect(ox+14, 194, ox+42, 218, *c_ink); rect(ox+20, 200, ox+36, 212, 0.94, 0.95, 0.96)
    rect(ox+25, 166, ox+32, 194, *c_ink); rect(ox+13, 172, ox+20, 186, *c_ink); rect(ox+36, 172, ox+43, 186, *c_ink)
    # Char 3: 豆
    ox = 136
    rect(ox+2, 224, ox+42, 232, *c_ink)
    rect(ox+6, 194, ox+38, 216, *c_ink); rect(ox+13, 200, ox+31, 210, 0.94, 0.95, 0.96)
    rect(ox+12, 174, ox+19, 192, *c_ink); rect(ox+26, 174, ox+33, 192, *c_ink)
    rect(ox, 166, ox+44, 174, *c_ink)
    # Char 4: 腐
    ox = 194
    rect(ox+20, 228, ox+28, 236, *c_ink); rect(ox, 220, ox+44, 227, *c_ink); rect(ox, 166, ox+8, 227, *c_ink)
    rect(ox+12, 198, ox+42, 214, *c_ink); rect(ox+18, 203, ox+36, 209, 0.94, 0.95, 0.96)
    rect(ox+12, 166, ox+42, 192, *c_ink); rect(ox+18, 172, ox+36, 186, 0.94, 0.95, 0.96)
    rect(ox+24, 168, ox+30, 190, *c_ink)

    img.pixels.foreach_set(px)
    img.pack()
    mat = bpy.data.materials.new("Tofu86_Decal_Mat")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = img
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    bsdf.inputs["Roughness"].default_value = 0.24
    bsdf.inputs["Metallic"].default_value = 0.05
    return mat

M_DECAL = make_decal_material()

def assign_mat(obj, mat):
    if obj.data.materials:
        obj.data.materials[0] = mat
    else:
        obj.data.materials.append(mat)

def finish_mesh(obj, mat, split_angle=38.0):
    assign_mat(obj, mat)
    if isinstance(obj.data, bpy.types.Mesh):
        for p in obj.data.polygons:
            p.use_smooth = True
        if split_angle is not None:
            mod = obj.modifiers.new("EdgeSplit", "EDGE_SPLIT")
            mod.split_angle = math.radians(split_angle)
            mod.use_edge_angle = True
            bpy.context.view_layer.objects.active = obj
            bpy.ops.object.modifier_apply(modifier=mod.name)
    return obj

def make_box(name, loc, scale, rot=(0, 0, 0), mat=M_WHITE, bevel=0.012):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=loc, rotation=rot)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = scale
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if bevel > 0:
        mod = obj.modifiers.new("Bevel", "BEVEL")
        mod.width = bevel; mod.segments = 1
        mod.limit_method = "ANGLE"; mod.angle_limit = math.radians(32)
        bpy.context.view_layer.objects.active = obj
        bpy.ops.object.modifier_apply(modifier=mod.name)
    return finish_mesh(obj, mat, split_angle=38.0)

def make_cyl(name, loc, radius, depth, rot=(0, 0, 0), verts=14, mat=M_CHROME):
    bpy.ops.mesh.primitive_cylinder_add(vertices=verts, radius=radius, depth=depth, location=loc, rotation=rot)
    obj = bpy.context.active_object
    obj.name = name
    return finish_mesh(obj, mat, split_angle=35.0)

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
    bm.to_mesh(mesh); bm.free()
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    return finish_mesh(obj, mat, split_angle=split_angle)

def make_extruded_yz(name, yz_pts, width, mat, bevel=0.025):
    """Extrude a 2D silhouette in the YZ plane symmetrically along X."""
    bm = bmesh.new()
    hx = width * 0.5
    vl = [bm.verts.new((-hx, y, z)) for (y, z) in yz_pts]
    vr = [bm.verts.new(( hx, y, z)) for (y, z) in yz_pts]
    bm.faces.new(list(reversed(vl)))
    bm.faces.new(vr)
    n = len(yz_pts)
    for i in range(n):
        ni = (i + 1) % n
        bm.faces.new((vl[i], vr[i], vr[ni], vl[ni]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name + "_Mesh")
    bm.to_mesh(mesh); bm.free()
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    if bevel > 0:
        mod = obj.modifiers.new("Bevel", "BEVEL")
        mod.width = bevel; mod.segments = 1
        mod.limit_method = "ANGLE"; mod.angle_limit = math.radians(30)
        bpy.context.view_layer.objects.active = obj
        bpy.ops.object.modifier_apply(modifier=mod.name)
    return finish_mesh(obj, mat, split_angle=38.0)

def join_objects(name, objs, parent=None):
    objs = [o for o in objs if o is not None]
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

def make_uv_quad(name, corners, uvs, mat):
    bm = bmesh.new()
    vs = [bm.verts.new(c) for c in corners]
    uv_map = {v: uv for v, uv in zip(vs, uvs)}
    f = bm.faces.new(vs)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    uv_lay = bm.loops.layers.uv.new("UVMap")
    for loop in f.loops:
        loop[uv_lay].uv = uv_map[loop.vert]
    mesh = bpy.data.meshes.new(name + "_Mesh")
    bm.to_mesh(mesh); bm.free()
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    return finish_mesh(obj, mat, split_angle=35.0)

root = bpy.data.objects.new("TOFU86_Root", None)
scene.collection.objects.link(root)

# Standardized empty sockets
add_socket("socket_engine",  (0.0, -0.58, 0.56), root)
add_socket("socket_exhaust", (0.0,  0.96, 0.22), root)
add_socket("socket_wing",    (0.0,  0.90, 0.72), root)
add_socket("socket_driver",  (0.0,  0.16, 0.72), root)
add_socket("socket_fx_l",    (-0.32, 1.06, 0.20), root)
add_socket("socket_fx_r",    ( 0.32, 1.06, 0.20), root)

# 1. FOUR DEEP-DISH CONCAVE 5-SPOKE JDM WHEELS WITH GOLD PINSTRIPE & RED CALIPERS
def build_jdm_wheel(name, center, radius, width, is_right=True):
    parts = []
    hw = width * 0.5
    s = 1.0 if is_right else -1.0
    tire_profile = [
        (-hw * 0.78, radius * 0.58), (-hw * 0.98, radius * 0.78),
        (-hw * 0.88, radius * 0.985), (-hw * 0.45, radius * 1.005),
        ( hw * 0.45, radius * 1.005), ( hw * 0.88, radius * 0.985),
        ( hw * 0.98, radius * 0.78), ( hw * 0.78, radius * 0.58),
    ]
    parts.append(make_lathe_x(name + "_Tire", tire_profile, 20, M_TIRE, cyclic_profile=True, split_angle=55.0))
    rim_profile = [
        (-s * hw * 0.74, radius * 0.52), (s * hw * 0.78, radius * 0.58),
        ( s * hw * 0.78, radius * 0.53), (s * hw * 0.02, radius * 0.48),
    ]
    parts.append(make_lathe_x(name + "_Rim", rim_profile, 20, M_GUNMETAL, cyclic_profile=True, split_angle=35.0))
    bpy.ops.mesh.primitive_torus_add(
        major_radius=radius * 0.565, minor_radius=radius * 0.026,
        major_segments=20, minor_segments=6,
        location=(s * hw * 0.79, 0, 0), rotation=(0, math.pi / 2, 0)
    )
    parts.append(finish_mesh(bpy.context.active_object, M_GOLD_RIM, split_angle=None))
    parts.append(make_cyl(name + "_Rotor", (-s * hw * 0.16, 0, 0), radius * 0.44, width * 0.06, rot=(0, math.pi / 2, 0), verts=12, mat=M_ROTOR))
    parts.append(make_box(name + "_Caliper", (s * hw * 0.02, -radius * 0.25, radius * 0.10), (width * 0.20, radius * 0.24, radius * 0.34), rot=(0.35, 0, 0), mat=M_CALIPER_RED, bevel=0.0))
    for i in range(5):
        ang = (i / 5.0) * math.tau + 0.15
        parts.append(make_box(f"{name}_Spoke_{i}", (s * hw * 0.34, math.cos(ang)*radius*0.28, math.sin(ang)*radius*0.28), (width*0.13, radius*0.48, radius*0.145), rot=(ang, 0, 0), mat=M_GUNMETAL, bevel=0.0))
    parts.append(make_cyl(name + "_Hub", (s * hw * 0.32, 0, 0), radius * 0.18, width * 0.20, rot=(0, math.pi / 2, 0), verts=10, mat=M_BLACK_TRIM))
    parts.append(make_cyl(name + "_Cap", (s * hw * 0.44, 0, 0), radius * 0.085, 0.024, rot=(0, math.pi / 2, 0), verts=8, mat=M_CHROME))
    w = join_objects(name, parts, parent=root)
    w.location = center
    return w

FRONT_Y, REAR_Y = -0.60, 0.56
FRONT_X, REAR_X =  0.56, 0.59
build_jdm_wheel("Wheel_FL", (-FRONT_X, FRONT_Y, 0.29), 0.29, 0.24, is_right=False)
build_jdm_wheel("Wheel_FR", ( FRONT_X, FRONT_Y, 0.29), 0.29, 0.24, is_right=True)
build_jdm_wheel("Wheel_RL", (-REAR_X,  REAR_Y,  0.32), 0.32, 0.29, is_right=False)
build_jdm_wheel("Wheel_RR", ( REAR_X,  REAR_Y,  0.32), 0.32, 0.29, is_right=True)

# 2. LOWER PANDA BLACK SKIRT, CHIN SPLITTER & REAR DIFFUSER
lower = []
lower.append(make_extruded_yz("Lower_Skirt", [
    (-1.02, 0.13), (-1.04, 0.32), (0.98, 0.34), (0.96, 0.15)
], 1.16, M_BLACK_TRIM, bevel=0.022))
# Aggressive front chin lip
lower.append(make_box("Front_Lip", (0, -1.03, 0.15), (1.20, 0.14, 0.07), mat=M_BLACK_TRIM, bevel=0.015))
# Front grille cutout & lower air intake
lower.append(make_box("Front_Grille", (0, -1.01, 0.27), (0.86, 0.06, 0.08), mat=M_INTERIOR, bevel=0.005))
# Rear diffuser + black bumper bar
lower.append(make_box("Rear_Bumper", (0, 0.98, 0.25), (1.18, 0.12, 0.16), mat=M_BLACK_TRIM, bevel=0.015))
# Black side rub strip (iconic panda waist stripe!)
for side in (-1.0, 1.0):
    lower.append(make_box(f"SideStrip_{side}", (side * 0.585, -0.02, 0.385), (0.022, 1.88, 0.048), mat=M_BLACK_TRIM, bevel=0.004))
join_objects("Chassis_Panda_Lower", lower, parent=root)

# 3. UPPER PANDA WHITE WIDEBODY SHELL + OPEN COCKPIT + BOLT-ON FENDER FLARES
body = []
# Front hood deck (sloped nose)
body.append(make_extruded_yz("Body_Nose", [
    (-1.00, 0.31), (-0.98, 0.45), (-0.28, 0.58), (-0.26, 0.31)
], 1.14, M_WHITE, bevel=0.024))
# Left & right sculpted doors framing the open cockpit
for side in (-1.0, 1.0):
    body.append(make_box(f"Door_{side}", (side * 0.50, 0.08, 0.46), (0.14, 0.88, 0.28), mat=M_WHITE, bevel=0.018))
# Rear fastback deck behind cockpit
body.append(make_extruded_yz("Body_RearDeck", [
    (0.42, 0.32), (0.46, 0.64), (0.64, 0.72), (0.96, 0.58), (0.98, 0.32)
], 1.14, M_WHITE, bevel=0.024))
# Side quarter pillars sweeping back from cockpit
for side in (-1.0, 1.0):
    body.append(make_extruded_yz(f"RearPillar_{side}", [
        (0.32, 0.56), (0.48, 0.75), (0.76, 0.68), (0.86, 0.58), (0.42, 0.56)
    ], 0.12, M_WHITE, bevel=0.012))
    body[-1].location.x = side * 0.50

# Widebody arched bolt-on fender flares over all 4 wheels!
def make_fender_flare(name, x_pos, y_c, z_c, r, side_sign):
    bm = bmesh.new()
    steps = 12
    rows = []
    for i in range(steps + 1):
        a = math.radians(16 + 148 * (i / steps))
        ny, nz = -math.cos(a), math.sin(a)
        r_in, r_out = r, r + 0.048
        rows.append([
            bm.verts.new((x_pos - side_sign * 0.03, y_c + ny * r_out, z_c + nz * r_out)),
            bm.verts.new((x_pos + side_sign * 0.072, y_c + ny * r_in, z_c + nz * r_in)),
            bm.verts.new((x_pos + side_sign * 0.056, y_c + ny * (r_in - 0.022), z_c + nz * (r_in - 0.022))),
        ])
    for i in range(steps):
        for j in range(2):
            bm.faces.new((rows[i][j], rows[i][j+1], rows[i+1][j+1], rows[i+1][j]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name + "_Mesh")
    bm.to_mesh(mesh); bm.free()
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    sol = obj.modifiers.new("Solidify", "SOLIDIFY"); sol.thickness = 0.015
    bpy.context.view_layer.objects.active = obj; bpy.ops.object.modifier_apply(modifier=sol.name)
    return finish_mesh(obj, M_WHITE, split_angle=45.0)

for side in (-1.0, 1.0):
    body.append(make_fender_flare(f"Flare_F_{side}", side * 0.565, FRONT_Y, 0.29, 0.308, side))
    body.append(make_fender_flare(f"Flare_R_{side}", side * 0.580, REAR_Y,  0.32, 0.338, side))

# Backward-raked white A-pillar windshield frame + translucent glass + side mirrors!
# Rot(-0.52, 0, 0) tilts local +Z toward +Y (rearward toward driver!)
for side in (-1.0, 1.0):
    body.append(make_box(f"APillar_{side}", (side * 0.50, -0.18, 0.71), (0.044, 0.052, 0.34), rot=(-0.54, 0, 0), mat=M_WHITE, bevel=0.008))
    body.append(make_box(f"Mirror_{side}",  (side * 0.62, -0.24, 0.60), (0.11, 0.065, 0.06), mat=M_BLACK_TRIM, bevel=0.010))
body.append(make_box("Windshield_Top",   (0, -0.09, 0.855), (1.04, 0.05, 0.044), rot=(-0.54, 0, 0), mat=M_WHITE, bevel=0.008))
body.append(make_box("Windshield_Glass", (0, -0.18, 0.71),  (0.94, 0.016, 0.29), rot=(-0.54, 0, 0), mat=M_GLASS, bevel=0.0))

# Crisp side door "藤原豆腐" decals centered cleanly between front & rear fender flares!
# Right side (+X) viewed from +X: viewer-left = -Y (front), viewer-right = +Y (rear)? Wait:
# Standing at (+10, 0, 0) looking at origin (-X) with +Z up: forward=(-1,0,0), right = forward x up = (0, +1, 0) -> +Y is RIGHT, -Y is LEFT!
# Standing at (-10, 0, 0) looking at origin (+X) with +Z up: forward=(+1,0,0), right = forward x up = (0, -1, 0) -> -Y is RIGHT, +Y is LEFT!
body.append(make_uv_quad(
    "Decal_Door_R",
    [(0.585, -0.22, 0.38), (0.585,  0.22, 0.38), (0.585,  0.22, 0.555), (0.585, -0.22, 0.555)],
    [(0.0, 0.52), (1.0, 0.52), (1.0, 0.98), (0.0, 0.98)],
    M_DECAL
))
body.append(make_uv_quad(
    "Decal_Door_L",
    [(-0.585,  0.22, 0.38), (-0.585, -0.22, 0.38), (-0.585, -0.22, 0.555), (-0.585,  0.22, 0.555)],
    [(0.0, 0.52), (1.0, 0.52), (1.0, 0.98), (0.0, 0.98)],
    M_DECAL
))
# Rear license plate "86-239" at +Y: standing at (0, +10, 0) looking at origin (-Y) with +Z up:
# right = (0, -1, 0) x (0, 0, 1) = (-1, 0, 0) -> -X is viewer-RIGHT, +X is viewer-LEFT!
body.append(make_uv_quad(
    "Plate_86_239",
    [(0.15, 0.992, 0.37), (-0.15, 0.992, 0.37), (-0.15, 0.992, 0.51), (0.15, 0.992, 0.51)],
    [(0.0, 0.0), (1.0, 0.0), (1.0, 0.49), (0.0, 0.49)],
    M_DECAL
))
join_objects("Body_Panda_Upper", body, parent=root)

# 4. CARBON FIBER HOOD, RAISED POP-UP HEADLIGHTS, TAIL LIGHTS & CARBON DUCKTAIL WING
aero = []
# Sloped carbon hood panel tilting DOWN toward -Y front (+0.18 rad around X slopes front down!)
aero.append(make_box("Carbon_Hood", (0, -0.60, 0.528), (0.80, 0.64, 0.028), rot=(0.18, 0, 0), mat=M_CARBON, bevel=0.008))
# Iconic RAISED POP-UP HEADLIGHTS!
for side in (-1.0, 1.0):
    aero.append(make_box(f"PopHousing_{side}", (side * 0.39, -0.84, 0.545), (0.23, 0.20, 0.145), rot=(-0.10, 0, 0), mat=M_BLACK_TRIM, bevel=0.010))
    aero.append(make_box(f"PopLid_{side}",     (side * 0.39, -0.82, 0.618), (0.24, 0.22, 0.022), rot=(-0.14, 0, 0), mat=M_CARBON, bevel=0.004))
    aero.append(make_box(f"PopLens_{side}",    (side * 0.39, -0.942, 0.545), (0.19, 0.024, 0.105), mat=M_HEADLIGHT, bevel=0.003))
    # Front amber bumper turn signals
    aero.append(make_box(f"TurnSig_{side}",    (side * 0.40, -1.03, 0.34), (0.18, 0.028, 0.048), mat=M_AMBER_LED, bevel=0.004))
    # Rear Trueno taillights (red + amber outer corner)
    aero.append(make_box(f"TailRed_{side}",    (side * 0.34, 0.985, 0.45), (0.22, 0.032, 0.095), mat=M_TAIL_RED, bevel=0.004))
    aero.append(make_box(f"TailAmb_{side}",    (side * 0.49, 0.980, 0.45), (0.09, 0.034, 0.095), mat=M_AMBER_LED, bevel=0.004))

# Rear carbon-fiber ducktail spoiler lip
aero.append(make_box("Ducktail_Wing", (0, 0.90, 0.66), (1.06, 0.16, 0.065), rot=(0.45, 0, 0), mat=M_CARBON, bevel=0.010))

# Twin chrome rearward nitro exhaust pipes with glowing amber-cyan cores
for side in (-1.0, 1.0):
    aero.append(make_cyl(f"ExPipe_{side}", (side * 0.32, 0.98, 0.19), 0.068, 0.24, rot=(math.pi / 2, 0, 0), verts=14, mat=M_CHROME))
    aero.append(make_cyl(f"ExGlow_{side}", (side * 0.32, 1.09, 0.19), 0.050, 0.025, rot=(math.pi / 2, 0, 0), verts=12, mat=M_EXHAUST_GLOW))
join_objects("Aero_Lights_Exhaust", aero, parent=root)

# 5. OPEN COCKPIT: BUCKET SEAT, STEERING WHEEL & ICONIC DASHBOARD PAPER WATER CUP!
cockpit = []
cockpit.append(make_box("Cockpit_Floor", (0, 0.12, 0.25), (0.86, 0.72, 0.05), mat=M_INTERIOR, bevel=0.0))
cockpit.append(make_box("Dashboard",     (0, -0.22, 0.56), (0.90, 0.24, 0.16), mat=M_INTERIOR, bevel=0.014))
# Racing bucket seat
cockpit.append(make_box("Seat_Base",  (0, 0.22, 0.34), (0.44, 0.40, 0.10), mat=M_INTERIOR, bevel=0.016))
cockpit.append(make_box("Seat_Back",  (0, 0.39, 0.62), (0.42, 0.11, 0.52), rot=(-0.18, 0, 0), mat=M_INTERIOR, bevel=0.018))
for side in (-1.0, 1.0):
    cockpit.append(make_box(f"SeatBolster_{side}", (side * 0.22, 0.34, 0.56), (0.08, 0.16, 0.40), rot=(-0.18, 0, 0), mat=M_BLACK_TRIM, bevel=0.012))
# Steering column + racing wheel
cockpit.append(make_cyl("Steer_Col", (0, -0.10, 0.60), 0.024, 0.24, rot=(math.radians(65), 0, 0), verts=8, mat=M_BLACK_TRIM))
bpy.ops.mesh.primitive_torus_add(major_radius=0.135, minor_radius=0.020, major_segments=14, minor_segments=6, location=(0, -0.02, 0.65), rotation=(math.radians(65), 0, 0))
cockpit.append(finish_mesh(bpy.context.active_object, M_BLACK_TRIM, split_angle=None))
# ICONIC PAPER WATER CUP WITH BRIGHT BLUE WATER ON DASHBOARD!
CUP_X, CUP_Y, CUP_Z = -0.02, -0.22, 0.695
bpy.ops.mesh.primitive_cone_add(vertices=14, radius1=0.036, radius2=0.050, depth=0.115, location=(CUP_X, CUP_Y, CUP_Z))
cockpit.append(finish_mesh(bpy.context.active_object, M_CUP_WHITE, split_angle=45.0))
cockpit.append(make_cyl("Water_Surface", (CUP_X, CUP_Y, CUP_Z + 0.045), 0.044, 0.014, verts=14, mat=M_WATER_BLUE))
join_objects("Cockpit_And_WaterCup", cockpit, parent=root)

# STATS & EXPORT HERO + HANDHELD LITE GLB
total_tris = 0
for obj in bpy.data.objects:
    if obj.type == "MESH":
        obj.data.calc_loop_triangles()
        total_tris += len(obj.data.loop_triangles)
print(f"=== TOFU-86 CLEAN HERO GLB: {total_tris} triangles across {len([o for o in bpy.data.objects if o.type=='MESH'])} meshes ===")

bpy.ops.export_scene.gltf(
    filepath=GLB_PATH,
    export_format="GLB",
    use_selection=False,
    export_apply=True,
    export_texcoords=True,
    export_normals=True,
    export_materials="EXPORT",
    export_image_format="AUTO"
)
print(f"Exported: {GLB_PATH} ({os.path.getsize(GLB_PATH) / 1024:.1f} KB)")

# Render Cycles hero verification BEFORE decimating for lite
if RENDER_DIR:
    os.makedirs(RENDER_DIR, exist_ok=True)
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 24
    scene.cycles.use_denoising = True
    scene.render.resolution_x = 900
    scene.render.resolution_y = 600
    world = bpy.data.worlds.new("StudioWorld")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    bg.inputs["Color"].default_value = (0.016, 0.022, 0.036, 1.0)
    bpy.ops.mesh.primitive_plane_add(size=14, location=(0, 0, 0))
    floor_obj = bpy.context.active_object
    assign_mat(floor_obj, make_mat("StudioFloor", (0.028, 0.038, 0.056), 0.05, 0.65))
    def add_light(n, loc, tgt, e, sz, col=(1,1,1)):
        ld = bpy.data.lights.new(n, type="AREA"); ld.energy = e; ld.size = sz; ld.color = col
        lo = bpy.data.objects.new(n, ld); scene.collection.objects.link(lo)
        lo.location = loc; lo.rotation_euler = (Vector(tgt) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    add_light("Key",  (-3.2, -3.5, 3.8), (0, 0, 0.5), 420, 2.8, (1.0, 0.97, 0.92))
    add_light("Fill", ( 3.8, -2.0, 2.2), (0, 0, 0.5), 180, 3.4, (0.76, 0.88, 1.0))
    add_light("Rim",  ( 1.8,  3.8, 2.8), (0, 0, 0.5), 360, 2.2, (0.65, 0.88, 1.0))
    cd = bpy.data.cameras.new("Cam"); cd.lens = 50
    cam = bpy.data.objects.new("Cam", cd); scene.collection.objects.link(cam); scene.camera = cam
    def shot(fname, cpos, tgt=(0, 0, 0.45)):
        cam.location = cpos
        cam.rotation_euler = (Vector(tgt) - Vector(cpos)).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(RENDER_DIR, fname)
        bpy.ops.render.render(write_still=True)
    shot("tofu86_hero.png", (-2.25, -2.45, 1.25))
    shot("tofu86_rear.png", ( 2.15,  2.40, 1.20))
    bpy.data.objects.remove(floor_obj, do_unlink=True)

# Curated R36MAX2 handheld LOD (~3.4k tris, gentle preserve of curves & decals)
LITE_PATH = os.path.join(os.path.dirname(os.path.abspath(GLB_PATH)), "body_lite.glb")
for obj in list(bpy.data.objects):
    if obj.type == "MESH" and obj.name not in ("Body_Panda_Upper",):
        mod = obj.modifiers.new("Decimate", "DECIMATE")
        mod.decimate_type = "COLLAPSE"
        mod.ratio = 0.36
        mod.use_collapse_triangulate = True
        mod.delimit = {"MATERIAL", "UV"}
        bpy.context.view_layer.objects.active = obj
        bpy.ops.object.modifier_apply(modifier=mod.name)
lite_tris = 0
for obj in bpy.data.objects:
    if obj.type == "MESH":
        obj.data.calc_loop_triangles()
        lite_tris += len(obj.data.loop_triangles)
bpy.ops.export_scene.gltf(
    filepath=LITE_PATH,
    export_format="GLB",
    use_selection=False,
    export_apply=True,
    export_texcoords=True,
    export_normals=True,
    export_materials="EXPORT",
    export_image_format="AUTO"
)
print(f"=== TOFU-86 HANDHELD LITE GLB: {lite_tris} triangles ({os.path.getsize(LITE_PATH) / 1024:.1f} KB) ===")
