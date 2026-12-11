//! Cross-platform 3D arcade renderer (OpenGL 3.3 Desktop / GLES 3.0 Handheld / WebGL),
//! featuring vertex-lit toon sunlight + distance fog, 40m static batched urban chunks,
//! procedural spline asphalt/curbs/pit-lane/DRS/gantry meshes, spinning/steering GLB
//! wheels, modular upgrade parts, leaning driver, Clunker smoke, and a 3D Showroom turntable.

use crate::economy::KartInstance;
use crate::glb::{
    load_static_cpu_glb, load_texture_file, load_vehicle_glb, CpuMesh, GpuMesh, OwnedTexture,
    VehicleModel,
};
use crate::m3::{color_f32, parse_hex_color, rgb, v3, M4, V3};
use crate::registry::{Registry, TrackDef};
use crate::sim::{AiStyle, ParticleKind, RaceSession};
use crate::track::TrackGeom;
use raylib_sys::{self as ffi, Camera3D, Color, Material, RenderTexture2D, Shader, Texture2D, Vector3};
use std::collections::{BTreeMap, HashMap};
use std::ffi::CString;

const GLES: bool = cfg!(any(feature = "gizlet-os", target_os = "emscripten"));
const HANDHELD_FBO: bool = cfg!(feature = "gizlet-os");

const VS_BODY: &str = r#"
attribute vec3 vertexPosition;
attribute vec3 vertexNormal;
attribute vec2 vertexTexCoord;
attribute vec4 vertexColor;
uniform mat4 mvp;
uniform mat4 matModel;
uniform vec4 colDiffuse;
uniform vec3 sunDir;
uniform vec3 sunCol;
uniform vec3 shadeCol;
uniform vec3 skyCol;
uniform vec3 camPos;
uniform float emissive;
uniform float rimAmt;
uniform float fogStart;
uniform float fogEnd;
varying vec2 vUV;
varying vec4 vCol;
varying vec3 vLight;
varying vec3 vRim;
varying float vFog;
void main() {
    vec3 wPos = (matModel * vec4(vertexPosition, 1.0)).xyz;
    vec3 n = normalize((matModel * vec4(vertexNormal, 0.0)).xyz);
    vUV = vertexTexCoord;
    vCol = vertexColor * colDiffuse;
    float ndl = dot(n, sunDir);
    float lit = smoothstep(-0.08, 0.14, ndl) * 0.58 + smoothstep(0.32, 0.55, ndl) * 0.42;
    vec3 light = mix(shadeCol, sunCol, lit) + skyCol * (0.48 + 0.52 * max(n.y, -0.2));
    vLight = light + vec3(emissive);
    if (rimAmt > 0.0) {
        vec3 viewD = normalize(camPos - wPos);
        float rr = 1.0 - max(dot(n, viewD), 0.0);
        vRim = vec3(1.0, 0.95, 0.85) * smoothstep(0.58, 0.82, rr) * rimAmt * (0.35 + 0.65 * lit);
    } else {
        vRim = vec3(0.0);
    }
    float dist = length(camPos - wPos);
    vFog = clamp((dist - fogStart) / max(fogEnd - fogStart, 1.0), 0.0, 0.82);
    gl_Position = mvp * vec4(vertexPosition, 1.0);
}
"#;

const FS_BODY: &str = r#"
#ifdef GL_ES
precision mediump float;
#ifdef GL_FRAGMENT_PRECISION_HIGH
varying highp vec2 vUV;
#else
varying vec2 vUV;
#endif
#else
varying vec2 vUV;
#endif
varying vec4 vCol;
varying vec3 vLight;
varying vec3 vRim;
varying float vFog;
uniform sampler2D texture0;
uniform vec3 fogCol;
uniform float alphaScale;
void main() {
    vec4 tex = texture2D(texture0, vUV);
    vec3 lit = tex.rgb * vCol.rgb * vLight + vRim;
    // Soft highlight rolloff for bright arcade sunlight
    vec3 rolled = lit / (vec3(1.0) + max(lit - vec3(0.88), vec3(0.0)) * 0.55);
    vec3 outCol = mix(rolled, fogCol, vFog);
    FRAG = vec4(outCol, tex.a * vCol.a * alphaScale);
}
"#;

fn compile_shader() -> Shader {
    let es3 = unsafe { ffi::rlGetVersion() } == ffi::rlGlVersion::RL_OPENGL_ES_30 as i32;
    let head = |vertex: bool| match (GLES, es3, vertex) {
        (true, false, true) => "#version 100\n",
        (true, false, false) => "#version 100\n#define FRAG gl_FragColor\n",
        (true, true, true) => "#version 300 es\n#define attribute in\n#define varying out\n#define texture2D texture\n",
        (true, true, false) => "#version 300 es\n#define varying in\n#define texture2D texture\nout vec4 fragOut;\n#define FRAG fragOut\n",
        (false, _, true) => "#version 330\n#define attribute in\n#define varying out\n#define texture2D texture\n",
        (false, _, false) => "#version 330\n#define varying in\n#define texture2D texture\nout vec4 fragOut;\n#define FRAG fragOut\n",
    };
    let vs = CString::new(format!("{}{VS_BODY}", head(true))).unwrap();
    let fs = CString::new(format!("{}{FS_BODY}", head(false))).unwrap();
    let sh = unsafe { ffi::LoadShaderFromMemory(vs.as_ptr(), fs.as_ptr()) };
    if sh.id == unsafe { ffi::rlGetShaderIdDefault() } {
        eprintln!("citycart: vertex-lit shader fell back to default");
    }
    sh
}

struct ShaderLocs {
    sun_dir: i32,
    sun_col: i32,
    shade_col: i32,
    sky_col: i32,
    cam_pos: i32,
    emissive: i32,
    rim_amt: i32,
    fog_start: i32,
    fog_end: i32,
    fog_col: i32,
    alpha_scale: i32,
}

impl ShaderLocs {
    fn from(sh: Shader) -> Self {
        let loc = |n: &str| {
            let c = CString::new(n).unwrap();
            unsafe { ffi::GetShaderLocation(sh, c.as_ptr()) }
        };
        Self {
            sun_dir: loc("sunDir"),
            sun_col: loc("sunCol"),
            shade_col: loc("shadeCol"),
            sky_col: loc("skyCol"),
            cam_pos: loc("camPos"),
            emissive: loc("emissive"),
            rim_amt: loc("rimAmt"),
            fog_start: loc("fogStart"),
            fog_end: loc("fogEnd"),
            fog_col: loc("fogCol"),
            alpha_scale: loc("alphaScale"),
        }
    }
}

pub struct BakedTrack3D {
    pub track_id: String,
    pub road_mesh: Option<GpuMesh>,
    pub ground_mesh: Option<GpuMesh>,
    pub props_mesh: Option<GpuMesh>, // start gantry, boost pads, pit strip, DRS zones
    pub building_chunks: Vec<(V3, GpuMesh)>,
    pub palette_tex: Option<OwnedTexture>,
    pub sky_top: Color,
    pub sky_horizon: Color,
    pub fog_color: Color,
}

pub struct Renderer3D {
    shader: Shader,
    locs: ShaderLocs,
    white_tex: OwnedTexture,
    pub vehicles: HashMap<String, VehicleModel>,
    pub driver: Option<GpuMesh>,
    pub parts: HashMap<String, GpuMesh>,
    building_cpu: HashMap<String, HashMap<String, CpuMesh>>, // kit_id -> block_id -> CpuMesh
    cube_mesh: GpuMesh,
    cone_mesh: GpuMesh,
    coin_mesh: GpuMesh,
    gate_mesh: GpuMesh,
    shadow_mesh: GpuMesh,
    podium_mesh: GpuMesh,
    baked: Option<BakedTrack3D>,
    fbo: Option<RenderTexture2D>,
    pub cam_pos: V3,
    pub cam_target: V3,
    pub cam_initialized: bool,
    pub last_draws: usize,
    pub last_tris: usize,
}

fn push_quad(m: &mut CpuMesh, a: V3, b: V3, c: V3, d: V3, n: V3, col: [u8; 4]) {
    let base = m.positions.len() as u16;
    for p in [a, b, c, d] {
        m.positions.push([p.x, p.y, p.z]);
        m.normals.push([n.x, n.y, n.z]);
        m.texcoords.push([0.5, 0.5]);
        m.colors.push(col);
    }
    m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_box(m: &mut CpuMesh, center: V3, half: V3, col: [u8; 4]) {
    let (x0, x1) = (center.x - half.x, center.x + half.x);
    let (y0, y1) = (center.y - half.y, center.y + half.y);
    let (z0, z1) = (center.z - half.z, center.z + half.z);
    // +Y top
    push_quad(m, v3(x0, y1, z0), v3(x0, y1, z1), v3(x1, y1, z1), v3(x1, y1, z0), v3(0.0, 1.0, 0.0), col);
    // -Y bottom
    push_quad(m, v3(x0, y0, z1), v3(x0, y0, z0), v3(x1, y0, z0), v3(x1, y0, z1), v3(0.0, -1.0, 0.0), col);
    // +Z front
    push_quad(m, v3(x0, y0, z1), v3(x1, y0, z1), v3(x1, y1, z1), v3(x0, y1, z1), v3(0.0, 0.0, 1.0), col);
    // -Z back
    push_quad(m, v3(x1, y0, z0), v3(x0, y0, z0), v3(x0, y1, z0), v3(x1, y1, z0), v3(0.0, 0.0, -1.0), col);
    // +X right
    push_quad(m, v3(x1, y0, z1), v3(x1, y0, z0), v3(x1, y1, z0), v3(x1, y1, z1), v3(1.0, 0.0, 0.0), col);
    // -X left
    push_quad(m, v3(x0, y0, z0), v3(x0, y0, z1), v3(x0, y1, z1), v3(x0, y1, z0), v3(-1.0, 0.0, 0.0), col);
}

fn make_unit_cube() -> GpuMesh {
    let mut m = CpuMesh::default();
    push_box(&mut m, V3::ZERO, v3(0.5, 0.5, 0.5), [255, 255, 255, 255]);
    m.upload().unwrap()
}

fn make_flame_cone() -> GpuMesh {
    let mut m = CpuMesh::default();
    let segs = 8usize;
    let tip = v3(0.0, 0.0, -1.35);
    for i in 0..segs {
        let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / segs as f32;
        let p0 = v3(a0.cos() * 0.22, a0.sin() * 0.22, 0.0);
        let p1 = v3(a1.cos() * 0.22, a1.sin() * 0.22, 0.0);
        let base = m.positions.len() as u16;
        for p in [p0, p1, tip] {
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.texcoords.push([0.5, 0.5]);
            m.colors.push([255, 255, 255, 255]);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    m.upload().unwrap()
}

fn make_coin_mesh() -> GpuMesh {
    let mut m = CpuMesh::default();
    let segs = 12usize;
    let r = 0.48;
    let th = 0.12;
    for i in 0..segs {
        let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / segs as f32;
        let (x0, y0) = (a0.cos() * r, a0.sin() * r);
        let (x1, y1) = (a1.cos() * r, a1.sin() * r);
        // Front & back faces
        let base = m.positions.len() as u16;
        for (p, n) in [
            (v3(0.0, 0.0, th), v3(0.0, 0.0, 1.0)),
            (v3(x0, y0, th), v3(0.0, 0.0, 1.0)),
            (v3(x1, y1, th), v3(0.0, 0.0, 1.0)),
            (v3(0.0, 0.0, -th), v3(0.0, 0.0, -1.0)),
            (v3(x1, y1, -th), v3(0.0, 0.0, -1.0)),
            (v3(x0, y0, -th), v3(0.0, 0.0, -1.0)),
        ] {
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([n.x, n.y, n.z]);
            m.texcoords.push([0.5, 0.5]);
            m.colors.push([255, 210, 48, 255]);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2, base + 3, base + 4, base + 5]);
        // Rim quad
        let nr = v3((x0 + x1) * 0.5, (y0 + y1) * 0.5, 0.0).norm();
        push_quad(
            &mut m,
            v3(x0, y0, -th),
            v3(x1, y1, -th),
            v3(x1, y1, th),
            v3(x0, y0, th),
            nr,
            [235, 165, 16, 255],
        );
    }
    m.upload().unwrap()
}

fn make_gate_arch_mesh() -> GpuMesh {
    let mut m = CpuMesh::default();
    let hw = 8.4;
    let h = 6.2;
    push_box(&mut m, v3(-hw, h * 0.5, 0.0), v3(0.55, h * 0.5, 0.55), [30, 41, 59, 255]);
    push_box(&mut m, v3(hw, h * 0.5, 0.0), v3(0.55, h * 0.5, 0.55), [30, 41, 59, 255]);
    push_box(&mut m, v3(0.0, h, 0.0), v3(hw + 0.7, 0.65, 0.65), [255, 255, 255, 255]);
    m.upload().unwrap()
}

fn make_shadow_disc() -> GpuMesh {
    let mut m = CpuMesh::default();
    let segs = 12usize;
    for i in 0..segs {
        let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / segs as f32;
        let base = m.positions.len() as u16;
        for p in [
            v3(0.0, 0.03, 0.0),
            v3(a0.cos() * 0.95, 0.03, a0.sin() * 1.25),
            v3(a1.cos() * 0.95, 0.03, a1.sin() * 1.25),
        ] {
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.texcoords.push([0.5, 0.5]);
            m.colors.push([14, 18, 28, 175]);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    m.upload().unwrap()
}

fn make_podium_mesh() -> GpuMesh {
    let mut m = CpuMesh::default();
    let segs = 28usize;
    let r = 2.6;
    let h = 0.24;
    for i in 0..segs {
        let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / segs as f32;
        let (x0, z0) = (a0.cos() * r, a0.sin() * r);
        let (x1, z1) = (a1.cos() * r, a1.sin() * r);
        // Top asphalt/metallic showroom disc
        let base = m.positions.len() as u16;
        for (p, col) in [
            (v3(0.0, 0.0, 0.0), [42, 48, 62, 255]),
            (v3(x1, 0.0, z1), [32, 38, 52, 255]),
            (v3(x0, 0.0, z0), [32, 38, 52, 255]),
        ] {
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.texcoords.push([0.5, 0.5]);
            m.colors.push(col);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
        // Glowing yellow/cyan rim band
        let nr = v3(x0 + x1, 0.0, z0 + z1).norm();
        let rim_col = if i % 2 == 0 { [250, 204, 21, 255] } else { [56, 189, 248, 255] };
        push_quad(&mut m, v3(x0, -h, z0), v3(x1, -h, z1), v3(x1, 0.0, z1), v3(x0, 0.0, z0), nr, rim_col);
    }
    // Wide rooftop deck around podium
    push_box(&mut m, v3(0.0, -0.55, 0.0), v3(28.0, 0.30, 28.0), [38, 44, 58, 255]);
    m.upload().unwrap()
}

fn make_white_tex() -> OwnedTexture {
    let mut px = [255u8, 255, 255, 255];
    unsafe {
        let img = ffi::Image {
            data: px.as_mut_ptr().cast(),
            width: 1,
            height: 1,
            mipmaps: 1,
            format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
        };
        let tex = ffi::LoadTextureFromImage(img);
        OwnedTexture { tex }
    }
}

impl Renderer3D {
    pub fn new(reg: &Registry) -> Result<Self, String> {
        let shader = compile_shader();
        let locs = ShaderLocs::from(shader);
        let white_tex = make_white_tex();

        let mut vehicles = HashMap::new();
        for v in &reg.vehicles {
            let glb_name = if HANDHELD_FBO { &v.lite_glb } else { &v.body_glb };
            let path = v.dir.join(glb_name);
            let model = load_vehicle_glb(&path)?;
            vehicles.insert(v.id.clone(), model);
        }

        let driver = load_static_cpu_glb(&reg.root.join("vehicles/common/driver.glb"))
            .ok()
            .and_then(|c| c.upload());

        let mut parts = HashMap::new();
        for p in &reg.parts {
            let path = reg.root.join("parts").join(&p.glb);
            if let Ok(cpu) = load_static_cpu_glb(&path) {
                if let Some(gpu) = cpu.upload() {
                    parts.insert(p.id.clone(), gpu);
                }
            }
        }

        let mut building_cpu: HashMap<String, HashMap<String, CpuMesh>> = HashMap::new();
        for kit in &reg.kits {
            let mut map = HashMap::new();
            for blk in &kit.blocks {
                let path = kit.dir.join(&blk.glb);
                if let Ok(cpu) = load_static_cpu_glb(&path) {
                    map.insert(blk.id.clone(), cpu);
                }
            }
            building_cpu.insert(kit.id.clone(), map);
        }

        let fbo = if HANDHELD_FBO {
            let rt = unsafe { ffi::LoadRenderTexture(448, 336) };
            unsafe { ffi::SetTextureFilter(rt.texture, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32) };
            Some(rt)
        } else {
            None
        };

        Ok(Self {
            shader,
            locs,
            white_tex,
            vehicles,
            driver,
            parts,
            building_cpu,
            cube_mesh: make_unit_cube(),
            cone_mesh: make_flame_cone(),
            coin_mesh: make_coin_mesh(),
            gate_mesh: make_gate_arch_mesh(),
            shadow_mesh: make_shadow_disc(),
            podium_mesh: make_podium_mesh(),
            baked: None,
            fbo,
            cam_pos: v3(0.0, 5.0, -8.0),
            cam_target: V3::ZERO,
            cam_initialized: false,
            last_draws: 0,
            last_tris: 0,
        })
    }

    /// Bakes track asphalt, red/white curbs, dashed lines, Pit Lane, DRS zones,
    /// start/finish gantry, Huangpu water/ground plane, and 40m batched city chunks once.
    pub fn ensure_track_baked(&mut self, reg: &Registry, def: &TrackDef, track: &TrackGeom) {
        if self.baked.as_ref().is_some_and(|b| b.track_id == track.id) {
            return;
        }
        let mut road = CpuMesh::default();
        let mut props = CpuMesh::default();
        let n = track.segs.len();
        let (ps0, ps1, plat) = track.pit_range;

        for i in 0..n {
            let a = track.segs[i];
            let b = track.segs[(i + 1) % n];
            let up = a.up;
            // Road asphalt ribbon (CCW from above so front-facing under GL backface culling!)
            let dark = (i / 3) % 2 == 0;
            let road_col = if dark { [58, 65, 78, 255] } else { [68, 76, 90, 255] };
            let a_l = a.pos - a.right * a.half_width;
            let a_r = a.pos + a.right * a.half_width;
            let b_l = b.pos - b.right * b.half_width;
            let b_r = b.pos + b.right * b.half_width;
            push_quad(&mut road, a_l, a_r, b_r, b_l, up, road_col);

            // Center dashed line (bright golden yellow on city roads, crisp white on Drift Lab)
            if i % 3 == 0 {
                let lw = 0.28;
                let line_col = if def.is_lab { [245, 248, 252, 255] } else { [250, 204, 21, 255] };
                push_quad(
                    &mut road,
                    a.pos - a.right * lw + up * 0.04,
                    a.pos + a.right * lw + up * 0.04,
                    b.pos + b.right * lw + up * 0.04,
                    b.pos - b.right * lw + up * 0.04,
                    up,
                    line_col,
                );
            }

            // Red/White racing curbs & low outer guardrails on both sides
            let curb_col = if (i / 2) % 2 == 0 { [232, 54, 48, 255] } else { [248, 250, 252, 255] };
            let cw = 1.15;
            let in_pit_span = a.s >= ps0 - 28.0 && a.s <= ps1 + 18.0;
            // Left curb (shifted out around Pit Lane!)
            if !in_pit_span {
                push_quad(&mut road, a_l - a.right * cw, a_l, b_l, b_l - b.right * cw, up, curb_col);
                // Low safety barrier wall facing inward (+right)
                let wl0 = a_l - a.right * cw;
                let wl1 = b_l - b.right * cw;
                push_quad(&mut road, wl0, wl0 + up * 0.72, wl1 + up * 0.72, wl1, a.right, [215, 222, 232, 255]);
            } else {
                // Pit lane concrete apron on left side!
                let pit_outer_a = a.pos + a.right * (plat - 3.6);
                let pit_outer_b = b.pos + b.right * (plat - 3.6);
                let pit_col = if (i / 2) % 2 == 0 { [42, 118, 122, 255] } else { [54, 142, 146, 255] };
                push_quad(&mut props, pit_outer_a + up * 0.03, a_l + up * 0.03, b_l + up * 0.03, pit_outer_b + up * 0.03, up, pit_col);
                push_quad(&mut props, pit_outer_a, pit_outer_a + up * 0.85, pit_outer_b + up * 0.85, pit_outer_b, a.right, [250, 204, 21, 255]);
            }
            // Right curb & guardrail facing inward (-right)
            push_quad(&mut road, a_r, a_r + a.right * cw, b_r + b.right * cw, b_r, up, curb_col);
            let wr0 = a_r + a.right * cw;
            let wr1 = b_r + b.right * cw;
            push_quad(&mut road, wr1, wr1 + up * 0.72, wr0 + up * 0.72, wr0, -a.right, [215, 222, 232, 255]);

            // Viaduct deck skirt when elevated (y > 0.6)
            if a.pos.y > 0.6 || b.pos.y > 0.6 {
                let skirt = [110, 118, 132, 255];
                push_quad(&mut road, a_l - up * 1.4, b_l - up * 1.4, b_l, a_l, -a.right, skirt);
                push_quad(&mut road, b_r - up * 1.4, a_r - up * 1.4, a_r, b_r, a.right, skirt);
            }

            // DRS Zone bright cyan asphalt strips
            if track.in_drs_zone(a.s) && i % 2 == 0 {
                let d0 = a.pos - a.right * (a.half_width * 0.72) + up * 0.05;
                let d1 = a.pos - a.right * (a.half_width * 0.60) + up * 0.05;
                let d2 = b.pos - b.right * (b.half_width * 0.60) + up * 0.05;
                let d3 = b.pos - b.right * (b.half_width * 0.72) + up * 0.05;
                push_quad(&mut props, d0, d1, d2, d3, up, [34, 211, 238, 255]);
                let e0 = a.pos + a.right * (a.half_width * 0.60) + up * 0.05;
                let e1 = a.pos + a.right * (a.half_width * 0.72) + up * 0.05;
                let e2 = b.pos + b.right * (b.half_width * 0.72) + up * 0.05;
                let e3 = b.pos + b.right * (b.half_width * 0.60) + up * 0.05;
                push_quad(&mut props, e0, e1, e2, e3, up, [34, 211, 238, 255]);
            }
        }

        // Start / Finish checkered strip & iconic overhead Gantry
        let s0 = track.sample(0.0);
        let s1 = track.sample(3.0);
        let sq = 8usize;
        for k in 0..sq {
            let f0 = -1.0 + 2.0 * (k as f32 / sq as f32);
            let f1 = -1.0 + 2.0 * ((k + 1) as f32 / sq as f32);
            let c1 = if k % 2 == 0 { [248, 250, 252, 255] } else { [20, 24, 34, 255] };
            let c2 = if k % 2 == 1 { [248, 250, 252, 255] } else { [20, 24, 34, 255] };
            let mid_pos = s0.pos.lerp(s1.pos, 0.5);
            push_quad(
                &mut props,
                s0.pos + s0.right * (s0.half_width * f0) + s0.up * 0.05,
                s0.pos + s0.right * (s0.half_width * f1) + s0.up * 0.05,
                mid_pos + s0.right * (s0.half_width * f1) + s0.up * 0.05,
                mid_pos + s0.right * (s0.half_width * f0) + s0.up * 0.05,
                s0.up,
                c1,
            );
            push_quad(
                &mut props,
                mid_pos + s0.right * (s0.half_width * f0) + s0.up * 0.05,
                mid_pos + s0.right * (s0.half_width * f1) + s0.up * 0.05,
                s1.pos + s1.right * (s1.half_width * f1) + s1.up * 0.05,
                s1.pos + s1.right * (s1.half_width * f0) + s1.up * 0.05,
                s0.up,
                c2,
            );
        }
        // Start Gantry pillars & crossbar
        let yaw0 = s0.fwd.x.atan2(s0.fwd.z);
        let gx = M4::translate(s0.pos).mul(M4::rot_y(yaw0));
        let mut gantry_cpu = CpuMesh::default();
        let gw = s0.half_width + 1.2;
        push_box(&mut gantry_cpu, v3(-gw, 3.6, 0.0), v3(0.65, 3.6, 0.65), [232, 54, 48, 255]);
        push_box(&mut gantry_cpu, v3(gw, 3.6, 0.0), v3(0.65, 3.6, 0.65), [232, 54, 48, 255]);
        push_box(&mut gantry_cpu, v3(0.0, 6.9, 0.0), v3(gw + 0.8, 0.95, 0.75), [24, 32, 48, 255]);
        push_box(&mut gantry_cpu, v3(0.0, 7.6, 0.0), v3(gw * 0.85, 0.22, 0.80), [250, 204, 21, 255]);
        props.append_transformed(&gantry_cpu, gx, None);

        // Glowing Boost Pads
        for pad in &track.boost_pads {
            let pyaw = pad.fwd.x.atan2(pad.fwd.z);
            let px = M4::translate(pad.pos + v3(0.0, 0.06, 0.0)).mul(M4::rot_y(pyaw));
            let mut pm = CpuMesh::default();
            push_box(&mut pm, v3(0.0, 0.0, 0.0), v3(1.6, 0.04, 3.2), [250, 180, 20, 255]);
            push_box(&mut pm, v3(0.0, 0.03, 0.5), v3(1.1, 0.04, 0.8), [34, 211, 238, 255]);
            push_box(&mut pm, v3(0.0, 0.03, -1.0), v3(1.1, 0.04, 0.8), [34, 211, 238, 255]);
            props.append_transformed(&pm, px, None);
        }

        // Ground deck + Huangpu River sparkling teal-blue basin
        let mut ground = CpuMesh::default();
        let g_col = if def.is_lab { [116, 158, 122, 255] } else { [86, 118, 102, 255] };
        push_quad(
            &mut ground,
            v3(-600.0, -0.35, -600.0),
            v3(-600.0, -0.35, 600.0),
            v3(600.0, -0.35, 600.0),
            v3(600.0, -0.35, -600.0),
            v3(0.0, 1.0, 0.0),
            g_col,
        );
        if !def.is_lab {
            // Huangpu River band along the Pudong side (+X > 95)
            push_quad(
                &mut ground,
                v3(92.0, -0.20, -480.0),
                v3(92.0, -0.20, 480.0),
                v3(260.0, -0.20, 480.0),
                v3(260.0, -0.20, -480.0),
                v3(0.0, 1.0, 0.0),
                [46, 134, 178, 255],
            );
        }

        // Batch all roadside buildings & landmarks sharing `palette.png` into <=8 GPU chunks!
        let kit = reg.kit(&def.kit);
        let palette_tex = load_texture_file(&kit.dir.join(&kit.palette));
        let mut grouped: BTreeMap<usize, (V3, usize, CpuMesh)> = BTreeMap::new();
        if let Some(kit_meshes) = self.building_cpu.get(&def.kit) {
            for bp in &track.buildings {
                let Some(src) = kit_meshes.get(&bp.block_id) else { continue };
                let bucket = if bp.chunk_idx == 999 { 999 } else { bp.chunk_idx / 4 };
                let entry = grouped.entry(bucket).or_insert_with(|| (V3::ZERO, 0, CpuMesh::default()));
                // Guard 16-bit vertex index cap
                if entry.2.positions.len() + src.positions.len() >= 60_000 {
                    continue;
                }
                let xf = M4::translate(bp.pos)
                    .mul(M4::rot_y(bp.yaw))
                    .mul(M4::scale(v3(bp.scale, bp.scale, bp.scale)));
                entry.2.append_transformed(src, xf, None);
                entry.0 = entry.0 + bp.pos;
                entry.1 += 1;
            }
        }
        let mut building_chunks = Vec::new();
        for (_bucket, (sum_pos, cnt, cpu)) in grouped {
            if let Some(gpu) = cpu.upload() {
                let center = if cnt > 0 { sum_pos * (1.0 / cnt as f32) } else { V3::ZERO };
                building_chunks.push((center, gpu));
            }
        }

        self.baked = Some(BakedTrack3D {
            track_id: track.id.clone(),
            road_mesh: road.upload(),
            ground_mesh: ground.upload(),
            props_mesh: props.upload(),
            building_chunks,
            palette_tex,
            sky_top: parse_hex_color(&def.sky_top),
            sky_horizon: parse_hex_color(&def.sky_horizon),
            fog_color: parse_hex_color(&def.fog_color),
        });
    }

    fn set_vec3(&self, loc: i32, v: [f32; 3]) {
        if loc >= 0 {
            unsafe {
                ffi::SetShaderValue(
                    self.shader,
                    loc,
                    v.as_ptr().cast(),
                    ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC3 as i32,
                );
            }
        }
    }

    fn set_f32(&self, loc: i32, v: f32) {
        if loc >= 0 {
            unsafe {
                ffi::SetShaderValue(
                    self.shader,
                    loc,
                    (&v as *const f32).cast(),
                    ffi::ShaderUniformDataType::SHADER_UNIFORM_FLOAT as i32,
                );
            }
        }
    }

    fn set_lighting(&self, cam: V3, fog_col: Color, fog_start: f32, fog_end: f32) {
        let sun = v3(0.42, 0.78, -0.45).norm();
        self.set_vec3(self.locs.sun_dir, [sun.x, sun.y, sun.z]);
        self.set_vec3(self.locs.sun_col, [1.05, 0.99, 0.90]);
        self.set_vec3(self.locs.shade_col, [0.46, 0.52, 0.64]);
        self.set_vec3(self.locs.sky_col, [0.22, 0.30, 0.42]);
        self.set_vec3(self.locs.cam_pos, [cam.x, cam.y, cam.z]);
        self.set_f32(self.locs.emissive, 0.0);
        self.set_f32(self.locs.rim_amt, 0.0);
        self.set_f32(self.locs.fog_start, fog_start);
        self.set_f32(self.locs.fog_end, fog_end);
        let fc = color_f32(fog_col);
        self.set_vec3(self.locs.fog_col, [fc[0], fc[1], fc[2]]);
        self.set_f32(self.locs.alpha_scale, 1.0);
    }

    fn draw_gpu(&mut self, gpu: &GpuMesh, tex: Texture2D, tint: Color, mat: M4) {
        unsafe {
            let mut m: Material = ffi::LoadMaterialDefault();
            m.shader = self.shader;
            (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = tex;
            (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = tint;
            ffi::DrawMesh(gpu.mesh, m, mat.to_rl());
            // Free only the maps array allocated by LoadMaterialDefault (never unload shared shader/tex!)
            ffi::MemFree(m.maps.cast());
        }
        self.last_draws += 1;
        self.last_tris += gpu.tris;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_kart_instance(
        &mut self,
        reg: &Registry,
        vehicle_id: &str,
        paint_hex: &str,
        flame_hex: &str,
        upgrades: [u8; 4],
        clunker: bool,
        world: M4,
        wheel_spin: f32,
        steer_visual: f32,
        slip_angle: f32,
        boost_glow: f32,
        drs_open: bool,
        is_ghost: bool,
    ) {
        // Blob shadow right beneath kart
        if !is_ghost {
            let shadow_m = world.mul(M4::translate(v3(0.0, 0.02, 0.0)));
            self.set_f32(self.locs.emissive, 0.0);
            self.set_f32(self.locs.rim_amt, 0.0);
            self.set_f32(self.locs.alpha_scale, 0.62);
            let white = self.white_tex.tex;
            unsafe {
                let mut m: Material = ffi::LoadMaterialDefault();
                m.shader = self.shader;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = white;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = rgb(0x101420);
                ffi::DrawMesh(self.shadow_mesh.mesh, m, shadow_m.to_rl());
                ffi::MemFree(m.maps.cast());
            }
            self.last_draws += 1;
            self.last_tris += self.shadow_mesh.tris;
        }

        let mut paint_col = parse_hex_color(paint_hex);
        if clunker {
            // Subtle worn-out rusty-dust tint on clunkers so they look visibly beat-up!
            paint_col = Color {
                r: ((paint_col.r as f32 * 0.72) + 46.0).min(255.0) as u8,
                g: ((paint_col.g as f32 * 0.68) + 40.0).min(255.0) as u8,
                b: ((paint_col.b as f32 * 0.62) + 32.0).min(255.0) as u8,
                a: 255,
            };
        }
        if is_ghost {
            paint_col = rgb(0x38BDF8);
            self.set_f32(self.locs.emissive, 0.35);
            self.set_f32(self.locs.alpha_scale, 0.45);
        } else {
            self.set_f32(self.locs.emissive, 0.05);
            self.set_f32(self.locs.rim_amt, 0.52);
            self.set_f32(self.locs.alpha_scale, 1.0);
        }

        let white = self.white_tex.tex;
        let Some(vmodel) = self.vehicles.get(vehicle_id) else { return };
        // Extract lightweight raw mesh handles & socket coords so we can borrow &mut self for draw counters
        let paint_mesh = vmodel.paint_mesh.as_ref().map(|g| (g.mesh, g.tris));
        let trim_mesh = vmodel.trim_mesh.as_ref().map(|g| (g.mesh, g.tris));
        let decals: Vec<(ffi::Mesh, usize, Texture2D)> = vmodel
            .decals
            .iter()
            .map(|d| (d.mesh.mesh, d.mesh.tris, d.tex.tex))
            .collect();
        let wheels: Vec<(V3, ffi::Mesh, usize, bool)> = vmodel
            .wheels
            .iter()
            .map(|w| (w.pivot, w.mesh.mesh, w.mesh.tris, w.is_front))
            .collect();
        let s_driver = vmodel.sockets.get("socket_driver").copied().unwrap_or(v3(0.0, 0.82, -0.18));
        let s_engine = vmodel.sockets.get("socket_engine").copied().unwrap_or(v3(0.0, 0.56, -0.45));
        let s_exhaust = vmodel.sockets.get("socket_exhaust").copied().unwrap_or(v3(0.0, 0.44, -0.88));
        let s_wing = vmodel.sockets.get("socket_wing").copied().unwrap_or(v3(0.0, 0.80, -0.82));
        let s_fx_l = vmodel.sockets.get("socket_fx_l").copied().unwrap_or(v3(-0.32, 0.45, -0.98));
        let s_fx_r = vmodel.sockets.get("socket_fx_r").copied().unwrap_or(v3(0.32, 0.45, -0.98));

        let mut draws = 0usize;
        let mut tris_acc = 0usize;
        let shader = self.shader;
        let mut draw_raw = |mesh: ffi::Mesh, tris: usize, tex: Texture2D, tint: Color, mat: M4| {
            unsafe {
                let mut m: Material = ffi::LoadMaterialDefault();
                m.shader = shader;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = tex;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = tint;
                ffi::DrawMesh(mesh, m, mat.to_rl());
                ffi::MemFree(m.maps.cast());
            }
            draws += 1;
            tris_acc += tris;
        };

        if let Some((mesh, tris)) = paint_mesh {
            draw_raw(mesh, tris, white, paint_col, world);
        }
        if let Some((mesh, tris)) = trim_mesh {
            let trim_tint = if is_ghost { rgb(0x7DD3FC) } else { rgb(0xFFFFFF) };
            draw_raw(mesh, tris, white, trim_tint, world);
        }
        if !is_ghost && !decals.is_empty() {
            unsafe { ffi::rlDisableBackfaceCulling() };
            for (mesh, tris, tex) in decals {
                draw_raw(mesh, tris, tex, rgb(0xFFFFFF), world);
            }
            unsafe { ffi::rlEnableBackfaceCulling() };
        }
        for (pivot, mesh, tris, is_front) in wheels {
            let mut wm = world.mul(M4::translate(pivot));
            if is_front {
                wm = wm.mul(M4::rot_y(steer_visual));
            }
            wm = wm.mul(M4::rot_x(wheel_spin));
            let wtint = if is_ghost { rgb(0x38BDF8) } else { rgb(0xFFFFFF) };
            draw_raw(mesh, tris, white, wtint, wm);
        }

        // Cute PopKart Driver sitting at socket_driver, leaning into drifts!
        if let Some(drv) = &self.driver {
            let lean = -(steer_visual * 0.25 + slip_angle * 0.28);
            let dm = world
                .mul(M4::translate(s_driver - v3(0.0, 0.14, 0.0)))
                .mul(M4::rot_z(lean))
                .mul(M4::scale(v3(0.76, 0.76, 0.76)));
            draw_raw(drv.mesh, drv.tris, white, if is_ghost { rgb(0x7DD3FC) } else { rgb(0xFFFFFF) }, dm);
        }

        // Modular Upgrade Parts visible on sockets when upgraded (Lv2+)!
        if !is_ghost {
            let slot_sockets = [
                ("engine", upgrades[0], s_engine, false),
                ("nitro", upgrades[2], s_exhaust, false),
                ("wing", upgrades[3], s_wing, true),
            ];
            for (slot_key, lv, sp, is_wing) in slot_sockets {
                if lv >= 2 {
                    if let Some(pdef) = reg.part_for_slot(slot_key, lv) {
                        if let Some(pmesh) = self.parts.get(&pdef.id) {
                            let mut pm = world.mul(M4::translate(sp));
                            if is_wing && drs_open {
                                pm = pm.mul(M4::rot_x(-0.35));
                            }
                            pm = pm.mul(M4::scale(v3(0.78, 0.78, 0.78)));
                            draw_raw(pmesh.mesh, pmesh.tris, white, rgb(0xFFFFFF), pm);
                        }
                    }
                }
            }

            // Nitro / Mini-Boost Exhaust Flame Cones (compact, crisp arcade flames!)
            if boost_glow > 0.05 {
                self.set_f32(self.locs.emissive, 0.95);
                let fc = parse_hex_color(flame_hex);
                let sc = 0.42 + boost_glow * 0.52;
                for sp in [s_fx_l, s_fx_r] {
                    let fm = world
                        .mul(M4::translate(sp))
                        .mul(M4::scale(v3(sc * 0.55, sc * 0.55, sc * 0.85)));
                    draw_raw(self.cone_mesh.mesh, self.cone_mesh.tris, white, fc, fm);
                }
                self.set_f32(self.locs.emissive, 0.0);
            }
        }
        self.last_draws += draws;
        self.last_tris += tris_acc;
        self.set_f32(self.locs.alpha_scale, 1.0);
        self.set_f32(self.locs.rim_amt, 0.0);
    }

    pub fn begin_handheld_fbo(&self) -> bool {
        if let Some(rt) = self.fbo {
            unsafe {
                ffi::BeginTextureMode(rt);
            }
            return true;
        }
        false
    }

    pub fn end_handheld_fbo(&self) {
        if self.fbo.is_some() {
            unsafe {
                ffi::EndTextureMode();
            }
        }
    }

    pub fn blit_handheld_fbo(&self, sw: f32, sh: f32) {
        let Some(rt) = self.fbo else { return };
        unsafe {
            ffi::rlDrawRenderBatchActive();
            ffi::rlDisableColorBlend();
            let src = ffi::Rectangle {
                x: 0.0,
                y: 0.0,
                width: rt.texture.width as f32,
                height: -(rt.texture.height as f32),
            };
            let dst = ffi::Rectangle { x: 0.0, y: 0.0, width: sw, height: sh };
            ffi::DrawTexturePro(rt.texture, src, dst, ffi::Vector2 { x: 0.0, y: 0.0 }, 0.0, rgb(0xFFFFFF));
            ffi::rlDrawRenderBatchActive();
            ffi::rlEnableColorBlend();
        }
    }

    pub fn sky_clear_color(&self) -> Color {
        self.baked.as_ref().map(|b| b.sky_horizon).unwrap_or(rgb(0x9FD5F8))
    }

    /// Renders full 3D street racing scene (sky backdrop, road, batched buildings, checkpoints, coins, racers, particles).
    pub fn draw_race_3d(&mut self, reg: &Registry, sim: &RaceSession, time_s: f32) {
        self.last_draws = 0;
        self.last_tris = 0;
        self.ensure_track_baked(reg, &sim.track_def, &sim.track);

        let p = sim.player();
        let fwd = v3(p.heading.sin(), 0.0, p.heading.cos());
        let desired_cam = p.pos - fwd * 6.4 + v3(0.0, 2.85, 0.0);
        let desired_tgt = p.pos + fwd * 8.5 + v3(0.0, 0.95, 0.0);
        if !self.cam_initialized || (desired_cam - self.cam_pos).len() > 28.0 {
            self.cam_pos = desired_cam;
            self.cam_target = desired_tgt;
            self.cam_initialized = true;
        } else {
            self.cam_pos = self.cam_pos.lerp(desired_cam, 0.18);
            self.cam_target = self.cam_target.lerp(desired_tgt, 0.24);
        }

        let shake = sim.cam_shake;
        let shake_v = if shake > 0.01 {
            v3((time_s * 43.0).sin() * shake * 0.22, (time_s * 57.0).cos() * shake * 0.16, 0.0)
        } else {
            V3::ZERO
        };

        let camera = Camera3D {
            position: (self.cam_pos + shake_v).to_rl(),
            target: self.cam_target.to_rl(),
            up: Vector3 { x: 0.0, y: 1.0, z: 0.0 },
            fovy: 56.0 + sim.fov_kick,
            projection: ffi::CameraProjection::CAMERA_PERSPECTIVE as i32,
        };

        let fog_col = self.baked.as_ref().map(|b| b.fog_color).unwrap_or(rgb(0xC2DFF5));
        self.set_lighting(self.cam_pos, fog_col, 95.0, 290.0);

        unsafe { ffi::BeginMode3D(camera) };

        // 1. Static Ground, Road, Props & 40m City Chunks
        let white = self.white_tex.tex;
        if let Some(baked) = &self.baked {
            let ground = baked.ground_mesh.as_ref().map(|g| (g.mesh, g.tris));
            let road = baked.road_mesh.as_ref().map(|g| (g.mesh, g.tris));
            let props = baked.props_mesh.as_ref().map(|g| (g.mesh, g.tris));
            let pal = baked.palette_tex.as_ref().map(|t| t.tex).unwrap_or(white);
            let chunks: Vec<(V3, ffi::Mesh, usize)> = baked
                .building_chunks
                .iter()
                .map(|(c, g)| (*c, g.mesh, g.tris))
                .collect();

            let mut draw_static = |mesh: ffi::Mesh, tris: usize, tex: Texture2D| {
                unsafe {
                    let mut m: Material = ffi::LoadMaterialDefault();
                    m.shader = self.shader;
                    (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = tex;
                    (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = rgb(0xFFFFFF);
                    ffi::DrawMesh(mesh, m, M4::IDENTITY.to_rl());
                    ffi::MemFree(m.maps.cast());
                }
                self.last_draws += 1;
                self.last_tris += tris;
            };

            if let Some((m, t)) = ground { draw_static(m, t, white); }
            if let Some((m, t)) = road { draw_static(m, t, white); }
            if let Some((m, t)) = props { draw_static(m, t, white); }
            let chunk_cull_sq = if HANDHELD_FBO { 210.0 * 210.0 } else { 340.0 * 340.0 };
            for (center, m, t) in chunks {
                if center.xz_dist_sq(self.cam_pos) < chunk_cull_sq {
                    draw_static(m, t, pal);
                }
            }
        }

        // 2. Checkpoint Hot Gate Arches
        let next_gate = sim.next_gate_idx % sim.track.gates.len().max(1);
        let gate_mesh = self.gate_mesh.mesh;
        let gate_tris = self.gate_mesh.tris;
        for (gi, gate) in sim.track.gates.iter().enumerate() {
            if gate.pos.xz_dist_sq(self.cam_pos) > 190.0 * 190.0 {
                continue;
            }
            let active = gi == next_gate && sim.effective_mode() == crate::economy::RaceMode::CheckpointRush;
            let gyaw = gate.fwd.x.atan2(gate.fwd.z);
            let gm = M4::translate(gate.pos).mul(M4::rot_y(gyaw));
            self.set_f32(self.locs.emissive, if active { 0.55 } else { 0.12 });
            let tint = if active { rgb(0x34D399) } else { rgb(0xFACC15) };
            unsafe {
                let mut m: Material = ffi::LoadMaterialDefault();
                m.shader = self.shader;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = white;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = tint;
                ffi::DrawMesh(gate_mesh, m, gm.to_rl());
                ffi::MemFree(m.maps.cast());
            }
            self.last_draws += 1;
            self.last_tris += gate_tris;
        }
        self.set_f32(self.locs.emissive, 0.0);

        // 3. Spinning Gold Apex Coins (distance culled <= 95m)
        let coin_mesh = self.coin_mesh.mesh;
        let coin_tris = self.coin_mesh.tris;
        self.set_f32(self.locs.emissive, 0.35);
        let coin_cull_sq = if HANDHELD_FBO { 60.0 * 60.0 } else { 95.0 * 95.0 };
        for (ci, coin) in sim.track.coins.iter().enumerate() {
            if sim.coin_taken[ci] || coin.pos.xz_dist_sq(self.cam_pos) > coin_cull_sq {
                continue;
            }
            let bob = (time_s * 3.8 + ci as f32).sin() * 0.14;
            let sc = if coin.big { 1.35 } else { 1.0 };
            let cm = M4::translate(coin.pos + v3(0.0, bob, 0.0))
                .mul(M4::rot_y(time_s * 2.8 + ci as f32 * 0.6))
                .mul(M4::scale(v3(sc, sc, sc)));
            unsafe {
                let mut m: Material = ffi::LoadMaterialDefault();
                m.shader = self.shader;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = white;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = if coin.big { rgb(0xFDE047) } else { rgb(0xFBBF24) };
                ffi::DrawMesh(coin_mesh, m, cm.to_rl());
                ffi::MemFree(m.maps.cast());
            }
            self.last_draws += 1;
            self.last_tris += coin_tris;
        }
        self.set_f32(self.locs.emissive, 0.0);

        // 4. Racers (Player, AI, and translucent PB Ghost)
        for r in &sim.racers {
            if r.eliminated {
                continue;
            }
            if r.pos.xz_dist_sq(self.cam_pos) > 180.0 * 180.0 {
                continue;
            }
            let world = M4::translate(r.pos)
                .mul(M4::rot_y(r.visual_yaw))
                .mul(M4::rot_z(r.roll));
            let glow = if r.nitro_active_t > 0.0 {
                1.0
            } else if r.mini_boost_t > 0.0 || r.pad_boost_t > 0.0 {
                0.65
            } else {
                0.0
            };
            self.draw_kart_instance(
                reg,
                &r.vehicle_id,
                &r.paint_hex,
                &r.flame_hex,
                r.upgrade_levels,
                r.clunker,
                world,
                r.wheel_spin,
                r.steer_visual,
                r.slip_angle,
                glow,
                r.drs_active,
                r.style == AiStyle::Ghost,
            );
        }

        // 5. Particles (crisp small arcade sparks, smoke, & Clunker white engine puffs!)
        let cube_mesh = self.cube_mesh.mesh;
        let cube_tris = self.cube_mesh.tris;
        self.set_f32(self.locs.emissive, 0.55);
        for pt in &sim.particles {
            let k = (pt.life / pt.max_life).clamp(0.0, 1.0);
            let sc = pt.size * (0.28 + k * 0.42);
            let col = match pt.kind {
                ParticleKind::Spark => rgb(0x38BDF8),
                ParticleKind::DriftSmoke => rgb(0xE2E8F0),
                ParticleKind::ClunkerSmoke => rgb(0xCBD5E1),
                ParticleKind::NitroFlame => parse_hex_color(&sim.player().flame_hex),
                ParticleKind::CoinBurst => rgb(0xFACC15),
            };
            self.set_f32(self.locs.alpha_scale, k * 0.75);
            let pm = M4::translate(pt.pos)
                .mul(M4::rot_y(time_s * 6.0 + pt.pos.x))
                .mul(M4::scale(v3(sc, sc, sc)));
            unsafe {
                let mut m: Material = ffi::LoadMaterialDefault();
                m.shader = self.shader;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = white;
                (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = col;
                ffi::DrawMesh(cube_mesh, m, pm.to_rl());
                ffi::MemFree(m.maps.cast());
            }
            self.last_draws += 1;
            self.last_tris += cube_tris;
        }
        self.set_f32(self.locs.alpha_scale, 1.0);
        self.set_f32(self.locs.emissive, 0.0);

        unsafe { ffi::EndMode3D() };
    }

    /// Renders the 3D Showroom Turntable (used by Title Hub & Garage Workshop!)
    /// featuring the active Blender kart + Shanghai Lujiazui skyline backdrop.
    pub fn draw_showroom_3d(
        &mut self,
        reg: &Registry,
        kart: &KartInstance,
        orbit_yaw: f32,
        time_s: f32,
        frame_right: bool,
    ) {
        self.last_draws = 0;
        self.last_tris = 0;
        // Ensure Shanghai skyline kit is baked ONCE for atmospheric backdrop
        if self.baked.is_none() {
            let sh = reg.track("shanghai_bund");
            let geom = TrackGeom::build(sh, reg.kit(&sh.kit));
            self.ensure_track_baked(reg, sh, &geom);
        }

        // Shift camera target so kart sits unobstructed beside UI cards & above Garage stat bars!
        let (offset_x, cam_y, tgt_y) = if frame_right {
            (-1.15, 2.00, 0.65)
        } else {
            (1.05, 1.85, 0.36)
        };
        let cam = v3(offset_x, cam_y, 5.25);
        let tgt = v3(offset_x * 0.92, tgt_y, 0.0);
        let camera = Camera3D {
            position: cam.to_rl(),
            target: tgt.to_rl(),
            up: Vector3 { x: 0.0, y: 1.0, z: 0.0 },
            fovy: 39.0,
            projection: ffi::CameraProjection::CAMERA_PERSPECTIVE as i32,
        };
        self.set_lighting(cam, rgb(0xA8D6F5), 55.0, 220.0);

        unsafe { ffi::BeginMode3D(camera) };
        let white = self.white_tex.tex;

        // Showroom rotating podium
        let pod_m = M4::rot_y(orbit_yaw * 0.25);
        let pod_mesh = self.podium_mesh.mesh;
        let pod_tris = self.podium_mesh.tris;
        unsafe {
            let mut m: Material = ffi::LoadMaterialDefault();
            m.shader = self.shader;
            (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = white;
            (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = rgb(0xFFFFFF);
            ffi::DrawMesh(pod_mesh, m, pod_m.to_rl());
            ffi::MemFree(m.maps.cast());
        }
        self.last_draws += 1;
        self.last_tris += pod_tris;

        // Distant Shanghai Skyline silhouettes cleanly positioned behind the podium
        if let Some(baked) = &self.baked {
            let pal = baked.palette_tex.as_ref().map(|t| t.tex).unwrap_or(white);
            if let Some((_, g)) = baked.building_chunks.last() {
                let sx = if frame_right { -22.0 } else { -48.0 };
                let sky_m = M4::translate(v3(sx, -3.0, -108.0)).mul(M4::scale(v3(0.42, 0.42, 0.42)));
                unsafe {
                    let mut m: Material = ffi::LoadMaterialDefault();
                    m.shader = self.shader;
                    (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = pal;
                    (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = rgb(0xFFFFFF);
                    ffi::DrawMesh(g.mesh, m, sky_m.to_rl());
                    ffi::MemFree(m.maps.cast());
                }
                self.last_draws += 1;
                self.last_tris += g.tris;
            }
        }

        // Showcase Kart on turntable!
        let kart_world = M4::translate(v3(0.0, 0.02, 0.0)).mul(M4::rot_y(orbit_yaw));
        self.draw_kart_instance(
            reg,
            &kart.vehicle_id,
            &kart.paint,
            &kart.flame,
            [kart.upgrades.engine, kart.upgrades.wheels, kart.upgrades.nitro, kart.upgrades.ecu],
            kart.clunker,
            kart_world,
            time_s * 1.6,
            (time_s * 0.9).sin() * 0.25,
            0.0,
            if !kart.clunker { 0.45 + 0.2 * (time_s * 6.0).sin() } else { 0.0 },
            false,
            false,
        );

        // If Clunker, draw curling white smoke puffs rising from the engine bay on the turntable!
        if kart.clunker {
            let cube = self.cube_mesh.mesh;
            let ctris = self.cube_mesh.tris;
            for k in 0..5 {
                let phase = (time_s * 0.8 + k as f32 * 0.2).fract();
                let pos = v3(
                    (phase * 4.0 + k as f32).sin() * 0.22,
                    0.85 + phase * 1.4,
                    -0.35 + (phase * 3.0).cos() * 0.15,
                );
                let sc = 0.18 + phase * 0.34;
                self.set_f32(self.locs.alpha_scale, (1.0 - phase) * 0.65);
                let pm = M4::translate(pos).mul(M4::scale(v3(sc, sc, sc)));
                unsafe {
                    let mut m: Material = ffi::LoadMaterialDefault();
                    m.shader = self.shader;
                    (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).texture = white;
                    (*m.maps.add(ffi::MaterialMapIndex::MATERIAL_MAP_ALBEDO as usize)).color = rgb(0xE2E8F0);
                    ffi::DrawMesh(cube, m, pm.to_rl());
                    ffi::MemFree(m.maps.cast());
                }
                self.last_draws += 1;
                self.last_tris += ctris;
            }
            self.set_f32(self.locs.alpha_scale, 1.0);
        }

        unsafe { ffi::EndMode3D() };
    }
}

impl Drop for Renderer3D {
    fn drop(&mut self) {
        if let Some(rt) = self.fbo.take() {
            unsafe { ffi::UnloadRenderTexture(rt) };
        }
        unsafe { ffi::UnloadShader(self.shader) };
    }
}
