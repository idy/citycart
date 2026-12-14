//! Driver poses share the seat origin. Bicycle feet follow a pair of opposed
//! cranks, with the knees solved in the longitudinal plane of each leg.

use super::{cosmetics::EquippedRider, push_box, CpuMesh, GpuMesh};
use crate::glb::{load_static_cpu_glb, load_texture_file, OwnedTexture};
use crate::m3::{v3, M4, V3};
use crate::registry::DRIVER_MODELS;
use std::f32::consts::TAU;
use std::ops::Range;
use std::path::{Path, PathBuf};

const POSES: usize = 48;
const PREVIEW_SLOTS: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Preview {
    Studio,
    Kart,
    Bicycle,
}

struct ClosePose {
    driver: usize,
    view: Preview,
    mesh: Option<EquippedRider>,
}

pub(super) struct Riders {
    pub atlas: OwnedTexture,
    pub backdrop: GpuMesh,
    seated: Vec<EquippedRider>,
    cycling: Vec<EquippedRider>,
    dir: PathBuf,
    previews: Vec<ClosePose>,
    pub pedals: GpuMesh,
}

fn load_poses(dir: &Path, suffix: &str) -> Result<Vec<CpuMesh>, String> {
    DRIVER_MODELS
        .iter()
        .map(|name| load_static_cpu_glb(&dir.join(format!("{name}{suffix}.glb"))))
        .collect()
}

pub(super) fn rivals(dir: &Path, bicycle: bool) -> Result<Vec<CpuMesh>, String> {
    let mut crew = load_poses(dir, if bicycle { "_bike_ai" } else { "_ai" })?;
    if bicycle {
        // The distant silhouette still needs legs, even in the two-draw path.
        let mut legs = CpuMesh::default();
        pedaling_pose(&mut legs, 0.65, true);
        for rider in &mut crew {
            rider.append_transformed(&legs, M4::IDENTITY, None);
        }
    }
    Ok(crew)
}

impl Riders {
    pub fn load(dir: &Path) -> Result<Self, String> {
        // Portrait layers occupy the lower part of this single atlas. Race
        // models still refer to the original 1672 x 941 painting at the top.
        let atlas = load_texture_file(&dir.join("portraits.png")).ok_or("missing portrait atlas")?;
        let race_height = 941.0 / atlas.tex.height as f32;
        let upload = |suffix| -> Result<Vec<EquippedRider>, String> {
            load_poses(dir, suffix)?
                .into_iter()
                .enumerate()
                .map(|(idx, mut mesh)| {
                    for uv in &mut mesh.texcoords {
                        if uv[0] >= 0.0 {
                            uv[1] *= race_height;
                        }
                    }
                    EquippedRider::load(mesh, suffix.starts_with("_bike"), idx)
                })
                .collect()
        };
        // One static indexed mesh, one contiguous range per phase. No writes
        // to an in-flight buffer on Mali and one extra draw for moving legs.
        let mut poses = CpuMesh::default();
        for i in 0..POSES {
            pedaling_pose(&mut poses, TAU * i as f32 / POSES as f32, false);
        }
        let mut backdrop = CpuMesh::default();
        for (low, high, from, to) in [
            (-4.0, 0.82, [129, 157, 199, 255], [186, 211, 237, 255]),
            (0.82, 1.35, [186, 211, 237, 255], [227, 238, 249, 255]),
            (1.35, 5.0, [227, 238, 249, 255], [143, 190, 234, 255]),
        ] {
            super::push_quad(
                &mut backdrop,
                v3(-5.0, low, -1.0),
                v3(5.0, low, -1.0),
                v3(5.0, high, -1.0),
                v3(-5.0, high, -1.0),
                v3(0., 0., 1.),
                from,
            );
            let len = backdrop.colors.len();
            backdrop.colors[len - 2..].fill(to);
        }
        Ok(Self {
            atlas,
            backdrop: backdrop.upload().ok_or("could not load portrait backdrop")?,
            seated: upload("")?,
            cycling: upload("_bike")?,
            dir: dir.to_owned(),
            previews: Vec::with_capacity(PREVIEW_SLOTS),
            pedals: poses.upload().ok_or("invalid crank mesh")?,
        })
    }

    /// Load only on a driver or camera change, before binding the frame's
    /// VAOs. The second slot keeps X toggles between face and vehicle free.
    pub fn prepare_preview(&mut self, id: usize, view: Preview) {
        let driver = id % DRIVER_MODELS.len();
        if let Some(i) = self.previews.iter().position(|p| (p.driver, p.view) == (driver, view)) {
            self.previews.swap(0, i);
            return;
        }
        let suffix = match view {
            Preview::Studio => "_studio",
            Preview::Kart => "_close",
            Preview::Bicycle => "_bike_close",
        };
        let file = self.dir.join(format!("{}{suffix}.glb", DRIVER_MODELS[driver]));
        // Keep a failed key, too. A damaged optional GLB falls back to its
        // own race pose without retrying a file open on every frame.
        let mesh = load_static_cpu_glb(&file)
            .and_then(|cpu| EquippedRider::load(cpu, view == Preview::Bicycle, driver))
            .map_err(|error| eprintln!("citycart: {}: {error}", file.display()))
            .ok();
        if self.previews.len() == PREVIEW_SLOTS {
            self.previews.pop();
        }
        self.previews.insert(0, ClosePose { driver, view, mesh });
    }

    pub fn release_previews(&mut self) {
        self.previews.clear();
    }

    pub fn model(&self, id: usize, bicycle: bool, close: bool) -> &EquippedRider {
        let driver = id % DRIVER_MODELS.len();
        if close {
            if let Some(model) = self.previews.first().filter(|p| p.driver == driver).and_then(|p| p.mesh.as_ref()) {
                return model;
            }
        }
        let poses = if bicycle { &self.cycling } else { &self.seated };
        &poses[driver]
    }

    pub fn pedal_range(&self, phase: f32) -> Range<usize> {
        let n = self.pedals.tris / POSES;
        let frame = (phase / TAU * POSES as f32).round() as usize % POSES;
        frame * n..(frame + 1) * n
    }
}

// Sleeve between two joints. Circular section runs across X and along the
// normal in the YZ plane. Adjacent cuffs overlap at the bend.
fn sleeve(m: &mut CpuMesh, a: V3, b: V3, r: [f32; 2], color: [u8; 4], sides: usize) {
    let axis = (b - a).norm();
    let cross = v3(1.0, 0.0, 0.0);
    let up = axis.cross(cross);
    let start = m.positions.len() as u16;
    for i in 0..sides {
        let (sn, cs) = (TAU * i as f32 / sides as f32).sin_cos();
        let normal = cross * cs + up * sn;
        for (p, radius) in [(a, r[0]), (b, r[1])] {
            let v = p + normal * radius;
            m.positions.push([v.x, v.y, v.z]);
            m.normals.push([normal.x, normal.y, normal.z]);
            m.texcoords.push([0.0, 0.0]);
            m.colors.push(color);
        }
        let l = start + (i * 2) as u16;
        let h = start + ((i + 1) % sides * 2) as u16;
        m.indices.extend_from_slice(&[l, h, h + 1, l, h + 1, l + 1]);
    }
}

fn knee(hip: V3, ankle: V3) -> V3 {
    let leg = ankle - hip;
    let forward = v3(0.0, leg.z, -leg.y).norm();
    let height = (0.355_f32.powi(2) - 0.25 * leg.len_sq()).max(0.0).sqrt();
    hip.lerp(ankle, 0.5) + forward * height
}

fn joints(side: f32, phase: f32) -> (V3, V3, V3) {
    let (sn, cs) = phase.sin_cos();
    let hip = v3(side * 0.148, 0.061, 0.02);
    let pedal = v3(side * 0.185, -0.535 + side * 0.145 * cs, 0.25 + side * 0.145 * sn);
    let ankle = pedal + v3(0.0, 0.103, -0.048);
    (hip, ankle, pedal)
}

fn pedaling_pose(mesh: &mut CpuMesh, phase: f32, distant: bool) {
    let navy = [34, 46, 76, 255];
    let shoe = [32, 37, 57, 255];
    let white = [240, 243, 248, 255];
    let steel = [118, 136, 154, 255];
    for side in [-1.0, 1.0] {
        let (hip, ankle, pedal) = joints(side, phase);
        let bend = knee(hip, ankle);
        let count = if distant { 4 } else { 8 };
        sleeve(mesh, hip, bend.lerp(hip, -0.09), [0.105, 0.082], navy, count);
        sleeve(mesh, bend.lerp(ankle, -0.1), ankle, [0.082, 0.061], navy, count);
        if distant {
            push_box(mesh, pedal + v3(0.0, 0.075, 0.0), v3(0.075, 0.051, 0.12), shoe);
            continue;
        }
        // Rounded kneecap, ankle stripe, sole and toe.
        sleeve(
            mesh,
            bend.lerp(hip, -0.09),
            bend.lerp(hip, -0.2),
            [0.082, 0.0],
            navy,
            count,
        );
        sleeve(
            mesh,
            bend.lerp(ankle, 0.67),
            bend.lerp(ankle, 0.79),
            [0.075, 0.07],
            white,
            count,
        );
        let heel = pedal + v3(0.0, 0.093, -0.10);
        let toe = pedal + v3(0.0, 0.081, 0.079);
        sleeve(mesh, heel, toe, [0.073, 0.065], shoe, count);
        sleeve(mesh, heel, heel - v3(0.0, 0.0, 0.023), [0.073, 0.0], shoe, count);
        sleeve(mesh, toe, toe + v3(0.0, 0.0, 0.050), [0.065, 0.0], shoe, count);
        push_box(mesh, pedal + v3(0.0, 0.033, 0.0), v3(0.070, 0.015, 0.107), white);
        push_box(mesh, pedal, v3(0.077, 0.016, 0.047), steel);
        let axle = v3(0.115 * side, -0.535, 0.25);
        sleeve(mesh, axle, v3(axle.x, pedal.y, pedal.z), [0.019, 0.019], steel, 5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bicycle_feet_follow_opposing_pedals_without_stretching_or_clipping() {
        let mut mesh = CpuMesh::default();
        let mut tris = 0;
        for i in 0..POSES {
            let angle = TAU * i as f32 / POSES as f32;
            for side in [-1.0, 1.0] {
                let (hip, ankle, pedal) = joints(side, angle);
                let bend = knee(hip, ankle);
                assert!(((hip - bend).len() - 0.355).abs() < 0.0001);
                assert!(((ankle - bend).len() - 0.355).abs() < 0.0001);
                assert!(pedal.y + 0.94 > 0.23);
                assert!((pedal.lerp(joints(-side, angle).2, 0.5) - v3(0.0, -0.535, 0.25)).len() < 0.0001);
            }
            pedaling_pose(&mut mesh, angle, false);
            if i == 0 {
                tris = mesh.tri_count();
            }
            assert_eq!(mesh.tri_count(), (i + 1) * tris);
        }
        assert!(mesh.positions.len() < u16::MAX as usize);
        assert!(mesh.indices.iter().all(|i| (*i as usize) < mesh.positions.len()));
    }
}
