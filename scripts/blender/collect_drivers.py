"""Build CityCart close-ups and editable characters from the same VRoid head.

blender -b --factory-startup --python-exit-code 1 -P scripts/blender/collect_drivers.py -- \
  --gallery PATH/TO/characters --runtime PATH/TO/vehicles/common
Either destination can be omitted. See ASSETS.md for source and licensing.
"""

import argparse
from math import exp
from pathlib import Path
import sys

import bpy
import numpy as np
from mathutils import Matrix

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True
import cclib as L
from build_driver import Racer, Portrait, build_suit, build_jacket, bake, TEAMS
from racer_paint import reference
import driver_runtime as runtime

SOURCE = HERE / "reference" / "face.blend"
# Preserve the two-tone pupil, limbal ring and painted reflections.
# Map the red iris's luminance to each driver's own five-stop palette.
LOOKS = {
    "blaze": ("13112a 18265a 2852bf 52b6ff c2fbff", {"MTH_Joy": 0.63, "BRW_Angry": 0.31}),
    "sprout": ("101c29 0b363f 0c8486 4ae0c9 c3fff0", {"MTH_Joy": 0.46, "BRW_Joy": 0.35}),
    "aya": ("1d122c 3f215e 813cb5 d18bff f5dfff", {"MTH_Fun": 0.60, "BRW_Fun": 0.28}),
    "rin": ("1e1422 48263a 99501b f8a933 fff1a6", {"MTH_Fun": 0.42, "BRW_Angry": 0.58}),
}


def shader(mat):
    return mat.node_tree.nodes["Principled BSDF"]


def tint_iris(name, palette):
    mat = bpy.data.materials["Iris"]
    node = shader(mat).inputs["Base Color"].links[0].from_node
    pixels = runtime.pixels(node.image)
    rgb = pixels[:, :, :3]
    ramp = np.array([tuple(bytes.fromhex(c)) for c in palette.split()]) / 255.0
    level = rgb @ np.array([0.40, 0.46, 0.14])
    saturation = np.clip((rgb.max(axis=2) - rgb.min(axis=2)) * 8, 0, 1)
    for i in range(3):
        tint = np.interp(level, [0.04, 0.19, 0.38, 0.64, 0.86], ramp[:, i])
        rgb[:, :, i] += (tint - rgb[:, :, i]) * saturation
    image = L.image_from_array(name + " iris", pixels)
    image.filepath_raw = "//iris.png"
    node.image = image


def foundation(name, source):
    bpy.ops.wm.open_mainfile(filepath=str(source), load_ui=False, use_scripts=False)
    face, scalp = (bpy.data.objects[key] for key in ("Face", "Scalp"))
    palette, expression = LOOKS[name]
    for key in face.data.shape_keys.key_blocks[1:]:
        key.value = expression.get(key.name, 0)
    tint_iris(name, palette)
    skin = bpy.data.images.load(str(HERE / "reference" / "skin.png"))
    skin.pack()
    skin.filepath_raw = "//skin.png"
    mat = bpy.data.materials["Skin"]
    nt = mat.node_tree
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = skin
    tex.location = (-700, 300)
    nt.nodes.active = tex
    nt.links.new(tex.outputs["Color"], shader(mat).inputs["Base Color"])
    shader(scalp.data.materials[0]).inputs["Base Color"].default_value = (*L.hexc("#ffdfcf"), 1)
    blush = face.data.color_attributes.new(name="Flush", type="FLOAT_COLOR", domain="POINT")
    for v, item in zip(face.data.vertices, blush.data):
        x, y, z = v.co * 1000
        warmth = exp(-(((abs(x) - 36) / 15) ** 2) - ((z + 49) / 8) ** 2) if y < -41 else 0.0
        lip = exp(-((x / 15) ** 2) - ((z + 62) / 3) ** 2) if y < -65 else 0.0
        item.color = (1.0, 1.0 - 0.36 * warmth - 0.34 * lip, 1.0 - 0.24 * warmth - 0.22 * lip, 1.0)
    for m in face.data.materials:
        shader(m).inputs["Specular IOR Level"].default_value = 0.14
    return face, scalp


def assemble(name, bike, lod, source):
    face, scalp = foundation(name, source)
    r = Racer(name, bike, lod)
    portrait = Portrait(r)
    if r.studio:
        build_jacket(r, portrait.cx, portrait.cy, portrait.size)
    else:
        build_suit(r, r.suit, r.scarf)
    boundary = len(r.parts)
    portrait.scalp()
    getattr(portrait, name)()
    bake(r)
    return r, face, scalp, boundary


def multiply_paint(material, attribute):
    """Preview the same texture × vertex color as glTF does with COLOR_0."""
    nodes = material.node_tree.nodes
    links = material.node_tree.links
    base = shader(material).inputs["Base Color"]
    color = nodes.new("ShaderNodeVertexColor")
    color.layer_name = attribute
    color.location = (-650, -30)
    if base.is_linked:
        texture = base.links[0].from_node
        texture.location = (-690, 280)
        mix = nodes.new("ShaderNodeMixRGB")
        mix.blend_type = "MULTIPLY"
        mix.location = (-320, 230)
        mix.inputs[0].default_value = 1
        links.new(texture.outputs["Color"], mix.inputs[1])
        links.new(color.outputs["Color"], mix.inputs[2])
        links.new(mix.outputs[0], base)
        nodes.active = texture
    else:
        links.new(color.outputs["Color"], base)


def wardrobe(r):
    # Crop to the actual used UV bounds so each file packs just its own paint.
    samples = [uv.uv.x for obj in r.parts for uv in obj.data.uv_layers.active.data if uv.uv.x >= 0]
    left = max(0, int(min(samples) * runtime.WIDTH) - 6)
    right = min(runtime.WIDTH, int(max(samples) * runtime.WIDTH) + 7)
    pixels = np.ones((runtime.ART, right - left, 4), dtype=np.float32)
    pixels[:, :, :3] = reference()[:, left:right]
    image = L.image_from_array(r.name + " racing colors", pixels)
    image.filepath_raw = "//livery.png"
    cloth = L.tex_mat("Livery", image, 0.58)
    trim = L.mat("Trim", (1, 1, 1), roughness=0.56)
    to_head = Matrix.Scale(1 / runtime.SCALE, 4) @ Matrix.Translation(-r.h)
    for obj in r.parts:
        mesh = obj.data
        mesh.transform(to_head @ obj.matrix_world)
        obj.matrix_world.identity()
        mesh.materials.clear()
        mesh.materials.append(cloth)
        mesh.materials.append(trim)
        uvs = mesh.uv_layers.active.data
        for poly in mesh.polygons:
            if uvs[poly.loop_start].uv.x < 0:
                poly.material_index = 1
                continue
            for i in poly.loop_indices:
                uvs[i].uv.x = (uvs[i].uv.x * runtime.WIDTH - left) / (right - left)
    return cloth, trim


def gallery_driver(name, root, source):
    r, face, scalp, boundary = assemble(name, False, "_studio", source)
    folder = root / ("city-" + name)
    folder.mkdir(parents=True, exist_ok=True)
    cloth, trim = wardrobe(r)
    skin = bpy.data.materials["Skin"]
    for material, layer in ((cloth, "Paint"), (trim, "Paint"), (skin, "Flush")):
        multiply_paint(material, layer)
    scene = bpy.context.scene
    scene.name = name.title()
    for label, parts in (
        ("01 Foundation", [face, scalp]),
        ("02 Hair", r.parts[boundary:]),
        ("03 Racing suit", r.parts[:boundary]),
    ):
        collection = bpy.data.collections.new(label)
        scene.collection.children.link(collection)
        for obj in parts:
            for group in list(obj.users_collection):
                group.objects.unlink(obj)
            collection.objects.link(obj)
    for space in (area.spaces.active for area in bpy.context.screen.areas if area.type == "VIEW_3D"):
        space.overlay.show_overlays = False
        space.shading.type = "MATERIAL"
        space.region_3d.view_location = (0, 0, -0.02)
        space.region_3d.view_distance = 0.48
        space.region_3d.view_rotation = (0.7071068, 0.7071068, 0, 0)
        space.region_3d.view_perspective = "ORTHO"
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.outliner.orphans_purge(do_recursive=True)
    bpy.ops.wm.save_as_mainfile(filepath=str(folder / "model.blend"), compress=True, relative_remap=False)
    # Only the exported copy joins the interchangeable layers. glTF viewers
    # multiply COLOR_0 automatically, so provide an unmodulated base color.
    for mat in [cloth, skin, trim]:
        base = shader(mat).inputs["Base Color"]
        links = mat.node_tree.links
        links.remove(base.links[0])
        if mat != trim:
            tex = next(n for n in mat.node_tree.nodes if n.type == "TEX_IMAGE")
            links.new(tex.outputs["Color"], base)
    L.join("Hair", r.parts[boundary:])
    L.join("Racing suit", r.parts[:boundary])
    bpy.ops.export_scene.gltf(
        filepath=str(folder / "model.glb"),
        export_format="GLB",
        export_yup=True,
        export_morph=True,
        export_morph_normal=False,
        export_animations=False,
        export_extras=True,
        export_vertex_color="ACTIVE",
    )


def build_runtime(out, source=SOURCE):
    out.mkdir(parents=True, exist_ok=True)
    for name in TEAMS:
        for bike, lod in [(False, "_studio"), (False, "_close"), (True, "_close")]:
            r, face, scalp, _ = assemble(name, bike, lod, source)
            runtime.convert(r, face, scalp)
            L.join(name, r.parts)
            label = name + ("_bike" if bike else "") + lod
            tris = L.tri_count()
            if tris > (15000 if r.studio else 14000):
                raise ValueError(f"{label} exceeds portrait budget ({tris} triangles)")
            print(label, tris, "triangles")
            L.export_glb(str(out / (label + ".glb")))
    runtime.write_atlas(out / "portraits.png")


def build_gallery(root, source=SOURCE):
    for name in TEAMS:
        gallery_driver(name, root, source)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gallery", type=Path)
    parser.add_argument("--runtime", type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else [])
    if not args.gallery and not args.runtime:
        parser.error("Choose --gallery or --runtime")
    if args.gallery:
        build_gallery(args.gallery.resolve())
    if args.runtime:
        build_runtime(args.runtime.resolve())
