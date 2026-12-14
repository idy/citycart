"""Bake posed VRoid faces and CityCart's painted costumes into one draw.

Call convert() after racer_paint.bake(), then write_atlas() once after all
four drivers. The top 941 rows remain a pixel-for-pixel copy of racers.png,
so even the original low-poly racers can use the same GPU texture.
"""

from pathlib import Path

import bpy
import numpy as np
from mathutils import Matrix

import cclib as L

SCALE = 3.48
WIDTH, ART, HEIGHT = 1672, 941, 941 + 1024
# Pixel coordinates below the existing painting. Leave a gutter for mipmaps.
TILES = {
    "Skin": (8, 8, 808, 808),
    "Mouth": (8, 832, 184, 184),
    "Eyes": (208, 832, 296, 184),
    "Solid": (520, 832, 88, 184),
    "Expression overlay": (624, 832, 192, 184),
    "Liner": (832, 8, 832, 208),
    "Brow": (832, 232, 832, 172),
    "Lashes": (832, 420, 408, 70),
    "Catchlight": (1256, 420, 408, 70),
}
DRIVERS = ("blaze", "sprout", "aya", "rin")
for index, name in enumerate(DRIVERS):
    TILES[name] = (832 + 424 * (index % 2), 506 + 262 * (index // 2), 408, 248)

# Store copies of image data, never Blender handles across file loads.
_cached = {}


def pixels(image):
    width, height = image.size
    data = np.empty(width * height * 4, dtype=np.float32)
    image.pixels.foreach_get(data)
    return data.reshape(height, width, 4)[::-1]


def tile(image, width, height, opaque):
    """Filter straight-alpha sRGB paint without darkening transparent edges."""
    src = pixels(image)
    if opaque:
        src[:, :, 3] = 1
    src[:, :, :3] *= src[:, :, 3:]
    for axis, size in enumerate((height, width)):
        # Average multiple subpixel samples for small inserts such as the mouth.
        steps = int(np.ceil(src.shape[axis] / size))
        sample = (np.arange(size * steps) + 0.5) * src.shape[axis] / (size * steps) - 0.5
        low = np.floor(sample).astype(int)
        frac = (sample - low).astype(np.float32).reshape((-1, 1, 1) if axis == 0 else (1, -1, 1))
        a = src.take(low, axis=axis, mode="clip")
        b = src.take(low + 1, axis=axis, mode="clip")
        src = a + frac * (b - a)
        shape = list(src.shape)
        shape[axis : axis + 1] = [size, steps]
        src = src.reshape(shape).mean(axis=axis + 1)
    if not opaque:
        src[:, :, :3] /= np.maximum(src[:, :, 3:], 1e-6)
        # Extend colour past each transparent contour before generating mips.
        rgb = src[:, :, :3]
        filled = src[:, :, 3] > 0.25
        for _ in range(4):
            known = filled.copy()
            for axis in (0, 1):
                for step in (-1, 1):
                    edge = ~filled & np.roll(known, step, axis)
                    rgb[edge] = np.roll(rgb, step, axis)[edge]
                    filled[edge] = True
    return src


def paint(material, name):
    shader = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    base = shader.inputs["Base Color"]
    if not base.is_linked:
        return TILES["Solid"], tuple(base.default_value)
    image = base.links[0].from_node.image
    key = material.name.split(".")[0]
    key = {"Iris": name, "Scalp": "Skin"}.get(key, key)
    bounds = TILES[key]
    if key not in _cached:
        _cached[key] = tile(image, *bounds[2:], not shader.inputs["Alpha"].is_linked)
    return bounds, (1, 1, 1, 1)


def convert(r, face, scalp):
    """Bake the evaluated expression without changing topology or the source."""
    for item in r.parts:
        for uv in item.data.uv_layers.active.data:
            if uv.uv.x >= 0:
                uv.uv.y = 1.0 - (1.0 - uv.uv.y) * ART / HEIGHT

    material = r.parts[0].data.materials[0]
    transform = Matrix.Translation(r.h) @ Matrix.Scale(SCALE, 4)
    bpy.context.view_layer.update()
    graph = bpy.context.evaluated_depsgraph_get()
    for obj in (face, scalp):
        source = obj.evaluated_get(graph).data
        mesh = bpy.data.meshes.new("Posed " + obj.name)
        mesh.from_pydata(
            [transform @ v.co for v in source.vertices],
            [],
            [p.vertices[:] for p in source.polygons],
            shade_flat=False,
        )
        mesh.normals_split_custom_set([n.vector[:] for n in source.corner_normals])
        mesh.color_attributes.new(name="Paint", type="BYTE_COLOR", domain="CORNER")
        uv = mesh.uv_layers.new(name="UVMap")
        colors = mesh.color_attributes["Paint"]
        source_uv = source.uv_layers.active
        slots = [paint(m, r.name) for m in source.materials]
        blush = source.color_attributes.get("Flush")
        for poly in source.polygons:
            bounds, tint = slots[poly.material_index]
            for i in poly.loop_indices:
                shade = blush.data[source.loops[i].vertex_index].color if blush else (1, 1, 1, 1)
                colors.data[i].color = tuple(a * b for a, b in zip(tint, shade))
                x, y, width, height = bounds
                u, v = source_uv.data[i].uv
                uv.data[i].uv = ((x + width * u) / WIDTH, 1 - (ART + y + height * (1 - v)) / HEIGHT)
        mesh.materials.append(material)
        r.parts.append(L.link(bpy.data.objects.new("Posed " + obj.name, mesh)))
    for obj in (face, scalp):
        bpy.data.objects.remove(obj, do_unlink=True)


def write_atlas(path):
    missing = (set(DRIVERS) | {"Skin", "Mouth", "Liner", "Brow"}) - _cached.keys()
    if missing:
        raise ValueError(f"Missing portrait layers: {sorted(missing)}")
    atlas = np.ones((HEIGHT, WIDTH, 4), dtype=np.float32)
    image = bpy.data.images.load(str(Path(L.ASSETS) / "vehicles/common/racers.png"))
    atlas[:ART] = pixels(image)
    atlas[ART:] = 0
    _cached["Solid"] = np.ones((184, 88, 4), np.float32)
    for key, data in _cached.items():
        x, y, w, h = TILES[key]
        y += ART
        atlas[y - 6 : y + h + 6, x - 6 : x + w + 6] = np.pad(data, ((6, 6), (6, 6), (0, 0)), "edge")
    output = L.image_from_array("Portrait atlas", atlas)
    output.filepath_raw = str(path)
    output.file_format = "PNG"
    output.save()
    _cached.clear()
