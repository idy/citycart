# Assets and Credits

All 3D models, textures, procedural audio waveforms, and Store artwork shipped in `idy/citycart` are original works created for this repository under the MIT license (unless noted otherwise below).

## Original 3D Models & Textures (MIT)

- `assets/vehicles/ofo199/{body.glb,body_lite.glb}` — Sculpted in Blender 4.5.17 via `scripts/blender/build_ofo199.py` (includes embedded procedural `199` plate texture).
- `assets/vehicles/tofu86/{body.glb,body_lite.glb}` — Sculpted in Blender 4.5.17 via `scripts/blender/build_tofu86.py` (includes embedded procedural `藤原豆腐` & `86-239` UV decal atlas).
- `assets/vehicles/common/driver.glb` — Stylized helmeted kart driver generated via `scripts/blender/build_seed_assets.py`.
- `assets/parts/{engine,wheels,nitro,wing}/*/*.glb` — 8 modular upgrade socket parts generated via `scripts/blender/build_seed_assets.py`.
- `assets/buildings/modern_metro/{palette.png,*.glb}` — 9 shared-palette urban building and street prop modules generated via `scripts/blender/build_seed_assets.py`.

## Store Artwork (Original / Project-Generated, Redistributable under MIT)

- `store/icon.png` — 1024×1024 full-bleed CityCart arcade key icon created specifically for CityCart.
- `store/cover.png` — 1920×1080 full-bleed Shanghai Bund twilight drift key art created specifically for CityCart.
- `docs/screenshots/*.png` — 1024×768 4:3 in-game captures rendered directly by the `citycart` engine.

## Runtime Libraries & Bundled Fonts

- `rayui` (MIT) and its bundled fonts (`Inter` OFL, `Space Grotesk` OFL, `DroidSansFallback` Apache-2.0) — license files automatically bundled by `scripts/pack.py`.
- `gizlet-device-input` (MIT) — license file automatically bundled by `scripts/pack.py`.
- `raylib` (zlib/libpng) — statically linked on desktop/web, runtime-linked on Gizlet OS Runtime 1.
