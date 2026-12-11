"""Writes manifest.json and CHECKSUMS into a package folder and zips it to
dist/<id>-<version>-<target>-<tier>.gzl.

Usage: pack.py PACKAGE_DIR TARGET
"""

import hashlib
import json
import shutil
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

app = Path(sys.argv[1])
target = sys.argv[2]
spec = tomllib.loads(Path("gizlet.toml").read_text(encoding="utf-8"))
packages = [p for p in spec["packages"] if p["target"] == target]
if len(packages) != 1:
    sys.exit(f"gizlet.toml declares no single package for {target}")
(package,) = packages
if not (app / package["entry"]).is_file():
    sys.exit(f"{package['entry']} is not in {app}")

manifest = {"schema": 1}
for key in ("id", "name", "names", "version", "category", "description", "descriptions", "color", "runtime"):
    if key in spec:
        manifest[key] = spec[key]
for key in ("target", "tier", "entry"):
    manifest[key] = package[key]
manifest["icon"] = "icon.png"

(app / "licenses").mkdir(parents=True, exist_ok=True)
metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", target,
]))
rayui = next(Path(pkg["manifest_path"]).parent for pkg in metadata["packages"] if pkg["name"] == "rayui")
shutil.copyfile(rayui / "LICENSE", app / "licenses/rayui-MIT.txt")
for notice in ["Inter-OFL.txt", "SpaceGrotesk-OFL.txt", "DroidSansFallback-LICENSE.txt"]:
    src = rayui / "fonts" / notice
    if src.is_file():
        shutil.copyfile(src, app / "licenses" / notice)
device_input = next(
    Path(pkg["manifest_path"]).parent for pkg in metadata["packages"] if pkg["name"] == "gizlet-device-input"
)
shutil.copyfile(device_input / "LICENSE", app / "licenses/gizlet-device-input-MIT.txt")
shutil.copyfile(spec["icon"], app / manifest["icon"])
(app / "manifest.json").write_text(
    json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n"
)

output = app.parent / "{id}-{version}-{target}-{tier}.gzl".format(**manifest)
checksum_path = app / "CHECKSUMS"
paths = sorted(path for path in app.rglob("*") if path.is_file() and path != checksum_path)
checksums = []
for path in paths:
    with path.open("rb") as source:
        digest = hashlib.file_digest(source, "sha256").hexdigest()
    checksums.append(f"{digest}  {path.relative_to(app).as_posix()}\n")
checksum_path.write_text("".join(checksums), encoding="utf-8", newline="\n")
with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED, allowZip64=False) as archive:
    for path in [*paths, checksum_path]:
        info = zipfile.ZipInfo.from_file(path, path.relative_to(app).as_posix())
        if path.relative_to(app).as_posix() == package["entry"] and target != "wasm32-unknown-emscripten":
            info.external_attr = (0o100755 << 16)
        info.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(info, path.read_bytes())
print(output)
