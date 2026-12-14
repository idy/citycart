//! 3D Catmull-Rom closed spline track geometry, spatial projection, Pit Lane,
//! DRS zones, Checkpoints, Boost Pads, Apex Coins, and deterministic roadside
//! building placement from the Building Kit registry.

use crate::m3::{v3, V3};
use crate::registry::{BuildingKitDef, TrackDef};

#[derive(Clone, Copy, Debug)]
pub struct TrackSeg {
    pub pos: V3,
    pub fwd: V3,
    pub right: V3,
    pub up: V3,
    pub half_width: f32,
    pub bank_rad: f32,
    pub s: f32,
    pub t: f32,
}

#[derive(Clone, Debug)]
pub struct TrackCoin {
    pub pos: V3,
    pub s: f32,
    pub value: u32,
    pub big: bool,
}

#[derive(Clone, Debug)]
pub struct TrackGate {
    pub index: usize,
    pub s: f32,
    pub pos: V3,
    pub fwd: V3,
    pub right: V3,
    pub width: f32,
}

#[derive(Clone, Debug)]
pub struct BoostPad {
    pub pos: V3,
    pub fwd: V3,
    pub s: f32,
    pub lateral: f32,
}

#[derive(Clone, Debug)]
pub struct BuildingPlacement {
    pub block_id: String,
    pub pos: V3,
    pub yaw: f32,
    pub scale: f32,
    pub chunk_idx: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct PracticeArena {
    pub half_width: f32,
    pub half_length: f32,
}

impl PracticeArena {
    pub fn spawn(self) -> V3 {
        v3(0.0, 0.0, -self.half_length * 0.55)
    }
}

#[derive(Clone, Debug)]
pub struct TrackGeom {
    pub id: String,
    pub arena: Option<PracticeArena>,
    pub segs: Vec<TrackSeg>,
    pub total_len: f32,
    pub seg_step: f32,
    pub drs_ranges: Vec<(f32, f32)>,
    pub pit_range: (f32, f32, f32), // (s0, s1, lateral_offset)
    pub gates: Vec<TrackGate>,
    pub boost_pads: Vec<BoostPad>,
    pub coins: Vec<TrackCoin>,
    pub buildings: Vec<BuildingPlacement>,
}

fn catmull(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846CA68B);
    x ^ (x >> 16)
}

fn pinned_landmarks(def: &TrackDef) -> impl Iterator<Item = BuildingPlacement> + '_ {
    def.landmarks.iter().map(|landmark| BuildingPlacement {
        block_id: landmark.block.clone(),
        pos: v3(landmark.pos[0], landmark.pos[1], landmark.pos[2]),
        yaw: landmark.yaw_deg.to_radians(),
        scale: landmark.scale,
        chunk_idx: 999,
    })
}

impl TrackGeom {
    pub fn build(def: &TrackDef, kit: &BuildingKitDef) -> Self {
        if def.is_lab {
            let [width, length] = def.arena_size.unwrap_or([220.0, 200.0]);
            return Self {
                id: def.id.clone(),
                arena: Some(PracticeArena {
                    half_width: width * 0.5,
                    half_length: length * 0.5,
                }),
                segs: Vec::new(),
                total_len: 0.0,
                seg_step: 0.0,
                drs_ranges: Vec::new(),
                pit_range: (0.0, 0.0, 0.0),
                gates: Vec::new(),
                boost_pads: Vec::new(),
                coins: Vec::new(),
                buildings: pinned_landmarks(def).collect(),
            };
        }
        let n = def.points.len();
        let sub = 24usize;
        let mut raw_pts = Vec::with_capacity(n * sub);
        for i in 0..n {
            let p0 = def.points[(i + n - 1) % n];
            let p1 = def.points[i];
            let p2 = def.points[(i + 1) % n];
            let p3 = def.points[(i + 2) % n];
            for j in 0..sub {
                let u = j as f32 / sub as f32;
                raw_pts.push([
                    catmull(p0[0], p1[0], p2[0], p3[0], u),
                    catmull(p0[1], p1[1], p2[1], p3[1], u),
                    catmull(p0[2], p1[2], p2[2], p3[2], u),
                    catmull(p0[3], p1[3], p2[3], p3[3], u).clamp(0.75, 1.45),
                    catmull(p0[4], p1[4], p2[4], p3[4], u),
                ]);
            }
        }
        // Compute arc lengths and resample to uniform ~2.5m segments
        let mut arc = vec![0.0f32; raw_pts.len() + 1];
        for i in 0..raw_pts.len() {
            let a = raw_pts[i];
            let b = raw_pts[(i + 1) % raw_pts.len()];
            let d = v3(b[0] - a[0], b[1] - a[1], b[2] - a[2]).len();
            arc[i + 1] = arc[i] + d;
        }
        let total_len = arc[raw_pts.len()].max(10.0);
        let is_handheld = cfg!(feature = "gizlet-os")
            || std::env::var("CITYCART_HANDHELD_SIM").is_ok_and(|v| v == "1");
        let seg_div = if is_handheld { 4.2 } else { 2.5 };
        let seg_count = ((total_len / seg_div).round() as usize).clamp(80, 1200);
        let seg_step = total_len / seg_count as f32;

        let mut positions = Vec::with_capacity(seg_count);
        let mut widths = Vec::with_capacity(seg_count);
        let mut banks = Vec::with_capacity(seg_count);
        let mut cursor = 0usize;
        for k in 0..seg_count {
            let target_s = k as f32 * seg_step;
            while cursor + 1 < raw_pts.len() && arc[cursor + 1] < target_s {
                cursor += 1;
            }
            let span = (arc[cursor + 1] - arc[cursor]).max(1e-4);
            let f = ((target_s - arc[cursor]) / span).clamp(0.0, 1.0);
            let a = raw_pts[cursor];
            let b = raw_pts[(cursor + 1) % raw_pts.len()];
            positions.push(v3(
                a[0] + (b[0] - a[0]) * f,
                a[1] + (b[1] - a[1]) * f,
                a[2] + (b[2] - a[2]) * f,
            ));
            widths.push((a[3] + (b[3] - a[3]) * f) * def.road_width * 0.5);
            banks.push((a[4] + (b[4] - a[4]) * f).to_radians());
        }

        let mut segs = Vec::with_capacity(seg_count);
        for i in 0..seg_count {
            let prev = positions[(i + seg_count - 1) % seg_count];
            let next = positions[(i + 1) % seg_count];
            let fwd = (next - prev).norm();
            let flat_right = fwd.cross(V3::UP).norm();
            let bank = banks[i];
            let (sb, cb) = bank.sin_cos();
            let base_up = flat_right.cross(fwd).norm();
            let right = (flat_right * cb + base_up * sb).norm();
            let up = right.cross(fwd).norm();
            segs.push(TrackSeg {
                pos: positions[i],
                fwd,
                right,
                up,
                half_width: widths[i],
                bank_rad: bank,
                s: i as f32 * seg_step,
                t: i as f32 / seg_count as f32,
            });
        }

        let drs_ranges: Vec<(f32, f32)> = def.drs_zones.iter().map(|z| (z[0] * total_len, z[1] * total_len)).collect();
        let pit_range = (def.pit_lane[0] * total_len, def.pit_lane[1] * total_len, def.pit_lane[2]);

        // Checkpoint arches
        let mut gates = Vec::new();
        for (idx, &ct) in def.checkpoints.iter().enumerate() {
            let s = ct.rem_euclid(1.0) * total_len;
            let seg = Self::sample_at(&segs, total_len, s);
            gates.push(TrackGate { index: idx, s, pos: seg.pos, fwd: seg.fwd, right: seg.right, width: seg.half_width * 2.0 });
        }

        // Boost pads
        let mut boost_pads = Vec::new();
        for pad in &def.boost_pads {
            let s = pad[0].rem_euclid(1.0) * total_len;
            let seg = Self::sample_at(&segs, total_len, s);
            boost_pads.push(BoostPad { pos: seg.pos + seg.right * pad[1], fwd: seg.fwd, s, lateral: pad[1] });
        }

        // Apex gold coins (22 coins per lap curving into high-curvature corners + bonus coins on boost pads)
        let mut coins = Vec::new();
        let coin_count = 22usize;
        for i in 0..coin_count {
            let t = (i as f32 + 0.5) / coin_count as f32;
            let s = t * total_len;
            let seg = Self::sample_at(&segs, total_len, s);
            let seg_next = Self::sample_at(&segs, total_len, (s + 14.0) % total_len);
            let turn = seg.right.dot(seg_next.fwd); // positive = turning right
            let lat = (turn * 14.0).clamp(-seg.half_width * 0.62, seg.half_width * 0.62);
            let big = i % 7 == 3;
            coins.push(TrackCoin {
                pos: seg.pos + seg.right * lat + v3(0.0, 0.55, 0.0),
                s,
                value: if big { 30 } else { 10 },
                big,
            });
        }

        // Deterministic roadside buildings + landmarks (batched into 40m chunks by render3d)
        let mut buildings = Vec::new();
        let roadside_blocks: Vec<&str> = kit.blocks.iter().filter(|b| b.role == "roadside").map(|b| b.id.as_str()).collect();
        let skyline_blocks: Vec<&str> = kit.blocks.iter().filter(|b| b.role == "skyline").map(|b| b.id.as_str()).collect();
        let step_m = if def.building_density > 0.5 { 18.0 } else { 42.0 };
        let mut cur_s = 12.0;
        let mut seed = 101u32;
        let mut previous_store = [None; 2];
        while cur_s < total_len - 10.0 {
            let seg = Self::sample_at(&segs, total_len, cur_s);
            let chunk_idx = (cur_s / 40.0) as usize;
            let yaw = seg.fwd.x.atan2(seg.fwd.z);
            for side in [-1.0f32, 1.0f32] {
                seed = seed.wrapping_add(1);
                let h = hash_u32(seed);
                // The bridge deck has its own railings and supports.
                if def.bridges.iter().any(|span| (span.start..=span.end).contains(&seg.t)) {
                    continue;
                }
                let pit_side = side < 0.0 && cur_s >= pit_range.0 - 14.0 && cur_s <= pit_range.1 + 14.0;
                // Check clearance against every other track segment so buildings never intersect road!
                let offset = seg.half_width + if pit_side { 14.8 } else { 9.5 };
                let cand = seg.pos + seg.right * (side * offset);
                let mut clear = true;
                for other in segs.iter().step_by(3) {
                    if cand.xz_dist_sq(other.pos) < (other.half_width + 5.8).powi(2) {
                        clear = false;
                        break;
                    }
                }
                if !clear {
                    continue;
                }
                // Building front (+Z in glTF) faces inward toward the road!
                let face_yaw = if side > 0.0 {
                    yaw + std::f32::consts::FRAC_PI_2
                } else {
                    yaw - std::f32::consts::FRAC_PI_2
                };
                // Streetlamp & lush tree on sidewalk every step (every 2nd step on opposite side for clean rhythm)
                let furniture = seg.pos + seg.right * (side * (seg.half_width + 3.4)) + seg.up * 0.18;
                if !pit_side {
                    let tree = (cur_s as u32 / 18 + u32::from(side > 0.0)) % 2 == 0;
                    let (model, pos) = if tree {
                        ("streetlamp_tree", furniture)
                    } else {
                        ("barrier_neon", furniture - seg.right * (side * 0.8))
                    };
                    buildings.push(BuildingPlacement {
                        block_id: model.into(),
                        pos,
                        yaw: face_yaw,
                        scale: 1.0,
                        chunk_idx,
                    });
                }
                // Leave the water side of the embankment open to the skyline.
                let waterfront = !def.riverbanks.is_empty() && seg.pos.y > 2.4 && side > 0.0;
                if !waterfront && !roadside_blocks.is_empty() && (h % 100) < (def.building_density * 100.0) as u32 {
                    let bid = if (h % 5 == 0) && !skyline_blocks.is_empty() {
                        skyline_blocks[(h as usize) % skyline_blocks.len()]
                    } else {
                        let previous = &mut previous_store[usize::from(side > 0.0)];
                        let mut pick = h as usize % roadside_blocks.len();
                        if *previous == Some(pick) {
                            pick = (pick + 1) % roadside_blocks.len();
                        }
                        *previous = Some(pick);
                        roadside_blocks[pick]
                    };
                    let sc = 0.92 + ((h >> 8) % 28) as f32 * 0.01;
                    buildings.push(BuildingPlacement {
                        block_id: bid.into(),
                        pos: v3(cand.x, 0.0, cand.z),
                        yaw: face_yaw,
                        scale: sc,
                        chunk_idx,
                    });
                }
            }
            cur_s += step_m;
        }
        // Pinned iconic hero landmarks (Oriental Pearl, Lujiazui towers, Bund clock buildings)
        buildings.extend(pinned_landmarks(def));

        TrackGeom {
            id: def.id.clone(),
            arena: None,
            segs,
            total_len,
            seg_step,
            drs_ranges,
            pit_range,
            gates,
            boost_pads,
            coins,
            buildings,
        }
    }

    pub fn sample_at(segs: &[TrackSeg], total_len: f32, s: f32) -> TrackSeg {
        let s = s.rem_euclid(total_len);
        let n = segs.len();
        let f = (s / total_len) * n as f32;
        let i0 = (f.floor() as usize) % n;
        let i1 = (i0 + 1) % n;
        let t = f - f.floor();
        let a = segs[i0];
        let b = segs[i1];
        TrackSeg {
            pos: a.pos.lerp(b.pos, t),
            fwd: a.fwd.lerp(b.fwd, t).norm(),
            right: a.right.lerp(b.right, t).norm(),
            up: a.up.lerp(b.up, t).norm(),
            half_width: a.half_width + (b.half_width - a.half_width) * t,
            bank_rad: a.bank_rad + (b.bank_rad - a.bank_rad) * t,
            s,
            t: s / total_len,
        }
    }

    pub fn sample(&self, s: f32) -> TrackSeg {
        Self::sample_at(&self.segs, self.total_len, s)
    }

    /// Projects world `pos` onto nearest segment around `hint_idx` (prevents multi-level jump).
    pub fn project(&self, pos: V3, hint_idx: Option<usize>) -> (usize, TrackSeg, f32) {
        let n = self.segs.len();
        let mut best_i = 0usize;
        let mut best_d2 = f32::MAX;
        if let Some(h) = hint_idx {
            for off in -22i32..=22i32 {
                let i = (h as i32 + off).rem_euclid(n as i32) as usize;
                let d = pos - self.segs[i].pos;
                // Weight vertical distance to stay locked on viaduct layer
                let d2 = d.x * d.x + d.z * d.z + d.y * d.y * 4.0;
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_i = i;
                }
            }
        }
        if hint_idx.is_none() || best_d2 > 900.0 {
            for (i, seg) in self.segs.iter().enumerate() {
                let d = pos - seg.pos;
                let d2 = d.x * d.x + d.z * d.z + d.y * d.y * 4.0;
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_i = i;
                }
            }
        }
        let seg = self.segs[best_i];
        let delta = pos - seg.pos;
        let along = delta.dot(seg.fwd);
        let s = (seg.s + along).rem_euclid(self.total_len);
        let exact = self.sample(s);
        let lateral = (pos - exact.pos).dot(exact.right);
        (best_i, exact, lateral)
    }

    pub fn in_drs_zone(&self, s: f32) -> bool {
        let s = s.rem_euclid(self.total_len);
        self.drs_ranges.iter().any(|&(a, b)| s >= a && s <= b)
    }

    pub fn in_pit_lane(&self, s: f32, lateral: f32) -> bool {
        let s = s.rem_euclid(self.total_len);
        let (a, b, lat_center) = self.pit_range;
        s >= a && s <= b && (lateral - lat_center).abs() < 4.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;

    #[test]
    fn builds_racing_circuits_with_valid_splines() {
        let reg = Registry::load().unwrap();
        for t in reg.tracks.iter().filter(|track| !track.is_lab) {
            let geom = TrackGeom::build(t, reg.kit(&t.kit));
            assert!(geom.total_len > 400.0, "track {} too short", t.id);
            assert!(geom.segs.len() > 150);
            assert_eq!(geom.gates.len(), t.checkpoints.len());
            assert_eq!(geom.coins.len(), 22);
            let (idx, seg, lat) = geom.project(geom.segs[10].pos + geom.segs[10].right * 3.0, Some(9));
            assert!((idx as i32 - 10).abs() <= 1);
            assert!((lat - 3.0).abs() < 0.4, "lat={lat} seg={:?}", seg.pos);
        }
    }

    #[test]
    fn practice_arena_has_no_circuit_geometry_or_pickups() {
        let reg = Registry::load().unwrap();
        let def = reg.track("drift_lab");
        let geom = TrackGeom::build(def, reg.kit(&def.kit));
        let arena = geom.arena.unwrap();
        assert!(arena.half_width >= 100.0 && arena.half_length >= 90.0);
        assert!(geom.segs.is_empty() && geom.coins.is_empty());
        assert!(geom.gates.is_empty() && geom.boost_pads.is_empty());
    }

    #[test]
    fn practice_landmarks_stay_outside_the_driving_area() {
        let reg = Registry::load().unwrap();
        let def = reg.track("drift_lab");
        let kit = reg.kit(&def.kit);
        let geom = TrackGeom::build(def, kit);
        let arena = geom.arena.unwrap();

        assert!(!geom.buildings.is_empty());
        for landmark in &geom.buildings {
            let block = kit.blocks.iter().find(|block| block.id == landmark.block_id).unwrap();
            let [width, length] = block.footprint;
            let radius = width.hypot(length) * landmark.scale * 0.5;
            assert!(
                landmark.pos.x.abs() - radius > arena.half_width
                    || landmark.pos.z.abs() - radius > arena.half_length,
                "{} crosses the practice yard boundary",
                landmark.block_id,
            );
        }
    }
}
