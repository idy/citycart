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


def check_vehicle_layout(vid, key, world, min_y, ref=None):
    w = {k: world.get(k) for k in ("Wheel_FL", "Wheel_FR", "Wheel_RL", "Wheel_RR")}
    if any(v is None for v in w.values()):
        return
    if not min(w["Wheel_FL"][2], w["Wheel_FR"][2]) > max(w["Wheel_RL"][2], w["Wheel_RR"][2]):
        fail(f"vehicle {vid} ({key}) front wheels are not ahead (+Z) of the rear wheels")
    for l, r in (("Wheel_FL", "Wheel_FR"), ("Wheel_RL", "Wheel_RR")):
        if abs(w[l][0] + w[r][0]) > 0.02 or abs(w[l][1] - w[r][1]) > 0.02 or abs(w[l][2] - w[r][2]) > 0.02:
            fail(f"vehicle {vid} ({key}) {l}/{r} are not mirrored across X")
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
    ref_layout = None
    # ai_glb (handheld AI-kart LOD) is optional; when present it must match body_glb's layout too
    for key, limit in [("body_glb", 12000), ("lite_glb", 6500), ("ai_glb", 1800)]:
        if key == "ai_glb" and key not in spec:
            continue
        glb = toml_path.parent / spec[key]
        if not glb.is_file():
            fail(f"vehicle {vid} missing {glb.relative_to(ROOT)}")
            continue
        info = parse_glb(glb)
        world, min_y = vehicle_layout(info["doc"])
        check_vehicle_layout(vid, key, world, min_y, ref_layout)
        if key == "body_glb":
            ref_layout = world
        for req_node in ("Wheel_FL", "Wheel_FR", "Wheel_RL", "Wheel_RR", "socket_engine", "socket_exhaust", "socket_wing", "socket_driver"):
            if req_node not in info["nodes"]:
                fail(f"vehicle {vid} ({key}) missing node {req_node}")
        if "Mat_PaintPrimary" not in info["materials"]:
            fail(f"vehicle {vid} ({key}) missing material Mat_PaintPrimary")
        if info["tris"] > limit:
            fail(f"vehicle {vid} ({key}) has {info['tris']} tris > {limit}")
        print(f"OK vehicle {vid:8s} {key:8s}: {info['tris']:5d} tris, {info['bytes']/1024:6.1f} KB")
if v_count < 2:
    fail(f"expected at least 2 seed vehicles, found {v_count}")

# Driver
driver_glb = veh_dir / "common" / "driver.glb"
if not driver_glb.is_file():
    fail("missing assets/vehicles/common/driver.glb")
else:
    d_info = parse_glb(driver_glb)
    print(f"OK driver   common  : {d_info['tris']:5d} tris, {d_info['bytes']/1024:6.1f} KB")

# 2. Parts registry
parts_toml = ROOT / "assets" / "parts" / "parts.toml"
pspec = tomllib.loads(parts_toml.read_text(encoding="utf-8"))
for p in pspec["parts"]:
    glb = parts_toml.parent / p["glb"]
    if not glb.is_file():
        fail(f"part {p['id']} missing {glb.relative_to(ROOT)}")
        continue
    info = parse_glb(glb)
    if info["tris"] > 1200:
        fail(f"part {p['id']} has {info['tris']} tris > 1200")
    print(f"OK part     {p['id']:20s}: {info['tris']:5d} tris, {info['bytes']/1024:5.1f} KB")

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
