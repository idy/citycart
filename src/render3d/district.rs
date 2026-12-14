//! City-specific material tags and effects. The texture atlas, framebuffer
//! and particle draw are shared with the normal race renderer.
use super::{append_building, fx_alpha, fx_billboard, fx_ribbon, CpuMesh, FxTile, FxView, RaceSession, Renderer3D};
use crate::m3::{rgb, v3, M4, V3};
use crate::track::{TrackGeom, TrackSeg};
use raylib_sys as ffi;
use std::collections::HashMap;

// Opaque vertex alpha carries these tags up to the vertex shader. Live alpha
// is restored there. Vehicles and negative-U driver materials are unmodified.
const RAIN: u8 = 1;
const TIDE: u8 = 2;
pub(super) const MAGLEV: u8 = 3;
const DISPLAY: u8 = 4;
const LIGHT: u8 = 5;
const PANEL: u8 = 6;
pub(super) const SHORE: u8 = 7;
const OVERPASS: u8 = 8;
pub(super) const MAX_QUADS: usize = 88;

pub(super) fn surface(track: &TrackGeom, a: TrackSeg) -> u8 {
    match track.id.as_str() {
        "cloud_bathhouse" if track.water_at(a.s) => TIDE,
        "cloud_bathhouse" if a.pos.y > 0.6 => OVERPASS,
        "cyber_2077" if a.pos.y > 4.0 => MAGLEV,
        "gotham_rain" | "london_bridge" | "vegas_strip" | "cyber_2077" => RAIN,
        _ => 255,
    }
}

pub(super) fn under_leaf(track: &TrackGeom, a: TrackSeg, b: TrackSeg) -> bool {
    track.id == "london_bridge" && a.pos.z.abs().max(b.pos.z.abs()) <= 14.0 && a.pos.x.abs() < 0.5
}

// Rigid leaves are hinged 14 m either side of the centre. The far leaf
// faces back towards the oncoming kart, with the same positive lift.
pub(super) fn leaf_pose(direction: f32, clock: f32) -> M4 {
    let angle = crate::sim::flight::Flight::leaf_angle(clock);
    M4::translate(v3(0., 10., direction * 14.))
        .mul(M4::rot_y(if direction > 0. { std::f32::consts::PI } else { 0. }))
        .mul(M4::rot_x(-angle))
}

pub(super) fn pose(sim: &RaceSession, racer: &super::Racer) -> crate::sim::flight::Flight {
    let mut flight = racer.flight;
    if sim.track.id == "london_bridge" {
        // Reset and route-inspection frames can precede the first physics
        // tick. Sample the same deck even then, without touching the replay.
        let axis = sim.track_def.jumps[0][0] * sim.track.total_len;
        flight.bridge(racer.s - axis, sim.race_time_s);
        flight.height = flight.height.max(flight.deck);
    }
    flight
}

fn material(id: &str, [u, v]: [f32; 2]) -> u8 {
    let (x, y) = ((u * 256.) as usize, (v * 256.) as usize);
    if (160..224).contains(&y) {
        if x < 128 && matches!(id, "lv_orb" | "cyber_array") {
            return DISPLAY;
        }
        if (128..192).contains(&x) && matches!(id, "cyber_loop" | "cyber_portal" | "cyber_rail") {
            return PANEL;
        }
    }
    if y < 64 {
        let cell = y / 16 * 16 + x / 16;
        if matches!(cell, 23 | 27 | 30)
            || (id.starts_with("cyber_") && matches!(cell, 16 | 61 | 62))
            || (id.starts_with("cloud_") && matches!(cell, 58 | 59 | 63))
        {
            return LIGHT;
        }
    }
    if (64..96).contains(&y)
        && (x < 32 || (64..96).contains(&x))
        && (id.starts_with("cloud_") || id.starts_with("gotham_") || id.starts_with("cyber_"))
    {
        return LIGHT;
    }
    255
}

/// Strip the glass triangles from both opaque LODs. Store a single copy of
/// the ribbon per placement, with the same transform as its opaque frame.
pub(super) fn prepare(track: &TrackGeom, blocks: &mut HashMap<String, CpuMesh>) -> CpuMesh {
    let mut glass = CpuMesh::default();
    if !matches!(
        track.id.as_str(),
        "vegas_strip"
            | "cyber_2077"
            | "gotham_rain"
            | "cloud_bathhouse"
            | "london_bridge"
            | "chongqing_8d"
            | "monaco_gp"
    ) {
        return glass;
    }
    // Blended surfaces must not change order between launches.
    let mut meshes: Vec<_> = blocks.iter_mut().collect();
    meshes.sort_unstable_by(|a, b| a.0.cmp(b.0));
    for (name, mesh) in meshes {
        let id = name.strip_suffix("_far").unwrap_or(name);
        for (color, &uv) in mesh.colors.iter_mut().zip(&mesh.texcoords) {
            color[3] = material(id, uv);
        }
        if !mesh.colors.iter().any(|c| c[3] == PANEL) {
            continue;
        }
        let mut transparent = Vec::new();
        let mut opaque = Vec::new();
        for tri in mesh.indices.chunks_exact(3) {
            let dst = if tri.iter().all(|&v| mesh.colors[v as usize][3] == PANEL) {
                &mut transparent
            } else {
                &mut opaque
            };
            dst.extend_from_slice(tri);
        }
        mesh.indices = opaque;
        if id == name && !transparent.is_empty() {
            let mut panels = mesh.clone();
            panels.indices = transparent;
            for placement in track.buildings.iter().filter(|p| p.block_id == id) {
                append_building(&mut glass, &panels, placement);
            }
        }
    }
    glass
}

impl Renderer3D {
    pub(super) fn bind_skyline(&self) {
        let id = self
            .horizon
            .as_ref()
            .map_or(self.white_tex.tex.id, |(_, sky)| sky.tex.id);
        self.set_f32(self.locs.city_time, 0.);
        let unit = 2i32;
        unsafe {
            ffi::rlActiveTextureSlot(unit);
            ffi::rlEnableTexture(id);
            ffi::rlActiveTextureSlot(0);
            ffi::rlSetUniform(
                self.locs.skyline,
                (&unit as *const i32).cast(),
                ffi::ShaderUniformDataType::SHADER_UNIFORM_INT as i32,
                1,
            );
        }
    }

    pub(super) fn draw_glass(&mut self) {
        let Some(track) = &self.baked else { return };
        let Some(glass) = &track.glass else { return };
        let palette = track.palette_tex.as_ref().map_or(self.white_tex.tex, |p| p.tex);
        let (mesh, tris) = (glass.mesh, glass.tris);
        unsafe {
            ffi::rlDisableBackfaceCulling();
            ffi::rlEnableColorBlend();
            ffi::rlDisableDepthMask();
        }
        self.draw_raw(mesh, tris, palette, rgb(0xffffff), M4::IDENTITY);
        unsafe {
            ffi::rlEnableBackfaceCulling();
            ffi::rlDisableColorBlend();
            ffi::rlEnableDepthMask();
        }
    }
}

/// Fade a ribbon smoothly across the beam and from the fixture to the sky.
fn shaft(start: V3, end: V3, side: V3, width: f32, color: u32, alpha: f32) {
    let a = side * 0.76;
    let b = side * width;
    let c = rgb(color);
    for ((p, attenuation), [u, v]) in [(start - a, 1.0), (end - b, 0.), (end + b, 0.), (start + a, 1.0)]
        .into_iter()
        .zip(FxTile::Rubber.uv())
    {
        unsafe {
            ffi::rlColor4ub(c.r, c.g, c.b, (255. * alpha * attenuation) as u8);
            ffi::rlTexCoord2f(u, v);
            ffi::rlVertex3f(p.x, p.y, p.z);
        }
    }
}

pub(super) fn ambient(sim: &RaceSession, eye: V3, view: FxView) -> usize {
    let mut spent = 0;
    let t = sim.race_time_s;
    let track = &sim.track_def;
    let forward = view.forward;
    let visible = |point: V3, reach: f32| (point - eye).len_sq() < reach * reach && forward.dot(point - eye) > 0.;
    // Bright drops follow the eight existing fountain arcs on each bank.
    // Sample both sides of the crest on the same clock, without spawning
    // persistent particles in the simulation or its deterministic replays.
    if track.id == "vegas_strip" {
        if let Some(pool) = track.landmarks.iter().find(|p| p.block == "lv_fountain") {
            let [x, y, z] = pool.pos;
            let origin = v3(x, y, z);
            if origin.xz_dist_sq(eye) < 115.0 * 115.0 {
                for i in 0..8 {
                    let along = 27.0 - i as f32 * 54.0 / 7.0;
                    let h = 10. + 9. * (1. - along.abs() / 27.) + 2.8 * (i % 2) as f32;
                    let phase = (t * 0.72 + i as f32 * 0.11).fract();
                    for side in [-1., 1.] {
                        let jet = |u: f32| origin + v3(side * (22. - 8. * u), 13. + 4. * h * u * (1. - u), along);
                        let at = jet(phase);
                        if !visible(at, 120.) {
                            continue;
                        }
                        fx_ribbon(
                            at,
                            jet((phase + 0.055).min(1.)),
                            view.right * 0.7,
                            FxTile::Glow,
                            fx_alpha(rgb(0xE6FAFF), 0.87),
                        );
                        fx_billboard(
                            jet(1.),
                            view.right * 2.5,
                            view.up * 1.5,
                            FxTile::Smoke,
                            fx_alpha(rgb(0xAEF6FF), 0.45),
                        );
                        spent += 2;
                    }
                }
            }
        }
    }
    if track.id == "monaco_gp" && sim.motion_fx {
        if let Some(tunnel) = track.landmarks.iter().find(|p| p.block == "monaco_tunnel") {
            let [x, y, z] = tunnel.pos;
            let exit = v3(x, y + 4., z - 48.5 * tunnel.scale);
            if visible(exit, 85.) && (eye.x - x).abs() < 14. && eye.z > exit.z {
                let light = 0.29 * (1. - (eye.z - exit.z) / 90.).max(0.);
                fx_billboard(
                    exit,
                    view.right * 20.,
                    view.up * 13.,
                    FxTile::Glow,
                    fx_alpha(rgb(0xFFF6CB), light),
                );
                spent += 1;
            }
        }
    }
    for (i, &[x, y, z]) in track.searchlights.iter().enumerate() {
        let foot = v3(x, y, z);
        if !visible(foot, 375.) {
            continue;
        }
        for sign in [-1., 1.] {
            let phase = t * 0.45 + i as f32 * 3.2;
            let top = foot + v3((sign * 0.6 + phase.sin()) * 55., 110., phase.cos() * 59.);
            let side = (top - foot).cross(forward).norm();
            shaft(foot, top, side, 14., if sign > 0. { 0xBBDAFF } else { 0xFFE8CC }, 0.39);
            spent += 1;
        }
        fx_billboard(
            foot,
            view.right * 5.,
            view.up * 5.,
            FxTile::Glow,
            fx_alpha(rgb(0xDDF5FF), 0.91),
        );
        spent += 1;
    }
    // Attach each vent to a fixed road coordinate, so the cloud drifts in
    // world space rather than following the camera down the street.
    for &[a, b] in &track.steam_zones {
        for i in 0..6 {
            if spent + 4 > MAX_QUADS {
                break;
            }
            let fraction = a + (b - a) * (i as f32 + 0.4) / 6.;
            let seg = sim.track.sample(fraction * sim.track.total_len);
            let sign = if (i % 2 == 0) ^ track.mirrored { -1. } else { 1. };
            let origin = seg.pos + seg.right * (sign * (seg.half_width + 0.4));
            if !visible(origin, 72.) {
                continue;
            }
            for j in 0..4 {
                let phase = (t * 0.43 + j as f32 * 0.25 + fraction * 3.4).fract();
                let center = origin + V3::UP * (phase * 5.2) + seg.fwd * (phase * phase * 2.7)
                    - seg.right * (sign * phase * 1.8);
                let radius = 0.94 + phase * 3.6;
                fx_billboard(
                    center,
                    view.right * radius,
                    view.up * radius,
                    FxTile::Smoke,
                    fx_alpha(rgb(0xE6F4FF), (1. - phase) * 0.64),
                );
                spent += 1;
            }
        }
    }
    if track.id == "cloud_bathhouse" {
        if let Some(&[at, _]) = track.jumps.first() {
            let ramp = sim.track.sample(sim.track.total_len * at);
            if visible(ramp.pos, 85.) && spent + 8 <= MAX_QUADS {
                for side in [-1., 1.] {
                    for i in 0..4 {
                        let phase = (t * 0.61 + i as f32 * 0.25).fract();
                        let pos = ramp.pos + ramp.right * (side * 6.4) + V3::UP * (phase * 7.0);
                        fx_ribbon(
                            pos,
                            pos + V3::UP * 2.6 + ramp.fwd * 0.9,
                            ramp.right * 0.25,
                            FxTile::Glow,
                            fx_alpha(rgb(0xFFFAD1), 0.68 * (1. - phase)),
                        );
                        spent += 1;
                    }
                }
            }
        }
        // Two paired crests follow the wheel contacts. A larger yaw opens
        // the fan outwards as the back wheels swing clear of the front axle.
        for (idx, r) in sim.racers.iter().enumerate() {
            if r.eliminated || !sim.track.water_at(r.s) || r.flight.airborne || r.speed < 4. || !visible(r.pos, 44.) {
                continue;
            }
            let speed = (r.speed / 50.).min(1.);
            let drift = (r.slip_angle.abs() * 2.4).min(1.);
            let seg = sim.track.sample(r.s);
            let steps = if idx == 0 { 10 } else { 4 };
            if spent + (steps + 1) * 2 > MAX_QUADS {
                break;
            }
            let trail = seg.fwd * speed;
            for side in [-1., 1.] {
                let axle =
                    r.pos + seg.right * (side * if r.vehicle_def.bicycle() { 0.12 } else { 0.69 }) - seg.fwd * 0.38;
                let end = axle - trail * 3.4 + seg.right * (side * (0.56 + drift));
                fx_ribbon(
                    axle + seg.up * 0.08,
                    end + seg.up * 0.07,
                    seg.right * 0.18,
                    FxTile::Glow,
                    fx_alpha(rgb(0xF4FFFF), speed),
                );
                spent += 1;
                for j in 0..steps {
                    let time = (t * 2.15 + j as f32 / steps as f32 + side * 0.071 + 1.).fract();
                    let noise = (j as f32 * 4.8 + side).cos();
                    let rise = time * (1. - time) * speed * (1.46 + drift * 2.3 + noise * 0.88);
                    let at = axle + seg.up * (0.08 + rise) - trail * (time * 3.65)
                        + seg.right * (side * time * (1.21 + drift + noise * 0.56));
                    let size = if j % 3 == 0 { 0.31 } else { 0.077 };
                    let color = fx_alpha(
                        rgb(if j % 3 == 0 { 0xB6F6FF } else { 0xFFFFFF }),
                        speed * (1. - time) * 0.94,
                    );
                    fx_billboard(
                        at,
                        view.right * size,
                        view.up * size,
                        if j % 3 == 0 { FxTile::Smoke } else { FxTile::Flash },
                        color,
                    );
                    spent += 1;
                }
            }
        }
    }
    if sim.motion_fx && matches!(track.id.as_str(), "london_bridge" | "gotham_rain") {
        // Thin silver streaks, all in the existing depth-tested FX pass.
        for i in 0..24.min(MAX_QUADS - spent) {
            let seed = i as f32;
            let depth = 3. + (seed * 0.573).fract() * 12.;
            let x = ((seed * 0.618).fract() - 0.5) * depth * 1.74;
            let y = (0.5 - (seed * 0.419 + t * (1.2 + depth * 0.016)).fract()) * depth * 1.24;
            let pos = eye + forward * depth + view.right * x + view.up * y;
            fx_ribbon(
                pos,
                pos + view.up * (depth * 0.051) + view.right * (depth * 0.009),
                view.right * (depth * 0.0016),
                FxTile::Glow,
                fx_alpha(rgb(0xBCDAFF), 0.48),
            );
            spent += 1;
        }
    }
    debug_assert!(spent <= MAX_QUADS);
    spent
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;
    use crate::sim::flight::Flight;

    #[test]
    fn both_tower_bridge_leaves_match_the_physics_deck_throughout_the_cycle() {
        let registry = Registry::load().unwrap();
        let def = registry.track("london_bridge");
        for route in [def.clone(), def.mirrored_copy()] {
            let track = TrackGeom::build(&route, registry.kit(&route.kit));
            let lip = route.jumps[0][0] * track.total_len;
            let center = track.sample(lip);
            assert!(center.pos.xz_dist_sq(V3::ZERO) < 0.03);
            assert!((center.pos.y - 10.).abs() < 0.015);
            for frame in 0..120 {
                let clock = frame as f32 * 0.1;
                for end in [-1., 1.] {
                    let leaf = leaf_pose(end, clock);
                    for z in [0., 4., 9., 14.] {
                        let point = leaf.transform_point(v3(0., 0., z));
                        let mut flight = Flight::default();
                        flight.bridge(point.z, clock);
                        assert!((point.y - 10. - flight.deck).abs() < 1.0e-4);
                    }
                }
            }
        }
    }

    #[test]
    fn displays_and_glass_are_confined_to_the_authored_uv_islands_in_both_lods() {
        let registry = Registry::load().unwrap();
        for (course, screen) in [("vegas_strip", "lv_orb"), ("cyber_2077", "cyber_array")] {
            let route = registry.track(course);
            let kit = registry.kit(&route.kit);
            let track = TrackGeom::build(route, kit);
            let mut blocks = super::super::city::blocks(kit, &track.buildings, true);
            let glass = prepare(&track, &mut blocks);
            for suffix in ["", "_far"] {
                let sign = &blocks[&format!("{screen}{suffix}")];
                assert!(sign.colors.iter().any(|c| c[3] == DISPLAY));
                assert!(sign.colors.iter().any(|c| c[3] != DISPLAY));
                for (color, uv) in sign.colors.iter().zip(&sign.texcoords) {
                    let inside = (0.0..0.5).contains(&uv[0]) && (0.625..0.875).contains(&uv[1]);
                    assert_eq!(color[3] == DISPLAY, inside);
                }
                if course == "cyber_2077" {
                    for marker in ["cyber_loop", "cyber_rail", "cyber_portal"] {
                        let model = &blocks[&format!("{marker}{suffix}")];
                        assert!(model.indices.iter().all(|&i| model.colors[i as usize][3] != PANEL));
                    }
                }
            }
            if course == "cyber_2077" {
                assert!(!glass.indices.is_empty());
                assert!(glass.indices.iter().all(|&i| glass.colors[i as usize][3] == PANEL));
                assert!(glass.positions.len() + track.segs.len() * 4 < u16::MAX as usize);
            } else {
                assert!(glass.is_empty());
            }
        }
    }
}
