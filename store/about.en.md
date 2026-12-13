# CityCart

**CityCart** is a 3D PopKart-style arcade street drift racer built in Rust + raylib for Gizlet handhelds, desktop, and web browsers.

## What You Can Do

- **Race Three AI Rivals**: Quick Race puts you at the back of a 4-kart, 3-lap street race against KAI, MAX and LEO, each with a different driving style, a name tag and a live place. They get stronger as your license grows, and the HUD calls out overtakes, being passed, gaps and the final lap.
- **Engine, Tyres and Music**: the engine note follows your speed, drifts squeal, nearby rivals are audible, and the lobby and races have their own looping tracks (switch music off in the pause menu). All synthesized at startup, so the download stays small.
- **Master 120 Hz PopKart Drift Tech**: Pull off clean corner drifts, counter-steer mini-boosts, chained double-boosts, straight-line cut-drifts, continuous N2O drag-drifts, and high-speed wall slides.
- **Seven Race Modes**:
  1. **Street Race**: The Quick Race: 4 karts, 3 laps, you start last against KAI, MAX and LEO.
  2. **Drift Lab**: A 220 × 200 m open pad with live slip-angle and boost feedback for free practice.
  3. **Time Attack**: 2-lap sprint against Bronze, Silver, Gold, and Personal Best ghost racers.
  4. **Checkpoint Rush**: Countdown survival through glowing neon gates — boost across to trigger **Hot Gate** time, N2O, and coin combos.
  5. **Knockout Race**: 4-kart 3-lap elimination where 4th place drops out every lap until a 1v1 finale.
  6. **City F1 GP**: 1-lap Q1 qualifying plus a 4-lap street race with tire wear, a 2.5-second **Pit Stop** (fresh softs + full dual N2O), and dual **DRS** slipstream zones.
  7. **World Tour Cup**: Multi-stage points tournament with inter-stage garage tuning and car swapping.
- **Meme Garage, Socket Upgrades & Clunker Economy**: Start with **OFO-199** and save coins for **TOFU-86**. Upgrade Engine, Tires, Nitro, and Drift ECU across 4 levels with visible 3D parts, swap paint and nitro flame colors, and manage each kart's full-power mileage: when it wears out into a smoking Clunker (`-20%` top speed), keep driving it, collect it, or scrap it for coins toward a fresh ride.
- **Five-Tier License Ladder**: Earn Rookie, L3, L2, L1, and PRO certifications to unlock faster S1–S4 speed classes and coin bonuses.

## Tips

- Release and tap **A** (or **Up / W**) right after straightening out of a drift to chain a **Mini-Boost** into a **Double-Boost**.
- Drift Lab and License exam retries never consume vehicle mileage.
- In City F1 GP, pitting on Lap 2 or 3 refreshes grip and refills both N2O bottles for a blistering closing stint.

## Credits

Built with Rust, raylib, `rayui`, and `gizlet-device-input`. Original 3D models created in Blender; MIT licensed.
