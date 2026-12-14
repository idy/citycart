#!/usr/bin/env python3
"""Validates CityCart asset registries (vehicles, parts, buildings, tracks) against
the schema and triangle/node contracts in gizlet/citycart."""
import json
import math
import os
import struct
import sys
import tomllib
from pathlib import Path

sys.dont_write_bytecode = True
from blender.racer_face import SCALE, face_form, head_pivot

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
errors = []

def fail(msg):
    errors.append(msg)
    print(f"ERROR: {msg}", file=sys.stderr)

def parse_glb(path: Path):
    data = path.read_bytes()
    if len(data) < 20 or data[:4] != b"glTF":
        raise ValueError(f"{path} is not a valid GLB file")
    _, version, total_len = struct.unpack("<4sII", data[:12])
    if version != 2:
        raise ValueError(f"{path} GLB version {version} != 2")
    chunk_len, chunk_type = struct.unpack("<II", data[12:20])
    if chunk_type != 0x4E4F534A:
        raise ValueError(f"{path} first chunk is not JSON")
    doc = json.loads(data[20:20 + chunk_len].decode("utf-8"))
    nodes = [n.get("name", "") for n in doc.get("nodes", [])]
    mats = [m.get("name", "") for m in doc.get("materials", [])]
    accessors = doc.get("accessors", [])
    tris = 0
    for mesh in doc.get("meshes", []):
        for prim in mesh.get("primitives", []):
            if "indices" in prim:
                tris += accessors[prim["indices"]]["count"] // 3
            elif "POSITION" in prim.get("attributes", {}):
                tris += accessors[prim["attributes"]["POSITION"]]["count"] // 3
    return {"nodes": nodes, "materials": mats, "tris": tris, "bytes": len(data), "doc": doc}


def _mat_mul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]


def _node_matrix(n):
    if "matrix" in n:
        m = n["matrix"]  # column-major
        return [[m[c * 4 + r] for c in range(4)] for r in range(4)]
    tx, ty, tz = n.get("translation", [0, 0, 0])
    qx, qy, qz, qw = n.get("rotation", [0, 0, 0, 1])
    sx, sy, sz = n.get("scale", [1, 1, 1])
    r = [[1 - 2 * (qy * qy + qz * qz), 2 * (qx * qy - qz * qw), 2 * (qx * qz + qy * qw)],
         [2 * (qx * qy + qz * qw), 1 - 2 * (qx * qx + qz * qz), 2 * (qy * qz - qx * qw)],
         [2 * (qx * qz - qy * qw), 2 * (qy * qz + qx * qw), 1 - 2 * (qx * qx + qy * qy)]]
    return [[r[0][0] * sx, r[0][1] * sy, r[0][2] * sz, tx],
            [r[1][0] * sx, r[1][1] * sy, r[1][2] * sz, ty],
            [r[2][0] * sx, r[2][1] * sy, r[2][2] * sz, tz],
            [0, 0, 0, 1]]


def _apply(m, p):
    return [sum(m[i][k] * p[k] for k in range(3)) + m[i][3] for i in range(3)]


def vehicle_layout(doc):
    """World positions of Wheel_*/socket_* nodes and the lowest mesh point (glTF: +Y up, +Z forward)."""
    nodes = doc.get("nodes", [])
    acc = doc.get("accessors", [])
    world = {}
    stack = [(i, [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]) for i in doc["scenes"][doc.get("scene", 0)]["nodes"]]
    min_y = float("inf")
    while stack:
        i, parent = stack.pop()
        n = nodes[i]
        m = _mat_mul(parent, _node_matrix(n))
        name = n.get("name", "")
        if name.startswith("Wheel_") or name.startswith("socket_"):
            world[name] = _apply(m, [0, 0, 0])
        if "mesh" in n:
            for prim in doc["meshes"][n["mesh"]]["primitives"]:
                a = acc[prim["attributes"]["POSITION"]]
                lo, hi = a["min"], a["max"]
                for cx in (lo[0], hi[0]):
                    for cy in (lo[1], hi[1]):
                        for cz in (lo[2], hi[2]):
                            min_y = min(min_y, _apply(m, [cx, cy, cz])[1])
        stack.extend((c, m) for c in n.get("children", []))
    return world, min_y


def check_vehicle_layout(vid, key, world, min_y, nodes, layout, ref=None):
    bike = layout == "bicycle"
    wheels = ["Wheel_F", "Wheel_R"] if bike else ["Wheel_FL", "Wheel_FR", "Wheel_RL", "Wheel_RR"]
    if sorted(n for n in nodes if n.startswith("Wheel_")) != wheels:
        fail(f"vehicle {vid} ({key}) expected exactly {wheels}")
    sockets = ("driver", "crank", "handlebar", "fx") if bike else ("engine", "exhaust", "wing", "driver", "fx_l", "fx_r")
    missing = (set(wheels) | {"socket_" + name for name in sockets}) - world.keys()
    if missing:
        fail(f"vehicle {vid} ({key}) missing nodes {sorted(missing)}")
        return
    if bike:
        front, rear = world["Wheel_F"], world["Wheel_R"]
        if front[2] <= rear[2] or max(abs(front[0]), abs(rear[0])) > 0.005:
            fail(f"vehicle {vid} ({key}) bicycle wheels must be in line, front ahead")
        # Wheel spin, crank animation and hand positions use this rig.
        seat = world["socket_driver"]
        for name, target in (("socket_crank", [0, -.535, .25]), ("socket_handlebar", [0, .30, .65])):
            if any(abs(p - s - t) > .01 for p, s, t in zip(world[name], seat, target)):
                fail(f"vehicle {vid} ({key}) rider cannot reach {name}")
        if any(abs(w[1] - .41) > .01 for w in (front, rear)):
            fail(f"vehicle {vid} ({key}) bicycle wheel radius mismatch")
    else:
        if min(world[n][2] for n in wheels[:2]) <= max(world[n][2] for n in wheels[2:]):
            fail(f"vehicle {vid} ({key}) front wheels are not ahead (+Z) of the rear wheels")
        for left, right in (wheels[:2], wheels[2:]):
            a, b = world[left], world[right]
            if abs(a[0] + b[0]) > 0.02 or abs(a[1] - b[1]) > 0.02 or abs(a[2] - b[2]) > 0.02:
                fail(f"vehicle {vid} ({key}) {left}/{right} are not mirrored across X")
    if not -0.03 <= min_y <= 0.05:
        fail(f"vehicle {vid} ({key}) lowest point y={min_y:.3f} is not on the ground (Y=0)")
    if ref is not None:
        for name, p in ref.items():
            q = world.get(name)
            if q is None:
                fail(f"vehicle {vid} ({key}) missing node {name} present in body_glb")
            elif max(abs(p[i] - q[i]) for i in range(3)) > 0.01:
                fail(f"vehicle {vid} ({key}) node {name} moved vs body_glb ({q} vs {p})")

# 1. Vehicles registry
veh_dir = ROOT / "assets" / "vehicles"
v_count = 0
for toml_path in sorted(veh_dir.glob("*/vehicle.toml")):
    v_count += 1
    spec = tomllib.loads(toml_path.read_text(encoding="utf-8"))
    vid = spec["id"]
    layout = spec.get("layout", "kart")
    if layout not in ("bicycle", "kart", "enclosed"):
        fail(f"vehicle {vid}: invalid layout {layout}")
    ref_layout = None
    stock_lite = 6500
    # Body kits use the same rig as the stock export. The AI shares one LOD.
    models = [(key, spec[key], limit) for key, limit in (("body_glb", 12000), ("lite_glb", 6500))]
    if "ai_glb" in spec:
        models.append(("ai_glb", spec["ai_glb"], 1800))
    kit_ids = {"aurora"}
    for kit in spec.get("body_kits", []):
        ident = kit["id"]
        if ident in kit_ids or not ident.strip():
            fail(f"vehicle {vid} has a duplicate or empty body kit id {ident!r}")
        kit_ids.add(ident)
        for field, limit in (("body_glb", 12000), ("lite_glb", 6500)):
            models.append((f"{ident}/{field}", kit[field], limit))
    for key, file, limit in models:
        glb = toml_path.parent / file
        if not glb.is_file():
            fail(f"vehicle {vid} missing {glb.relative_to(ROOT)}")
            continue
        info = parse_glb(glb)
        world, min_y = vehicle_layout(info["doc"])
        check_vehicle_layout(vid, key, world, min_y, info["nodes"], layout, ref_layout)
        if key == "body_glb":
            ref_layout = world
        if key == "lite_glb":
            stock_lite = info["tris"]
        elif key.endswith("/lite_glb") and vid == "kart_base":
            # Preserve the worst-case four-car frame budget when swapping a kit.
            limit = min(limit, stock_lite)
        if "Mat_PaintPrimary" not in info["materials"]:
            fail(f"vehicle {vid} ({key}) missing material Mat_PaintPrimary")
        if info["tris"] > limit:
            fail(f"vehicle {vid} ({key}) has {info['tris']} tris > {limit}")
        print(f"OK vehicle {vid:8s} {key:8s}: {info['tris']:5d} tris, {info['bytes']/1024:6.1f} KB")
if v_count < 2:
    fail(f"expected at least 2 seed vehicles, found {v_count}")

# Keep the source artwork. The runtime atlas adds RGBA cutouts underneath.
atlas = veh_dir / "common" / "racers.png"
if not atlas.is_file() or atlas.read_bytes()[:24] != b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + struct.pack(">II", 1672, 941):
    fail("racers.png must be the 1672x941 artwork used to register the faces")
portrait = atlas.with_name("portraits.png")
if not portrait.is_file() or portrait.read_bytes()[:26] != (
    b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + struct.pack(">IIBB", 1672, 1965, 8, 6)
):
    fail("portraits.png must be a 1672x1965 RGBA atlas with the original painting above the head layers")

def check_jaw(path, doc, bike):
    """A split normal, UV or colour creates two GLB vertices at the same jaw point."""
    rows = face_form("race")[0][1:-1]
    contour = list(rows[-1])  # Bottom edge of the chin fan.
    for row in rows:
        if row[0][1] >= 65:
            contour.extend((row[0], row[-1]))
    _, forward, height = head_pivot(bike)

    def key(x, y, z):
        return round(x, 5), round(y, 5), round(z, 5)

    # glTF uses Y up, Z forward. The character exporter bakes the seat pose.
    counts = {key(x*SCALE, height-y*SCALE, z*SCALE-forward): 0 for x, y, z in contour}
    raw = path.read_bytes()
    binary = 28 + struct.unpack_from("<I", raw, 12)[0]
    for mesh in doc["meshes"]:
        for part in mesh["primitives"]:
            a = doc["accessors"][part["attributes"]["POSITION"]]
            view = doc["bufferViews"][a["bufferView"]]
            start = binary + view.get("byteOffset", 0) + a.get("byteOffset", 0)
            step = view.get("byteStride", 12)
            for i in range(a["count"]):
                point = key(*struct.unpack_from("<3f", raw, start + i * step))
                if point in counts:
                    counts[point] += 1
    broken = sum(n != 1 for n in counts.values())
    if broken:
        fail(f"{path.name} has {broken} split or missing jaw vertices")


def check_portrait(path, doc, bike, reference):
    """Compare every posed face corner relative to its seat, including the UV layers."""
    parts = [part for mesh in doc["meshes"] for part in mesh["primitives"]]
    if len(parts) != 1 or parts[0].get("targets") or doc.get("images"):
        fail(f"{path.name} should have one static primitive using only the shared atlas")
        return
    part = parts[0]
    attrs = part["attributes"]
    if "TEXCOORD_0" not in attrs or "indices" not in part:
        fail(f"{path.name} requires indexed geometry and a UV map")
        return
    raw = path.read_bytes()
    binary = 28 + struct.unpack_from("<I", raw, 12)[0]

    def read(index, fmt):
        accessor = doc["accessors"][index]
        view = doc["bufferViews"][accessor["bufferView"]]
        start = binary + view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        stride = view.get("byteStride", struct.calcsize(fmt))
        return [struct.unpack_from(fmt, raw, start + stride * i) for i in range(accessor["count"])]

    positions = read(attrs["POSITION"], "<3f")
    uv = read(attrs["TEXCOORD_0"], "<2f")
    ctype = doc["accessors"][part["indices"]]["componentType"]
    indices = read(part["indices"], {5121: "<B", 5123: "<H", 5125: "<I"}[ctype])
    _, forward, height = head_pivot(bike)
    corners = []
    for (i,) in indices:
        u, v = uv[i]
        if u >= 0 and v > 941 / 1965:
            x, y, z = positions[i]
            corners.append((x, y - height, z + forward, u, v))
    # VRoid face, eyes, inner mouth and ears (3158) plus the scalp (226).
    if len(corners) != 3384 * 3:
        fail(f"{path.name} lost face geometry or texture layers ({len(corners)} corners)")
    if reference and (len(reference) != len(corners) or any(
        math.dist(a, b) > 0.00001 for a, b in zip(reference, corners, strict=True)
    )):
        fail(f"{path.name} head differs from the seated pose")
    return corners


# The studio bust shares its head with both riding poses.
for driver in ("blaze", "sprout", "aya", "rin"):
    reference_head = None
    for pose in ("", "_bike", "_studio"):
        levels = (("", 15000),) if pose == "_studio" else (("", 1800), ("_ai", 340), ("_close", 14000))
        for lod, limit in levels:
            path = veh_dir / "common" / f"{driver}{pose}{lod}.glb"
            if not path.is_file():
                fail(f"missing {path.relative_to(ROOT)}")
                continue
            driver_asset = parse_glb(path)
            if pose == "_studio" or lod == "_close":
                head = check_portrait(path, driver_asset["doc"], pose == "_bike", reference_head)
                if reference_head is None:
                    reference_head = head
            elif lod != "_ai":
                check_jaw(path, driver_asset["doc"], pose == "_bike")
            count = driver_asset["tris"]
            for mesh in driver_asset["doc"]["meshes"]:
                for part in mesh["primitives"]:
                    if "COLOR_0" not in part["attributes"]:
                        fail(f"{path.name} lost the baked racer colors")
                    if lod != "_ai" and "TEXCOORD_0" not in part["attributes"]:
                        fail(f"{path.name} lacks the racer UVs")
            if not 0 < count <= limit:
                fail(f"{path.name} has {count} triangles (limit {limit})")

# 2. Parts registry
parts_toml = ROOT / "assets" / "parts" / "parts.toml"
pspec = tomllib.loads(parts_toml.read_text(encoding="utf-8"))
mounts = {
    "engine": ("attach", "socket_engine", (220, 220, 260, 280)),
    "wheels": ("replace", "Wheel_*", (240, 240, 260, 240)),
    "nitro": ("attach", "socket_exhaust", (220, 220, 260, 280)),
    "wing": ("attach", "socket_wing", (180, 180, 240, 220)),
}
part_ids, part_files, assigned = set(), set(), set()
for p in pspec["parts"]:
    name, slot, level = p["id"], p["slot"], p["min_level"]
    if name in part_ids or p["glb"] in part_files or (slot, level) in assigned:
        fail(f"duplicate part ID, mesh or level mapping: {name}")
    part_ids.add(name)
    part_files.add(p["glb"])
    if slot not in mounts or level not in range(1, 5) or p["max_level"] != level:
        fail(f"part {name}: expected exact slot level 1..4")
        continue
    assigned.add((slot, level))
    mount, socket, caps = mounts[slot]
    if p["mount"] != mount or p["socket"] != socket:
        fail(f"part {name}: expected {mount} at {socket}")
    glb = parts_toml.parent / p["glb"]
    if not glb.is_file():
        fail(f"part {name} missing {glb.relative_to(ROOT)}")
        continue
    info = parse_glb(glb)
    doc = info["doc"]
    if info["tris"] > caps[level - 1]:
        fail(f"part {name} exceeds level budget ({info['tris']} > {caps[level - 1]})")
    if len(doc["nodes"]) != 1 or len(doc["meshes"]) != 1 or len(doc["meshes"][0]["primitives"]) != 1:
        fail(f"part {name}: one indexed mesh required")
        continue
    node = doc["nodes"][0]
    prim = doc["meshes"][0]["primitives"][0]
    if any(k in node for k in ("translation", "rotation", "matrix", "scale")) or node.get("name") != name:
        fail(f"part {name}: expected identity transform in socket space")
    if "indices" not in prim or not {"POSITION", "NORMAL", "COLOR_0"} <= prim["attributes"].keys():
        fail(f"part {name}: missing part geometry attributes")
        continue
    moving = p.get("moving_triangles", 0)
    if (moving != node.get("extras", {}).get("moving_triangles") or not 0 <= moving < info["tris"]
            or bool(moving) != (level >= 3 and slot in ("wing", "nitro"))
            or (slot == "nitro" and level == 4 and moving % 3)):
        fail(f"part {name}: invalid animation triangle range")
    pos = doc["accessors"][prim["attributes"]["POSITION"]]
    lo, hi = pos["min"], pos["max"]
    if not all(a <= 0 <= b for a, b in zip(lo, hi)):
        fail(f"part {name}: mesh does not straddle its socket origin")
    if slot == "wheels":
        for axis in (1, 2):
            if max(abs(lo[axis] + 0.303), abs(hi[axis] - 0.303)) > 1e-4:
                fail(f"part {name}: wheel not centred on X axle at body radius")
    if slot == "nitro" and level >= 2 and (lo[0] >= -0.294 or hi[0] <= 0.294 or lo[2] > -0.106):
        fail(f"part {name}: missing twin outlet coverage")
    print(f"OK part     {name:24s}: {info['tris']:4d}/{caps[level-1]} tris, {moving:3d} movable")
for slot in mounts:
    for level in range(1, 5):
        if (slot, level) not in assigned:
            fail(f"missing part {slot} level {level}")

# 3. Buildings registry
for kit_toml in sorted((ROOT / "assets" / "buildings").glob("*/kit.toml")):
    kspec = tomllib.loads(kit_toml.read_text(encoding="utf-8"))
    pal = kit_toml.parent / kspec["palette"]
    if not pal.is_file():
        fail(f"kit {kspec['id']} missing palette {pal.relative_to(ROOT)}")
    if kspec["id"] == "modern_metro":
        # The renderer addresses fixed pixel regions of these atlases.
        for name, size in [("road.png", (1024, 1024)), ("paving.png", (512, 1024)), ("plaza.png", (256, 256))]:
            path = kit_toml.parent / name
            if not path.is_file():
                fail(f"missing surface texture {path.relative_to(ROOT)}")
                continue
            with path.open("rb") as image:
                header = image.read(24)
            if len(header) != 24 or header[:8] != b"\x89PNG\r\n\x1a\n" or struct.unpack(">II", header[16:]) != size:
                fail(f"{path.relative_to(ROOT)} must be a {size[0]}x{size[1]} PNG")
    for b in kspec["blocks"]:
        glb = kit_toml.parent / b["glb"]
        if not glb.is_file():
            fail(f"kit {kspec['id']} block {b['id']} missing {glb.relative_to(ROOT)}")
            continue
        info = parse_glb(glb)
        if info["tris"] > 1400:
            fail(f"kit block {b['id']} has {info['tris']} tris > 1400")
        print(f"OK block    {b['id']:20s}: {info['tris']:5d} tris, {info['bytes']/1024:5.1f} KB")

# 4. Tracks registry
t_count = 0
for track_toml in sorted((ROOT / "assets" / "tracks").glob("*/track.toml")):
    t_count += 1
    tspec = tomllib.loads(track_toml.read_text(encoding="utf-8"))
    if tspec["is_lab"]:
        dims = tspec.get("arena_size", [])
        if not isinstance(dims, list) or len(dims) != 2 or not all(
            isinstance(m, (int, float)) and math.isfinite(m) and m > 2 for m in dims
        ):
            fail(f"practice arena {tspec['id']} needs a width and length greater than 2 m")
            continue
        if any(tspec.get(key) for key in ("points", "checkpoints", "boost_pads", "drs_zones")):
            fail(f"practice arena {tspec['id']} has circuit-only features")
        print(f"OK arena    {tspec['id']:20s}: {dims[0]:g} × {dims[1]:g} m")
    else:
        points = tspec.get("points", [])
        if len(points) < 6:
            fail(f"track {tspec['id']} needs at least 6 spline control points")
        print(f"OK track    {tspec['id']:20s}: {len(points)} pts, {len(tspec.get('checkpoints', []))} gates")
if t_count < 2:
    fail(f"expected at least 2 seed tracks, found {t_count}")

if errors:
    print(f"\nFAILED with {len(errors)} error(s).", file=sys.stderr)
    sys.exit(1)
print("\nALL CITYCART ASSET GATES PASSED!")
