#!/usr/bin/env bash
# scripts/package.sh [TARGET...]: builds CityCart for each declared target and
# writes dist/<id>-<version>-<target>-<tier>.gzl. Defaults to Gizlet OS arm64.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
PYTHON=${PYTHON:-python3}
"$PYTHON" -c 'import sys, tomllib; sys.exit(sys.version_info < (3, 11))' 2>/dev/null || {
    echo "package: $PYTHON is older than Python 3.11; set PYTHON to a newer one" >&2
    exit 1
}
version=$("$PYTHON" -c 'import tomllib; print(tomllib.load(open("gizlet.toml", "rb"))["version"])')
host=$(uname -s)

if [[ $# -eq 0 ]]; then
    set -- aarch64-unknown-linux-gnu
fi

for target in "$@"; do
    out=$root/dist/$target
    if [[ "$target" == "wasm32-unknown-emscripten" ]]; then
        GIZLET_APP_VERSION="$version" bash scripts/web.sh
        rm -rf "$out"
        mkdir -p "$out"
        cp -R dist/web/. "$out/"
        "$PYTHON" scripts/pack.py "$out" "$target"
        continue
    fi

    exe=citycart
    features=()
    case "$target" in
        aarch64-unknown-linux-gnu)
            : "${GIZLET_RAYLIB_LIB:?set GIZLET_RAYLIB_LIB to the folder holding runtime 1 libraylib.so}"
            [[ -f "$GIZLET_RAYLIB_LIB/libraylib.so" ]] || { echo "package: no libraylib.so in $GIZLET_RAYLIB_LIB" >&2; exit 1; }
            zig_lib=$(zig env | sed -n -e 's/.*\.lib_dir = "\(.*\)".*/\1/p' -e 's/.*"lib_dir": *"\([^"]*\)".*/\1/p')
            inc=$zig_lib/libc/include
            [[ -d "$inc/generic-glibc" ]] || { echo "package: zig glibc headers missing under $inc" >&2; exit 1; }
            export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$root/scripts/zig-cc"
            export CC_aarch64_unknown_linux_gnu="$root/scripts/zig-cc"
            export BINDGEN_EXTRA_CLANG_ARGS_aarch64_unknown_linux_gnu="-isystem $inc/aarch64-linux-gnu -isystem $inc/generic-glibc -isystem $inc/any-linux-any"
            features=(--features gizlet-os)
            ;;
        aarch64-apple-darwin | x86_64-apple-darwin)
            [[ $host == Darwin ]] || { echo "package: $target builds only on macOS" >&2; exit 1; }
            ;;
        x86_64-pc-windows-msvc)
            case "$host" in
                MINGW* | MSYS* | CYGWIN*) ;;
                *) echo "package: $target builds only on Windows" >&2; exit 1 ;;
            esac
            exe=citycart.exe
            ;;
        *)
            echo "package: gizlet.toml declares no package for $target" >&2
            exit 1
            ;;
    esac

    GIZLET_APP_VERSION="$version" cargo build --release --locked --target "$target" ${features[@]+"${features[@]}"}
    rm -rf "$out"
    mkdir -p "$out/bin" "$out/licenses" "$out/assets"
    cp "target/$target/release/$exe" "$out/bin/$exe"
    cp -R assets/vehicles assets/parts assets/buildings assets/tracks "$out/assets/"
    cp LICENSE "$out/licenses/citycart-MIT.txt"
    cp ASSETS.md "$out/licenses/ASSETS.md"
    "$PYTHON" scripts/pack.py "$out" "$target"
done
