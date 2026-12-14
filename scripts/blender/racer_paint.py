"""Transfer the reference sheet's local colours to shaped Blender surfaces.

Visible facial details use a shared UV atlas. The remaining geometry has
per-corner colours to keep every pose in a single draw call.
"""

from functools import lru_cache
from math import exp
from pathlib import Path

import bpy
import numpy as np
from mathutils import Vector

import cclib as L

# Paired iris centres, blush centre, sunlit hair and hair shadow on the
# 1672 x 941 front-elevation concept painting (origin at its top left).
MARKS = {
    "blaze": ((173, 450), (294, 449), (157, 494), (201, 275), (297, 254)),
    "sprout": ((580, 466), (695, 464), (556, 506), (587, 339), (677, 304)),
    "aya": ((1019, 464), (1138, 457), (993, 501), (1020, 322), (999, 277)),
    "rin": ((1413, 457), (1528, 454), (1391, 498), (1452, 235), (1531, 304)),
}


@lru_cache(maxsize=1)
def reference():
    image = bpy.data.images.load(str(Path(L.ASSETS) / "vehicles" / "common" / "racers.png"))
    w, h = image.size
    assert (w, h) == (1672, 941)
    pixels = np.empty(w * h * 4, dtype=np.float32)
    image.pixels.foreach_get(pixels)
    return pixels.reshape(h, w, 4)[::-1, :, :3].copy()


@lru_cache(maxsize=None)
def sample(x, y, r=2):
    return Vector(reference()[y - r : y + r + 1, x - r : x + r + 1].mean(axis=(0, 1)))


def tint(r, key, obj, pos, color):
    x, y, z = pos - r.h
    left, right, cheek, hi, lo = MARKS[r.name]
    if key in (r.hair, r.light, r.spark, r.shadow) and z > -0.32:
        light = max(0, min(1, (z + 0.18) * 1.9))
        hair = sample(*lo, 5).lerp(sample(*hi, 5), light)
        crest = exp(-(((z - 0.225 - 0.048 * x) / 0.046) ** 2))
        color = color.lerp(hair, 0.36)
        color = color.lerp(Vector((1, 0.95, 0.87)), 0.052 * crest)
        color *= 0.70 + 0.35 * light
    return color


@lru_cache(maxsize=None)
def edge_uv(u, v):
    # Pull hair tips just inside their diffuse islands. Trilinear filtering
    # otherwise picks up pale sky on the sides of narrow, curling strands.
    x, y = round(u * 1672), round((1 - v) * 941)

    def margin(x, y):
        if x < 1 or x >= 1671 or y < 1 or y >= 940:
            return False
        red, green, blue = reference()[y, x, :]
        return not (blue > 0.59 and green > 0.49 and blue - red > 0.05 and red > 0.41 and blue - green > 0.025)

    if margin(x, y):
        return (u, v)
    for radius in range(1, 27):
        for a, b in [
            (radius, 0),
            (-radius, 0),
            (0, radius),
            (0, -radius),
            (radius, radius),
            (-radius, -radius),
            (radius, -radius),
            (-radius, radius),
        ]:
            px, py = x + a, y + b
            if all(margin(px + i, py + j) for i, j in [(-2, 0), (2, 0), (0, -2), (0, 2)]):
                return (px / 1672, 1 - py / 941)
    return (u, v)


def bake(r):
    # Collapse the material regions into one batch. Corner colours preserve
    # sharp paint transitions without splitting normals across each iris.
    paint = L.mat("RacerPaint", (1, 1, 1), 0, 0.59)
    nodes = paint.node_tree.nodes
    attrib = nodes.new("ShaderNodeVertexColor")
    attrib.layer_name = "Paint"
    paint.node_tree.links.new(attrib.outputs["Color"], nodes["Principled BSDF"].inputs["Base Color"])
    for obj in r.parts:
        mesh = obj.data
        if not r.small and not mesh.uv_layers:
            uv = mesh.uv_layers.new(name="UVMap")
            for loop in uv.data:
                loop.uv = (-1.0, -1.0)
        lining = r.lining_colors.get(mesh)
        shades = [
            (m.name, Vector(m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value[:3]))
            for m in mesh.materials
        ]
        layer = mesh.color_attributes.new(name="Paint", type="BYTE_COLOR", domain="CORNER")
        for poly in mesh.polygons:
            key, color = shades[poly.material_index]
            for i in poly.loop_indices:
                co = mesh.vertices[mesh.loops[i].vertex_index].co
                textured = not r.small and mesh.uv_layers.active.data[i].uv.x >= 0
                if textured:
                    if obj.name.startswith(("Swept hair", "Fringe roots", "Lock underside")) and key not in (
                        "aqua",
                        "lilac",
                        "pearl",
                        "gold",
                    ):
                        uv = mesh.uv_layers.active.data[i]
                        uv.uv = edge_uv(*uv.uv)
                    value = (
                        0.72
                        if obj.name.startswith("Lock underside")
                        else 0.86
                        if obj.name.startswith("Nape")
                        else 1
                    )
                    rgb = (value,) * 3
                elif lining is not None:
                    rgb = lining[mesh.loops[i].vertex_index]
                else:
                    rgb = tint(r, key, obj.name, co, color.copy())
                layer.data[i].color = (*rgb, 1)
        mesh.materials.clear()
        mesh.materials.append(paint)
