//! Orthographic sunlight projection for fixed scenery. Built once per circuit
//! from the batched meshes, then sampled by the road, buildings and moving karts.

use crate::glb::{CpuMesh, OwnedTexture};
use crate::m3::{v3, V3};
use crate::track::TrackGeom;
use raylib_sys as ffi;

pub(super) const SUN: V3 = v3(0.94, 0.82, -0.54);
const SIDE: usize = 2048;

pub(super) struct HeightMap {
    pub texture: OwnedTexture,
    pub transform: [f32; 3],
}

impl HeightMap {
    pub fn bake<'a>(track: &TrackGeom, meshes: impl Iterator<Item = &'a CpuMesh>) -> Option<Self> {
        let mut lo = [f32::MAX; 2];
        let mut hi = [f32::MIN; 2];
        for seg in &track.segs {
            for (axis, value) in [seg.pos.x, seg.pos.z].into_iter().enumerate() {
                lo[axis] = lo[axis].min(value);
                hi[axis] = hi[axis].max(value);
            }
        }
        let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]) + 100.0;
        let x0 = (hi[0] + lo[0] - extent) * 0.5;
        let z0 = (hi[1] + lo[1] - extent) * 0.5;
        let scale = SIDE as f32 / extent;
        let project = |[x, y, z]: [f32; 3]| {
            v3(
                (x - y * SUN.x / SUN.y - x0) * scale,
                y,
                (z - y * SUN.z / SUN.y - z0) * scale,
            )
        };
        let mut pixels = vec![0u8; SIDE * SIDE];
        for mesh in meshes {
            let projected: Vec<_> = mesh.positions.iter().copied().map(project).collect();
            for tri in mesh.indices.chunks_exact(3) {
                rasterize(
                    &mut pixels,
                    projected[tri[0] as usize],
                    projected[tri[1] as usize],
                    projected[tri[2] as usize],
                );
            }
        }
        // Leave one clear texel around the map for clamp-to-edge sampling.
        let image = ffi::Image {
            data: pixels.as_mut_ptr().cast(),
            width: SIDE as i32,
            height: SIDE as i32,
            mipmaps: 1,
            format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_GRAYSCALE as i32,
        };
        unsafe {
            let tex = ffi::LoadTextureFromImage(image);
            if tex.id == 0 {
                return None;
            }
            ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
            ffi::SetTextureWrap(tex, ffi::TextureWrap::TEXTURE_WRAP_CLAMP as i32);
            Some(Self {
                texture: OwnedTexture { tex },
                transform: [x0, z0, 1.0 / extent],
            })
        }
    }
}

fn rasterize(pixels: &mut [u8], a: V3, b: V3, c: V3) {
    let ab = b - a;
    let ac = c - a;
    let area = ab.x * ac.z - ab.z * ac.x;
    if area.abs() < 0.01 {
        return;
    }
    let bounds = |u: f32, v: f32, w: f32| {
        let start = (u.min(v).min(w).floor() as usize).max(1);
        let end = (u.max(v).max(w).ceil() as usize).min(SIDE - 1);
        start..end
    };
    let columns = bounds(a.x, b.x, c.x);
    for row in bounds(a.z, b.z, c.z) {
        let dz = row as f32 + 0.5 - a.z;
        for col in columns.clone() {
            let dx = col as f32 + 0.5 - a.x;
            let u = (dx * ac.z - dz * ac.x) / area;
            let v = (dz * ab.x - dx * ab.z) / area;
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                let height = a.y + ab.y * u + ac.y * v;
                let texel = &mut pixels[row * SIDE + col];
                *texel = (*texel).max((height * (255.0 / 96.0)) as u8);
            }
        }
    }
}
