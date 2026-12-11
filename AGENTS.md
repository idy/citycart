# CityCart Agent Guide

CityCart (`io.github.idy.citycart`) is a 3D PopKart-style arcade street drift kart racer for Gizlet OS (R36MAX2 / R36S), macOS, Windows, and WebAssembly (`gizlet.io` Play Online).

## Commands

- Run desktop release build: `./scripts/dev.sh run`
- Build desktop binary: `./scripts/dev.sh build`
- Validate asset registries and run unit tests: `./scripts/dev.sh test`
- Package for Gizlet OS (`aarch64-unknown-linux-gnu`), desktop, or web: `./scripts/dev.sh package [TARGET...]`
- Build & test web package (requires Emscripten 7.0.1 + Playwright): `./scripts/dev.sh web` / `./scripts/dev.sh test-web`

## Data-Driven Asset Registries

All content is decoupled from core Rust code under `assets/`:
- `assets/vehicles/<id>/` (`vehicle.toml` + `body.glb` + `body_lite.glb`): `+Z` forward, `Y=0` ground, `Wheel_FL/FR/RL/RR`, `socket_{engine,exhaust,wing,driver,fx_l,fx_r}`, `Mat_PaintPrimary`.
- `assets/parts/` (`parts.toml` + `<slot>/<id>/part.glb`): origin-aligned socket parts.
- `assets/buildings/<kit>/` (`kit.toml` + `palette.png` + `*.glb`): shared 256×256 palette atlas statically batched per 40m track chunk.
- `assets/tracks/<id>/track.toml`: 3D Catmull-Rom spline, Pit Lane, DRS zones, checkpoints, boost pads, and landmark anchors.

Run `python3 scripts/check_assets.py .` after changing any `.glb` or `.toml` asset.

## Performance Constraints (R36MAX2 / Mali-G31)

- Keep 3D rendering inside a pre-`BeginDrawing()` 448×336 offscreen FBO on `gizlet-os`.
- Keep worst-case frustum under 22k tris and 35 draw calls using static track/building chunk merging and `body_lite.glb`.
- Never call `UpdateMeshBuffer` on in-flight GPU VBOs; use static indexed VBOs and vertex-lit shaders with `precision mediump float;` on GLES.
- Keep audio synthesis on a background thread or pre-baked at startup; never stall the frame loop.
