//! 120 Hz deterministic PopKart arcade drift simulation, 8 drift/boost techniques,
//! RLE zero-drift Ghost replay, 3-personality AI, all 6 race modes (Drift Lab,
//! Time Attack, Checkpoint Rush, Knockout, City F1 GP w/ Q1 + Pit Stop + DRS,
//! World Tour Cup) and 11 License Exams across L3/L2/L1/PRO.

pub use crate::cups::TourState;
use crate::cups::{classify, CupClock, CupProgress};
use crate::economy::{
    ComputedStats, GhostSetup, KartInstance, LicenseTier, RaceMode, SaveData, SpeedClass, UpgradeLevels,
};
use crate::m3::{v3, wrap_angle, V3};
use crate::registry::{Registry, TrackDef, VehicleDef};
use crate::track::{PracticeArena, TrackGeom};
use std::collections::VecDeque;

pub const SIM_DT: f32 = 1.0 / 120.0;
const STREET_LAUNCH_WINDOW: f32 = 0.24;
const DRIFT_ENTRY_BUFFER: f32 = 0.12;
const DRIFT_CATCH_ANGLE: f32 = 0.115;
const CUT_DRIFT_WORK: f32 = 0.068;
const MINI_DRIFT_WORK: f32 = 0.046;
const DOUBLE_DRIFT_WORK: f32 = 0.145;
const MINI_TAP_BUFFER: f32 = 0.10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RaceInput {
    pub steer: i8, // -1 left, 0 straight, +1 right
    pub throttle: bool,
    pub brake: bool,
    pub drift: bool,
    pub nitro: bool,
    pub reset: bool,
    pub drs: bool,
}

impl RaceInput {
    pub fn pack(self) -> u8 {
        let s: u8 = match self.steer {
            x if x < 0 => 1,
            x if x > 0 => 2,
            _ => 0,
        };
        s | ((self.throttle as u8) << 2)
            | ((self.brake as u8) << 3)
            | ((self.drift as u8) << 4)
            | ((self.nitro as u8) << 5)
            | ((self.reset as u8) << 6)
            | ((self.drs as u8) << 7)
    }

    pub fn unpack(b: u8) -> Self {
        let steer = match b & 0b11 {
            1 => -1,
            2 => 1,
            _ => 0,
        };
        Self {
            steer,
            throttle: (b & (1 << 2)) != 0,
            brake: (b & (1 << 3)) != 0,
            drift: (b & (1 << 4)) != 0,
            nitro: (b & (1 << 5)) != 0,
            reset: (b & (1 << 6)) != 0,
            drs: (b & (1 << 7)) != 0,
        }
    }
}

/// RLE-compressed tick-exact ghost input recording (zero drift across 10,000+ ticks).
#[derive(Clone, Debug, Default)]
pub struct GhostTape {
    pub runs: Vec<(u8, u16)>,
}

impl GhostTape {
    pub fn push(&mut self, inp: RaceInput) {
        let b = inp.pack();
        if let Some((last_b, cnt)) = self.runs.last_mut() {
            if *last_b == b && *cnt < u16::MAX {
                *cnt += 1;
                return;
            }
        }
        self.runs.push((b, 1));
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.runs.len() * 3);
        for &(b, c) in &self.runs {
            out.push(b);
            out.push((c & 0xFF) as u8);
            out.push((c >> 8) as u8);
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut runs = Vec::with_capacity(bytes.len() / 3);
        for ch in bytes.chunks_exact(3) {
            let c = u16::from_le_bytes([ch[1], ch[2]]);
            if c > 0 {
                runs.push((ch[0], c));
            }
        }
        Self { runs }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GhostCursor {
    tape: GhostTape,
    run_idx: usize,
    rem: u16,
}

impl GhostCursor {
    pub fn new(tape: GhostTape) -> Self {
        let rem = tape.runs.first().map(|r| r.1).unwrap_or(0);
        Self { tape, run_idx: 0, rem }
    }

    pub fn next(&mut self) -> RaceInput {
        if self.run_idx >= self.tape.runs.len() {
            return RaceInput {
                throttle: true,
                ..Default::default()
            };
        }
        let b = self.tape.runs[self.run_idx].0;
        self.rem = self.rem.saturating_sub(1);
        if self.rem == 0 {
            self.run_idx += 1;
            if self.run_idx < self.tape.runs.len() {
                self.rem = self.tape.runs[self.run_idx].1;
            }
        }
        RaceInput::unpack(b)
    }

    pub fn is_empty(&self) -> bool {
        self.tape.runs.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Technique {
    LandingBoost,
    Drift,
    MiniBoost,
    DoubleBoost,
    CutDrift,
    DragDrift,
    WallSlide,
    Drafting,
    LaunchBoost,
    Nitro,
    Drs,
    PitComplete,
}

impl Technique {
    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Technique::LandingBoost, true) => "落地喷",
            (Technique::LandingBoost, false) => "LANDING BOOST",
            (Technique::Drift, true) => "漂移",
            (Technique::Drift, false) => "DRIFT",
            (Technique::MiniBoost, true) => "小喷",
            (Technique::MiniBoost, false) => "MINI BOOST!",
            (Technique::DoubleBoost, true) => "双喷",
            (Technique::DoubleBoost, false) => "DOUBLE BOOST!!",
            (Technique::CutDrift, true) => "断位漂移",
            (Technique::CutDrift, false) => "CUT DRIFT!",
            (Technique::DragDrift, true) => "拖漂",
            (Technique::DragDrift, false) => "DRAG DRIFT!",
            (Technique::WallSlide, true) => "贴墙漂",
            (Technique::WallSlide, false) => "WALL SLIDE",
            (Technique::Drafting, true) => "尾流加速",
            (Technique::Drafting, false) => "DRAFTING!",
            (Technique::LaunchBoost, true) => "起步喷射",
            (Technique::LaunchBoost, false) => "SUPER LAUNCH!",
            (Technique::Nitro, true) => "氮气推进",
            (Technique::Nitro, false) => "NITRO BOOST!",
            (Technique::Drs, true) => "DRS 开启!",
            (Technique::Drs, false) => "DRS OPEN!",
            (Technique::PitComplete, true) => "换胎完成",
            (Technique::PitComplete, false) => "PIT STOP DONE!",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiStyle {
    Player,
    Ghost,
    Aggressive,
    Smooth,
    Blocker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfxEvent {
    Land,
    Bell,
    Lift,
    CountdownBeep,
    CountdownGo,
    LaunchBoost,
    DriftBite,
    DriftCut,
    MiniBoost,
    DoubleBoost,
    NitroFire,
    PadBoost,
    CoinPickup,
    GatePass,
    KartContact,
    WallImpact,
    WallScrape,
    ClunkerCough,
    PitComplete,
    LapChime,
    FinalLap,
    FinishFanfare,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoostFxKind {
    Mini,
    Double,
    Launch,
    Pad,
    Nitro,
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub pos: V3,
    pub vel: V3,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub kind: ParticleKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    Spark,
    ContactSpark,
    ImpactFlash,
    DriftSmoke,
    ClunkerSmoke,
    NitroFlame,
    BoostFlash,
    CoinBurst,
}

pub mod flight;
#[cfg(test)]
mod routes;

#[derive(Clone, Debug)]
pub struct Racer {
    pub flight: flight::Flight,
    pub id: usize,
    pub name: String,
    pub vehicle_id: String,
    pub body_kit: usize,
    pub cosmetics: crate::economy::Cosmetics,
    pub paint_hex: String,
    pub flame_hex: String,
    pub style: AiStyle,
    pub stats: ComputedStats,
    pub vehicle_def: VehicleDef,
    pub upgrade_levels: [u8; 4], // engine, wheels, nitro, ecu
    pub clunker: bool,

    // Spatial kinematics
    pub pos: V3,
    pub vel: V3,
    pub heading: f32,    // travel direction yaw (radians)
    pub visual_yaw: f32, // heading + slip angle
    pub speed: f32,      // signed forward speed along heading
    pub wheel_spin: f32,
    pub pedal_phase: f32,
    pub steer_smooth: f32,
    pub steer_visual: f32,
    pub roll: f32,
    pub seg_hint: usize,
    pub s: f32,
    pub lateral: f32,
    pub prev_s: f32,
    pub lap: u32,
    pub total_progress: f32,
    pub finished: bool,
    pub finish_ms: u32,
    pub eliminated: bool,

    // PopKart drift & boost state machine
    pub drifting: bool,
    pub drift_dir: f32, // -1.0 left, +1.0 right
    pub drift_time: f32,
    drift_entry_buffer: f32,
    drift_hold_time: f32,
    drift_release_time: f32,
    drift_counter_time: f32,
    drift_work: f32,
    mini_tap_buffer: f32,
    pub slip_angle: f32,
    pub mini_window: f32,      // >0: pressing throttle triggers MiniBoost
    pub double_window: f32,    // >0: second tap triggers DoubleBoost
    pub mini_boost_t: f32,     // active mini/double boost remaining
    pub mini_boost_power: f32, // 0.18 mini, 0.23 double, 0.34 launch
    pub nitro_gauge: f32,      // 0.0..1.0 fills into bottle
    pub nitro_bottles: u8,     // 0..2
    pub nitro_active_t: f32,
    pub pad_boost_t: f32,
    pub draft_charge: f32,
    pub drafting: bool,
    pub wall_sliding: bool,
    pub prev_throttle: bool,
    pub prev_drift: bool,
    pub prev_nitro: bool,
    pub launch_checked: bool,
    pub launch_armed: bool,

    // Vehicle passives & F1 systems
    pub water_level: f32, // TOFU-86 water cup (0.0..1.0)
    pub tire_wear: f32,   // City F1 GP soft tire integrity (1.0..0.0)
    pub pit_stops_done: u32,
    pub pit_timer: f32, // >0 while stationary in pit box (2.5s)
    pub drs_available: bool,
    pub drs_active: bool,
    pub clunker_smoke_cd: f32,

    // Stats / Drill counters
    pub coins_collected: u32,
    pub mini_count: u32,
    pub double_count: u32,
    pub cut_count: u32,
    pub drag_count: u32,
    pub wall_slide_count: u32,
    pub last_tech: Option<(Technique, f32)>,
    pub tech_combo: u32,
}

impl Racer {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        id: usize,
        name: String,
        style: AiStyle,
        kart: &KartInstance,
        def: &VehicleDef,
        track: &TrackGeom,
        start_s: f32,
        start_lat: f32,
    ) -> Self {
        let (pos, heading, s0) = if let Some(arena) = track.arena {
            (arena.spawn(), 0.0, 0.0)
        } else {
            let seg = track.sample(start_s);
            (seg.pos + seg.right * start_lat, seg.fwd.x.atan2(seg.fwd.z), seg.s)
        };
        let behind_line = s0 > track.total_len * 0.5;
        let stats = kart.computed(def);
        Self {
            id,
            name,
            vehicle_id: def.id.clone(),
            body_kit: if style == AiStyle::Player {
                def.kit_index(&kart.body_kit)
            } else {
                0
            },
            cosmetics: if style == AiStyle::Player {
                kart.cosmetics
            } else {
                Default::default()
            },
            paint_hex: kart.paint.clone(),
            flame_hex: kart.flame.clone(),
            style,
            stats,
            vehicle_def: def.clone(),
            upgrade_levels: [
                kart.upgrades.engine,
                kart.upgrades.wheels,
                kart.upgrades.nitro,
                kart.upgrades.ecu,
            ],
            clunker: kart.clunker,
            pos,
            vel: V3::ZERO,
            heading,
            visual_yaw: heading,
            speed: 0.0,
            wheel_spin: 0.0,
            pedal_phase: 0.0,
            steer_smooth: 0.0,
            steer_visual: 0.0,
            roll: 0.0,
            flight: flight::Flight::default(),
            seg_hint: 0,
            s: s0,
            lateral: start_lat,
            prev_s: s0,
            // Behind the line: crossing it at the start begins lap 1.
            lap: if track.arena.is_some() || behind_line { 0 } else { 1 },
            total_progress: if behind_line { s0 - track.total_len } else { s0 },
            finished: false,
            finish_ms: 0,
            eliminated: false,
            drifting: false,
            drift_dir: 0.0,
            drift_time: 0.0,
            drift_entry_buffer: 0.0,
            drift_hold_time: 0.0,
            drift_release_time: 0.0,
            drift_counter_time: 0.0,
            drift_work: 0.0,
            mini_tap_buffer: 0.0,
            slip_angle: 0.0,
            mini_window: 0.0,
            double_window: 0.0,
            mini_boost_t: 0.0,
            mini_boost_power: 0.0,
            nitro_gauge: 0.0,
            nitro_bottles: u8::from(track.arena.is_some()),
            nitro_active_t: 0.0,
            pad_boost_t: 0.0,
            draft_charge: 0.0,
            drafting: false,
            wall_sliding: false,
            prev_throttle: false,
            prev_drift: false,
            prev_nitro: false,
            launch_checked: track.arena.is_some(),
            launch_armed: false,
            water_level: 1.0,
            tire_wear: 1.0,
            pit_stops_done: 0,
            pit_timer: 0.0,
            drs_available: false,
            drs_active: false,
            clunker_smoke_cd: 0.5,
            coins_collected: 0,
            mini_count: 0,
            double_count: 0,
            cut_count: 0,
            drag_count: 0,
            wall_slide_count: 0,
            last_tech: None,
            tech_combo: 0,
        }
    }

    /// Places the racer on starting-grid slot `slot` (0 = pole), behind the line.
    pub fn put_on_grid(&mut self, track: &TrackGeom, slot: usize) {
        let seg = track.sample(grid_s(track, slot));
        self.pos = seg.pos + seg.right * grid_lat(slot);
        self.heading = seg.fwd.x.atan2(seg.fwd.z);
        self.visual_yaw = self.heading;
        self.s = seg.s;
        self.prev_s = seg.s;
        self.lateral = grid_lat(slot);
        self.lap = 0;
        self.total_progress = seg.s - track.total_len;
        self.speed = 0.0;
    }

    pub fn kmh(&self, class: SpeedClass) -> f32 {
        (self.speed.abs() * class.kmh_scale()).min(360.0)
    }

    fn trigger_tech(&mut self, tech: Technique) {
        self.last_tech = Some((tech, 1.8));
        self.tech_combo = self.tech_combo.saturating_add(1);
    }

    fn drift_commitment(&self) -> f32 {
        (self.drift_hold_time / 0.32).clamp(0.0, 1.0)
    }

    fn drift_coast_time(&self) -> f32 {
        0.22 + 0.14 * self.drift_commitment()
    }

    fn update_drift(&mut self, input: RaceInput, class_top: f32) {
        let pressed = input.drift && !self.prev_drift;
        let steer = f32::from(input.steer);
        let boosted = self.nitro_active_t > 0.0;
        self.mini_tap_buffer = (self.mini_tap_buffer - SIM_DT).max(0.0);

        if !self.drifting {
            self.drift_entry_buffer = if pressed {
                DRIFT_ENTRY_BUFFER
            } else {
                (self.drift_entry_buffer - SIM_DT).max(0.0)
            };
            if self.drift_entry_buffer > 0.0 && steer.abs() > 0.5 && self.speed > 18.0 {
                self.drifting = true;
                self.drift_dir = steer.signum();
                self.drift_time = 0.0;
                self.drift_entry_buffer = 0.0;
                self.drift_hold_time = if input.drift { SIM_DT } else { 0.0 };
                self.drift_release_time = 0.0;
                self.drift_counter_time = 0.0;
                self.drift_work = 0.0;
                self.mini_tap_buffer = 0.0;
                if boosted {
                    self.drag_count += 1;
                    self.trigger_tech(Technique::DragDrift);
                } else {
                    self.trigger_tech(Technique::Drift);
                }
            }
            return;
        }

        if self.speed < 12.0 {
            self.drifting = false;
            self.mini_tap_buffer = 0.0;
            return;
        }

        self.drift_time += SIM_DT;
        let counter = steer * self.drift_dir < 0.0;
        if input.drift {
            self.drift_hold_time += SIM_DT;
        }
        self.drift_release_time = if input.drift { 0.0 } else { self.drift_release_time + SIM_DT };
        self.drift_counter_time = if counter { self.drift_counter_time + SIM_DT } else { 0.0 };
        // Angle integrated over the slide distinguishes a held arc from a
        // direction flick even when both spend similar time returning to grip.
        self.drift_work += (-self.slip_angle * self.drift_dir).max(0.0) * SIM_DT;
        if input.throttle && !self.prev_throttle && self.drift_work >= MINI_DRIFT_WORK
            && (counter || !input.drift)
        {
            self.mini_tap_buffer = MINI_TAP_BUFFER;
        }

        let angle = (self.slip_angle.abs() / 0.42).min(1.0);
        let charge = if boosted { 0.60 + 0.28 * angle } else { 0.26 + 0.22 * angle };
        self.add_nitro(charge * self.stats.charge_mult * (self.speed / class_top).clamp(0.3, 1.5) * SIM_DT);

        let aligned = self.slip_angle.abs() <= DRIFT_CATCH_ANGLE;
        let coasting_done = self.drift_release_time >= self.drift_coast_time();
        if pressed && counter && self.drift_work >= CUT_DRIFT_WORK && !aligned {
            self.drifting = false;
            self.add_nitro(0.14);
            self.mini_window = 0.42;
            self.double_window = 0.82;
            self.cut_count += 1;
            self.trigger_tech(Technique::CutDrift);
        } else if (aligned && (coasting_done || self.drift_counter_time >= 0.04))
            || self.drift_release_time >= self.drift_coast_time() + 0.14
        {
            self.drifting = false;
            if self.drift_work >= MINI_DRIFT_WORK {
                self.mini_window = 0.40;
                if self.drift_work >= DOUBLE_DRIFT_WORK {
                    self.double_window = 0.85;
                }
            } else {
                self.mini_tap_buffer = 0.0;
            }
        }
    }

    fn update_steering(&mut self, steer: f32) {
        // Use road speed so the same kart settles at the same pace in any class.
        let speed_mix = ((self.speed - 14.0) / 44.0).clamp(0.0, 1.0);
        let high_speed = speed_mix * speed_mix * (3.0 - 2.0 * speed_mix);
        let countersteer = self.drifting && steer * self.drift_dir < 0.0;
        let steer_rate = if steer == 0.0 {
            19.0
        } else if countersteer {
            16.0
        } else {
            18.0 - 7.0 * high_speed
        };
        self.steer_smooth += (steer - self.steer_smooth) * SIM_DT * steer_rate;
        let base_turn = 1.62 * self.vehicle_def.physics.drift_grip.clamp(0.75, 1.15);
        let rolling = (self.speed / 8.0).clamp(0.0, 1.0);
        let (yaw_rate, target_slip, catch_rate) = if self.drifting {
            let pressure = (self.steer_smooth * self.drift_dir).clamp(-1.0, 1.0);
            let release = (self.drift_release_time / self.drift_coast_time()).min(1.0).powi(2);
            let drag = if self.nitro_active_t > 0.0 { 0.86 } else { 1.0 };
            let drift_turn = base_turn * (1.08 - 0.21 * high_speed);
            let arc = if countersteer { 0.44 + 0.60 * pressure } else { 0.51 + 0.82 * pressure };
            let slip = if countersteer {
                0.09 * (1.0 + pressure)
            } else {
                (0.28 + 0.11 * self.drift_commitment() + 0.17 * pressure) * (1.0 - 0.84 * release)
            };
            (
                -self.drift_dir * drift_turn * arc * (1.0 - 0.66 * release) * drag,
                -self.drift_dir * slip,
                if countersteer { 17.0 } else { 10.5 },
            )
        } else {
            (-self.steer_smooth * base_turn * 0.94 * (1.16 - 0.40 * high_speed), 0.0, 15.0)
        };
        // Split the grip correction between the chassis and the path. The kart can
        // point into the bend before momentum follows, then track back under the chassis.
        let slip_change = (target_slip - self.slip_angle) * SIM_DT * catch_rate;
        self.heading = wrap_angle(self.heading + yaw_rate * rolling * SIM_DT - slip_change * 0.36);
        self.slip_angle += slip_change;
        self.visual_yaw = wrap_angle(self.heading + self.slip_angle);
        let wheel_angle = -self.steer_smooth * (0.49 - 0.16 * high_speed);
        self.steer_visual += (wheel_angle - self.steer_visual) * (SIM_DT * 16.0);
        // A bike banks into the turn, while a four-wheel body rolls out.
        // Use the path curvature so countersteering does not flip the rider.
        let target_roll = if self.vehicle_def.bicycle() {
            (-yaw_rate * self.speed * 0.016).atan().clamp(-0.57, 0.57)
        } else {
            -(self.steer_smooth * 0.07 - self.slip_angle * 0.16)
        };
        self.roll += (target_roll - self.roll) * (SIM_DT * 10.0);
    }

    fn reset_steering(&mut self, heading: f32) {
        self.heading = heading;
        self.visual_yaw = heading;
        self.drifting = false;
        self.drift_time = 0.0;
        self.drift_entry_buffer = 0.0;
        self.drift_hold_time = 0.0;
        self.drift_release_time = 0.0;
        self.drift_counter_time = 0.0;
        self.drift_work = 0.0;
        self.mini_tap_buffer = 0.0;
        self.slip_angle = 0.0;
        self.steer_smooth = 0.0;
        self.steer_visual = 0.0;
        self.roll = 0.0;
    }

    fn add_nitro(&mut self, amount: f32) {
        let bonus = if self.vehicle_def.passive == "tofu_water_cup" && self.water_level > 0.6 {
            1.18
        } else {
            1.0
        };
        self.nitro_gauge += amount * bonus;
        while self.nitro_gauge >= 1.0 {
            if self.nitro_bottles < 2 {
                self.nitro_bottles += 1;
                self.nitro_gauge -= 1.0;
            } else {
                self.nitro_gauge = 1.0;
                break;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct LicenseExamDef {
    pub id: &'static str,
    pub tier: LicenseTier,
    pub track_id: &'static str,
    pub mode: RaceMode,
    pub title: &'static str,
    pub title_zh: &'static str,
    pub goal: &'static str,
    pub goal_zh: &'static str,
    pub target_val: u32,
}

impl LicenseExamDef {
    // Retakes remain available, including on old saves with gaps in the exam list.
    pub fn locked_by(&self, held: LicenseTier) -> Option<LicenseTier> {
        self.tier.prerequisite().filter(|&required| held < required)
    }
}

pub const LICENSE_EXAMS: [LicenseExamDef; 11] = [
    LicenseExamDef {
        id: "l3_1",
        tier: LicenseTier::L3,
        track_id: "drift_lab",
        mode: RaceMode::DriftLab,
        title: "Drift & Mini-Boost x3",
        title_zh: "基础漂移与小喷 ×3",
        goal: "Execute 3 Mini-Boosts in Drift Lab",
        goal_zh: "在练习场完成 3 次漂移小喷",
        target_val: 3,
    },
    LicenseExamDef {
        id: "l3_2",
        tier: LicenseTier::L3,
        track_id: "drift_lab",
        mode: RaceMode::DriftLab,
        title: "Left and Right Drift",
        title_zh: "左右漂移",
        goal: "Hold a drift to each side in Drift Lab",
        goal_zh: "在练习场分别向左、向右保持侧滑",
        target_val: 2,
    },
    LicenseExamDef {
        id: "l3_3",
        tier: LicenseTier::L3,
        track_id: "shanghai_bund",
        mode: RaceMode::TimeAttack,
        title: "Bund Street Sprint",
        title_zh: "外滩街道冲刺",
        goal: "Finish 2 laps under 88.0s",
        goal_zh: "88 秒内跑完上海外滩 2 圈",
        target_val: 88_000,
    },
    LicenseExamDef {
        id: "l2_1",
        tier: LicenseTier::L2,
        track_id: "drift_lab",
        mode: RaceMode::DriftLab,
        title: "Double-Boost Master",
        title_zh: "双喷连击大师",
        goal: "Execute 2 Double-Boosts in Drift Lab",
        goal_zh: "在练习场完成 2 次双喷",
        target_val: 2,
    },
    LicenseExamDef {
        id: "l2_2",
        tier: LicenseTier::L2,
        track_id: "shanghai_bund",
        mode: RaceMode::CheckpointRush,
        title: "Bund Hot Gate x6",
        title_zh: "外滩卡点 6 门冲刺",
        goal: "Clear at least 6 Hot Gates",
        goal_zh: "卡点赛连续冲过至少 6 道检查门",
        target_val: 6,
    },
    LicenseExamDef {
        id: "l2_3",
        tier: LicenseTier::L2,
        track_id: "shanghai_bund",
        mode: RaceMode::Knockout,
        title: "Shanghai Knockout Win",
        title_zh: "上海末位淘汰夺冠",
        goal: "Finish 1st in Knockout Race",
        goal_zh: "在末位淘汰赛中获得第 1 名",
        target_val: 1,
    },
    LicenseExamDef {
        id: "l1_1",
        tier: LicenseTier::L1,
        track_id: "drift_lab",
        mode: RaceMode::DriftLab,
        title: "Cut & Drag Drift",
        title_zh: "断位与拖漂进阶",
        goal: "Execute 1 Cut-Drift and 1 Drag-Drift",
        goal_zh: "在练习场完成断位漂与拖漂各 1 次",
        target_val: 2,
    },
    LicenseExamDef {
        id: "l1_2",
        tier: LicenseTier::L1,
        track_id: "shanghai_bund",
        mode: RaceMode::TimeAttack,
        title: "Bund Silver Pace",
        title_zh: "外滩银牌圈速",
        goal: "Beat Silver time on Shanghai Bund",
        goal_zh: "在上海外滩计时赛达到银牌成绩",
        target_val: 80_000,
    },
    LicenseExamDef {
        id: "l1_3",
        tier: LicenseTier::L1,
        track_id: "monaco_gp",
        mode: RaceMode::CityF1GP,
        title: "Monaco F1 Podium",
        title_zh: "摩纳哥 F1 登台",
        goal: "Finish Top 2 in City F1 GP (w/ Pit Stop)",
        goal_zh: "完成进站换胎并在 F1 大奖赛夺得前 2 名",
        target_val: 2,
    },
    LicenseExamDef {
        id: "pro_1",
        tier: LicenseTier::Pro,
        track_id: "shanghai_bund",
        mode: RaceMode::TimeAttack,
        title: "Water Cup Discipline",
        title_zh: "秋名水杯不洒挑战",
        goal: "Finish Bund 2 laps with Water >= 65%",
        goal_zh: "水杯余量 ≥65% 跑完上海外滩 2 圈",
        target_val: 65,
    },
    LicenseExamDef {
        id: "pro_2",
        tier: LicenseTier::Pro,
        track_id: "shanghai_bund",
        mode: RaceMode::TimeAttack,
        title: "Bund Gold Legend",
        title_zh: "外滩金牌车神考",
        goal: "Beat Gold time on Shanghai Bund",
        goal_zh: "在上海外滩计时赛达成金牌纪录",
        target_val: 72_000,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F1Phase {
    None,
    Qualifying,
    GrandPrix,
}

#[derive(Clone, Debug)]
pub struct RaceOutcome {
    pub won: bool,
    pub place: usize,
    pub total_racers: usize,
    pub time_ms: u32,
    pub coins_earned: u32,
    pub medal: u8, // 0 none, 1 bronze, 2 silver, 3 gold
    pub gates_cleared: u32,
    pub rush_rank: &'static str,
    pub just_clunked: bool,
    pub exam_passed: Option<&'static str>,
    pub license_promoted: Option<(LicenseTier, u32)>,
    pub ofo_refund_unlocked: bool,
    pub new_pb: bool,
    pub tour_round_done: bool,
    pub tour_finished: bool,
    pub tour_points_table: Vec<(String, u32)>,
    pub cup_result: Option<CupProgress>,
    pub headline: String,
    pub headline_zh: String,
}

pub struct RaceSession {
    pub driver_index: usize,
    pub mode: RaceMode,
    pub track_def: TrackDef,
    pub track: TrackGeom,
    pub class: SpeedClass,
    pub total_laps: u32,
    pub racers: Vec<Racer>,
    pub coin_taken: Vec<bool>,
    pub particles: Vec<Particle>,
    pub sfx_queue: VecDeque<SfxEvent>,

    pub tick: u32,
    pub countdown_t: f32, // 3.0 -> 0.0 -> negative (running)
    pub last_beep_sec: i32,
    pub race_time_s: f32,
    pub rush_timer_s: f32,
    pub rush_gates: u32,
    pub next_gate_idx: usize,
    pub f1_phase: F1Phase,
    pub f1_grid_place: usize,
    pub exam_id: Option<&'static str>,
    pub tour: Option<TourState>,
    cup_clocks: [CupClock; 4],
    ghost_config: Option<(SpeedClass, bool)>,
    pub novice_assist: bool,

    pub recorder: GhostTape,
    pub ghost_cursor: Option<GhostCursor>,
    pub ghost_racer_idx: Option<usize>,
    pub banner: Option<(String, f32)>,
    /// Sector splits (TBD §03 Time Attack): the lap is cut into thirds.
    pub sector_idx: u8,
    pub sector_mark_s: f32,
    /// Best sector times from the save (0 = none yet), compared live.
    pub ref_sectors: [u32; 3],
    /// Best sector times driven this session, saved after Time Attack.
    pub best_sectors: [u32; 3],
    /// Last split: (sector 1..=3, time ms, delta vs. reference ms, seconds left on screen).
    pub split: Option<(u8, u32, Option<i32>, f32)>,
    pub outcome: Option<RaceOutcome>,
    pub applied_to_save: bool,
    pub cam_shake: f32,
    pub fov_kick: f32,
    pub boost_fx: Option<(BoostFxKind, f32)>,
    pub accel_fx: f32,
    pub motion_fx: bool,
    pub impact_side: f32,
    pub impact_fx_t: f32,
    contact_cooldown: f32,
    lap_started_s: Option<f32>,
    pub best_lap_ms: Option<u32>,
    pub practice_drift_sides: [bool; 2], // left, right
    /// Licence tier (0 Rookie … 4 PRO): how strong the rivals are.
    pub ai_tier: usize,
}

impl RaceSession {
    pub fn new(
        reg: &Registry,
        save: &SaveData,
        mode: RaceMode,
        track_id: &str,
        exam_id: Option<&'static str>,
        tour: Option<TourState>,
    ) -> Self {
        let track_id = match (&tour, mode) {
            (Some(t), RaceMode::Tournament) => &t.station().track,
            (None, RaceMode::Tournament) | (Some(_), _) => panic!("inconsistent cup request"),
            // Legacy Practice → Quick Race callers supplied the arena ID.
            (None, RaceMode::StreetRace) if track_id == "drift_lab" => "shanghai_bund",
            _ => track_id,
        };
        let requested = reg.track(track_id);
        assert_eq!(requested.is_lab, mode == RaceMode::DriftLab);
        let mirror = save.mirrored && save.mirror_unlocked && exam_id.is_none() && tour.is_none() && !requested.is_lab;
        let track_def = if mirror {
            requested.mirrored_copy()
        } else {
            requested.clone()
        };
        let record = save.records.get(&track_def.record_key());
        let ref_sectors = record.map_or([0; 3], |r| r.best_sectors);
        let kit = reg.kit(&track_def.kit);
        let track = TrackGeom::build(&track_def, kit);
        let class = save.license.speed_class();
        let ai_tier = save.license as usize;
        let kart = save.active_kart().clone();
        let vdef = reg.vehicle(&kart.vehicle_id).clone();

        let eff_mode = tour.as_ref().map_or(mode, |t| t.station().mode);
        let (f1_phase, total_laps) = match eff_mode {
            RaceMode::CityF1GP if tour.is_some() => (F1Phase::GrandPrix, track_def.f1_laps),
            RaceMode::CityF1GP => (F1Phase::Qualifying, 1),
            RaceMode::DriftLab => (F1Phase::None, 0),
            RaceMode::CheckpointRush => (F1Phase::None, 99),
            RaceMode::Knockout | RaceMode::StreetRace => (F1Phase::None, 3),
            RaceMode::TimeAttack => (
                F1Phase::None,
                if exam_id.is_some() { 2 } else { track_def.default_laps },
            ),
            RaceMode::Tournament => unreachable!("validated cup mode"),
        };

        let mut racers = Vec::new();
        let player_start_s = if f1_phase == F1Phase::Qualifying {
            (track.total_len - 55.0).max(0.0)
        } else if eff_mode == RaceMode::StreetRace {
            grid_s(&track, 3)
        } else {
            track.total_len - 12.0
        };
        let player_lat = match eff_mode {
            RaceMode::StreetRace => grid_lat(3),
            RaceMode::Knockout | RaceMode::CityF1GP if f1_phase != F1Phase::Qualifying => -2.6,
            _ => 0.0,
        };
        racers.push(Racer::spawn(
            0,
            "YOU".into(),
            AiStyle::Player,
            &kart,
            &vdef,
            &track,
            player_start_s,
            player_lat,
        ));

        let mut ghost_cursor = None;
        let mut ghost_racer_idx = None;
        let mut ghost_config = None;
        if eff_mode == RaceMode::TimeAttack {
            let replay = record
                .and_then(|r| r.current_ghost().map(|ghost| (r.best_ms, ghost)))
                .filter(|(_, g)| g.compatible(&track_def));
            if let Some((best_ms, ghost)) = replay {
                let mut old = kart.clone();
                if let Some(setup) = &ghost.setup {
                    old.vehicle_id.clone_from(&setup.vehicle_id);
                    old.upgrades = setup.upgrades.clone();
                    old.clunker = setup.clunker;
                    ghost_config = Some((setup.class, setup.assist));
                }
                let tape = GhostTape::from_bytes(&ghost.inputs);
                let def = reg.vehicles.iter().find(|v| v.id == old.vehicle_id);
                if let Some(def) = def.filter(|_| !tape.runs.is_empty()) {
                    let name = if best_ms == Some(ghost.time_ms) {
                        "PB GHOST"
                    } else {
                        "GHOST"
                    };
                    let mut racer = Racer::spawn(1, name.into(), AiStyle::Ghost, &old, def, &track, player_start_s, 0.);
                    racer.paint_hex = "#38BDF8".into();
                    ghost_racer_idx = Some(racers.len());
                    racers.push(racer);
                    ghost_cursor = Some(GhostCursor::new(tape));
                }
            }
        }

        let spawn_ai = tour.is_some()
            || matches!(eff_mode, RaceMode::Knockout | RaceMode::StreetRace)
            || (eff_mode == RaceMode::CityF1GP && f1_phase == F1Phase::GrandPrix);
        if spawn_ai {
            Self::push_ai_grid(reg, &track, &mut racers, 3, ai_tier);
            if eff_mode == RaceMode::StreetRace {
                // Rivals take the first three slots; the player starts last.
                for (slot, ai) in racers.iter_mut().skip(1).enumerate() {
                    ai.put_on_grid(&track, slot);
                }
            }
        }

        let coin_taken = vec![false; track.coins.len()];
        let initial_rush = track_def.initial_rush_s;
        Self {
            mode,
            track_def,
            track,
            class,
            total_laps,
            racers,
            driver_index: save.driver_index,
            coin_taken,
            particles: Vec::with_capacity(128),
            sfx_queue: VecDeque::new(),
            tick: 0,
            countdown_t: if eff_mode == RaceMode::DriftLab { 0.0 } else { 2.6 },
            last_beep_sec: 4,
            race_time_s: 0.0,
            rush_timer_s: initial_rush,
            rush_gates: 0,
            next_gate_idx: 0,
            f1_phase,
            f1_grid_place: 2,
            exam_id,
            tour,
            cup_clocks: Default::default(),
            ghost_config,
            novice_assist: save.novice_boost_assist,
            recorder: GhostTape::default(),
            ghost_cursor,
            ghost_racer_idx,
            banner: if f1_phase == F1Phase::Qualifying {
                Some(("Q1 QUALIFYING · 排位飞驰圈".into(), 2.8))
            } else {
                None
            },
            outcome: None,
            sector_idx: 0,
            sector_mark_s: 0.0,
            ref_sectors,
            best_sectors: [0; 3],
            split: None,
            applied_to_save: false,
            cam_shake: 0.0,
            fov_kick: 0.0,
            boost_fx: None,
            accel_fx: 0.0,
            motion_fx: save.motion_fx,
            impact_side: 0.0,
            impact_fx_t: 0.0,
            contact_cooldown: 0.0,
            lap_started_s: None,
            best_lap_ms: None,
            practice_drift_sides: [false; 2],
            ai_tier,
        }
    }

    fn push_ai_grid(reg: &Registry, track: &TrackGeom, racers: &mut Vec<Racer>, count: usize, tier: usize) {
        let ai_specs = [
            ("KAI · 拓海", AiStyle::Smooth, "tofu86", "#F8FAFC"),
            ("MAX · 狂飙", AiStyle::Aggressive, "ofo199", "#E53E29"),
            ("LEO · 锁位", AiStyle::Blocker, "tofu86", "#38BDF8"),
        ];
        for i in 0..count.min(ai_specs.len()) {
            let (name, style, vid, paint) = ai_specs[i];
            let vdef = reg.vehicle(vid);
            let mut k = KartInstance::new(100 + i as u32, vdef);
            k.paint = paint.into();
            let lv = rival_upgrade_level(tier);
            k.upgrades.engine = lv;
            k.upgrades.wheels = lv;
            k.upgrades.nitro = lv;
            k.upgrades.ecu = lv;
            let s = (track.total_len - 12.0 - (i as f32 + 1.0) * 4.5).rem_euclid(track.total_len);
            let lat = if i % 2 == 0 { 2.6 } else { -2.6 };
            let r = Racer::spawn(racers.len(), name.into(), style, &k, vdef, track, s, lat);
            racers.push(r);
        }
    }

    pub fn effective_mode(&self) -> RaceMode {
        self.tour.as_ref().map_or(self.mode, |t| t.station().mode)
    }

    pub fn player(&self) -> &Racer {
        &self.racers[0]
    }

    pub fn player_place(&self) -> usize {
        let p_prog = self.racers[0].total_progress;
        let mut place = 1usize;
        for r in self.racers.iter().skip(1) {
            if r.style == AiStyle::Ghost || r.eliminated {
                continue;
            }
            if r.total_progress > p_prog {
                place += 1;
            }
        }
        place
    }

    pub fn active_racer_count(&self) -> usize {
        self.racers
            .iter()
            .filter(|r| r.style != AiStyle::Ghost && !r.eliminated)
            .count()
    }

    /// Computes clean arcade steering & PopKart drift input for AI or Autopilot.
    pub fn autopilot_input(&self, idx: usize) -> RaceInput {
        let r = &self.racers[idx];
        if let Some(arena) = self.track.arena {
            let radius = arena.half_width.min(arena.half_length) * 0.58;
            let angle = r.pos.x.atan2(r.pos.z) + 0.40;
            let target = v3(angle.sin() * radius, 0.0, angle.cos() * radius) - r.pos;
            let error = wrap_angle(target.x.atan2(target.z) - r.heading);
            return RaceInput {
                steer: if error.abs() > 0.08 { -error.signum() as i8 } else { 0 },
                throttle: error.abs() < 0.9 || r.speed < 18.0,
                drift: error.abs() > 0.30 && r.speed > 24.0 && (!r.drifting || r.drift_time < 0.75),
                ..RaceInput::default()
            };
        }
        let look_ahead = match r.style {
            AiStyle::Aggressive => 17.0,
            AiStyle::Smooth => 21.0,
            AiStyle::Blocker => 18.5,
            _ => 19.0,
        };
        let target_seg = self.track.sample(r.s + look_ahead);
        let far_seg = self.track.sample(r.s + look_ahead + 22.0);
        let mut target_lat = 0.0f32;

        // City F1 GP AI/Autopilot: duck into pit lane on lap 2 if pit stop not done!
        if self.effective_mode() == RaceMode::CityF1GP
            && self.f1_phase == F1Phase::GrandPrix
            && r.pit_stops_done == 0
            && (r.lap >= 2 || r.tire_wear < 0.42)
        {
            let (ps0, ps1, plat) = self.track.pit_range;
            let dist_to_pit = (ps0 - r.s).rem_euclid(self.track.total_len);
            if r.s >= ps0 - 24.0 && r.s <= ps1 {
                target_lat = plat;
            } else if dist_to_pit < 75.0 {
                target_lat = plat.signum()*target_seg.half_width * 0.72;
            }
        } else if r.style == AiStyle::Blocker && idx > 0 {
            let p = &self.racers[0];
            if (p.s - r.s).abs() < 24.0 && p.total_progress < r.total_progress {
                target_lat = p.lateral.clamp(-4.5, 4.5);
            }
        } else {
            // Aim slightly toward upcoming apex
            let turn = target_seg.right.dot(far_seg.fwd);
            target_lat = (turn * 10.0).clamp(-target_seg.half_width * 0.45, target_seg.half_width * 0.45);
            if idx > 0 && self.effective_mode() == RaceMode::StreetRace {
                let lane = match r.style {
                    AiStyle::Smooth => -1.9,
                    AiStyle::Aggressive => 1.8,
                    _ => 0.7,
                };
                target_lat += lane * (1.0 - turn.abs() * 2.0).clamp(0.15, 1.0);
                let limit = target_seg.half_width - 2.0;
                let ahead = self.racers.iter().filter(|other| {
                    let gap = other.total_progress - r.total_progress;
                    !other.eliminated && !other.finished && other.style != AiStyle::Ghost
                        && (0.0..16.0).contains(&gap) && gap > 0.0
                        && (other.lateral - r.lateral).abs() < 3.4
                        && r.speed > other.speed + 0.8
                }).min_by(|a, b| a.total_progress.total_cmp(&b.total_progress));
                if let Some(other) = ahead {
                    let lane_delta = target_lat - other.lateral;
                    let side = if lane_delta.abs() > 0.35 { lane_delta.signum() } else { lane.signum() };
                    let pass_lane = other.lateral + side * 3.5;
                    let pass_lane = if pass_lane.abs() > limit { other.lateral - side * 3.5 } else { pass_lane };
                    let overlap = ((16.0 - (other.total_progress - r.total_progress)) / 10.0).min(1.0);
                    target_lat += (pass_lane - target_lat) * overlap * 0.82;
                }
                target_lat = target_lat.clamp(-limit, limit);
            }
        }

        let target_pos = target_seg.pos + target_seg.right * target_lat;
        let to_target = target_pos - r.pos;
        let desired_yaw = to_target.x.atan2(to_target.z);
        let err = wrap_angle(desired_yaw - r.heading);

        let steer = if err > 0.08 {
            -1
        } else if err < -0.08 {
            1
        } else {
            0
        };

        let sharp_turn = err.abs() > 0.34 && r.speed > 26.0;
        let drift = if r.drifting {
            f32::from(steer) * r.drift_dir >= 0.0 && err.abs() > 0.20 && r.drift_time < 0.75
        } else {
            sharp_turn && !r.prev_drift
        };
        // Tap throttle off for 1 tick when mini-window opens so autopilot chains real PopKart mini-boosts!
        let reaction_time = match (self.effective_mode(), r.style) {
            (RaceMode::StreetRace, AiStyle::Aggressive) => 0.08,
            (RaceMode::StreetRace, AiStyle::Blocker) => 0.18,
            (RaceMode::StreetRace, AiStyle::Smooth) => 0.27,
            _ => 0.0,
        };
        let throttle = self.race_time_s >= reaction_time && !(r.mini_window > 0.25 && r.prev_throttle);
        let nitro = r.nitro_bottles > 0 && r.nitro_active_t <= 0.0 && err.abs() < 0.22 && r.speed > 28.0;
        let drs = r.drs_available;
        RaceInput {
            steer,
            throttle,
            brake: false,
            drift,
            nitro,
            reset: false,
            drs,
        }
    }

    /// Advances simulation by exactly one deterministic 120 Hz step (`SIM_DT`).
    pub fn step(&mut self, player_input: RaceInput, reg: &Registry) {
        if self.outcome.is_some() {
            self.step_particles(SIM_DT);
            return;
        }
        self.tick = self.tick.wrapping_add(1);
        self.boost_fx = self.boost_fx.and_then(|(kind, elapsed)| {
            let elapsed = elapsed + SIM_DT;
            (elapsed < 0.78).then_some((kind, elapsed))
        });
        self.cam_shake = (self.cam_shake - SIM_DT * 2.8).max(0.0);
        self.impact_fx_t = (self.impact_fx_t - SIM_DT).max(0.0);
        self.contact_cooldown = (self.contact_cooldown - SIM_DT).max(0.0);
        if let Some((_, _, _, ref mut t)) = self.split {
            *t -= SIM_DT;
            if *t <= 0.0 {
                self.split = None;
            }
        }
        if let Some((_, ref mut t)) = self.banner {
            *t -= SIM_DT;
            if *t <= 0.0 {
                self.banner = None;
            }
        }

        // Countdown phase
        if self.countdown_t > 0.0 {
            self.countdown_t -= SIM_DT;
            let sec = self.countdown_t.ceil() as i32;
            if sec < self.last_beep_sec && sec >= 1 {
                self.last_beep_sec = sec;
                self.sfx_queue.push_back(SfxEvent::CountdownBeep);
            }
            let p = &mut self.racers[0];
            if self.mode == RaceMode::StreetRace {
                if !player_input.throttle {
                    p.launch_armed = false;
                } else if !p.prev_throttle && self.countdown_t < STREET_LAUNCH_WINDOW {
                    p.launch_armed = true;
                }
                p.prev_throttle = player_input.throttle;
            } else if player_input.throttle && self.countdown_t < 0.35 {
                p.launch_armed = true;
            }
            if self.countdown_t <= 0.0 {
                self.sfx_queue.push_back(SfxEvent::CountdownGo);
            }
            self.step_particles(SIM_DT);
            return;
        }

        self.race_time_s += SIM_DT;
        let eff_mode = self.effective_mode();
        if eff_mode == RaceMode::TimeAttack {
            self.recorder.push(player_input);
        }

        // Gather inputs for every racer
        let n_racers = self.racers.len();
        let mut inputs = vec![RaceInput::default(); n_racers];
        inputs[0] = player_input;
        for i in 1..n_racers {
            if self.racers[i].style == AiStyle::Ghost {
                if let Some(cur) = &mut self.ghost_cursor {
                    inputs[i] = cur.next();
                }
            } else if !self.racers[i].eliminated {
                inputs[i] = self.autopilot_input(i);
            }
        }

        let prior_speed = self.player().speed;
        // Precompute leader gaps for Drafting & DRS checks
        let snapshot: Vec<(V3, f32, f32, AiStyle, bool)> = self
            .racers
            .iter()
            .map(|r| (r.pos, r.total_progress, r.speed, r.style, r.eliminated))
            .collect();

        for i in 0..n_racers {
            if self.racers[i].eliminated {
                continue;
            }
            self.step_racer(i, inputs[i], &snapshot, eff_mode);
        }

        self.resolve_kart_contacts();

        // Coin collection (player only)
        let p_pos = self.racers[0].pos + V3::UP*self.racers[0].flight.height;
        for (ci, coin) in self.track.coins.iter().enumerate() {
            if !self.coin_taken[ci] && (p_pos.y-coin.pos.y).abs()<3.0 && p_pos.xz_dist_sq(coin.pos) < 3.6 * 3.6 {
                self.coin_taken[ci] = true;
                self.racers[0].coins_collected += coin.value;
                self.sfx_queue.push_back(SfxEvent::CoinPickup);
                for k in 0..6 {
                    let a = k as f32 * std::f32::consts::TAU / 6.0;
                    self.particles.push(Particle {
                        pos: coin.pos,
                        vel: v3(a.cos() * 4.5, 3.5, a.sin() * 4.5),
                        life: 0.45,
                        max_life: 0.45,
                        size: 0.25,
                        kind: ParticleKind::CoinBurst,
                    });
                }
            }
        }

        // Mode-specific rules & win/loss checks
        self.step_mode_rules(eff_mode, reg);
        self.step_particles(SIM_DT);

        // Sustained pull from wheel speed, plus a sharp lens impulse on ignition.
        let p = &self.racers[0];
        let drive = if player_input.throttle {
            ((p.speed - prior_speed) / (SIM_DT * 44.0)).clamp(0.0, 1.0)
                * ((p.speed - 9.0) / 23.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.accel_fx += (drive - self.accel_fx) * (SIM_DT * 10.0);
        let sustained = if p.nitro_active_t > 0.0 || p.drs_active {
            8.8
        } else if p.mini_boost_t > 0.0 || p.pad_boost_t > 0.0 {
            3.6
        } else {
            self.accel_fx * 2.0
        };
        let impulse = self.boost_fx.map_or(0.0, |(kind, elapsed)| {
            let (amplitude, settle) = match kind {
                BoostFxKind::Mini => (5.0, 0.29),
                BoostFxKind::Double => (9.2, 0.34),
                BoostFxKind::Launch => (7.8, 0.33),
                BoostFxKind::Pad => (7.3, 0.31),
                BoostFxKind::Nitro => (4.9, 0.36),
            };
            amplitude * (1.0 - elapsed / settle).max(0.0).powi(2)
        });
        let response = if sustained + impulse > self.fov_kick { 24.0 } else { 12.0 };
        self.fov_kick += (sustained + impulse - self.fov_kick) * (SIM_DT * response);
    }

    fn resolve_kart_contacts(&mut self) {
        let n_racers = self.racers.len();
        for i in 0..n_racers {
            if self.racers[i].style == AiStyle::Ghost || self.racers[i].eliminated || self.racers[i].finished {
                continue;
            }
            for j in (i + 1)..n_racers {
                if self.racers[j].style == AiStyle::Ghost || self.racers[j].eliminated || self.racers[j].finished {
                    continue;
                }
                let (left, right) = self.racers.split_at_mut(j);
                let a = &mut left[i];
                let b = &mut right[0];
                let delta = b.pos - a.pos;
                if (a.flight.height-b.flight.height).abs()>0.85 {continue;}
                let dist_sq = delta.x * delta.x + delta.z * delta.z;
                if dist_sq >= 1.65 * 1.65 || delta.y.abs() > 1.0 {
                    continue;
                }
                let dist = dist_sq.sqrt();
                let normal = if dist > 1e-3 { v3(delta.x / dist, 0.0, delta.z / dist) } else {
                    v3(a.heading.cos(), 0.0, -a.heading.sin())
                };
                // Give a bike a narrow side profile while retaining its
                // wheelbase in nose-to-tail contact.
                let radius = |r: &Racer| {
                    if r.vehicle_def.bicycle() {
                        let along = r.visual_yaw.sin() * normal.x + r.visual_yaw.cos() * normal.z;
                        0.35 + 0.475 * along.abs()
                    } else {
                        0.825
                    }
                };
                let reach = radius(a) + radius(b);
                if dist >= reach {
                    continue;
                }
                let push = normal * ((reach - dist) * 0.5);
                a.pos = a.pos - push;
                b.pos = b.pos + push;
                let closing = (a.vel - b.vel).dot(normal).max(0.0);
                let impulse = (closing * 0.16).min(4.5);
                let a_forward = v3(a.heading.sin(), 0.0, a.heading.cos());
                let b_forward = v3(b.heading.sin(), 0.0, b.heading.cos());
                a.speed -= impulse * a_forward.dot(normal);
                b.speed += impulse * b_forward.dot(normal);

                if i == 0 && self.contact_cooldown == 0.0 && (closing > 1.0 || a.speed > 18.0 && dist < 1.50) {
                    let point = (a.pos + b.pos) * 0.5;
                    self.contact_cooldown = 0.18;
                    self.cam_shake = self.cam_shake.max((0.10 + closing * 0.018).min(0.36));
                    self.sfx_queue.push_back(SfxEvent::KartContact);
                    self.spawn_contact_sparks(point, normal, (0.42 + closing * 0.035).min(0.78));
                }
            }
        }
    }

    fn spawn_contact_sparks(&mut self, point: V3, normal: V3, strength: f32) {
        let heading = self.player().heading;
        self.impact_side = normal.dot(v3(-heading.cos(), 0.0, heading.sin()));
        self.impact_fx_t = 0.11 + 0.12 * strength;
        let point = point + v3(0.0, 0.25, 0.0);
        if self.particles.len() < 110 {
            self.particles.push(Particle {
                pos: point,
                vel: V3::ZERO,
                life: 0.13,
                max_life: 0.13,
                size: 0.22 + 0.56 * strength,
                kind: ParticleKind::ImpactFlash,
            });
        }
        let tangent = normal.cross(V3::UP);
        let count = if self.player().upgrade_levels[1]>=3 && self.player().wall_sliding {8} else {5};
        for k in 0..count {
            if self.particles.len() >= 110 {
                break;
            }
            let f = k as f32;
            self.particles.push(Particle {
                pos: point,
                vel: (normal * (-3.0 - f) + tangent * (f - 2.0) * 4.0) * (0.75 + strength * 0.60)
                    + v3(0.0, 1.2 + 0.8 * f, 0.0),
                life: 0.24 + f * 0.008,
                max_life: 0.24 + f * 0.008,
                size: 0.22 + strength * 0.18,
                kind: ParticleKind::ContactSpark,
            });
        }
    }

    fn boost_feedback(&mut self, kind: BoostFxKind) {
        let (event, strength) = match kind {
            BoostFxKind::Mini => (SfxEvent::MiniBoost, 0.63),
            BoostFxKind::Double => (SfxEvent::DoubleBoost, 0.87),
            BoostFxKind::Launch => (SfxEvent::LaunchBoost, 0.90),
            BoostFxKind::Pad => (SfxEvent::PadBoost, 0.82),
            BoostFxKind::Nitro => (SfxEvent::NitroFire, 1.0),
        };
        self.sfx_queue.push_back(event);
        // A pad can be crossed during a throttle-tap boost. Keep the fresh pulse
        // readable while the pad still adds its normal speed and sound.
        if kind == BoostFxKind::Pad
            && self.boost_fx.is_some_and(|(active, age)| active != BoostFxKind::Pad && age < 0.22)
        {
            return;
        }
        self.boost_fx = Some((kind, 0.0));
        if self.particles.len() >= 110 {
            return;
        }
        let kart = self.player();
        let rear = v3(-kart.visual_yaw.sin(), 0.0, -kart.visual_yaw.cos());
        let life = 0.16 + 0.08 * strength;
        self.particles.push(Particle {
            pos: kart.pos + rear * 1.03 + v3(0.0, 0.34, 0.0),
            vel: kart.vel * 0.38 + rear * 4.2,
            life,
            max_life: life,
            size: 0.30 + 0.55 * strength,
            kind: ParticleKind::BoostFlash,
        });
    }

    fn step_racer(
        &mut self,
        idx: usize,
        inp: RaceInput,
        snapshot: &[(V3, f32, f32, AiStyle, bool)],
        eff_mode: RaceMode,
    ) {
        let is_player = idx == 0;
        let is_ghost = self.racers[idx].style == AiStyle::Ghost;
        let (class, assist) = if is_ghost {
            self.ghost_config.unwrap_or((self.class, self.novice_assist))
        } else {
            (self.class, self.novice_assist)
        };
        let class_top = class.cruise_mps();

        // 1. Check launch boost window right after GO!
        if !self.racers[idx].launch_checked {
            let launch_window = if eff_mode == RaceMode::StreetRace { STREET_LAUNCH_WINDOW } else { 0.35 };
            if self.race_time_s <= launch_window
                && (inp.throttle && (!self.racers[idx].prev_throttle || self.racers[idx].launch_armed))
            {
                self.racers[idx].launch_checked = true;
                let bonus = 0.28 + self.racers[idx].vehicle_def.physics.launch_bonus * 0.45;
                self.racers[idx].mini_boost_t = 0.85;
                self.racers[idx].mini_boost_power = bonus;
                self.racers[idx].trigger_tech(Technique::LaunchBoost);
                if is_player {
                    if self.racers[idx].vehicle_def.bicycle(){self.sfx_queue.push_back(SfxEvent::Bell);}
                    self.boost_feedback(BoostFxKind::Launch);
                    self.cam_shake = 0.35;
                }
            } else if self.race_time_s > launch_window {
                self.racers[idx].launch_checked = true;
            }
        }

        // 2. City F1 GP Pit Stop logic (2.5s box stop inside pit lane)
        if eff_mode == RaceMode::CityF1GP && self.f1_phase == F1Phase::GrandPrix {
            let in_pit = self.track.in_pit_lane(self.racers[idx].s, self.racers[idx].lateral);
            if self.racers[idx].pit_timer > 0.0 {
                self.racers[idx].pit_timer -= SIM_DT;
                self.racers[idx].speed *= 0.85;
                if self.racers[idx].pit_timer <= 0.0 {
                    self.racers[idx].pit_timer = 0.0;
                    self.racers[idx].tire_wear = 1.0;
                    self.racers[idx].pit_stops_done += 1;
                    self.racers[idx].add_nitro(1.0);
                    self.racers[idx].mini_boost_t = 0.7;
                    self.racers[idx].mini_boost_power = 0.22;
                    self.racers[idx].trigger_tech(Technique::PitComplete);
                    if is_player {
                        self.sfx_queue.push_back(SfxEvent::PitComplete);
                        self.banner = Some(("PIT STOP COMPLETE · 换胎完成!".into(), 2.0));
                    }
                }
                return;
            } else if in_pit
                && self.racers[idx].pit_stops_done == 0
                && self.racers[idx].tire_wear < 0.88
                && self.racers[idx].lap >= 1
            {
                self.racers[idx].pit_timer = 2.5;
                if is_player {
                    self.banner = Some(("BOX BOX! PIT STOP 2.5s · 进站换胎中...".into(), 2.5));
                }
                return;
            }
            // Gradual tire wear over 4-lap GP
            let wear_rate = if self.racers[idx].drifting { 0.011 } else { 0.0045 };
            self.racers[idx].tire_wear = (self.racers[idx].tire_wear - wear_rate * SIM_DT).max(0.15);
        }

        // 3. Drafting & DRS evaluation against other non-ghost racers
        let mut ahead_close = false;
        let mut within_1s = false;
        let my_prog = self.racers[idx].total_progress;
        let my_pos = self.racers[idx].pos;
        if !is_ghost {
            for (oi, &(opos, oprog, ospeed, ostyle, oelim)) in snapshot.iter().enumerate() {
                if oi == idx || ostyle == AiStyle::Ghost || oelim {
                    continue;
                }
                let gap = oprog - my_prog;
                if gap > 2.5 && gap < 18.0 && my_pos.xz_dist_sq(opos) < 20.0 * 20.0 {
                    ahead_close = true;
                }
                if gap > 1.0 && gap < ospeed.max(30.0) * 1.1 {
                    within_1s = true;
                }
            }
        }
        if ahead_close && self.racers[idx].speed > 24.0 {
            self.racers[idx].draft_charge = (self.racers[idx].draft_charge + SIM_DT).min(1.6);
            if self.racers[idx].draft_charge >= 1.2 {
                if !self.racers[idx].drafting {
                    self.racers[idx].trigger_tech(Technique::Drafting);
                }
                self.racers[idx].drafting = true;
                self.racers[idx].add_nitro(0.11 * SIM_DT);
            }
        } else {
            self.racers[idx].draft_charge = (self.racers[idx].draft_charge - SIM_DT * 2.0).max(0.0);
            self.racers[idx].drafting = false;
        }

        // DRS zone check
        let in_drs = eff_mode == RaceMode::CityF1GP && self.track.in_drs_zone(self.racers[idx].s);
        self.racers[idx].drs_available = in_drs && (self.f1_phase == F1Phase::Qualifying || within_1s);
        // TBD §01: DRS opens by itself in a DRS zone within 1.0 s of the car ahead.
        if self.racers[idx].drs_available {
            if !self.racers[idx].drs_active {
                self.racers[idx].trigger_tech(Technique::Drs);
            }
            self.racers[idx].drs_active = true;
        } else if !in_drs {
            self.racers[idx].drs_active = false;
        }

        // 4. Nitro activation
        let nitro_just_pressed = inp.nitro && !self.racers[idx].prev_nitro;
        if nitro_just_pressed && self.racers[idx].nitro_bottles > 0 && self.racers[idx].nitro_active_t <= 0.05 {
            self.racers[idx].nitro_bottles -= 1;
            self.racers[idx].nitro_active_t = self.racers[idx].stats.nitro_dur_s;
            if self.racers[idx].drifting {
                self.racers[idx].drag_count += 1;
                self.racers[idx].trigger_tech(Technique::DragDrift);
            } else {
                self.racers[idx].trigger_tech(Technique::Nitro);
            }
            if is_player {
                self.boost_feedback(BoostFxKind::Nitro);
                self.cam_shake = self.cam_shake.max(0.30);
            }
        }

        // 5. PopKart Drift, Cut-Drift, Drag-Drift, Mini-Boost & Double-Boost state machine
        let steer_f = inp.steer as f32;
        let throttle_edge = inp.throttle && !self.racers[idx].prev_throttle;

        // Tick boost timers
        self.racers[idx].mini_window = (self.racers[idx].mini_window - SIM_DT).max(0.0);
        self.racers[idx].double_window = (self.racers[idx].double_window - SIM_DT).max(0.0);
        self.racers[idx].mini_boost_t = (self.racers[idx].mini_boost_t - SIM_DT).max(0.0);
        self.racers[idx].nitro_active_t = (self.racers[idx].nitro_active_t - SIM_DT).max(0.0);
        self.racers[idx].pad_boost_t = (self.racers[idx].pad_boost_t - SIM_DT).max(0.0);
        if let Some((_, ref mut lt)) = self.racers[idx].last_tech {
            *lt -= SIM_DT;
            if *lt <= 0.0 {
                self.racers[idx].last_tech = None;
            }
        }

        let was_drifting = self.racers[idx].drifting;
        let cut_count = self.racers[idx].cut_count;
        if !self.racers[idx].flight.airborne {
            self.racers[idx].update_drift(inp, class_top);
        }
        if is_player {
            if self.racers[idx].cut_count > cut_count {
                self.sfx_queue.push_back(SfxEvent::DriftCut);
            } else if !was_drifting && self.racers[idx].drifting {
                self.sfx_queue.push_back(SfxEvent::DriftBite);
            }
        }

        // Fire Mini-Boost or Double-Boost on throttle tap (or auto-assist in Novice mode)
        let fire_tap = throttle_edge
            || self.racers[idx].mini_tap_buffer > 0.0
            || ((is_player || is_ghost)
                && assist
                && inp.throttle
                && self.racers[idx].mini_window > 0.0
                && self.racers[idx].mini_window < 0.34);
        if self.racers[idx].mini_window > 0.0 && fire_tap {
            let water_bonus =
                if self.racers[idx].vehicle_def.passive == "tofu_water_cup" && self.racers[idx].water_level > 0.6 {
                    0.04
                } else {
                    0.0
                };
            self.racers[idx].mini_window = 0.0;
            self.racers[idx].mini_tap_buffer = 0.0;
            self.racers[idx].mini_boost_t = 0.56;
            self.racers[idx].mini_boost_power = 0.18 + water_bonus;
            self.racers[idx].mini_count += 1;
            self.racers[idx].trigger_tech(Technique::MiniBoost);
            if is_player {
                self.boost_feedback(BoostFxKind::Mini);
            }
        } else if self.racers[idx].double_window > 0.0 && throttle_edge && self.racers[idx].mini_boost_t < 0.45 {
            self.racers[idx].double_window = 0.0;
            self.racers[idx].mini_boost_t = 0.68;
            self.racers[idx].mini_boost_power = 0.24;
            self.racers[idx].double_count += 1;
            self.racers[idx].trigger_tech(Technique::DoubleBoost);
            if is_player {
                self.boost_feedback(BoostFxKind::Double);
                self.cam_shake = self.cam_shake.max(0.22);
            }
        }

        let steering=if self.racers[idx].flight.airborne {steer_f*0.38}else{steer_f};
        self.racers[idx].update_steering(steering);

        // 7. Longitudinal acceleration & top speed envelope
        let tire_factor = if eff_mode == RaceMode::CityF1GP {
            0.84 + 0.16 * self.racers[idx].tire_wear
        } else {
            1.0
        };
        let ai_pace = match self.racers[idx].style {
            AiStyle::Player | AiStyle::Ghost => 1.0,
            style => rival_pace(style, self.ai_tier, snapshot[0].1 - self.racers[idx].total_progress),
        };
        let mut boost_mult = 1.0f32;
        if self.racers[idx].nitro_active_t > 0.0 {
            boost_mult += 0.28;
        }
        if self.racers[idx].mini_boost_t > 0.0 {
            boost_mult += self.racers[idx].mini_boost_power;
        }
        if self.racers[idx].pad_boost_t > 0.0 {
            boost_mult += 0.24;
        }
        if self.racers[idx].drafting {
            boost_mult += 0.10;
        }
        if self.racers[idx].drs_active {
            boost_mult += 0.14;
        }
        let slip = self.racers[idx].slip_angle.abs();
        let drift_drag = if self.racers[idx].nitro_active_t <= 0.0 {
            1.0 - 0.09 * (slip / 0.46).min(1.35)
        } else {
            1.0
        };

        let top_speed = class_top * self.racers[idx].stats.speed_mult * tire_factor * ai_pace * boost_mult * drift_drag;
        let accel = 32.0 * self.racers[idx].stats.speed_mult * if boost_mult > 1.05 { 1.65 } else { 1.0 };

        if self.racers[idx].flight.airborne {
            self.racers[idx].speed*=1.-0.025*SIM_DT;
        } else if inp.throttle || boost_mult > 1.15 {
            if self.racers[idx].speed < top_speed {
                self.racers[idx].speed = (self.racers[idx].speed + accel * SIM_DT).min(top_speed);
            } else {
                // Smooth over-speed decay
                self.racers[idx].speed += (top_speed - self.racers[idx].speed) * (SIM_DT * 2.5);
            }
        } else if inp.brake {
            self.racers[idx].speed = (self.racers[idx].speed - 44.0 * SIM_DT).max(-14.0);
        } else {
            self.racers[idx].speed *= 1.0 - 1.35 * SIM_DT;
        }

        // Integrate world position
        let fwd = v3(self.racers[idx].heading.sin(), 0.0, self.racers[idx].heading.cos());
        self.racers[idx].vel = fwd * self.racers[idx].speed;
        self.racers[idx].pos = self.racers[idx].pos + self.racers[idx].vel * SIM_DT;
        let rider = &mut self.racers[idx];
        let bicycle = rider.vehicle_def.bicycle();
        let radians_per_metre = if bicycle { 1.0 / 0.41 } else { 2.4 };
        rider.wheel_spin += rider.speed * SIM_DT * radians_per_metre;
        if bicycle && inp.throttle && rider.speed > 0.0 {
            // Freewheel off throttle. Gearing limits cadence at arcade speeds.
            let cadence = (rider.speed * 0.055).min(1.55) + if boost_mult > 1.05 { 0.58 } else { 0.0 };
            rider.pedal_phase =
                (rider.pedal_phase + cadence * std::f32::consts::TAU * SIM_DT).rem_euclid(std::f32::consts::TAU);
        }

        if let Some(arena) = self.track.arena {
            self.update_arena_surface(idx, inp, arena);
        } else {
            self.update_circuit_surface(idx, inp, eff_mode);
            if !self.track_def.jumps.is_empty(){
                let kart=&mut self.racers[idx];
                if self.track_def.id=="london_bridge"{
                    let axis=self.track_def.jumps[0][0]*self.track.total_len;
                    kart.flight.bridge(kart.s-axis,self.race_time_s);
                }
                let was_airborne=kart.flight.airborne;
                let event=if inp.reset{
                    kart.flight=flight::Flight::default();
                    flight::Event::None
                }else{
                    kart.flight.step(&self.track_def.jumps,self.track.total_len,kart.prev_s,kart.s,kart.speed,
                        throttle_edge,inp.throttle && (assist || (!is_player && !is_ghost)))
                };
                match event{
                    flight::Event::Takeoff=>{
                        kart.drifting=false;
                        kart.mini_window=0.;
                        kart.double_window=0.;
                        if is_player {self.sfx_queue.push_back(SfxEvent::Lift);}
                    }
                    flight::Event::Land if is_player =>self.sfx_queue.push_back(SfxEvent::Land),
                    flight::Event::Boost=>{
                        kart.mini_boost_t=kart.mini_boost_t.max(0.72);
                        kart.mini_boost_power=kart.mini_boost_power.max(0.33);
                        kart.trigger_tech(Technique::LandingBoost);
                        if is_player{
                            if was_airborne {self.sfx_queue.push_back(SfxEvent::Land);}
                            self.boost_feedback(BoostFxKind::Mini);
                        }
                    }
                    _=>{}
                }
            }
        }

        // Leave room for the short contact and boost bursts while trails are active.
        if !is_ghost && self.particles.len() < 96 {
            let kart = &self.racers[idx];
            let ppos = kart.pos+V3::UP*kart.flight.height;
            let back = v3(-kart.visual_yaw.sin(), 0.0, -kart.visual_yaw.cos());
            let right = back.cross(V3::UP);
            let slip = kart.slip_angle.abs();
            let interval = if is_player { 6 } else { 13 };
            if !kart.flight.airborne && !self.track.water_at(kart.s) && slip > 0.12 && kart.speed > 14.0 && (self.tick as usize + idx) % interval == 0 {
                let wheel_width = kart.vehicle_def.physics.track_width * 0.45;
                let rear_axle = kart.vehicle_def.physics.wheelbase * if bicycle { 0.5 } else { 0.46 };
                let wake = kart.vel * 0.19 + back * 2.4;
                let lateral = right * (kart.slip_angle * 4.8);
                let contacts: &[f32] = if bicycle { &[0.0] } else { &[-1.0, 1.0] };
                for &side in contacts {
                    self.particles.push(Particle {
                        pos: ppos + back * rear_axle + right * (side * wheel_width) + v3(0.0, 0.12, 0.0),
                        vel: wake + lateral + right * (side * 0.65) + v3(0.0, 0.55, 0.0),
                        life: 0.54,
                        max_life: 0.54,
                        size: 0.31 + 0.26 * slip,
                        kind: ParticleKind::DriftSmoke,
                    });
                }
                if is_player && kart.drifting && (0.33..=0.55).contains(&slip) && self.tick % 12 == 0 {
                    self.particles.push(Particle {
                        pos: ppos + back * rear_axle - right * (kart.slip_angle.signum() * wheel_width)
                            + v3(0.0, 0.10, 0.0),
                        vel: wake - lateral + back * 3.5 + v3(0.0, 0.65, 0.0),
                        life: 0.25,
                        max_life: 0.25,
                        size: 0.26,
                        kind: ParticleKind::Spark,
                    });
                }
            }
            if self.racers[idx].nitro_active_t > 0.0 && self.tick % 5 == 0 {
                self.particles.push(Particle {
                    pos: ppos + back * 1.25 + v3(0.0, 0.35, 0.0),
                    vel: back * 8.0 + v3(0.0, 0.5, 0.0),
                    life: 0.18,
                    max_life: 0.18,
                    size: 0.13,
                    kind: ParticleKind::NitroFlame,
                });
            }
            if self.racers[idx].clunker {
                self.racers[idx].clunker_smoke_cd -= SIM_DT;
                if self.racers[idx].clunker_smoke_cd <= 0.0 {
                    self.racers[idx].clunker_smoke_cd = 0.14;
                    self.particles.push(Particle {
                        pos: ppos + back * 0.4 + v3(0.0, 0.85, 0.0),
                        vel: v3(
                            ((self.tick % 7) as f32 - 3.0) * 0.3,
                            2.6,
                            ((self.tick % 5) as f32 - 2.0) * 0.3,
                        ),
                        life: 0.75,
                        max_life: 0.75,
                        size: 0.38,
                        kind: ParticleKind::ClunkerSmoke,
                    });
                    if is_player && self.tick % 240 == 0 {
                        self.sfx_queue.push_back(SfxEvent::ClunkerCough);
                    }
                }
            }
        }

        self.racers[idx].prev_throttle = inp.throttle;
        self.racers[idx].prev_drift = inp.drift;
        self.racers[idx].prev_nitro = inp.nitro;
    }

    fn update_circuit_surface(&mut self, idx: usize, inp: RaceInput, eff_mode: RaceMode) {
        let is_player = idx == 0;
        let track_len = self.track.total_len;
        let (new_hint, seg, lat) = self
            .track
            .project(self.racers[idx].pos, Some(self.racers[idx].seg_hint));
        self.racers[idx].seg_hint = new_hint;
        self.racers[idx].pos.y = seg.pos.y + lat * seg.bank_rad.sin() * 0.3;

        // Reflect the pit aperture with the road. A reset and an overtaking
        // kart must never project onto a lane on the other side of a bridge.
        let (ps0, ps1, pit) = self.track.pit_range;
        let apron = eff_mode == RaceMode::CityF1GP && seg.s >= ps0-28.0 && seg.s <= ps1+18.0;
        let wall = seg.half_width - 0.85;
        let extended = (pit.abs()+2.75).max(wall);
        let left_limit=if apron && pit<0.0 {extended} else {wall};
        let right_limit=if apron && pit>0.0 {extended} else {wall};

        let was_wall_sliding = std::mem::take(&mut self.racers[idx].wall_sliding);
        if lat < -left_limit || lat > right_limit {
            let clamped = lat.clamp(-left_limit, right_limit);
            let inward: f32 = if lat > right_limit { -0.08 } else { 0.08 };
            let final_lat = clamped + inward;
            self.racers[idx].pos = seg.pos + seg.right * final_lat + v3(0.0, final_lat * seg.bank_rad.sin() * 0.3, 0.0);
            self.handle_wall_contact(idx, was_wall_sliding, seg.fwd.x.atan2(seg.fwd.z), seg.right * -inward.signum());
        }

        // Manual Reset (R / Y) puts racer squarely back on center line
        if inp.reset {
            self.racers[idx].pos = seg.pos;
            self.racers[idx].reset_steering(seg.fwd.x.atan2(seg.fwd.z));
            self.racers[idx].speed = (self.racers[idx].speed * 0.5).max(16.0);
        }

        // Boost Pads check
        if self.racers[idx].pad_boost_t <= 0.1
            && self
                .track
                .boost_pads
                .iter()
                .any(|pad| (seg.s - pad.s).abs() < 4.5 && (lat - pad.lateral).abs() < 2.8)
        {
            self.racers[idx].pad_boost_t = 0.85;
            self.racers[idx].add_nitro(0.22);
            if is_player {
                self.boost_feedback(BoostFxKind::Pad);
            }
        }

        // Lap & progress tracking
        let prev_s = self.racers[idx].s;
        let cur_s = seg.s;
        self.racers[idx].prev_s = prev_s;
        self.racers[idx].s = cur_s;
        self.racers[idx].lateral = lat;

        // Detect forward finish-line crossing (s wraps from near total_len to near 0)
        let finished_lap = prev_s > track_len * 0.78 && cur_s < track_len * 0.22;
        let reversed_over_line = prev_s < track_len * 0.22 && cur_s > track_len * 0.78;
        if self.tour.is_some() && eff_mode != RaceMode::CheckpointRush {
            let clock = &mut self.cup_clocks[idx];
            clock.advance(prev_s / track_len, cur_s / track_len, self.race_time_s, inp.reset);
            if finished_lap && self.racers[idx].lap == self.total_laps {
                clock.finished_at.get_or_insert(self.tick);
            }
        }
        if is_player && eff_mode == RaceMode::StreetRace {
            if reversed_over_line || inp.reset {
                self.lap_started_s = None;
            } else if finished_lap {
                if let Some(started) = self.lap_started_s.replace(self.race_time_s) {
                    let elapsed = ((self.race_time_s - started) * 1000.0).round() as u32;
                    self.best_lap_ms = Some(self.best_lap_ms.map_or(elapsed, |best| best.min(elapsed)));
                }
            }
        }
        if is_player && !matches!(self.effective_mode(), RaceMode::DriftLab | RaceMode::CheckpointRush) {
            self.track_sectors(prev_s, cur_s, track_len, finished_lap);
        }
        if finished_lap {
            self.racers[idx].lap += 1;
            if is_player {
                // Respawn coins each lap
                self.coin_taken.fill(false);
                let lap = self.racers[idx].lap;
                if lap >= 2 && lap <= self.total_laps {
                    let cue = if lap == self.total_laps
                        && !matches!(eff_mode, RaceMode::CheckpointRush | RaceMode::DriftLab)
                    {
                        SfxEvent::FinalLap
                    } else {
                        SfxEvent::LapChime
                    };
                    self.sfx_queue.push_back(cue);
                }
            }
        } else if reversed_over_line {
            // Backing over the line takes the lap back.
            self.racers[idx].lap = self.racers[idx].lap.saturating_sub(1);
        }
        // Lap 0 (still behind the line) gives negative progress.
        self.racers[idx].total_progress = (self.racers[idx].lap as f32 - 1.0) * track_len + cur_s;

    }

    fn update_arena_surface(&mut self, idx: usize, inp: RaceInput, arena: PracticeArena) {
        let kart = &mut self.racers[idx];
        let was_wall_sliding = std::mem::take(&mut kart.wall_sliding);
        if inp.reset {
            kart.pos = arena.spawn();
            kart.vel = V3::ZERO;
            kart.speed = 0.0;
            kart.reset_steering(0.0);
            kart.nitro_bottles = kart.nitro_bottles.max(1);
            kart.nitro_active_t = 0.0;
            kart.mini_boost_t = 0.0;
            kart.mini_window = 0.0;
            kart.double_window = 0.0;
            self.boost_fx = None;
            return;
        }

        let width = arena.half_width - 0.85;
        let length = arena.half_length - 0.85;
        let x = kart.pos.x.clamp(-width, width);
        let z = kart.pos.z.clamp(-length, length);
        let overflow_x = kart.pos.x - x;
        let overflow_z = kart.pos.z - z;
        kart.pos = v3(x, 0.0, z);
        if overflow_x != 0.0 || overflow_z != 0.0 {
            // Resolve corners along the edge the kart pushed into most.
            let normal = if overflow_x.abs() > overflow_z.abs() {
                v3(overflow_x.signum(), 0.0, 0.0)
            } else {
                v3(0.0, 0.0, overflow_z.signum())
            };
            let tangent = normal.cross(V3::UP);
            let forward = v3(kart.heading.sin(), 0.0, kart.heading.cos());
            let direction = if forward.dot(tangent) < 0.0 { tangent * -1.0 } else { tangent };
            kart.pos = kart.pos - normal * 0.08;
            self.handle_wall_contact(idx, was_wall_sliding, direction.x.atan2(direction.z), normal);
        }
    }

    fn handle_wall_contact(&mut self, idx: usize, was_wall_sliding: bool, tangent_yaw: f32, normal: V3) {
        let kart = &mut self.racers[idx];
        let angle = wrap_angle(tangent_yaw - kart.heading);
        let sound = if angle.abs() < 0.85 {
            if was_wall_sliding {
                kart.speed *= 1.0 - (1.0 - kart.stats.wall_keep) * 1.8 * SIM_DT;
            } else {
                kart.speed *= kart.stats.wall_keep;
            }
            kart.heading = wrap_angle(kart.heading + angle * 0.42);
            kart.visual_yaw = wrap_angle(kart.heading + kart.slip_angle);
            kart.wall_sliding = true;
            kart.wall_slide_count += 1;
            if idx != 0 || (was_wall_sliding && self.tick % 24 != 0) {
                return;
            }
            kart.trigger_tech(Technique::WallSlide);
            SfxEvent::WallScrape
        } else {
            kart.speed = (kart.speed * 0.60).max(12.0);
            kart.reset_steering(tangent_yaw);
            kart.water_level = (kart.water_level - 0.16).max(0.0);
            if idx != 0 {
                return;
            }
            self.cam_shake = self.cam_shake.max(0.50);
            SfxEvent::WallImpact
        };
        if self.contact_cooldown == 0.0 {
            let contact = kart.pos + normal;
            let strength = if sound == SfxEvent::WallImpact { 1.0 } else { 0.36 };
            self.contact_cooldown = 0.18;
            self.sfx_queue.push_back(sound);
            self.spawn_contact_sparks(contact, normal, strength);
        }
    }

    fn step_mode_rules(&mut self, eff_mode: RaceMode, reg: &Registry) {
        let p_lap = self.racers[0].lap;
        let time_ms = (self.race_time_s * 1000.0).round() as u32;

        // Drift Lab License Exam instant completion checks
        if eff_mode == RaceMode::DriftLab {
            if let Some(eid) = self.exam_id {
                let kart = &self.racers[0];
                if eid == "l3_2" && kart.drifting && kart.drift_time >= 0.30
                    && kart.slip_angle.abs() >= 0.24 && !kart.wall_sliding
                {
                    self.practice_drift_sides[usize::from(kart.drift_dir > 0.0)] = true;
                }
                let passed = match eid {
                    "l3_1" => self.racers[0].mini_count >= 3,
                    "l3_2" => self.practice_drift_sides == [true, true],
                    "l2_1" => self.racers[0].double_count >= 2,
                    "l1_1" => self.racers[0].cut_count >= 1 && self.racers[0].drag_count >= 1,
                    _ => false,
                };
                if passed {
                    self.finish_race(true, 1, time_ms, Some(eid));
                }
            }
            return;
        }

        // Checkpoint Rush (Hot Gate) countdown timer & gate crossing
        if eff_mode == RaceMode::CheckpointRush {
            self.rush_timer_s -= SIM_DT;
            if !self.track.gates.is_empty() {
                let gate = &self.track.gates[self.next_gate_idx % self.track.gates.len()];
                let prev_s = self.racers[0].prev_s;
                let cur_s = self.racers[0].s;
                let crossed = (prev_s <= gate.s && cur_s >= gate.s)
                    || (prev_s > self.track.total_len * 0.8 && cur_s < self.track.total_len * 0.2 && gate.s < 20.0);
                if crossed {
                    self.rush_gates += 1;
                    self.next_gate_idx = (self.next_gate_idx + 1) % self.track.gates.len();
                    let bonus = (self.track_def.checkpoint_bonus_s - (self.rush_gates as f32 * 0.22)).max(4.5);
                    self.rush_timer_s = (self.rush_timer_s + bonus).min(45.0);
                    self.racers[0].coins_collected += 20;
                    self.sfx_queue.push_back(SfxEvent::GatePass);
                    self.banner = Some((format!("HOT GATE #{}  +{bonus:.1}s!", self.rush_gates), 1.4));
                }
            }
            if self.tour.is_some() {
                let goal = self.track.gates.last().expect("validated cup checkpoints").s;
                for (r, clock) in self.racers.iter().zip(&mut self.cup_clocks) {
                    if r.total_progress >= goal {
                        clock.finished_at.get_or_insert(self.tick);
                    }
                }
                if self.rush_gates as usize >= self.track.gates.len() || self.rush_timer_s <= 0. {
                    self.rush_timer_s = self.rush_timer_s.max(0.);
                    self.finish_race(false, self.player_place(), time_ms, None);
                }
                return;
            }
            if self.rush_timer_s <= 0.0 {
                self.rush_timer_s = 0.0;
                let won = self.rush_gates >= 4;
                let exam_ok = self.exam_id.filter(|&id| id == "l2_2" && self.rush_gates >= 6);
                self.finish_race(won || exam_ok.is_some(), if won { 1 } else { 3 }, time_ms, exam_ok);
            }
            return;
        }

        // Knockout: eliminate last-place racer at end of Lap 1 and Lap 2
        if eff_mode == RaceMode::Knockout {
            let max_lap = self
                .racers
                .iter()
                .filter(|r| !r.eliminated)
                .map(|r| r.lap)
                .max()
                .unwrap_or(1);
            let alive = self.active_racer_count();
            if (max_lap == 2 && alive > 3) || (max_lap == 3 && alive > 2) {
                if let Some((worst_i, _)) = self
                    .racers
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.style != AiStyle::Ghost && !r.eliminated)
                    .min_by(|a, b| {
                        a.1.total_progress
                            .partial_cmp(&b.1.total_progress)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                {
                    self.racers[worst_i].eliminated = true;
                    if self.tour.is_some() {
                        self.cup_clocks[worst_i].eliminated_at = Some(alive);
                    }
                    let nm = self.racers[worst_i].name.clone();
                    self.banner = Some((format!("KNOCKED OUT: {nm}! · 末位淘汰"), 2.2));
                    if worst_i == 0 {
                        let place = alive;
                        self.finish_race(false, place, time_ms, None);
                        return;
                    }
                }
            }
        }

        // City F1 GP: Transition from Q1 Qualifying -> 4-Lap Grand Prix Grid!
        if eff_mode == RaceMode::CityF1GP && self.f1_phase == F1Phase::Qualifying && p_lap > 1 {
            // Determine qualifying grid position from Q1 lap time
            let target_pole_ms = self.track_def.gold_ms / 2 + 2500;
            let grid_place = if time_ms <= target_pole_ms {
                1
            } else if time_ms <= target_pole_ms + 3500 {
                2
            } else if time_ms <= target_pole_ms + 7500 {
                3
            } else {
                4
            };
            self.start_f1_grand_prix(reg, grid_place);
            return;
        }

        // Standard Lap-Finish Check
        if p_lap > self.total_laps {
            let mut place = self.player_place();
            // F1 GP mandatory pit-stop penalty (+1 place if player skipped pit stop!)
            if eff_mode == RaceMode::CityF1GP
                && self.f1_phase == F1Phase::GrandPrix
                && self.racers[0].pit_stops_done == 0
            {
                place = (place + 1).min(self.active_racer_count());
                self.banner = Some(("NO PIT STOP PENALTY (+1 PLACE) · 未进站罚时!".into(), 3.0));
            }
            let won = match eff_mode {
                RaceMode::TimeAttack => time_ms <= self.track_def.bronze_ms,
                _ => place == 1,
            };
            let exam_ok = self.exam_id.filter(|&id| match id {
                "l3_3" => time_ms <= 88_000,
                "l2_3" => place == 1,
                "l1_2" => time_ms <= self.track_def.silver_ms,
                "l1_3" => place <= 2 && self.racers[0].pit_stops_done >= 1,
                "pro_1" => self.racers[0].water_level >= 0.65,
                "pro_2" => time_ms <= self.track_def.gold_ms,
                _ => false,
            });
            self.finish_race(won || exam_ok.is_some(), place, time_ms, exam_ok);
        }
    }

    fn start_f1_grand_prix(&mut self, reg: &Registry, grid_place: usize) {
        self.f1_phase = F1Phase::GrandPrix;
        self.f1_grid_place = grid_place;
        self.total_laps = self.track_def.f1_laps;
        self.race_time_s = 0.0;
        self.countdown_t = 2.6;
        self.last_beep_sec = 4;

        let player_base = self.racers[0].clone();
        self.racers.clear();
        let grid_s = |slot: usize| (self.track.total_len - 10.0 - slot as f32 * 5.0).rem_euclid(self.track.total_len);
        let grid_lat = |slot: usize| if slot % 2 == 0 { -2.6 } else { 2.6 };

        let p_slot = grid_place.saturating_sub(1);
        let seg = self.track.sample(grid_s(p_slot));
        let mut p = player_base;
        p.pos = seg.pos + seg.right * grid_lat(p_slot);
        p.seg_hint = (seg.s / self.track.seg_step) as usize;
        p.flight = flight::Flight::default();
        p.lateral=grid_lat(p_slot);
        p.reset_steering(seg.fwd.x.atan2(seg.fwd.z));
        p.speed = 0.0;
        p.lap = 0;
        p.s = seg.s;
        p.prev_s = seg.s;
        p.total_progress = seg.s - self.track.total_len;
        p.tire_wear = 1.0;
        p.pit_stops_done = 0;
        p.pit_timer = 0.0;
        p.nitro_bottles = 1;
        p.launch_checked = false;
        p.launch_armed = false;
        self.racers.push(p);

        Self::push_ai_grid(reg, &self.track, &mut self.racers, 3, self.ai_tier);
        // Re-slot AI onto remaining grid slots
        let mut ai_slots = [0usize, 1, 2, 3].into_iter().filter(|&s| s != p_slot);
        for ai in self.racers.iter_mut().skip(1) {
            if let Some(sl) = ai_slots.next() {
                let s = self.track.sample(grid_s(sl));
                ai.pos = s.pos + s.right * grid_lat(sl);
                ai.heading = s.fwd.x.atan2(s.fwd.z);
                ai.visual_yaw = ai.heading;
                ai.s = s.s;
                ai.prev_s = s.s;
            }
        }
        self.banner = Some((format!("F1 GP START · P{grid_place} 排位发车!"), 2.4));
    }

    fn finish_race(&mut self, won: bool, place: usize, time_ms: u32, exam_passed: Option<&'static str>) {
        self.sfx_queue.push_back(SfxEvent::FinishFanfare);
        let eff_mode = self.effective_mode();
        let cup_result = self.tour.as_ref().map(|tour| {
            let progress = std::array::from_fn(|i| self.racers[i].total_progress);
            let missed_pit = eff_mode == RaceMode::CityF1GP && self.player().pit_stops_done == 0;
            let ranks = classify(&self.cup_clocks, progress, missed_pit);
            let fastest = self
                .cup_clocks
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.best_ms.map(|ms| (i, ms)))
                .min_by_key(|&(i, ms)| (ms, ranks[i]));
            tour.classified(ranks, fastest)
        });
        let (place, won) = if let Some(result) = &cup_result {
            let place = result.results.last().unwrap().ranks[0] as usize;
            (place, place == 1)
        } else {
            (place, won)
        };
        let medal = if eff_mode == RaceMode::TimeAttack {
            if time_ms <= self.track_def.gold_ms {
                3
            } else if time_ms <= self.track_def.silver_ms {
                2
            } else if time_ms <= self.track_def.bronze_ms {
                1
            } else {
                0
            }
        } else if place == 1 {
            3
        } else if place == 2 {
            2
        } else {
            1
        };

        let rush_rank = match self.rush_gates {
            12.. => "SS",
            9..=11 => "S",
            7..=8 => "A",
            5..=6 => "B",
            3..=4 => "C",
            _ => "D",
        };

        let mode_prize = match eff_mode {
            RaceMode::DriftLab => 120,
            RaceMode::TimeAttack => match medal {
                3 => 360,
                2 => 260,
                1 => 180,
                _ => 110,
            },
            RaceMode::CheckpointRush => 90 + self.rush_gates * 45,
            RaceMode::StreetRace => match place {
                1 => 450,
                2 => 280,
                3 => 180,
                _ => 100,
            },
            RaceMode::Knockout => match place {
                1 => 420,
                2 => 260,
                _ => 140,
            },
            RaceMode::CityF1GP => match place {
                1 => 620,
                2 => 400,
                3 => 260,
                _ => 160,
            },
            RaceMode::Tournament => 300,
        };
        let style_bonus =
            (self.racers[0].mini_count * 10 + self.racers[0].double_count * 25 + self.racers[0].cut_count * 20)
                .min(180);
        let mut total_coins = mode_prize + self.racers[0].coins_collected + style_bonus;

        let tour_round_done = cup_result.is_some();
        let tour_finished = cup_result.as_ref().is_some_and(|r| r.settled);
        let mut tour_points_table = Vec::new();
        if let (Some(tour), Some(result)) = (&self.tour, &cup_result) {
            if TourState::won(result) {
                total_coins += tour.cup.champion_coins;
            }
            for i in result.standings() {
                tour_points_table.push((self.racers[i].name.clone(), result.scores[i]));
            }
        }

        let (headline, headline_zh) = if let Some(_) = exam_passed {
            ("LICENSE EXAM PASSED!".into(), "驾照考核通过!".into())
        } else if eff_mode == RaceMode::CheckpointRush {
            (
                format!("HOT GATE RANK {rush_rank}!"),
                format!("卡点赛评级 {rush_rank}!"),
            )
        } else if won {
            (
                format!("FINISH P{place} · VICTORY!"),
                format!("完赛 第{place}名 · 冠军!"),
            )
        } else {
            (format!("FINISHED P{place}"), format!("完赛 第{place}名"))
        };

        self.outcome = Some(RaceOutcome {
            won,
            place,
            total_racers: self.racers.iter().filter(|r| r.style != AiStyle::Ghost).count(),
            time_ms,
            coins_earned: total_coins,
            medal,
            gates_cleared: self.rush_gates,
            rush_rank,
            just_clunked: false,
            exam_passed,
            license_promoted: None,
            ofo_refund_unlocked: false,
            new_pb: false,
            cup_result,
            tour_round_done,
            tour_finished,
            tour_points_table,
            headline,
            headline_zh,
        });
    }

    /// Commits race coins, records, Ghost PB, License exams & sudden Clunker breakdown to `SaveData` once.
    pub fn apply_outcome_to_save(&mut self, save: &mut SaveData) {
        if self.applied_to_save {
            return;
        }
        let eff = self.effective_mode();
        let Some(out) = &mut self.outcome else { return };
        self.applied_to_save = true;

        if let (Some(tour), Some(result)) = (&self.tour, &out.cup_result) {
            if !tour.commit(result, save) {
                return;
            }
        }
        out.ofo_refund_unlocked = save.earn_coins(out.coins_earned);
        out.just_clunked = self.exam_id.is_none() && save.record_race_mileage(self.mode, out.won);

        // Save track records & PB Ghost
        let rec = save.records.entry(self.track_def.record_key()).or_default();
        if eff == RaceMode::TimeAttack {
            if rec.best_ms.is_none_or(|b| out.time_ms < b) {
                rec.best_ms = Some(out.time_ms);
                out.new_pb = true;
            }
            let kart = &self.racers[0];
            let [engine, wheels, nitro, ecu] = kart.upgrade_levels;
            let setup = GhostSetup {
                track_id: self.track_def.id.clone(),
                route_revision: self.track_def.route_revision,
                mirrored: self.track_def.mirrored,
                vehicle_id: kart.vehicle_id.clone(),
                upgrades: UpgradeLevels {
                    engine,
                    wheels,
                    nitro,
                    ecu,
                },
                clunker: kart.clunker,
                class: self.class,
                assist: self.novice_assist,
            };
            rec.record_run(out.time_ms, self.recorder.to_bytes(), Some(setup));
            rec.best_medal = rec.best_medal.max(out.medal);
            for (saved, now) in rec.best_sectors.iter_mut().zip(self.best_sectors) {
                if now > 0 && (*saved == 0 || now < *saved) {
                    *saved = now;
                }
            }
        } else if eff == RaceMode::CheckpointRush {
            if out.gates_cleared > rec.best_rush_gates {
                rec.best_rush_gates = out.gates_cleared;
                rec.best_rush_rank = out.rush_rank.into();
            }
        } else if eff == RaceMode::CityF1GP && out.place == 1 {
            rec.f1_wins += 1;
        }

        if let Some(eid) = out.exam_passed {
            save.passed_exams.insert(eid.to_string());
            out.license_promoted = save.check_license_promotion();
        }
        save.persist();
    }

    /// Records a split when the player crosses a third of the lap.
    fn track_sectors(&mut self, prev_s: f32, cur_s: f32, len: f32, finished_lap: bool) {
        let k = if finished_lap {
            if self.sector_idx != 2 {
                // A reset skipped a sector line: start the next lap clean.
                self.sector_idx = 0;
                self.sector_mark_s = self.race_time_s;
                return;
            }
            2
        } else if self.sector_idx < 2 {
            let bound = len * (self.sector_idx as f32 + 1.0) / 3.0;
            if !(prev_s < bound && cur_s >= bound && cur_s - prev_s < len * 0.2) {
                return;
            }
            self.sector_idx
        } else {
            return;
        };
        let ms = ((self.race_time_s - self.sector_mark_s) * 1000.0).round().max(0.0) as u32;
        self.sector_mark_s = self.race_time_s;
        let r = self.ref_sectors[k as usize];
        let delta = (r > 0).then(|| ms as i32 - r as i32);
        let best = &mut self.best_sectors[k as usize];
        if *best == 0 || ms < *best {
            *best = ms;
        }
        self.split = Some((k + 1, ms, delta, 3.0));
        self.sector_idx = (k + 1) % 3;
    }

    fn step_particles(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.pos = p.pos + p.vel * dt;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }
}

/// Track position of starting-grid slot `slot` (0 = pole), behind the line.
pub fn grid_s(track: &TrackGeom, slot: usize) -> f32 {
    (track.total_len - 10.0 - slot as f32 * 5.0).rem_euclid(track.total_len)
}

/// Lateral offset of grid slot `slot`: alternating left and right.
pub fn grid_lat(slot: usize) -> f32 {
    if slot % 2 == 0 {
        -2.6
    } else {
        2.6
    }
}

/// Rival karts' upgrade level for licence tier `tier` (0 Rookie … 4 PRO).
pub fn rival_upgrade_level(tier: usize) -> u8 {
    [1, 2, 2, 3, 4][tier.min(4)]
}

/// Rival top-speed factor from personality and licence tier, adjusted gently
/// (at most 5 %) only when more than 180 m from the player (TBD §03): rivals
/// far behind speed up a little, rivals far ahead ease off a little. Never a
/// teleport. `gap_m` is the player's progress minus the rival's.
pub fn rival_pace(style: AiStyle, tier: usize, gap_m: f32) -> f32 {
    let base = [0.95, 0.962, 0.974, 0.986, 0.996][tier.min(4)];
    let personality = match style {
        AiStyle::Aggressive => 0.012,
        AiStyle::Blocker => -0.01,
        _ => 0.0,
    };
    let reach = |d: f32| ((d - 180.0) / 180.0).clamp(0.0, 1.0) * 0.05;
    let adjust = if gap_m > 180.0 {
        reach(gap_m)
    } else if gap_m < -180.0 {
        -reach(-gap_m)
    } else {
        0.0
    };
    (base + personality) * (1.0 + adjust)
}

pub fn format_time_ms(ms: u32) -> String {
    let mins = ms / 60_000;
    let secs = (ms / 1000) % 60;
    let hun = (ms % 1000) / 10;
    format!("{mins:02}:{secs:02}.{hun:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eastern_champion_receives_the_coins_and_paint_exactly_once() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        save.save_dir = std::env::temp_dir().join(format!("citycart_prize_{}", std::process::id()));
        save.license = LicenseTier::L2;
        let east = reg.cups.iter().find(|cup| cup.id == "east").unwrap();
        for (round, reward) in [90, 420, 620 + 1200].into_iter().enumerate() {
            let request = east.resume(&reg, &save).unwrap();
            let id = request.station().track.clone();
            let mut race = RaceSession::new(&reg, &save, RaceMode::Tournament, &id, None, Some(request));
            race.racers[0].pit_stops_done = 1;
            race.racers[0].total_progress = 1200.;
            race.finish_race(true, 1, 25_000, None);
            let before = save.coins;
            race.apply_outcome_to_save(&mut save);
            assert_eq!(save.coins, before + reward);
            assert_eq!(save.tour_wins, u32::from(round == 2));
            let old_dir = save.save_dir.clone();
            save = serde_json::from_slice(&std::fs::read(old_dir.join("save.json")).unwrap()).unwrap();
            save.save_dir = old_dir;
            race.applied_to_save = false;
            race.apply_outcome_to_save(&mut save);
            assert_eq!(save.coins, before + reward);
        }
        assert_eq!(save.tour_wins, 1);
        assert_eq!(save.cup_paints.len(), 1);
        let balance = save.coins;
        save.set_paint(east.paint.as_deref().unwrap()).unwrap();
        assert_eq!(save.coins, balance);
        std::fs::remove_file(save.save_dir.join("save.json")).unwrap();
        std::fs::remove_dir(save.save_dir).unwrap();
    }

    #[test]
    fn body_kits_are_player_cosmetics_only() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        let base = reg.vehicle("kart_base");
        save.active_kart_mut().upgrades.engine = 4;
        let stats = save.active_kart().computed(base);
        for id in ["gale", "blaze"] {
            save.active_kart_mut().body_kit = id.into();
            let race = RaceSession::new(&reg, &save, RaceMode::StreetRace, "shanghai_bund", None, None);
            let player = race.player();
            assert_eq!(player.vehicle_id, "kart_base");
            assert_ne!(player.body_kit, 0);
            assert_eq!(base.body_kits[player.body_kit].id, id);
            assert_eq!(player.stats.speed_mult, stats.speed_mult);
            assert_eq!(player.upgrade_levels[0], 4);
            assert!(race.racers.iter().skip(1).all(|r| r.body_kit == 0));
        }
    }

    #[test]
    fn bike_pedals_on_power_and_banks_into_the_corner() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        save.active_uid = save.garage.iter().find(|k| k.vehicle_id == "ofo199").unwrap().uid;
        save.driver_index = 3;
        let mut sim = RaceSession::new(&reg, &save, RaceMode::DriftLab, "drift_lab", None, None);
        assert!(sim.player().vehicle_def.bicycle());
        assert_eq!(sim.driver_index, 3);
        let gas = RaceInput {
            throttle: true,
            ..RaceInput::default()
        };
        for _ in 0..100 {
            sim.step(gas, &reg);
        }
        for _ in 0..32 {
            sim.step(RaceInput { steer: 1, ..gas }, &reg);
        }
        assert!(sim.player().roll > 0.12);
        let phase = sim.player().pedal_phase;
        let wheel = sim.player().wheel_spin;
        assert!(phase > 0.0);
        for _ in 0..20 {
            sim.step(RaceInput::default(), &reg);
        }
        assert_eq!(sim.player().pedal_phase, phase);
        assert!(sim.player().wheel_spin > wheel);
    }

    #[test]
    fn lab_drives_across_the_field_and_resets_to_its_spawn() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut sim = RaceSession::new(&reg, &save, RaceMode::DriftLab, "drift_lab", None, None);
        let arena = sim.track.arena.unwrap();
        let gas = RaceInput { throttle: true, ..RaceInput::default() };
        sim.racers[0].reset_steering(std::f32::consts::FRAC_PI_2);
        for _ in 0..180 {
            sim.step(gas, &reg);
        }
        assert!(sim.player().pos.x > 30.0, "the kart can drive straight across the old road width");
        assert_eq!(sim.player().pos.y, 0.0);
        assert_eq!(sim.player().lap, 0);
        assert!(sim.outcome.is_none());
        assert!(!sim.sfx_queue.contains(&SfxEvent::LaunchBoost));

        sim.racers[0].pos.x = arena.half_width - 0.3;
        sim.racers[0].reset_steering(0.2);
        sim.step(gas, &reg);
        assert!(sim.player().pos.x < arena.half_width - 0.8);
        assert!(sim.player().wall_sliding);

        sim.racers[0].nitro_bottles = 0;
        sim.step(RaceInput { reset: true, ..RaceInput::default() }, &reg);
        assert_eq!(sim.player().pos, arena.spawn());
        assert_eq!(sim.player().speed, 0.0);
        assert_eq!(sim.player().nitro_bottles, 1);

        let race = RaceSession::new(&reg, &save, RaceMode::StreetRace, "drift_lab", None, None);
        assert!(race.track.arena.is_none(), "a stale track selection resolves to a race circuit");
    }

    #[test]
    fn retained_practice_exam_requires_a_drift_in_each_direction() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let exam = LICENSE_EXAMS.iter().find(|exam| exam.id == "l3_2").unwrap();
        let mut sim = RaceSession::new(&reg, &save, exam.mode, exam.track_id, Some(exam.id), None);
        let gas = RaceInput { throttle: true, ..RaceInput::default() };
        for steer in [-1, 1] {
            for _ in 0..145 {
                sim.step(gas, &reg);
            }
            for _ in 0..48 {
                sim.step(RaceInput { steer, drift: true, ..gas }, &reg);
            }
            if steer == -1 {
                assert_eq!(sim.practice_drift_sides, [true, false]);
                assert!(sim.outcome.is_none());
                sim.step(RaceInput { reset: true, ..RaceInput::default() }, &reg);
            }
        }
        assert_eq!(sim.practice_drift_sides, [true, true]);
        assert_eq!(sim.outcome.unwrap().exam_passed, Some("l3_2"));
    }

    #[test]
    fn street_launch_rewards_reacting_to_the_lights() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let gas = RaceInput { throttle: true, ..Default::default() };
        let run = |press_at: f32| {
            let mut race = RaceSession::new(&reg, &save, RaceMode::StreetRace, "shanghai_bund", None, None);
            while race.countdown_t > 0.0 {
                let input = if race.countdown_t <= press_at { gas } else { RaceInput::default() };
                race.step(input, &reg);
            }
            race.step(gas, &reg);
            (
                race.player().mini_boost_t,
                race.sfx_queue.contains(&SfxEvent::LaunchBoost),
                race.particles.iter().any(|p| p.kind == ParticleKind::BoostFlash),
            )
        };
        assert_eq!(run(3.0), (0.0, false, false), "holding gas skips the launch bonus and its cues");
        for press_at in [0.10, 0.0] {
            let (boost, sound, flash) = run(press_at);
            assert!(boost > 0.7 && sound && flash, "a timed launch drives gameplay, audio and FX together");
        }
    }

    #[test]
    fn a_kart_contact_trades_momentum_and_does_not_repeat_the_feedback() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut race = RaceSession::new(&reg, &save, RaceMode::StreetRace, "shanghai_bund", None, None);
        let p = race.racers[0].pos;
        race.racers[0].heading = 0.0;
        race.racers[0].speed = 32.0;
        race.racers[0].vel = v3(0.0, 0.0, 32.0);
        race.racers[1].heading = 0.0;
        race.racers[1].speed = 20.0;
        race.racers[1].vel = v3(0.0, 0.0, 20.0);
        race.racers[1].pos = p + v3(0.0, 0.0, 1.2);
        race.resolve_kart_contacts();
        assert!((27.5..32.0).contains(&race.racers[0].speed));
        assert!(race.racers[1].speed > 20.0);
        assert!(race.particles.iter().any(|p| p.kind == ParticleKind::ContactSpark));
        assert!(race.particles.iter().any(|p| p.kind == ParticleKind::ImpactFlash));
        race.racers[1].pos = race.racers[0].pos + v3(0.0, 0.0, 1.2);
        race.resolve_kart_contacts();
        let contacts = race.sfx_queue.iter().filter(|&&event| event == SfxEvent::KartContact).count();
        assert_eq!(contacts, 1);
    }

    #[test]
    fn popkart_drift_mini_double_cut_and_drag_states_work() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        save.novice_boost_assist = false; // test manual tap mini-boost & double-boost timing explicitly
        let mut sim = RaceSession::new(&reg, &save, RaceMode::DriftLab, "drift_lab", None, None);

        // Accelerate to drift speed
        let gas = RaceInput {
            throttle: true,
            ..Default::default()
        };
        for _ in 0..180 {
            sim.step(gas, &reg);
        }
        assert!(sim.player().speed > 28.0);

        // Drift right for 0.36s -> charges nitro & arms Cut-Drift (>= 0.28s) + double boost
        let drift_r = RaceInput {
            throttle: true,
            steer: 1,
            drift: true,
            ..Default::default()
        };
        for _ in 0..44 {
            sim.step(drift_r, &reg);
        }
        assert!(sim.player().drifting);
        assert!(sim.player().nitro_gauge > 0.08 || sim.player().nitro_bottles > 0);
        let entry_slip = sim.player().slip_angle.abs();

        // Holding drift and counter-steering starts to unwind the slide.
        let cut = RaceInput {
            throttle: true,
            steer: -1,
            drift: true,
            ..Default::default()
        };
        sim.step(cut, &reg);
        assert!(sim.player().drifting);
        assert_eq!(sim.player().cut_count, 0);

        // Release for two frames at 60 Hz, then tap again to cut.
        for _ in 0..4 {
            sim.step(RaceInput { drift: false, ..cut }, &reg);
        }
        assert!(sim.player().drifting);
        assert!(sim.player().slip_angle.abs() < entry_slip, "counter-steer should open the slide");
        sim.step(cut, &reg);
        assert!(!sim.player().drifting);
        assert_eq!(sim.player().cut_count, 1);
        assert!(sim.player().mini_window > 0.0);
        sim.step(cut, &reg);
        assert!(!sim.player().drifting, "a held cut must not start a second slide");

        // Release throttle 1 tick then tap -> Mini-Boost!
        sim.step(RaceInput::default(), &reg);
        sim.step(gas, &reg);
        assert_eq!(sim.player().mini_count, 1);
        assert!(sim.player().mini_boost_t > 0.4);
        assert_eq!(sim.boost_fx, Some((BoostFxKind::Mini, 0.0)));

        // Wait 0.15s, release throttle 1 tick, tap -> Double-Boost!
        for _ in 0..20 {
            sim.step(gas, &reg);
        }
        assert!(matches!(sim.boost_fx, Some((BoostFxKind::Mini, age)) if age > 0.15));
        sim.step(RaceInput::default(), &reg);
        sim.step(gas, &reg);
        assert_eq!(sim.player().double_count, 1);
        assert_eq!(sim.boost_fx, Some((BoostFxKind::Double, 0.0)));

        // Give a nitro bottle and activate during drift -> Drag-Drift!
        sim.racers[0].nitro_bottles = 1;
        for _ in 0..10 {
            sim.step(drift_r, &reg);
        }
        let drag = RaceInput {
            throttle: true,
            steer: 1,
            drift: true,
            nitro: true,
            ..Default::default()
        };
        sim.step(drag, &reg);
        assert_eq!(sim.player().drag_count, 1);
        assert!(sim.player().nitro_active_t > 1.0);
        assert_eq!(sim.boost_fx, Some((BoostFxKind::Nitro, 0.0)));
    }

    #[test]
    fn drift_turn_in_carries_momentum_and_countersteer_recovers() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let gas = RaceInput { throttle: true, ..Default::default() };

        for steer in [-1, 1] {
            let mut sim = RaceSession::new(&reg, &save, RaceMode::DriftLab, "drift_lab", None, None);
            sim.racers[0].speed = 32.0;
            let heading = sim.player().heading;
            sim.step(RaceInput { drift: true, ..gas }, &reg);
            for _ in 0..5 {
                sim.step(gas, &reg);
            }
            let turn = RaceInput { steer, ..gas };
            for _ in 0..8 {
                sim.step(turn, &reg);
            }
            let player = sim.player();
            assert!(player.drifting, "a tap just before steering should start a slide");
            assert!(player.slip_angle * f32::from(steer) < -0.15);
            let path_yaw = player.vel.x.atan2(player.vel.z);
            let body_turn = wrap_angle(player.visual_yaw - heading).abs();
            let travel_turn = wrap_angle(path_yaw - heading).abs();
            assert!(body_turn > travel_turn + 0.12, "the chassis should lead the travel path");

            let counter = RaceInput { steer: -steer, ..gas };
            for _ in 0..24 {
                sim.step(counter, &reg);
            }
            assert!(!sim.player().drifting);
            assert!(sim.player().slip_angle.abs() < 0.055);
            assert_eq!(sim.player().cut_count, 0);
            assert_eq!(sim.player().mini_window, 0.0, "a brief slide cannot earn a mini boost");
        }
    }

    #[test]
    fn a_tap_preserves_a_short_arc_and_countersteer_catches_a_held_slide() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut race = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        let mut tap = race.player().clone();
        tap.speed = 34.0;
        let mut held = tap.clone();
        let start_heading = tap.heading;
        let step = |kart: &mut Racer, drift, steer, throttle| {
            let input = RaceInput { drift, steer, throttle, ..Default::default() };
            kart.update_drift(input, race.class.cruise_mps());
            kart.update_steering(f32::from(steer));
            kart.prev_drift = drift;
            kart.prev_throttle = throttle;
        };

        for tick in 0..40 {
            step(&mut tap, tick == 0, 1, true);
            step(&mut held, true, 1, true);
            if tick == 12 {
                assert!(tap.drifting && tap.slip_angle.abs() > 0.20, "a tap should carry a real arc after release");
            }
        }
        let tap_turn = wrap_angle(tap.heading - start_heading).abs();
        let held_turn = wrap_angle(held.heading - start_heading).abs();
        assert!(held_turn > tap_turn * 1.25, "tap {tap_turn:.3}, hold {held_turn:.3}");

        // A held drift should keep sliding until the input actually unwinds
        // the chassis. Lifting and retapping the gas just before that point
        // leaves a valid input queued for the first aligned tick.
        for _ in 0..12 {
            step(&mut held, true, -1, true);
        }
        assert!(held.drifting && held.slip_angle.abs() > DRIFT_CATCH_ANGLE);
        step(&mut held, true, -1, false);
        step(&mut held, true, -1, true);
        for _ in 0..12 {
            if !held.drifting {
                break;
            }
            step(&mut held, true, -1, true);
        }
        assert!(!held.drifting);
        assert!(held.slip_angle.abs() <= DRIFT_CATCH_ANGLE);
        assert_eq!(held.cut_count, 0);
        assert!(held.mini_window > 0.0 && held.mini_tap_buffer > 0.0);

        race.novice_assist = false;
        race.countdown_t = 0.0;
        held.launch_checked = true;
        race.racers[0] = held;
        race.step(RaceInput { throttle: true, ..Default::default() }, &reg);
        assert_eq!(race.player().mini_count, 1);
        assert_eq!(race.player().mini_tap_buffer, 0.0);
    }

    #[test]
    fn steering_grows_calmer_with_speed() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let race = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        let steering = |speed, drifting| {
            let mut kart = race.player().clone();
            kart.speed = speed;
            kart.drifting = drifting;
            kart.drift_dir = 1.0;
            let heading = kart.heading;
            for _ in 0..36 {
                kart.update_steering(1.0);
            }
            (wrap_angle(kart.heading - heading).abs(), kart.steer_visual.abs())
        };

        let (stopped, _) = steering(0.0, false);
        let (slow, slow_wheels) = steering(12.0, false);
        let (cruise, _) = steering(44.0, false);
        let (fast, fast_wheels) = steering(62.0, false);
        assert!(stopped < 1e-4 && slow > 0.42, "stationary {stopped:.3}, slow {slow:.3}");
        assert!(slow > cruise && cruise > fast && fast > 0.22, "{slow:.3}, {cruise:.3}, {fast:.3}");
        assert!(fast < slow * 0.70 && fast_wheels < slow_wheels * 0.80);

        let (drift_slow, _) = steering(26.0, true);
        let (drift_fast, _) = steering(62.0, true);
        assert!(drift_fast > fast && drift_fast < drift_slow, "{drift_slow:.3}, {drift_fast:.3}");
    }

    #[test]
    fn ghost_replay_is_bit_exact_across_10000_ticks() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut s1 = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        s1.countdown_t = 0.0;
        for _ in 0..10_000 {
            let inp = s1.autopilot_input(0);
            s1.step(inp, &reg);
            if s1.outcome.is_some() {
                break;
            }
        }
        let bytes = s1.recorder.to_bytes();
        assert!(!bytes.is_empty());

        let mut s2 = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        s2.countdown_t = 0.0;
        let mut cur = GhostCursor::new(GhostTape::from_bytes(&bytes));
        for _ in 0..10_000 {
            let inp = cur.next();
            s2.step(inp, &reg);
            if s2.outcome.is_some() {
                break;
            }
        }
        let diff = (s1.player().pos - s2.player().pos).len();
        assert!(diff < 1e-4, "ghost diverged by {diff}");
    }

    #[test]
    fn autopilot_completes_f1_gp_with_pit_stop() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut sim = RaceSession::new(&reg, &save, RaceMode::CityF1GP, "shanghai_bund", None, None);
        // Fast-forward through Q1 + 4-lap GP
        for _ in 0..35_000 {
            let inp = sim.autopilot_input(0);
            sim.step(inp, &reg);
            if sim.outcome.is_some() {
                break;
            }
        }
        assert!(
            sim.outcome.is_some(),
            "autopilot should finish full City F1 GP (phase={:?} lap={}/{} s={:.1} speed={:.1} lat={:.1} pit={})",
            sim.f1_phase,
            sim.player().lap,
            sim.total_laps,
            sim.player().s,
            sim.player().speed,
            sim.player().lateral,
            sim.player().pit_stops_done
        );
        assert!(
            sim.player().pit_stops_done >= 1,
            "autopilot should execute mandatory pit stop"
        );
    }

    #[test]
    fn upgrades_make_a_measurable_difference() {
        use crate::economy::UpgradeSlot;
        let reg = Registry::load().unwrap();
        let stock = SaveData::fresh(&reg);
        let mut tuned = stock.clone();
        for slot in UpgradeSlot::ALL {
            tuned.active_kart_mut().upgrades.set(slot, 4);
        }
        let def = reg.vehicle(&stock.active_kart().vehicle_id).clone();
        let (a, b) = (stock.active_kart().computed(&def), tuned.active_kart().computed(&def));
        assert!(b.speed_mult > a.speed_mult, "engine raises top speed");
        assert!(b.charge_mult > a.charge_mult, "drift chip raises charge");
        assert!(b.nitro_dur_s > a.nitro_dur_s, "nitro tank lengthens N2O");
        assert!(b.wall_keep >= a.wall_keep, "tyres never lose wall-slide speed");

        let run = |save: &SaveData| {
            let mut sim = RaceSession::new(&reg, save, RaceMode::TimeAttack, "shanghai_bund", None, None);
            sim.countdown_t = 0.0;
            for _ in 0..1500 {
                let inp = sim.autopilot_input(0);
                sim.step(inp, &reg);
            }
            sim.player().total_progress
        };
        let (pa, pb) = (run(&stock), run(&tuned));
        assert!(
            pb > pa * 1.02,
            "tuned kart should cover more track ({pb:.1} vs {pa:.1})"
        );
    }

    #[test]
    fn wall_slide_keeps_speed_instead_of_stopping() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut sim = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        sim.countdown_t = 0.0;
        let seg = sim.track.segs[60];
        sim.racers[0].pos = seg.pos + seg.right * (seg.half_width + 0.4);
        sim.racers[0].heading = seg.fwd.x.atan2(seg.fwd.z) + 0.15;
        sim.racers[0].speed = 30.0;
        let gas = RaceInput {
            throttle: true,
            ..Default::default()
        };
        sim.step(gas, &reg);
        assert!(sim.player().wall_sliding, "a glancing hit should slide along the wall");
        assert!(
            sim.player().speed > 30.0 * 0.85,
            "slide kept {:.1} of 30",
            sim.player().speed
        );
    }

    #[test]
    fn drs_opens_by_itself_in_f1_qualifying() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut sim = RaceSession::new(&reg, &save, RaceMode::CityF1GP, "shanghai_bund", None, None);
        sim.countdown_t = 0.0;
        let mut opened = false;
        for _ in 0..8000 {
            let mut inp = sim.autopilot_input(0);
            inp.drs = false;
            inp.nitro = false;
            sim.step(inp, &reg);
            opened |= sim.player().drs_active;
            if opened || sim.f1_phase != F1Phase::Qualifying {
                break;
            }
        }
        assert!(opened, "DRS should open in the zone without any button");
    }

    #[test]
    fn time_attack_records_and_saves_three_sector_splits() {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        let mut sim = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        sim.countdown_t = 0.0;
        let mut seen = Vec::new();
        let mut last = None;
        for _ in 0..40_000 {
            let inp = sim.autopilot_input(0);
            sim.step(inp, &reg);
            if let Some((k, ms, _, _)) = sim.split {
                if last != Some((k, ms)) {
                    seen.push(k);
                    last = Some((k, ms));
                }
            }
            if sim.outcome.is_some() {
                break;
            }
        }
        assert!(sim.outcome.is_some(), "autopilot should finish");
        assert!(seen.len() >= 6 && seen[..3] == [1, 2, 3], "splits in order: {seen:?}");
        assert!(sim.best_sectors.iter().all(|&ms| ms > 1000), "{:?}", sim.best_sectors);
        let best = sim.best_sectors;
        sim.apply_outcome_to_save(&mut save);
        assert_eq!(save.records["shanghai_bund"].best_sectors, best);
        let next = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        assert_eq!(next.ref_sectors, best);
    }

    #[test]
    fn quick_race_puts_three_rivals_ahead_and_finishes() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut sim = RaceSession::new(&reg, &save, RaceMode::StreetRace, "shanghai_bund", None, None);
        assert_eq!(sim.active_racer_count(), 4);
        assert_eq!(sim.player_place(), 4, "the player starts at the back");
        assert!(
            sim.racers.iter().all(|r| r.lap == 0),
            "the whole grid is behind the line"
        );
        for _ in 0..40_000 {
            let inp = sim.autopilot_input(0);
            sim.step(inp, &reg);
            if sim.outcome.is_some() {
                break;
            }
        }
        let out = sim.outcome.as_ref().expect("the street race finishes");
        assert_eq!(out.total_racers, 4);
        assert!((1..=4).contains(&out.place));
        assert!(out.coins_earned >= 100);
        assert!(sim.best_lap_ms.is_some_and(|time| time > 1_000 && time < out.time_ms));
    }

    #[test]
    fn rival_catch_up_is_gentle_and_capped() {
        for style in [AiStyle::Aggressive, AiStyle::Smooth, AiStyle::Blocker] {
            for tier in 0..5 {
                let base = rival_pace(style, tier, 0.0);
                assert_eq!(rival_pace(style, tier, 170.0), base, "no help within 180 m");
                assert_eq!(rival_pace(style, tier, -170.0), base);
                let behind = rival_pace(style, tier, 2000.0);
                assert!(behind > base && behind <= base * 1.05 + 1e-6, "{behind} vs {base}");
                let ahead = rival_pace(style, tier, -2000.0);
                assert!(ahead < base && ahead >= base * 0.95 - 1e-6, "{ahead} vs {base}");
            }
        }
    }

    #[test]
    fn rivals_get_stronger_with_the_licence() {
        assert!(rival_upgrade_level(4) > rival_upgrade_level(0));
        for style in [AiStyle::Aggressive, AiStyle::Smooth, AiStyle::Blocker] {
            assert!(rival_pace(style, 4, 0.0) > rival_pace(style, 0, 0.0));
        }
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        let rookie = RaceSession::new(&reg, &save, RaceMode::StreetRace, "shanghai_bund", None, None);
        save.license = LicenseTier::Pro;
        let pro = RaceSession::new(&reg, &save, RaceMode::StreetRace, "shanghai_bund", None, None);
        assert_eq!(rookie.racers[1].upgrade_levels, [1; 4]);
        assert_eq!(pro.racers[1].upgrade_levels, [4; 4]);
    }

    #[test]
    fn the_start_line_does_not_count_as_a_lap() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let mut sim = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        sim.countdown_t = 0.0;
        assert_eq!(sim.player().lap, 0);
        assert!(sim.player().total_progress < 0.0);
        for _ in 0..600 {
            let inp = sim.autopilot_input(0);
            sim.step(inp, &reg);
        }
        assert_eq!(sim.player().lap, 1);
        let p = sim.player().total_progress;
        assert!(p > 0.0 && p < sim.track.total_len * 0.6, "progress {p}");
    }
}
