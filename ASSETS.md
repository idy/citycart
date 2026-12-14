# Assets and Credits

All 3D models, textures, procedural audio waveforms, and Store artwork shipped in `idy/citycart` are original works created for this repository under the MIT license (unless noted otherwise below).

## Original 3D Models & Textures (MIT)

- `assets/vehicles/ofo199/{body.glb,body_lite.glb,body_ai.glb}` — Sculpted in Blender 4.5.17 via `scripts/blender/build_ofo199.py` (includes embedded procedural `199` plate texture; desktop, handheld and AI-kart LODs are built from the same code at different tube/torus/lathe resolutions).
- `assets/vehicles/tofu86/{body.glb,body_lite.glb,body_ai.glb}` — Chibi widebody AE86-style "panda" hatchback sculpted in Blender 4.5.17 via `scripts/blender/build_tofu86.py` (includes an embedded 256×128 decal atlas: `藤原豆腐店（自家用）` door sign and the tail-light garnish with the `86-239` plate; desktop, handheld and AI-kart LODs built from the same code).
- `assets/vehicles/common/driver.glb` — Chibi big-head helmeted kart driver generated via `scripts/blender/build_driver.py`.
- `assets/parts/{engine,wheels,nitro,wing}/*/*.glb` — 8 modular upgrade socket parts generated via `scripts/blender/build_parts.py`.
- `assets/buildings/modern_metro/{palette.png,road.png,*.glb}` — 11 shared-palette building and street modules generated via `scripts/blender/build_metro_kit.py`. The 256×256 palette includes facade, marquee, awning and sign tiles for the arcade houses, cinema and glass towers.
- `assets/buildings/modern_metro/waterfront.png` — original illustrated Shanghai skyline and river reflections generated with OpenAI ImageGen for CityCart. The renderer wraps the panorama around the camera.
- Chinese/Latin lettering in the decal atlas and the palette signs is rasterised at build time from the system CJK font (`STHeiti` / `Hiragino Sans GB` on macOS); no font file is shipped.
- `scripts/blender/render_preview.py` renders studio previews of the exported GLBs (vehicles with the driver and parts mounted as in `src/render3d.rs`, or contact sheets).

## Store Artwork (Original / Project-Generated, Redistributable under MIT)

- `store/icon.png` — 1024×1024 full-bleed CityCart arcade key icon created specifically for CityCart.
- `store/cover.png` — 1920×1080 full-bleed Shanghai Bund twilight drift key art created specifically for CityCart.
- `docs/screenshots/*.png` — 1024×768 4:3 in-game captures rendered directly by the `citycart` engine.

## Runtime Libraries & Bundled Fonts

- `rayui` (MIT) and its bundled fonts (`Inter` OFL, `Space Grotesk` OFL, `DroidSansFallback` Apache-2.0) — license files automatically bundled by `scripts/pack.py`.
- `gizlet-device-input` (MIT) — license file automatically bundled by `scripts/pack.py`.
- `raylib` (zlib/libpng) — statically linked on desktop/web, runtime-linked on Gizlet OS Runtime 1.
