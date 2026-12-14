# CityCart · 城市卡丁车

PopKart-style 3D arcade street drift kart racer built in Rust + raylib for **Gizlet OS (R36MAX2 / R36S)**, **macOS**, **Windows**, and **WebAssembly (`gizlet.io` Play Online)**.

![CityCart Cover](store/cover.png)

## Features

- **120 Hz Deterministic Arcade Drift Physics**: Drift initiation, counter-steer Mini-Boost, chained Double-Boost, Cut-Drift (断位漂移), N2O Drag-Drift (拖漂), Wall Slide (贴弯滑墙), Drafting slipstream, and deterministic Ghost replay.
- **Seven Race Modes**: Street Race (Quick Race: 4 karts, 3 laps, you start last against three AI rivals), Drift Lab (open practice with live telemetry), Time Attack (Bronze/Silver/Gold/PB Ghost), Checkpoint Rush (Hot Gate combos), Knockout Elimination (4-kart 3-lap), City F1 GP (Q1 Qualifying + 4-lap Race + 2.5s Pit Stop + dual DRS), and World Tour Tournament.
- **AI Rivals**: KAI (smooth), MAX (aggressive) and LEO (blocker) pick different lines in Street Race, move out to pass, and lose or trade speed on contact. Their karts and pace grow with your license, with a capped (≤ 5 %) catch-up only beyond 180 m. The HUD shows gaps ahead and behind, overtakes and the final lap.
- **Race Feedback**: an original lobby theme and race score, musical start and final-lap cues, and distinct sounds and effects for tire slip, impacts, and boosts. Controllers with rumble support give short feedback pulses.
- **Data-Driven Assets**: `assets/vehicles/`, `assets/parts/`, `assets/buildings/`, `assets/tracks/`, plus `scripts/check_assets.py` validation. Add new karts, upgrade sockets, building kits, or city circuits without modifying core Rust code.
- **Vehicles and racers**. Start in the blue and white Aurora 02 or ride the two-wheel OFO-199. Open Garage → Drivers to choose Blaze, Sprout, Aya or Rin. Press X for a close-up or full view. Confirm with A or take a test ride with Y. Closed cars such as the TOFU-86 keep their tinted windows and hide the driver.
- **Tracks**. Race the Shanghai Bund circuit or practise in a 220 × 200 m open drift yard.
- **Garage Economy & License Ladder**: 4-slot Lv.1→4 upgrades, 7 paint & 5 flame shader colors, full-power mileage with sudden Clunker breakdown state (still drivable/collectible, or scrap-for-coins with last-car anti-deadlock), and 5-tier License progression (`Rookie → L3 → L2 → L1 → PRO`).

## Controls

| Action | Gizlet Handheld / Controller | Desktop Keyboard |
| --- | --- | --- |
| Steer / Navigate | D-Pad / Left Stick | Arrow Keys / `W A S D` |
| Gas / Tap Mini & Double Boost / Confirm | `A` (or `R2`) | `Up` / `W` / `Space` / `Enter` / `K` |
| Drift / Cut-Drift | `R1` or `B` | `Shift` / `E` / `J` |
| Fire N2O Nitro | `L1` or `X` | `Ctrl` / `Q` / `I` |
| Brake / Reverse | `Y` (or `L2`) | `Down` / `S` / `U` / `Z` |
| Back (menus) | `B` | `Backspace` / `J` |
| Garage tabs | `L1` / `R1` | `Q` / `E` |
| Tap: reset kart · Hold: restart | `Select` | `R` (tap) / `O` |
| Language (lobby) | `Select` | `O` |
| Pause / settings | `Start` | `P` |

DRS opens by itself in a DRS zone when you are within 1.0 s of the car ahead.

Turn in and tap Drift for a shallow slide, or hold it to carry a longer arc. Counter-steer as the rear steps out and let the kart straighten. When the slide is long enough, release gas and tap it around the moment the kart catches grip for a mini-boost. A second Drift tap while counter-steering can cut a developed slide short.

The open drift yard has no laps. Use it to compare short taps and held drifts at the same speed. Tap reset to return to the starting spot and restore one practice nitro bottle if empty.

Steering is quicker at low speed and steadier near top speed. Lift or brake before a tight corner, then use the boost on the way out.

In Street Race, press the gas as the lights turn green for a launch boost.

Press `X` in the lobby or use the pause menu to cycle the music between Full, Off, and Low. The pause menu also controls vibration and camera shake and speed effects. If a browser blocks audio on startup, use the in-game Enable sound button.

## Development

```bash
./scripts/dev.sh test      # Validate asset registries & run Rust unit tests
./scripts/dev.sh run       # Build and run locally (release)
./scripts/dev.sh package   # Build Gizlet OS .gzl package (requires GIZLET_RAYLIB_LIB & zig)
```

License: MIT (see `LICENSE` and `ASSETS.md`).
