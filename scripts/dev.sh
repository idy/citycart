#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
mode=${1:-run}
if [[ $# -gt 0 ]]; then
    shift
fi

case "$mode" in
    run) exec cargo run --locked --release -- "$@" ;;
    build) exec cargo build --locked --release "$@" ;;
    test)
        "${PYTHON:-python3}" scripts/check_assets.py .
        exec cargo test --locked "$@"
        ;;
    package) exec bash scripts/package.sh "$@" ;;
    web) exec bash scripts/web.sh "$@" ;;
    test-web)
        if [[ -z ${GIZLET_INPUT_SDK:-} ]]; then
            manifest=$(cargo metadata --locked --format-version=1 --filter-platform wasm32-unknown-emscripten | "${PYTHON:-python3}" -c '
import json, sys
metadata = json.load(sys.stdin)
graph = metadata["resolve"]
root = next(node for node in graph["nodes"] if node["id"] == graph["root"])
dependency = next(dep["pkg"] for dep in root["deps"] if dep["name"] == "gizlet_device_input")
print(next(pkg["manifest_path"] for pkg in metadata["packages"] if pkg["id"] == dependency))
')
            export GIZLET_INPUT_SDK="$(dirname "$manifest")/web/src"
        fi
        node web/playtest.mjs "$@"
        exec node web/playtest-hosted.mjs
        ;;
    *)
        printf '%s\n' 'Usage: scripts/dev.sh {run|build|test|package|web|test-web} [arguments]' >&2
        exit 2
        ;;
esac
