"""Export the neutral head and four individually editable racing portraits.

blender -b --factory-startup -P scripts/blender/build_face_studio.py -- OUTPUT_DIR
"""

from pathlib import Path
import sys
import bpy

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
import cclib as L


def material(name, atlas, layer):
    mat = L.tex_mat(name, atlas, roughness=0.70)
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    uv = nodes.new("ShaderNodeUVMap")
    uv.uv_map = layer
    uv.location = (-1100, 240)
    tex = next(n for n in nodes if n.type == "TEX_IMAGE")
    tex.location = (-700, 260)
    links.new(uv.outputs[0], tex.inputs["Vector"])
    # Negative U is the solid-colour part of a surface, as in the game.
    xyz = nodes.new("ShaderNodeSeparateXYZ")
    xyz.location = (-920, -200)
    links.new(uv.outputs[0], xyz.inputs[0])
    mask = nodes.new("ShaderNodeMath")
    mask.location = (-700, -150)
    mask.operation = "LESS_THAN"
    mask.inputs[1].default_value = 0
    links.new(xyz.outputs[0], mask.inputs[0])
    mix = nodes.new("ShaderNodeMixRGB")
    mix.location = (-380, 160)
    mix.inputs[2].default_value = (1, 1, 1, 1)
    links.new(mask.outputs[0], mix.inputs[0])
    links.new(tex.outputs[0], mix.inputs[1])
    pigment = nodes.new("ShaderNodeVertexColor")
    pigment.layer_name = "Paint"
    pigment.location = (-390, -220)
    multiply = nodes.new("ShaderNodeMixRGB")
    multiply.blend_type = "MULTIPLY"
    multiply.location = (-165, 220)
    multiply.inputs[0].default_value = 1
    links.new(mix.outputs[0], multiply.inputs[1])
    links.new(pigment.outputs["Color"], multiply.inputs[2])
    links.new(multiply.outputs[0], nodes["Principled BSDF"].inputs["Base Color"])
    # Reproduce the runtime cutout for iris, eye glints and lashes.
    alpha = nodes.new("ShaderNodeMath")
    alpha.operation = "GREATER_THAN"
    alpha.inputs[1].default_value = 0.36
    links.new(tex.outputs["Alpha"], alpha.inputs[0])
    solid = nodes.new("ShaderNodeMath")
    solid.operation = "MAXIMUM"
    links.new(mask.outputs[0], solid.inputs[0])
    links.new(alpha.outputs[0], solid.inputs[1])
    links.new(solid.outputs[0], nodes["Principled BSDF"].inputs["Alpha"])
    return mat


def make_studio(out):
    from collect_drivers import SOURCE, build_gallery

    out.mkdir(parents=True, exist_ok=True)
    bpy.ops.wm.open_mainfile(filepath=str(SOURCE), load_ui=False, use_scripts=False)
    bpy.ops.export_scene.gltf(
        filepath=str(out / "CityCart-face.glb"),
        export_format="GLB",
        export_yup=True,
        export_morph=True,
        export_morph_normal=False,
        export_animations=False,
        export_extras=True,
    )
    build_gallery(out)


if __name__ == "__main__":
    make_studio(Path(sys.argv[sys.argv.index("--") + 1]).resolve())
