import bpy
import bmesh
import math
import os
import sys
from mathutils import Vector

# Generates:
# 1. assets/vehicles/common/driver.glb (stylized PopKart helmeted driver)
# 2. assets/parts/{engine,wheels,nitro,wing}/* (8 upgrade parts .glb)
# 3. assets/buildings/modern_metro/{palette.png, *.glb} (8 urban kit blocks + gold coin)
argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
ROOT = os.path.abspath(argv[0]) if len(argv) >= 1 else os.getcwd()

def reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    return bpy.context.scene

def make_mat(name, color, metallic=0.0, roughness=0.45, emission=None, emission_strength=0.0):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Metallic"].default_value = metallic
    bsdf.inputs["Roughness"].default_value = roughness
    if emission is not None:
        bsdf.inputs["Emission Color"].default_value = (*emission, 1.0)
        bsdf.inputs["Emission Strength"].default_value = emission_strength
    return mat

def finish_mesh(obj, mat, split_angle=38.0):
    if obj.data.materials:
        obj.data.materials[0] = mat
    else:
        obj.data.materials.append(mat)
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

def make_box(name, loc, scale, rot=(0, 0, 0), mat=None, bevel=0.0):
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
    return finish_mesh(obj, mat, 38.0)

def make_cyl(name, loc, r, d, rot=(0, 0, 0), verts=12, mat=None):
    bpy.ops.mesh.primitive_cylinder_add(vertices=verts, radius=r, depth=d, location=loc, rotation=rot)
    obj = bpy.context.active_object
    obj.name = name
    return finish_mesh(obj, mat, 35.0)

def make_sphere(name, loc, r, scale=(1, 1, 1), segs=12, rings=8, mat=None):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=segs, ring_count=rings, radius=r, location=loc)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = scale
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return finish_mesh(obj, mat, None)

def join_all(name, objs):
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1:
        bpy.ops.object.join()
    res = bpy.context.view_layer.objects.active
    res.name = name
    bpy.ops.object.select_all(action="DESELECT")
    return res

def export_glb(rel_path):
    full = os.path.join(ROOT, rel_path)
    os.makedirs(os.path.dirname(full), exist_ok=True)
    tris = 0
    for o in bpy.data.objects:
        if o.type == "MESH":
            o.data.calc_loop_triangles()
            tris += len(o.data.loop_triangles)
    bpy.ops.export_scene.gltf(
        filepath=full, export_format="GLB", use_selection=False,
        export_apply=True, export_texcoords=True, export_normals=True,
        export_materials="EXPORT", export_image_format="AUTO"
    )
    print(f"ASSET {rel_path}: {tris} tris ({os.path.getsize(full)/1024:.1f} KB)")

# =============================================================================
# 1. DRIVER GLB (Stylized PopKart Oversized Helmet Driver)
# =============================================================================
def build_driver():
    reset_scene()
    m_suit   = make_mat("Driver_Suit",    (0.11, 0.14, 0.21), 0.10, 0.55)
    m_accent = make_mat("Mat_PaintPrimary", (0.90, 0.22, 0.16), 0.15, 0.30)
    m_helm   = make_mat("Helmet_White",   (0.95, 0.96, 0.98), 0.12, 0.18)
    m_visor  = make_mat("Helmet_Visor",   (0.05, 0.12, 0.20), 0.88, 0.10)
    m_glove  = make_mat("Driver_Glove",   (0.14, 0.78, 0.92), 0.10, 0.40)

    parts = []
    # Torso & jacket racing stripe (origin at hip seat = 0,0,0; -Y forward)
    parts.append(make_cyl("Torso", (0, 0.02, 0.17), 0.14, 0.28, verts=12, mat=m_suit))
    parts.append(make_box("ChestStripe", (0, -0.05, 0.18), (0.09, 0.15, 0.23), mat=m_accent, bevel=0.01))
    # Oversized PopKart helmet + racing stripe + curved visor facing -Y
    parts.append(make_sphere("Helmet", (0, 0.01, 0.44), 0.21, scale=(1.02, 1.06, 0.96), segs=14, rings=10, mat=m_helm))
    parts.append(make_box("HelmStripe", (0, 0.02, 0.56), (0.055, 0.34, 0.14), mat=m_accent, bevel=0.01))
    parts.append(make_sphere("Visor", (0, -0.075, 0.44), 0.175, scale=(1.04, 0.85, 0.56), segs=12, rings=6, mat=m_visor))
    # Arms reaching forward to steering wheel/bars
    for s in (-1.0, 1.0):
        parts.append(make_cyl(f"Arm_{s}", (s * 0.16, -0.11, 0.20), 0.044, 0.26, rot=(math.radians(78), 0, s * 0.22), verts=8, mat=m_suit))
        parts.append(make_sphere(f"Glove_{s}", (s * 0.13, -0.24, 0.22), 0.052, segs=8, rings=6, mat=m_glove))
    join_all("Driver_Base", parts)
    export_glb("assets/vehicles/common/driver.glb")

# =============================================================================
# 2. 8 UPGRADE PARTS (4 SLOTS x 2 VISUAL TIERS)
# =============================================================================
def build_parts():
    # Engine Stock (compact airbox cover)
    reset_scene()
    m_dark = make_mat("Engine_Dark", (0.14, 0.16, 0.20), 0.55, 0.38)
    m_chr  = make_mat("Engine_Chrome", (0.80, 0.84, 0.88), 0.92, 0.18)
    join_all("Part_Engine_Stock", [
        make_box("Airbox", (0, 0, 0.04), (0.24, 0.26, 0.12), mat=m_dark, bevel=0.012),
        make_cyl("Cap", (0, 0, 0.11), 0.06, 0.03, verts=10, mat=m_chr),
    ])
    export_glb("assets/parts/engine/stock/part.glb")

    # Engine Turbo (exposed chrome twin-snail supercharger + glowing cyan intake)
    reset_scene()
    m_dark = make_mat("Engine_Dark", (0.12, 0.14, 0.18), 0.65, 0.32)
    m_chr  = make_mat("Engine_Chrome", (0.82, 0.86, 0.90), 0.92, 0.16)
    m_red  = make_mat("Intake_Red", (0.92, 0.14, 0.12), 0.30, 0.25)
    m_glow = make_mat("Turbo_Cyan", (0.15, 0.86, 1.0), 0.0, 0.1, (0.15, 0.86, 1.0), 3.8)
    ps = [
        make_box("Block", (0, 0, 0.06), (0.30, 0.34, 0.16), mat=m_dark, bevel=0.015),
        make_box("Blower", (0, -0.02, 0.18), (0.26, 0.28, 0.12), mat=m_chr, bevel=0.015),
        make_box("Scoop", (0, -0.15, 0.22), (0.22, 0.08, 0.09), mat=m_red, bevel=0.008),
        make_box("Core", (0, -0.185, 0.22), (0.18, 0.02, 0.055), mat=m_glow, bevel=0.0),
    ]
    for s in (-1.0, 1.0):
        bpy.ops.mesh.primitive_torus_add(major_radius=0.075, minor_radius=0.032, major_segments=12, minor_segments=6, location=(s * 0.18, 0.04, 0.16), rotation=(0, math.pi / 2, 0))
        ps.append(finish_mesh(bpy.context.active_object, m_chr, None))
    join_all("Part_Engine_Turbo", ps)
    export_glb("assets/parts/engine/turbo/part.glb")

    # Wheels Stock & Slick Gold (unit radius 0.30, width 0.28, centered at origin)
    for variant, fname, rim_col, stripe_col in [
        ("stock", "assets/parts/wheels/stock/part.glb", (0.34, 0.37, 0.42), None),
        ("slick_gold", "assets/parts/wheels/slick_gold/part.glb", (0.88, 0.68, 0.16), (0.98, 0.78, 0.08)),
    ]:
        reset_scene()
        m_t = make_mat("Tire", (0.04, 0.045, 0.052), 0.02, 0.82)
        m_r = make_mat("Rim", rim_col, 0.85, 0.22)
        m_c = make_mat("Cal", (0.86, 0.08, 0.06), 0.35, 0.26)
        r, w = 0.30, 0.28 if variant == "stock" else 0.33
        hw = w * 0.5
        bm = bmesh.new()
        prof = [(-hw*0.8, r*0.58), (-hw, r*0.82), (-hw*0.85, r), (hw*0.85, r), (hw, r*0.82), (hw*0.8, r*0.58)]
        rings = [[bm.verts.new((px, pr*math.cos(a), pr*math.sin(a))) for px, pr in prof] for a in [s/16*math.tau for s in range(16)]]
        for s in range(16):
            r0, r1 = rings[s], rings[(s+1)%16]
            for j in range(len(prof)):
                nj = (j+1)%len(prof)
                bm.faces.new((r0[j], r0[nj], r1[nj], r1[j]))
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        me = bpy.data.meshes.new("TireM"); bm.to_mesh(me); bm.free()
        to = bpy.data.objects.new("Tire", me); bpy.context.scene.collection.objects.link(to)
        ps = [finish_mesh(to, m_t, 50.0)]
        ps.append(make_cyl("Barrel", (0, 0, 0), r*0.56, w*0.72, rot=(0, math.pi/2, 0), verts=14, mat=m_r))
        ps.append(make_box("Caliper", (0, -r*0.24, r*0.10), (w*0.20, r*0.22, r*0.32), mat=m_c))
        for i in range(5):
            a = i/5*math.tau
            ps.append(make_box(f"Spk_{i}", (hw*0.22, math.cos(a)*r*0.28, math.sin(a)*r*0.28), (w*0.14, r*0.48, r*0.13), rot=(a, 0, 0), mat=m_r))
        if stripe_col:
            m_st = make_mat("Stripe", stripe_col, 0.2, 0.2, stripe_col, 0.6)
            for s in (-1.0, 1.0):
                bpy.ops.mesh.primitive_torus_add(major_radius=r*0.57, minor_radius=0.012, major_segments=16, minor_segments=4, location=(s*hw*0.80, 0, 0), rotation=(0, math.pi/2, 0))
                ps.append(finish_mesh(bpy.context.active_object, m_st, None))
        join_all(f"Part_Wheel_{variant}", ps)
        export_glb(fname)

    # Nitro Single & Twin Chrome Cannons
    for variant, fname in [("single", "assets/parts/nitro/single/part.glb"), ("twin_chrome", "assets/parts/nitro/twin_chrome/part.glb")]:
        reset_scene()
        m_chr  = make_mat("Nitro_Chrome", (0.80, 0.84, 0.88), 0.92, 0.18)
        m_blue = make_mat("Nitro_Blue", (0.04, 0.50, 0.82), 0.82, 0.22)
        m_glow = make_mat("Nitro_Core", (0.16, 0.86, 1.0), 0.0, 0.08, (0.16, 0.86, 1.0), 4.8)
        offsets = [0.0] if variant == "single" else [-0.22, 0.22]
        ps = [make_cyl("Tank", (0, 0, 0), 0.075, 0.36, rot=(0, math.pi/2, 0), verts=12, mat=m_blue)]
        for idx, ox in enumerate(offsets):
            ps.append(make_cyl(f"Pipe_{idx}", (ox, 0.12, 0.08), 0.072, 0.34, rot=(math.radians(72), 0, 0), verts=12, mat=m_chr))
            ps.append(make_cyl(f"Glow_{idx}", (ox, 0.28, 0.13), 0.052, 0.025, rot=(math.radians(72), 0, 0), verts=10, mat=m_glow))
        join_all(f"Part_Nitro_{variant}", ps)
        export_glb(fname)

    # Wing Ducktail & Carbon GT Wing
    reset_scene()
    m_carb = make_mat("Wing_Carbon", (0.08, 0.09, 0.11), 0.35, 0.30)
    join_all("Part_Wing_Ducktail", [make_box("Lip", (0, 0, 0.04), (0.76, 0.16, 0.05), rot=(0.35, 0, 0), mat=m_carb, bevel=0.008)])
    export_glb("assets/parts/wing/ducktail/part.glb")

    reset_scene()
    m_carb = make_mat("Wing_Carbon", (0.08, 0.09, 0.11), 0.35, 0.30)
    m_acc  = make_mat("Mat_PaintPrimary", (0.94, 0.24, 0.16), 0.25, 0.25)
    ps = [
        make_box("MainBlade", (0, 0.02, 0.22), (1.16, 0.22, 0.028), rot=(-0.18, 0, 0), mat=m_carb, bevel=0.006),
        make_box("TopFlap",   (0, 0.06, 0.29), (1.12, 0.12, 0.020), rot=(-0.32, 0, 0), mat=m_carb, bevel=0.004),
    ]
    for s in (-1.0, 1.0):
        ps.append(make_box(f"Strut_{s}", (s*0.26, 0.0, 0.11), (0.024, 0.10, 0.22), rot=(0.18, 0, 0), mat=m_carb))
        ps.append(make_box(f"End_{s}",   (s*0.59, 0.04, 0.24), (0.022, 0.28, 0.18), mat=m_acc, bevel=0.004))
    join_all("Part_Wing_CarbonGT", ps)
    export_glb("assets/parts/wing/carbon_gt/part.glb")

# =============================================================================
# 3. URBAN BUILDING & PROP KIT (8 BLOCKS + COIN + SHARED 256x256 PALETTE ATLAS)
# =============================================================================
def build_modern_metro_kit():
    # Generate 256x256 shared Palette Atlas PNG (4x4 color tiles of 64x64)
    # Row 0 (bottom): 0=asphalt, 1=warm_brick, 2=heritage_cream, 3=glass_navy
    # Row 1:          4=glass_lit_cyan, 5=window_warm_gold, 6=concrete, 7=steel_dark
    # Row 2:          8=neon_cyan, 9=neon_coral, 10=neon_gold, 11=pearl_magenta
    # Row 3 (top):    12=foliage_green, 13=bark_brown, 14=white_stripe, 15=red_kerb
    COLORS = [
        (0.11, 0.13, 0.17), (0.58, 0.28, 0.21), (0.82, 0.75, 0.63), (0.10, 0.18, 0.30),
        (0.18, 0.66, 0.88), (0.98, 0.78, 0.28), (0.52, 0.56, 0.62), (0.16, 0.19, 0.24),
        (0.12, 0.88, 0.98), (0.96, 0.24, 0.32), (0.98, 0.78, 0.12), (0.92, 0.22, 0.62),
        (0.16, 0.56, 0.28), (0.34, 0.23, 0.16), (0.94, 0.96, 0.98), (0.88, 0.20, 0.16),
    ]
    kit_dir = os.path.join(ROOT, "assets/buildings/modern_metro")
    os.makedirs(kit_dir, exist_ok=True)
    pal_path = os.path.join(kit_dir, "palette.png")

    def make_palette_image():
        W = 256
        img = bpy.data.images.new("ModernMetro_Palette", width=W, height=W, alpha=False)
        px = [0.0] * (W * W * 4)
        for y in range(W):
            row = y // 64
            for x in range(W):
                col = x // 64
                r, g, b = COLORS[row * 4 + col]
                # subtle window grid pattern on glass_lit_cyan & window_warm_gold & glass_navy
                tid = row * 4 + col
                if tid in (3, 4, 5):
                    lx, ly = x % 16, y % 16
                    if lx < 3 or ly < 3:
                        r *= 0.45; g *= 0.45; b *= 0.45
                i = (y * W + x) * 4
                px[i] = r; px[i+1] = g; px[i+2] = b; px[i+3] = 1.0
        img.pixels.foreach_set(px)
        img.filepath_raw = pal_path
        img.file_format = "PNG"
        img.save()
        img.pack()
        return img

    def atlas_mat(img):
        mat = bpy.data.materials.new("Mat_ModernMetroAtlas")
        mat.use_nodes = True
        nt = mat.node_tree
        bsdf = nt.nodes.get("Principled BSDF")
        tex = nt.nodes.new("ShaderNodeTexImage")
        tex.image = img
        tex.interpolation = "Closest"
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
        bsdf.inputs["Roughness"].default_value = 0.55
        return mat

    def uv_box(bm, uv_lay, cx, cy, cz, sx, sy, sz, tile_idx):
        res = bmesh.ops.create_cube(bm, size=1.0)
        verts = res["verts"]
        for v in verts:
            v.co.x = v.co.x * sx + cx
            v.co.y = v.co.y * sy + cy
            v.co.z = v.co.z * sz + cz
        row, col = tile_idx // 4, tile_idx % 4
        u0, v0 = (col * 64 + 8) / 256.0, (row * 64 + 8) / 256.0
        u1, v1 = (col * 64 + 56) / 256.0, (row * 64 + 56) / 256.0
        vset = set(verts)
        for f in bm.faces:
            if all(v in vset for v in f.verts):
                for loop, uv in zip(f.loops, [(u0,v0),(u1,v0),(u1,v1),(u0,v1)]):
                    loop[uv_lay].uv = uv

    def uv_cyl(bm, uv_lay, cx, cy, cz, r1, r2, depth, segs, tile_idx):
        res = bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=segs, radius1=r1, radius2=r2, depth=depth)
        verts = res["verts"]
        for v in verts:
            v.co.x += cx; v.co.y += cy; v.co.z += cz
        row, col = tile_idx // 4, tile_idx % 4
        u, vv = (col * 64 + 32) / 256.0, (row * 64 + 32) / 256.0
        vset = set(verts)
        for f in bm.faces:
            if all(v in vset for v in f.verts):
                for loop in f.loops:
                    loop[uv_lay].uv = (u, vv)

    def finish_bmesh_block(name, rel_path, builder):
        reset_scene()
        img = make_palette_image()
        mat = atlas_mat(img)
        bm = bmesh.new()
        uv_lay = bm.loops.layers.uv.new("UVMap")
        builder(bm, uv_lay)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        me = bpy.data.meshes.new(name + "_Mesh")
        bm.to_mesh(me); bm.free()
        obj = bpy.data.objects.new(name, me)
        bpy.context.scene.collection.objects.link(obj)
        finish_mesh(obj, mat, 32.0)
        export_glb(rel_path)

    # 1. Shikumen Arcade Shophouse (base 8x6m, height 7.5m)
    def b_street_a(bm, uv):
        uv_box(bm, uv, 0, 0, 3.2, 8.0, 6.0, 6.4, 1)       # warm brick body
        uv_box(bm, uv, 0, -2.85, 1.6, 8.2, 0.7, 0.35, 9)  # coral shop awning
        uv_box(bm, uv, 0, 0, 6.75, 8.4, 6.4, 0.7, 7)      # dark cornice roof
        for sx in (-2.4, 0.0, 2.4):
            uv_box(bm, uv, sx, -3.02, 4.4, 1.4, 0.12, 1.7, 5) # lit warm windows
            uv_box(bm, uv, sx, -3.02, 1.0, 1.5, 0.12, 1.4, 4) # cyan storefront
        uv_box(bm, uv, 2.8, -3.15, 3.2, 0.6, 0.25, 2.6, 8)    # vertical neon sign
    finish_bmesh_block("Street_Low_A", "assets/buildings/modern_metro/street_low_a.glb", b_street_a)

    # 2. Bund Heritage Art-Deco Building (base 10x7m, height 12m)
    def b_street_b(bm, uv):
        uv_box(bm, uv, 0, 0, 5.2, 10.0, 7.0, 10.4, 2)     # warm cream stone
        uv_box(bm, uv, 0, 0, 10.9, 10.5, 7.5, 1.0, 6)     # parapet
        uv_box(bm, uv, 0, 0, 12.2, 4.2, 4.2, 1.8, 2)      # clock cupola
        uv_box(bm, uv, 0, -2.15, 12.2, 1.6, 0.15, 1.2, 10)# lit gold clock face
        for sx in (-3.2, -1.1, 1.1, 3.2):
            uv_box(bm, uv, sx, -3.52, 6.0, 1.1, 0.15, 6.8, 5) # tall warm heritage windows
            uv_box(bm, uv, sx, -3.65, 1.4, 0.55, 0.45, 2.8, 6)# colonnade pillars
    finish_bmesh_block("Street_Low_B", "assets/buildings/modern_metro/street_low_b.glb", b_street_b)

    # 3. Lujiazui Stepped Glass Skyscraper (base 10x10m, height 28m)
    def b_tower_a(bm, uv):
        uv_box(bm, uv, 0, 0, 9.0, 10.0, 10.0, 18.0, 3)    # deep glass shaft
        uv_box(bm, uv, 0, 0, 21.5, 7.6, 7.6, 7.0, 4)      # cyan lit upper crown
        uv_box(bm, uv, 0, 0, 26.5, 4.2, 4.2, 3.0, 3)      # top tier
        uv_cyl(bm, uv, 0, 0, 30.5, 0.25, 0.05, 5.0, 6, 8) # glowing spire
        for z in (4.5, 9.5, 14.5):
            uv_box(bm, uv, 0, 0, z, 10.2, 10.2, 0.55, 8)  # horizontal cyan neon bands
    finish_bmesh_block("Tower_Glass_A", "assets/buildings/modern_metro/tower_glass_a.glb", b_tower_a)

    # 4. Stylized Oriental Pearl Skyline Landmark Tower (height 44m)
    def b_pearl(bm, uv):
        # 3 angled tripod legs + central core + lower magenta orb + upper orb + spire
        uv_cyl(bm, uv, 0, 0, 18.0, 1.4, 1.1, 36.0, 8, 6)
        for i in range(3):
            a = i / 3.0 * math.tau
            uv_cyl(bm, uv, math.cos(a)*3.4, math.sin(a)*3.4, 6.0, 0.85, 0.55, 12.0, 6, 6)
        uv_cyl(bm, uv, 0, 0, 13.0, 4.2, 4.2, 4.6, 10, 11)  # lower pink-magenta pearl
        uv_cyl(bm, uv, 0, 0, 13.0, 4.5, 4.5, 1.2, 10, 8)   # cyan equator ring
        uv_cyl(bm, uv, 0, 0, 28.0, 3.0, 3.0, 3.6, 10, 11)  # upper pearl
        uv_cyl(bm, uv, 0, 0, 28.0, 3.2, 3.2, 0.9, 10, 10)  # gold ring
        uv_cyl(bm, uv, 0, 0, 38.0, 0.7, 0.12, 12.0, 6, 8)  # glowing antenna spire
    finish_bmesh_block("Tower_Pearl", "assets/buildings/modern_metro/tower_pearl.glb", b_pearl)

    # 5. Viaduct Concrete Y-Pier (height 8m)
    def b_viaduct(bm, uv):
        uv_box(bm, uv, 0, 0, 3.2, 1.8, 1.8, 6.4, 6)
        uv_box(bm, uv, 0, 0, 6.9, 6.4, 2.2, 1.1, 6)
        uv_box(bm, uv, 0, 0, 7.6, 6.8, 2.4, 0.35, 8)
    finish_bmesh_block("Viaduct_Pillar", "assets/buildings/modern_metro/viaduct_pillar.glb", b_viaduct)

    # 6. Neon Racing Barrier Module (4m wide along X)
    def b_barrier(bm, uv):
        uv_box(bm, uv, 0, 0, 0.45, 4.0, 0.45, 0.90, 7)
        uv_box(bm, uv, -1.0, -0.24, 0.62, 1.8, 0.08, 0.24, 15)
        uv_box(bm, uv,  1.0, -0.24, 0.62, 1.8, 0.08, 0.24, 14)
        uv_box(bm, uv, 0, 0, 0.98, 4.0, 0.16, 0.14, 8)
    finish_bmesh_block("Barrier_Neon", "assets/buildings/modern_metro/barrier_neon.glb", b_barrier)

    # 7. Checkpoint / Hot Gate Neon Gantry Arch (spans 16m road width along X!)
    def b_arch(bm, uv):
        for s in (-1.0, 1.0):
            uv_box(bm, uv, s * 8.4, 0, 3.4, 1.2, 1.4, 6.8, 7)
            uv_box(bm, uv, s * 7.75, 0, 3.6, 0.25, 0.6, 5.4, 8)
        uv_box(bm, uv, 0, 0, 6.9, 18.0, 1.5, 1.1, 7)
        uv_box(bm, uv, 0, 0, 6.3, 15.4, 0.6, 0.35, 8)
        uv_box(bm, uv, 0, 0, 7.55, 8.6, 0.4, 0.45, 10)
    finish_bmesh_block("Checkpoint_Arch", "assets/buildings/modern_metro/checkpoint_arch.glb", b_arch)

    # 8. Streetlamp + Stylized Bund Tree Prop
    def b_lamp_tree(bm, uv):
        uv_cyl(bm, uv, -1.2, 0, 2.6, 0.11, 0.08, 5.2, 6, 7)
        uv_box(bm, uv, -0.7, 0, 5.1, 1.1, 0.12, 0.12, 7)
        uv_box(bm, uv, -0.2, 0, 4.92, 0.45, 0.32, 0.22, 10)
        uv_cyl(bm, uv, 1.4, 0, 1.2, 0.24, 0.18, 2.4, 6, 13)
        uv_cyl(bm, uv, 1.4, 0, 2.8, 1.35, 0.85, 1.5, 7, 12)
        uv_cyl(bm, uv, 1.4, 0, 4.0, 0.95, 0.15, 1.4, 7, 12)
    finish_bmesh_block("Streetlamp_Tree", "assets/buildings/modern_metro/streetlamp_tree.glb", b_lamp_tree)

    # 9. Track Spinning Gold Coin Prop
    def b_coin(bm, uv):
        uv_cyl(bm, uv, 0, 0, 0.55, 0.42, 0.42, 0.12, 12, 10)
        bmesh.ops.rotate(bm, cent=(0,0,0.55), matrix=bpy.data.objects.new("_t", None).matrix_world.Rotation(math.pi/2, 3, 'X'), verts=bm.verts)
        uv_box(bm, uv, 0, 0, 0.55, 0.14, 0.16, 0.42, 14)
    finish_bmesh_block("Track_Coin", "assets/buildings/modern_metro/coin.glb", b_coin)

build_driver()
build_parts()
build_modern_metro_kit()
print("=== ALL SEED ASSETS GENERATED ===")
