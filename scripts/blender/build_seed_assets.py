"""CityCart v0.2.0 high-craft seed asset builder:
1. Generates 512x512 painted Shanghai Bund / Lujiazui architectural facade atlas (palette.png)
   and 512x512 sunlit textured asphalt + lane markings + beveled curb strip (road.png).
2. Builds all 9 stylized UV-mapped urban blocks for `assets/buildings/modern_metro/`.
3. Builds a charming PopKart-style racing driver (`assets/vehicles/common/driver.glb`)
   with glossy red/white racing helmet, aero fin, goggles strap, striped racing jacket,
   fluttering golden scarf, and gloved hands.
4. Builds all 8 modular upgrade socket parts (`assets/parts/`).
"""
import math
import os
import struct
import zlib
import bpy
import bmesh
from mathutils import Matrix, Vector
import numpy as np

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
ASSETS = os.path.join(ROOT, "assets")


def write_png_rgba(path: str, img: np.ndarray):
    """Write an (H, W, 4) uint8 numpy array to a crisp PNG file."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    h, w, _ = img.shape
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        raw.extend(img[y].tobytes())
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", ihdr))
        f.write(chunk(b"IDAT", zlib.compress(bytes(raw), 6)))
        f.write(chunk(b"IEND", b""))


def generate_textures():
    """Create rich 512x512 architectural facade atlas & 512x512 racing asphalt texture."""
    # --- 1. Architectural Facade Atlas (512x512 = 4 cols x 2 rows of 128x256 tiles) ---
    # Note: glTF UV v=0 is TOP of PNG, v=1 is BOTTOM! (Blender UV v=0 is bottom -> glTF flips V automatically.)
    # Let's build in top-down pixel coords (y=0 top, y=511 bottom).
    # In Blender UV:
    #   tile (col, row) where row=0 is TOP half (Blender v in [0.5, 1.0]),
    #   row=1 is BOTTOM half (Blender v in [0.0, 0.5]).
    W, H = 512, 512
    atlas = np.zeros((H, W, 4), dtype=np.uint8)
    atlas[:, :, 3] = 255

    def fill(x0, y0, x1, y1, rgb):
        atlas[max(0, y0):min(H, y1), max(0, x0):min(W, x1), :3] = rgb

    def grad_v(x0, y0, x1, y1, c_top, c_bot):
        for y in range(max(0, y0), min(H, y1)):
            t = (y - y0) / max(1, (y1 - y0 - 1))
            c = [int(c_top[i] + (c_bot[i] - c_top[i]) * t) for i in range(3)]
            atlas[y, max(0, x0):min(W, x1), :3] = c

    # TILE (0, 0): Bund Heritage Art-Deco Limestone Facade (x: 0..128, y: 0..256)
    grad_v(0, 0, 128, 256, (242, 224, 194), (214, 190, 155))
    # Horizontal stone courses & Art-Deco cornice trim
    for y in range(0, 256, 16):
        fill(0, y, 128, y + 2, (194, 168, 134))
    fill(0, 0, 128, 12, (248, 236, 212))
    fill(0, 12, 128, 16, (162, 138, 108))
    # 3 floors of sunlit arched Bund windows with sky-blue glass sheen & warm glow
    for fl in range(3):
        wy = 28 + fl * 58
        fill(0, wy + 44, 128, wy + 48, (186, 162, 128))
        for col in range(3):
            wx = 12 + col * 38
            # Stone surround
            fill(wx - 2, wy - 2, wx + 28, wy + 40, (248, 238, 220))
            # Glass pane (gradient + warm lit variation)
            warm = (fl + col) % 3 == 1
            if warm:
                grad_v(wx, wy, wx + 26, wy + 38, (255, 226, 138), (242, 168, 72))
            else:
                grad_v(wx, wy, wx + 26, wy + 38, (74, 138, 196), (38, 78, 128))
            # Diagonal glossy reflection streak
            for k in range(18):
                px = wx + 3 + k
                py = wy + 4 + k
                if px < wx + 24 and py < wy + 36:
                    fill(px, py, px + 3, py + 2, (195, 228, 252))
            # Mullions
            fill(wx + 12, wy, wx + 14, wy + 38, (236, 224, 202))
            fill(wx, wy + 18, wx + 26, wy + 20, (236, 224, 202))
    # Ground floor cafe arcade & red-cream striped awning!
    fill(0, 200, 128, 256, (124, 98, 78))
    for s in range(0, 128, 16):
        fill(s, 200, s + 8, 220, (224, 56, 48))
        fill(s + 8, 200, s + 16, 220, (252, 246, 232))
    fill(14, 222, 54, 254, (255, 212, 118))  # Glowing cafe window
    fill(74, 222, 114, 254, (255, 212, 118))

    # TILE (1, 0): Warm Shanghai Shikumen Coral-Terracotta Brick + Teal Awning (x: 128..256, y: 0..256)
    grad_v(128, 0, 256, 256, (218, 112, 82), (186, 84, 58))
    for y in range(0, 200, 10):
        fill(128, y, 256, y + 1, (158, 68, 48))
        off = 8 if (y // 10) % 2 else 0
        for x in range(128 + off, 256, 18):
            fill(x, y, x + 1, y + 10, (164, 72, 52))
    fill(128, 0, 256, 10, (245, 228, 205))
    for fl in range(3):
        wy = 26 + fl * 58
        for col in range(3):
            wx = 140 + col * 38
            fill(wx - 3, wy - 4, wx + 29, wy + 40, (246, 234, 214))
            lit = (fl * 2 + col) % 2 == 0
            if lit:
                grad_v(wx, wy, wx + 26, wy + 36, (255, 232, 152), (248, 178, 76))
            else:
                grad_v(wx, wy, wx + 26, wy + 36, (62, 116, 168), (34, 66, 108))
            fill(wx + 12, wy, wx + 14, wy + 36, (242, 230, 212))
            fill(wx - 2, wy + 36, wx + 28, wy + 41, (92, 62, 48))
    # Ground floor shop + turquoise-white awning
    fill(128, 200, 256, 256, (72, 84, 98))
    for s in range(128, 256, 16):
        fill(s, 200, s + 8, 220, (22, 176, 168))
        fill(s + 8, 200, s + 16, 220, (248, 250, 252))
    fill(144, 224, 240, 254, (255, 222, 134))

    # TILE (2, 0): Lujiazui Sunlit Blue Glass Skyscraper Curtain Wall (x: 256..384, y: 0..256)
    grad_v(256, 0, 384, 256, (76, 168, 238), (32, 92, 168))
    # Bright cyan-white diagonal sky reflection bands across glass!
    for y in range(256):
        for x in range(256, 384):
            d = (x - 256) + y
            if (d % 96) < 18:
                atlas[y, x, :3] = np.clip(atlas[y, x, :3].astype(int) + 52, 0, 255)
    # Crisp architectural curtain wall grid & glowing floors
    for y in range(0, 256, 16):
        fill(256, y, 384, y + 3, (214, 232, 248))
        if (y // 16) % 4 == 2:
            fill(256, y + 4, 384, y + 14, (255, 228, 136))
    for x in range(256, 384, 16):
        fill(x, 0, x + 2, 256, (182, 212, 238))
    # Glowing cyan neon crown stripe at top
    fill(256, 0, 384, 10, (56, 232, 252))

    # TILE (3, 0): Golden Sunset Jin-Mao / Shanghai Tower Curtain Wall (x: 384..512, y: 0..256)
    grad_v(384, 0, 512, 256, (250, 212, 148), (112, 148, 198))
    for y in range(0, 256, 14):
        fill(384, y, 512, y + 2, (246, 232, 206))
    for x in range(384, 512, 16):
        fill(x, 0, x + 2, 256, (226, 210, 186))
    fill(384, 0, 512, 12, (255, 214, 56))
    fill(384, 120, 512, 132, (56, 228, 248))

    # TILE (0, 1): Oriental Pearl Glossy Magenta Spheres + Silver Concrete Shafts (x: 0..128, y: 256..512)
    # Upper half of tile (y 256..384): vivid rose-magenta pearl gradient with cyan observation ring!
    grad_v(0, 256, 128, 384, (255, 118, 178), (218, 42, 118))
    fill(0, 312, 128, 326, (72, 244, 255))
    fill(0, 316, 128, 322, (240, 252, 255))
    # Lower half of tile (y 384..512): crisp sunlit pearl-grey tower concrete
    grad_v(0, 384, 128, 512, (238, 242, 248), (186, 198, 216))
    for y in range(384, 512, 16):
        fill(0, y, 128, y + 2, (160, 174, 196))

    # TILE (1, 1): Vibrant PopKart Street Billboards & Trackside Racing Banners (x: 128..256, y: 256..512)
    # Top half: Golden-Red Racing Banner with diagonal stripes & glowing cyan frame
    fill(128, 256, 256, 384, (228, 48, 58))
    fill(128, 256, 256, 266, (255, 214, 42))
    fill(128, 374, 256, 384, (255, 214, 42))
    for s in range(0, 128, 16):
        fill(128 + s, 266, 128 + s + 8, 278, (252, 252, 252))
        fill(128 + s + 8, 266, 128 + s + 16, 278, (24, 30, 44))
    # Bright graphic racing arrows / chevron bars in center
    fill(142, 294, 242, 356, (24, 36, 68))
    for k in range(3):
        cx = 154 + k * 28
        fill(cx, 306, cx + 16, 344, (255, 212, 42) if k != 1 else (48, 232, 255))
    # Bottom half: Neon Cyan-Magenta Shanghai Arcade Sign + Checkered Racing Border
    grad_v(128, 384, 256, 512, (34, 196, 238), (92, 68, 218))
    fill(138, 398, 246, 498, (18, 28, 52))
    fill(144, 404, 240, 412, (255, 214, 42))
    fill(144, 484, 240, 492, (255, 86, 152))
    for k in range(4):
        fill(152 + k * 22, 424, 166 + k * 22, 470, (250, 252, 255))

    # TILE (2, 1): Lush Sunlit Arcade Foliage + Warm Wood Bark + Streetlamp Gold (x: 256..384, y: 256..512)
    # Top half (y 256..384): Vibrant sunlit lime-to-emerald canopy with leaf mottling
    grad_v(256, 256, 384, 384, (118, 218, 72), (38, 146, 68))
    rng = np.random.default_rng(42)
    for _ in range(180):
        lx = int(rng.integers(258, 380))
        ly = int(rng.integers(258, 380))
        c = (158, 238, 92) if ly < 320 else (28, 124, 56)
        fill(lx, ly, lx + 5, ly + 4, c)
    # Bottom-left (x 256..320, y 384..512): Warm wood bark
    grad_v(256, 384, 320, 512, (132, 86, 54), (96, 58, 34))
    for x in range(258, 320, 8):
        fill(x, 384, x + 2, 512, (78, 46, 26))
    # Bottom-right (x 320..384, y 384..512): Dark gunmetal lamp pole + glowing warm lantern yellow!
    fill(320, 384, 384, 448, (48, 58, 74))
    grad_v(320, 448, 384, 512, (255, 244, 156), (255, 198, 48))

    # TILE (3, 1): Viaduct Concrete + Checkered Gate + Bright Neon Accent (x: 384..512, y: 256..512)
    grad_v(384, 256, 512, 384, (222, 228, 238), (168, 178, 196))
    for y in range(256, 384, 32):
        fill(384, y, 512, y + 3, (142, 154, 172))
    # Bottom half: Emerald-Gold Checkered Hot Gate / Racing Gantry texture
    fill(384, 384, 512, 512, (28, 42, 68))
    for gy in range(384, 448, 16):
        for gx in range(384, 512, 16):
            if ((gx // 16) + (gy // 16)) % 2 == 0:
                fill(gx, gy, gx + 16, gy + 16, (250, 252, 255))
    fill(384, 448, 512, 512, (42, 228, 168))

    pal_path = os.path.join(ASSETS, "buildings", "modern_metro", "palette.png")
    write_png_rgba(pal_path, atlas)

    # --- 2. High-Res Sunlit Racing Asphalt & Curbs Texture (512x512 seamless V!) ---
    # U across road width [0.0 .. 1.0]:
    #   0.00..0.075 : Left red/white beveled racing curb
    #   0.075..0.105: Crisp white left edge line
    #   0.105..0.895: Rich speckled blue-slate racing asphalt with subtle tire-track grooves & center golden dashed line
    #   0.895..0.925: Crisp white right edge line
    #   0.925..1.00 : Right red/white beveled racing curb
    road = np.zeros((512, 512, 4), dtype=np.uint8)
    road[:, :, 3] = 255
    rng_r = np.random.default_rng(77)
    noise = rng_r.integers(-9, 10, size=(512, 512, 1))
    base_asphalt = np.array([70, 78, 92], dtype=np.int16)
    road[:, :, :3] = np.clip(base_asphalt + noise, 0, 255).astype(np.uint8)

    # Subtle twin darker rubber racing grooves where tires run (u ~ 0.30 & u ~ 0.70)
    xs = np.linspace(0.0, 1.0, 512)
    groove = np.exp(-((xs - 0.31) / 0.085) ** 2) + np.exp(-((xs - 0.69) / 0.085) ** 2)
    for c in range(3):
        road[:, :, c] = np.clip(road[:, :, c].astype(np.float32) - groove[None, :] * 12.0, 0, 255).astype(np.uint8)

    # Subtle transverse asphalt expansion seams every 128px for speed sensation
    road[0:3, :, :3] = np.clip(road[0:3, :, :3].astype(int) - 12, 0, 255)
    road[256:259, :, :3] = np.clip(road[256:259, :, :3].astype(int) - 10, 0, 255)

    # Crisp white racing shoulder lines
    road[:, 38:52, :3] = (242, 246, 252)
    road[:, 460:474, :3] = (242, 246, 252)

    # Bright golden dashed center lane divider (seamless along V: 2 dashes per 512px)
    for y0 in (24, 280):
        road[y0:y0 + 140, 250:262, :3] = (255, 208, 36)

    # Red & White vibrant PopKart racing curbs along U=[0..38] and U=[474..512]
    for seg in range(4):
        y0 = seg * 128
        y1 = y0 + 128
        c = (238, 52, 46) if seg % 2 == 0 else (248, 250, 252)
        road[y0:y1, 0:38, :3] = c
        road[y0:y1, 474:512, :3] = c
        # Crisp dark bevel seam separating curb from asphalt
        road[y0:y1, 36:39, :3] = (46, 52, 64)
        road[y0:y1, 473:476, :3] = (46, 52, 64)

    road_path = os.path.join(ASSETS, "buildings", "modern_metro", "road.png")
    write_png_rgba(road_path, road)
    return pal_path, road_path


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_mat(name, color=(0.8, 0.8, 0.8), metallic=0.0, roughness=0.5, tex_path=None):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*color, 1.0)
    bsdf.inputs["Metallic"].default_value = metallic
    bsdf.inputs["Roughness"].default_value = roughness
    if tex_path:
        img = bpy.data.images.load(tex_path, check_existing=True)
        tex = nt.nodes.new("ShaderNodeTexImage")
        tex.image = img
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    return mat


def add_uv_box(bm, center, size, u0, v0, u1, v1, roof_uv=None):
    """Add a box whose 4 vertical walls map cleanly to [u0..u1, v0..v1] (Blender V up)
    and optional roof_uv=(ru0, rv0, ru1, rv1) for top face."""
    sx, sy, sz = size
    cx, cy, cz = center
    hx, hy, hz = sx * 0.5, sy * 0.5, sz * 0.5
    verts = [
        bm.verts.new((cx - hx, cy - hy, cz - hz)),
        bm.verts.new((cx + hx, cy - hy, cz - hz)),
        bm.verts.new((cx + hx, cy + hy, cz - hz)),
        bm.verts.new((cx - hx, cy + hy, cz - hz)),
        bm.verts.new((cx - hx, cy - hy, cz + hz)),
        bm.verts.new((cx + hx, cy - hy, cz + hz)),
        bm.verts.new((cx + hx, cy + hy, cz + hz)),
        bm.verts.new((cx - hx, cy + hy, cz + hz)),
    ]
    uv_layer = bm.loops.layers.uv.verify()
    wall_faces = [
        (verts[0], verts[1], verts[5], verts[4]),  # -Y
        (verts[1], verts[2], verts[6], verts[5]),  # +X
        (verts[2], verts[3], verts[7], verts[6]),  # +Y
        (verts[3], verts[0], verts[4], verts[7]),  # -X
    ]
    uvs = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
    for fv in wall_faces:
        f = bm.faces.new(fv)
        for loop, uv in zip(f.loops, uvs):
            loop[uv_layer].uv = uv
    # Top face
    ft = bm.faces.new((verts[4], verts[5], verts[6], verts[7]))
    ru0, rv0, ru1, rv1 = roof_uv if roof_uv else (u0 + 0.02, v1 - 0.04, u0 + 0.06, v1 - 0.01)
    for loop, uv in zip(ft.loops, [(ru0, rv0), (ru1, rv0), (ru1, rv1), (ru0, rv1)]):
        loop[uv_layer].uv = uv


def add_uv_sphere(bm, center, radius, segs, rings, u0, v0, u1, v1):
    res = bmesh.ops.create_uvsphere(bm, u_segments=segs, v_segments=rings, radius=radius, matrix=Matrix.Translation(center))
    uv_layer = bm.loops.layers.uv.verify()
    vset = set(res["verts"])
    for f in bm.faces:
        if all(v in vset for v in f.verts):
            for loop in f.loops:
                p = loop.vert.co - Vector(center)
                u = u0 + ((math.atan2(p.y, p.x) / (2.0 * math.pi)) + 0.5) * (u1 - u0)
                v = v0 + ((p.z / max(radius, 1e-4)) * 0.5 + 0.5) * (v1 - v0)
                loop[uv_layer].uv = (max(u0 + 0.004, min(u1 - 0.004, u)), max(v0 + 0.004, min(v1 - 0.004, v)))


def add_uv_cyl(bm, center, r_bot, r_top, depth, segs, u0, v0, u1, v1, rot=(0.0, 0.0, 0.0)):
    mat = Matrix.Translation(center) @ Matrix.Rotation(rot[0], 4, "X") @ Matrix.Rotation(rot[1], 4, "Y") @ Matrix.Rotation(rot[2], 4, "Z")
    res = bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=segs, radius1=r_bot, radius2=r_top, depth=depth, matrix=mat)
    uv_layer = bm.loops.layers.uv.verify()
    vset = set(res["verts"])
    for f in bm.faces:
        if all(v in vset for v in f.verts):
            for loop in f.loops:
                loop[uv_layer].uv = ((u0 + u1) * 0.5, (v0 + v1) * 0.5)


def export_glb(path: str):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_normals=True,
        export_texcoords=True,
        export_materials="EXPORT",
    )


def finish_bm_object(name, bm, mat):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    obj.data.materials.append(mat)
    bpy.context.collection.objects.link(obj)
    return obj


def build_modern_metro_kit(pal_path: str):
    kit_dir = os.path.join(ASSETS, "buildings", "modern_metro")

    # UV helper for 4 cols x 2 rows atlas (Blender V=0 is bottom, V=1 is top)
    # row 0 = top half (v in 0.5..1.0), row 1 = bottom half (v in 0.0..0.5)
    def tile(col, row):
        u0 = col * 0.25 + 0.004
        u1 = (col + 1) * 0.25 - 0.004
        v0 = (1 - row) * 0.5 + 0.004
        v1 = (2 - row) * 0.5 - 0.004
        return (u0, v0, u1, v1)

    T_BUND = tile(0, 0)
    T_BRICK = tile(1, 0)
    T_GLASS = tile(2, 0)
    T_GOLD = tile(3, 0)
    T_PEARL_PINK = (0.01, 0.26, 0.24, 0.49)
    T_PEARL_CONC = (0.01, 0.01, 0.24, 0.24)
    T_SIGN_RED = (0.26, 0.26, 0.49, 0.49)
    T_SIGN_NEON = (0.26, 0.01, 0.49, 0.24)
    T_LEAF = (0.51, 0.26, 0.74, 0.49)
    T_BARK = (0.51, 0.01, 0.61, 0.24)
    T_POLE = (0.64, 0.14, 0.74, 0.24)
    T_LAMP = (0.64, 0.01, 0.74, 0.11)
    T_CONC = (0.76, 0.26, 0.99, 0.49)
    T_GATE_CHECK = (0.76, 0.13, 0.99, 0.24)
    T_GATE_NEON = (0.76, 0.01, 0.99, 0.11)

    # 1. street_low_a: Bund Art-Deco Heritage Building (stepped roofline, stone cornice, arched windows, cafe awning)
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.55)
    bm = bmesh.new()
    add_uv_box(bm, (0, 0, 5.5), (10.2, 8.6, 11.0), *T_BUND)
    # Stone cornice overhang
    add_uv_box(bm, (0, 0, 11.2), (10.9, 9.2, 0.7), *T_CONC)
    # Art-Deco stepped roof penthouse & clock parapet
    add_uv_box(bm, (0, 0, 12.8), (6.4, 5.6, 2.6), *T_BUND)
    add_uv_box(bm, (0, 0, 14.3), (7.0, 6.0, 0.5), *T_CONC)
    # Street-level colorful racing sponsor signboard on front face
    add_uv_box(bm, (0, -4.55, 3.2), (5.2, 0.35, 1.3), *T_SIGN_RED)
    finish_bm_object("street_low_a", bm, mat)
    export_glb(os.path.join(kit_dir, "street_low_a.glb"))

    # 2. street_low_b: Shanghai Warm Red-Brick Shikumen + Rooftop Glowing Neon Billboard
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.58)
    bm = bmesh.new()
    add_uv_box(bm, (0, 0, 5.2), (10.8, 8.4, 10.4), *T_BRICK)
    add_uv_box(bm, (0, 0, 10.7), (11.3, 8.9, 0.6), *T_CONC)
    # Vibrant rooftop Shanghai Neon Billboard!
    add_uv_box(bm, (-2.8, -3.5, 12.2), (0.35, 0.35, 2.4), *T_POLE)
    add_uv_box(bm, (2.8, -3.5, 12.2), (0.35, 0.35, 2.4), *T_POLE)
    add_uv_box(bm, (0, -3.5, 13.6), (8.2, 0.55, 3.4), *T_SIGN_NEON)
    finish_bm_object("street_low_b", bm, mat)
    export_glb(os.path.join(kit_dir, "street_low_b.glb"))

    # 3. tower_glass_a: Lujiazui Stepped Art-Deco Glass Skyscraper (Jin Mao / SWFC inspired)
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.25, metallic=0.2)
    bm = bmesh.new()
    add_uv_box(bm, (0, 0, 11.0), (12.4, 12.4, 22.0), *T_GLASS)
    add_uv_box(bm, (0, 0, 27.5), (9.4, 9.4, 12.0), *T_GOLD)
    add_uv_box(bm, (0, 0, 36.8), (6.2, 6.2, 7.0), *T_GLASS)
    add_uv_box(bm, (0, 0, 41.8), (3.4, 3.4, 3.4), *T_GOLD)
    add_uv_cyl(bm, (0, 0, 46.8), 0.45, 0.08, 7.0, 6, *T_PEARL_CONC)
    finish_bm_object("tower_glass_a", bm, mat)
    export_glb(os.path.join(kit_dir, "tower_glass_a.glb"))

    # 4. tower_pearl: Iconic Oriental Pearl TV Tower!
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.28, metallic=0.18)
    bm = bmesh.new()
    # Grand circular base podium
    add_uv_cyl(bm, (0, 0, 2.0), 8.2, 7.2, 4.0, 12, *T_PEARL_CONC)
    # 3 angled tripod support legs + 3 core shafts
    for i in range(3):
        a = i * (2.0 * math.pi / 3.0)
        cx, cy = math.cos(a) * 4.8, math.sin(a) * 4.8
        add_uv_cyl(bm, (cx * 0.72, cy * 0.72, 10.0), 1.15, 0.95, 19.0, 8, *T_PEARL_CONC,
                   rot=(-math.sin(a) * 0.28, math.cos(a) * 0.28, 0.0))
        add_uv_cyl(bm, (math.cos(a) * 2.1, math.sin(a) * 2.1, 21.0), 0.85, 0.85, 36.0, 8, *T_PEARL_CONC)
    # Lower giant glossy magenta pearl sphere!
    add_uv_sphere(bm, (0, 0, 18.5), 6.2, 10, 7, *T_PEARL_PINK)
    # Upper glossy magenta pearl sphere!
    add_uv_sphere(bm, (0, 0, 39.0), 4.4, 10, 6, *T_PEARL_PINK)
    # Upper space capsule + tall silver needle spire
    add_uv_cyl(bm, (0, 0, 46.0), 1.1, 0.8, 6.0, 6, *T_PEARL_CONC)
    add_uv_sphere(bm, (0, 0, 49.5), 2.0, 8, 5, *T_PEARL_PINK)
    add_uv_cyl(bm, (0, 0, 58.0), 0.55, 0.08, 15.0, 5, *T_PEARL_CONC)
    finish_bm_object("tower_pearl", bm, mat)
    export_glb(os.path.join(kit_dir, "tower_pearl.glb"))

    # 5. streetlamp_tree: Lush Multi-Puff Arcade Tree + Curved Bund Streetlamp!
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.62)
    bm = bmesh.new()
    # Planter curb box + warm trunk
    add_uv_box(bm, (0, 0, 0.22), (1.35, 1.35, 0.44), *T_CONC)
    add_uv_cyl(bm, (0, 0, 1.55), 0.30, 0.22, 2.6, 7, *T_BARK)
    # 3 lush overlapping stylized rounded foliage puffs (lightweight for 60 FPS handheld!)
    add_uv_sphere(bm, (0.0, 0.0, 3.7), 1.55, 7, 4, *T_LEAF)
    add_uv_sphere(bm, (0.95, 0.35, 3.15), 1.10, 6, 4, *T_LEAF)
    add_uv_sphere(bm, (-0.85, -0.40, 3.25), 1.15, 6, 4, *T_LEAF)
    # Elegant Bund streetlamp next to tree
    add_uv_cyl(bm, (2.3, 0.0, 2.7), 0.14, 0.10, 5.4, 5, *T_POLE)
    add_uv_box(bm, (1.65, 0.0, 5.35), (1.45, 0.14, 0.14), *T_POLE)
    add_uv_sphere(bm, (1.0, 0.0, 5.18), 0.32, 6, 4, *T_LAMP)
    finish_bm_object("streetlamp_tree", bm, mat)
    export_glb(os.path.join(kit_dir, "streetlamp_tree.glb"))

    # 6. viaduct_pillar
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.65)
    bm = bmesh.new()
    add_uv_box(bm, (0, 0, 5.0), (2.2, 2.2, 10.0), *T_CONC)
    add_uv_box(bm, (0, 0, 9.6), (5.4, 2.6, 1.1), *T_CONC)
    finish_bm_object("viaduct_pillar", bm, mat)
    export_glb(os.path.join(kit_dir, "viaduct_pillar.glb"))

    # 7. barrier_neon (Trackside Racing Sponsor Ad-Board!)
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.45)
    bm = bmesh.new()
    add_uv_box(bm, (0, 0, 0.65), (5.8, 0.45, 1.3), *T_SIGN_RED)
    finish_bm_object("barrier_neon", bm, mat)
    export_glb(os.path.join(kit_dir, "barrier_neon.glb"))

    # 8. checkpoint_arch
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.35)
    bm = bmesh.new()
    add_uv_box(bm, (-8.5, 0, 3.2), (1.0, 1.0, 6.4), *T_POLE)
    add_uv_box(bm, (8.5, 0, 3.2), (1.0, 1.0, 6.4), *T_POLE)
    add_uv_box(bm, (0, 0, 6.1), (18.4, 1.1, 1.25), *T_GATE_CHECK)
    add_uv_box(bm, (0, 0, 6.95), (17.6, 0.9, 0.45), *T_GATE_NEON)
    finish_bm_object("checkpoint_arch", bm, mat)
    export_glb(os.path.join(kit_dir, "checkpoint_arch.glb"))

    # 9. coin
    clear_scene()
    mat = make_mat("Mat_Kit", tex_path=pal_path, roughness=0.25, metallic=0.6)
    bm = bmesh.new()
    add_uv_cyl(bm, (0, 0, 0), 0.55, 0.55, 0.16, 12, *T_LAMP, rot=(math.pi / 2.0, 0.0, 0.0))
    finish_bm_object("coin", bm, mat)
    export_glb(os.path.join(kit_dir, "coin.glb"))


def build_popkart_driver():
    """Charming PopKart racing driver that looks awesome from the rear chase cam AND showroom!"""
    clear_scene()
    m_helmet_w = make_mat("Mat_HelmetWhite", (0.96, 0.97, 0.99), roughness=0.18)
    m_helmet_r = make_mat("Mat_HelmetRed", (0.92, 0.18, 0.16), roughness=0.20)
    m_visor = make_mat("Mat_Visor", (0.08, 0.14, 0.24), metallic=0.45, roughness=0.12)
    m_suit = make_mat("Mat_Suit", (0.12, 0.36, 0.84), roughness=0.55)
    m_gold = make_mat("Mat_ScarfGold", (0.98, 0.78, 0.10), roughness=0.42)
    m_glove = make_mat("Mat_Glove", (0.94, 0.22, 0.18), roughness=0.45)

    def add_prim(name, mat, fn):
        bm = bmesh.new()
        fn(bm)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        mesh = bpy.data.meshes.new(name)
        bm.to_mesh(mesh)
        bm.free()
        obj = bpy.data.objects.new(name, mesh)
        obj.data.materials.append(mat)
        bpy.context.collection.objects.link(obj)
        return obj

    # Torso racing jacket (cobalt blue) with tapered shoulders
    add_prim("Torso", m_suit, lambda bm: bmesh.ops.create_cube(
        bm, size=1.0, matrix=Matrix.Translation((0.0, 0.02, 0.22)) @ Matrix.Diagonal((0.46, 0.32, 0.44, 1.0))
    ))
    # Twin white racing stripes down back & shoulders (looks awesome from rear chase camera!)
    for sx in (-0.11, 0.11):
        add_prim(f"Stripe_{sx}", m_helmet_w, lambda bm, sx=sx: bmesh.ops.create_cube(
            bm, size=1.0, matrix=Matrix.Translation((sx, 0.03, 0.23)) @ Matrix.Diagonal((0.065, 0.34, 0.45, 1.0))
        ))
    # Fluttering golden racing scarf around collar + trailing tail behind back (+Y is rear in Blender)
    add_prim("ScarfCollar", m_gold, lambda bm: bmesh.ops.create_cone(
        bm, cap_ends=True, segments=10, radius1=0.24, radius2=0.21, depth=0.11,
        matrix=Matrix.Translation((0.0, 0.02, 0.44))
    ))
    add_prim("ScarfTailA", m_gold, lambda bm: bmesh.ops.create_cube(
        bm, size=1.0,
        matrix=Matrix.Translation((0.12, 0.28, 0.40)) @ Matrix.Rotation(-0.28, 4, "X") @ Matrix.Rotation(-0.22, 4, "Z") @ Matrix.Diagonal((0.12, 0.34, 0.045, 1.0))
    ))
    add_prim("ScarfTailB", m_gold, lambda bm: bmesh.ops.create_cube(
        bm, size=1.0,
        matrix=Matrix.Translation((-0.08, 0.25, 0.36)) @ Matrix.Rotation(-0.42, 4, "X") @ Matrix.Rotation(0.18, 4, "Z") @ Matrix.Diagonal((0.10, 0.28, 0.04, 1.0))
    ))
    # Oversized PopKart stylized racing helmet (white glossy shell)
    add_prim("HelmetShell", m_helmet_w, lambda bm: bmesh.ops.create_uvsphere(
        bm, u_segments=14, v_segments=10, radius=0.31,
        matrix=Matrix.Translation((0.0, 0.0, 0.72)) @ Matrix.Diagonal((1.0, 1.08, 0.96, 1.0))
    ))
    # Bold crimson racing center stripe + rear aero spoiler crest on helmet!
    add_prim("HelmetStripe", m_helmet_r, lambda bm: bmesh.ops.create_cube(
        bm, size=1.0,
        matrix=Matrix.Translation((0.0, 0.03, 0.88)) @ Matrix.Rotation(-0.18, 4, "X") @ Matrix.Diagonal((0.11, 0.56, 0.30, 1.0))
    ))
    add_prim("HelmetSpoiler", m_helmet_r, lambda bm: bmesh.ops.create_cube(
        bm, size=1.0,
        matrix=Matrix.Translation((0.0, 0.30, 0.82)) @ Matrix.Rotation(0.32, 4, "X") @ Matrix.Diagonal((0.28, 0.16, 0.05, 1.0))
    ))
    # Wrap-around glossy dark racing visor & goggle band (visible from front AND sides/rear!)
    add_prim("Visor", m_visor, lambda bm: bmesh.ops.create_cone(
        bm, cap_ends=False, segments=14, radius1=0.325, radius2=0.315, depth=0.14,
        matrix=Matrix.Translation((0.0, -0.02, 0.72))
    ))
    # Arms reaching forward (-Y) + red racing gloves gripping steering wheel
    for sx in (-1.0, 1.0):
        add_prim(f"Arm_{sx}", m_suit, lambda bm, sx=sx: bmesh.ops.create_cone(
            bm, cap_ends=True, segments=8, radius1=0.075, radius2=0.065, depth=0.36,
            matrix=Matrix.Translation((sx * 0.28, -0.14, 0.30)) @ Matrix.Rotation(1.32, 4, "X") @ Matrix.Rotation(-sx * 0.25, 4, "Z")
        ))
        add_prim(f"Glove_{sx}", m_glove, lambda bm, sx=sx: bmesh.ops.create_uvsphere(
            bm, u_segments=8, v_segments=6, radius=0.075,
            matrix=Matrix.Translation((sx * 0.22, -0.32, 0.34))
        ))

    export_glb(os.path.join(ASSETS, "vehicles", "common", "driver.glb"))


def build_parts():
    parts_root = os.path.join(ASSETS, "parts")
    specs = [
        ("engine/stock/part.glb", (0.55, 0.58, 0.64), "box_engine"),
        ("engine/turbo/part.glb", (0.88, 0.22, 0.18), "turbo"),
        ("wheels/stock/part.glb", (0.16, 0.18, 0.22), "wheel"),
        ("wheels/slick_gold/part.glb", (0.94, 0.74, 0.14), "wheel_gold"),
        ("nitro/single/part.glb", (0.18, 0.72, 0.94), "nitro_single"),
        ("nitro/twin_chrome/part.glb", (0.86, 0.90, 0.96), "nitro_twin"),
        ("wing/ducktail/part.glb", (0.14, 0.16, 0.20), "ducktail"),
        ("wing/carbon_gt/part.glb", (0.16, 0.18, 0.22), "gt_wing"),
    ]
    for rel, col, kind in specs:
        clear_scene()
        m_main = make_mat("Mat_Part", col, metallic=0.35, roughness=0.28)
        m_acc = make_mat("Mat_Accent", (0.98, 0.78, 0.10), metallic=0.45, roughness=0.22)
        m_cyan = make_mat("Mat_Glow", (0.12, 0.84, 0.98), metallic=0.1, roughness=0.2)

        def add(name, mat, fn):
            bm = bmesh.new()
            fn(bm)
            bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
            mesh = bpy.data.meshes.new(name)
            bm.to_mesh(mesh)
            bm.free()
            o = bpy.data.objects.new(name, mesh)
            o.data.materials.append(mat)
            bpy.context.collection.objects.link(o)

        if kind == "box_engine":
            add("Eng", m_main, lambda bm: bmesh.ops.create_cube(bm, size=1.0, matrix=Matrix.Diagonal((0.46, 0.42, 0.26, 1.0))))
        elif kind == "turbo":
            add("Block", m_main, lambda bm: bmesh.ops.create_cube(bm, size=1.0, matrix=Matrix.Diagonal((0.46, 0.44, 0.28, 1.0))))
            add("Intake", m_cyan, lambda bm: bmesh.ops.create_cube(bm, size=1.0, matrix=Matrix.Translation((0, -0.18, 0.18)) @ Matrix.Diagonal((0.36, 0.16, 0.14, 1.0))))
            for sx in (-0.24, 0.24):
                add(f"Snail_{sx}", m_acc, lambda bm, sx=sx: bmesh.ops.create_cone(
                    bm, cap_ends=True, segments=10, radius1=0.14, radius2=0.14, depth=0.10,
                    matrix=Matrix.Translation((sx, 0.0, 0.18)) @ Matrix.Rotation(math.pi / 2, 4, "Y")
                ))
        elif kind in ("wheel", "wheel_gold"):
            add("Tire", make_mat("Tire", (0.12, 0.13, 0.15), roughness=0.8), lambda bm: bmesh.ops.create_cone(
                bm, cap_ends=True, segments=14, radius1=0.32, radius2=0.32, depth=0.26,
                matrix=Matrix.Rotation(math.pi / 2, 4, "Y")
            ))
            add("Rim", m_main, lambda bm: bmesh.ops.create_cone(
                bm, cap_ends=True, segments=10, radius1=0.20, radius2=0.20, depth=0.28,
                matrix=Matrix.Rotation(math.pi / 2, 4, "Y")
            ))
        elif kind == "nitro_single":
            add("Tank", m_main, lambda bm: bmesh.ops.create_cone(
                bm, cap_ends=True, segments=10, radius1=0.12, radius2=0.12, depth=0.46,
                matrix=Matrix.Rotation(math.pi / 2, 4, "X")
            ))
        elif kind == "nitro_twin":
            for sx in (-0.22, 0.22):
                add(f"Tank_{sx}", m_main, lambda bm, sx=sx: bmesh.ops.create_cone(
                    bm, cap_ends=True, segments=10, radius1=0.12, radius2=0.11, depth=0.52,
                    matrix=Matrix.Translation((sx, 0, 0)) @ Matrix.Rotation(math.pi / 2, 4, "X")
                ))
                add(f"Noz_{sx}", m_cyan, lambda bm, sx=sx: bmesh.ops.create_cone(
                    bm, cap_ends=True, segments=10, radius1=0.10, radius2=0.13, depth=0.10,
                    matrix=Matrix.Translation((sx, 0.28, 0)) @ Matrix.Rotation(math.pi / 2, 4, "X")
                ))
        elif kind == "ducktail":
            add("Lip", m_main, lambda bm: bmesh.ops.create_cube(
                bm, size=1.0, matrix=Matrix.Rotation(0.35, 4, "X") @ Matrix.Diagonal((1.05, 0.24, 0.08, 1.0))
            ))
        elif kind == "gt_wing":
            for sx in (-0.34, 0.34):
                add(f"Strut_{sx}", m_main, lambda bm, sx=sx: bmesh.ops.create_cube(
                    bm, size=1.0, matrix=Matrix.Translation((sx, 0.0, 0.16)) @ Matrix.Diagonal((0.05, 0.16, 0.34, 1.0))
                ))
            add("Blade", m_main, lambda bm: bmesh.ops.create_cube(
                bm, size=1.0, matrix=Matrix.Translation((0.0, 0.04, 0.34)) @ Matrix.Rotation(0.14, 4, "X") @ Matrix.Diagonal((1.38, 0.28, 0.05, 1.0))
            ))
            for sx in (-0.70, 0.70):
                add(f"End_{sx}", make_mat("EndRed", (0.92, 0.20, 0.18), roughness=0.3), lambda bm, sx=sx: bmesh.ops.create_cube(
                    bm, size=1.0, matrix=Matrix.Translation((sx, 0.04, 0.34)) @ Matrix.Diagonal((0.04, 0.34, 0.22, 1.0))
                ))
        export_glb(os.path.join(parts_root, rel))


def main():
    pal_path, road_path = generate_textures()
    print(f"Generated textures: {pal_path} and {road_path}")
    build_modern_metro_kit(pal_path)
    build_popkart_driver()
    build_parts()
    print("ALL v0.2.0 seed assets rebuilt successfully!")


if __name__ == "__main__":
    main()
