//! High-craft PopKart / Mario Kart style 3D renderer with:
//! - Fixed GLSL 330 / GLSL ES 3.00 (`precision` before `out`) / GLSL ES 1.00 shaders
//! - Direct `rlgl` VAO + uniform binding (zero `ffi::DrawMesh` / `LoadMaterialDefault` overhead)
//! - Explicit `rlViewport` + `M4::perspective` / `M4::look_at` (pixel-exact on macOS HiDPI & 448x336 FBO)
//! - Textured `road.png` asphalt + curbs, Bund sidewalks, 512x512 facade-mapped Shanghai buildings,
//!   drifting tire skidmarks, sleek spark streaks, layered translucent Nitro flames, and 60 FPS handheld LOD.

use crate::economy::{KartInstance, RaceMode};
use crate::glb::{
    load_static_cpu_glb, load_texture_file, load_texture_repeat, load_vehicle_glb, CpuMesh, GpuMesh, OwnedTexture,
    VehicleModel,
};
use crate::m3::{color_f32, parse_hex_color, rgb, v3, wrap_angle, M4, V3};
use crate::registry::{Registry, TrackDef};
use crate::sim::{grid_lat, grid_s, AiStyle, ParticleKind, RaceSession, Racer};
use crate::track::TrackGeom;
use raylib_sys::{self as ffi, Color, RenderTexture2D, Shader, Texture2D};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::CString;

const GLES: bool = cfg!(any(feature = "gizlet-os", target_os = "emscripten"));
const MAX_SKIDS: usize = 96;
const SHADOW_POINTS: usize = 10;
/// Length of track per roadside-prop batch.
const PROP_CHUNK_M: f32 = 40.0;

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
    float lit = smoothstep(-0.12, 0.14, ndl) * 0.56 + smoothstep(0.30, 0.56, ndl) * 0.44;
    vec3 light = mix(shadeCol, sunCol, lit) + skyCol * (0.45 + 0.55 * max(n.y, -0.2));
    vLight = light + vec3(emissive);
    if (rimAmt > 0.0) {
        vec3 viewD = normalize(camPos - wPos);
        float rr = 1.0 - max(dot(n, viewD), 0.0);
        vRim = vec3(1.0, 0.97, 0.88) * smoothstep(0.52, 0.80, rr) * rimAmt * (0.45 + 0.55 * lit);
    } else {
        vRim = vec3(0.0);
    }
    float dist = length(camPos - wPos);
    vFog = clamp((dist - fogStart) / max(fogEnd - fogStart, 1.0), 0.0, 0.78);
    gl_Position = mvp * vec4(vertexPosition, 1.0);
}
"#;

const FS_BODY: &str = r#"
varying vec2 vUV;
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
    vec3 rolled = lit / (vec3(1.0) + max(lit - vec3(0.92), vec3(0.0)) * 0.45);
    vec3 outCol = mix(rolled, fogCol, vFog);
    FRAG = vec4(outCol, tex.a * vCol.a * alphaScale);
}
"#;

fn compile_shader() -> Shader {
    let es3 = unsafe { ffi::rlGetVersion() } == ffi::rlGlVersion::RL_OPENGL_ES_30 as i32;
    let vs_head = match (GLES, es3) {
        (true, false) => "#version 100\n",
        (true, true) => "#version 300 es\nprecision highp float;\n#define attribute in\n#define varying out\n#define texture2D texture\n",
        (false, _) => "#version 330\n#define attribute in\n#define varying out\n#define texture2D texture\n",
    };
    // CRITICAL FOR MALI-G31 / GLES 3.00: precision declaration MUST appear BEFORE `out vec4 fragOut;`!
    let fs_head = match (GLES, es3) {
        (true, false) => concat!(
            "#version 100\n",
            "#ifdef GL_FRAGMENT_PRECISION_HIGH\nprecision highp float;\n#else\nprecision mediump float;\n#endif\n",
            "#define FRAG gl_FragColor\n"
        ),
        (true, true) => concat!(
            "#version 300 es\n",
            "precision mediump float;\n",
            "#define varying in\n",
            "#define texture2D texture\n",
            "out vec4 fragOut;\n",
            "#define FRAG fragOut\n"
        ),
        (false, _) => concat!(
            "#version 330\n",
            "#define varying in\n",
            "#define texture2D texture\n",
            "out vec4 fragOut;\n",
            "#define FRAG fragOut\n"
        ),
    };
    let vs = CString::new(format!("{vs_head}{VS_BODY}")).unwrap();
    let fs = CString::new(format!("{fs_head}{FS_BODY}")).unwrap();
    let sh = unsafe { ffi::LoadShaderFromMemory(vs.as_ptr(), fs.as_ptr()) };
    if sh.id == unsafe { ffi::rlGetShaderIdDefault() } {
        eprintln!("citycart: CRITICAL shader compile fallback to default!");
    }
    sh
}

struct ShaderLocs {
    mvp: i32,
    mat_model: i32,
    col_diffuse: i32,
    tex0: i32,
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
            mvp: loc("mvp"),
            mat_model: loc("matModel"),
            col_diffuse: loc("colDiffuse"),
            tex0: loc("texture0"),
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
    city_gp: bool,
    pub road_mesh: Option<GpuMesh>,
    pub road_tex: Option<OwnedTexture>,
    pub ground_mesh: Option<GpuMesh>,
    /// Roadside props cut into PROP_CHUNK_M stretches so far ones can be culled.
    props_chunks: Vec<(Bounds, GpuMesh)>,
    /// Buildings and props share a draw per stretch. Landmarks retain a longer sightline.
    building_chunks: Vec<(Bounds, GpuMesh, bool)>,
    pub palette_tex: Option<OwnedTexture>,
    pub sky_top: Color,
    pub sky_horizon: Color,
    pub fog_color: Color,
}

#[derive(Clone, Copy)]
struct Bounds {
    center: V3,
    half: V3,
}

impl Bounds {
    fn of(mesh: &CpuMesh) -> Self {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for pos in &mesh.positions {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(pos[axis]);
                hi[axis] = hi[axis].max(pos[axis]);
            }
        }
        let lo = v3(lo[0], lo[1], lo[2]);
        let hi = v3(hi[0], hi[1], hi[2]);
        Self {
            center: (lo + hi) * 0.5,
            half: (hi - lo) * 0.5,
        }
    }
}

struct RaceView {
    eye: V3,
    planes: [V3; 4],
}

impl RaceView {
    fn new(eye: V3, target: V3, fovy: f32, aspect: f32) -> Self {
        let fwd = (target - eye).norm();
        let right = fwd.cross(V3::UP).norm();
        let up = right.cross(fwd);
        let vertical = (0.5 * fovy.to_radians()).tan();
        let horizontal = fwd * (vertical * aspect);
        let vertical = fwd * vertical;
        Self {
            eye,
            planes: [horizontal + right, horizontal - right, vertical + up, vertical - up],
        }
    }

    fn sees(&self, bounds: Bounds, reach: f32) -> bool {
        let d = bounds.center - self.eye;
        let h = bounds.half;
        let dx = (d.x.abs() - h.x).max(0.0);
        let dz = (d.z.abs() - h.z).max(0.0);
        dx * dx + dz * dz <= reach * reach
            && self.planes.iter().all(|p| {
                let radius = p.x.abs() * h.x + p.y.abs() * h.y + p.z.abs() * h.z;
                p.dot(d) >= -radius
            })
    }
}

#[derive(Clone, Copy)]
struct SkidMark {
    a: V3,
    b: V3,
    right: V3,
    alpha: f32,
}

pub struct Renderer3D {
    shader: Shader,
    locs: ShaderLocs,
    white_tex: OwnedTexture,
    pub handheld_mode: bool,
    pub vehicles: HashMap<String, VehicleModel>,
    /// Handheld rival LOD (`ai_glb`), when a vehicle ships one.
    pub ai_vehicles: HashMap<String, VehicleModel>,
    pub driver: Option<GpuMesh>,
    pub parts: HashMap<String, GpuMesh>,
    building_cpu: HashMap<String, HashMap<String, CpuMesh>>,
    cone_mesh: GpuMesh,
    coin_mesh: GpuMesh,
    gate_mesh: GpuMesh,
    shadow_mesh: GpuMesh,
    shadow_ring: [V3; SHADOW_POINTS],
    plaza_mesh: GpuMesh,
    showroom_skyline: Option<GpuMesh>,
    baked: Option<BakedTrack3D>,
    fbo: Option<RenderTexture2D>,

    // Active direct-rlgl draw state cache
    cur_vp: M4,
    bound_vao: u32,
    bound_tex: u32,

    // Chase camera and tire marks
    pub cam_pos: V3,
    pub cam_target: V3,
    pub cam_yaw: f32,
    pub cam_initialized: bool,
    cam_last_time: f32,
    skids: VecDeque<SkidMark>,
    last_skid_l: Option<V3>,
    last_skid_r: Option<V3>,

    pub last_draws: usize,
    pub last_tris: usize,
}

fn push_quad_uv(m: &mut CpuMesh, a: V3, b: V3, c: V3, d: V3, n: V3, uvs: [[f32; 2]; 4], col: [u8; 4]) {
    let base = m.positions.len() as u16;
    for (p, uv) in [a, b, c, d].into_iter().zip(uvs) {
        m.positions.push([p.x, p.y, p.z]);
        m.normals.push([n.x, n.y, n.z]);
        m.texcoords.push(uv);
        m.colors.push(col);
    }
    m.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn push_quad(m: &mut CpuMesh, a: V3, b: V3, c: V3, d: V3, n: V3, col: [u8; 4]) {
    push_quad_uv(m, a, b, c, d, n, [[0.5, 0.5]; 4], col);
}

fn push_box(m: &mut CpuMesh, center: V3, half: V3, col: [u8; 4]) {
    let (x0, x1) = (center.x - half.x, center.x + half.x);
    let (y0, y1) = (center.y - half.y, center.y + half.y);
    let (z0, z1) = (center.z - half.z, center.z + half.z);
    push_quad(
        m,
        v3(x0, y1, z0),
        v3(x0, y1, z1),
        v3(x1, y1, z1),
        v3(x1, y1, z0),
        v3(0.0, 1.0, 0.0),
        col,
    );
    push_quad(
        m,
        v3(x0, y0, z1),
        v3(x0, y0, z0),
        v3(x1, y0, z0),
        v3(x1, y0, z1),
        v3(0.0, -1.0, 0.0),
        col,
    );
    push_quad(
        m,
        v3(x0, y0, z1),
        v3(x1, y0, z1),
        v3(x1, y1, z1),
        v3(x0, y1, z1),
        v3(0.0, 0.0, 1.0),
        col,
    );
    push_quad(
        m,
        v3(x1, y0, z0),
        v3(x0, y0, z0),
        v3(x0, y1, z0),
        v3(x1, y1, z0),
        v3(0.0, 0.0, -1.0),
        col,
    );
    push_quad(
        m,
        v3(x1, y0, z1),
        v3(x1, y0, z0),
        v3(x1, y1, z0),
        v3(x1, y1, z1),
        v3(1.0, 0.0, 0.0),
        col,
    );
    push_quad(
        m,
        v3(x0, y0, z0),
        v3(x0, y0, z1),
        v3(x0, y1, z1),
        v3(x0, y1, z0),
        v3(-1.0, 0.0, 0.0),
        col,
    );
}

fn push_corner_board(mesh: &mut CpuMesh, pole: V3, right: V3, up: V3, face: V3, turn: f32) {
    let panel = pole + up * 1.38;
    let local = |x, y| panel + right * x + up * y;
    push_quad(
        mesh,
        local(-0.07, -1.38),
        local(0.07, -1.38),
        local(0.07, -0.34),
        local(-0.07, -0.34),
        face,
        [117, 124, 135, 255],
    );
    push_quad(
        mesh,
        local(-1.48, -0.45),
        local(1.48, -0.45),
        local(1.48, 0.45),
        local(-1.48, 0.45),
        face,
        [38, 47, 62, 255],
    );
    for x in [-0.90, 0.0, 0.90] {
        for stroke in [
            [(-0.35, -0.33), (-0.11, -0.33), (0.39, 0.0), (0.15, 0.0)],
            [(0.15, 0.0), (0.39, 0.0), (-0.11, 0.33), (-0.35, 0.33)],
        ] {
            let mut quad = stroke.map(|(dx, y)| local(x + dx * turn, y) + face * 0.025);
            if turn < 0.0 {
                quad.reverse();
            }
            push_quad(mesh, quad[0], quad[1], quad[2], quad[3], face, [247, 184, 73, 255]);
        }
    }
}

fn push_road_marking(
    mesh: &mut CpuMesh,
    track: &TrackGeom,
    s: f32,
    lateral: f32,
    shape: [(f32, f32); 4],
    height: f32,
    color: [u8; 4],
) {
    let points = shape.map(|(x, z)| {
        let seg = track.sample(s + z);
        seg.pos + seg.right * (lateral + x) + seg.up * height
    });
    push_quad(
        mesh,
        points[0],
        points[1],
        points[2],
        points[3],
        track.sample(s).up,
        color,
    );
}

fn make_flame_cone() -> GpuMesh {
    let mut m = CpuMesh::default();
    let segs = 10usize;
    let tip = v3(0.0, 0.0, -1.25);
    for i in 0..segs {
        let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / segs as f32;
        let p0 = v3(a0.cos() * 0.19, a0.sin() * 0.19, 0.0);
        let p1 = v3(a1.cos() * 0.19, a1.sin() * 0.19, 0.0);
        let base = m.positions.len() as u16;
        for (p, col) in [
            (p0, [255, 255, 255, 255]),
            (p1, [255, 255, 255, 255]),
            (tip, [255, 255, 255, 40]),
        ] {
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.texcoords.push([0.5, 0.5]);
            m.colors.push(col);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    m.upload().unwrap()
}

fn make_coin_mesh() -> GpuMesh {
    let mut m = CpuMesh::default();
    let segs = 12usize;
    let r = 0.50;
    let th = 0.12;
    for i in 0..segs {
        let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / segs as f32;
        let (x0, y0) = (a0.cos() * r, a0.sin() * r);
        let (x1, y1) = (a1.cos() * r, a1.sin() * r);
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
            m.colors.push([255, 214, 48, 255]);
        }
        m.indices
            .extend_from_slice(&[base, base + 1, base + 2, base + 3, base + 4, base + 5]);
        let nr = v3((x0 + x1) * 0.5, (y0 + y1) * 0.5, 0.0).norm();
        push_quad(
            &mut m,
            v3(x0, y0, -th),
            v3(x1, y1, -th),
            v3(x1, y1, th),
            v3(x0, y0, th),
            nr,
            [240, 168, 12, 255],
        );
    }
    m.upload().unwrap()
}

fn make_gate_arch_mesh() -> GpuMesh {
    let mut m = CpuMesh::default();
    let hw = 8.4;
    let h = 6.2;
    push_box(
        &mut m,
        v3(-hw, h * 0.5, 0.0),
        v3(0.55, h * 0.5, 0.55),
        [36, 48, 68, 255],
    );
    push_box(&mut m, v3(hw, h * 0.5, 0.0), v3(0.55, h * 0.5, 0.55), [36, 48, 68, 255]);
    push_box(&mut m, v3(0.0, h, 0.0), v3(hw + 0.7, 0.65, 0.65), [255, 255, 255, 255]);
    push_box(
        &mut m,
        v3(0.0, h + 0.55, 0.0),
        v3(hw + 0.4, 0.22, 0.75),
        [255, 214, 42, 255],
    );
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
            v3(0.0, 0.04, 0.0),
            v3(a1.cos() * 0.96, 0.04, a1.sin() * 1.28),
            v3(a0.cos() * 0.96, 0.04, a0.sin() * 1.28),
        ] {
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.texcoords.push([0.5, 0.5]);
            m.colors.push([18, 26, 42, 165]);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    m.upload().unwrap()
}

fn road_pose(track: &TrackGeom, racer: &Racer) -> M4 {
    let segment = track.sample(racer.s);
    let delta = racer.pos - segment.pos;
    let n = segment.up;
    let y = n.y.max(0.5);
    let pos = v3(
        racer.pos.x,
        segment.pos.y - (delta.x * n.x + delta.z * n.z) / y,
        racer.pos.z,
    );
    let (sin, cos) = racer.visual_yaw.sin_cos();
    let pitch = ((n.x * sin + n.z * cos) / y).atan();
    let roll = ((n.z * sin - n.x * cos) / y).atan();
    M4::translate(pos)
        .mul(M4::rot_y(racer.visual_yaw))
        .mul(M4::rot_x(pitch))
        .mul(M4::rot_z(roll))
}

/// Waterfront garage turntable with an inlaid band around the presentation pad.
fn make_showroom_plaza() -> GpuMesh {
    let mut m = CpuMesh::default();
    let segs = 32usize;
    let r = 2.45;
    let h = 0.22;
    for i in 0..segs {
        let a0 = i as f32 * std::f32::consts::TAU / segs as f32;
        let a1 = (i + 1) as f32 * std::f32::consts::TAU / segs as f32;
        let (x0, z0) = (a0.cos() * r, a0.sin() * r);
        let (x1, z1) = (a1.cos() * r, a1.sin() * r);
        // Glossy slate racing turntable top
        let base = m.positions.len() as u16;
        for (p, col) in [
            (v3(0.0, 0.0, 0.0), [72, 82, 98, 255]),
            (v3(x1, 0.0, z1), [56, 66, 82, 255]),
            (v3(x0, 0.0, z0), [56, 66, 82, 255]),
        ] {
            m.positions.push([p.x, p.y, p.z]);
            m.normals.push([0.0, 1.0, 0.0]);
            m.texcoords.push([0.5, 0.5]);
            m.colors.push(col);
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
        let nr = v3(x0 + x1, 0.0, z0 + z1).norm();
        let band = if i % 8 < 2 {
            [211, 143, 88, 255]
        } else {
            [93, 108, 122, 255]
        };
        push_quad(
            &mut m,
            v3(x1, -h, z1),
            v3(x0, -h, z0),
            v3(x0, 0.0, z0),
            v3(x1, 0.0, z1),
            nr,
            [53, 58, 67, 255],
        );
        let outer = (r + 0.13) / r;
        push_quad(
            &mut m,
            v3(x0, 0.004, z0),
            v3(x1, 0.004, z1),
            v3(x1 * outer, 0.004, z1 * outer),
            v3(x0 * outer, 0.004, z0 * outer),
            V3::UP,
            band,
        );
    }
    // Warm sunlit Bund sandstone plaza deck (rich contrast against white/yellow karts!)
    push_box(&mut m, v3(0.0, -0.52, 2.0), v3(18.0, 0.30, 12.0), [182, 172, 152, 255]);
    // Bund balustrade wall behind plaza
    push_box(&mut m, v3(0.0, 0.12, -7.8), v3(18.0, 0.50, 0.55), [212, 202, 184, 255]);
    push_box(&mut m, v3(0.0, 0.44, -7.8), v3(18.2, 0.14, 0.72), [235, 228, 212, 255]);
    // Extra vertices give the water an even fog falloff across the visible river.
    for (z0, z1, tint) in [
        (-58.0, -36.0, [85, 138, 155, 255]),
        (-36.0, -20.0, [78, 135, 151, 255]),
        (-20.0, -7.3, [72, 128, 145, 255]),
    ] {
        for x in [-96.0, -64.0, -32.0, 0.0, 32.0, 64.0] {
            push_quad(
                &mut m,
                v3(x, -1.8, z0),
                v3(x, -1.8, z1),
                v3(x + 32.0, -1.8, z1),
                v3(x + 32.0, -1.8, z0),
                V3::UP,
                tint,
            );
        }
    }
    push_box(&mut m, v3(0.0, -2.48, -92.0), v3(74.0, 0.8, 35.0), [132, 142, 130, 255]);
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
        let handheld_mode =
            cfg!(feature = "gizlet-os") || std::env::var("CITYCART_HANDHELD_SIM").is_ok_and(|v| v == "1");
        let shader = compile_shader();
        let locs = ShaderLocs::from(shader);
        let white_tex = make_white_tex();

        let mut vehicles = HashMap::new();
        for v in &reg.vehicles {
            let glb_name = if handheld_mode { &v.lite_glb } else { &v.body_glb };
            let path = v.dir.join(glb_name);
            let model = load_vehicle_glb(&path)?;
            vehicles.insert(v.id.clone(), model);
        }
        let mut ai_vehicles = HashMap::new();
        if handheld_mode {
            for v in &reg.vehicles {
                if let Some(ai) = &v.ai_glb {
                    match load_vehicle_glb(&v.dir.join(ai)) {
                        Ok(m) => {
                            ai_vehicles.insert(v.id.clone(), m);
                        }
                        Err(e) => eprintln!("citycart: {}: {e}", v.id),
                    }
                }
            }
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

        let fbo = if handheld_mode {
            let rt = unsafe { ffi::LoadRenderTexture(448, 336) };
            unsafe { ffi::SetTextureFilter(rt.texture, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32) };
            Some(rt)
        } else {
            None
        };

        // Build a dedicated panoramic Lujiazui + Oriental Pearl skyline cleanly positioned across the river!
        let mut sky_cpu = CpuMesh::default();
        if let Some(metro) = building_cpu.get("modern_metro") {
            let placements: [(&str, V3, f32, f32); 5] = [
                ("tower_pearl", v3(8.0, -1.68, -76.0), 0.3, 0.57),
                ("tower_glass_a", v3(-12.0, -1.68, -83.0), 0.5, 0.53),
                ("tower_glass_a", v3(24.0, -1.68, -81.0), -0.4, 0.48),
                ("street_low_a", v3(-26.0, -1.8, -58.0), 0.2, 0.72),
                ("street_low_b", v3(36.0, -1.8, -60.0), -0.3, 0.72),
            ];
            for (bid, pos, yaw, sc) in placements {
                if let Some(src) = metro.get(bid) {
                    let xf = M4::translate(pos).mul(M4::rot_y(yaw)).mul(M4::scale(v3(sc, sc, sc)));
                    sky_cpu.append_transformed(src, xf, None);
                }
            }
        }
        let showroom_skyline = sky_cpu.upload();

        Ok(Self {
            shader,
            locs,
            white_tex,
            handheld_mode,
            vehicles,
            ai_vehicles,
            driver,
            parts,
            building_cpu,
            cone_mesh: make_flame_cone(),
            coin_mesh: make_coin_mesh(),
            gate_mesh: make_gate_arch_mesh(),
            shadow_mesh: make_shadow_disc(),
            shadow_ring: std::array::from_fn(|i| {
                let theta = i as f32 * std::f32::consts::TAU / SHADOW_POINTS as f32;
                let (sin, cos) = theta.sin_cos();
                v3(cos * 1.22, 0.045, sin * 1.65)
            }),
            plaza_mesh: make_showroom_plaza(),
            showroom_skyline,
            baked: None,
            fbo,
            cur_vp: M4::IDENTITY,
            bound_vao: 0,
            bound_tex: 0,
            cam_pos: v3(0.0, 5.0, -8.0),
            cam_target: V3::ZERO,
            cam_yaw: 0.0,
            cam_initialized: false,
            cam_last_time: 0.0,
            skids: VecDeque::with_capacity(MAX_SKIDS),
            last_skid_l: None,
            last_skid_r: None,
            last_draws: 0,
            last_tris: 0,
        })
    }

    pub fn clear_skids(&mut self) {
        self.skids.clear();
        self.last_skid_l = None;
        self.last_skid_r = None;
    }

    /// Bakes textured `road.png` asphalt + curbs, Bund sidewalks, Pit Lane, DRS strips,
    /// corner chevrons, start/finish gantry, Huangpu River, and 40m batched facade-mapped city chunks.
    fn ensure_track_baked(&mut self, reg: &Registry, def: &TrackDef, track: &TrackGeom, city_gp: bool) {
        if self
            .baked
            .as_ref()
            .is_some_and(|b| b.track_id == track.id && b.city_gp == city_gp)
        {
            return;
        }
        let mut road = CpuMesh::default();
        let n_chunks = (track.total_len / PROP_CHUNK_M).ceil() as usize + 1;
        let mut prop_chunks: Vec<[CpuMesh; 2]> = (0..n_chunks).map(|_| Default::default()).collect();
        let chunk_of = |s: f32| ((s.max(0.0) / PROP_CHUNK_M) as usize).min(n_chunks - 1);
        let n = track.segs.len();
        let (ps0, ps1, plat) = track.pit_range;
        let road_repeat = (track.total_len / 18.0).round() / track.total_len;

        for i in 0..n {
            let a = track.segs[i];
            let b = track.segs[(i + 1) % n];
            let up = a.up;
            let cw = 0.55;
            let ci = chunk_of(a.s);
            let [left, right] = &mut prop_chunks[ci];
            // Road + curbs baked seamlessly into ONE textured strip via `road.png`!
            let a_l = a.pos - a.right * (a.half_width + cw);
            let a_r = a.pos + a.right * (a.half_width + cw);
            let b_l = b.pos - b.right * (b.half_width + cw);
            let b_r = b.pos + b.right * (b.half_width + cw);
            let v0 = a.s * road_repeat;
            let v1 = (a.s + track.seg_step) * road_repeat;
            push_quad_uv(
                &mut road,
                a_l,
                a_r,
                b_r,
                b_l,
                up,
                [[0.0, v0], [1.0, v0], [1.0, v1], [0.0, v1]],
                [255, 255, 255, 255],
            );

            // Warm granite walks have a dark, readable edge where the track ends.
            let sw = 4.6;
            let in_pit_span = city_gp && a.s >= ps0 - 28.0 && a.s <= ps1 + 18.0;
            let walk_col = if (i / 2) % 2 == 0 {
                [194, 185, 173, 255]
            } else {
                [188, 178, 166, 255]
            };
            let rail_col = [63, 75, 91, 255];
            if !in_pit_span {
                push_quad(
                    left,
                    a_l - a.right * sw + up * 0.18,
                    a_l + up * 0.18,
                    b_l + up * 0.18,
                    b_l - b.right * sw + up * 0.18,
                    up,
                    walk_col,
                );
                push_quad(left, a_l, b_l, b_l + up * 0.44, a_l + up * 0.44, a.right, rail_col);
            } else {
                // Pit lane concrete bay on left side
                let pit_outer_a = a.pos + a.right * (plat - 3.6);
                let pit_outer_b = b.pos + b.right * (plat - 3.6);
                let pit_col = if (i / 2) % 2 == 0 {
                    [85, 129, 133, 255]
                } else {
                    [94, 142, 146, 255]
                };
                push_quad(
                    left,
                    pit_outer_a + up * 0.03,
                    a_l + up * 0.03,
                    b_l + up * 0.03,
                    pit_outer_b + up * 0.03,
                    up,
                    pit_col,
                );
                push_quad(
                    left,
                    pit_outer_a,
                    pit_outer_b,
                    pit_outer_b + up * 0.58,
                    pit_outer_a + up * 0.58,
                    a.right,
                    rail_col,
                );
            }
            push_quad(
                right,
                a_r + up * 0.18,
                a_r + a.right * sw + up * 0.18,
                b_r + b.right * sw + up * 0.18,
                b_r + up * 0.18,
                up,
                walk_col,
            );
            push_quad(right, b_r, a_r, a_r + up * 0.44, b_r + up * 0.44, -a.right, rail_col);

            // Put retroreflective arrows on the approach side of tight bends.
            if i % 4 == 0 {
                let next4 = track.segs[(i + 5) % n];
                let turn = a.right.dot(next4.fwd);
                if turn.abs() > 0.11 {
                    let outer_side = if turn > 0.0 { -1.0 } else { 1.0 };
                    let edge = a.pos + a.right * (outer_side * (a.half_width + cw + 1.05));
                    let outer = if outer_side < 0.0 { &mut *left } else { &mut *right };
                    push_corner_board(outer, edge, a.right, up, -a.fwd, turn.signum());
                }
            }

            // Viaduct deck concrete skirt when elevated
            if a.pos.y > 0.6 || b.pos.y > 0.6 {
                let skirt = [184, 192, 206, 255];
                push_quad(left, b_l - up * 1.5, a_l - up * 1.5, a_l, b_l, -a.right, skirt);
                push_quad(right, a_r - up * 1.5, b_r - up * 1.5, b_r, a_r, a.right, skirt);
            }

            // City GP uses narrow blue painted markers to denote its DRS zones.
            if city_gp && track.in_drs_zone(a.s) && i % 2 == 0 {
                let d0 = a.pos - a.right * (a.half_width * 0.72) + up * 0.05;
                let d1 = a.pos - a.right * (a.half_width * 0.60) + up * 0.05;
                let d2 = b.pos - b.right * (b.half_width * 0.60) + up * 0.05;
                let d3 = b.pos - b.right * (b.half_width * 0.72) + up * 0.05;
                push_quad(left, d0, d1, d2, d3, up, [34, 224, 248, 255]);
                let e0 = a.pos + a.right * (a.half_width * 0.60) + up * 0.05;
                let e1 = a.pos + a.right * (a.half_width * 0.72) + up * 0.05;
                let e2 = b.pos + b.right * (b.half_width * 0.72) + up * 0.05;
                let e3 = b.pos + b.right * (b.half_width * 0.60) + up * 0.05;
                push_quad(right, e0, e1, e2, e3, up, [34, 224, 248, 255]);
            }
        }

        // Checkered timing line and a low-profile race gantry.
        let mut props = &mut prop_chunks[0][0];
        let s0 = track.sample(0.0);
        let s1 = track.sample(3.4);
        let sq = 8usize;
        for k in 0..sq {
            let f0 = -1.0 + 2.0 * (k as f32 / sq as f32);
            let f1 = -1.0 + 2.0 * ((k + 1) as f32 / sq as f32);
            let c1 = if k % 2 == 0 {
                [252, 252, 255, 255]
            } else {
                [22, 28, 42, 255]
            };
            let c2 = if k % 2 == 1 {
                [252, 252, 255, 255]
            } else {
                [22, 28, 42, 255]
            };
            let mid_pos = s0.pos.lerp(s1.pos, 0.5);
            push_quad(
                &mut props,
                s0.pos + s0.right * (s0.half_width * f0) + s0.up * 0.06,
                s0.pos + s0.right * (s0.half_width * f1) + s0.up * 0.06,
                mid_pos + s0.right * (s0.half_width * f1) + s0.up * 0.06,
                mid_pos + s0.right * (s0.half_width * f0) + s0.up * 0.06,
                s0.up,
                c1,
            );
            push_quad(
                &mut props,
                mid_pos + s0.right * (s0.half_width * f0) + s0.up * 0.06,
                mid_pos + s0.right * (s0.half_width * f1) + s0.up * 0.06,
                s1.pos + s1.right * (s1.half_width * f1) + s1.up * 0.06,
                s1.pos + s1.right * (s1.half_width * f0) + s1.up * 0.06,
                s0.up,
                c2,
            );
        }
        let yaw0 = s0.fwd.x.atan2(s0.fwd.z);
        let gx = M4::translate(s0.pos).mul(M4::rot_y(yaw0));
        let mut gantry_cpu = CpuMesh::default();
        let gw = s0.half_width + 1.25;
        let steel = [48, 57, 71, 255];
        let cream = [222, 208, 184, 255];
        let copper = [205, 104, 65, 255];
        for x in [-gw, gw] {
            push_box(&mut gantry_cpu, v3(x, 3.35, 0.0), v3(0.28, 3.35, 0.36), steel);
            push_box(&mut gantry_cpu, v3(x, 0.48, 0.0), v3(0.60, 0.48, 0.62), cream);
            push_box(&mut gantry_cpu, v3(x, 5.95, 0.0), v3(0.35, 0.33, 0.43), copper);
        }
        push_box(&mut gantry_cpu, v3(0.0, 6.42, 0.0), v3(gw + 0.53, 0.44, 0.55), steel);
        push_box(&mut gantry_cpu, v3(0.0, 6.86, 0.0), v3(gw + 0.63, 0.10, 0.65), cream);
        for row in 0..2 {
            for col in 0..10 {
                if (row + col) % 2 == 0 {
                    let x = (col as f32 - 5.0) * 0.48;
                    let y = 6.08 + row as f32 * 0.33;
                    push_quad(
                        &mut gantry_cpu,
                        v3(x + 0.48, y, -0.56),
                        v3(x, y, -0.56),
                        v3(x, y + 0.33, -0.56),
                        v3(x + 0.48, y + 0.33, -0.56),
                        v3(0.0, 0.0, -1.0),
                        cream,
                    );
                }
            }
        }
        props.append_transformed(&gantry_cpu, gx, None);

        if !def.is_lab {
            for slot in 0..4 {
                let s = grid_s(track, slot);
                let lane = grid_lat(slot);
                let props = &mut prop_chunks[chunk_of(s)][usize::from(lane > 0.0)];
                for strip in [
                    [(-1.35, 1.35), (1.35, 1.35), (1.35, 1.49), (-1.35, 1.49)],
                    [(-1.35, 0.52), (-1.21, 0.52), (-1.21, 1.35), (-1.35, 1.35)],
                    [(1.21, 0.52), (1.35, 0.52), (1.35, 1.35), (1.21, 1.35)],
                ] {
                    push_road_marking(props, track, s, lane, strip, 0.055, [205, 192, 165, 255]);
                }
            }
        }

        // Paint the boost arrows onto the racing surface, following its pitch and bank.
        for pad in &track.boost_pads {
            let props = &mut prop_chunks[chunk_of(pad.s)][usize::from(pad.lateral > 0.0)];
            let mut marking = |shape: [(f32, f32); 4], height, color| {
                push_road_marking(props, track, pad.s, pad.lateral, shape, height, color);
            };
            marking(
                [(-1.68, -3.15), (1.68, -3.15), (1.68, 3.15), (-1.68, 3.15)],
                0.09,
                [232, 162, 68, 255],
            );
            marking(
                [(-1.54, -2.98), (1.54, -2.98), (1.54, 2.98), (-1.54, 2.98)],
                0.11,
                [33, 51, 67, 255],
            );
            for z in [-1.85f32, -0.05, 1.75] {
                let turquoise = [61, 217, 199, 255];
                marking(
                    [(-1.12, z - 0.32), (-0.78, z - 0.32), (0.0, z + 0.30), (0.0, z + 0.66)],
                    0.14,
                    turquoise,
                );
                marking(
                    [(0.0, z + 0.30), (0.78, z - 0.32), (1.12, z - 0.32), (0.0, z + 0.66)],
                    0.14,
                    turquoise,
                );
            }
        }

        // Neutral grass around the course, with a light shallows band on each bank.
        let mut ground = CpuMesh::default();
        let g_col = if def.is_lab {
            [116, 146, 101, 255]
        } else {
            [104, 137, 95, 255]
        };
        push_quad(
            &mut ground,
            v3(-650.0, -0.35, -650.0),
            v3(-650.0, -0.35, 650.0),
            v3(650.0, -0.35, 650.0),
            v3(650.0, -0.35, -650.0),
            v3(0.0, 1.0, 0.0),
            g_col,
        );
        if !def.is_lab {
            let shallows = [113, 163, 161, 255];
            let channel = [60, 116, 141, 255];
            for (x0, x1, left, right) in [
                (75.0, 99.0, shallows, channel),
                (99.0, 239.0, channel, channel),
                (239.0, 265.0, channel, shallows),
            ] {
                let base = ground.colors.len();
                push_quad(
                    &mut ground,
                    v3(x0, -0.18, -480.0),
                    v3(x0, -0.18, 480.0),
                    v3(x1, -0.18, 480.0),
                    v3(x1, -0.18, -480.0),
                    V3::UP,
                    left,
                );
                ground.colors[base + 2..base + 4].fill(right);
            }
        }

        // Merge roadside props and buildings that share the palette into one draw per stretch.
        let kit = reg.kit(&def.kit);
        let palette_tex = load_texture_file(&kit.dir.join(&kit.palette));
        let road_tex = load_texture_repeat(&kit.dir.join("road.png"));
        let factor = if self.handheld_mode { 1 } else { 5 };
        let mut grouped = BTreeMap::<(bool, i32, i32), CpuMesh>::new();
        if let Some(kit_meshes) = self.building_cpu.get(&def.kit) {
            for bp in &track.buildings {
                let Some(src) = kit_meshes.get(&bp.block_id) else {
                    continue;
                };
                // Landmarks span both riverbanks. Group nearby ones so they can leave the view separately.
                let bucket = if bp.chunk_idx == 999 {
                    (
                        true,
                        (bp.pos.x / 128.0).floor() as i32,
                        (bp.pos.z / 128.0).floor() as i32,
                    )
                } else {
                    let side = if self.handheld_mode {
                        let hint = ((bp.chunk_idx as f32 + 0.5) * PROP_CHUNK_M / track.seg_step) as usize;
                        let (_, _, lateral) = track.project(bp.pos, Some(hint));
                        i32::from(lateral > 0.0)
                    } else {
                        0
                    };
                    (false, (bp.chunk_idx / factor) as i32, side)
                };
                let entry = grouped.entry(bucket).or_default();
                if entry.positions.len() + src.positions.len() >= 60_000 {
                    continue;
                }
                let xf = M4::translate(bp.pos)
                    .mul(M4::rot_y(bp.yaw))
                    .mul(M4::scale(v3(bp.scale, bp.scale, bp.scale)));
                entry.append_transformed(src, xf, None);
            }
        }
        let white_uv = palette_white_uv(&kit.dir.join(&kit.palette));
        let mut loose_props = Vec::new();
        for (ci, pair) in prop_chunks.into_iter().enumerate() {
            for (side, mut m) in pair.into_iter().enumerate() {
                if m.indices.is_empty() {
                    continue;
                }
                if let Some(uv) = white_uv {
                    let entry = grouped
                        .entry((
                            false,
                            (ci / factor) as i32,
                            if self.handheld_mode { side as i32 } else { 0 },
                        ))
                        .or_default();
                    if entry.positions.len() + m.positions.len() < 60_000 {
                        for t in &mut m.texcoords {
                            *t = uv;
                        }
                        entry.append_transformed(&m, M4::IDENTITY, None);
                        continue;
                    }
                }
                loose_props.push(m);
            }
        }
        let mut building_chunks = Vec::new();
        if std::env::var_os("CITYCART_PROFILE_FRAMES").is_some() {
            let sizes: Vec<usize> = grouped.values().map(CpuMesh::tri_count).collect();
            let props: usize = loose_props.iter().map(CpuMesh::tri_count).sum();
            eprintln!(
                "BAKE {}: road={} loose props={} in {} chunks, ground={} building+prop chunks={:?}",
                track.id,
                road.indices.len() / 3,
                props,
                loose_props.len(),
                ground.indices.len() / 3,
                sizes
            );
        }
        for ((landmark, _, _), cpu) in grouped {
            if let Some(gpu) = cpu.upload() {
                building_chunks.push((Bounds::of(&cpu), gpu, landmark));
            }
        }
        let props_chunks = loose_props
            .into_iter()
            .filter_map(|m| m.upload().map(|g| (Bounds::of(&m), g)))
            .collect();

        self.baked = Some(BakedTrack3D {
            track_id: track.id.clone(),
            city_gp,
            road_mesh: road.upload(),
            road_tex,
            ground_mesh: ground.upload(),
            props_chunks,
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
                ffi::rlSetUniform(
                    loc,
                    v.as_ptr().cast(),
                    ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC3 as i32,
                    1,
                );
            }
        }
    }

    fn set_vec4(&self, loc: i32, v: [f32; 4]) {
        if loc >= 0 {
            unsafe {
                ffi::rlSetUniform(
                    loc,
                    v.as_ptr().cast(),
                    ffi::ShaderUniformDataType::SHADER_UNIFORM_VEC4 as i32,
                    1,
                );
            }
        }
    }

    fn set_f32(&self, loc: i32, v: f32) {
        if loc >= 0 {
            unsafe {
                ffi::rlSetUniform(
                    loc,
                    (&v as *const f32).cast(),
                    ffi::ShaderUniformDataType::SHADER_UNIFORM_FLOAT as i32,
                    1,
                );
            }
        }
    }

    /// Explicit 3D pass setup (identical pattern to `gizlet/overeaten`): sets exact `rlViewport`
    /// and projection/view matrices so macOS Retina HiDPI AND Gizlet OS 448x336 FBO both match 1:1!
    fn begin_pass(
        &mut self,
        eye: V3,
        target: V3,
        fovy: f32,
        vp_x: i32,
        vp_y: i32,
        vp_w: i32,
        vp_h: i32,
        fog_col: Color,
        fog_start: f32,
        fog_end: f32,
    ) {
        let aspect = vp_w.max(1) as f32 / vp_h.max(1) as f32;
        let proj = M4::perspective(fovy, aspect, 0.35, 520.0);
        let view = M4::look_at(eye, target, V3::UP);
        self.cur_vp = proj.mul(view);
        self.bound_vao = 0;
        self.bound_tex = 0;

        unsafe {
            ffi::rlDrawRenderBatchActive();
            ffi::rlViewport(vp_x, vp_y, vp_w, vp_h);
            ffi::rlMatrixMode(ffi::RL_PROJECTION as i32);
            ffi::rlPushMatrix();
            ffi::rlLoadIdentity();
            ffi::rlMultMatrixf(proj.0.as_ptr());
            ffi::rlMatrixMode(ffi::RL_MODELVIEW as i32);
            ffi::rlLoadIdentity();
            ffi::rlMultMatrixf(view.0.as_ptr());
            ffi::rlEnableDepthTest();
            ffi::rlEnableDepthMask();
            ffi::rlEnableBackfaceCulling();
            ffi::rlDisableColorBlend();

            ffi::rlEnableShader(self.shader.id);
            ffi::rlActiveTextureSlot(0);
            let zero = 0i32;
            if self.locs.tex0 >= 0 {
                ffi::rlSetUniform(
                    self.locs.tex0,
                    (&zero as *const i32).cast(),
                    ffi::ShaderUniformDataType::SHADER_UNIFORM_INT as i32,
                    1,
                );
            }
        }

        let sun = v3(0.45, 0.80, -0.38).norm();
        self.set_vec3(self.locs.sun_dir, [sun.x, sun.y, sun.z]);
        self.set_vec3(self.locs.sun_col, [1.07, 1.01, 0.91]);
        self.set_vec3(self.locs.shade_col, [0.50, 0.56, 0.68]);
        self.set_vec3(self.locs.sky_col, [0.16, 0.22, 0.30]);
        self.set_vec3(self.locs.cam_pos, [eye.x, eye.y, eye.z]);
        self.set_f32(self.locs.emissive, 0.0);
        self.set_f32(self.locs.rim_amt, 0.0);
        self.set_f32(self.locs.fog_start, fog_start);
        self.set_f32(self.locs.fog_end, fog_end);
        let fc = color_f32(fog_col);
        self.set_vec3(self.locs.fog_col, [fc[0], fc[1], fc[2]]);
        self.set_f32(self.locs.alpha_scale, 1.0);
    }

    fn end_pass(&mut self, fb_w: i32, fb_h: i32) {
        unsafe {
            ffi::rlDisableVertexArray();
            ffi::rlActiveTextureSlot(0);
            ffi::rlDisableTexture();
            ffi::rlDisableShader();
            // CRITICAL: Call raylib's EndMode3D() so 2D ortho projection & default shader are cleanly restored!
            ffi::EndMode3D();
            ffi::rlEnableDepthMask();
            ffi::rlEnableBackfaceCulling();
            ffi::rlEnableColorBlend();
            ffi::rlViewport(0, 0, fb_w, fb_h);
        }
        self.bound_vao = 0;
        self.bound_tex = 0;
    }

    /// Zero-allocation direct `rlgl` indexed mesh draw (skips raylib's heavy `DrawMesh` wrapper!).
    fn draw_raw(&mut self, mesh: ffi::Mesh, tris: usize, tex: Texture2D, tint: Color, model: M4) {
        if tris == 0 || mesh.vaoId == 0 {
            return;
        }
        let mvp = self.cur_vp.mul(model);
        let col = color_f32(tint);
        unsafe {
            if self.bound_tex != tex.id {
                ffi::rlActiveTextureSlot(0);
                ffi::rlEnableTexture(tex.id);
                self.bound_tex = tex.id;
            }
            if self.bound_vao != mesh.vaoId {
                if !ffi::rlEnableVertexArray(mesh.vaoId) {
                    return;
                }
                self.bound_vao = mesh.vaoId;
            }
            if self.locs.mvp >= 0 {
                ffi::rlSetUniformMatrix(self.locs.mvp, mvp.to_rl());
            }
            if self.locs.mat_model >= 0 {
                ffi::rlSetUniformMatrix(self.locs.mat_model, model.to_rl());
            }
            self.set_vec4(self.locs.col_diffuse, col);
            if !mesh.indices.is_null() {
                ffi::rlDrawVertexArrayElements(0, (tris * 3) as i32, std::ptr::null());
            } else {
                ffi::rlDrawVertexArray(0, mesh.vertexCount);
            }
        }
        self.last_draws += 1;
        self.last_tris += tris;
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
        fast_ai_lod: bool,
        showroom_shadow: bool,
    ) {
        let white = self.white_tex.tex;

        // Race shadows share the tire and particle batch. The showroom can draw its own.
        if showroom_shadow {
            let shadow_m = world.mul(M4::translate(v3(0.0, 0.02, 0.0)));
            let sm = self.shadow_mesh.mesh;
            let st = self.shadow_mesh.tris;
            unsafe {
                ffi::rlEnableColorBlend();
                ffi::rlDisableDepthMask();
            }
            self.set_f32(self.locs.emissive, 0.0);
            self.set_f32(self.locs.rim_amt, 0.0);
            self.set_f32(self.locs.alpha_scale, 0.65);
            self.draw_raw(sm, st, white, rgb(0x101828), shadow_m);
            unsafe {
                ffi::rlEnableDepthMask();
                ffi::rlDisableColorBlend();
            }
        }

        let mut paint_col = parse_hex_color(paint_hex);
        if clunker {
            paint_col = Color {
                r: ((paint_col.r as f32 * 0.72) + 46.0).min(255.0) as u8,
                g: ((paint_col.g as f32 * 0.68) + 40.0).min(255.0) as u8,
                b: ((paint_col.b as f32 * 0.62) + 32.0).min(255.0) as u8,
                a: 255,
            };
        }
        if is_ghost {
            paint_col = rgb(0x38BDF8);
            unsafe {
                ffi::rlEnableColorBlend();
                ffi::rlDisableDepthMask();
            }
            self.set_f32(self.locs.emissive, 0.40);
            self.set_f32(self.locs.alpha_scale, 0.45);
        } else {
            self.set_f32(self.locs.emissive, 0.06);
            self.set_f32(self.locs.rim_amt, 0.62);
            self.set_f32(self.locs.alpha_scale, 1.0);
        }

        let vmodel = if fast_ai_lod {
            self.ai_vehicles
                .get(vehicle_id)
                .or_else(|| self.vehicles.get(vehicle_id))
        } else {
            self.vehicles.get(vehicle_id)
        };
        let Some(vmodel) = vmodel else { return };
        let paint_mesh = vmodel.paint_mesh.as_ref().map(|g| (g.mesh, g.tris));
        let trim_mesh = vmodel.trim_mesh.as_ref().map(|g| (g.mesh, g.tris));
        let ai_trim = vmodel.ai_merged_trim.as_ref().map(|g| (g.mesh, g.tris));
        let decals: Vec<(ffi::Mesh, usize, Texture2D)> = if fast_ai_lod || is_ghost {
            Vec::new()
        } else {
            vmodel
                .decals
                .iter()
                .map(|d| (d.mesh.mesh, d.mesh.tris, d.tex.tex))
                .collect()
        };
        let wheels: Vec<(V3, ffi::Mesh, usize, bool)> = if fast_ai_lod {
            Vec::new()
        } else {
            vmodel
                .wheels
                .iter()
                .map(|w| (w.pivot, w.mesh.mesh, w.mesh.tris, w.is_front))
                .collect()
        };
        let s_driver = vmodel
            .sockets
            .get("socket_driver")
            .copied()
            .unwrap_or(v3(0.0, 0.82, -0.18));
        let s_engine = vmodel
            .sockets
            .get("socket_engine")
            .copied()
            .unwrap_or(v3(0.0, 0.56, -0.45));
        let s_exhaust = vmodel
            .sockets
            .get("socket_exhaust")
            .copied()
            .unwrap_or(v3(0.0, 0.44, -0.88));
        let s_wing = vmodel
            .sockets
            .get("socket_wing")
            .copied()
            .unwrap_or(v3(0.0, 0.80, -0.82));
        let s_fx_l = vmodel
            .sockets
            .get("socket_fx_l")
            .copied()
            .unwrap_or(v3(-0.32, 0.45, -0.98));
        let s_fx_r = vmodel
            .sockets
            .get("socket_fx_r")
            .copied()
            .unwrap_or(v3(0.32, 0.45, -0.98));

        if let Some((mesh, tris)) = paint_mesh {
            self.draw_raw(mesh, tris, white, paint_col, world);
        }
        if fast_ai_lod {
            // Handheld AI LOD: trim + all 4 wheels in 1 single draw call!
            if let Some((mesh, tris)) = ai_trim {
                self.draw_raw(mesh, tris, white, rgb(0xFFFFFF), world);
            }
        } else {
            if let Some((mesh, tris)) = trim_mesh {
                let trim_tint = if is_ghost { rgb(0x7DD3FC) } else { rgb(0xFFFFFF) };
                self.draw_raw(mesh, tris, white, trim_tint, world);
            }
            if !decals.is_empty() {
                unsafe { ffi::rlDisableBackfaceCulling() };
                for (mesh, tris, tex) in decals {
                    self.draw_raw(mesh, tris, tex, rgb(0xFFFFFF), world);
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
                self.draw_raw(mesh, tris, white, wtint, wm);
            }
        }

        // Cute PopKart Driver sitting at socket_driver, leaning into drifts!
        if !fast_ai_lod {
            if let Some((dmesh, dtris)) = self.driver.as_ref().map(|d| (d.mesh, d.tris)) {
                let lean = -(steer_visual * 0.25 + slip_angle * 0.30);
                let dm = world
                    .mul(M4::translate(s_driver - v3(0.0, 0.14, 0.0)))
                    .mul(M4::rot_z(lean))
                    .mul(M4::scale(v3(0.78, 0.78, 0.78)));
                self.draw_raw(
                    dmesh,
                    dtris,
                    white,
                    if is_ghost { rgb(0x7DD3FC) } else { rgb(0xFFFFFF) },
                    dm,
                );
            }
        }

        // Modular Upgrade Parts visible on sockets when upgraded (Lv2+)
        if !is_ghost && !fast_ai_lod {
            let slot_sockets = [
                ("engine", upgrades[0], s_engine, false),
                ("nitro", upgrades[2], s_exhaust, false),
                ("wing", upgrades[3], s_wing, true),
            ];
            for (slot_key, lv, sp, is_wing) in slot_sockets {
                if lv >= 2 {
                    if let Some(pdef) = reg.part_for_slot(slot_key, lv) {
                        if let Some((pmesh, ptris)) = self.parts.get(&pdef.id).map(|g| (g.mesh, g.tris)) {
                            let mut pm = world.mul(M4::translate(sp));
                            if is_wing && drs_open {
                                pm = pm.mul(M4::rot_x(-0.35));
                            }
                            pm = pm.mul(M4::scale(v3(0.78, 0.78, 0.78)));
                            self.draw_raw(pmesh, ptris, white, rgb(0xFFFFFF), pm);
                        }
                    }
                }
            }

            // Sleek Layered Nitro Flame Cones (bright inner white core + outer flame hue!)
            if boost_glow > 0.05 {
                let cm = self.cone_mesh.mesh;
                let ct = self.cone_mesh.tris;
                let fc = parse_hex_color(flame_hex);
                let sc = 0.45 + boost_glow * 0.58;
                unsafe {
                    ffi::rlEnableColorBlend();
                    ffi::rlDisableDepthMask();
                }
                self.set_f32(self.locs.emissive, 1.0);
                self.set_f32(self.locs.alpha_scale, 0.85);
                for sp in [s_fx_l, s_fx_r] {
                    let fm_outer = world
                        .mul(M4::translate(sp))
                        .mul(M4::scale(v3(sc * 0.52, sc * 0.52, sc * 0.95)));
                    self.draw_raw(cm, ct, white, fc, fm_outer);
                    let fm_inner = world
                        .mul(M4::translate(sp))
                        .mul(M4::scale(v3(sc * 0.28, sc * 0.28, sc * 0.65)));
                    self.draw_raw(cm, ct, white, rgb(0xFFFFFF), fm_inner);
                }
                unsafe {
                    ffi::rlEnableDepthMask();
                    ffi::rlDisableColorBlend();
                }
                self.set_f32(self.locs.emissive, 0.0);
            }
        }

        if is_ghost {
            unsafe {
                ffi::rlEnableDepthMask();
                ffi::rlDisableColorBlend();
            }
        }
        self.set_f32(self.locs.alpha_scale, 1.0);
        self.set_f32(self.locs.rim_amt, 0.0);
    }

    fn draw_fx_batch(&mut self, sim: &RaceSession, shadows: &[M4], cam_right: V3, cam_up: V3, frame_dt: f32) {
        let p = sim.player();
        // Keep the marks connected while the rear tires are sliding back into line.
        let slip = p.slip_angle.abs();
        if slip > 0.10 && p.speed > 14.0 {
            let road = road_pose(&sim.track, p);
            let right = road.transform_dir(v3(-1.0, 0.0, 0.0));
            let wl = road.transform_point(v3(0.58, 0.05, -0.72));
            let wr = road.transform_point(v3(-0.58, 0.05, -0.72));
            if let (Some(pl), Some(pr)) = (self.last_skid_l, self.last_skid_r) {
                let distance_sq = (wl - pl).len_sq();
                if distance_sq > 0.25 && distance_sq < 25.0 {
                    if self.skids.len() + 2 > MAX_SKIDS {
                        self.skids.pop_front();
                        self.skids.pop_front();
                    }
                    let alpha = (slip * 1.5).clamp(0.20, 0.55);
                    self.skids.push_back(SkidMark {
                        a: pl,
                        b: wl,
                        right,
                        alpha,
                    });
                    self.skids.push_back(SkidMark {
                        a: pr,
                        b: wr,
                        right,
                        alpha,
                    });
                }
                if distance_sq > 0.25 {
                    self.last_skid_l = Some(wl);
                    self.last_skid_r = Some(wr);
                }
            } else {
                self.last_skid_l = Some(wl);
                self.last_skid_r = Some(wr);
            }
        } else {
            self.last_skid_l = None;
            self.last_skid_r = None;
        }
        self.skids.retain_mut(|s| {
            s.alpha -= 0.24 * frame_dt;
            s.alpha > 0.02
        });

        if shadows.is_empty() && self.skids.is_empty() && sim.particles.is_empty() {
            return;
        }
        // Switch momentarily from custom VAO shader to rlgl's built-in immediate batch (1 draw call!)
        unsafe {
            ffi::rlDisableVertexArray();
            ffi::rlDisableShader();
            ffi::rlEnableColorBlend();
            ffi::rlDisableDepthMask();
            ffi::rlDisableBackfaceCulling();
            ffi::rlSetTexture(self.white_tex.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);

            // One shared contact-shadow batch avoids a separate draw on every rival.
            // Repeat the last vertex to keep the triangular wedges in the quad batch.
            for pose in shadows {
                let center = pose.transform_point(v3(0.0, 0.045, 0.0));
                for i in 0..SHADOW_POINTS {
                    let a = pose.transform_point(self.shadow_ring[i]);
                    let b = pose.transform_point(self.shadow_ring[(i + 1) % SHADOW_POINTS]);
                    ffi::rlColor4ub(18, 23, 31, 131);
                    ffi::rlVertex3f(center.x, center.y, center.z);
                    ffi::rlColor4ub(18, 23, 31, 0);
                    ffi::rlVertex3f(a.x, a.y, a.z);
                    ffi::rlVertex3f(b.x, b.y, b.z);
                    ffi::rlVertex3f(b.x, b.y, b.z);
                }
            }

            // Dark rubber drift skidmarks on asphalt.
            for sk in &self.skids {
                let hw = sk.right * 0.14;
                let a = (sk.alpha * 255.0) as u8;
                ffi::rlColor4ub(22, 26, 36, a);
                let p0 = sk.a - hw;
                let p1 = sk.a + hw;
                let p2 = sk.b + hw;
                let p3 = sk.b - hw;
                ffi::rlVertex3f(p0.x, p0.y, p0.z);
                ffi::rlVertex3f(p1.x, p1.y, p1.z);
                ffi::rlVertex3f(p2.x, p2.y, p2.z);
                ffi::rlVertex3f(p3.x, p3.y, p3.z);
            }

            // Billboarded sparks and smoke share the same texture.
            for pt in &sim.particles {
                let k = (pt.life / pt.max_life).clamp(0.0, 1.0);
                let (col, rx, ry) = match pt.kind {
                    ParticleKind::Spark => (rgb(0x38BDF8), 0.16 * k, 0.05 * k),
                    ParticleKind::ContactSpark => (
                        Color {
                            r: 255,
                            g: (140.0 + 105.0 * k) as u8,
                            b: (58.0 + 155.0 * k) as u8,
                            a: 255,
                        },
                        pt.size * 1.5 * k,
                        pt.size * 0.50 * k,
                    ),
                    ParticleKind::NitroFlame => (parse_hex_color(&p.flame_hex), 0.14 * k, 0.06 * k),
                    ParticleKind::DriftSmoke => (
                        rgb(0xF1F5F9),
                        pt.size * (0.65 + (1.0 - k) * 0.8),
                        pt.size * (0.65 + (1.0 - k) * 0.8),
                    ),
                    ParticleKind::ClunkerSmoke => (
                        rgb(0xCBD5E1),
                        pt.size * (0.8 + (1.0 - k) * 1.1),
                        pt.size * (0.8 + (1.0 - k) * 1.1),
                    ),
                    ParticleKind::CoinBurst => (rgb(0xFACC15), 0.14 * k, 0.14 * k),
                };
                let alpha =
                    (k * match pt.kind {
                        ParticleKind::DriftSmoke | ParticleKind::ClunkerSmoke => 0.48,
                        _ => 0.90,
                    } * 255.0) as u8;
                ffi::rlColor4ub(col.r, col.g, col.b, alpha);
                let u = cam_right * rx;
                let v = cam_up * ry;
                let c0 = pt.pos - u - v;
                let c1 = pt.pos + u - v;
                let c2 = pt.pos + u + v;
                let c3 = pt.pos - u + v;
                ffi::rlVertex3f(c0.x, c0.y, c0.z);
                ffi::rlVertex3f(c1.x, c1.y, c1.z);
                ffi::rlVertex3f(c2.x, c2.y, c2.z);
                ffi::rlVertex3f(c3.x, c3.y, c3.z);
            }
            ffi::rlEnd();
            ffi::rlDrawRenderBatchActive();
            ffi::rlEnableBackfaceCulling();
            ffi::rlEnableDepthMask();
            ffi::rlDisableColorBlend();
        }
        self.last_draws += 1;
        self.last_tris += (shadows.len() * SHADOW_POINTS + self.skids.len() + sim.particles.len()) * 2;
        self.bound_vao = 0;
        self.bound_tex = 0;
    }

    pub fn begin_handheld_fbo(&self) -> bool {
        if let Some(rt) = self.fbo {
            unsafe { ffi::BeginTextureMode(rt) };
            return true;
        }
        false
    }

    pub fn end_handheld_fbo(&self) {
        if self.fbo.is_some() {
            unsafe { ffi::EndTextureMode() };
        }
    }

    pub fn blit_handheld_fbo(&self, x: f32, y: f32, w: f32, h: f32) {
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
            let dst = ffi::Rectangle {
                x,
                y,
                width: w,
                height: h,
            };
            ffi::DrawTexturePro(
                rt.texture,
                src,
                dst,
                ffi::Vector2 { x: 0.0, y: 0.0 },
                0.0,
                rgb(0xFFFFFF),
            );
            ffi::rlDrawRenderBatchActive();
            ffi::rlEnableColorBlend();
        }
    }

    pub fn sky_clear_color(&self) -> Color {
        self.baked.as_ref().map(|b| b.sky_horizon).unwrap_or(rgb(0xBAE6FD))
    }

    /// Renders full 3D street racing scene into explicit viewport `(vp_x, vp_y, vp_w, vp_h)`.
    pub fn draw_race_3d(
        &mut self,
        reg: &Registry,
        sim: &RaceSession,
        time_s: f32,
        vp_x: i32,
        vp_y: i32,
        vp_w: i32,
        vp_h: i32,
        fb_w: i32,
        fb_h: i32,
    ) {
        self.last_draws = 0;
        self.last_tris = 0;
        let mode = sim.effective_mode();
        self.ensure_track_baked(reg, &sim.track_def, &sim.track, mode == RaceMode::CityF1GP);

        let p = sim.player();
        let frame_dt = (time_s - self.cam_last_time).clamp(0.0, 0.1);
        self.cam_last_time = time_s;
        let yaw_error = wrap_angle(p.heading - self.cam_yaw);
        let snap = !self.cam_initialized || yaw_error.abs() > 0.85 || p.pos.xz_dist_sq(self.cam_pos) > 25.0 * 25.0;
        // Follow the kart's path through the bend while the chassis slides across it.
        if snap {
            self.cam_yaw = p.heading;
        } else {
            self.cam_yaw = wrap_angle(self.cam_yaw + yaw_error * (1.0 - (-18.0 * frame_dt).exp()));
        }
        let cam_fwd = v3(self.cam_yaw.sin(), 0.0, self.cam_yaw.cos());
        let cam_right = cam_fwd.cross(V3::UP);
        let lat_swing = (-p.slip_angle * 0.65).clamp(-0.40, 0.40);
        // Reveal the starting grid from higher up, then settle before the launch window.
        let grid = if mode == RaceMode::StreetRace {
            ((sim.countdown_t - 0.55) / 1.9).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let grid = grid * grid * (3.0 - 2.0 * grid);
        let desired_cam = p.pos - cam_fwd * (6.8 + 2.8 * grid)
            + cam_right * (lat_swing + 1.5 * grid)
            + v3(0.0, 3.4 + 2.2 * grid, 0.0);
        let desired_tgt = p.pos + cam_fwd * 8.0 + v3(0.0, -0.2, 0.0);
        if snap {
            self.cam_pos = desired_cam;
            self.cam_target = desired_tgt;
            self.cam_initialized = true;
        } else {
            let follow = 1.0 - (-24.0 * frame_dt).exp();
            self.cam_pos = self.cam_pos.lerp(desired_cam, follow);
            self.cam_target = self.cam_target.lerp(desired_tgt, follow);
        }

        let shake = sim.cam_shake;
        let shake_v = if shake > 0.01 {
            v3(
                (time_s * 43.0).sin() * shake * 0.20,
                (time_s * 57.0).cos() * shake * 0.14,
                0.0,
            )
        } else {
            V3::ZERO
        };

        let fog_col = self.baked.as_ref().map(|b| b.fog_color).unwrap_or(rgb(0xBFE5FA));
        let eye = self.cam_pos + shake_v;
        let fovy = 57.0 + sim.fov_kick + 8.0 * grid;
        let view = RaceView::new(eye, self.cam_target, fovy, vp_w.max(1) as f32 / vp_h.max(1) as f32);
        self.begin_pass(eye, self.cam_target, fovy, vp_x, vp_y, vp_w, vp_h, fog_col, 80.0, 340.0);

        let white = self.white_tex.tex;
        // 1. Static Ground, Textured Road, Props & Facade-Mapped City Chunks
        if let Some(baked) = &self.baked {
            let ground = baked.ground_mesh.as_ref().map(|g| (g.mesh, g.tris));
            let road = baked.road_mesh.as_ref().map(|g| (g.mesh, g.tris));
            let rtex = baked.road_tex.as_ref().map(|t| t.tex).unwrap_or(white);
            let pal = baked.palette_tex.as_ref().map(|t| t.tex).unwrap_or(white);
            let (streets, landmarks) = if self.handheld_mode {
                (84.0, 290.0)
            } else {
                (360.0, 520.0)
            };
            let visible_props: Vec<_> = baked
                .props_chunks
                .iter()
                .filter(|(bounds, _)| view.sees(*bounds, streets))
                .map(|(_, mesh)| (mesh.mesh, mesh.tris))
                .collect();
            let visible_buildings: Vec<_> = baked
                .building_chunks
                .iter()
                .filter(|(bounds, _, landmark)| view.sees(*bounds, if *landmark { landmarks } else { streets }))
                .map(|(_, mesh, _)| (mesh.mesh, mesh.tris))
                .collect();

            if let Some((m, t)) = ground {
                self.draw_raw(m, t, white, rgb(0xFFFFFF), M4::IDENTITY);
            }
            if let Some((m, t)) = road {
                self.draw_raw(m, t, rtex, rgb(0xFFFFFF), M4::IDENTITY);
            }
            for (m, t) in visible_props {
                self.draw_raw(m, t, white, rgb(0xFFFFFF), M4::IDENTITY);
            }
            for (m, t) in visible_buildings {
                self.draw_raw(m, t, pal, rgb(0xFFFFFF), M4::IDENTITY);
            }
        }

        // Only Checkpoint Rush has checkpoint arches. Give the next one the strongest signal.
        if mode == RaceMode::CheckpointRush {
            let gate_mesh = self.gate_mesh.mesh;
            let gate_tris = self.gate_mesh.tris;
            let gate_reach = if self.handheld_mode { 110.0 } else { 180.0 };
            for (gi, gate) in sim.track.gates.iter().enumerate() {
                let hw = gate.width * 0.5 + 0.8;
                let gate_bounds = Bounds {
                    center: gate.pos + v3(0.0, 3.5, 0.0),
                    half: v3(gate.right.x.abs() * hw + 1.0, 4.0, gate.right.z.abs() * hw + 1.0),
                };
                if !view.sees(gate_bounds, gate_reach) {
                    continue;
                }
                let active = gi == sim.next_gate_idx;
                let gyaw = gate.fwd.x.atan2(gate.fwd.z);
                let gm = M4::translate(gate.pos).mul(M4::rot_y(gyaw)).mul(M4::scale(v3(
                    (gate.width + 1.0) / 16.8,
                    1.0,
                    1.0,
                )));
                self.set_f32(self.locs.emissive, if active { 0.48 } else { 0.02 });
                self.draw_raw(
                    gate_mesh,
                    gate_tris,
                    white,
                    if active { rgb(0x55E1B3) } else { rgb(0x87939F) },
                    gm,
                );
            }
            self.set_f32(self.locs.emissive, 0.0);
        }

        // 3. Spinning Gold Apex Coins
        let coin_mesh = self.coin_mesh.mesh;
        let coin_tris = self.coin_mesh.tris;
        let coin_reach = if self.handheld_mode { 39.0 } else { 100.0 };
        self.set_f32(self.locs.emissive, 0.32);
        for (ci, coin) in sim.track.coins.iter().enumerate() {
            let bounds = Bounds {
                center: coin.pos,
                half: v3(0.72, 0.90, 0.72),
            };
            if sim.coin_taken[ci] || !view.sees(bounds, coin_reach) {
                continue;
            }
            let bob = (time_s * 3.8 + ci as f32).sin() * 0.14;
            let sc = if coin.big { 1.32 } else { 1.0 };
            let cm = M4::translate(coin.pos + v3(0.0, bob, 0.0))
                .mul(M4::rot_y(time_s * 2.8 + ci as f32 * 0.6))
                .mul(M4::scale(v3(sc, sc, sc)));
            self.draw_raw(
                coin_mesh,
                coin_tris,
                white,
                if coin.big { rgb(0xFDE047) } else { rgb(0xFBBF24) },
                cm,
            );
        }
        self.set_f32(self.locs.emissive, 0.0);

        // 4. Racers (Player, AI, and translucent PB Ghost)
        let racer_reach = if self.handheld_mode { 115.0 } else { 200.0 };
        let mut shadows = Vec::with_capacity(sim.racers.len());
        for (ri, r) in sim.racers.iter().enumerate() {
            let bounds = Bounds {
                center: r.pos + v3(0.0, 1.0, 0.0),
                half: v3(2.6, 1.8, 2.6),
            };
            if r.eliminated || (ri > 0 && !view.sees(bounds, racer_reach)) {
                continue;
            }
            // A rival between the camera and the player would fill the screen; skip it.
            if ri > 0 && r.pos.xz_dist_sq(self.cam_pos) < 5.0 * 5.0 {
                continue;
            }
            let road = road_pose(&sim.track, r);
            if r.style != AiStyle::Ghost {
                shadows.push(road);
            }
            let world = road.mul(M4::rot_z(r.roll));
            let glow = if r.nitro_active_t > 0.0 {
                1.0
            } else if r.mini_boost_t > 0.0 || r.pad_boost_t > 0.0 {
                0.65
            } else {
                0.0
            };
            let fast_ai_lod = self.handheld_mode && ri > 0;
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
                fast_ai_lod,
                false,
            );
        }

        // 5. Single-draw batched Skidmarks + Sleek Sparks + Smoke Puffs!
        let cam_up = V3::UP;
        self.draw_fx_batch(sim, &shadows, cam_right, cam_up, frame_dt);

        self.end_pass(fb_w, fb_h);
    }

    /// Renders the Sunlit Bund Waterfront Showroom Turntable (for Title & Garage Workshop!)
    /// featuring your actual Blender kart + Oriental Pearl Tower & Lujiazui skyline gleaming across the river!
    pub fn draw_showroom_3d(
        &mut self,
        reg: &Registry,
        kart: &KartInstance,
        orbit_yaw: f32,
        _time_s: f32,
        cam: ShowCam,
        vp_x: i32,
        vp_y: i32,
        vp_w: i32,
        vp_h: i32,
        fb_w: i32,
        fb_h: i32,
    ) {
        self.last_draws = 0;
        self.last_tris = 0;
        if self.baked.is_none() {
            let sh = reg.track("shanghai_bund");
            let geom = TrackGeom::build(sh, reg.kit(&sh.kit));
            self.ensure_track_baked(reg, sh, &geom, false);
        }

        let frame_right = cam.x < 0.0;
        let eye = v3(cam.x, cam.y, cam.dist);
        let tgt = v3(cam.x * 0.90, cam.tgt_y, 0.0);
        self.begin_pass(eye, tgt, cam.fov, vp_x, vp_y, vp_w, vp_h, rgb(0xE4CBBB), 28.0, 170.0);

        let white = self.white_tex.tex;
        // Bund waterfront granite plaza & turntable
        let pm = self.plaza_mesh.mesh;
        let pt = self.plaza_mesh.tris;
        self.draw_raw(pm, pt, white, rgb(0xFFFFFF), M4::IDENTITY);

        // Dedicated panoramic Oriental Pearl Tower + Lujiazui skyline cleanly across the Huangpu River!
        if let Some((gm, gt)) = self.showroom_skyline.as_ref().map(|g| (g.mesh, g.tris)) {
            let pal = self
                .baked
                .as_ref()
                .and_then(|b| b.palette_tex.as_ref())
                .map(|t| t.tex)
                .unwrap_or(white);
            let sx = if frame_right { 2.0 } else { -8.0 };
            self.draw_raw(gm, gt, pal, rgb(0xFFFFFF), M4::translate(v3(sx, 0.0, 0.0)));
        }

        // Showcase Kart on turntable!
        let kart_world = M4::translate(v3(0.0, 0.02, 0.0)).mul(M4::rot_y(orbit_yaw));
        self.draw_kart_instance(
            reg,
            &kart.vehicle_id,
            &kart.paint,
            &kart.flame,
            [
                kart.upgrades.engine,
                kart.upgrades.wheels,
                kart.upgrades.nitro,
                kart.upgrades.ecu,
            ],
            kart.clunker,
            kart_world,
            0.0,
            0.0,
            0.0,
            0.0,
            false,
            false,
            false,
            true,
        );

        self.end_pass(fb_w, fb_h);
    }
}

/// Centre UV of a solid white 3×3 block in the palette, if it has one.
fn palette_white_uv(path: &std::path::Path) -> Option<[f32; 2]> {
    let c = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    unsafe {
        let img = ffi::LoadImage(c.as_ptr());
        if img.data.is_null() {
            return None;
        }
        let (w, h) = (img.width, img.height);
        let cols = ffi::LoadImageColors(img);
        let px = std::slice::from_raw_parts(cols, (w * h).max(0) as usize);
        let white = |x: i32, y: i32| {
            let p = px[(y * w + x) as usize];
            p.r >= 250 && p.g >= 250 && p.b >= 250 && p.a == 255
        };
        let mut found = None;
        'scan: for y in 1..h - 1 {
            for x in 1..w - 1 {
                if (-1..=1).all(|dy| (-1..=1).all(|dx| white(x + dx, y + dy))) {
                    found = Some([(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32]);
                    break 'scan;
                }
            }
        }
        ffi::UnloadImageColors(cols);
        ffi::UnloadImage(img);
        found
    }
}

impl Renderer3D {
    /// Where a world point lands on the 640×480 logical screen in the last 3D
    /// pass, and its distance from the camera; `None` behind the camera.
    pub fn project(&self, p: V3) -> Option<(f32, f32, f32)> {
        let m = self.cur_vp.0;
        let x = m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12];
        let y = m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13];
        let w = m[3] * p.x + m[7] * p.y + m[11] * p.z + m[15];
        if w < 0.5 {
            return None;
        }
        Some((
            (x / w * 0.5 + 0.5) * crate::ui::W,
            (0.5 - y / w * 0.5) * crate::ui::H,
            (p - self.cam_pos).len(),
        ))
    }
}

/// Showroom camera: `x` shifts the kart sideways on screen (negative puts it
/// on the right), `tgt_y` above the kart's centre pushes it down the frame.
#[derive(Clone, Copy, Debug)]
pub struct ShowCam {
    pub x: f32,
    pub y: f32,
    pub tgt_y: f32,
    pub dist: f32,
    pub fov: f32,
}

impl ShowCam {
    /// Lobby: kart standing on the plaza at the lower right.
    pub const LOBBY: ShowCam = ShowCam {
        x: -1.78,
        y: 2.1,
        tgt_y: 1.02,
        dist: 6.65,
        fov: 38.0,
    };
    /// Garage: kart centred on the turntable.
    pub const GARAGE: ShowCam = ShowCam {
        x: -0.12,
        y: 1.85,
        tgt_y: 0.62,
        dist: 5.6,
        fov: 38.0,
    };
    /// Behind menu panels.
    pub const BACKDROP: ShowCam = ShowCam {
        x: -1.3,
        y: 1.9,
        tgt_y: 0.7,
        dist: 6.0,
        fov: 38.0,
    };
}

impl Drop for Renderer3D {
    fn drop(&mut self) {
        if let Some(rt) = self.fbo.take() {
            unsafe { ffi::UnloadRenderTexture(rt) };
        }
        unsafe { ffi::UnloadShader(self.shader) };
    }
}
