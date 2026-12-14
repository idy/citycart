"""Create editable linked portraits and a neutral GLB from the game sculpt.

blender -b --factory-startup -P scripts/blender/build_face_studio.py -- OUTPUT_DIR

The white head and the four painted heads share one mesh datablock. Each
paint uses one UV layer on that mesh. Hair and clothes are independent.
"""

from pathlib import Path
import sys
import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
from build_driver import Racer, TEAMS
from portrait_head import Portrait
from portrait_jacket import build_jacket
from racer_paint import bake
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
    return mat


def make_studio(out):
    out.mkdir(parents=True, exist_ok=True)
    L.reset()
    # Export the unpainted template without camera, costume or hair.
    base = Racer("blaze", False, "_studio")
    Portrait(base).skull()
    bake(base)
    white = L.join("Shared face", base.parts)
    mesh = white.data
    mesh.name = "Face · shared"
    mesh.materials.clear()
    mesh.materials.append(L.mat("Porcelain", (0.54, 0.52, 0.50), 0, 0.72))
    mesh.uv_layers.active.name = "blaze"
    for c in mesh.color_attributes["Paint"].data:
        c.color = (1, 1, 1, 1)
    L.export_glb(str(out / "CityCart-face.glb"), [white])
    atlas = bpy.data.images.load(str(Path(L.ASSETS) / "vehicles/common/racers.png"))
    atlas.pack()
    white.location.x = -2.14
    for i, name in enumerate(TEAMS):
        r = Racer(name, False, "_studio")
        head = Portrait(r)
        head.skull()
        bake(r)
        source = L.join(name + " · UV source", r.parts)
        ref = source.data
        assert len(ref.loops) == len(mesh.loops)
        assert len(ref.vertices) == len(mesh.vertices)
        assert all((a.co - b.co).length < 1e-6 for a, b in zip(ref.vertices, mesh.vertices))
        assert all(a.vertex_index == b.vertex_index for a, b in zip(ref.loops, mesh.loops))
        if name != "blaze":
            layer = mesh.uv_layers.new(name=name)
            for j, p in enumerate(ref.uv_layers.active.data):
                layer.data[j].uv = p.uv
        bpy.data.objects.remove(source, do_unlink=True)
        face = L.link(bpy.data.objects.new(name + " · linked face", mesh))
        face.material_slots[0].link = "OBJECT"
        face.material_slots[0].material = material(name + " · face", atlas, name)
        face.location.x = (i - 1) * 1.07
        for what in ("Hair", "Suit"):
            r.parts = []
            if what == "Hair":
                head.scalp()
                getattr(head, name)()
            else:
                build_jacket(r, head.cx, head.cy, head.size)
            bake(r)
            accessory = L.join(name + " · " + what, r.parts)
            accessory.data.materials.clear()
            accessory.data.materials.append(material(name + " · " + what, atlas, "UVMap"))
            accessory.parent = face
        print("Verified linked mesh", name, len(mesh.vertices), "vertices")
    # Front-facing studio camera and soft warm key light.
    scene = bpy.context.scene
    scene.world = bpy.data.worlds.new("Softbox")
    scene.world.color = (0.43, 0.47, 0.53)
    cam = L.link(bpy.data.objects.new("Front", bpy.data.cameras.new("Front")))
    cam.data.type = "ORTHO"
    cam.data.ortho_scale = 5.42
    cam.location = (0, -8, 0.60)
    cam.rotation_euler = (Vector((0, 0, 0.60)) - cam.location).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cam
    for x, y, z, energy in [(2, -4, 5, 196), (-4, -1, 2, 54), (3, 1, 4, 145)]:
        light = bpy.data.lights.new("Panel", "AREA")
        light.energy, light.size = energy, 5
        o = L.link(bpy.data.objects.new("Panel", light))
        o.location = (x, y, z)
        o.rotation_euler = (Vector((0, 0, 0.68)) - o.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 8
    scene.render.resolution_x, scene.render.resolution_y = 2000, 520
    scene.view_settings.view_transform = "Standard"
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            area.spaces.active.region_3d.view_perspective = "CAMERA"
            area.spaces.active.shading.type = "MATERIAL"
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = white
    white.select_set(True)
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "CityCart-studio.blend"), compress=True)
    scene.render.filepath = str(out / "linked.png")
    bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    make_studio(Path(sys.argv[sys.argv.index("--") + 1]).resolve())
