//! Coins, Garage instances, 4-slot upgrades, sudden Clunker breakdown,
//! scrap-for-coins economy (with last-car anti-deadlock), 5-tier License
//! progression, and atomic `save.json` persistence.

use crate::registry::cosmetics::Series;
use crate::registry::{Registry, TrackDef, VehicleDef, DEFAULT_BODY_KIT};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    fn cc_restore_save();
    fn cc_flush_save() -> i32;
}

pub const UPGRADE_COSTS: [u32; 4] = [0, 350, 800, 1600]; // Lv1->2, Lv2->3, Lv3->4
pub const PAINT_COST: u32 = 300;
pub const FLAME_COST: u32 = 500;
pub const DRIVER_COUNT: usize = 4;
const STARTER_KART_SCHEMA: u32 = 2;

pub const PAINT_PALETTE: [&str; 7] = [
    "#FACC15", "#F8FAFC", "#E53E29", "#38BDF8", "#10B981", "#A855F7", "#EC4899",
];
/// Keep the seven shop swatches in order. A unique factory finish stays selectable.
pub fn paint_colors(factory: &str) -> impl Iterator<Item = &str> {
    PAINT_PALETTE
        .into_iter()
        .chain((!PAINT_PALETTE.contains(&factory)).then_some(factory))
}

pub const FLAME_PALETTE: [&str; 5] = [
    "#22D3EE", "#FBBF24", "#A855F7", "#34D399", "#F97316",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LicenseTier {
    Rookie = 0,
    L3 = 1,
    L2 = 2,
    L1 = 3,
    Pro = 4,
}

impl LicenseTier {
    pub const ALL: [LicenseTier; 5] = [
        LicenseTier::Rookie,
        LicenseTier::L3,
        LicenseTier::L2,
        LicenseTier::L1,
        LicenseTier::Pro,
    ];

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|tier| tier.code().eq_ignore_ascii_case(code))
    }

    pub fn prerequisite(self) -> Option<Self> {
        Some(Self::ALL[(self as usize).checked_sub(1)?])
    }

    pub fn code(self) -> &'static str {
        match self {
            LicenseTier::Rookie => "ROOKIE",
            LicenseTier::L3 => "L3",
            LicenseTier::L2 => "L2",
            LicenseTier::L1 => "L1",
            LicenseTier::Pro => "PRO",
        }
    }

    pub fn name(self, zh: bool) -> &'static str {
        match (self, zh) {
            (LicenseTier::Rookie, true) => "新手执照",
            (LicenseTier::Rookie, false) => "Rookie License",
            (LicenseTier::L3, true) => "初级驾照 L3",
            (LicenseTier::L3, false) => "Junior L3",
            (LicenseTier::L2, true) => "中级驾照 L2",
            (LicenseTier::L2, false) => "Intermediate L2",
            (LicenseTier::L1, true) => "高级驾照 L1",
            (LicenseTier::L1, false) => "Master L1",
            (LicenseTier::Pro, true) => "都市车神 PRO",
            (LicenseTier::Pro, false) => "Street PRO",
        }
    }

    pub fn speed_class(self) -> SpeedClass {
        match self {
            LicenseTier::Rookie => SpeedClass::S1,
            LicenseTier::L3 => SpeedClass::S2,
            LicenseTier::L2 => SpeedClass::S3,
            LicenseTier::L1 | LicenseTier::Pro => SpeedClass::S4,
        }
    }

    pub fn pass_bonus(self) -> u32 {
        match self {
            LicenseTier::Rookie => 0,
            LicenseTier::L3 => 800,
            LicenseTier::L2 => 1500,
            LicenseTier::L1 => 2500,
            LicenseTier::Pro => 4000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedClass {
    S1,
    S2,
    S3,
    S4,
}

impl SpeedClass {
    pub fn label(self) -> &'static str {
        match self {
            SpeedClass::S1 => "S1 (185 km/h)",
            SpeedClass::S2 => "S2 (210 km/h)",
            SpeedClass::S3 => "S3 (235 km/h)",
            SpeedClass::S4 => "S4 (260 km/h)",
        }
    }

    /// World-unit top cruise speed (m/s scaled so 185 km/h feels crisp on 16m road).
    pub fn cruise_mps(self) -> f32 {
        match self {
            SpeedClass::S1 => 46.0,
            SpeedClass::S2 => 52.0,
            SpeedClass::S3 => 58.0,
            SpeedClass::S4 => 64.0,
        }
    }

    pub fn kmh_scale(self) -> f32 {
        match self {
            SpeedClass::S1 => 185.0 / 46.0,
            SpeedClass::S2 => 210.0 / 52.0,
            SpeedClass::S3 => 235.0 / 58.0,
            SpeedClass::S4 => 260.0 / 64.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaceMode {
    /// Quick Race: 4 karts, 3 laps, the player starts at the back.
    StreetRace,
    DriftLab,
    TimeAttack,
    CheckpointRush,
    Knockout,
    CityF1GP,
    Tournament,
}

impl RaceMode {
    pub const ALL: [RaceMode; 7] = [
        RaceMode::StreetRace,
        RaceMode::DriftLab,
        RaceMode::TimeAttack,
        RaceMode::CheckpointRush,
        RaceMode::Knockout,
        RaceMode::CityF1GP,
        RaceMode::Tournament,
    ];

    pub fn name(self, zh: bool) -> &'static str {
        match (self, zh) {
            (RaceMode::StreetRace, true) => "街头竞速",
            (RaceMode::StreetRace, false) => "Street Race",
            (RaceMode::DriftLab, true) => "漂移练习场",
            (RaceMode::DriftLab, false) => "Drift Lab",
            (RaceMode::TimeAttack, true) => "计时赛 (幽灵车)",
            (RaceMode::TimeAttack, false) => "Time Attack",
            (RaceMode::CheckpointRush, true) => "卡点赛 (Hot Gate)",
            (RaceMode::CheckpointRush, false) => "Checkpoint Rush",
            (RaceMode::Knockout, true) => "末位淘汰赛",
            (RaceMode::Knockout, false) => "Knockout Race",
            (RaceMode::CityF1GP, true) => "F1 城市大奖赛",
            (RaceMode::CityF1GP, false) => "City F1 GP",
            (RaceMode::Tournament, true) => "世界巡回杯",
            (RaceMode::Tournament, false) => "World Tour Cup",
        }
    }

    pub fn consumes_mileage(self) -> bool {
        !matches!(self, RaceMode::DriftLab)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpgradeSlot {
    Engine,
    Wheels,
    Nitro,
    Ecu,
}

impl UpgradeSlot {
    pub const ALL: [UpgradeSlot; 4] = [
        UpgradeSlot::Engine,
        UpgradeSlot::Wheels,
        UpgradeSlot::Nitro,
        UpgradeSlot::Ecu,
    ];

    pub fn registry_key(self) -> &'static str {
        match self {
            UpgradeSlot::Engine => "engine",
            UpgradeSlot::Wheels => "wheels",
            UpgradeSlot::Nitro => "nitro",
            UpgradeSlot::Ecu => "wing",
        }
    }

    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (UpgradeSlot::Engine, true) => "引擎 Engine",
            (UpgradeSlot::Engine, false) => "Engine",
            (UpgradeSlot::Wheels, true) => "轮胎 Tires",
            (UpgradeSlot::Wheels, false) => "Tires",
            (UpgradeSlot::Nitro, true) => "氮气罐 Nitro",
            (UpgradeSlot::Nitro, false) => "Nitro",
            (UpgradeSlot::Ecu, true) => "漂移芯片 ECU",
            (UpgradeSlot::Ecu, false) => "Drift ECU",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpgradeLevels {
    pub engine: u8,
    pub wheels: u8,
    pub nitro: u8,
    pub ecu: u8,
}

impl Default for UpgradeLevels {
    fn default() -> Self {
        Self { engine: 1, wheels: 1, nitro: 1, ecu: 1 }
    }
}

impl UpgradeLevels {
    pub fn get(&self, slot: UpgradeSlot) -> u8 {
        match slot {
            UpgradeSlot::Engine => self.engine,
            UpgradeSlot::Wheels => self.wheels,
            UpgradeSlot::Nitro => self.nitro,
            UpgradeSlot::Ecu => self.ecu,
        }
    }

    pub fn set(&mut self, slot: UpgradeSlot, lv: u8) {
        match slot {
            UpgradeSlot::Engine => self.engine = lv,
            UpgradeSlot::Wheels => self.wheels = lv,
            UpgradeSlot::Nitro => self.nitro = lv,
            UpgradeSlot::Ecu => self.ecu = lv,
        }
    }

    pub fn total(&self) -> u8 {
        self.engine + self.wheels + self.nitro + self.ecu
    }
}

fn default_body_kit() -> String {
    DEFAULT_BODY_KIT.into()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cosmetics {
    pub number: Option<u8>,
    pub rim: bool,
    pub vinyl: Option<Series>,
    pub helmet: Option<Series>,
}

impl Cosmetics {
    pub fn fitted(mut self, vehicle: &VehicleDef) -> Self {
        if vehicle.body_kits.is_empty() {
            self.number = None;
            self.vinyl = None;
        }
        self.number = self.number.filter(|n| *n < 100);
        self.rim &= !vehicle.bicycle();
        if !vehicle.has_rider() {
            self.helmet = None;
        }
        self
    }

    fn authorized(mut self, wins: &BTreeSet<String>) -> Self {
        self.vinyl = self.vinyl.filter(|s| wins.contains(s.cup()));
        self.helmet = self.helmet.filter(|s| wins.contains(s.cup()));
        self
    }
}

// An unknown future selection must not reset an otherwise valid garage.
fn read_cosmetics<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Cosmetics, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KartInstance {
    pub uid: u32,
    pub vehicle_id: String,
    pub races_run: u32,
    pub max_races: u32,
    pub clunker: bool,
    pub upgrades: UpgradeLevels,
    pub invested_coins: u32,
    pub trophies: u32,
    /// Cosmetic only. The stable ID survives reordering the vehicle manifest.
    #[serde(default = "default_body_kit")]
    pub body_kit: String,
    #[serde(default, deserialize_with = "read_cosmetics")]
    pub cosmetics: Cosmetics,
    pub paint: String,
    pub flame: String,
    pub owned_paints: Vec<String>,
    pub owned_flames: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct ComputedStats {
    pub speed: u32,
    pub drift: u32,
    pub charge: u32,
    pub nitro: u32,
    pub speed_mult: f32,
    pub charge_mult: f32,
    pub nitro_dur_s: f32,
    pub wall_keep: f32,
}

impl KartInstance {
    pub fn new(uid: u32, def: &VehicleDef) -> Self {
        Self {
            uid,
            vehicle_id: def.id.clone(),
            races_run: 0,
            max_races: def.max_races,
            clunker: false,
            upgrades: UpgradeLevels::default(),
            invested_coins: 0,
            trophies: 0,
            body_kit: default_body_kit(),
            cosmetics: Cosmetics::default(),
            paint: def.default_paint.clone(),
            flame: def.default_flame.clone(),
            owned_paints: vec![def.default_paint.clone()],
            owned_flames: vec![def.default_flame.clone()],
        }
    }

    pub fn remaining_races(&self) -> u32 {
        self.max_races.saturating_sub(self.races_run)
    }

    pub fn near_expiry(&self) -> bool {
        !self.clunker && self.remaining_races() <= 3
    }

    pub fn computed(&self, def: &VehicleDef) -> ComputedStats {
        let b_spd = (self.upgrades.engine.saturating_sub(1) as u32) * 5;
        let b_drf = (self.upgrades.wheels.saturating_sub(1) as u32) * 5;
        let b_n2o = (self.upgrades.nitro.saturating_sub(1) as u32) * 5;
        let b_chg = (self.upgrades.ecu.saturating_sub(1) as u32) * 5;
        let clunk = if self.clunker { def.clunker_speed_mult } else { 1.0 };
        let speed = (((def.stats.speed + b_spd).min(100)) as f32 * clunk).round() as u32;
        let drift = (((def.stats.drift + b_drf).min(100)) as f32 * if self.clunker { 0.90 } else { 1.0 }).round() as u32;
        let charge = (((def.stats.charge + b_chg).min(100)) as f32 * if self.clunker { 0.88 } else { 1.0 }).round() as u32;
        let nitro = (((def.stats.nitro + b_n2o).min(100)) as f32 * clunk).round() as u32;

        // Effective multipliers for 120 Hz physics
        let speed_mult = (0.84 + (speed as f32) * 0.0032).clamp(0.68, 1.24);
        let charge_mult = def.physics.charge_rate * (0.85 + (charge as f32) * 0.0048);
        let nitro_dur_s = (2.45 + (self.upgrades.nitro.saturating_sub(1) as f32) * 0.30) * clunk;
        let wall_keep = (def.physics.wall_keep + (self.upgrades.wheels.saturating_sub(1) as f32) * 0.015).min(0.97);
        ComputedStats { speed, drift, charge, nitro, speed_mult, charge_mult, nitro_dur_s, wall_keep }
    }

    pub fn scrap_value(&self, def: &VehicleDef) -> u32 {
        if self.clunker {
            let base = (def.price as f32 * 0.35).round() as u32;
            let inv = (self.invested_coins as f32 * 0.45).round() as u32;
            base + inv + self.trophies * 80 + 180
        } else {
            let base = (def.price as f32 * 0.50).round() as u32;
            let inv = (self.invested_coins as f32 * 0.60).round() as u32;
            // A brand new free vehicle can be reclaimed at the dealer. Pay
            // back real investment but never mint coins by cycling it.
            base + inv + if def.price == 0 && self.races_run == 0 { 0 } else { 120 }
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrackRecord {
    pub best_ms: Option<u32>,
    pub best_medal: u8, // 0=none, 1=bronze, 2=silver, 3=gold
    pub best_rush_gates: u32,
    pub best_rush_rank: String,
    pub f1_wins: u32,
    /// Unversioned replay kept for clients that recorded it.
    pub pb_ghost: Vec<u8>,
    /// Best time of each lap third in Time Attack, ms (0 = none).
    #[serde(default)]
    pub best_sectors: [u32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time_attack_ghost: Option<TimeAttackGhost>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct TimeAttackGhost {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<GhostSetup>,
    physics_revision: u32,
    pub time_ms: u32,
    pub inputs: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct GhostSetup {
    pub track_id: String,
    pub route_revision: u32,
    pub mirrored: bool,
    pub vehicle_id: String,
    pub upgrades: UpgradeLevels,
    pub clunker: bool,
    pub class: SpeedClass,
    pub assist: bool,
}

impl TimeAttackGhost {
    pub(crate) fn compatible(&self, track: &TrackDef) -> bool {
        match &self.setup {
            Some(s) => {
                s.track_id == track.id && s.route_revision == track.route_revision && s.mirrored == track.mirrored
            }
            // Shanghai is the only circuit that shipped without recorded route metadata.
            None => track.id == "shanghai_bund" && !track.mirrored && track.route_revision == 1,
        }
    }
}

impl TrackRecord {
    // Increment whenever a physics change alters the path produced by the same inputs.
    const GHOST_PHYSICS_REVISION: u32 = 3;

    pub(crate) fn current_ghost(&self) -> Option<&TimeAttackGhost> {
        self.time_attack_ghost
            .as_ref()
            .filter(|ghost| ghost.physics_revision == Self::GHOST_PHYSICS_REVISION && !ghost.inputs.is_empty())
    }

    pub(crate) fn record_ghost(&mut self, time_ms: u32, inputs: Vec<u8>) {
        self.record_run(time_ms, inputs, None);
    }

    pub(crate) fn record_run(&mut self, time_ms: u32, inputs: Vec<u8>, setup: Option<GhostSetup>) {
        if !inputs.is_empty() && self.current_ghost().is_none_or(|ghost| time_ms < ghost.time_ms) {
            self.time_attack_ghost = Some(TimeAttackGhost {
                setup,
                physics_revision: Self::GHOST_PHYSICS_REVISION,
                time_ms,
                inputs,
            });
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveData {
    pub schema: u32,
    pub lang: String,
    #[serde(default, deserialize_with = "read_driver_index")]
    pub driver_index: usize,
    pub coins: u32,
    pub total_coins_earned: u32,
    pub ofo_refund_trophy: bool,
    pub next_uid: u32,
    pub active_uid: u32,
    pub license: LicenseTier,
    pub passed_exams: BTreeSet<String>,
    pub lab_drills_cleared: BTreeSet<String>,
    pub garage: Vec<KartInstance>,
    pub records: BTreeMap<String, TrackRecord>,
    pub novice_boost_assist: bool,
    pub tour_wins: u32,
    #[serde(default)]
    pub cups: BTreeMap<String, crate::cups::CupProgress>,
    #[serde(default)]
    pub cup_paints: BTreeSet<String>,
    #[serde(default)]
    pub won_cups: BTreeSet<String>,
    #[serde(default)]
    pub mirrored: bool,
    #[serde(default)]
    pub mirror_unlocked: bool,
    /// Background music on/off (pause menu).
    #[serde(default = "enabled_by_default")]
    pub music_on: bool,
    #[serde(default)]
    pub music_low: bool,
    #[serde(default = "enabled_by_default")]
    pub rumble_on: bool,
    #[serde(default = "enabled_by_default")]
    pub motion_fx: bool,
    #[serde(skip)]
    pub save_dir: PathBuf,
    #[serde(skip)]
    pub last_write_failed: bool,
}

fn enabled_by_default() -> bool {
    true
}

// An unavailable driver falls back to Blaze without discarding the garage.
fn read_driver_index<'de, D: serde::Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_u64().filter(|&i| i < DRIVER_COUNT as u64).unwrap_or(0) as usize)
}

impl SaveData {
    pub fn fresh(reg: &Registry) -> Self {
        Self {
            schema: STARTER_KART_SCHEMA,
            lang: Self::default_lang(),
            driver_index: 0,
            coins: 450,
            total_coins_earned: 0,
            ofo_refund_trophy: false,
            next_uid: 3,
            active_uid: 1,
            license: LicenseTier::Rookie,
            passed_exams: BTreeSet::new(),
            lab_drills_cleared: BTreeSet::new(),
            garage: vec![
                KartInstance::new(1, reg.vehicle("kart_base")),
                KartInstance::new(2, reg.vehicle("ofo199")),
            ],
            records: BTreeMap::new(),
            novice_boost_assist: true,
            tour_wins: 0,
            cups: BTreeMap::new(),
            cup_paints: BTreeSet::new(),
            won_cups: BTreeSet::new(),
            mirrored: false,
            mirror_unlocked: false,
            music_on: true,
            music_low: false,
            rumble_on: true,
            motion_fx: true,
            save_dir: Self::resolve_dir(),
            last_write_failed: false,
        }
    }

    fn default_lang() -> String {
        if std::env::var("GIZLET_LANG").is_ok_and(|v| v.to_lowercase().starts_with("en")) {
            "en".into()
        } else {
            "zh".into()
        }
    }

    fn resolve_dir() -> PathBuf {
        if let Some(d) = std::env::var_os("GIZLET_SAVE_DIR") {
            return PathBuf::from(d);
        }
        #[cfg(target_os = "emscripten")]
        return PathBuf::from("/save");
        #[cfg(not(target_os = "emscripten"))]
        {
            if cfg!(target_os = "macos") {
                if let Some(h) = std::env::var_os("HOME") {
                    return PathBuf::from(h).join("Library/Application Support/io.github.idy.citycart");
                }
            } else if cfg!(windows) {
                if let Some(b) = std::env::var_os("LOCALAPPDATA") {
                    return PathBuf::from(b).join("CityCart/saves");
                }
            }
            PathBuf::from("save")
        }
    }

    fn restore_garage(&mut self, reg: &Registry) {
        // Grant the new starter only once, even if it is later scrapped.
        let grant_starter =
            self.schema < STARTER_KART_SCHEMA && !self.garage.iter().any(|k| k.vehicle_id == "kart_base");
        if self.garage.is_empty() || grant_starter {
            let last_uid = self.garage.iter().map(|k| k.uid).max().unwrap_or(0);
            let uid = self.next_uid.max(last_uid + 1);
            self.garage.push(KartInstance::new(uid, reg.vehicle("kart_base")));
            self.next_uid = uid + 1;
        }
        for (id, cup) in &self.cups {
            if crate::cups::TourState::won(cup) {
                self.won_cups.insert(id.clone());
            }
        }
        for kart in &mut self.garage {
            let def = reg.vehicle(&kart.vehicle_id);
            kart.cosmetics = kart.cosmetics.fitted(def).authorized(&self.won_cups);
            if kart.body_kit != DEFAULT_BODY_KIT && def.kit_index(&kart.body_kit) == 0 {
                kart.body_kit = default_body_kit();
            }
        }
        self.schema = self.schema.max(STARTER_KART_SCHEMA);
        if !self.garage.iter().any(|k| k.uid == self.active_uid) {
            self.active_uid = self.garage[0].uid;
        }
    }

    pub fn load(reg: &Registry) -> Self {
        #[cfg(target_os = "emscripten")]
        unsafe {
            cc_restore_save()
        };
        let dir = Self::resolve_dir();
        let path = dir.join("save.json");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(mut s) = serde_json::from_str::<SaveData>(&raw) {
                s.save_dir = dir;
                s.restore_garage(reg);
                return s;
            }
        }
        Self::fresh(reg)
    }

    pub fn persist(&mut self) {
        let Ok(json) = serde_json::to_string_pretty(self) else { return };
        if std::fs::create_dir_all(&self.save_dir).is_err() {
            self.last_write_failed = true;
            return;
        }
        let tmp = self.save_dir.join("save.json.tmp");
        let dst = self.save_dir.join("save.json");
        if std::fs::write(&tmp, &json).is_ok() && std::fs::rename(&tmp, &dst).is_ok() {
            self.last_write_failed = false;
            #[cfg(target_os = "emscripten")]
            unsafe {
                let _ = cc_flush_save();
            }
        } else if std::fs::write(&dst, &json).is_ok() {
            self.last_write_failed = false;
            #[cfg(target_os = "emscripten")]
            unsafe {
                let _ = cc_flush_save();
            }
        } else {
            self.last_write_failed = true;
        }
    }

    pub fn is_zh(&self) -> bool {
        self.lang != "en"
    }

    pub fn toggle_lang(&mut self) {
        self.lang = if self.is_zh() { "en".into() } else { "zh".into() };
        self.persist();
    }

    pub fn active_kart(&self) -> &KartInstance {
        self.garage.iter().find(|k| k.uid == self.active_uid).unwrap_or(&self.garage[0])
    }

    pub fn active_kart_mut(&mut self) -> &mut KartInstance {
        let uid = self.active_uid;
        if let Some(pos) = self.garage.iter().position(|k| k.uid == uid) {
            &mut self.garage[pos]
        } else {
            &mut self.garage[0]
        }
    }

    pub fn earn_coins(&mut self, amount: u32) -> bool {
        self.coins = self.coins.saturating_add(amount);
        self.total_coins_earned = self.total_coins_earned.saturating_add(amount);
        if !self.ofo_refund_trophy && self.total_coins_earned >= 199 {
            self.ofo_refund_trophy = true;
            return true;
        }
        false
    }

    pub fn owned_free_vehicle(&self, def: &VehicleDef) -> Option<u32> {
        if def.price != 0 {
            return None;
        }
        self.garage
            .iter()
            .find(|k| k.vehicle_id == def.id && !k.clunker)
            .map(|k| k.uid)
    }

    pub fn buy_vehicle(&mut self, def: &VehicleDef) -> Result<u32, &'static str> {
        if let Some(uid) = self.owned_free_vehicle(def) {
            self.active_uid = uid;
            self.persist();
            return Ok(uid);
        }
        if self.coins < def.price {
            return Err("not_enough_coins");
        }
        self.coins -= def.price;
        let uid = self.next_uid;
        self.next_uid += 1;
        self.garage.push(KartInstance::new(uid, def));
        self.active_uid = uid;
        self.persist();
        Ok(uid)
    }

    pub fn upgrade_active(&mut self, slot: UpgradeSlot) -> Result<u8, &'static str> {
        let cur = self.active_kart().upgrades.get(slot);
        if self.active_kart().clunker {
            return Err("clunker_cannot_upgrade");
        }
        if cur >= 4 {
            return Err("max_level");
        }
        let cost = UPGRADE_COSTS[cur as usize];
        if self.coins < cost {
            return Err("not_enough_coins");
        }
        self.coins -= cost;
        let k = self.active_kart_mut();
        k.upgrades.set(slot, cur + 1);
        k.invested_coins += cost;
        self.persist();
        Ok(cur + 1)
    }

    pub fn equip_cosmetics(&mut self, reg: &Registry, style: Cosmetics) -> bool {
        let vehicle = reg.vehicle(&self.active_kart().vehicle_id);
        if style != style.fitted(vehicle).authorized(&self.won_cups) {
            return false;
        }
        self.active_kart_mut().cosmetics = style;
        self.persist();
        true
    }

    pub fn equip_body_kit(&mut self, reg: &Registry, index: usize) {
        let kart = self.active_kart_mut();
        if let Some(kit) = reg.vehicle(&kart.vehicle_id).body_kits.get(index) {
            kart.body_kit.clone_from(&kit.id);
            self.persist();
        }
    }

    pub fn set_paint(&mut self, hex: &str) -> Result<(), &'static str> {
        let owned = self.cup_paints.contains(hex) || self.active_kart().owned_paints.iter().any(|p| p == hex);
        if !owned {
            if self.coins < PAINT_COST {
                return Err("not_enough_coins");
            }
            self.coins -= PAINT_COST;
            let k = self.active_kart_mut();
            k.owned_paints.push(hex.to_string());
            k.invested_coins += PAINT_COST;
        }
        self.active_kart_mut().paint = hex.to_string();
        self.persist();
        Ok(())
    }

    pub fn set_flame(&mut self, hex: &str) -> Result<(), &'static str> {
        let owned = self.active_kart().owned_flames.iter().any(|p| p == hex);
        if !owned {
            if self.coins < FLAME_COST {
                return Err("not_enough_coins");
            }
            self.coins -= FLAME_COST;
            let k = self.active_kart_mut();
            k.owned_flames.push(hex.to_string());
            k.invested_coins += FLAME_COST;
        }
        self.active_kart_mut().flame = hex.to_string();
        self.persist();
        Ok(())
    }

    /// Scrap the active vehicle for coins; refuses when only 1 vehicle remains (zero deadlock).
    pub fn scrap_active(&mut self, reg: &Registry) -> Result<u32, &'static str> {
        if self.garage.len() <= 1 {
            return Err("last_vehicle_protected");
        }
        let uid = self.active_uid;
        let idx = self.garage.iter().position(|k| k.uid == uid).ok_or("not_found")?;
        let def = reg.vehicle(&self.garage[idx].vehicle_id);
        let value = self.garage[idx].scrap_value(def);
        self.garage.remove(idx);
        self.active_uid = self.garage[idx.min(self.garage.len() - 1)].uid;
        self.coins = self.coins.saturating_add(value);
        self.persist();
        Ok(value)
    }

    /// Records completion of an official race; returns true if the car JUST broke down into Clunker state!
    pub fn record_race_mileage(&mut self, mode: RaceMode, won_trophy: bool) -> bool {
        if !mode.consumes_mileage() {
            return false;
        }
        let k = self.active_kart_mut();
        if won_trophy {
            k.trophies += 1;
        }
        if k.clunker {
            return false;
        }
        k.races_run = k.races_run.saturating_add(1);
        if k.races_run >= k.max_races {
            k.clunker = true;
            return true;
        }
        false
    }

    pub fn check_license_promotion(&mut self) -> Option<(LicenseTier, u32)> {
        let checks: [(LicenseTier, &[&str]); 4] = [
            (LicenseTier::L3, &["l3_1", "l3_2", "l3_3"]),
            (LicenseTier::L2, &["l2_1", "l2_2", "l2_3"]),
            (LicenseTier::L1, &["l1_1", "l1_2", "l1_3"]),
            (LicenseTier::Pro, &["pro_1", "pro_2"]),
        ];
        for (tier, reqs) in checks {
            if tier.prerequisite() == Some(self.license) && reqs.iter().all(|id| self.passed_exams.contains(*id)) {
                self.license = tier;
                let bonus = tier.pass_bonus();
                self.earn_coins(bonus);
                return Some((tier, bonus));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regional_prizes_survive_a_new_attempt_and_keep_each_vehicle_independent() {
        use crate::sim::RaceSession;
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        save.save_dir = std::env::temp_dir().join(format!("citycart_gear_{}", std::process::id()));
        save.license = LicenseTier::Pro;
        let budget = save.coins;
        let mut old = serde_json::to_value(&save).unwrap();
        old.as_object_mut().unwrap().remove("won_cups");
        old["garage"][0].as_object_mut().unwrap().remove("cosmetics");
        old["garage"][1]["cosmetics"] = serde_json::json!({"helmet":"retired"});
        let legacy: SaveData = serde_json::from_value(old).unwrap();
        assert!(legacy.garage.iter().all(|k| k.cosmetics == Cosmetics::default()));
        let east = reg.cups.iter().find(|c| c.id == "east").unwrap();
        let look = Cosmetics {
            number: Some(8),
            rim: true,
            vinyl: Some(Series::East),
            helmet: Some(Series::East),
        };
        assert!(!save.equip_cosmetics(&reg, look));
        for _ in 0..east.rounds.len() {
            let race = east.resume(&reg, &save).unwrap();
            let result = race.classified([1, 3, 2, 4], None);
            assert!(race.commit(&result, &mut save));
        }
        assert!(save.equip_cosmetics(&reg, look));
        let retry = east.resume(&reg, &save).unwrap();
        assert!(retry.commit(&retry.classified([4, 1, 2, 3], None), &mut save));
        assert!(save.equip_cosmetics(&reg, look));
        assert_eq!(save.coins, budget);
        save.equip_body_kit(&reg, 2);
        let bytes = std::fs::read(save.save_dir.join("save.json")).unwrap();
        let mut restored: SaveData = serde_json::from_slice(&bytes).unwrap();
        restored.restore_garage(&reg);
        assert_eq!(restored.active_kart().cosmetics, look);
        assert_eq!(restored.garage[1].cosmetics, Cosmetics::default());
        let race = RaceSession::new(&reg, &restored, RaceMode::StreetRace, "shanghai_bund", None, None);
        assert_eq!(race.racers[0].cosmetics, look);
        assert!(race.racers.iter().skip(1).all(|r| r.cosmetics == Cosmetics::default()));
        std::fs::remove_file(save.save_dir.join("save.json")).unwrap();
        std::fs::remove_dir(save.save_dir).unwrap();
    }

    #[test]
    fn kits_round_trip_per_kart_without_spending_or_replacing_progress() {
        let reg = Registry::load().unwrap();
        let def = reg.vehicle("kart_base");
        let mut save = SaveData::fresh(&reg);
        save.save_dir = std::env::temp_dir().join(format!("citycart_kit_test_{}", std::process::id()));
        save.garage.push(KartInstance::new(3, def));
        save.next_uid = 4;
        save.coins = 0;
        save.active_kart_mut().upgrades.nitro = 3;
        save.active_kart_mut().races_run = 7;
        save.active_kart_mut().paint = PAINT_PALETTE[2].into();
        let mut expected = serde_json::to_value(&save).unwrap();
        for id in ["gale", "blaze", DEFAULT_BODY_KIT] {
            save.equip_body_kit(&reg, def.kit_index(id));
            expected["garage"][0]["body_kit"] = id.into();
            let bytes = std::fs::read(save.save_dir.join("save.json")).unwrap();
            let mut restored: SaveData = serde_json::from_slice(&bytes).unwrap();
            restored.restore_garage(&reg);
            assert_eq!(serde_json::to_value(&restored).unwrap(), expected);
        }
        let paints: Vec<_> = paint_colors(&def.default_paint).collect();
        assert_eq!(paints.len(), 8);
        assert_eq!(paints[7], "#2665F5");
        assert_eq!(paint_colors(&reg.vehicle("ofo199").default_paint).count(), 7);
        assert_eq!(paint_colors(&reg.vehicle("tofu86").default_paint).count(), 7);
        let investment = save.active_kart().invested_coins;
        save.set_paint(paints[7]).unwrap();
        assert_eq!(save.active_kart().paint, def.default_paint);
        assert_eq!(save.active_kart().invested_coins, investment);
        assert_eq!(save.coins, 0);
        std::fs::remove_file(save.save_dir.join("save.json")).unwrap();
        std::fs::remove_dir(save.save_dir).unwrap();
    }

    #[test]
    fn old_or_missing_body_kits_fall_back_to_stock() {
        let reg = Registry::load().unwrap();
        let mut raw = serde_json::to_value(SaveData::fresh(&reg)).unwrap();
        raw["garage"][0].as_object_mut().unwrap().remove("body_kit");
        raw["garage"][1]["body_kit"] = "gale".into();
        let mut restored: SaveData = serde_json::from_value(raw).unwrap();
        restored.restore_garage(&reg);
        assert_eq!(restored.garage.len(), 2);
        assert_eq!(restored.garage[0].body_kit, "aurora");
        assert_eq!(restored.garage[1].vehicle_id, "ofo199");
        assert!(reg.vehicle("ofo199").body_kits.is_empty());
        assert!(reg.vehicle("tofu86").body_kits.is_empty());
        restored.active_kart_mut().body_kit = "retired".into();
        restored.restore_garage(&reg);
        assert_eq!(restored.active_kart().body_kit, "aurora");
    }

    #[test]
    fn driver_choice_round_trips_and_unknown_drivers_do_not_reset_progress() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        assert_eq!(save.driver_index, 0);
        assert_eq!(save.active_kart().vehicle_id, "kart_base");
        assert_eq!(save.garage[1].vehicle_id, "ofo199");
        save.coins = 2468;
        for index in 0..DRIVER_COUNT {
            save.driver_index = index;
            let restored: SaveData = serde_json::from_value(serde_json::to_value(&save).unwrap()).unwrap();
            assert_eq!(restored.driver_index, index);
        }
        for invalid in [-1, DRIVER_COUNT as i32, 999] {
            let mut raw = serde_json::to_value(&save).unwrap();
            raw["driver_index"] = invalid.into();
            let restored: SaveData = serde_json::from_value(raw).unwrap();
            assert_eq!(restored.driver_index, 0);
            assert_eq!(restored.coins, 2468);
        }
    }

    #[test]
    fn original_garage_keeps_the_selected_vehicle_and_receives_one_starter() {
        let reg = Registry::load().unwrap();
        let mut old = SaveData::fresh(&reg);
        old.schema = 1;
        old.garage = vec![
            KartInstance::new(1, reg.vehicle("ofo199")),
            KartInstance::new(7, reg.vehicle("tofu86")),
        ];
        old.active_uid = 7;
        old.next_uid = 8;
        old.active_kart_mut().upgrades.nitro = 3;
        old.active_kart_mut().trophies = 4;
        let mut raw = serde_json::to_value(&old).unwrap();
        raw.as_object_mut().unwrap().remove("driver_index");
        let mut restored: SaveData = serde_json::from_value(raw).unwrap();
        restored.restore_garage(&reg);
        assert_eq!(restored.driver_index, 0);
        assert_eq!(restored.active_uid, 7);
        assert_eq!(restored.next_uid, 9);
        assert_eq!(restored.garage[2].vehicle_id, "kart_base");
        assert_eq!(restored.garage[2].uid, 8);
        restored.restore_garage(&reg);
        assert_eq!(restored.garage.len(), 3);
        restored.garage.pop();
        let mut reopened: SaveData = serde_json::from_value(serde_json::to_value(restored).unwrap()).unwrap();
        reopened.restore_garage(&reg);
        assert_eq!(reopened.garage.len(), 2);
        assert_eq!(
            serde_json::to_value(reopened.garage).unwrap(),
            serde_json::to_value(old.garage).unwrap()
        );
    }

    #[test]
    fn free_starters_are_selected_without_duplicates_or_scrap_profit() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        save.save_dir = std::env::temp_dir().join("citycart_test_starters");
        let coins = save.coins;
        for id in ["kart_base", "ofo199"] {
            let def = reg.vehicle(id);
            let existing = save.owned_free_vehicle(def).unwrap();
            assert_eq!(save.buy_vehicle(def), Ok(existing));
            assert_eq!(save.active_uid, existing);
            assert_eq!(save.garage.len(), 2);
            assert_eq!(save.scrap_active(&reg), Ok(0));
            assert!(save.buy_vehicle(def).is_ok());
            assert_eq!(save.coins, coins);
            assert_eq!(save.garage.len(), 2);
        }
    }

    #[test]
    fn older_saves_keep_music_mute_and_default_to_camera_effects() {
        let reg = Registry::load().unwrap();
        let mut saved = serde_json::to_value(SaveData::fresh(&reg)).unwrap();
        let fields = saved.as_object_mut().unwrap();
        fields.insert("music_on".to_string(), false.into());
        fields.remove("music_low");
        fields.remove("motion_fx");
        let restored: SaveData = serde_json::from_value(saved).unwrap();
        assert!(!restored.music_on);
        assert!(!restored.music_low);
        assert!(restored.motion_fx);
    }

    #[test]
    fn old_track_records_keep_results_while_recording_a_compatible_ghost() {
        use crate::sim::RaceSession;

        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        let track = "shanghai_bund";
        let record: TrackRecord = serde_json::from_str(
            r#"{"best_ms":31000,"best_medal":3,"best_rush_gates":0,"best_rush_rank":"",
                "f1_wins":0,"pb_ghost":[4,10,0],"best_sectors":[10000,11000,10000]}"#,
        )
        .unwrap();
        save.records.insert(track.into(), record);
        let session = RaceSession::new(&reg, &save, RaceMode::TimeAttack, track, None, None);
        assert!(session.ghost_racer_idx.is_none());

        let record = save.records.get_mut(track).unwrap();
        record.record_ghost(34_000, vec![4, 20, 0]);
        record.record_ghost(33_000, vec![4, 19, 0]);
        record.record_ghost(35_000, vec![4, 21, 0]);

        let saved = serde_json::to_string(&record).unwrap();
        let mut restored: TrackRecord = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.best_ms, Some(31_000));
        assert_eq!(restored.best_medal, 3);
        assert_eq!(restored.best_sectors, [10_000, 11_000, 10_000]);
        assert_eq!(restored.pb_ghost, [4, 10, 0]);
        let ghost = restored.current_ghost().unwrap();
        assert_eq!(ghost.time_ms, 33_000);
        assert_eq!(ghost.inputs, [4, 19, 0]);

        restored.time_attack_ghost.as_mut().unwrap().physics_revision = 2;
        assert!(restored.current_ghost().is_none());
        restored.record_ghost(37_000, vec![4, 22, 0]);
        assert_eq!(restored.current_ghost().unwrap().time_ms, 37_000);
        save.records.insert(track.into(), restored);
        let session = RaceSession::new(&reg, &save, RaceMode::TimeAttack, track, None, None);
        assert_eq!(session.racers[session.ghost_racer_idx.unwrap()].name, "GHOST");
    }

    #[test]
    fn clunker_lifecycle_and_scrap_anti_deadlock() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        save.save_dir = std::env::temp_dir().join("citycart_test_econ");
        save.garage.retain(|k| k.vehicle_id == "ofo199");
        save.active_uid = save.garage[0].uid;
        let ofo_uid = save.active_uid;
        // Cannot scrap last vehicle
        assert_eq!(save.scrap_active(&reg), Err("last_vehicle_protected"));

        // Drift Lab never consumes mileage
        for _ in 0..20 {
            assert!(!save.record_race_mileage(RaceMode::DriftLab, false));
        }
        assert_eq!(save.active_kart().races_run, 0);
        assert!(!save.active_kart().clunker);

        // Upgrade Engine Lv1 -> Lv2 (350 coins)
        assert_eq!(save.upgrade_active(UpgradeSlot::Engine), Ok(2));
        assert_eq!(save.coins, 100);
        let peak_stats = save.active_kart().computed(reg.vehicle("ofo199"));

        // Run 11 official races: still 100% peak performance!
        for _ in 0..11 {
            assert!(!save.record_race_mileage(RaceMode::CheckpointRush, false));
        }
        assert!(!save.active_kart().clunker);
        assert!(save.active_kart().near_expiry());
        assert_eq!(save.active_kart().computed(reg.vehicle("ofo199")).speed, peak_stats.speed);

        // 12th official race triggers sudden Clunker breakdown (-20% speed)
        assert!(save.record_race_mileage(RaceMode::CheckpointRush, true));
        assert!(save.active_kart().clunker);
        let clunker_stats = save.active_kart().computed(reg.vehicle("ofo199"));
        assert!(clunker_stats.speed < peak_stats.speed);
        assert_eq!(save.upgrade_active(UpgradeSlot::Wheels), Err("clunker_cannot_upgrade"));

        // Earn coins, buy TOFU-86, then scrap the clunker OFO-199 cleanly!
        save.earn_coins(1500);
        let tofu_uid = save.buy_vehicle(reg.vehicle("tofu86")).unwrap();
        assert_eq!(save.garage.len(), 2);
        save.active_uid = ofo_uid; // switch back to clunker OFO-199
        let refunded = save.scrap_active(&reg).unwrap();
        assert!(refunded >= 400);
        assert_eq!(save.garage.len(), 1);
        assert_eq!(save.active_uid, tofu_uid);
        // Last car again protected
        assert_eq!(save.scrap_active(&reg), Err("last_vehicle_protected"));
    }
}
