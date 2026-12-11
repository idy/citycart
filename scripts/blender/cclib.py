"""Shared helpers for the CityCart Blender asset generators.

Imported by the build_*.py scripts (they add this directory to sys.path).
Blender convention used everywhere: -Y forward (exports as glTF +Z), +X right,
+Z up, Z=0 ground.  The game loader reads only baseColorFactor (vertex lit),
so every material must read correctly from its base colour alone.
"""
import math
import os

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

BLENDER_DIR = os.path.dirname(os.path.abspath(__file__))
REPO_ROOT = os.path.abspath(os.path.join(BLENDER_DIR, "..", ".."))
ASSETS = os.path.join(REPO_ROOT, "assets")

CJK_FONTS = [
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc",
    "C:/Windows/Fonts/msyhbd.ttc",
]


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def scene():
    return bpy.context.scene


# ---------------------------------------------------------------- materials
def mat(name, color, metallic=0.0, roughness=0.45, coat=0.0, emission=None, strength=0.0):
    m = bpy.data.materials.get(name)
    if m is not None:
        return m
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1.0)
    b.inputs["Metallic"].default_value = metallic
    b.inputs["Roughness"].default_value = roughness
    if coat > 0:
        b.inputs["Coat Weight"].default_value = coat
        b.inputs["Coat Roughness"].default_value = 0.12
    if emission is not None:
        b.inputs["Emission Color"].default_value = (*emission, 1.0)
        b.inputs["Emission Strength"].default_value = strength
    return m


def image_from_array(name, arr):
    """arr: (H, W, 4) float32 0..1, row 0 = TOP of the image. Packed into the .blend/GLB."""
    h, w, _ = arr.shape
    img = bpy.data.images.new(name, width=w, height=h, alpha=True)
    img.pixels.foreach_set(np.ascontiguousarray(arr[::-1]).astype(np.float32).ravel())
    img.pack()
    return img


def tex_mat(name, img, roughness=0.35, metallic=0.0, interpolation="Linear"):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    b = nt.nodes["Principled BSDF"]
    t = nt.nodes.new("ShaderNodeTexImage")
    t.image = img
    t.interpolation = interpolation
    t.extension = "EXTEND"
    nt.links.new(t.outputs["Color"], b.inputs["Base Color"])
    b.inputs["Roughness"].default_value = roughness
    b.inputs["Metallic"].default_value = metallic
    return m


# ---------------------------------------------------------------- objects
def link(obj):
    scene().collection.objects.link(obj)
    return obj


def obj_from_bm(name, bm, material=None, smooth=True, split=40.0):
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    o = link(bpy.data.objects.new(name, me))
    if material is not None:
        o.data.materials.append(material)
    return finish(o, smooth=smooth, split=split)


def apply_mod(o, mod):
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.modifier_apply(modifier=mod.name)


def finish(o, smooth=True, split=40.0):
    for p in o.data.polygons:
        p.use_smooth = smooth
    if smooth and split is not None:
        m = o.modifiers.new("ES", "EDGE_SPLIT")
        m.split_angle = math.radians(split)
        apply_mod(o, m)
    return o


def bevel(o, width, segments=1, angle=32.0):
    if width <= 0:
        return o
    m = o.modifiers.new("BV", "BEVEL")
    m.width = width
    m.segments = segments
    m.limit_method = "ANGLE"
    m.angle_limit = math.radians(angle)
    m.harden_normals = False
    apply_mod(o, m)
    return o


def join(name, objs, parent=None):
    objs = [o for o in objs if o is not None]
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1:
        bpy.ops.object.join()
    r = bpy.context.view_layer.objects.active
    r.name = name
    r.data.name = name + "_Mesh"
    if parent is not None:
        r.parent = parent
    bpy.ops.object.select_all(action="DESELECT")
    return r


def empty(name, loc=(0, 0, 0), parent=None):
    e = link(bpy.data.objects.new(name, None))
    e.empty_display_size = 0.1
    e.location = loc
    if parent is not None:
        e.parent = parent
    return e


def transform(o, loc=(0, 0, 0), rot=(0, 0, 0), scale=(1, 1, 1)):
    """Bake a transform into the mesh data."""
    m = Matrix.LocRotScale(Vector(loc), Matrix.Rotation(rot[2], 3, "Z") @ Matrix.Rotation(rot[1], 3, "Y") @ Matrix.Rotation(rot[0], 3, "X"), Vector(scale))
    o.data.transform(m)
    o.data.update()
    return o


# ---------------------------------------------------------------- primitives
def box(name, center, size, material, bev=0.0, segs=1, rot=(0, 0, 0), split=38.0):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=Vector(size), verts=bm.verts)
    o = obj_from_bm(name, bm, material, split=None)
    bevel(o, bev, segs)
    transform(o, center, rot)
    return finish(o, split=split)


def prism(name, pts, depth_vec, material, bev=0.0, segs=1, split=38.0, angle=32.0):
    """Extrude a planar polygon (list of 3D points) along depth_vec; bevelled."""
    bm = bmesh.new()
    a = [bm.verts.new(Vector(p)) for p in pts]
    d = Vector(depth_vec)
    b = [bm.verts.new(Vector(p) + d) for p in pts]
    bm.faces.new(a)
    bm.faces.new(list(reversed(b)))
    n = len(pts)
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((a[i], a[j], b[j], b[i]))
    o = obj_from_bm(name, bm, material, split=None)
    bevel(o, bev, segs, angle)
    return finish(o, split=split)


def extrude_yz(name, yz, x0, x1, material, bev=0.0, segs=1, split=38.0, angle=32.0):
    """Side-profile polygon in the YZ plane extruded across X from x0 to x1."""
    return prism(name, [(x0, y, z) for (y, z) in yz], (x1 - x0, 0, 0), material, bev, segs, split, angle)


def cyl(name, center, radius, depth, material, verts=12, axis="Z", r2=None, caps=True, split=35.0):
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=caps, cap_tris=False, segments=verts, radius1=radius,
                          radius2=radius if r2 is None else r2, depth=depth)
    o = obj_from_bm(name, bm, material, split=None)
    rot = {"Z": (0, 0, 0), "X": (0, math.pi / 2, 0), "Y": (math.pi / 2, 0, 0)}[axis]
    transform(o, center, rot)
    return finish(o, split=split)


def sphere(name, center, radius, material, segs=12, rings=8, scale=(1, 1, 1), split=None):
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=segs, v_segments=rings, radius=radius)
    o = obj_from_bm(name, bm, material, split=None)
    transform(o, center, (0, 0, 0), scale)
    return finish(o, split=split)


def torus(name, center, major, minor, material, seg=16, mseg=6, axis="X", split=None):
    bm = bmesh.new()
    rows = []
    for i in range(seg):
        a = i / seg * math.tau
        ring = []
        for j in range(mseg):
            b = j / mseg * math.tau
            r = major + minor * math.cos(b)
            ring.append(bm.verts.new((r * math.cos(a), r * math.sin(a), minor * math.sin(b))))
        rows.append(ring)
    for i in range(seg):
        r0, r1 = rows[i], rows[(i + 1) % seg]
        for j in range(mseg):
            k = (j + 1) % mseg
            bm.faces.new((r0[j], r1[j], r1[k], r0[k]))
    o = obj_from_bm(name, bm, material, split=None)
    rot = {"Z": (0, 0, 0), "X": (0, math.pi / 2, 0), "Y": (math.pi / 2, 0, 0)}[axis]
    transform(o, center, rot)
    return finish(o, split=split)


def lathe(name, profile, segs, material, axis="X", center=(0, 0, 0), closed=False, cap_start=False,
          cap_end=False, split=38.0, arc=None):
    """Revolve (axial, radius) profile points around an axis. arc=(a0, a1) for partial sweeps."""
    bm = bmesh.new()
    full = arc is None
    n_steps = segs if full else segs + 1
    rings = []
    for s in range(n_steps):
        a = (s / segs) * math.tau if full else arc[0] + (arc[1] - arc[0]) * s / segs
        ca, sa = math.cos(a), math.sin(a)
        ring = []
        for (ax, r) in profile:
            if axis == "X":
                p = (ax, r * ca, r * sa)
            elif axis == "Y":
                p = (r * ca, ax, r * sa)
            else:
                p = (r * ca, r * sa, ax)
            ring.append(bm.verts.new(p))
        rings.append(ring)
    n = len(profile)
    loops = segs
    for s in range(loops):
        r0 = rings[s]
        r1 = rings[(s + 1) % n_steps] if full else rings[s + 1]
        for j in range(n - 1):
            if profile[j][1] < 1e-6 and profile[j + 1][1] < 1e-6:
                continue
            bm.faces.new((r0[j], r0[j + 1], r1[j + 1], r1[j]))
        if closed:
            bm.faces.new((r0[-1], r0[0], r1[0], r1[-1]))
    if full and cap_start and profile[0][1] > 1e-6:
        bm.faces.new([r[0] for r in rings])
    if full and cap_end and profile[-1][1] > 1e-6:
        bm.faces.new([r[-1] for r in rings])
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    o = obj_from_bm(name, bm, material, split=None)
    transform(o, center)
    return finish(o, split=split)


def tube(name, pts, radius, material, sides=6, closed=False, caps=True, split=50.0, radii=None, smooth_pts=0):
    """Polyline tube with real (parallel-transport) frames. radii: optional per-point radius."""
    P = [Vector(p) for p in pts]
    if smooth_pts > 0 and len(P) >= 3:
        P = catmull(P, smooth_pts, closed)
        if radii is not None:
            radii = np.interp(np.linspace(0, 1, len(P)), np.linspace(0, 1, len(radii)), radii).tolist()
    n = len(P)
    R = radii if radii is not None else [radius] * n
    tangents = []
    for i in range(n):
        if closed:
            t = P[(i + 1) % n] - P[i - 1]
        else:
            t = P[min(i + 1, n - 1)] - P[max(i - 1, 0)]
        tangents.append(t.normalized())
    ref = Vector((0, 0, 1)) if abs(tangents[0].z) < 0.9 else Vector((1, 0, 0))
    u = tangents[0].cross(ref).normalized()
    bm = bmesh.new()
    rings = []
    for i in range(n):
        t = tangents[i]
        u = (u - t * u.dot(t)).normalized()
        v = t.cross(u)
        ring = []
        for k in range(sides):
            a = k / sides * math.tau + math.pi / sides
            ring.append(bm.verts.new(P[i] + (u * math.cos(a) + v * math.sin(a)) * R[i]))
        rings.append(ring)
    segs = n if closed else n - 1
    for i in range(segs):
        r0, r1 = rings[i], rings[(i + 1) % n]
        for k in range(sides):
            k1 = (k + 1) % sides
            bm.faces.new((r0[k], r0[k1], r1[k1], r1[k]))
    if caps and not closed:
        bm.faces.new(list(reversed(rings[0])))
        bm.faces.new(rings[-1])
    return obj_from_bm(name, bm, material, split=split)


def catmull(P, sub, closed=False):
    out = []
    n = len(P)
    rng = range(n) if closed else range(n - 1)
    for i in rng:
        p0 = P[i - 1] if (closed or i > 0) else P[i]
        p1 = P[i]
        p2 = P[(i + 1) % n]
        p3 = P[(i + 2) % n] if (closed or i + 2 < n) else P[(i + 1) % n]
        for s in range(sub):
            t = s / sub
            t2, t3 = t * t, t * t * t
            out.append(0.5 * ((2 * p1) + (-p0 + p2) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t2 + (-p0 + 3 * p1 - 3 * p2 + p3) * t3))
    if not closed:
        out.append(P[-1])
    return out


def loft(name, sections, material, closed_sections=True, cap_start=True, cap_end=True, split=40.0):
    """Skin a list of equal-length 3D point rings."""
    bm = bmesh.new()
    rings = [[bm.verts.new(Vector(p)) for p in sec] for sec in sections]
    m = len(sections[0])
    for i in range(len(rings) - 1):
        r0, r1 = rings[i], rings[i + 1]
        rng = range(m) if closed_sections else range(m - 1)
        for k in rng:
            k1 = (k + 1) % m
            bm.faces.new((r0[k], r0[k1], r1[k1], r1[k]))
    if closed_sections and cap_start:
        bm.faces.new(list(reversed(rings[0])))
    if closed_sections and cap_end:
        bm.faces.new(rings[-1])
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    return obj_from_bm(name, bm, material, split=split)


def uv_quad(name, corners, material, uv=((0, 0), (1, 0), (1, 1), (0, 1)), thickness=0.0):
    """Single textured quad (corners CCW as seen from the front). uv in Blender convention (v up)."""
    bm = bmesh.new()
    vs = [bm.verts.new(Vector(c)) for c in corners]
    f = bm.faces.new(vs)
    lay = bm.loops.layers.uv.new("UVMap")
    for loop, v in zip(f.loops, vs):
        loop[lay].uv = uv[vs.index(v)]
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    o = link(bpy.data.objects.new(name, me))
    o.data.materials.append(material)
    for p in o.data.polygons:
        p.use_smooth = False
    return o


def ngon(name, pts, material):
    """Single flat face (winding decides the normal)."""
    bm = bmesh.new()
    bm.faces.new([bm.verts.new(Vector(p)) for p in pts])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    o = link(bpy.data.objects.new(name, me))
    o.data.materials.append(material)
    return o


def tri_count(objs=None):
    objs = objs if objs is not None else [o for o in bpy.data.objects if o.type == "MESH"]
    t = 0
    for o in objs:
        o.data.calc_loop_triangles()
        t += len(o.data.loop_triangles)
    return t


def export_glb(path, objs=None):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    if objs is not None:
        bpy.ops.object.select_all(action="DESELECT")
        for o in objs:
            o.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=path,
        export_format="GLB",
        use_selection=objs is not None,
        export_yup=True,
        export_apply=True,
        export_texcoords=True,
        export_normals=True,
        export_materials="EXPORT",
        export_image_format="AUTO",
        export_extras=False,
        export_cameras=False,
        export_lights=False,
    )
    return os.path.getsize(path)


# ---------------------------------------------------------------- text bitmaps
def text_coverage(text, height_px, font_paths=CJK_FONTS, bold=0.0, ss=4, pad=2, spacing=1.0):
    """Rasterise text with a system CJK font into an (H, W) coverage array (row 0 = top).
    Blender's font engine gives the bezier outlines; they are flattened and filled with the
    TrueType non-zero winding rule (Blender's own fill breaks on overlapping contours)."""
    path = next((p for p in font_paths if os.path.exists(p)), None)
    if path is None:
        raise RuntimeError("No CJK font found; tried: " + ", ".join(font_paths))
    font = bpy.data.fonts.load(path, check_existing=True)
    cu = bpy.data.curves.new("TXT", "FONT")
    cu.font = font
    cu.body = text
    cu.space_character = spacing
    ob = link(bpy.data.objects.new("TXT", cu))
    dg = bpy.context.evaluated_depsgraph_get()
    crv = ob.evaluated_get(dg).to_curve(dg)
    polys = []
    for sp in crv.splines:
        pts = sp.bezier_points
        n = len(pts)
        if n < 2:
            continue
        poly = []
        for i in range(n):
            a, b = pts[i], pts[(i + 1) % n]
            p0, p1, p2, p3 = (np.array(v[:2]) for v in (a.co, a.handle_right, b.handle_left, b.co))
            for t in np.linspace(0, 1, 9)[:-1]:
                u = 1 - t
                poly.append(u * u * u * p0 + 3 * u * u * t * p1 + 3 * u * t * t * p2 + t * t * t * p3)
        polys.append(np.array(poly))
    ob.evaluated_get(dg).to_curve_clear()
    bpy.data.objects.remove(ob)
    bpy.data.curves.remove(cu)
    allp = np.concatenate(polys)
    mn, mx = allp.min(axis=0), allp.max(axis=0)
    scale = (height_px - 2 * pad) / max(mx[1] - mn[1], 1e-6)
    w = int(math.ceil((mx[0] - mn[0]) * scale)) + 2 * pad
    h = height_px
    W, H = w * ss, h * ss
    diff = np.zeros((H, W + 2), dtype=np.int32)
    rows = np.arange(H) + 0.5
    for poly in polys:
        P = (poly - mn) * scale * ss + pad * ss
        Q = np.roll(P, -1, axis=0)
        for (x0, y0), (x1, y1) in zip(P, Q):
            if y0 == y1:
                continue
            d = 1 if y1 > y0 else -1
            ya, yb = (y0, y1) if y0 < y1 else (y1, y0)
            r = rows[(rows >= ya) & (rows < yb)]
            if r.size == 0:
                continue
            xc = x0 + (r - y0) * (x1 - x0) / (y1 - y0)
            col = np.clip(np.ceil(xc - 0.5).astype(int), 0, W + 1)
            np.add.at(diff, (r.astype(int), col), d)
    wind = np.cumsum(diff, axis=1)[:, :W]
    cov = (wind != 0).astype(np.float32)
    if bold > 0:
        k = max(1, int(round(bold * ss)))
        grown = cov.copy()
        for dy in range(-k, k + 1):
            for dx in range(-k, k + 1):
                if dx * dx + dy * dy <= k * k:
                    grown = np.maximum(grown, np.roll(np.roll(cov, dy, 0), dx, 1))
        cov = grown
    cov = cov.reshape(h, ss, w, ss).mean(axis=(1, 3))
    return cov[::-1].copy()  # font Y up -> image row 0 top


def stamp(img, cov, x, y, color, fit=None):
    """Alpha-blend a coverage mask (row 0 top) into img (H,W,4) at top-left (x, y).
    fit=(w, h): nearest-neighbour+box resample the mask to fit inside that box (centred)."""
    if fit is not None:
        fw, fh = fit
        s = min(fw / cov.shape[1], fh / cov.shape[0])
        nw, nh = max(1, int(cov.shape[1] * s)), max(1, int(cov.shape[0] * s))
        cov = resample(cov, nw, nh)
        x += (fw - nw) // 2
        y += (fh - nh) // 2
    h, w = cov.shape
    H, W = img.shape[:2]
    x0, y0 = max(0, x), max(0, y)
    x1, y1 = min(W, x + w), min(H, y + h)
    if x1 <= x0 or y1 <= y0:
        return
    c = cov[y0 - y:y1 - y, x0 - x:x1 - x][..., None]
    img[y0:y1, x0:x1, :3] = img[y0:y1, x0:x1, :3] * (1 - c) + np.array(color[:3])[None, None, :] * c


def resample(cov, nw, nh):
    """Area-average resample of a 2D mask."""
    h, w = cov.shape
    ys = (np.arange(nh * 4) + 0.5) * h / (nh * 4)
    xs = (np.arange(nw * 4) + 0.5) * w / (nw * 4)
    big = cov[np.clip(ys.astype(int), 0, h - 1)][:, np.clip(xs.astype(int), 0, w - 1)]
    return big.reshape(nh, 4, nw, 4).mean(axis=(1, 3))


def srgb_to_lin(c):
    c = np.asarray(c, dtype=np.float64)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def hexc(h):
    """'#RRGGBB' -> linear RGB tuple (what Principled 'Base Color' expects)."""
    h = h.lstrip("#")
    s = [int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4)]
    return tuple(float(x) for x in srgb_to_lin(s))


def hex_srgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4))
