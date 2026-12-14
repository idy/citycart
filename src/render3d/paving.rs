//! Banked street edges. The atlas follows the cross section from the painted
//! track shoulder across the drain, up the kerb and out to the shopfronts.

use super::{push_quad_uv, CpuMesh, GpuMesh, OwnedTexture};
use crate::glb::load_texture_repeat;
use crate::m3::V3;
use crate::track::{TrackGeom, TrackSeg};
use std::ops::Range;
use std::path::Path;

// The last 40/512 of each asphalt edge is supplied by the raised strip.
pub(super) const INSET: f32 = 40.0 / 512.0;
const BANDS: usize = 6;
const TRIANGLES_PER_SEGMENT: usize = 2 * 2 * BANDS;

pub(super) fn tile_step(track: &TrackGeom) -> f32 {
    (track.total_len / 18.0).round().max(1.0) / track.segs.len() as f32
}

// Keep mediump UVs near zero even late in the lap. Wrap only the start of
// the segment, so the GPU interpolates across a tile boundary continuously.
pub(super) fn tile_v(index: usize, step: f32, phase: f32) -> [f32; 2] {
    let v = (index as f32 * step + phase).fract();
    [v, v + step]
}

pub(super) struct Paving {
    pub mesh: GpuMesh,
    pub texture: OwnedTexture,
    half_span: usize,
}

impl Paving {
    pub fn bake(track: &TrackGeom, city_gp: bool, path: &Path, handheld: bool) -> Option<Self> {
        let texture = load_texture_repeat(path)?;
        let mut mesh = CpuMesh::default();
        let n = track.segs.len();
        let step = tile_step(track);
        let (pit_start, pit_end, pit_lane) = track.pit_range;
        let pit_entry = pit_start - 28.0;
        let pit_exit = (pit_end + 18.0).min(track.total_len);
        for (i, &a) in track.segs.iter().enumerate() {
            let b = track.segs[(i + 1) % n];
            let pit = city_gp && a.s >= pit_entry && a.s < pit_exit;
            let wet = track.water_at(a.s);
            for side in [-1.0, 1.0] {
                let apron = (pit && side * pit_lane > 0.0).then_some(3.6 + pit_lane.abs());
                // Stagger the drainage grates on opposite sides. The UV at the
                // last segment is a whole number of tiles past the first one.
                let phase = if side < 0.0 { 0.0 } else { 0.25 };
                let [v0, v1] = tile_v(i, step, phase);
                // At both ends of the service lane, lower the last sidewalk
                // slab into a flush ramp. The rumble strip stays continuous.
                let edge = |seg: TrackSeg| {
                    if wet {
                        // Keep the same per-segment index count. The last bands
                        // carry the shallow sea out past both sets of rails.
                        let inside = (seg.half_width + 0.55) * (1.0 - 2.0 * INSET);
                        return [inside, inside + 0.75, inside + 1.48, 11., 15., 21., 29.]
                            .map(|x| seg.pos + seg.right * (side*x));
                    }
                    let ramp = if side * pit_lane > 0.0 && city_gp {
                        let distance = (seg.s - pit_entry).abs().min((seg.s - pit_exit).abs());
                        let distance = distance.min((seg.s + track.total_len - pit_exit).abs());
                        ((distance - track.seg_step) / 6.0).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    profile(seg, side, apron, ramp)
                };
                let start = edge(a);
                let end = edge(b);
                for band in 0..BANDS {
                    let (lo, hi) = if side < 0.0 { (band + 1, band) } else { (band, band + 1) };
                    let normal = (start[hi] - start[lo] + (end[hi] - end[lo])).cross(a.fwd).norm();
                    let [u0, u1] = if apron.is_some() { PIT_U[band] } else { WALK_U[band] };
                    let (near, far) = if side < 0.0 { (u1, u0) } else { (u0, u1) };
                    let (near, far) = (near / 512.0, far / 512.0);
                    push_quad_uv(
                        &mut mesh,
                        start[lo],
                        start[hi],
                        end[hi],
                        end[lo],
                        normal,
                        [[near, v0], [far, v0], [far, v1], [near, v1]],
                        if wet { [255, 255, 255, super::district::SHORE] } else { [255; 4] },
                    );
                }
            }
        }

        // One contiguous index range is enough around the kart. Repeat only
        // the necessary indices at the lap seam and share the static vertices.
        let half_span = if handheld {
            (88.0 / track.seg_step).ceil() as usize
        } else {
            0
        };
        let half_span = half_span.min(n / 2);
        if half_span > 0 {
            mesh.indices
                .extend_from_within(..2 * half_span * TRIANGLES_PER_SEGMENT * 3);
        }
        Some(Self {
            mesh: mesh.upload()?,
            texture,
            half_span,
        })
    }

    pub fn visible(&self, track: &TrackGeom, s: f32) -> Range<usize> {
        if self.half_span == 0 {
            return 0..self.mesh.tris;
        }
        let n = track.segs.len();
        let segment = (s / track.seg_step).floor() as usize;
        let first = (segment + n - self.half_span) % n;
        first * TRIANGLES_PER_SEGMENT..(first + 2 * self.half_span) * TRIANGLES_PER_SEGMENT
    }
}

// Pixel boundaries of the longitudinal bands in build_metro_kit.make_paving.
const WALK_U: [[f32; 2]; BANDS] = [
    [1.0, 63.5],
    [64.5, 97.5],
    [98.5, 118.5],
    [119.5, 130.0],
    [130.0, 163.5],
    [164.5, 382.5],
];
const PIT_U: [[f32; 2]; BANDS] = [
    [1.0, 63.5],
    [64.5, 97.5],
    [385.5, 510.0],
    [98.5, 118.5],
    [119.5, 130.0],
    [130.0, 163.5],
];

fn profile(seg: TrackSeg, side: f32, apron: Option<f32>, ramp: f32) -> [V3; BANDS + 1] {
    let edge = seg.half_width + 0.55;
    let at = |x, height| seg.pos + seg.right * (side * x) + seg.up * height;
    let inside = at(edge * (1.0 - 2.0 * INSET), 0.0);
    if let Some(outer) = apron {
        // Run the service lane at grade and move the upstand to its outer wall.
        [
            inside,
            at(edge - 0.34, 0.0),
            at(edge, 0.0),
            at(outer, 0.0),
            at(outer, 0.41 * ramp),
            at(outer + 0.07, 0.48 * ramp),
            at(outer + 0.38, 0.48 * ramp),
        ]
    } else {
        [
            inside,
            at(edge - 0.34, 0.05 * ramp),
            at(edge, 0.0),
            at(edge, 0.20 * ramp),
            at(edge + 0.07, 0.27 * ramp),
            at(edge + 0.44, 0.26 * ramp),
            at(edge + 4.60, 0.22 * ramp),
        ]
    }
}

// The asphalt atlas reserves the right margin for paint and metalwork.
pub(super) fn timing_line(road: &mut CpuMesh, track: &TrackGeom) {
    let half = (track.segs[0].half_width + 0.55) * (1.0 - 2.0 * INSET);
    let cell = 2.0 * half / 16.0;
    for row in 0..2 {
        let a = track.sample(row as f32 * cell);
        let b = track.sample((row + 1) as f32 * cell);
        for column in 0..16 {
            let x = column as f32 * cell - half;
            let tint = if (row + column) % 2 == 0 {
                [230, 225, 211, 255]
            } else {
                [40, 46, 52, 255]
            };
            let v = 0.02 + ((column * 5 + row) % 7) as f32 * 0.067;
            let uv = [[0.938, v], [0.993, v], [0.993, v + 0.06], [0.938, v + 0.06]];
            let point = |seg: TrackSeg, offset: f32| seg.pos + seg.right * offset + seg.up * 0.035;
            push_quad_uv(
                road,
                point(a, x),
                point(a, x + cell),
                point(b, x + cell),
                point(b, x),
                a.up,
                uv,
                tint,
            );
        }
    }
}

pub(super) fn boost_pads(road: &mut CpuMesh, track: &TrackGeom) {
    for pad in &track.boost_pads {
        // Bend the insert over the bank, using three short panels so it
        // cannot disappear into the asphalt at the crown of a bend.
        for part in 0..3 {
            let at = |i: usize| {
                let seg = track.sample(pad.s - 3.15 + 2.1 * i as f32);
                let center = seg.pos + seg.right * pad.lateral + seg.up * 0.075;
                let v = (598.0 + i as f32 * 46.0) / 1024.0;
                (center - seg.right * 1.68, center + seg.right * 1.68, v)
            };
            let (a, b, v0) = at(part);
            let (d, c, v1) = at(part + 1);
            let (u0, u1) = (948.0 / 1024.0, 1020.0 / 1024.0);
            push_quad_uv(
                road,
                a,
                b,
                c,
                d,
                track.sample(pad.s).up,
                [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
                [255; 4],
            );
        }
    }
}

/// Flush stance at entry, rising to a 48cm lip over 5m. The ramp's edge
/// follows the same road section and maximum width as flight simulation.
pub(super) fn ramp(road:&mut CpuMesh,track:&TrackGeom,s:f32) {
    let a=track.sample(s-5.);
    let b=track.sample(s);
    let span=|seg:TrackSeg,lift:f32,t:f32|seg.pos+seg.up*lift+seg.right*(seg.half_width*t);
    for i in 0..5 {
        let x0=-1.+i as f32*0.4;
        let x1=x0+0.4;
        let p=span(a,0.05,x0);
        let q=span(a,0.05,x1);
        let r=span(b,0.48,x1);
        let t=span(b,0.48,x0);
        push_quad_uv(road,p,q,r,t,(q-p).cross(t-p).norm(),
            [[0.926,0.584],[0.996,0.584],[0.996,0.719],[0.926,0.719]],[255,245,162,255]);
        push_quad_uv(road,t,r,r-b.up*0.49,t-b.up*0.49,b.fwd,
            [[0.93,0.78],[0.989,0.78],[0.989,0.90],[0.93,0.90]],[210,226,255,255]);
    }
}

/// Finger plates across a bridge entrance. A two-triangle strip per module
/// follows the same bank and tangent as the asphalt underneath, so the teeth
/// and fasteners survive a close pass without one draw per plate.
pub(super) fn expansion_joint(road:&mut CpuMesh, track:&TrackGeom,s:f32) {
    let a=track.sample(s-0.22);
    let b=track.sample(s+0.22);
    let tiles=12;
    let at=|seg:TrackSeg, i:i32|{
        let width=(seg.half_width+0.55)*(1.0-2.0*INSET);
        let lane=i as f32/tiles as f32*2.0-1.0;
        seg.pos+seg.right*(lane*width)+seg.up*0.038
    };
    for i in 0..tiles {
        let (u0,u1)=(950.0/1024.0,1014.0/1024.0);
        let (v0,v1)=(801.0/1024.0,927.0/1024.0);
        push_quad_uv(road,at(a,i),at(a,i+1),at(b,i+1),at(b,i),a.up,
            [[u0,v0],[u0,v1],[u1,v1],[u1,v0]],[255;4]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::Registry;

    #[test]
    fn road_and_kerb_tiles_stay_continuous_through_the_finish_line() {
        let reg = Registry::load().unwrap();
        let def = reg.track("shanghai_bund");
        let track = TrackGeom::build(def, reg.kit(&def.kit));
        let step = tile_step(&track);
        let n = track.segs.len();
        for phase in [0.0, 0.25] {
            for i in 0..n {
                let [start, end] = tile_v(i, step, phase);
                let next = tile_v((i + 1) % n, step, phase)[0];
                assert!((0.0..1.0).contains(&start) && end > start);
                let join = end - next;
                assert!((join - join.round()).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn pit_apron_stays_flush_and_the_raised_kerb_sits_outside_the_lane() {
        let reg = Registry::load().unwrap();
        let def = reg.track("shanghai_bund");
        let track = TrackGeom::build(def, reg.kit(&def.kit));
        let (entry, exit, lane) = track.pit_range;
        for &seg in track.segs.iter().filter(|s| (entry..=exit).contains(&s.s)) {
            let pit = profile(seg, -1.0, Some(3.6 - lane), 1.0);
            let walk = profile(seg, -1.0, None, 1.0);
            for point in &pit[..4] {
                assert!((*point - seg.pos).dot(seg.up).abs() < 0.0001);
            }
            assert!((pit[3] - seg.pos).dot(seg.right) < lane);
            assert!((walk[3] - walk[2]).dot(seg.up) > 0.19);
            assert!((pit[0] - walk[0]).len() < 0.0001);
        }
    }
}
