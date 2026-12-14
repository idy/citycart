//! Binary `.glb` (glTF 2.0) mesh & embedded-texture loader with material-bucket
//! vertex-color batching (collapsing 10+ trim materials into 1 draw call per kart)
//! and 40m static urban chunk merging for 60 FPS handheld rendering.

use crate::m3::{v3, M4, V3};
use raylib_sys::{self as ffi, Mesh, Texture2D};
use std::collections::HashMap;
use std::ffi::CString;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct CpuMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub texcoords: Vec<[f32; 2]>,
    pub colors: Vec<[u8; 4]>,
    pub indices: Vec<u16>,
}

impl CpuMesh {
    pub fn tri_count(&self) -> usize {
        if self.indices.is_empty() {
            self.positions.len() / 3
        } else {
            self.indices.len() / 3
        }
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn append_transformed(&mut self, other: &CpuMesh, xform: M4, color_override: Option<[u8; 4]>) {
        if other.positions.is_empty() {
            return;
        }
        let base = self.positions.len();
        if base + other.positions.len() >= u16::MAX as usize {
            return;
        }
        for i in 0..other.positions.len() {
            let p = xform.transform_point(v3(other.positions[i][0], other.positions[i][1], other.positions[i][2]));
            let n = xform.transform_dir(v3(other.normals[i][0], other.normals[i][1], other.normals[i][2]));
            self.positions.push([p.x, p.y, p.z]);
            self.normals.push([n.x, n.y, n.z]);
            self.texcoords.push(other.texcoords[i]);
            self.colors.push(color_override.unwrap_or(other.colors[i]));
        }
        if other.indices.is_empty() {
            for i in 0..other.positions.len() {
                self.indices.push((base + i) as u16);
            }
        } else {
            for &idx in &other.indices {
                self.indices.push((base + idx as usize) as u16);
            }
        }
    }

    /// Uploads CPU mesh to GPU using raylib's `MemAlloc` so `UnloadMesh` frees cleanly everywhere.
    pub fn upload(&self) -> Option<GpuMesh> {
        if self.positions.is_empty() {
            return None;
        }
        let vcount = self.positions.len();
        let indexed = !self.indices.is_empty();
        let tcount = if indexed { self.indices.len() / 3 } else { vcount / 3 };
        if tcount == 0 {
            return None;
        }
        unsafe {
            let mut mesh: Mesh = std::mem::zeroed();
            mesh.vertexCount = vcount as i32;
            mesh.triangleCount = tcount as i32;

            let v_bytes = vcount * 3 * std::mem::size_of::<f32>();
            let n_bytes = v_bytes;
            let uv_bytes = vcount * 2 * std::mem::size_of::<f32>();
            let c_bytes = vcount * 4;

            let v_ptr = ffi::MemAlloc(v_bytes as u32) as *mut f32;
            let n_ptr = ffi::MemAlloc(n_bytes as u32) as *mut f32;
            let uv_ptr = ffi::MemAlloc(uv_bytes as u32) as *mut f32;
            let c_ptr = ffi::MemAlloc(c_bytes as u32) as *mut u8;

            std::ptr::copy_nonoverlapping(self.positions.as_ptr() as *const f32, v_ptr, vcount * 3);
            std::ptr::copy_nonoverlapping(self.normals.as_ptr() as *const f32, n_ptr, vcount * 3);
            std::ptr::copy_nonoverlapping(self.texcoords.as_ptr() as *const f32, uv_ptr, vcount * 2);
            std::ptr::copy_nonoverlapping(self.colors.as_ptr() as *const u8, c_ptr, vcount * 4);

            mesh.vertices = v_ptr;
            mesh.normals = n_ptr;
            mesh.texcoords = uv_ptr;
            mesh.colors = c_ptr;

            if indexed {
                let i_bytes = self.indices.len() * std::mem::size_of::<u16>();
                let i_ptr = ffi::MemAlloc(i_bytes as u32) as *mut u16;
                std::ptr::copy_nonoverlapping(self.indices.as_ptr(), i_ptr, self.indices.len());
                mesh.indices = i_ptr;
            }

            ffi::UploadMesh(&mut mesh, false);
            Some(GpuMesh { mesh, tris: tcount })
        }
    }
}

pub struct GpuMesh {
    pub mesh: Mesh,
    pub tris: usize,
}

impl Drop for GpuMesh {
    fn drop(&mut self) {
        if self.mesh.vaoId != 0 || !self.mesh.vertices.is_null() {
            unsafe { ffi::UnloadMesh(self.mesh) };
        }
    }
}

pub struct OwnedTexture {
    pub tex: Texture2D,
}

impl Drop for OwnedTexture {
    fn drop(&mut self) {
        if self.tex.id != 0 {
            unsafe { ffi::UnloadTexture(self.tex) };
        }
    }
}

pub struct TexturedPart {
    pub mesh: GpuMesh,
    pub tex: OwnedTexture,
}

pub struct WheelAsset {
    pub pivot: V3,
    pub mesh: GpuMesh,
    pub is_front: bool,
}

pub struct VehicleModel {
    pub paint_mesh: Option<GpuMesh>,
    pub trim_mesh: Option<GpuMesh>,
    /// Handheld rivals draw their wheels, trim and seated rider in one call.
    pub ai_merged_trim: Vec<GpuMesh>,
    pub decals: Vec<TexturedPart>,
    pub wheels: Vec<WheelAsset>,
    pub sockets: HashMap<String, V3>,
    pub total_tris: usize,
}

fn node_matrix(node: &gltf::Node) -> M4 {
    match node.transform() {
        gltf::scene::Transform::Matrix { matrix } => M4([
            matrix[0][0], matrix[0][1], matrix[0][2], matrix[0][3],
            matrix[1][0], matrix[1][1], matrix[1][2], matrix[1][3],
            matrix[2][0], matrix[2][1], matrix[2][2], matrix[2][3],
            matrix[3][0], matrix[3][1], matrix[3][2], matrix[3][3],
        ]),
        gltf::scene::Transform::Decomposed {
            translation,
            rotation,
            scale,
        } => M4::translate(v3(translation[0], translation[1], translation[2]))
            .mul(M4::from_quat(rotation))
            .mul(M4::scale(v3(scale[0], scale[1], scale[2]))),
    }
}

fn linear_to_srgb_u8(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let s = if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn read_primitive(prim: &gltf::Primitive, bin: &[u8], xform: M4, bake_color: [u8; 4]) -> CpuMesh {
    let reader = prim.reader(|_buf| Some(bin));
    let Some(pos_iter) = reader.read_positions() else {
        return CpuMesh::default();
    };
    let positions_raw: Vec<[f32; 3]> = pos_iter.collect();
    let vcount = positions_raw.len();
    let normals_raw: Vec<[f32; 3]> = reader
        .read_normals()
        .map(|it| it.collect())
        .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; vcount]);
    let uvs_raw: Vec<[f32; 2]> = reader
        .read_tex_coords(0)
        .map(|tc| tc.into_f32().collect())
        .unwrap_or_else(|| vec![[0.5, 0.5]; vcount]);
    let indices: Vec<u16> = reader
        .read_indices()
        .map(|ind| ind.into_u32().map(|i| i as u16).collect())
        .unwrap_or_else(|| (0..vcount as u16).collect());

    let mut out = CpuMesh {
        positions: Vec::with_capacity(vcount),
        normals: Vec::with_capacity(vcount),
        texcoords: uvs_raw,
        colors: vec![bake_color; vcount],
        indices,
    };
    // Driver gradients are baked per corner in linear space. The renderer
    // stores material tints as sRGB bytes, so convert before combining them.
    if let Some(colors) = reader.read_colors(0) {
        for (dst, rgba) in out.colors.iter_mut().zip(colors.into_rgba_f32()) {
            for channel in 0..3 {
                dst[channel] = ((dst[channel] as u16 * linear_to_srgb_u8(rgba[channel]) as u16 + 127) / 255) as u8;
            }
            dst[3] = (dst[3] as f32 * rgba[3].clamp(0.0, 1.0)).round() as u8;
        }
    }
    for i in 0..vcount {
        let p = xform.transform_point(v3(positions_raw[i][0], positions_raw[i][1], positions_raw[i][2]));
        let n = xform.transform_dir(v3(normals_raw[i][0], normals_raw[i][1], normals_raw[i][2]));
        out.positions.push([p.x, p.y, p.z]);
        out.normals.push([n.x, n.y, n.z]);
    }
    out
}

fn load_embedded_image_texture(img: &gltf::Image, bin: &[u8]) -> Option<OwnedTexture> {
    let gltf::image::Source::View { view, mime_type } = img.source() else {
        return None;
    };
    let start = view.offset();
    let end = start + view.length();
    if end > bin.len() {
        return None;
    }
    let slice = &bin[start..end];
    let ext = if mime_type.contains("jpeg") || mime_type.contains("jpg") {
        c".jpg"
    } else {
        c".png"
    };
    unsafe {
        let rl_img = ffi::LoadImageFromMemory(ext.as_ptr(), slice.as_ptr(), slice.len() as i32);
        if rl_img.data.is_null() {
            return None;
        }
        let tex = ffi::LoadTextureFromImage(rl_img);
        ffi::UnloadImage(rl_img);
        ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
        Some(OwnedTexture { tex })
    }
}

pub fn load_texture_file(path: &Path) -> Option<OwnedTexture> {
    load_texture_opts(path, false)
}

pub fn load_texture_repeat(path: &Path) -> Option<OwnedTexture> {
    load_texture_opts(path, true)
}

fn load_texture_opts(path: &Path, repeat: bool) -> Option<OwnedTexture> {
    let c = CString::new(path.to_string_lossy().as_ref()).ok()?;
    unsafe {
        let mut tex = ffi::LoadTexture(c.as_ptr());
        if tex.id == 0 {
            return None;
        }
        ffi::GenTextureMipmaps(&mut tex);
        ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_TRILINEAR as i32);
        ffi::SetTextureWrap(
            tex,
            if repeat {
                ffi::TextureWrap::TEXTURE_WRAP_REPEAT as i32
            } else {
                ffi::TextureWrap::TEXTURE_WRAP_CLAMP as i32
            },
        );
        Some(OwnedTexture { tex })
    }
}

fn parse_glb(path: &Path) -> Result<(gltf::Document, Vec<u8>), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let glb = gltf::Glb::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = gltf::json::Root::from_slice(&glb.json).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc = gltf::Document::from_json(root).map_err(|e| format!("{}: {e}", path.display()))?;
    let bin = glb.bin.map(|b| b.into_owned()).unwrap_or_default();
    Ok((doc, bin))
}

/// Loads a vehicle `.glb` separating `Mat_PaintPrimary`, merged trim, textured decals,
/// wheel pivots and upgrade sockets. Rival poses are relative to the saddle.
pub fn load_vehicle_glb(path: &Path, rivals: &[CpuMesh]) -> Result<VehicleModel, String> {
    let (doc, bin) = parse_glb(path)?;
    let mut paint_cpu = CpuMesh::default();
    let mut trim_cpu = CpuMesh::default();
    let mut decal_buckets: HashMap<usize, CpuMesh> = HashMap::new();
    let mut wheels_cpu: HashMap<String, (V3, CpuMesh)> = HashMap::new();
    let mut sockets: HashMap<String, V3> = HashMap::new();

    fn walk(
        node: gltf::Node,
        parent: M4,
        bin: &[u8],
        paint_cpu: &mut CpuMesh,
        trim_cpu: &mut CpuMesh,
        decal_buckets: &mut HashMap<usize, CpuMesh>,
        wheels_cpu: &mut HashMap<String, (V3, CpuMesh)>,
        sockets: &mut HashMap<String, V3>,
        wheel_owner: Option<&str>,
    ) {
        let world = parent.mul(node_matrix(&node));
        let name = node.name().unwrap_or("");
        if name.starts_with("socket_") {
            sockets.insert(name.to_string(), world.transform_point(V3::ZERO));
        }
        let cur_wheel = if matches!(
            name,
            "Wheel_FL" | "Wheel_FR" | "Wheel_RL" | "Wheel_RR" | "Wheel_F" | "Wheel_R"
        ) {
            let pivot = world.transform_point(V3::ZERO);
            wheels_cpu.entry(name.to_string()).or_insert_with(|| (pivot, CpuMesh::default()));
            Some(name)
        } else {
            wheel_owner
        };

        if let Some(mesh) = node.mesh() {
            for prim in mesh.primitives() {
                let mat = prim.material();
                let mat_name = mat.name().unwrap_or("");
                let pbr = mat.pbr_metallic_roughness();
                let f = pbr.base_color_factor();
                let is_paint = mat_name.starts_with("Mat_PaintPrimary");
                let tex_img_idx = pbr.base_color_texture().map(|t| t.texture().source().index());

                if let Some(wname) = cur_wheel {
                    let pivot = wheels_cpu[wname].0;
                    let local_xform = M4::translate(-pivot).mul(world);
                    let col = [
                        linear_to_srgb_u8(f[0]),
                        linear_to_srgb_u8(f[1]),
                        linear_to_srgb_u8(f[2]),
                        (f[3].clamp(0.0, 1.0) * 255.0) as u8,
                    ];
                    let cpu = read_primitive(&prim, bin, local_xform, col);
                    wheels_cpu.get_mut(wname).unwrap().1.append_transformed(&cpu, M4::IDENTITY, None);
                } else if let Some(img_idx) = tex_img_idx {
                    let cpu = read_primitive(&prim, bin, world, [255, 255, 255, 255]);
                    decal_buckets.entry(img_idx).or_default().append_transformed(&cpu, M4::IDENTITY, None);
                } else if is_paint {
                    let cpu = read_primitive(&prim, bin, world, [255, 255, 255, 255]);
                    paint_cpu.append_transformed(&cpu, M4::IDENTITY, None);
                } else {
                    let col = [
                        linear_to_srgb_u8(f[0]),
                        linear_to_srgb_u8(f[1]),
                        linear_to_srgb_u8(f[2]),
                        (f[3].clamp(0.0, 1.0) * 255.0) as u8,
                    ];
                    let cpu = read_primitive(&prim, bin, world, col);
                    trim_cpu.append_transformed(&cpu, M4::IDENTITY, None);
                }
            }
        }
        for ch in node.children() {
            walk(ch, world, bin, paint_cpu, trim_cpu, decal_buckets, wheels_cpu, sockets, cur_wheel);
        }
    }

    if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
        for root in scene.nodes() {
            walk(
                root,
                M4::IDENTITY,
                &bin,
                &mut paint_cpu,
                &mut trim_cpu,
                &mut decal_buckets,
                &mut wheels_cpu,
                &mut sockets,
                None,
            );
        }
    }

    let mut ai_trim_cpu = (!rivals.is_empty()).then(|| trim_cpu.clone());
    let mut wheels = Vec::new();
    for (name, (pivot, cpu)) in wheels_cpu {
        if let Some(trim) = &mut ai_trim_cpu {
            trim.append_transformed(&cpu, M4::translate(pivot), None);
        }
        if let Some(mesh) = cpu.upload() {
            wheels.push(WheelAsset {
                pivot,
                mesh,
                is_front: matches!(name.as_str(), "Wheel_F" | "Wheel_FL" | "Wheel_FR"),
            });
        }
    }
    let paint_mesh = paint_cpu.upload();
    let trim_mesh = trim_cpu.upload();
    let mut ai_merged_trim = Vec::with_capacity(rivals.len());
    if let Some(trim) = ai_trim_cpu {
        let seat = *sockets
            .get("socket_driver")
            .ok_or_else(|| format!("{} missing seat", path.display()))?;
        for driver in rivals {
            let mut outfit = trim.clone();
            outfit.append_transformed(driver, M4::translate(seat), None);
            ai_merged_trim.push(outfit.upload().ok_or("failed to upload rival")?);
        }
    }
    let mut decals = Vec::new();
    let images: Vec<gltf::Image> = doc.images().collect();
    for (img_idx, cpu) in decal_buckets {
        if let Some(img) = images.get(img_idx) {
            if let (Some(mesh), Some(tex)) = (cpu.upload(), load_embedded_image_texture(img, &bin)) {
                decals.push(TexturedPart { mesh, tex });
            }
        }
    }

    let total_tris = paint_mesh.as_ref().map_or(0, |m| m.tris)
        + trim_mesh.as_ref().map_or(0, |m| m.tris)
        + decals.iter().map(|d| d.mesh.tris).sum::<usize>()
        + wheels.iter().map(|w| w.mesh.tris).sum::<usize>();

    Ok(VehicleModel { paint_mesh, trim_mesh, ai_merged_trim, decals, wheels, sockets, total_tris })
}

/// Loads any `.glb` (driver, part, or building block) into a single merged `CpuMesh`.
pub fn load_static_cpu_glb(path: &Path) -> Result<CpuMesh, String> {
    let (doc, bin) = parse_glb(path)?;
    let mut out = CpuMesh::default();

    fn walk(node: gltf::Node, parent: M4, bin: &[u8], out: &mut CpuMesh) {
        let world = parent.mul(node_matrix(&node));
        if let Some(mesh) = node.mesh() {
            for prim in mesh.primitives() {
                let pbr = prim.material().pbr_metallic_roughness();
                let f = pbr.base_color_factor();
                // Textured meshes (like city kit using palette.png) keep white vertex colors
                let col = if pbr.base_color_texture().is_some() {
                    [255, 255, 255, 255]
                } else {
                    [
                        linear_to_srgb_u8(f[0]),
                        linear_to_srgb_u8(f[1]),
                        linear_to_srgb_u8(f[2]),
                        (f[3].clamp(0.0, 1.0) * 255.0) as u8,
                    ]
                };
                let cpu = read_primitive(&prim, bin, world, col);
                out.append_transformed(&cpu, M4::IDENTITY, None);
            }
        }
        for ch in node.children() {
            walk(ch, world, bin, out);
        }
    }

    if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
        for root in scene.nodes() {
            walk(root, M4::IDENTITY, &bin, &mut out);
        }
    }
    Ok(out)
}
