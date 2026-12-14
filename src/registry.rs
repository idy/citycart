//! Data-driven asset registries (vehicles, parts, buildings, tracks).
//! Adding new vehicles, parts, city kits or circuits only requires dropping
//! validated `.toml + .glb` packs into `assets/` without changing Rust code.

pub mod cosmetics;

use crate::cups::Cup;
use crate::economy::LicenseTier;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const DRIVER_MODELS: [&str; crate::economy::DRIVER_COUNT] = ["blaze", "sprout", "aya", "rin"];

#[derive(Clone, Debug, Deserialize)]
pub struct VehicleStats {
    pub speed: u32,
    pub drift: u32,
    pub charge: u32,
    pub nitro: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VehiclePhysics {
    pub wheelbase: f32,
    pub track_width: f32,
    pub drift_grip: f32,
    pub charge_rate: f32,
    pub launch_bonus: f32,
    pub wall_keep: f32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WheelLayout {
    #[default]
    Kart,
    Bicycle,
    Enclosed,
}

pub const DEFAULT_BODY_KIT: &str = "aurora";

#[derive(Clone, Debug, Deserialize)]
pub struct BodyKit {
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub body_glb: String,
    pub lite_glb: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VehicleDef {
    #[serde(default)]
    pub layout: WheelLayout,
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub origin: String,
    pub license: String,
    pub price: u32,
    pub max_races: u32,
    pub clunker_speed_mult: f32,
    pub clunker_gag: String,
    pub clunker_gag_zh: String,
    pub passive: String,
    pub passive_desc: String,
    pub passive_desc_zh: String,
    pub default_paint: String,
    pub default_flame: String,
    pub body_glb: String,
    pub lite_glb: String,
    /// Only alternatives are listed in TOML. Index zero is the stock body.
    #[serde(default)]
    pub body_kits: Vec<BodyKit>,
    /// Optional ~1.5k-tri model for rival karts on the handheld.
    #[serde(default)]
    pub ai_glb: Option<String>,
    pub stats: VehicleStats,
    pub physics: VehiclePhysics,
    #[serde(skip)]
    pub dir: PathBuf,
}

impl VehicleDef {
    pub fn kit_index(&self, id: &str) -> usize {
        self.body_kits.iter().position(|kit| kit.id == id).unwrap_or(0)
    }

    pub fn has_rider(&self) -> bool {
        self.layout != WheelLayout::Enclosed
    }

    pub fn bicycle(&self) -> bool {
        self.layout == WheelLayout::Bicycle
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct PartDef {
    pub id: String,
    pub slot: String,
    pub min_level: u8,
    pub max_level: u8,
    /// Dynamic triangles are at the end of one indexed part mesh.
    #[serde(default)]
    pub moving_triangles: usize,
    pub mount: String,
    pub socket: String,
    pub glb: String,
    pub name: String,
    pub name_zh: String,
}

#[derive(Debug, Deserialize)]
struct PartsFile {
    parts: Vec<PartDef>,
}

impl PartsFile {
    fn validate(&self) -> Result<(), String> {
        let mut mounts = std::collections::BTreeSet::new();
        let mut ids = std::collections::BTreeSet::new();
        let mut files = std::collections::BTreeSet::new();
        for p in &self.parts {
            let (mount, socket) = match p.slot.as_str() {
                "engine" => ("attach", "socket_engine"),
                "wheels" => ("replace", "Wheel_*"),
                "nitro" => ("attach", "socket_exhaust"),
                "wing" => ("attach", "socket_wing"),
                _ => return Err(format!("unknown upgrade slot {}", p.slot)),
            };
            let moving = matches!(p.slot.as_str(), "nitro" | "wing") && p.min_level >= 3;
            if p.mount != mount
                || p.socket != socket
                || p.min_level != p.max_level
                || !(1..=4).contains(&p.min_level)
                || !mounts.insert((&p.slot, p.min_level))
                || p.id.is_empty()
                || !ids.insert(&p.id)
                || !files.insert(&p.glb)
                || (p.moving_triangles > 0) != moving
                || p.slot == "nitro" && p.min_level == 4 && p.moving_triangles % 3 != 0
            {
                return Err(format!("invalid upgrade {} level {} ({})", p.slot, p.min_level, p.id));
            }
        }
        if mounts.len() != 16 {
            return Err("missing upgrade: each of four slots needs levels 1 through 4".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct BuildingBlockDef {
    pub id: String,
    pub role: String,
    pub glb: String,
    pub weight: u32,
    pub footprint: [f32; 2],
}

#[derive(Clone, Debug, Deserialize)]
pub struct BuildingKitDef {
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub palette: String,
    pub blocks: Vec<BuildingBlockDef>,
    #[serde(skip)]
    pub dir: PathBuf,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LandmarkPlacement {
    pub block: String,
    pub pos: [f32; 3],
    pub yaw_deg: f32,
    pub scale: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BridgeStyle {
    Cable,
    Truss,
    Suspension,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BridgeSpan {
    pub style: BridgeStyle,
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TrackDef {
    pub id: String,
    #[serde(default = "first_revision")]
    pub route_revision: u32,
    #[serde(skip)]
    pub mirrored: bool,
    pub name: String,
    pub name_zh: String,
    pub region: String,
    pub license: String,
    pub kit: String,
    pub is_lab: bool,
    #[serde(default)]
    pub arena_size: Option<[f32; 2]>,
    pub default_laps: u32,
    pub f1_laps: u32,
    pub road_width: f32,
    pub sky_top: String,
    pub sky_horizon: String,
    pub fog_color: String,
    pub gold_ms: u32,
    pub silver_ms: u32,
    pub bronze_ms: u32,
    pub checkpoint_bonus_s: f32,
    pub initial_rush_s: f32,
    pub building_density: f32,
    pub points: Vec<[f32; 5]>,
    pub drs_zones: Vec<[f32; 2]>,
    pub pit_lane: [f32; 3],
    pub checkpoints: Vec<f32>,
    pub boost_pads: Vec<[f32; 2]>,
    /// Take-off fraction and vertical impulse in metres per second.
    #[serde(default)]
    pub jumps: Vec<[f32; 2]>,
    #[serde(default)]
    pub water_zones: Vec<[f32; 2]>,
    #[serde(default)]
    pub steam_zones: Vec<[f32; 2]>,
    #[serde(default)]
    pub searchlights: Vec<[f32; 3]>,
    #[serde(default)]
    pub bridges: Vec<BridgeSpan>,
    #[serde(default)]
    pub riverbanks: Vec<[f32; 4]>,
    #[serde(default)]
    pub landmarks: Vec<LandmarkPlacement>,
}

fn first_revision() -> u32 {
    1
}

impl TrackDef {
    pub fn required_license(&self) -> LicenseTier {
        LicenseTier::parse(&self.license).expect("validated track licence")
    }

    /// Preserve v0.3.1 record keys for forwards, revision-one circuits.
    pub fn record_key(&self) -> String {
        self.key_for(self.mirrored)
    }

    pub fn key_for(&self, mirrored: bool) -> String {
        if !mirrored && self.route_revision == 1 {
            self.id.clone()
        } else {
            let direction = if mirrored { "mirror" } else { "forward" };
            format!("{}@{}:{direction}", self.id, self.route_revision)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Registry {
    pub cups: Vec<Cup>,
    pub root: PathBuf,
    pub vehicles: Vec<VehicleDef>,
    pub parts: Vec<PartDef>,
    pub kits: Vec<BuildingKitDef>,
    pub tracks: Vec<TrackDef>,
}

pub fn find_assets_root() -> PathBuf {
    let mut tries = Vec::new();
    if let Some(d) = std::env::var_os("GIZLET_APP_DIR") {
        tries.push(PathBuf::from(d));
    }
    #[cfg(target_os = "emscripten")]
    tries.push(PathBuf::from("/"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin) = exe.parent() {
            tries.push(bin.to_path_buf());
            if let Some(up) = bin.parent() {
                tries.push(up.join("Resources"));
                tries.push(up.to_path_buf());
            }
        }
    }
    tries.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    tries.push(PathBuf::from("."));
    for cand in tries {
        if cand.join("assets/parts/parts.toml").is_file() {
            return cand.join("assets");
        }
    }
    PathBuf::from("assets")
}

impl Registry {
    pub fn load() -> Result<Registry, String> {
        Self::load_from(&find_assets_root())
    }

    pub fn load_from(root: &Path) -> Result<Registry, String> {
        let mut vehicles = Vec::new();
        let v_dir = root.join("vehicles");
        if let Ok(entries) = std::fs::read_dir(&v_dir) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for d in dirs {
                let toml_p = d.join("vehicle.toml");
                if toml_p.is_file() {
                    let raw = std::fs::read_to_string(&toml_p).map_err(|e| format!("{}: {e}", toml_p.display()))?;
                    let mut v: VehicleDef = toml::from_str(&raw).map_err(|e| format!("{}: {e}", toml_p.display()))?;
                    if !v.body_kits.is_empty() {
                        for (i, kit) in v.body_kits.iter().enumerate() {
                            if kit.id.is_empty()
                                || kit.id == DEFAULT_BODY_KIT
                                || v.body_kits[..i].iter().any(|k| k.id == kit.id)
                            {
                                return Err(format!(
                                    "{}: invalid or duplicate body kit '{}'",
                                    toml_p.display(),
                                    kit.id
                                ));
                            }
                        }
                        v.body_kits.insert(
                            0,
                            BodyKit {
                                id: DEFAULT_BODY_KIT.into(),
                                name: "Aurora".into(),
                                name_zh: "极光".into(),
                                body_glb: v.body_glb.clone(),
                                lite_glb: v.lite_glb.clone(),
                            },
                        );
                    }
                    v.dir = d;
                    vehicles.push(v);
                }
            }
        }
        // Keep starter car (price == 0) first, then ascending price
        vehicles.sort_by_key(|v| (v.price, v.id.clone()));
        if vehicles.is_empty() {
            return Err(format!("no vehicles found in {}", v_dir.display()));
        }

        let p_path = root.join("parts/parts.toml");
        let raw_p = std::fs::read_to_string(&p_path).map_err(|e| format!("{}: {e}", p_path.display()))?;
        let pf: PartsFile = toml::from_str(&raw_p).map_err(|e| format!("{}: {e}", p_path.display()))?;

        pf.validate()?;

        let mut kits = Vec::new();
        let b_dir = root.join("buildings");
        if let Ok(entries) = std::fs::read_dir(&b_dir) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for d in dirs {
                let kt = d.join("kit.toml");
                if kt.is_file() {
                    let raw = std::fs::read_to_string(&kt).map_err(|e| format!("{}: {e}", kt.display()))?;
                    let mut k: BuildingKitDef = toml::from_str(&raw).map_err(|e| format!("{}: {e}", kt.display()))?;
                    k.dir = d;
                    kits.push(k);
                }
            }
        }

        let mut tracks = Vec::new();
        let t_dir = root.join("tracks");
        if let Ok(entries) = std::fs::read_dir(&t_dir) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for d in dirs {
                let tt = d.join("track.toml");
                if tt.is_file() {
                    let raw = std::fs::read_to_string(&tt).map_err(|e| format!("{}: {e}", tt.display()))?;
                    let t: TrackDef = toml::from_str(&raw).map_err(|e| format!("{}: {e}", tt.display()))?;
                    for span in &t.bridges {
                        if !(0.0 <= span.start && span.start < span.end && span.end <= 1.0) || t.is_lab {
                            return Err(format!("{}: invalid bridge span", tt.display()));
                        }
                    }
                    for &[x0, z0, x1, z1] in &t.riverbanks {
                        if t.is_lab || !(x0 < x1 && z0 < z1) || ![x0, x1, z0, z1].iter().all(|x| x.is_finite()) {
                            return Err(format!("{}: invalid riverbank footprint", tt.display()));
                        }
                    }
                    if t.is_lab
                        && t.arena_size
                            .is_some_and(|size| size.iter().any(|m| !m.is_finite() || *m <= 2.0))
                    {
                        return Err(format!(
                            "{}: arena width and length must be greater than 2 m",
                            tt.display()
                        ));
                    }
                    if !t
                        .id
                        .as_bytes()
                        .iter()
                        .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
                        || t.id.is_empty()
                        || t.route_revision == 0
                        || LicenseTier::parse(&t.license).is_none()
                        || tracks.iter().any(|v: &TrackDef| v.id == t.id)
                    {
                        return Err(format!("{}: invalid track ID, revision or licence", tt.display()));
                    }
                    if t.jumps.iter().any(|&[at,impulse]| t.is_lab || !(0.0..1.0).contains(&at)
                        || !(4.0..=12.0).contains(&impulse)) {
                        return Err(format!("{}: invalid jump",tt.display()));
                    }
                    for &[lo,hi] in t.water_zones.iter().chain(&t.steam_zones) {
                        if t.is_lab || !(0.<=lo && lo<hi && hi<=1.) {
                            return Err(format!("{}: invalid surface interval",tt.display()));
                        }
                    }
                    if t.searchlights.len()>6 || !t.searchlights.iter().flatten().all(|v|v.is_finite()) {
                        return Err(format!("{}: invalid searchlight anchors",tt.display()));
                    }
                    if !kits.iter().any(|k|k.id==t.kit) {
                        return Err(format!("{}: no building kit {}",tt.display(),t.kit));
                    }
                    tracks.push(t);
                }
            }
        }
        // Keep Shanghai as the default and practice arenas outside the circuit selector.
        tracks.sort_by_key(|t| (t.is_lab, t.id != "shanghai_bund", t.id.clone()));
        if tracks.iter().all(|track| track.is_lab) {
            return Err(format!("no racing circuits found in {}", t_dir.display()));
        }

        let mut reg = Registry {
            root: root.to_path_buf(),
            vehicles,
            parts: pf.parts,
            kits,
            tracks,
            cups: Vec::new(),
        };
        reg.cups = crate::cups::load(include_str!("../assets/cups.toml"), &reg)?;
        Ok(reg)
    }

    pub fn vehicle(&self, id: &str) -> &VehicleDef {
        self.vehicles.iter().find(|v| v.id == id).unwrap_or(&self.vehicles[0])
    }

    pub fn find_track(&self, id: &str) -> Option<&TrackDef> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track(&self, id: &str) -> &TrackDef {
        self.find_track(id)
            .unwrap_or_else(|| panic!("missing required track {id}"))
    }

    pub fn kit(&self, id: &str) -> &BuildingKitDef {
        self.kits.iter().find(|k| k.id == id).unwrap_or(&self.kits[0])
    }

    pub fn part_for_slot(&self, slot: &str, level: u8) -> Option<&PartDef> {
        self.parts
            .iter()
            .find(|p| p.slot == slot && level >= p.min_level && level <= p.max_level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_build_has_four_distinct_and_valid_mounts() {
        let reg = Registry::load().unwrap();
        let slots = ["engine", "wheels", "nitro", "wing"];
        for mut code in 0u16..256 {
            let mut ids = std::collections::BTreeSet::new();
            for slot in slots {
                let level = (code % 4 + 1) as u8;
                code /= 4;
                let p = reg.part_for_slot(slot, level).expect("unmapped level");
                assert_eq!((p.min_level, p.max_level), (level, level));
                assert!(ids.insert(&p.id));
            }
        }
        for slot in slots {
            assert!(reg.part_for_slot(slot, 0).is_none() && reg.part_for_slot(slot, 5).is_none());
        }
        let mut invalid = PartsFile { parts: reg.parts };
        invalid.parts[0].socket = "socket_driver".into();
        assert!(invalid.validate().is_err());
        invalid.parts[0] = invalid.parts[1].clone();
        assert!(invalid.validate().is_err());
        invalid.parts.remove(0);
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn mounted_part_ranges_survive_the_runtime_loader() {
        let registry = Registry::load().unwrap();
        for part in &registry.parts {
            let mesh = crate::glb::load_static_cpu_glb(&registry.root.join("parts").join(&part.glb)).unwrap();
            assert!(mesh.tri_count() > part.moving_triangles);
            assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
            if part.slot == "wheels" {
                let radius = mesh.positions.iter().map(|v| v[1].hypot(v[2])).fold(0f32, f32::max);
                assert!((radius - 0.303).abs() < 0.0001, "lost axle radius on {}", part.id);
            }
            if part.moving_triangles == 0 {
                continue;
            }
            let moving = &mesh.indices[mesh.indices.len() - part.moving_triangles * 3..];
            let points = || moving.iter().map(|&i| mesh.positions[i as usize]);
            match (part.slot.as_str(), part.min_level) {
                ("wing", 3) => assert!(points().all(|[_, y, _]| y > 0.32), "mount should stay fixed on DRS"),
                ("wing", 4) => assert!(points().any(|[_, y, _]| y < -0.5) && points().any(|[_, y, _]| y > 0.4)),
                ("nitro", _) => {
                    for side in [-1., 1.] {
                        assert!(
                            points().any(|[x, _, z]| x * side > 0.294 && z < -0.106),
                            "missing nozzle"
                        );
                    }
                }
                _ => panic!("unexpected moving part {}", part.id),
            }
        }
    }

    #[test]
    fn loads_seed_registries() {
        let reg = Registry::load().expect("load seed registries");
        let layouts = [
            ("kart_base", WheelLayout::Kart),
            ("ofo199", WheelLayout::Bicycle),
            ("tofu86", WheelLayout::Enclosed),
        ];
        for (id, layout) in layouts {
            let v = reg.vehicles.iter().find(|v| v.id == id).expect("missing vehicle");
            assert_eq!(v.layout, layout);
            assert_eq!(v.has_rider(), id != "tofu86");
        }
        assert_eq!(reg.parts.len(), 16);
        assert!(!reg.kits.is_empty());
        assert!(reg.tracks.len() >= 2);
        assert!(reg.tracks.iter().any(|t| t.id == "shanghai_bund"));
        assert!(reg.tracks.iter().any(|t| t.id == "drift_lab"));
    }

    /// The Gizlet Store rejects an index whose control descriptions are
    /// empty or longer than 60 characters (`controls[n].action`).
    #[test]
    fn store_manifest_controls_fit_store_limits() {
        let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("gizlet.toml")).unwrap();
        let manifest: toml::Value = toml::from_str(&text).unwrap();
        let controls = manifest["controls"].as_array().expect("[[controls]]");
        assert!(!controls.is_empty());
        for (i, c) in controls.iter().enumerate() {
            let mut texts = vec![("action".to_string(), c["action"].as_str().unwrap_or("").to_string())];
            if let Some(t) = c.get("actions").and_then(|a| a.as_table()) {
                for (lang, v) in t {
                    texts.push((format!("actions.{lang}"), v.as_str().unwrap_or("").to_string()));
                }
            }
            for (field, v) in texts {
                let n = v.chars().count();
                assert!(n > 0 && n <= 60, "controls[{i}].{field} is {n} characters: {v}");
            }
        }
    }
}
