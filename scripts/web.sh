#!/usr/bin/env bash
set -euo pipefail
: "${EMSDK:?Activate Emscripten 7.0.1 with emsdk_env.sh first}"
target=wasm32-unknown-emscripten
sysroot="$EMSDK/upstream/emscripten/cache/sysroot"
export CMAKE_TOOLCHAIN_FILE_wasm32_unknown_emscripten="$EMSDK/upstream/emscripten/cmake/Modules/Platform/Emscripten.cmake"
export BINDGEN_EXTRA_CLANG_ARGS_wasm32_unknown_emscripten="--sysroot=$sysroot"
export EMCC_CFLAGS="-sUSE_GLFW=3"
mkdir -p dist/web
device_input=$(cargo metadata --locked --format-version=1 --filter-platform "$target" | "${PYTHON:-python3}" -c '
import json, sys
metadata = json.load(sys.stdin)
graph = metadata["resolve"]
root = next(node for node in graph["nodes"] if node["id"] == graph["root"])
dependency = next(dep["pkg"] for dep in root["deps"] if dep["name"] == "gizlet_device_input")
print(next(pkg["manifest_path"] for pkg in metadata["packages"] if pkg["id"] == dependency))
')
device_input=$(dirname "$device_input")
cargo rustc --release --locked --target "$target" --bin citycart -- \
  -C link-arg=--js-library -C "link-arg=$PWD/web/saves.js" \
  -C link-arg=--js-library -C "link-arg=$device_input/web/src/emscripten.js" \
  -C link-arg=-sASYNCIFY -C link-arg=-sASYNCIFY_STACK_SIZE=131072 \
  -C link-arg=-sALLOW_MEMORY_GROWTH=1 -C link-arg=-sSTACK_SIZE=4194304 \
  -C link-arg=-sGL_ENABLE_GET_PROC_ADDRESS=1 -C link-arg=-sUSE_GLFW=3 \
  -C link-arg=-sFORCE_FILESYSTEM=1 \
  -C link-arg=-sEXPORTED_RUNTIME_METHODS=FS_createPath,FS_createDataFile,addRunDependency,removeRunDependency

# Cargo can reuse the link step even when art changes. Generate the data and its
# matching preload code together, independent of any older target directories.
release_dir="${CARGO_TARGET_DIR:-target}/$target/release"
"$EMSDK/upstream/emscripten/tools/file_packager" dist/web/citycart.data --preload \
  assets/vehicles@/assets/vehicles assets/parts@/assets/parts \
  assets/buildings@/assets/buildings assets/tracks@/assets/tracks \
  > dist/web/citycart.js
cat "$release_dir/citycart.js" >> dist/web/citycart.js
cp "$release_dir/citycart.wasm" dist/web/
cp web/player.js web/handheld.js web/handheld.css dist/web/
sed "s|\"/sdk/input/1.js\"|\"${GIZLET_INPUT_URL:-/sdk/input/1.js}\"|" web/index.html > dist/web/index.html
mkdir -p dist/web/licenses
cp LICENSE ASSETS.md dist/web/licenses/
