//! CityCart 3D renderer with:
//! - Fixed GLSL 330 / GLSL ES 3.00 (`precision` before `out`) / GLSL ES 1.00 shaders
//! - Direct `rlgl` VAO + uniform binding (zero `ffi::DrawMesh` / `LoadMaterialDefault` overhead)
//! - Explicit `rlViewport` + `M4::perspective` / `M4::look_at` (pixel-exact on macOS HiDPI & 448x336 FBO)
//! - A waterfront panorama, sunlight projected from static meshes, textured asphalt and facades,
//!   one atlas batch for tire marks, drift smoke, directional sparks, and layered exhaust.

use crate::economy::{KartInstance, RaceMode};
use crate::glb::{
    load_static_cpu_glb, load_texture_file, load_texture_repeat, load_vehicle_glb, CpuMesh, GpuMesh, OwnedTexture,
    VehicleModel,
};
use crate::m3::{color_f32, parse_hex_color, rgb, v3, wrap_angle, M4, V3};
use crate::registry::{Registry, TrackDef};
use crate::sim::{grid_lat, grid_s, AiStyle, BoostFxKind, Particle, ParticleKind, RaceSession, Racer};
use crate::track::{BuildingPlacement, PracticeArena, TrackGeom};
use raylib_sys::{self as ffi, Color, RenderTexture2D, Shader, Texture2D};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::CString;
use std::rc::Rc;

mod bridges;
mod city;
mod district;
use city::{Chunk, Kind};
mod paving;
mod cosmetics;
mod riders;
mod sunlight;

const GLES: bool = cfg!(any(feature = "gizlet-os", target_os = "emscripten"));
const MAX_SKIDS: usize = 96;
/// Length of track per roadside-prop batch.
const PROP_CHUNK_M: f32 = 40.0;
const FX_TILE: usize = 32;
const FX_COLS: usize = 4;
const FX_ROWS: usize = 2;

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
uniform float panorama;
#ifdef GL_ES
uniform mediump float portrait;
#else
uniform float portrait;
#endif
uniform vec3 shadowMap;
uniform float cityTime;
varying vec2 vUV;
varying vec4 vCol;
varying vec3 vLight;
varying vec3 vRim;
varying float vFog;
varying vec3 vShadow;
void main() {
    vec3 wPos = (matModel * vec4(vertexPosition, 1.0)).xyz;
    vec3 n = normalize((matModel * vec4(vertexNormal, 0.0)).xyz);
    vUV = vertexTexCoord;
    vCol = vertexColor * colDiffuse;
    gl_Position = mvp * vec4(vertexPosition, 1.0);
    vShadow = vec3((wPos.xz - wPos.y * sunDir.xz / sunDir.y - shadowMap.xy) * shadowMap.z,
                   shadowMap.z > 0.0 ? (wPos.y + 0.95) / 96.0 : 1.0);
    if (panorama > 0.5) {
        vLight = vec3(1.0);
        vRim = vec3(0.0);
        vFog = 0.0;
        return;
    }
    float ndl = dot(n, sunDir);
    float lit = smoothstep(-0.12, 0.14, ndl) * 0.56 + smoothstep(0.30, 0.56, ndl) * 0.44;
    vec3 light = mix(shadeCol, sunCol, lit) + skyCol * (0.45 + 0.55 * max(n.y, -0.2));
    vLight = light + vec3(emissive);
    if (rimAmt > 0.0) {
        vec3 viewD = normalize(camPos - wPos);
        float rr = 1.0 - max(dot(n, viewD), 0.0);
        vRim = vec3(1.0, 0.91, 0.78) * smoothstep(0.54, 0.93, rr) * rimAmt * (0.32 + 0.45 * lit);
    } else {
        vRim = vec3(0.0);
    }
    float dist = length(camPos - wPos);
    // Soft key and cool fill for the driver's curved facial features.
    // All materials and the eye reflections stay in a single vertex-lit draw.
    if (portrait > 0.5) {
        float key = max(dot(n, normalize(vec3(0.56, 0.72, 0.76))), 0.0);
        float fill = max(dot(n, normalize(vec3(-0.82, 0.18, 0.54))), 0.0);
        vLight = vec3(.825,.803,.815) + vec3(.211,.20,.19)*key
               + vec3(.086,.091,.116)*fill;
    }
    // District materials use small integer tags in otherwise opaque alpha.
    // Reflect the camera ray per vertex, then re-use the colour varying.
    float tag = vertexColor.a * 255.0;
    if (tag > 0.5 && tag < 8.5 && portrait == 0.0) {
        if (tag < 3.5 || tag > 6.5) {
            vec3 ray = tag > 7.5 ? wPos - camPos : reflect(wPos - camPos, n);
            vCol = vec4(ray, tag + 1.0);
            vRim = vec3(0.0, 0.0, cityTime);
        } else {
            float wave = sin(wPos.y * .26 - cityTime * 2.0);
            vCol.a = 1.0;
            if (tag < 4.5) {
                // The Sphere and the stacked holographic display.
                float band = .5 + .5 * sin(cityTime * 2.0 - vUV.y * 31.416);
                vLight = vec3(1.12,1.12,1.24) + vec3(.34,.60,.45) * band;
                vRim = vec3(.09,.21,.27) * band * band;
            } else if (tag < 5.5) {
                vLight = vec3(1.27,1.22,1.19) + .09 * wave;
                vRim = vec3(.028,.018,.004);
            } else {
                // Transparent guide strips on the magnetic rail structures.
                vLight = vec3(1.15,1.3,1.5);
                vRim = vec3(.06,.20,.29) * (.65 + .35*wave);
                vCol.a = .48 + .17 * wave;
            }
            vShadow.z = 1.0;
        }
    }
    vFog = smoothstep(fogStart, fogEnd, dist) * (vCol.a > 7.5 ? 0.08 : 0.84);
}
"#;

const FS_BODY: &str = r#"
varying vec2 vUV;
varying vec4 vCol;
varying vec3 vLight;
varying vec3 vRim;
varying float vFog;
varying vec3 vShadow;
uniform sampler2D texture0;
uniform sampler2D shadowHeight;
uniform sampler2D skyline;
uniform vec3 fogCol;
uniform float alphaScale;
uniform float mipBias;
#ifdef GL_ES
uniform mediump float portrait;
#else
uniform float portrait;
#endif
void main() {
    vec4 tex = texture2D(texture0, vUV, mipBias);
    // Negative U marks the vertex-coloured return faces and the racing suit.
    if (portrait > 0.0 && vUV.x < 0.0) tex = vec4(1.0);
    // Eye paint and lashes are separate curved layers in the same indexed
    // mesh. Reject their empty texels before they can cover the iris or face.
    if (portrait > 0.5) {
        if (tex.a < 0.36) discard;
        tex.a = 1.0;
    }
    vec3 lit = tex.rgb * vCol.rgb * vLight + vRim;
    float opacity = vCol.a;
    if (vCol.a > 1.5) {
        // Mirror the same two skyline halves as the sky cylinder. The
        // piecewise azimuth keeps high-frequency trig out of the fragment pass.
        // Scale first: even on mediump hardware the squared distance to
        // the far shore must not overflow.
        vec3 ray = vCol.rgb * .03125;
        float x = abs(ray.x) / (abs(ray.x) + abs(ray.z) + .0003);
        float azimuth = sign(ray.x) * (ray.z < 0.0 ? 2.0-x : x);
        float up = max(ray.y,0.0) * inversesqrt(max(dot(ray.xz,ray.xz),.0001));
        float u = 1.0 - abs(fract(.24 - .25 * azimuth) * 2.0 - 1.0);
        float v = .88 - 1.25 * up;
        float edge = abs(vUV.x - .5);
        float flow = fract(vUV.y * 4.0 + vRim.z * .15915);
        float ripple = abs(flow - .5) * 2.0 - .5;
        float grain = tex.g - .32;
        vec3 sky = texture2D(skyline, vec2(u + .003 * ripple, clamp(v + .08 * grain + .013 * ripple,.08,.89))).rgb;
        float fresnel = clamp(.93 - .82 * up, .18, .83);
        opacity = 1.0;
        if (vCol.a > 8.5) {
            // At the far end of the tide line the raised timber deck must
            // disappear with its supports instead of hanging across the sky.
            lit = mix(tex.rgb * vLight, sky, smoothstep(5.,8.,length(ray)));
        } else if (vCol.a < 2.5) {
            // A thin film of rain with faint pools near the kerbs.
            float sheen = (.23 + edge*.46) * fresnel;
            lit = mix(tex.rgb * vLight, sky * vec3(.73,.84,1.0), sheen);
        } else if (vCol.a < 3.5 || vCol.a > 7.5) {
            // Shallow tidal water; submerged sleepers and two parallel rails.
            lit = mix(vec3(.075,.455,.58), sky, fresnel * .91);
            lit += vec3(.03,.049,.053) * ripple;
            if (vCol.a < 3.5) {
                float d = abs(edge - .152);
                float ties = (1.0 - smoothstep(.07,.13,abs(fract(vUV.y*12.0)-.5))) * smoothstep(.018,.072,up);
                lit = mix(lit,vec3(.13,.22,.24),ties * .57 * (1.0-smoothstep(.20,.21,edge)));
                lit = mix(lit,vec3(.075,.19,.26),1.0-smoothstep(.012,.015,d));
                lit = mix(lit,vec3(.90,.89,.71),1.0-smoothstep(.006,.009,d));
                lit = mix(lit,vec3(1.0,.98,.91),1.0-smoothstep(.001,.004,d));
                lit += vec3(.45,.43,.30) * smoothstep(.391,.420,edge);
            }
        } else {
            // Translucent elevated guideway. Bright edge traces stay readable
            // against the lower deck, even on banked sections.
            float rail = 1.0 - smoothstep(.006,.010,abs(edge-.388));
            float joint = 1.0 - smoothstep(.006,.026,abs(fract(vUV.y * 3.0)-.5));
            float seam = 1.0 - smoothstep(.002,.006,abs(edge-.227));
            float dash = (1.0-smoothstep(.005,.010,edge))*step(.46,fract(vUV.y*3.0));
            vec3 neon = mix(vec3(.08,.94,1.0),vec3(1.0,.18,.63),step(.5,vUV.x));
            lit = vec3(.024,.093,.23) + sky * (.11 + fresnel * .27) + neon*(.19*joint + .24*edge + .42*seam);
            lit = mix(lit, neon, rail);
            lit = mix(lit, vec3(.45,.88,1.),dash*.73);
            opacity = .77 + .20 * rail;
        }
    }
    float shadow = 0.0;
    if (vShadow.z < 1.0) {
        // Compare each of four neighbouring depths before averaging the shade.
        vec2 dp = vec2(0.5 / 2048.0);
        vec4 lightDepths = vec4(texture2D(shadowHeight, vShadow.xy + dp).r,
                               texture2D(shadowHeight, vShadow.xy - dp).r,
                               texture2D(shadowHeight, vShadow.xy + vec2(dp.x, -dp.y)).r,
                               texture2D(shadowHeight, vShadow.xy + vec2(-dp.x, dp.y)).r);
        shadow = dot(smoothstep(vec4(0.0), vec4(0.080), lightDepths - vShadow.z), vec4(0.25));
    }
    lit *= mix(vec3(1.0), vec3(0.66, 0.75, 0.86), shadow);
    vec3 rolled = lit / (vec3(1.0) + max(lit - vec3(0.87), vec3(0.0)) * 0.56);
    vec3 outCol = mix(rolled, fogCol, vFog);
    FRAG = vec4(outCol, tex.a * opacity * alphaScale);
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
    panorama: i32,
    portrait: i32,
    shadow_height: i32,
    city_time: i32,
    skyline: i32,
    shadow_map: i32,
    alpha_scale: i32,
    mip_bias: i32,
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
            panorama: loc("panorama"),
            portrait: loc("portrait"),
            shadow_height: loc("shadowHeight"),
            city_time: loc("cityTime"),
            skyline: loc("skyline"),
            shadow_map: loc("shadowMap"),
            alpha_scale: loc("alphaScale"),
            mip_bias: loc("mipBias"),
        }
    }
}

pub struct BakedTrack3D {
    pub track_id: String,
    city_gp: bool,
    pub road_mesh: Option<GpuMesh>,
    pub road_tex: Option<OwnedTexture>,
    paving: Option<paving::Paving>,
    pub ground_mesh: Option<GpuMesh>,
    ground_tex: Option<OwnedTexture>,
    shadows: Option<sunlight::HeightMap>,
    /// Roadside props cut into PROP_CHUNK_M stretches so far ones can be culled.
    props_chunks: Vec<(Bounds, GpuMesh)>,
    /// Buildings and props share a draw per stretch. Landmarks retain a longer sightline.
    building_chunks: Vec<Chunk>,
    mirrored: bool,
    pub palette_tex: Option<Rc<OwnedTexture>>,
    bridge_leaf:Option<GpuMesh>,
    glass: Option<GpuMesh>,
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

#[derive(Clone, Copy)]
enum FxTile {
    Solid,
    Rubber,
    Smoke,
    Spark,
    Glow,
    Flash,
    Jet,
    Contact,
}

impl FxTile {
    fn uv(self) -> [[f32; 2]; 4] {
        let index = self as usize;
        let u = (index % FX_COLS) as f32;
        let v = (index / FX_COLS) as f32;
        // Inset half an atlas texel so bilinear filtering never samples an adjacent tile.
        let inset = 0.5 / FX_TILE as f32;
        let u0 = (u + inset) / FX_COLS as f32;
        let u1 = (u + 1.0 - inset) / FX_COLS as f32;
        let v0 = (v + inset) / FX_ROWS as f32;
        let v1 = (v + 1.0 - inset) / FX_ROWS as f32;
        [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
    }
}

#[derive(Clone, Copy)]
struct Exhaust {
    world: M4,
    road: M4,
    sockets: [Option<V3>; 2],
    power: f32,
    phase: f32,
    tint: Color,
    cue: Option<(BoostFxKind, f32)>,
}

#[derive(Clone, Copy)]
struct FxView {
    right: V3,
    up: V3,
    forward: V3,
}

fn fx_alpha(mut color: Color, alpha: f32) -> Color {
    color.a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    color
}

fn fx_mix(a: Color, b: Color, amount: f32) -> Color {
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * amount) as u8;
    Color {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: 255,
    }
}

fn fx_quad(points: [V3; 4], tile: FxTile, color: Color) {
    unsafe {
        ffi::rlColor4ub(color.r, color.g, color.b, color.a);
        for (p, [u, v]) in points.into_iter().zip(tile.uv()) {
            ffi::rlTexCoord2f(u, v);
            ffi::rlVertex3f(p.x, p.y, p.z);
        }
    }
}

fn fx_billboard(center: V3, u: V3, v: V3, tile: FxTile, color: Color) {
    fx_quad(
        [center - u - v, center + u - v, center + u + v, center - u + v],
        tile,
        color,
    );
}

fn fx_ribbon(start: V3, end: V3, across: V3, tile: FxTile, color: Color) {
    fx_quad(
        [start - across, end - across, end + across, start + across],
        tile,
        color,
    );
}

fn draw_fx_particle(pt: &Particle, view: FxView, boost_tint: Color, flash_tint: Color) -> usize {
    if pt.max_life <= 0.0 {
        return 0;
    }
    let remaining = (pt.life / pt.max_life).clamp(0.0, 1.0);
    let age = 1.0 - remaining;
    match pt.kind {
        ParticleKind::DriftSmoke | ParticleKind::ClunkerSmoke => {
            let drift = pt.kind == ParticleKind::DriftSmoke;
            let width = pt.size * (0.74 + age * 1.65);
            let turn = (pt.vel.x + pt.vel.z * 0.5).sin() * (0.18 + age * 0.32);
            let (sin, cos) = turn.sin_cos();
            let side = view.right * cos + view.up * sin;
            let up = view.up * cos - view.right * sin;
            let ash = if drift { 0xCCD9E3 } else { 0xAEB6C5 };
            let opacity = remaining * remaining.sqrt() * smooth(0.0, 0.12, age) * if drift { 0.57 } else { 0.48 };
            fx_billboard(
                pt.pos,
                side * width,
                up * (width * if drift { 0.62 } else { 0.82 }),
                FxTile::Smoke,
                fx_alpha(rgb(ash), opacity),
            );
        }
        ParticleKind::Spark | ParticleKind::ContactSpark | ParticleKind::NitroFlame => {
            let local_vel = pt.vel - view.forward * pt.vel.dot(view.forward);
            let axis = if local_vel.len_sq() > 0.12 {
                local_vel.norm()
            } else {
                view.right
            };
            let side = view.forward.cross(axis);
            let contact = pt.kind == ParticleKind::ContactSpark;
            let boost = pt.kind == ParticleKind::NitroFlame;
            let color = if contact {
                rgb(if remaining > 0.52 { 0xFFA745 } else { 0xEB722C })
            } else if boost {
                boost_tint
            } else {
                rgb(if remaining > 0.64 { 0xD7F6FF } else { 0x51BAF5 })
            };
            let scale = pt.size * (0.54 + 0.46 * remaining);
            let length = scale
                * if contact {
                    3.5
                } else if boost {
                    3.1
                } else {
                    2.5
                };
            fx_ribbon(
                pt.pos - axis * length,
                pt.pos + axis * (scale * 0.48),
                side * (scale * if contact { 0.64 } else { 0.55 }),
                FxTile::Spark,
                fx_alpha(color, remaining * 0.90),
            );
            if contact {
                fx_billboard(
                    pt.pos + axis * (scale * 0.16),
                    view.right * (scale * 0.68),
                    view.up * (scale * 0.57),
                    FxTile::Flash,
                    fx_alpha(rgb(0xFFF3B4), remaining * 0.93),
                );
                return 2;
            }
        }
        ParticleKind::ImpactFlash => {
            let radius = pt.size * (0.55 + 0.9 * age);
            fx_billboard(
                pt.pos,
                view.right * radius,
                view.up * radius * 0.72,
                FxTile::Glow,
                fx_alpha(rgb(0xFFA545), remaining * 0.88),
            );
            fx_billboard(
                pt.pos,
                view.right * (radius * 0.78),
                view.up * (radius * 0.61),
                FxTile::Flash,
                fx_alpha(rgb(0xFFF4D2), remaining.powf(1.32) * 0.95),
            );
            return 2;
        }
        ParticleKind::BoostFlash => {
            // Twin nozzle flares have the sharp highlights. The expanding
            // spot farther back is just light left in the wake.
            let radius = pt.size * (0.63 + age);
            fx_billboard(
                pt.pos,
                view.right * radius * 1.28,
                view.up * radius * 0.54,
                FxTile::Glow,
                fx_alpha(flash_tint, remaining.powi(2) * 0.57),
            );
        }
        ParticleKind::CoinBurst => {
            let radius = pt.size * (0.40 + 0.60 * remaining);
            fx_billboard(
                pt.pos,
                view.right * radius,
                view.up * radius,
                FxTile::Flash,
                fx_alpha(rgb(0xFFE68F), remaining * 0.84),
            );
        }
    }
    1
}

fn boost_envelope(kind: BoostFxKind, age: f32) -> (Color, f32, f32, f32) {
    let (tint, attack, tail, extra_reach, extra_width) = match kind {
        BoostFxKind::Mini => (0xFFB348, 0.13, 0.36, 1.00, 0.15),
        BoostFxKind::Double => (0xFF8B4F, 0.19, 0.52, 1.95, 0.25),
        BoostFxKind::Launch => (0xFFD979, 0.20, 0.57, 1.22, 0.29),
        BoostFxKind::Pad => (0x69F6ED, 0.16, 0.43, 1.48, 0.22),
        BoostFxKind::Nitro => (0xBFEFFF, 0.20, 0.58, 1.62, 0.25),
    };
    let ignition = 1.0 - smooth(0.014, attack, age);
    let wake = 1.0 - smooth(0.045, tail, age);
    (rgb(tint), ignition, wake * extra_reach, wake * extra_width)
}

fn draw_boost_wake(road: M4, kind: BoostFxKind, age: f32, tint: Color) -> usize {
    let (lifetime, spread, layers) = match kind {
        BoostFxKind::Mini => (0.22, 0.80, 1),
        BoostFxKind::Double => (0.34, 1.15, 2),
        BoostFxKind::Launch => (0.36, 1.40, 2),
        BoostFxKind::Pad => (0.31, 1.30, 2),
        BoostFxKind::Nitro => (0.37, 1.25, 2),
    };
    let cross = road.transform_dir(v3(1.0, 0.0, 0.0));
    let mut quads = 0;
    for wave in 0..layers {
        let phase = (age - wave as f32 * 0.075) / lifetime;
        if !(0.0..1.0).contains(&phase) {
            continue;
        }
        let fade = (1.0 - phase) * smooth(0.0, 0.10, phase);
        let rear = -1.05 - phase * 2.35 - wave as f32 * 0.34;
        let across = 0.62 + phase * spread;
        for side in [-1.0, 1.0] {
            let outer = road.transform_point(v3(side * across, 0.080, rear - 0.79));
            let nose = if kind == BoostFxKind::Pad {
                // A pad leaves paired ground traces rather than an exhaust chevron.
                v3(side * across, 0.080, rear + 0.53)
            } else {
                v3(side * across * 0.58, 0.080, rear + 0.14)
            };
            let inner = road.transform_point(nose);
            fx_ribbon(
                outer,
                inner,
                cross * (0.13 + phase * 0.12),
                FxTile::Spark,
                fx_alpha(tint, 0.91 * fade),
            );
            quads += 1;
        }
    }
    quads
}

fn draw_exhaust(exhaust: Exhaust, view: FxView, time: f32) -> usize {
    let back = exhaust.world.transform_dir(v3(0.0, 0.0, -1.0));
    let lift = exhaust.world.transform_dir(V3::UP);
    let side = back.cross(view.forward);
    let side = if side.len_sq() > 0.01 { side.norm() } else { view.right };
    let flicker = (time * 51.0 + exhaust.phase).sin() * 0.11 + (time * 79.0 + exhaust.phase).sin() * 0.055;
    let (cue_tint, ignition, reach, spread) =
        exhaust
            .cue
            .map(|(kind, age)| boost_envelope(kind, age))
            .unwrap_or((exhaust.tint, 0.0, 0.0, 0.0));
    let nitro_cue = exhaust.cue.is_some_and(|(kind, _)| kind == BoostFxKind::Nitro);
    let tint = fx_mix(
        exhaust.tint,
        cue_tint,
        if nitro_cue {
            ignition * 0.32
        } else {
            (spread * 5.0).min(1.0)
        },
    );
    let intensity = smooth(0.02, 0.84, exhaust.power + spread * 1.65).max(ignition * 0.90);
    let length = (1.30 + exhaust.power * 2.05 + reach) * (1.0 + flicker);
    let width = 0.19 + exhaust.power * 0.29 + spread;
    let floor = exhaust.road.transform_point(v3(0.0, 0.085, -1.55));
    fx_billboard(
        floor,
        exhaust.road.transform_dir(v3(0.91 + spread, 0.0, 0.0)),
        exhaust.road.transform_dir(v3(0.0, 0.0, 1.18 + reach * 0.27)),
        FxTile::Glow,
        fx_alpha(tint, intensity * (exhaust.power * 0.21 + ignition * 0.27)),
    );
    let mut quads = 1;
    if let Some((kind, age)) = exhaust.cue {
        quads += draw_boost_wake(exhaust.road, kind, age, tint);
    }
    for socket in exhaust.sockets.into_iter().flatten() {
        let pos = exhaust.world.transform_point(socket);
        let tail = pos + back * length + lift * (0.11 + exhaust.power * 0.14);
        let glow = pos + back * 0.32;
        fx_ribbon(pos, tail, side * width, FxTile::Jet, fx_alpha(tint, intensity * 0.91));
        fx_ribbon(
            pos + back * 0.05,
            pos.lerp(tail, 0.52 + ignition * 0.12),
            side * (width * (0.41 + ignition * 0.16)),
            FxTile::Jet,
            fx_alpha(rgb(0xF2FCFF), intensity * 0.98),
        );
        fx_billboard(
            glow,
            view.right * (width * 0.83),
            view.up * (width * 0.67),
            FxTile::Glow,
            fx_alpha(tint, intensity * 0.52),
        );
        quads += 3;
        if ignition > 0.03 {
            let radius = 0.34 + ignition * 0.20 + spread * 0.48;
            let flare = pos + back * 0.36 + lift * 0.08;
            fx_billboard(
                flare,
                view.right * radius,
                view.up * radius * 0.74,
                FxTile::Glow,
                fx_alpha(tint, ignition * 0.88),
            );
            fx_billboard(
                flare,
                view.right * (radius * 0.84),
                view.up * (radius * 0.51),
                FxTile::Flash,
                fx_alpha(rgb(0xFFF9DC), ignition),
            );
            quads += 2;
        }
    }
    quads
}

pub struct Renderer3D {
    shader: Shader,
    locs: ShaderLocs,
    white_tex: OwnedTexture,
    horizon: Option<(GpuMesh, OwnedTexture)>,
    fx_tex: OwnedTexture,
    pub handheld_mode: bool,
    // Stock body first, then cosmetics in the vehicle manifest's order.
    vehicles: HashMap<String, Vec<VehicleModel>>,
    /// Handheld rival LOD (`ai_glb`), when a vehicle ships one.
    pub ai_vehicles: HashMap<String, VehicleModel>,
    riders: riders::Riders,
    livery: Vec<cosmetics::Decals>,
    rimmed: HashMap<u8, GpuMesh>,
    pub parts: HashMap<String, GpuMesh>,
    visible_city: Vec<city::Visible>,
    horizon_id: String,
    coin_mesh: GpuMesh,
    coin_uses_atlas: bool,
    gate_mesh: GpuMesh,
    shadow_mesh: GpuMesh,
    plaza_mesh: GpuMesh,
    showroom_skyline: Option<GpuMesh>,
    showroom_palette: Rc<OwnedTexture>,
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

fn push_flat_rect(mesh: &mut CpuMesh, x: [f32; 2], z: [f32; 2], y: f32, color: [u8; 4]) {
    let uv = |x, z| [x / 14.0, z / 14.0];
    push_quad_uv(
        mesh,
        v3(x[0], y, z[0]),
        v3(x[0], y, z[1]),
        v3(x[1], y, z[1]),
        v3(x[1], y, z[0]),
        V3::UP,
        [uv(x[0], z[0]), uv(x[0], z[1]), uv(x[1], z[1]), uv(x[1], z[0])],
        color,
    );
}

fn append_building(mesh: &mut CpuMesh, source: &CpuMesh, placement: &BuildingPlacement) {
    let s = placement.scale;
    let transform = M4::translate(placement.pos)
        .mul(M4::rot_y(placement.yaw))
        .mul(M4::scale(v3(s, s, s)));
    mesh.append_transformed(source, transform, None);
}

fn push_yard_grandstand(mesh: &mut CpuMesh, arena: PracticeArena) {
    let x = -arena.half_width * 0.42;
    let z = arena.half_length + 8.0;
    let concrete = [185, 187, 171, 255];
    let steel = [58, 84, 99, 255];
    let canopy = [224, 223, 190, 255];
    let trim = [227, 145, 69, 255];

    // A low roofed stand with an aisle down the middle.
    for row in 0..5 {
        let top = 0.85 + 0.77 * row as f32;
        let depth = z + 3.1 * row as f32;
        push_box(
            mesh,
            v3(x, (top - 0.35) * 0.5, depth),
            v3(28.5, (top + 0.35) * 0.5, 1.56),
            concrete,
        );
        let seat = if row % 2 == 0 {
            [57, 150, 151, 255]
        } else {
            [71, 173, 166, 255]
        };
        for side in [-1.0, 1.0] {
            let seats_x = x + side * 14.8;
            push_box(mesh, v3(seats_x, top + 0.17, depth + 0.45), v3(12.5, 0.17, 0.56), seat);
            push_box(mesh, v3(seats_x, top + 0.46, depth + 0.95), v3(12.5, 0.28, 0.16), seat);
        }
        push_box(mesh, v3(x, top + 0.025, depth - 1.26), v3(1.55, 0.025, 0.16), canopy);
    }

    let rear = z + 15.4;
    let lip = z + 0.8;
    for dx in [-25.0, -8.0, 8.0, 25.0] {
        push_box(mesh, v3(x + dx, 4.15, rear - 0.8), v3(0.21, 4.38, 0.24), steel);
        push_box(
            mesh,
            v3(x + dx, 7.55, (rear + lip) * 0.5),
            v3(0.19, 0.13, (rear - lip) * 0.5),
            steel,
        );
    }
    push_box(mesh, v3(x, 7.95, lip), v3(30.0, 0.36, 0.32), trim);
    push_box(mesh, v3(x, 8.91, rear), v3(30.0, 0.22, 0.31), steel);
    push_quad(
        mesh,
        v3(x - 30.0, 8.27, lip),
        v3(x - 30.0, 9.12, rear),
        v3(x + 30.0, 9.12, rear),
        v3(x + 30.0, 8.27, lip),
        v3(0.0, 1.0, -0.058).norm(),
        canopy,
    );
    push_quad(
        mesh,
        v3(x + 30.0, 8.00, lip),
        v3(x + 30.0, 8.85, rear),
        v3(x - 30.0, 8.85, rear),
        v3(x - 30.0, 8.00, lip),
        v3(0.0, -1.0, 0.058).norm(),
        steel,
    );
}

fn push_yard_workshop(mesh: &mut CpuMesh, arena: PracticeArena) {
    let x = arena.half_width * 0.34;
    let z = arena.half_length + 19.0;
    let facade = [208, 199, 166, 255];
    let teal = [52, 124, 132, 255];
    let frame = [47, 63, 75, 255];
    let trim = [230, 151, 67, 255];
    let front = z - 7.5;
    push_box(mesh, v3(x, 2.75, z), v3(19.7, 3.06, 7.5), facade);
    push_box(mesh, v3(x, 5.84, z + 0.1), v3(20.4, 0.27, 8.05), teal);
    push_box(mesh, v3(x, 3.97, front - 2.1), v3(20.7, 0.18, 2.65), frame);
    push_box(mesh, v3(x, 3.96, front - 4.75), v3(20.7, 0.17, 0.16), trim);
    for dx in [-18.8, -6.5, 6.5, 18.8] {
        push_box(mesh, v3(x + dx, 1.91, front - 4.32), v3(0.18, 2.15, 0.18), teal);
    }
    for (bay, dx) in [-12.1, 0.0, 12.1].into_iter().enumerate() {
        let bx = x + dx;
        push_box(mesh, v3(bx, 1.55, front - 0.05), v3(4.68, 1.78, 0.10), frame);
        let door = [[84, 114, 123, 255], [84, 132, 129, 255], [98, 116, 125, 255]][bay];
        push_box(mesh, v3(bx, 1.60, front - 0.16), v3(4.25, 1.63, 0.05), door);
        for y in [0.8, 1.45, 2.1, 2.75] {
            push_box(mesh, v3(bx, y, front - 0.22), v3(4.21, 0.06, 0.025), frame);
        }
        push_box(mesh, v3(bx, 4.93, front - 0.09), v3(4.38, 0.39, 0.11), frame);
        for wx in [-2.80, 0.0, 2.80] {
            push_box(
                mesh,
                v3(bx + wx, 4.93, front - 0.22),
                v3(1.31, 0.24, 0.045),
                [118, 184, 190, 255],
            );
        }
    }
}

fn push_yard_fixtures(mesh: &mut CpuMesh, arena: PracticeArena) {
    let w = arena.half_width;
    let l = arena.half_length;
    let post = [74, 90, 99, 255];
    let case = [46, 65, 79, 255];
    let lens = [255, 238, 195, 255];
    let sign = v3(1.0, 7.4, l + 12.0);
    let accent = [78, 189, 187, 255];
    for x in [-5.9, 5.9] {
        push_box(mesh, v3(sign.x + x, 4.7, sign.z), v3(0.25, 5.0, 0.35), post);
    }
    push_box(mesh, sign, v3(7.2, 2.1, 0.42), post);
    push_box(mesh, sign + v3(0.0, 0.0, -0.47), v3(6.9, 1.82, 0.08), case);
    push_box(mesh, sign + v3(0.0, 2.16, 0.0), v3(7.42, 0.14, 0.51), accent);
    for row in 0..2 {
        for col in 0..4 {
            if (row + col) % 2 == 0 {
                let cell = v3(-5.23 + col as f32 * 0.86, -0.42 + row as f32 * 0.86, -0.60);
                push_box(mesh, sign + cell, v3(0.43, 0.43, 0.035), lens);
            }
        }
    }
    for (y, span) in [(0.62, 3.58), (-0.10, 2.86), (-0.80, 2.20)] {
        push_box(mesh, sign + v3(1.91, y, -0.60), v3(span, 0.105, 0.035), accent);
    }

    for side in [-1.0, 1.0] {
        // Twin banks of lamps break up the long boundary silhouette.
        for (x, z, front) in [(side * w * 0.84, l + 8.0, true), (side * (w + 12.0), -l * 0.36, false)] {
            let place = |across, y, inward: f32| {
                if front {
                    v3(x + across, y, z - inward)
                } else {
                    v3(x - side * inward, y, z + across)
                }
            };
            let half = |across, y, depth| {
                if front {
                    v3(across, y, depth)
                } else {
                    v3(depth, y, across)
                }
            };
            push_box(mesh, place(0.0, 0.62, 0.0), half(1.03, 0.97, 0.9), case);
            push_box(mesh, place(0.0, 7.3, 0.0), half(0.24, 7.4, 0.25), post);
            push_box(mesh, place(0.0, 14.24, 0.32), half(3.2, 0.22, 0.33), post);
            for across in [-2.25, 0.0, 2.25] {
                push_box(mesh, place(across, 14.17, 0.65), half(0.94, 0.70, 0.43), case);
                for y in [13.91, 14.42] {
                    push_box(mesh, place(across, y, 1.10), half(0.73, 0.16, 0.045), lens);
                }
            }
        }

        for (i, tz) in [-0.08, 0.05, 0.18].into_iter().enumerate() {
            let x = side * (w + 4.5);
            let z = l * tz;
            let panel = [[72, 160, 163, 255], [228, 153, 76, 255], [76, 116, 160, 255]][i];
            push_box(mesh, v3(x, 3.2, z), v3(0.12, 3.52, 0.12), post);
            let near = x - side * 0.08;
            push_box(mesh, v3(near, 5.11, z + 0.35), v3(0.09, 1.16, 0.84), panel);
            push_box(
                mesh,
                v3(near - side * 0.105, 4.32, z + 0.35),
                v3(0.025, 0.12, 0.63),
                lens,
            );
        }
    }
}

fn make_practice_ground(arena: PracticeArena) -> Option<GpuMesh> {
    let mut mesh = CpuMesh::default();
    let w = arena.half_width;
    let l = arena.half_length;
    push_flat_rect(
        &mut mesh,
        [-w - 320.0, w + 320.0],
        [-l - 320.0, l + 320.0],
        -0.32,
        [108, 132, 115, 255],
    );
    push_flat_rect(&mut mesh, [-w, w], [-l, l], -0.08, [77, 85, 95, 255]);

    // The whole pad is driveable. Fine slab joints give a reference for speed
    // and angle without suggesting a route or blocking a line through the pad.
    let columns = (w / 10.0).ceil().clamp(1.0, 32.0) as usize;
    let rows = (l / 10.0).ceil().clamp(1.0, 32.0) as usize;
    let dx = w * 2.0 / columns as f32;
    let dz = l * 2.0 / rows as f32;
    for row in 0..rows {
        let z = -l + row as f32 * dz;
        for column in 0..columns {
            let x = -w + column as f32 * dx;
            let grain = ((column * 7 + row * 11 + column * row * 3) % 5) as u8;
            push_flat_rect(
                &mut mesh,
                [x + 0.065, x + dx - 0.065],
                [z + 0.065, z + dz - 0.065],
                0.0,
                [99 + grain, 107 + grain, 116 + grain, 255],
            );
        }
    }

    // Low safety walls and reflectors make the boundary readable in both
    // directions. Their inner faces sit exactly on the arena extents.
    let wall = [54, 69, 84, 255];
    let cap = [117, 138, 149, 255];
    let post = [77, 95, 109, 255];
    let reflector = [255, 191, 88, 255];
    let edge_paint = [182, 146, 94, 255];
    for along_x in [true, false] {
        let (span, edge) = if along_x { (w, l) } else { (l, w) };
        let axes = |along, y, across| {
            if along_x {
                v3(along, y, across)
            } else {
                v3(across, y, along)
            }
        };
        let posts = (span / 6.0).ceil().clamp(1.0, 54.0) as usize;
        for side in [-1.0, 1.0] {
            let center = side * (edge + 0.24);
            let stripe = [side * (edge - 1.30), side * (edge - 0.96)];
            let stripe = [stripe[0].min(stripe[1]), stripe[0].max(stripe[1])];
            if along_x {
                push_flat_rect(&mut mesh, [-span + 1.3, span - 1.3], stripe, 0.022, edge_paint);
            } else {
                push_flat_rect(&mut mesh, stripe, [-span + 1.3, span - 1.3], 0.023, edge_paint);
            }
            push_box(&mut mesh, axes(0.0, 0.30, center), axes(span, 0.50, 0.24), wall);
            push_box(&mut mesh, axes(0.0, 0.80, center), axes(span, 0.055, 0.24), cap);
            for i in 0..posts {
                let along = ((i as f32 + 0.5) / posts as f32 * 2.0 - 1.0) * span;
                push_box(&mut mesh, axes(along, 0.41, center), axes(0.21, 0.61, 0.24), post);
                push_box(
                    &mut mesh,
                    axes(along, 0.69, side * (edge - 0.006)),
                    axes(0.54, 0.105, 0.009),
                    reflector,
                );
            }
        }
    }
    push_yard_grandstand(&mut mesh, arena);
    push_yard_workshop(&mut mesh, arena);
    push_yard_fixtures(&mut mesh, arena);
    mesh.upload()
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

/// A run of fabric pit canopies and team panels outside the starting grid.
fn push_paddock(mesh: &mut CpuMesh, track: &TrackGeom, s: f32, side: f32, accent: [u8; 4]) {
    let seg = track.sample(s);
    let face = -seg.right * side;
    let centre = seg.pos + seg.right * (side * (seg.half_width + 8.2));
    let along = V3::UP.cross(face).norm();
    let at = |x: f32, y: f32, z: f32| centre + along * x + V3::UP * y + face * z;
    let ivory = [244, 219, 176, 255];
    let frame = [52, 71, 83, 255];
    // Fold the valance down over the two supports.
    push_quad(
        mesh,
        at(-5.5, 3.3, 0.3),
        at(5.5, 3.3, 0.3),
        at(5.5, 4.35, -3.0),
        at(-5.5, 4.35, -3.0),
        V3::UP,
        ivory,
    );
    push_quad(
        mesh,
        at(-5.5, 4.35, -3.0),
        at(5.5, 4.35, -3.0),
        at(5.5, 3.3, 0.3),
        at(-5.5, 3.3, 0.3),
        -V3::UP,
        frame,
    );
    push_quad(
        mesh,
        at(-5.5, 2.88, 0.3),
        at(5.5, 2.88, 0.3),
        at(5.5, 3.3, 0.3),
        at(-5.5, 3.3, 0.3),
        face,
        accent,
    );
    push_quad(
        mesh,
        at(-5.2, 0.0, -2.8),
        at(5.2, 0.0, -2.8),
        at(5.2, 4.28, -2.8),
        at(-5.2, 4.28, -2.8),
        face,
        frame,
    );
    for dx in [-5.1, 5.1] {
        push_box(mesh, at(dx, 1.55, 0.0), v3(0.10, 1.85, 0.10), frame);
    }
    for (y0, y1, color) in [(-0.24, 0.96, accent), (0.96, 1.13, ivory), (1.13, 1.34, frame)] {
        push_quad(
            mesh,
            at(-5.05, y0, 0.0),
            at(5.05, y0, 0.0),
            at(5.05, y1, 0.0),
            at(-5.05, y1, 0.0),
            face,
            color,
        );
    }
    let flag = at(-4.7, 2.85, 0.08);
    push_box(mesh, flag, v3(0.055, 3.12, 0.055), frame);
    let free = along * 1.25 + face * 0.56;
    let a = flag + V3::UP * 1.04;
    let b = flag + V3::UP * 2.95;
    push_quad(mesh, a, a + free + V3::UP * 0.45, b + free, b, face, accent);
    push_quad(mesh, b, b + free, a + free + V3::UP * 0.45, a, -face, accent);
}

fn push_finish_fence(mesh: &mut CpuMesh, track: &TrackGeom, s: f32, index: usize) {
    let edge = |offset: f32| {
        let seg = track.sample(s + offset);
        seg.pos + seg.right * (seg.half_width + 4.65) + seg.up * 0.2
    };
    let start = edge(0.0);
    let end = edge(8.0);
    let inward = -track.sample(s + 4.0).right;
    let accent = if index % 2 == 0 {
        [48, 130, 143, 255]
    } else {
        [212, 80, 53, 255]
    };
    let steel = [42, 58, 75, 255];
    let warm = [240, 220, 180, 255];
    for (bottom, top, paint) in [(0.0, 0.33, steel), (0.33, 1.21, accent), (1.21, 1.34, warm)] {
        let a = V3::UP * bottom;
        let b = V3::UP * top;
        push_quad(mesh, end + a, start + a, start + b, end + b, inward, paint);
    }
    let pole = start + V3::UP * 2.49;
    push_box(mesh, pole, v3(0.07, 2.6, 0.07), steel);
    let outer = (end - start).norm() * 0.98 + inward * 0.68;
    let a = pole - V3::UP * 0.25;
    let b = pole + V3::UP * 2.55;
    push_quad(mesh, a, b, b + outer, a + outer + V3::UP * 0.52, inward, accent);
    push_quad(mesh, b, a, a + outer + V3::UP * 0.52, b + outer, -inward, accent);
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
    if track.arena.is_some() {
        return M4::translate(v3(racer.pos.x, 0.0, racer.pos.z)).mul(M4::rot_y(racer.visual_yaw));
    }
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

// The camera sits at the centre of the panorama. Mirroring the two halves at
// their shared edges avoids a wrap seam, including during full drift circles.
fn make_horizon(reg: &Registry, id:&str) -> Option<(GpuMesh, OwnedTexture)> {
    let path=reg.root.join("tracks").join(id).join("skyline.png");
    let texture=load_texture_file(if path.is_file(){path}else{reg.root.join("buildings/modern_metro/waterfront.png")}.as_path())?;
    let shore=match id {"beijing_axis"=>0.892,"chongqing_8d"=>0.89,"shanghai_bund"=>0.865,_=>0.855};
    let mut mesh = CpuMesh::default();
    let columns = 64;
    let ring = |i: i32| {
        let t = i as f32 / columns as f32;
        let angle = (t - 0.24) * std::f32::consts::TAU;
        let pos = v3(-angle.sin(), 0.0, angle.cos()) * 260.0;
        (pos, 1.0 - (t * 2.0 - 1.0).abs())
    };
    for i in 0..columns {
        let (a, u0) = ring(i);
        let (b, u1) = ring(i + 1);
        push_quad_uv(
            &mut mesh,
            a - V3::UP * 4.0,
            b - V3::UP * 4.0,
            b + V3::UP * 174.0,
            a + V3::UP * 174.0,
            -a.norm(),
            [[u0, shore], [u1, shore], [u1, 0.0], [u0, 0.0]],
            [255; 4],
        );
        push_quad_uv(
            &mut mesh,
            a - V3::UP * 260.0,
            b - V3::UP * 260.0,
            b - V3::UP * 4.0,
            a - V3::UP * 4.0,
            -a.norm(),
            [[u0, 1.0], [u1, 1.0], [u1, shore], [u0, shore]],
            [255; 4],
        );
    }
    Some((mesh.upload()?, texture))
}

fn make_practice_tex() -> Option<OwnedTexture> {
    const SIDE: usize = 128;
    let mut pixels = vec![255u8; SIDE * SIDE * 4];
    let mut grain = 0x3AA2_F8D9u32;
    for (i, texel) in pixels.chunks_exact_mut(4).enumerate() {
        grain = grain.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (x, y) = (i % SIDE, i / SIDE);
        if !(62..66).contains(&x) || !(62..66).contains(&y) {
            texel[..3].fill(217 + ((grain >> 26) / 2) as u8);
        }
    }
    unsafe {
        let img = ffi::Image {
            data: pixels.as_mut_ptr().cast(),
            width: SIDE as i32,
            height: SIDE as i32,
            mipmaps: 1,
            format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
        };
        let mut tex = ffi::LoadTextureFromImage(img);
        if tex.id == 0 {
            return None;
        }
        ffi::GenTextureMipmaps(&mut tex);
        ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_TRILINEAR as i32);
        ffi::SetTextureWrap(tex, ffi::TextureWrap::TEXTURE_WRAP_REPEAT as i32);
        Some(OwnedTexture { tex })
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn make_fx_tex() -> OwnedTexture {
    let width = FX_COLS * FX_TILE;
    let height = FX_ROWS * FX_TILE;
    let mut pixels = vec![255u8; width * height * 4];
    let tiles = [
        FxTile::Solid,
        FxTile::Rubber,
        FxTile::Smoke,
        FxTile::Spark,
        FxTile::Glow,
        FxTile::Flash,
        FxTile::Jet,
        FxTile::Contact,
    ];
    for (tile_i, tile) in tiles.into_iter().enumerate() {
        for y in 0..FX_TILE {
            for x in 0..FX_TILE {
                let u = x as f32 * (2.0 / (FX_TILE - 1) as f32) - 1.0;
                let v = y as f32 * (2.0 / (FX_TILE - 1) as f32) - 1.0;
                let r = (u * u + v * v).sqrt();
                let t = (u + 1.0) * 0.5;
                let alpha = match tile {
                    FxTile::Solid => 1.0,
                    FxTile::Rubber => 1.0 - smooth(0.48, 1.0, v.abs()),
                    FxTile::Smoke => {
                        let cloud = [
                            (-0.34, -0.14, 0.58, 0.72),
                            (0.12, 0.10, 0.70, 0.92),
                            (0.37, -0.26, 0.45, 0.82),
                        ];
                        let soft = cloud.into_iter().fold(0.0f32, |density, (cx, cy, radius, opacity)| {
                            let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
                            density.max((1.0 - smooth(radius * 0.30, radius, d)) * opacity)
                        });
                        let curl = 0.88 + 0.12 * (u * 10.7 + (v * 12.0).sin() * 1.3).sin().abs();
                        soft * curl * (1.0 - smooth(0.88, 1.0, u.abs().max(v.abs())))
                    }
                    FxTile::Spark => {
                        let half_width = 0.08 + 0.64 * t.powi(2);
                        let feather = 1.0 - smooth(half_width * 0.26, half_width, v.abs());
                        feather * smooth(0.0, 0.76, t) * (1.0 - smooth(0.77, 1.0, t))
                    }
                    FxTile::Glow => (1.0 - smooth(0.0, 0.98, r)).powf(1.55),
                    FxTile::Contact => 1.0 - smooth(0.60, 1.0, (u.powi(4) + v.powi(4)).sqrt()),
                    FxTile::Flash => {
                        let width = u.abs().min(v.abs());
                        let arms = (1.0 - smooth(0.025, 0.18, width)) * (1.0 - smooth(0.05, 0.95, r));
                        let center = 1.0 - smooth(0.03, 0.32, r);
                        arms.max(center)
                    }
                    FxTile::Jet => {
                        let width = (0.45 + 0.55 * (t * std::f32::consts::PI).sin()) * (1.0 - t).sqrt();
                        let feather = 1.0 - smooth(width * 0.24, width.max(0.001), v.abs());
                        feather * smooth(0.0, 0.07, t) * (1.0 - smooth(0.16, 1.0, t))
                    }
                };
                let tx = (tile_i % FX_COLS) * FX_TILE + x;
                let ty = (tile_i / FX_COLS) * FX_TILE + y;
                pixels[(ty * width + tx) * 4 + 3] = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    unsafe {
        let img = ffi::Image {
            data: pixels.as_mut_ptr().cast(),
            width: width as i32,
            height: height as i32,
            mipmaps: 1,
            format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
        };
        let tex = ffi::LoadTextureFromImage(img);
        ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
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
            let load =
                |full: &str, lite: &str| load_vehicle_glb(&v.dir.join(if handheld_mode { lite } else { full }), &[]);
            let bodies = if v.body_kits.is_empty() {
                vec![load(&v.body_glb, &v.lite_glb)?]
            } else {
                v.body_kits
                    .iter()
                    .map(|k| load(&k.body_glb, &k.lite_glb))
                    .collect::<Result<_, _>>()?
            };
            vehicles.insert(v.id.clone(), bodies);
        }
        let crew_dir = reg.root.join("vehicles/common");
        let riders = riders::Riders::load(&crew_dir)?;
        let mut ai_vehicles = HashMap::new();
        if handheld_mode {
            for v in &reg.vehicles {
                if let Some(ai) = &v.ai_glb {
                    let crew = if v.has_rider() {
                        riders::rivals(&crew_dir, v.bicycle())?
                    } else {
                        vec![CpuMesh::default()]
                    };
                    match load_vehicle_glb(&v.dir.join(ai), &crew) {
                        Ok(m) => {
                            ai_vehicles.insert(v.id.clone(), m);
                        }
                        Err(e) => eprintln!("citycart: {}: {e}", v.id),
                    }
                }
            }
        }

        let livery = reg
            .vehicle("kart_base")
            .body_kits
            .iter()
            .map(|k| cosmetics::Decals::load(&k.id))
            .collect::<Result<_, _>>()?;
        let mut rimmed = HashMap::new();
        let mut parts = HashMap::new();
        for p in &reg.parts {
            let path = reg.root.join("parts").join(&p.glb);
            if let Ok(cpu) = load_static_cpu_glb(&path) {
                if p.slot == "wheels" {
                    rimmed.insert(
                        p.min_level,
                        cosmetics::striped(cpu.clone()).upload().ok_or("invalid wheel rim")?,
                    );
                }
                if let Some(gpu) = cpu.upload() {
                    parts.insert(p.id.clone(), gpu);
                }
            }
        }

        let mut showroom = HashMap::new();
        let metro = reg.kit("modern_metro");
        for b in &metro.blocks {
            if matches!(b.id.as_str(),"tower_pearl"|"tower_glass_a"|"street_low_a"|"street_low_b"|"coin"){
                showroom.insert(b.id.as_str(),load_static_cpu_glb(&metro.dir.join(&b.glb))?);
            }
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
        {
            let placements: [(&str, V3, f32, f32); 5] = [
                ("tower_pearl", v3(8.0, -1.68, -76.0), 0.3, 0.57),
                ("tower_glass_a", v3(-12.0, -1.68, -83.0), 0.5, 0.53),
                ("tower_glass_a", v3(24.0, -1.68, -81.0), -0.4, 0.48),
                ("street_low_a", v3(-26.0, -1.8, -58.0), 0.2, 0.72),
                ("street_low_b", v3(36.0, -1.8, -60.0), -0.3, 0.72),
            ];
            for (bid, pos, yaw, sc) in placements {
                if let Some(src) = showroom.get(bid) {
                    let xf = M4::translate(pos).mul(M4::rot_y(yaw)).mul(M4::scale(v3(sc, sc, sc)));
                    sky_cpu.append_transformed(src, xf, None);
                }
            }
        }
        let showroom_skyline = sky_cpu.upload();
        let coin = showroom.get("coin").and_then(CpuMesh::upload);
        let coin_uses_atlas = coin.is_some();

        Ok(Self {
            shader,
            locs,
            white_tex,
            horizon: make_horizon(reg,"shanghai_bund"),
            horizon_id: "shanghai_bund".to_owned(),
            fx_tex: make_fx_tex(),
            handheld_mode,
            vehicles,
            ai_vehicles,
            riders,
            parts,
            livery,
            rimmed,
            visible_city:Vec::with_capacity(56),
            coin_mesh: coin.unwrap_or_else(make_coin_mesh),
            coin_uses_atlas,
            gate_mesh: make_gate_arch_mesh(),
            shadow_mesh: make_shadow_disc(),
            plaza_mesh: make_showroom_plaza(),
            showroom_skyline,
            showroom_palette: Rc::new(load_texture_file(&metro.dir.join(&metro.palette)).ok_or("missing showroom palette")?),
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

    fn select_horizon(&mut self, reg: &Registry, track_id: &str) {
        if self.horizon_id != track_id {
            self.horizon = None;
            self.horizon = make_horizon(reg, track_id);
            self.horizon_id.clear();
            self.horizon_id.push_str(track_id);
        }
    }

    fn city_palette(&self, reg: &Registry, path: &std::path::Path) -> Option<Rc<OwnedTexture>> {
        let metro = reg.kit("modern_metro");
        if path == metro.dir.join(&metro.palette) {
            Some(Rc::clone(&self.showroom_palette))
        } else {
            load_texture_file(path).map(Rc::new)
        }
    }

    /// Bakes textured `road.png` asphalt + curbs, Bund sidewalks, Pit Lane, DRS strips,
    /// corner chevrons, start/finish gantry, Huangpu River, and 40m batched facade-mapped city chunks.
    fn ensure_track_baked(&mut self, reg: &Registry, def: &TrackDef, track: &TrackGeom, city_gp: bool) {
        if self
            .baked
            .as_ref()
            .is_some_and(|b| b.track_id == track.id && b.city_gp == city_gp && b.mirrored==def.mirrored)
        {
            return;
        }
        self.baked = None;
        self.riders.release_previews();
        self.select_horizon(reg, &def.id);
        let kit=reg.kit(&def.kit);
        let mut kit_meshes=city::blocks(kit,&track.buildings,self.handheld_mode);
        if let Some(arena) = track.arena {
            let mut grouped = BTreeMap::<(i32, i32), CpuMesh>::new();
            {
                for placement in &track.buildings {
                    if let Some(source) = kit_meshes.get(&placement.block_id) {
                        let region = (
                            (placement.pos.x / 96.0).floor() as i32,
                            (placement.pos.z / 96.0).floor() as i32,
                        );
                        append_building(grouped.entry(region).or_default(), source, placement);
                    }
                }
            }
            let building_chunks = grouped
                .into_values()
                .filter_map(|mesh| Chunk::bake(&mesh,None,Kind::Landmark))
                .collect();
            self.baked = Some(BakedTrack3D {
                track_id: track.id.clone(),
            mirrored:def.mirrored,
                city_gp,
                bridge_leaf:None,
                glass: None,
                road_mesh: None,
                road_tex: None,
                paving: None,
                ground_mesh: make_practice_ground(arena),
                ground_tex: make_practice_tex(),
                shadows: None,
                props_chunks: Vec::new(),
                building_chunks,
                palette_tex: self.city_palette(reg, &kit.dir.join(&kit.palette)),
                sky_top: parse_hex_color(&def.sky_top),
                sky_horizon: parse_hex_color(&def.sky_horizon),
                fog_color: parse_hex_color(&def.fog_color),
            });
            return;
        }
        let mut road = CpuMesh::default();
        let mut glass = district::prepare(track, &mut kit_meshes);
        let n_chunks = (track.total_len / PROP_CHUNK_M).ceil() as usize + 1;
        let mut prop_chunks: Vec<[CpuMesh; 2]> = (0..n_chunks).map(|_| Default::default()).collect();
        let chunk_of = |s: f32| ((s.max(0.0) / PROP_CHUNK_M) as usize).min(n_chunks - 1);
        let n = track.segs.len();
        let surface=|name:&str|{
            let city=reg.root.join("tracks").join(&def.id).join(name);
            if city.is_file(){return city}
            let local=kit.dir.join(name);
            if local.is_file(){local}else{reg.kit("modern_metro").dir.join(name)}
        };
        let paving=paving::Paving::bake(track,city_gp,&surface("paving.png"),self.handheld_mode);
        let inset = if paving.is_some() { paving::INSET } else { 0.0 };
        let tile_step = paving::tile_step(track);

        for i in 0..n {
            let a = track.segs[i];
            let b = track.segs[(i + 1) % n];
            let up = a.up;
            let cw = 0.55;
            let ci = chunk_of(a.s);
            let [left, right] = &mut prop_chunks[ci];
            // The asphalt ends where the sloped painted shoulders begin.
            let a_l = a.pos - a.right * (a.half_width + cw);
            let a_r = a.pos + a.right * (a.half_width + cw);
            let b_l = b.pos - b.right * (b.half_width + cw);
            let b_r = b.pos + b.right * (b.half_width + cw);
            let [v0, v1] = paving::tile_v(i, tile_step, 0.0);
            let surface_tag = district::surface(track, a);
            let maglev = surface_tag == district::MAGLEV;
            // Retain the unraised surface on either side of the two hinge lines.
            let opens = district::under_leaf(track, a, b);
            if !opens {
                push_quad_uv(
                    if maglev { &mut glass } else { &mut road },
                    a_l.lerp(a_r, inset),
                    a_r.lerp(a_l, inset),
                    b_r.lerp(b_l, inset),
                    b_l.lerp(b_r, inset),
                    up,
                    [[inset, v0], [1.0 - inset, v0], [1.0 - inset, v1], [inset, v1]],
                    [255, 255, 255, surface_tag],
                );
            }

            // Older kits have a full-width road texture and plain stone sidewalks.
            if paving.is_none() {
                let (ps0, ps1, plat) = track.pit_range;
                let pit = city_gp && a.s >= ps0 - 28.0 && a.s <= ps1 + 18.0;
                let out_a = if pit {
                    a.pos + a.right * (plat - 3.6)
                } else {
                    a_l - a.right * 4.6
                };
                let out_b = if pit {
                    b.pos + b.right * (plat - 3.6)
                } else {
                    b_l - b.right * 4.6
                };
                let height = if pit { 0.0 } else { 0.22 };
                let color = if pit { [80, 115, 128, 255] } else { [180, 172, 154, 255] };
                push_quad(
                    left,
                    out_a + up * height,
                    a_l + up * height,
                    b_l + b.up * height,
                    out_b + b.up * height,
                    up,
                    color,
                );
                push_quad(
                    right,
                    a_r + up * 0.22,
                    a_r + a.right * 4.6 + up * 0.22,
                    b_r + b.right * 4.6 + b.up * 0.22,
                    b_r + b.up * 0.22,
                    up,
                    [180, 172, 154, 255],
                );
                if !pit {
                    push_quad(
                        left,
                        a_l,
                        b_l,
                        b_l + b.up * height,
                        a_l + up * height,
                        a.right,
                        [91, 96, 103, 255],
                    );
                }
                push_quad(
                    right,
                    b_r,
                    a_r,
                    a_r + up * 0.22,
                    b_r + b.up * 0.22,
                    -a.right,
                    [91, 96, 103, 255],
                );
            }

            if def.id=="shanghai_bund"
                && a.pos.y > 2.4
                && !def.bridges.iter().any(|span| (span.start..=span.end).contains(&a.t))
            {
                bridges::quay(right, a, b, i % 2 == 0);
            }

            if a.pos.y.max(b.pos.y)>2.4 && def.id!="shanghai_bund"
                && !def.bridges.iter().any(|span|(span.start..=span.end).contains(&a.t)){
                for (side,group) in [(-1.0,&mut *left),(1.0,&mut *right)] {
                    if !(city_gp && side*track.pit_range.2>0.0 && (track.pit_range.0-29.0..=track.pit_range.1+19.0).contains(&a.s)){
                        bridges::parapet(group,a,b,side,i,def.id=="chongqing_8d");
                    }
                }
            }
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
                push_quad(right, a_r - up * 1.5, b_r - b.up * 1.5, b_r, a_r, a.right, skirt);
                if a.pos.y.max(b.pos.y)>4.0 && !maglev && !opens {
                    // Concrete soffit visible at the two Chongqing crossings.
                    push_quad(left, a_l-up*1.5, b_l-b.up*1.5, b_r-b.up*1.5, a_r-up*1.5, -up, [78,89,106,255]);
                    if i%8==0 && a.pos.y>5.0 && !def.bridges.iter().any(|span|(span.start..=span.end).contains(&a.t)) {
                        let space=track.segs.iter().all(|lower| lower.pos.y>=a.pos.y-4.0 ||
                            lower.pos.xz_dist_sq(a.pos)>(lower.half_width+5.8).powi(2));
                        if space {
                            let h=(a.pos.y-0.4)*0.5;
                            push_box(left,v3(a.pos.x,h-1.1,a.pos.z),v3(1.35,h,1.35),[122,131,139,255]);
                            push_box(left,a.pos-V3::UP*2.15,v3(1.8,0.68,1.8),[86,100,115,255]);
                        }
                    }
                }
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

        if def.id == "shanghai_bund" {
            let teams = [[35, 131, 140, 255], [187, 67, 46, 255], [46, 87, 130, 255]];
            for i in 0..6 {
                let s = track.total_len - (8.0 + i as f32 * 11.6);
                push_paddock(&mut prop_chunks[chunk_of(s)][0], track, s, -1.0, teams[i % teams.len()]);
            }
            for i in 0..10 {
                let s = track.total_len - 80.0 + i as f32 * 8.0;
                push_finish_fence(&mut prop_chunks[chunk_of(s)][1], track, s, i);
            }
        }

        // Checkered timing line and a low-profile race gantry.
        let props = &mut prop_chunks[0][0];
        let s0 = track.sample(0.0);
        if paving.is_some() {
            paving::timing_line(&mut road, track);
        } else {
            for row in 0..2 {
                for col in 0..16 {
                    let size = s0.half_width / 8.0;
                    let x = size * (col as f32 - 8.0);
                    let y = size * row as f32;
                    let color = if (row + col) % 2 == 0 {
                        [225, 224, 209, 255]
                    } else {
                        [39, 45, 49, 255]
                    };
                    push_road_marking(
                        props,
                        track,
                        0.0,
                        0.0,
                        [(x, y), (x + size, y), (x + size, y + size), (x, y + size)],
                        0.035,
                        color,
                    );
                }
            }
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
        let mut gantry_world = CpuMesh::default();
        gantry_world.append_transformed(&gantry_cpu, gx, None);
        props.append_transformed(&gantry_world, M4::IDENTITY, None);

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

        if paving.is_some() {
            paving::boost_pads(&mut road, track);
            for (jump,&[at,_]) in def.jumps.iter().enumerate() {
                if def.id=="london_bridge" && jump==0 {continue}
                paving::ramp(&mut road,track,at*track.total_len);
            }
            for bridge in &def.bridges {
                for fraction in [bridge.start,bridge.end] {
                    paving::expansion_joint(&mut road,track,fraction*track.total_len);
                }
            }
        } else {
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
        }

        let mut ground = CpuMesh::default();
        // Keep the plaza below the low side of the banked carriageway.
        let ground_y=track.segs.iter().map(|s|s.pos.y-(s.half_width+1.)*s.right.y.abs()-0.12).fold(-0.24,f32::min);
        if def.riverbanks.is_empty() || self.horizon.is_none() {
            push_flat_rect(
                &mut ground,
                [-650.0, 650.0],
                [-650.0, 650.0],
                ground_y,
                [109, 142, 113, 255],
            );
        } else {
            // Leave the river open to the skyline's reflected shore. Buildings
            // stand on paved banks, with a separate island under the high-rises.
            for &[west, south, east, north] in &def.riverbanks {
                let centre = v3((west + east) * 0.5, ground_y-1.26, (south + north) * 0.5);
                let half = v3((east - west) * 0.5, 1.21, (north - south) * 0.5);
                push_box(&mut ground, centre, half, [69, 88, 100, 255]);
                // Short panels sample the fog at the actual distance of each
                // section, instead of tinting the entire shore like the horizon.
                let across = ((east - west) / 45.0).ceil().clamp(1.0, 16.0) as usize;
                let along = ((north - south) / 42.0).ceil().clamp(1.0, 16.0) as usize;
                let x = |i: usize| west + (east - west) * i as f32 / across as f32;
                let z = |i: usize| south + (north - south) * i as f32 / along as f32;
                for i in 0..across {
                    for j in 0..along {
                        push_flat_rect(
                            &mut ground,
                            [x(i), x(i + 1)],
                            [z(j), z(j + 1)],
                            ground_y,
                            [154, 147, 140, 255],
                        );
                    }
                }
            }
            if def.id == "shanghai_bund" {
                let sign=if def.mirrored {-1.} else {1.};
                bridges::embankment(&mut ground, sign*46.0, -103.0, 150.0);
                for (i,color) in [[107,121,129,255],[145,152,152,255],[191,179,151,255]].into_iter().enumerate(){
                    let height=ground_y-0.78+i as f32*0.26;
                    push_box(&mut ground,v3(sign*(49.5-i as f32*0.58),height,23.),v3(0.32,0.13,121.),color);
                }
            }
        }

        // Merge roadside props and buildings that share the palette into one draw per stretch.
        if !track.water_zones.is_empty() {
            // Extend the reflections beneath the shoreline all the way out
            // to the far plane, including beyond the short kerb draw range.
            push_flat_rect(&mut ground, [-930.,930.], [-930.,1100.], ground_y-0.12, [255,255,255,district::SHORE]);
        }
        let palette_tex = self.city_palette(reg, &surface(&kit.palette));
        let road_tex = load_texture_repeat(&surface("road.png"));
        if !GLES && !self.handheld_mode {
            for texture in road_tex.iter().chain(paving.iter().map(|edge| &edge.texture)) {
                unsafe { ffi::SetTextureFilter(texture.tex, ffi::TextureFilter::TEXTURE_FILTER_ANISOTROPIC_4X as i32) };
            }
        }
        let factor = if self.handheld_mode { 1 } else { 2 };
        let mut grouped = BTreeMap::<(bool, i32, i32), CpuMesh>::new();
        let mut far_models=BTreeMap::<(bool,i32,i32),CpuMesh>::new();
        {
            for (idx,bp) in track.buildings.iter().enumerate() {
                let Some(src) = kit_meshes.get(&bp.block_id) else {
                    continue;
                };
                // Cull each authored silhouette independently. Generic
                // background towers can leave the view before a hero asset.
                let bucket = if bp.chunk_idx == 999 {
                    let is_hero=kit.blocks.iter().any(|b|b.id==bp.block_id && b.role=="landmark");
                    let key=(true,if is_hero {1}else{0},idx as i32);
                    if let Some(far)=kit_meshes.get(&format!("{}_far",bp.block_id)){
                        append_building(far_models.entry(key).or_default(),far,bp);
                    }
                    key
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
                append_building(entry, src, bp);
            }
        }
        let white_uv = palette_white_uv(&surface(&kit.palette));
        let mut bridge_meshes = Vec::new();
        for span in &def.bridges {
            let mut mesh = bridges::structure(track, span);
            if let Some(uv) = white_uv {
                mesh.texcoords.fill(uv);
            }
            bridge_meshes.push(mesh);
        }
        let shadows = sunlight::HeightMap::bake(track, grouped.values().chain(&bridge_meshes).chain([&gantry_world]));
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
        for mesh in bridge_meshes {
            if let Some(chunk)=Chunk::bake(&mesh,None,Kind::Bridge){building_chunks.push(chunk)}
        }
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
        for (key,cpu) in grouped {
            let kind=match key { (true,1,_)=>Kind::Landmark,(true,_,_)=>Kind::Backdrop,_=>Kind::Street };
            if let Some(chunk)=Chunk::bake(&cpu,far_models.get(&key),kind){building_chunks.push(chunk)}
        }
        let props_chunks = loose_props
            .into_iter()
            .filter_map(|m| m.upload().map(|g| (Bounds::of(&m), g)))
            .collect();

        self.baked = Some(BakedTrack3D {
            track_id: track.id.clone(),
            mirrored:def.mirrored,
            city_gp,
            bridge_leaf: if def.id=="london_bridge" {
                load_static_cpu_glb(&kit.dir.join("london_leaf.glb")).ok().and_then(|leaf|leaf.upload())
            } else {None},
            glass: glass.upload(),
            road_mesh: road.upload(),
            road_tex,
            paving,
            ground_mesh: ground.upload(),
            ground_tex: load_texture_repeat(&surface("plaza.png")),
            shadows,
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

        let sun = sunlight::SUN.norm();
        self.set_vec3(self.locs.sun_dir, [sun.x, sun.y, sun.z]);
        self.set_vec3(self.locs.sun_col, [1.03, 0.925, 0.82]);
        self.set_vec3(self.locs.shade_col, [0.59, 0.64, 0.76]);
        self.set_vec3(self.locs.sky_col, [0.105, 0.155, 0.225]);
        self.set_vec3(self.locs.cam_pos, [eye.x, eye.y, eye.z]);
        self.set_f32(self.locs.emissive, 0.0);
        self.set_f32(self.locs.rim_amt, 0.0);
        self.set_f32(self.locs.fog_start, fog_start);
        self.set_f32(self.locs.fog_end, fog_end);
        let fc = color_f32(fog_col);
        self.set_vec3(self.locs.fog_col, [fc[0], fc[1], fc[2]]);
        self.set_f32(self.locs.alpha_scale, 1.0);
        // Until a circuit's light map is bound, sample below the shadow threshold.
        self.bind_shadow_map(None);
        self.bind_skyline();
        if let Some((mesh, texture)) = &self.horizon {
            let (gpu, tris, tex) = (mesh.mesh, mesh.tris, texture.tex);
            self.set_f32(self.locs.panorama, 1.0);
            unsafe { ffi::rlDisableDepthMask() };
            self.draw_raw(gpu, tris, tex, rgb(0xFFFFFF), M4::translate(eye));
            unsafe { ffi::rlEnableDepthMask() };
            self.set_f32(self.locs.panorama, 0.0);
        }
    }

    fn bind_shadow_map(&self, map: Option<&sunlight::HeightMap>) {
        let slot = 1i32;
        let tex = map.map_or(self.white_tex.tex.id, |m| m.texture.tex.id);
        self.set_vec3(self.locs.shadow_map, map.map_or([0.0; 3], |m| m.transform));
        unsafe {
            ffi::rlActiveTextureSlot(slot);
            ffi::rlEnableTexture(tex);
            ffi::rlActiveTextureSlot(0);
            ffi::rlSetUniform(
                self.locs.shadow_height,
                (&slot as *const i32).cast(),
                ffi::ShaderUniformDataType::SHADER_UNIFORM_INT as i32,
                1,
            );
        }
    }

    fn end_pass(&mut self, fb_w: i32, fb_h: i32) {
        unsafe {
            ffi::rlDisableVertexArray();
            ffi::rlActiveTextureSlot(2);
            ffi::rlDisableTexture();
            ffi::rlActiveTextureSlot(1);
            ffi::rlDisableTexture();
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
        self.draw_range(mesh, 0..tris, tex, tint, model);
    }

    fn draw_range(&mut self, mesh: ffi::Mesh, range: std::ops::Range<usize>, tex: Texture2D, tint: Color, model: M4) {
        let tris = range.len();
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
                ffi::rlDrawVertexArrayElements((range.start * 3) as i32, (tris * 3) as i32, std::ptr::null());
            } else {
                ffi::rlDrawVertexArray((range.start * 3) as i32, (tris * 3) as i32);
            }
        }
        self.last_draws += 1;
        self.last_tris += tris;
    }

    fn body_model(&self, vehicle: &str, kit: usize) -> Option<&VehicleModel> {
        let models = self.vehicles.get(vehicle)?;
        models.get(kit).or_else(|| models.first())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_kart_instance(
        &mut self,
        reg: &Registry,
        vehicle_id: &str,
        body_kit: usize,
        driver_index: usize,
        pedal_phase: f32,
        paint_hex: &str,
        upgrades: [u8; 4],
        clunker: bool,
        world: M4,
        wheel_spin: f32,
        steer_visual: f32,
        slip_angle: f32,
        drs_open: bool,
        is_ghost: bool,
        fast_ai_lod: bool,
        showroom_shadow: bool,
        boost: f32,
        flame: Color,
        cosmetics: crate::economy::Cosmetics,
    ) {
        let white = self.white_tex.tex;

        let vehicle = reg.vehicle(vehicle_id);
        let bike = vehicle.bicycle();
        let fast_ai_lod = fast_ai_lod && self.ai_vehicles.contains_key(vehicle_id);
        // Race shadows share the tire and particle batch. The showroom can draw its own.
        if showroom_shadow {
            let shadow_m = world.mul(M4::translate(v3(0.0, 0.02, 0.0))).mul(M4::scale(v3(
                if bike { 0.46 } else { 1.0 },
                1.0,
                1.0,
            )));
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
                .or_else(|| self.body_model(vehicle_id, body_kit))
        } else {
            self.body_model(vehicle_id, body_kit)
        };
        let Some(vmodel) = vmodel else { return };
        let paint_mesh = vmodel.paint_mesh.as_ref().map(|g| (g.mesh, g.tris));
        let trim_mesh = vmodel.trim_mesh.as_ref().map(|g| (g.mesh, g.tris));
        let ai_trim = vmodel
            .ai_merged_trim
            .get(driver_index)
            .or_else(|| vmodel.ai_merged_trim.first())
            .map(|g| (g.mesh, g.tris));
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
        // Upgrade geometry is local to the chosen body's actual sockets.
        // OFO has neither the four-wheel mounts nor the aero hardpoints.
        let socket = |id: &str| vmodel.sockets.get(id).copied();
        let engine = socket("socket_engine");
        let wing = socket("socket_wing");
        let exhaust = socket("socket_exhaust");
        let nozzle_pair = socket("socket_fx_l").zip(socket("socket_fx_r"));
        let upgrade_wheels = if bike || is_ghost || fast_ai_lod {
            None
        } else if cosmetics.rim {
            self.rimmed.get(&upgrades[1])
        } else if upgrades[1] > 1 {
            reg.part_for_slot("wheels", upgrades[1])
                .and_then(|p| self.parts.get(&p.id))
        } else {
            None
        };
        let upgrade_wheels = upgrade_wheels.map(|g| (g.mesh, g.tris));
        if let Some((mesh, tris)) = paint_mesh {
            self.draw_raw(mesh, tris, white, paint_col, world);
        }
        if fast_ai_lod {
            // Wheels, frame trim and any visible rider share a static mesh.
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
            if !is_ghost && vehicle_id == "kart_base" && (cosmetics.number.is_some() || cosmetics.vinyl.is_some()) {
                if let Some(sheet) = self.livery.get(body_kit) {
                    let span = sheet.select(cosmetics);
                    self.draw_range(sheet.gpu.mesh, span, white, rgb(0xffffff), world);
                }
            }
            if upgrade_wheels.is_some() && upgrades[1] == 4 {
                self.set_f32(self.locs.emissive, 0.16 + 0.27 * boost);
            }
            for (pivot, mesh, tris, is_front) in wheels {
                let mut wm = world.mul(M4::translate(pivot));
                if is_front {
                    wm = wm.mul(M4::rot_y(steer_visual));
                }
                wm = wm.mul(M4::rot_x(wheel_spin));
                let (mesh, tris) = if let Some(replacement) = upgrade_wheels {
                    // Rotate the outward face instead of reflecting it (which
                    // would reverse winding). Ground contact fixes the radius.
                    if pivot.x < 0. {
                        wm = wm.mul(M4::rot_y(std::f32::consts::PI));
                    }
                    let radius = pivot.y / 0.303;
                    let width = if vehicle.has_rider() {
                        if is_front {
                            0.284
                        } else {
                            0.338
                        }
                    } else if is_front {
                        0.270
                    } else {
                        0.330
                    };
                    wm = wm.mul(M4::scale(v3(width / 0.30, radius, radius)));
                    replacement
                } else {
                    (mesh, tris)
                };
                let wtint = if is_ghost { rgb(0x38BDF8) } else { rgb(0xFFFFFF) };
                self.draw_raw(mesh, tris, white, wtint, wm);
            }
            if upgrade_wheels.is_some() && upgrades[1] == 4 {
                self.set_f32(self.locs.emissive, 0.06);
            }
        }

        if !fast_ai_lod && vehicle.has_rider() {
            let driver = self.riders.model(driver_index, bike, showroom_shadow);
            let span = driver.span(cosmetics.helmet);
            let seat = world.mul(M4::translate(s_driver));
            let lean = if bike {
                0.0
            } else {
                -(steer_visual * 0.26 + slip_angle * 0.24)
            };
            let tint = if is_ghost { rgb(0x7DD3FC) } else { rgb(0xFFFFFF) };
            if showroom_shadow {
                self.draw_portrait(driver.gpu.mesh, span, seat.mul(M4::rot_z(lean)));
            } else {
                self.set_f32(self.locs.rim_amt, 0.14);
                self.set_f32(self.locs.portrait, 0.25);
                self.draw_range(
                    driver.gpu.mesh,
                    span,
                    self.riders.atlas.tex,
                    tint,
                    seat.mul(M4::rot_z(lean)),
                );
                self.set_f32(self.locs.portrait, 0.0);
            }
            if bike {
                self.draw_range(
                    self.riders.pedals.mesh,
                    self.riders.pedal_range(pedal_phase),
                    white,
                    tint,
                    seat,
                );
            }
        }

        // Level 1 is built into the shell. Reuse the static index buffer
        // for deployment and lighting so no in-flight vertex data is edited.
        if !is_ghost && !fast_ai_lod && !bike {
            let neutral = rgb(0xFFFFFF);
            for (slot, level, mount) in [
                ("engine", upgrades[0], engine),
                ("nitro", upgrades[2], exhaust),
                ("wing", upgrades[3], wing),
            ] {
                if level < 2 {
                    continue;
                }
                let Some(mut pivot) = mount else { continue };
                let Some(part) = reg.part_for_slot(slot, level) else {
                    continue;
                };
                let Some((mesh, tris)) = self.parts.get(&part.id).map(|g| (g.mesh, g.tris)) else {
                    continue;
                };
                let base = tris.saturating_sub(part.moving_triangles);
                let mut scale = v3(1., 1., 1.);
                if slot == "nitro" {
                    if let Some((left, right)) = nozzle_pair {
                        // Both cores are 0.294 m off-axis, 0.106 m behind the
                        // exhaust mount in the kart. Fit the closed car as well.
                        scale.x = (right.x - left.x).abs() / 0.588;
                        scale.z = (pivot.z - (left.z + right.z) * 0.5).abs() / 0.106;
                        pivot.y = (left.y + right.y) * 0.5;
                    }
                }
                let pm = world.mul(M4::translate(pivot)).mul(M4::scale(scale));
                match (slot, level) {
                    ("engine", 4) => {
                        let pulse = (wheel_spin * 0.12).sin() * 0.10;
                        self.set_f32(self.locs.emissive, 0.16 + boost * (0.54 + pulse));
                        self.draw_raw(mesh, tris, white, neutral, pm);
                    }
                    ("nitro", 3) => {
                        self.draw_range(mesh, 0..base, white, neutral, pm);
                        if boost > 0.02 {
                            let slider = pm.mul(M4::translate(v3(0., 0., 0.096 * (1. - boost))));
                            self.set_f32(self.locs.emissive, 0.18 + boost * 0.52);
                            self.draw_range(mesh, base..tris, white, neutral, slider);
                        }
                    }
                    ("nitro", 4) => {
                        let rings = (boost * 3.).ceil() as usize;
                        let end = base + rings * (tris - base) / 3;
                        self.set_f32(self.locs.emissive, 0.08 + boost * 0.70);
                        self.draw_range(mesh, 0..end, white, neutral, pm);
                    }
                    ("wing", 3) if drs_open || boost > 0.02 => {
                        self.draw_range(mesh, 0..base, white, neutral, pm);
                        let hinge = v3(0., 0.35, -0.02);
                        let open = if drs_open { 1. } else { boost };
                        let flap = pm
                            .mul(M4::translate(hinge))
                            .mul(M4::rot_x(-0.46 * open))
                            .mul(M4::translate(-hinge));
                        self.draw_range(mesh, base..tris, white, neutral, flap);
                    }
                    ("wing", 4) => {
                        self.draw_range(mesh, 0..base, white, neutral, pm);
                        unsafe {
                            ffi::rlEnableColorBlend();
                            ffi::rlDisableDepthMask();
                        }
                        self.set_f32(self.locs.emissive, 0.63 + boost * 0.65);
                        self.set_f32(self.locs.alpha_scale, 0.68 + boost * 0.26);
                        self.draw_range(mesh, base..tris, white, flame, pm);
                        self.set_f32(self.locs.alpha_scale, 1.);
                        unsafe {
                            ffi::rlEnableDepthMask();
                            ffi::rlDisableColorBlend();
                        }
                    }
                    _ => self.draw_raw(mesh, tris, white, neutral, pm),
                }
                self.set_f32(self.locs.emissive, 0.06);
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

    fn draw_fx_batch(
        &mut self,
        sim: &RaceSession,
        shadows: &[M4],
        exhausts: &[Exhaust],
        view: FxView,
        time_s: f32,
        frame_dt: f32,
    ) {
        let p = sim.player();
        let slip = p.slip_angle.abs();
        if slip > 0.10 && p.speed > 14.0 && p.flight.height==0. && !sim.track.water_at(p.s) {
            let road = road_pose(&sim.track, p);
            let mut wheel_l = v3(0.58, 0.047, -0.72);
            let mut wheel_r = v3(-0.58, 0.047, -0.72);
            if let Some(model) = self.body_model(&p.vehicle_id, p.body_kit) {
                for wheel in model.wheels.iter().filter(|w| !w.is_front) {
                    let track_pos = v3(wheel.pivot.x, 0.047, wheel.pivot.z);
                    if p.vehicle_def.bicycle() || track_pos.x >= 0.0 {
                        wheel_l = track_pos;
                    } else {
                        wheel_r = track_pos;
                    }
                }
            }
            let wl = road.transform_point(wheel_l);
            let wr = road.transform_point(wheel_r);
            if let (Some(pl), Some(pr)) = (self.last_skid_l, self.last_skid_r) {
                let distance_sq = (wl - pl).len_sq();
                if distance_sq > 0.25 && distance_sq < 25.0 {
                    if self.skids.len() + 2 > MAX_SKIDS {
                        self.skids.pop_front();
                        self.skids.pop_front();
                    }
                    let right = road.transform_dir(V3::UP).cross((wl - pl).norm()).norm();
                    let alpha = (slip * 1.5).clamp(0.20, 0.55);
                    self.skids.push_back(SkidMark {
                        a: pl,
                        b: wl,
                        right,
                        alpha,
                    });
                    if !p.vehicle_def.bicycle() {
                        self.skids.push_back(SkidMark {
                            a: pr,
                            b: wr,
                            right,
                            alpha,
                        });
                    }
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

        if shadows.is_empty() && self.skids.is_empty() && sim.particles.is_empty() && exhausts.is_empty() {
            return;
        }
        let mut particles: Vec<_> = sim
            .particles
            .iter()
            .filter(|pt| p.pos.xz_dist_sq(pt.pos) < 95.0 * 95.0 && view.forward.dot(pt.pos - self.cam_pos) > -0.4)
            .collect();
        particles.sort_unstable_by(|a, b| view.forward.dot(b.pos).total_cmp(&view.forward.dot(a.pos)));
        let boost_tint = parse_hex_color(&p.flame_hex);
        let flash_tint = match sim.boost_fx {
            Some((kind, age)) if kind != BoostFxKind::Nitro => boost_envelope(kind, age).0,
            _ => boost_tint,
        };

        // Keep all ground decals and translucent effects in one atlas draw.
        unsafe {
            ffi::rlDisableVertexArray();
            ffi::rlDisableShader();
            ffi::rlEnableColorBlend();
            ffi::rlDisableDepthMask();
            ffi::rlDisableBackfaceCulling();
            ffi::rlSetTexture(self.fx_tex.tex.id);
            ffi::rlBegin(ffi::RL_QUADS as i32);
        }
        for pose in shadows {
            let center = pose.transform_point(v3(0.0, 0.055, 0.0));
            let right = pose.transform_dir(v3(1.0, 0.0, 0.0));
            let forward = pose.transform_dir(v3(0.0, 0.0, 1.0));
            let normal = pose.transform_dir(V3::UP);
            let light = sunlight::SUN;
            let offset = (normal - light * (1.0 / normal.dot(light).max(0.25))) * 0.54;
            fx_billboard(
                center + offset,
                right * 1.04,
                forward * 1.32,
                FxTile::Contact,
                fx_alpha(rgb(0x1A2237), 0.35),
            );
            fx_billboard(
                center,
                right * 0.98,
                forward * 1.29,
                FxTile::Contact,
                fx_alpha(rgb(0x0C1628), 0.54),
            );
        }
        for sk in &self.skids {
            fx_ribbon(
                sk.a,
                sk.b,
                sk.right * if p.vehicle_def.bicycle() { 0.071 } else { 0.15 },
                FxTile::Rubber,
                fx_alpha(rgb(0x161A23), sk.alpha),
            );
        }
        let district_quads = district::ambient(sim, self.cam_pos, view);
        let exhaust_quads = exhausts
            .iter()
            .map(|&exhaust| draw_exhaust(exhaust, view, time_s))
            .sum::<usize>();
        let particle_quads = particles
            .into_iter()
            .map(|pt| draw_fx_particle(pt, view, boost_tint, flash_tint))
            .sum::<usize>();
        unsafe {
            ffi::rlEnd();
            ffi::rlDrawRenderBatchActive();
            ffi::rlEnableBackfaceCulling();
            ffi::rlEnableDepthMask();
            ffi::rlDisableColorBlend();
        }
        self.last_draws += 1;
        self.last_tris += (shadows.len() * 2 + self.skids.len() + particle_quads + exhaust_quads + district_quads) * 2;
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

    pub fn has_panorama(&self) -> bool {
        self.horizon.is_some()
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
        // Follow the slope, not individual kerb hits. Aim into the next
        // bend only while moving forward, leaving the steering unassisted.
        let (grade, lead) = if sim.track.arena.is_some() {
            (0.,V3::ZERO)
        } else {
            let here=sim.track.sample(p.s);
            let following=sim.track.sample(p.s+18.);
            let forward=here.fwd.dot(cam_fwd).max(0.)*(p.speed/25.).clamp(0.,1.);
            let bend=cam_right.dot(following.fwd-here.fwd).clamp(-0.7,0.7);
            (here.fwd.y.clamp(-0.3,0.3)*forward,cam_right*(bend*forward*1.9))
        };
        let flight = district::pose(sim, p);
        let bounce=if sim.motion_fx{flight.landing_pulse()}else{0.};
        let desired_cam = p.pos - cam_fwd * (6.8 + 2.8 * grid)
            + cam_right * (lat_swing + 1.5 * grid)
            + v3(0.0, 3.4 + 2.2 * grid - 5.0*grade + flight.height*0.44-bounce, 0.0);
        let desired_tgt = p.pos + cam_fwd * 8.0 + lead
            + v3(0.0, 0.12+6.0*grade+flight.height*0.5, 0.0);
        if snap {
            self.cam_pos = desired_cam;
            self.cam_target = desired_tgt;
            self.cam_initialized = true;
        } else {
            let follow = 1.0 - (-24.0 * frame_dt).exp();
            self.cam_pos = self.cam_pos.lerp(desired_cam, follow);
            self.cam_target = self.cam_target.lerp(desired_tgt, follow);
        }

        let shake = if sim.motion_fx { sim.cam_shake } else { 0.0 };
        let shake_v = if shake > 0.01 {
            cam_right * ((time_s * 38.0).sin() * shake * 0.26) + V3::UP * ((time_s * 53.0).cos() * shake * 0.13)
        } else {
            V3::ZERO
        };

        let fog_col = self.baked.as_ref().map(|b| b.fog_color).unwrap_or(rgb(0xBFE5FA));
        let impact = if sim.motion_fx {
            sim.impact_side * (sim.impact_fx_t / 0.23).clamp(0.0, 1.0).powi(2) * 0.34
        } else {
            0.0
        };
        let eye = self.cam_pos + shake_v - cam_right * impact;
        let kick = if sim.motion_fx { sim.fov_kick } else { 0.0 };
        let fovy = 57.0 + kick + 8.0 * grid;
        let view = RaceView::new(eye, self.cam_target, fovy, vp_w.max(1) as f32 / vp_h.max(1) as f32);
        self.begin_pass(eye, self.cam_target, fovy, vp_x, vp_y, vp_w, vp_h, fog_col, 54.0, 336.0);
        self.bind_shadow_map(self.baked.as_ref().and_then(|baked| baked.shadows.as_ref()));
        self.set_f32(self.locs.city_time, sim.race_time_s.rem_euclid(std::f32::consts::TAU));
        if matches!(sim.track_def.id.as_str(),"chongqing_8d"|"vegas_strip"|"gotham_rain"|"london_bridge"|"cyber_2077"){
            self.set_vec3(self.locs.sun_col,[0.94,0.78,0.81]);
            self.set_vec3(self.locs.shade_col,[0.49,0.48,0.70]);
            self.set_vec3(self.locs.sky_col,[0.14,0.13,0.26]);
        }

        let white = self.white_tex.tex;
        // 1. Static Ground, Textured Road, Props & Facade-Mapped City Chunks
        if let Some(baked) = &self.baked {
            let ground = baked.ground_mesh.as_ref().map(|g| (g.mesh, g.tris));
            let ground_tex = baked.ground_tex.as_ref().map(|t| t.tex).unwrap_or(white);
            let road = baked.road_mesh.as_ref().map(|g| (g.mesh, g.tris));
            let paving = baked
                .paving
                .as_ref()
                .map(|edge| (edge.mesh.mesh, edge.visible(&sim.track, p.s), edge.texture.tex));
            let rtex = baked.road_tex.as_ref().map(|t| t.tex).unwrap_or(white);
            let streets=if self.handheld_mode {84.0} else {360.0};
            let visible_props: Vec<_> = baked
                .props_chunks
                .iter()
                .filter(|(bounds, _)| view.sees(*bounds, streets))
                .map(|(_, mesh)| (mesh.mesh, mesh.tris))
                .collect();
            if let Some((m, t)) = ground {
                self.draw_raw(m, t, ground_tex, rgb(0xFFFFFF), M4::IDENTITY);
            }
            // Recover the thin paint and joints at grazing angles where
            // mobile trilinear sampling otherwise averages across lanes.
            let sharpen_road = paving.is_some() && (GLES || self.handheld_mode);
            if sharpen_road {
                self.set_f32(self.locs.mip_bias, -0.9);
            }
            if let Some((m, t)) = road {
                self.draw_raw(m, t, rtex, rgb(0xFFFFFF), M4::IDENTITY);
            }
            if let Some((mesh, range, texture)) = paving {
                self.draw_range(mesh, range, texture, rgb(0xFFFFFF), M4::IDENTITY);
            }
            if sharpen_road {
                self.set_f32(self.locs.mip_bias, 0.0);
            }
            for (m, t) in visible_props {
                self.draw_raw(m, t, white, rgb(0xFFFFFF), M4::IDENTITY);
            }

        }

        // Both spans share a single asset and analytic motion with the physics.
        if let Some(baked)=&self.baked {
            if let Some(leaf)=&baked.bridge_leaf {
                let bound=Bounds{center:v3(0.,12.,0.),half:v3(8.,3.,15.)};
                if view.sees(bound,190.){
                    let atlas=baked.palette_tex.as_ref().map_or(white,|p|p.tex);
                    let (mesh,tris)=(leaf.mesh,leaf.tris);
                    for dir in [-1.0f32,1.]{
                        let model=district::leaf_pose(dir, sim.race_time_s);
                        self.draw_raw(mesh,tris,atlas,rgb(0xffffff),model);
                    }
                }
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
        let coin_tex = self
            .baked
            .as_ref()
            .filter(|_| self.coin_uses_atlas)
            .and_then(|track| track.palette_tex.as_ref())
            .map_or(white, |atlas| atlas.tex);
        self.set_f32(self.locs.emissive, 0.19);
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
                coin_tex,
                if coin.big { rgb(0xFFFFD5) } else { rgb(0xFFFFFF) },
                cm,
            );
        }
        self.set_f32(self.locs.emissive, 0.0);

        // 4. Racers (Player, AI, and translucent PB Ghost)
        let racer_reach = if self.handheld_mode { 115.0 } else { 200.0 };
        let mut shadows = Vec::with_capacity(sim.racers.len());
        let mut exhausts = Vec::with_capacity(sim.racers.len());
        let mut city_pending=true;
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
            let flight = district::pose(sim, r);
            if r.style != AiStyle::Ghost {
                let floor=road.mul(M4::translate(v3(0.,flight.deck,0.))).mul(M4::rot_x(if flight.deck>0.{-flight.slope}else{0.}));
                shadows.push(if r.vehicle_def.bicycle() {
                    floor.mul(M4::scale(v3(0.46, 1.0, 1.0)))
                } else {
                    floor
                });
            }
            let boost_cue = if ri == 0 { sim.boost_fx } else { None };
            let mut world = road.mul(M4::translate(v3(0.,flight.height,0.)))
                .mul(M4::rot_x(flight.pitch())).mul(M4::rot_z(r.roll));
            if let Some((kind, age)) = boost_cue {
                let ignition = boost_envelope(kind, age).1;
                let lift = match kind {
                    BoostFxKind::Mini => 0.040,
                    BoostFxKind::Double | BoostFxKind::Nitro => 0.062,
                    BoostFxKind::Launch => 0.076,
                    BoostFxKind::Pad => 0.049,
                };
                if ignition > 0.02 {
                    // A small nose lift pivots on the rear contact patch. Its
                    // world-space position and handling remain those of the sim.
                    world = world
                        .mul(M4::translate(v3(0.0, 0.0, -0.62)))
                        .mul(M4::rot_x(-lift * ignition))
                        .mul(M4::translate(v3(0.0, 0.0, 0.62)));
                }
            }
            let power = if r.nitro_active_t > 0.0 {
                smooth(0.0, 0.20, r.nitro_active_t)
            } else {
                smooth(0.0, 0.16, r.mini_boost_t.max(r.pad_boost_t)) * 0.55
            };
            let cue_power = boost_cue.map_or(0.0, |(kind, age)| boost_envelope(kind, age).3);
            if (power > 0.02 || cue_power > 0.02)
                && r.style != AiStyle::Ghost
                && (ri == 0 || !self.handheld_mode || r.pos.xz_dist_sq(eye) < 36.0 * 36.0)
            {
                let sockets = self.body_model(&r.vehicle_id, r.body_kit).map(|v| &v.sockets);
                let exhaust_socket = |name, fallback| sockets.and_then(|v| v.get(name)).copied().unwrap_or(fallback);
                exhausts.push(Exhaust {
                    world,
                    road,
                    sockets: if r.vehicle_def.bicycle() {
                        [Some(exhaust_socket("socket_fx", v3(0.0, 0.39, -1.08))), None]
                    } else {
                        [
                            Some(exhaust_socket("socket_fx_l", v3(-0.32, 0.45, -0.98))),
                            Some(exhaust_socket("socket_fx_r", v3(0.32, 0.45, -0.98))),
                        ]
                    },
                    power,
                    phase: ri as f32 * 1.47,
                    cue: boost_cue,
                    tint: if r.nitro_active_t > 0.0 {
                        parse_hex_color(&r.flame_hex)
                    } else {
                        rgb(0xFFAE4A)
                    },
                });
            }
            if r.style==AiStyle::Ghost && city_pending {
                self.draw_city(&view,true);
                city_pending=false;
            }
            let fast_ai_lod = self.handheld_mode && ri > 0;
            self.draw_kart_instance(
                reg,
                &r.vehicle_id,
                r.body_kit,
                (sim.driver_index + if r.style == AiStyle::Ghost { 0 } else { ri }) % crate::economy::DRIVER_COUNT,
                r.pedal_phase,
                &r.paint_hex,
                r.upgrade_levels,
                r.clunker,
                world,
                r.wheel_spin,
                r.steer_visual,
                r.slip_angle,
                r.drs_active,
                r.style == AiStyle::Ghost,
                fast_ai_lod,
                false,
                power.max(cue_power).clamp(0., 1.),
                parse_hex_color(&r.flame_hex),
                r.cosmetics,
            );
        }

        if city_pending {self.draw_city(&view,false);}
        let forward = (self.cam_target - eye).norm();
        let right = forward.cross(V3::UP).norm();
        let fx_view = FxView {
            right,
            up: right.cross(forward),
            forward,
        };
        self.draw_fx_batch(sim, &shadows, &exhausts, fx_view, time_s, frame_dt);

        self.end_pass(fb_w, fb_h);
    }

    fn draw_portrait(&mut self, mesh: ffi::Mesh, span: std::ops::Range<usize>, model: M4) {
        self.set_f32(self.locs.rim_amt, 0.055);
        self.set_f32(self.locs.portrait, 1.0);
        self.set_f32(self.locs.mip_bias, -0.45);
        unsafe { ffi::rlDisableBackfaceCulling() };
        self.draw_range(mesh, span, self.riders.atlas.tex, rgb(0xFFFFFF), model);
        unsafe { ffi::rlEnableBackfaceCulling() };
        self.set_f32(self.locs.mip_bias, 0.0);
        self.set_f32(self.locs.portrait, 0.0);
    }

    /// Renders the Sunlit Bund Waterfront Showroom Turntable (for Title & Garage Workshop!)
    /// featuring your actual Blender kart + Oriental Pearl Tower & Lujiazui skyline gleaming across the river!
    pub fn draw_showroom_3d(
        &mut self,
        reg: &Registry,
        kart: &KartInstance,
        body_kit: usize,
        orbit_yaw: f32,
        _time_s: f32,
        mut cam: ShowCam,
        vp_x: i32,
        vp_y: i32,
        vp_w: i32,
        vp_h: i32,
        fb_w: i32,
        fb_h: i32,
        driver_index: usize,
    ) {
        self.last_draws = 0;
        self.last_tris = 0;
        // The turntable uses its own skyline mesh and the shared palette.
        // It needs no race road, shadow map, kerbs or city chunks.
        self.baked = None;
        self.select_horizon(reg, "shanghai_bund");
        let vehicle = reg.vehicle(&kart.vehicle_id);
        if cam.fov <= 15.0 {
            self.riders.prepare_preview(driver_index, riders::Preview::Studio);
        } else if vehicle.has_rider() {
            let view = if vehicle.bicycle() { riders::Preview::Bicycle } else { riders::Preview::Kart };
            self.riders.prepare_preview(driver_index, view);
        }
        if cam.fov <= 15.0 {
            // A level studio lens keeps the wheel and handlebar clear of the
            // face. The same fully modelled head is used in the riding poses.
            let eye = v3(cam.x, cam.y, cam.dist);
            let target = v3(cam.x * 0.90, cam.tgt_y, 0.);
            self.begin_pass(eye, target, cam.fov, vp_x, vp_y, vp_w, vp_h, rgb(0xC2DBF4), 28., 170.);
            self.set_f32(self.locs.panorama, 1.);
            let panel = &self.riders.backdrop;
            self.draw_raw(panel.mesh, panel.tris, self.white_tex.tex, rgb(0xffffff), M4::IDENTITY);
            self.set_f32(self.locs.panorama, 0.);
            let driver = self.riders.model(driver_index, false, true);
            let base = M4::translate(v3(0., 0.395, 0.)).mul(M4::rot_y(orbit_yaw));
            self.draw_portrait(driver.gpu.mesh, driver.span(kart.cosmetics.helmet), base);
            self.end_pass(fb_w, fb_h);
            return;
        }
        if vehicle.bicycle() && cam.fov >= 38.0 {
            cam.tgt_y += 0.37;
            cam.dist += 0.80;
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
            let pal = self.showroom_palette.tex;
            let sx = if frame_right { 2.0 } else { -8.0 };
            self.draw_raw(gm, gt, pal, rgb(0xFFFFFF), M4::translate(v3(sx, 0.0, 0.0)));
        }

        // Showcase Kart on turntable!
        let kart_world = M4::translate(v3(0.0, 0.02, 0.0)).mul(M4::rot_y(orbit_yaw));
        self.draw_kart_instance(
            reg,
            &kart.vehicle_id,
            body_kit,
            driver_index,
            0.70,
            &kart.paint,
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
            false,
            false,
            false,
            true,
            0.,
            parse_hex_color(&kart.flame),
            kart.cosmetics,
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
        x: 0.23,
        y: 1.85,
        tgt_y: 0.66,
        dist: 6.55,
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
