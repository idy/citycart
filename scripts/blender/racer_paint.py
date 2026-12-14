"""Transfer the reference sheet's local colours to shaped Blender surfaces.

The sheet is build input only. The GLBs use vertex colours, including under
the hairline and around the eyes, so the light follows the mesh at any yaw.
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
    image = bpy.data.images.load(str(Path(__file__).parent / "reference" / "racers.png"))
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
    if obj.startswith("Jaw and bridge"):
        if y > -0.06:
            return color
        # Diffuse flush on the cheeks, warm occlusion under the fringe,
        # and a tiny light on the crest of the sculpted nose.
        u = abs(x)
        blush = exp(-(((u - 0.182) / 0.083) ** 2) - ((z + 0.119) / 0.052) ** 2)
        color = color.lerp(sample(*cheek, 5), 0.68 * blush)
        color = color.lerp(Vector((1, 0.18, 0.15)), 0.17 * blush)
        shadow = exp(-(((z - 0.136) / 0.061) ** 2)) * 0.30 + 0.15 * exp(
            -(((u - 0.137) / 0.066) ** 2) - ((z - 0.026) / 0.032) ** 2
        )
        color = color.lerp(Vector((0.64, 0.16, 0.07)), shadow)
        sparkle = exp(-((u / 0.015) ** 2) - ((z + 0.103) / 0.011) ** 2)
        return color.lerp(Vector((1, 0.97, 0.96)), sparkle * 0.75)
    if obj.startswith("Lid and iris") and r.close:
        # Sample the painted irises in local eye coordinates. Sclera,
        # eyeliner and glints are independent curved surfaces.
        if key in (
            "midnight",
            "pine",
            "aubergine",
            "umber",
            "ocean",
            "emerald",
            "iris",
            "amber",
            "turquoise",
            "orchid",
            "gold",
            "blue",
            "pupil",
        ):
            cx, cy = left if x < 0 else right
            dx = (abs(x) - 0.139) * (-1 if x < 0 else 1)
            dz = z + 0.04
            px = round(cx + dx * 334)
            py = round(cy - dz * 344)
            painted = sample(px, py, 1)
            if key == "pupil":
                # Reflected stars have separate geometry. Keep the deep pupil
                # clear of bright highlights sampled near the lid.
                return color.lerp(painted, 0.035)
            value = color.lerp(painted, 0.34)
            if dz > 0:
                value *= 0.63
            return value
        if key in ("lid", "ink") and z < -0.055:
            color = color.lerp(Vector((0.77, 0.27, 0.22)), min(0.84, (-z - 0.056) / 0.046))
    if key in (r.hair, r.light, r.spark, r.shadow) and z > -0.32:
        light = max(0, min(1, (z + 0.18) * 1.9))
        hair = sample(*lo, 5).lerp(sample(*hi, 5), light)
        crest = exp(-(((z - 0.225 - 0.048 * x) / 0.046) ** 2))
        color = color.lerp(hair, 0.21)
        color = color.lerp(Vector((1, 0.95, 0.87)), 0.052 * crest)
        color *= 0.70 + 0.35 * light
    return color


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
        shades = [
            (m.name, Vector(m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value[:3]))
            for m in mesh.materials
        ]
        layer = mesh.color_attributes.new(name="Paint", type="BYTE_COLOR", domain="CORNER")
        for poly in mesh.polygons:
            key, color = shades[poly.material_index]
            for i in poly.loop_indices:
                co = mesh.vertices[mesh.loops[i].vertex_index].co
                rgb = tint(r, key, obj.name, co, color.copy())
                layer.data[i].color = (*rgb, 1)
        mesh.materials.clear()
        mesh.materials.append(paint)
