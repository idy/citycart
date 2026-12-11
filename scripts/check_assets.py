#!/usr/bin/env python3
"""Validates CityCart asset registries (vehicles, parts, buildings, tracks) against
the schema and triangle/node contracts in gizlet/citycart."""
import json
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
    return {"nodes": nodes, "materials": mats, "tris": tris, "bytes": len(data)}

# 1. Vehicles registry
veh_dir = ROOT / "assets" / "vehicles"
v_count = 0
for toml_path in sorted(veh_dir.glob("*/vehicle.toml")):
    v_count += 1
    spec = tomllib.loads(toml_path.read_text(encoding="utf-8"))
    vid = spec["id"]
    for key, limit in [("body_glb", 12000), ("lite_glb", 6500)]:
        glb = toml_path.parent / spec[key]
        if not glb.is_file():
            fail(f"vehicle {vid} missing {glb.relative_to(ROOT)}")
            continue
        info = parse_glb(glb)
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
    if len(tspec.get("points", [])) < 6:
        fail(f"track {tspec['id']} needs at least 6 spline control points")
    print(f"OK track    {tspec['id']:20s}: {len(tspec['points'])} pts, {len(tspec.get('checkpoints', []))} gates")
if t_count < 2:
    fail(f"expected at least 2 seed tracks, found {t_count}")

if errors:
    print(f"\nFAILED with {len(errors)} error(s).", file=sys.stderr)
    sys.exit(1)
print("\nALL CITYCART ASSET GATES PASSED!")
