"""Preview renders of exported GLBs in a neutral studio (Cycles).

blender -b -P scripts/blender/render_preview.py -- vehicle <body.glb> <out_prefix> [--driver D.glb]
        [--part socket_engine=E.glb ...] [--views hero,rear] [--res 960x640] [--samples 64]
blender -b -P scripts/blender/render_preview.py -- lineup <out.png> <a.glb> <b.glb> ... [--gap 1.2] [--cols N]
        [--view hero] [--elev 18]
blender -b -P scripts/blender/render_preview.py -- sheet <out.png> <a.glb> <b.glb> ... --cols N
        (each GLB framed on its own, tiled into one --res image)

Drivers use a seat-relative origin. The game separately animates cycling legs.
Upgrades are mounted at their sockets with scale 0.78.
"""
import argparse
import math
import os
import sys

import bpy
from mathutils import Vector

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("mode", choices=["vehicle", "lineup", "sheet"])
ap.add_argument("rest", nargs="+")
ap.add_argument("--driver")
ap.add_argument("--part", action="append", default=[])
ap.add_argument("--views", default="hero")
ap.add_argument("--res", default="960x640")
ap.add_argument("--samples", type=int, default=64)
ap.add_argument("--gap", type=float, default=0.4)
ap.add_argument("--cols", type=int, default=0)
ap.add_argument("--lens", type=float, default=50)
ap.add_argument("--elev", type=float, default=None)
ap.add_argument("--floor", default="#C9CED6")
args = ap.parse_args(argv)

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene


def import_glb(path):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=path)
    new = [o for o in bpy.data.objects if o not in before]
    # Runtime GLBs share a single atlas stored next to the meshes.
    close = str(path).endswith(("_studio.glb", "_close.glb"))
    sheet = os.path.join(os.path.dirname(path), "portraits.png" if close else "racers.png")
    if os.path.isfile(sheet):
        sys.dont_write_bytecode = True
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        from build_face_studio import material
        atlas = bpy.data.images.load(os.path.abspath(sheet), check_existing=True)
        for obj in new:
            if obj.type == "MESH" and obj.data.uv_layers and obj.data.color_attributes:
                shader = material("RacerStudio", atlas, obj.data.uv_layers[0].name)
                next(n for n in shader.node_tree.nodes if n.type == "VERTEX_COLOR").layer_name = obj.data.color_attributes[0].name
                obj.data.materials.clear()
                obj.data.materials.append(shader)
    tops = [o for o in new if o.parent is None]
    holder = bpy.data.objects.new(os.path.basename(path), None)
    sc.collection.objects.link(holder)
    for o in tops:
        o.parent = holder
    return holder, new


def bbox(objs):
    mn = Vector((1e9, 1e9, 1e9))
    mx = Vector((-1e9, -1e9, -1e9))
    bpy.context.view_layer.update()
    for o in objs:
        if o.type != "MESH":
            continue
        for c in o.bound_box:
            w = o.matrix_world @ Vector(c)
            mn = Vector(map(min, mn, w))
            mx = Vector(map(max, mx, w))
    return mn, mx


def srgb_lin(h):
    h = h.lstrip("#")
    out = []
    for i in (0, 2, 4):
        c = int(h[i:i + 2], 16) / 255
        out.append(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4)
    return out


def studio(size):
    """Neutral studio scaled to the subject; returns the objects it created."""
    before = set(bpy.data.objects)
    w = bpy.data.worlds.new("W")
    sc.world = w
    w.use_nodes = True
    bg = w.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (*srgb_lin("#DCE1E8"), 1)
    bg.inputs["Strength"].default_value = 0.55
    bpy.ops.mesh.primitive_plane_add(size=size * 30, location=(0, 0, 0))
    fl = bpy.context.active_object
    m = bpy.data.materials.new("Floor")
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*srgb_lin(args.floor), 1)
    b.inputs["Roughness"].default_value = 0.8
    fl.data.materials.append(m)

    def light(name, loc, energy, sz, col=(1, 1, 1)):
        ld = bpy.data.lights.new(name, "AREA")
        ld.energy = energy * size * size
        ld.size = sz * size
        ld.color = col
        lo = bpy.data.objects.new(name, ld)
        sc.collection.objects.link(lo)
        lo.location = Vector(loc) * size
        lo.rotation_euler = (-lo.location).to_track_quat("-Z", "Y").to_euler()
    light("Key", (-1.6, -1.9, 2.4), 70, 1.6, (1.0, 0.97, 0.92))
    light("Fill", (2.2, -1.0, 1.2), 28, 2.0, (0.85, 0.92, 1.0))
    light("Rim", (0.8, 2.4, 1.6), 55, 1.4, (0.9, 0.95, 1.0))
    return [o for o in bpy.data.objects if o not in before]


def render(path, objs, az, el, lens=None, tgt_bias=(0, 0, 0), res=None, fit=0.92):
    mn, mx = bbox(objs)
    c = (mn + mx) / 2 + Vector(tgt_bias)
    rad = (mx - mn).length / 2
    cam_d = bpy.data.cameras.new("C")
    cam_d.lens = lens or args.lens
    cam = bpy.data.objects.new("C", cam_d)
    sc.collection.objects.link(cam)
    sc.camera = cam
    rx, ry = res or tuple(map(int, args.res.split("x")))
    half = math.atan(18.0 / cam_d.lens * min(rx, ry) / max(rx, ry))  # narrow-axis half FOV (sensor fit AUTO)
    dist = rad / math.sin(half) * fit
    d = Vector((math.cos(math.radians(el)) * math.sin(math.radians(az)),
                -math.cos(math.radians(el)) * math.cos(math.radians(az)),
                math.sin(math.radians(el))))
    cam.location = c + d * dist
    cam.rotation_euler = (c - cam.location).to_track_quat("-Z", "Y").to_euler()
    cam_d.clip_end = dist * 10
    sc.render.resolution_x, sc.render.resolution_y = rx, ry
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    print("wrote", path)


def setup_engine():
    sc.render.engine = "CYCLES"
    try:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        prefs.compute_device_type = "METAL"
        prefs.get_devices()
        for dvc in prefs.devices:
            dvc.use = True
        sc.cycles.device = "GPU"
    except Exception as e:  # pragma: no cover
        print("GPU unavailable, using CPU:", e)
    sc.cycles.samples = args.samples
    sc.cycles.use_denoising = True
    sc.view_settings.view_transform = "Standard"
    sc.view_settings.look = "None"
    sc.render.film_transparent = False


VIEWS = {"hero": (-38, 16), "rear": (145, 20), "side": (-90, 6), "front": (-8, 10), "top": (-30, 55), "rear34": (215, 18)}

setup_engine()
if args.mode == "vehicle":
    body_path, prefix = args.rest[0], args.rest[1]
    holder, objs = import_glb(body_path)
    bpy.context.view_layer.update()
    sockets = {o.name: o.matrix_world.translation.copy() for o in objs if o.name.startswith("socket_")}
    allobjs = list(objs)
    if args.driver:
        import tomllib
        with open(os.path.join(os.path.dirname(body_path), "vehicle.toml"), "rb") as vehicle:
            layout = tomllib.load(vehicle).get("layout", "kart")
    if args.driver and layout != "enclosed":
        driver = args.driver
        if layout == "bicycle" and not driver.endswith(("_bike.glb", "_bike_ai.glb", "_bike_close.glb")):
            name, ext = os.path.splitext(driver)
            lod = next((s for s in ("_ai", "_close") if name.endswith(s)), "")
            driver = name.removesuffix(lod) + "_bike" + lod + ext
        h, o2 = import_glb(driver)
        h.location = sockets["socket_driver"]
        allobjs += o2
    for spec in args.part:
        sock, path = spec.split("=", 1)
        h, o2 = import_glb(path)
        h.location = sockets[sock]
        h.scale = (0.78, 0.78, 0.78)
        allobjs += o2
    mn, mx = bbox(allobjs)
    studio(max(2.5, (mx - mn).length))
    for v in args.views.split(","):
        az, el = VIEWS[v]
        render(f"{prefix}_{v}.png", allobjs, az, el)
elif args.mode == "sheet":
    import numpy as np
    out = args.rest[0]
    paths = args.rest[1:]
    cols = args.cols or len(paths)
    rows = (len(paths) + cols - 1) // cols
    W, H = map(int, args.res.split("x"))
    tw, th = W // cols, H // rows
    sheet = np.zeros((H, W, 4), np.float32)
    az, el = VIEWS[args.views.split(",")[0]]
    if args.elev is not None:
        el = args.elev
    keep = set(bpy.data.objects)
    for i, p in enumerate(paths):
        h, o = import_glb(p)
        bpy.context.view_layer.update()
        mn, mx = bbox(o)
        h.location.z -= min(0.0, mn.z)
        studio(max(1.5, (mx - mn).length))
        tmp = os.path.join(os.path.dirname(os.path.abspath(out)), f"_tile_{i}.png")
        render(tmp, o, az, el, res=(tw, th), fit=0.80)
        img = bpy.data.images.load(tmp)
        px = np.array(img.pixels[:], np.float32).reshape(th, tw, 4)[::-1]
        r, c = i // cols, i % cols
        sheet[r * th:(r + 1) * th, c * tw:(c + 1) * tw] = px
        bpy.data.images.remove(img)
        os.remove(tmp)
        for ob in list(bpy.data.objects):
            if ob not in keep:
                bpy.data.objects.remove(ob, do_unlink=True)
    img = bpy.data.images.new("sheet", W, H, alpha=True)
    img.pixels.foreach_set(np.ascontiguousarray(sheet[::-1]).ravel())
    img.filepath_raw = out
    img.file_format = "PNG"
    img.save()
    print("wrote", out)
else:
    out = args.rest[0]
    paths = args.rest[1:]
    groups = []
    for p in paths:
        h, o = import_glb(p)
        groups.append((h, o))
    bpy.context.view_layer.update()
    n = len(groups)
    cols = args.cols or n
    sizes = []
    for h, o in groups:
        mn, mx = bbox(o)
        sizes.append((mn, mx))
    colw = max(mx.x - mn.x for mn, mx in sizes) + args.gap
    rowd = max(mx.y - mn.y for mn, mx in sizes) + args.gap
    allobjs = []
    for i, (h, o) in enumerate(groups):
        mn, mx = sizes[i]
        cx, cy = (mn.x + mx.x) / 2, (mn.y + mx.y) / 2
        col, row = i % cols, i // cols
        h.location = Vector((col * colw - cx, row * rowd - cy, -min(0.0, mn.z)))
        allobjs += o
    mn, mx = bbox(allobjs)
    studio(max(2.5, (mx - mn).length))
    az, el = VIEWS[args.views.split(",")[0]]
    render(out, allobjs, az, args.elev if args.elev is not None else el)
