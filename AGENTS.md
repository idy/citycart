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
- `assets/vehicles/<id>/` (`vehicle.toml`, `body.glb`, `body_lite.glb`, `body_ai.glb`) use +Z forward and Y=0 ground. Layout `kart` shows a rider. Layout `enclosed` hides it. Both have four Wheel_FL/FR/RL/RR pivots. Layout `bicycle` has exactly Wheel_F and Wheel_R, plus socket_driver, socket_handlebar, socket_crank and socket_fx. Check each pose in the hidden `portraits` and `drivers` scenes with `CITYCART_VEHICLE=kart_base` or `ofo199` and `CITYCART_DRIVER=0..3`.
- `assets/parts/` (`parts.toml` + `<slot>/<id>/part.glb`): origin-aligned socket parts.
- `assets/buildings/<kit>/` (`kit.toml` + `palette.png` + `*.glb`): shared 256×256 palette atlas statically batched per 40m track chunk.
- `assets/tracks/<id>/track.toml`: 3D Catmull-Rom spline, Pit Lane, DRS zones, checkpoints, boost pads, and landmark anchors.

Run `python3 scripts/check_assets.py .` (Python 3.11+) after changing any `.glb` or `.toml` asset.

## UI

All text is drawn with rayui (`ui::text*`); do not add fonts. Screens get their game feel from the shapes in `src/ui.rs`: slanted plates with ink outline and hard shadow (`ui::plate`), key caps and the hint bar, segmented bars, icons, the checkered screen wipe, and focus/entrance animation driven by `App::screen_t` / `App::focus_t` in `src/screens.rs`.

## Audio

No audio files: `src/audio.rs` synthesizes one-shot effects plus looping engine, squeal and music, renders loops to in-memory WAV and plays them as raylib music streams (`AudioBank::frame` feeds them every frame). Loops must stay exactly periodic; `audio::tests` check the wrap point.

## Captures and profiling (never open a visible window)

- `CITYCART_CAPTURE=out.png CITYCART_SCENE=<scene> CITYCART_WINDOW=1024x768 target/release/citycart` renders one hidden frame; scenes: `title modes garage style dealer license race rush f1 pause result stamp`. Hidden runs set `GLFW_COCOA_MENUBAR` off, so they never take focus on macOS.
- `CITYCART_HANDHELD_SIM=1 CITYCART_PROFILE_FRAMES=3000 target/release/citycart` (Street Race; `CITYCART_PROFILE_MODE=knockout` for the v0.2 benchmark) measures the R36MAX2 path (lite/AI LODs, 40 m view-culled batches) and prints draws and triangles; it also prints the baked batch sizes. Frame times on a Mac mean nothing; time on the device.

## Performance Constraints (R36MAX2 / Mali-G31)

- Keep 3D rendering inside a pre-`BeginDrawing()` 448×336 offscreen FBO on `gizlet-os`.
- Keep worst-case frustum under 22k tris and 35 draw calls using static track/building chunk merging and `body_lite.glb`.
- Never call `UpdateMeshBuffer` on in-flight GPU VBOs; use static indexed VBOs and vertex-lit shaders with `precision mediump float;` on GLES.
- Keep audio synthesis on a background thread or pre-baked at startup; never stall the frame loop.
