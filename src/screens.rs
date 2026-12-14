//! Application state machine and the 640×480 logical screens: Lobby (`Title`),
//! Modes, Garage, License Hall, Race HUD with pause, and Results.
//!
//! All text is rayui's (`ui::text*`). The game feel comes from the layout and
//! shapes around it: slanted plates with ink outlines and hard shadows, tile
//! grids, key caps, focus bounce, the checkered screen wipe and UI sounds.

use crate::audio::{AudioBank, EngineMix, Scene, Ui};
use crate::economy::{
    KartInstance, LicenseTier, RaceMode, SaveData, UpgradeSlot, DRIVER_COUNT, FLAME_COST, FLAME_PALETTE, PAINT_COST,
    paint_colors, UPGRADE_COSTS,
};
use crate::input::{Button, Controls};
use crate::m3::{parse_hex_color, rgb, rgba, V3};
use crate::registry::Registry;
use crate::render3d::{Renderer3D, ShowCam};
use crate::sim::{
    format_time_ms, AiStyle, BoostFxKind, F1Phase, RaceSession, SfxEvent, Technique, TourState, LICENSE_EXAMS, SIM_DT,
};
use crate::track::TrackGeom;
use crate::ui::{self, pal, Align, Icon, Plate};
use raylib_sys::{self as ffi, Color, Vector2};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    Modes,
    Garage,
    License,
    Race,
    Result,
}

impl Screen {
    pub fn js_name(self) -> &'static str {
        match self {
            Screen::Title => "Title",
            Screen::Modes => "Modes",
            Screen::Garage => "Garage",
            Screen::License => "License",
            Screen::Race => "Race",
            Screen::Result => "Result",
        }
    }
}

/// Where the screen wipe leads once it covers the screen.
#[derive(Clone)]
pub enum Pending {
    Screen(Screen),
    Race {
        mode: RaceMode,
        track: String,
        exam: Option<&'static str>,
        tour: Option<TourState>,
    },
}

/// One centre-screen race message; they are shown one at a time.
#[derive(Clone)]
pub struct HudMsg {
    pub text: String,
    pub color: Color,
    pub big: bool,
}

const WIPE_S: f32 = 0.56;
const STAMP_T: f32 = 0.95;
const LOBBY_TILES: usize = 5;
const PAUSE_ITEMS: usize = 8;
const PAUSE_MUSIC: usize = 3;
pub(crate) const DRIVER_TAB: usize = 3;
mod cosmetics;
pub(crate) const GEAR_TAB: usize = 4;
const TAB_ORDER: [usize; 5] = [0, 1, 2, GEAR_TAB, DRIVER_TAB];
pub(crate) const KIT_ROW: usize = 2;

// This order is shared by the saved selection and both sets of rider poses.
struct Driver {
    name: &'static str,
    name_zh: &'static str,
    accent: Color,
}

const DRIVERS: [Driver; DRIVER_COUNT] = [
    Driver {
        name: "Blaze",
        name_zh: "焰",
        accent: rgb(0xFFA645),
    },
    Driver {
        name: "Sprout",
        name_zh: "小芽",
        accent: rgb(0x54E6B4),
    },
    Driver {
        name: "Aya",
        name_zh: "绫",
        accent: rgb(0xFFA4C8),
    },
    Driver {
        name: "Rin",
        name_zh: "凛",
        accent: rgb(0x76CFFF),
    },
];

#[derive(Clone, Copy)]
struct RacePulse {
    color: Color,
    left: f32,
    duration: f32,
    strength: f32,
    contact: bool,
}

impl RacePulse {
    fn new(event: SfxEvent) -> Option<Self> {
        let (color, duration, strength, contact) = match event {
            SfxEvent::DriftCut => (rgb(0x9FE4FF), 0.20, 0.32, false),
            SfxEvent::KartContact => (rgb(0xFFA36F), 0.20, 0.48, true),
            SfxEvent::WallImpact => (rgb(0xFF744D), 0.28, 0.93, true),
            _ => return None,
        };
        Some(Self { color, left: duration, duration, strength, contact })
    }

    fn intensity(self) -> f32 {
        self.strength * (self.left / self.duration).clamp(0.0, 1.0).powi(2)
    }

    fn apply(current: &mut Option<Self>, event: SfxEvent) {
        if let Some(pulse) = Self::new(event) {
            if current.is_none_or(|old| pulse.strength >= old.intensity()) {
                *current = Some(pulse);
            }
        }
    }
}

fn boost_overlay(kind: BoostFxKind) -> (Color, f32, f32) {
    match kind {
        BoostFxKind::Mini => (rgb(0xFFE0A5), 0.30, 0.67),
        BoostFxKind::Double => (rgb(0xFFC04E), 0.38, 0.97),
        BoostFxKind::Launch => (rgb(0xFFCB67), 0.39, 0.90),
        BoostFxKind::Pad => (rgb(0xFF9E50), 0.34, 0.82),
        BoostFxKind::Nitro => (rgb(0x78EEFF), 0.44, 1.0),
    }
}

fn race_rumble(event: SfxEvent) -> Option<(f32, f32, u32)> {
    Some(match event {
        SfxEvent::Land => (0.37,0.28,65),
        SfxEvent::Lift => (0.04,0.15,38),
        SfxEvent::DriftBite => (0.03, 0.18, 38),
        SfxEvent::DriftCut => (0.10, 0.25, 38),
        SfxEvent::MiniBoost => (0.17, 0.26, 52),
        SfxEvent::LaunchBoost | SfxEvent::DoubleBoost => (0.31, 0.32, 68),
        SfxEvent::PadBoost => (0.24, 0.35, 64),
        SfxEvent::NitroFire => (0.40, 0.35, 100),
        SfxEvent::KartContact => (0.21, 0.34, 44),
        SfxEvent::WallImpact => (0.54, 0.40, 86),
        _ => return None,
    })
}

pub struct App {
    pub reg: Registry,
    pub save: SaveData,
    pub audio: AudioBank,
    pub r3d: Renderer3D,
    pub screen: Screen,
    pub time_s: f32,
    /// Seconds since the current screen appeared (drives entrance animations).
    pub screen_t: f32,
    /// Seconds since the focus last moved (drives the focus bounce).
    pub focus_t: f32,
    pub orbit_yaw: f32,
    pub sim_accum: f32,
    pub autopilot: bool,

    // Menu cursors
    pub title_sel: usize,
    pub mode_sel: usize,
    pub track_sel: usize,
    pub cup_sel: usize,
    pub garage_tab: usize, // 0=Upgrades, 1=Paint/Flame, 2=Dealer/Scrap, 3=Drivers
    pub garage_row: usize,
    pub gear_closeup: bool,
    pub garage_col: usize,
    pub driver_closeup: bool,
    pub license_sel: usize,
    pub pause_sel: Option<usize>,
    pub result_sel: usize,
    pub toast: Option<(String, f32)>,

    /// Wipe progress 0..1, or below 0 when no wipe runs.
    pub wipe_t: f32,
    pub pending: Option<Pending>,

    // Race message queue
    pub hud_queue: VecDeque<HudMsg>,
    pub hud_cur: Option<(HudMsg, f32)>,
    seen_tech: Option<(Technique, f32)>,
    seen_banner: String,
    race_pulse: Option<RacePulse>,
    /// Place shown in the HUD; it changes only after holding for 0.35 s.
    place_shown: usize,
    place_cand: usize,
    place_cand_t: f32,
    /// Seconds since the shown place changed (drives the pop).
    place_pop_t: f32,
    prev_lap: u32,

    /// Shared route silhouettes for the mode card and the live HUD.
    track_previews: Vec<Option<RouteMap>>,

    // Active race
    pub sim: Option<RaceSession>,
}

/// Shared CPU-rasterised route for the modes card and the in-race minimap.
/// One 192² RGBA texture per circuit, uploaded once, no intermediate FBO.
/// Players, ghosts and animated markers remain live on top of the map.
struct RouteMap {
    center: (f32, f32),
    half: f32,
    points: Vec<(f32, f32)>,
    texture: crate::glb::OwnedTexture,
}

impl RouteMap {
    const SIZE: usize = 192;
    const R: f32 = 86.;

    fn new(track: &TrackGeom) -> Option<Self> {
        if track.arena.is_some() || track.segs.is_empty() {
            return None;
        }
        let (mut lo_x, mut hi_x, mut lo_z, mut hi_z) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for seg in &track.segs {
            lo_x = lo_x.min(seg.pos.x);
            hi_x = hi_x.max(seg.pos.x);
            lo_z = lo_z.min(seg.pos.z);
            hi_z = hi_z.max(seg.pos.z);
        }
        let half = ((hi_x - lo_x).max(hi_z - lo_z) * 0.5).max(1.);
        let center = ((lo_x + hi_x) * 0.5, (lo_z + hi_z) * 0.5);
        let points: Vec<_> = track
            .segs
            .iter()
            .step_by(2)
            .map(|p| ((p.pos.x - center.0) / half, (p.pos.z - center.1) / half))
            .collect();
        let mut pixels = Self::raster(&points);
        let texture = unsafe {
            let image = ffi::Image {
                data: pixels.as_mut_ptr().cast(),
                width: Self::SIZE as i32,
                height: Self::SIZE as i32,
                format: ffi::PixelFormat::PIXELFORMAT_UNCOMPRESSED_R8G8B8A8 as i32,
                mipmaps: 1,
            };
            let tex = ffi::LoadTextureFromImage(image);
            if tex.id != 0 {
                ffi::SetTextureFilter(tex, ffi::TextureFilter::TEXTURE_FILTER_BILINEAR as i32);
            }
            crate::glb::OwnedTexture { tex }
        };
        Some(Self {
            center,
            half,
            points,
            texture,
        })
    }

    fn raster(points: &[(f32, f32)]) -> Vec<[u8; 4]> {
        // Rasterise only the bounding strips, keeping the nearest distance so
        // crossings and the final join do not darken twice.
        let mut depth = vec![f32::MAX; Self::SIZE * Self::SIZE];
        let mid = Self::SIZE as f32 * 0.5;
        let pos = |p: (f32, f32)| (mid + Self::R * p.0, mid + Self::R * p.1);
        for i in 0..points.len() {
            let (x, y) = pos(points[i]);
            let (x2, y2) = pos(points[(i + 1) % points.len()]);
            let (dx, dy) = (x2 - x, y2 - y);
            let inv = 1.0 / (dx * dx + dy * dy).max(1.0e-8);
            for py in (y.min(y2) - 10.) as usize..((y.max(y2) + 11.) as usize).min(Self::SIZE) {
                for px in (x.min(x2) - 10.) as usize..((x.max(x2) + 11.) as usize).min(Self::SIZE) {
                    let (a, b) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                    let t = ((a * dx + b * dy) * inv).clamp(0., 1.);
                    let (u, v) = (a - t * dx, b - t * dy);
                    let d = &mut depth[py * Self::SIZE + px];
                    *d = d.min(u * u + v * v);
                }
            }
        }
        depth
            .into_iter()
            .map(|d| {
                let distance = d.sqrt();
                let col = ui::mix(ui::INK, rgb(0xE5E7EB), (4.2 - distance).clamp(0., 1.));
                [col.r, col.g, col.b, (255. * (7.7 - distance).clamp(0., 1.)) as u8]
            })
            .collect()
    }

    fn draw(&self, cx: f32, cy: f32, rx: f32, ry: f32, mirror: bool) {
        let size = Self::SIZE as f32;
        let (w, h) = (rx * size / Self::R, ry * size / Self::R);
        if self.texture.tex.id == 0 {
            let pt = |(x, y)| Vector2 {
                x: cx + x * if mirror { -rx } else { rx },
                y: cy + y * ry,
            };
            for (k, c) in [(14.4, ui::INK), (7.4, rgb(0xE5E7EB))] {
                let step = self.points.len().div_ceil(64);
                for i in (0..self.points.len()).step_by(step) {
                    unsafe {
                        ffi::DrawLineEx(
                            pt(self.points[i]),
                            pt(self.points[if i + step < self.points.len() { i + step } else { 0 }]),
                            k * ry / Self::R,
                            c,
                        );
                    }
                }
            }
            return;
        }
        unsafe {
            ffi::DrawTexturePro(
                self.texture.tex,
                ffi::Rectangle {
                    x: 0.,
                    y: 0.,
                    width: if mirror { -size } else { size },
                    height: size,
                },
                ffi::Rectangle {
                    x: cx - w * 0.5,
                    y: cy - h * 0.5,
                    width: w,
                    height: h,
                },
                Vector2 { x: 0., y: 0. },
                0.,
                pal::WHITE,
            );
        }
    }
}

fn fmt_coins(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn mode_icon(m: RaceMode) -> Icon {
    match m {
        RaceMode::StreetRace => Icon::Flag,
        RaceMode::DriftLab => Icon::Cone,
        RaceMode::TimeAttack => Icon::Timer,
        RaceMode::CheckpointRush => Icon::Gate,
        RaceMode::Knockout => Icon::Knockout,
        RaceMode::CityF1GP => Icon::F1,
        RaceMode::Tournament => Icon::Globe,
    }
}

fn mode_color(m: RaceMode) -> Color {
    match m {
        RaceMode::StreetRace => rgb(0xDB2777),
        RaceMode::DriftLab => rgb(0x8B5CF6),
        RaceMode::TimeAttack => rgb(0x1E8FF0),
        RaceMode::CheckpointRush => rgb(0x16A866),
        RaceMode::Knockout => rgb(0xF0602B),
        RaceMode::CityF1GP => rgb(0xE8362D),
        RaceMode::Tournament => rgb(0xE0A100),
    }
}

fn slot_icon(s: UpgradeSlot) -> Icon {
    match s {
        UpgradeSlot::Engine => Icon::Engine,
        UpgradeSlot::Wheels => Icon::Wheel,
        UpgradeSlot::Nitro => Icon::Bottle,
        UpgradeSlot::Ecu => Icon::Chip,
    }
}

const MODE_DESC_ZH: [&str; 7] = [
    "4 车 3 圈，从最后一位发车追上去",
    "自由练漂移，实时遥测，不耗车辆寿命",
    "2 圈刷圈速，和自己的 PB 幽灵车同场",
    "倒计时冲过霓虹卡点门续命，冲 S 级",
    "4 车同场，每圈末位淘汰",
    "排位 + 4 圈正赛 + 进站换胎 + 双 DRS",
    "卡点 → 淘汰 → F1 三站积分夺杯",
];
const MODE_DESC_EN: [&str; 7] = [
    "4 karts, 3 laps: start last and chase them down",
    "Free practice with live telemetry, no mileage cost",
    "2-lap sprint against your own PB ghost",
    "Beat the clock through neon gates, chase S rank",
    "4 karts, last place out every lap",
    "Qualifying + 4-lap GP + pit stop + dual DRS",
    "Hot Gate → Knockout → F1 GP points cup",
];

impl App {
    pub fn new(reg: Registry, save: SaveData, mut audio: AudioBank, r3d: Renderer3D) -> Self {
        audio.set_music_on(save.music_on);
        audio.set_music_volume(if save.music_low { 0.43 } else { 1.0 });
        let track_previews = reg
            .tracks
            .iter()
            .map(|d| RouteMap::new(&TrackGeom::build(d, reg.kit(&d.kit))))
            .collect();
        let track_sel = reg.tracks.iter().position(|t| t.id == "shanghai_bund").unwrap_or(0);
        Self {
            reg,
            save,
            audio,
            r3d,
            screen: Screen::Title,
            time_s: 0.0,
            screen_t: 0.0,
            focus_t: 1.0,
            orbit_yaw: 0.55,
            sim_accum: 0.0,
            autopilot: false,
            title_sel: 0,
            mode_sel: 0,
            track_sel,
            cup_sel: 0,
            garage_tab: 0,
            garage_row: 0,
            gear_closeup: true,
            garage_col: 0,
            driver_closeup: true,
            license_sel: 0,
            pause_sel: None,
            result_sel: 0,
            toast: None,
            wipe_t: -1.0,
            pending: None,
            hud_queue: VecDeque::new(),
            hud_cur: None,
            seen_tech: None,
            seen_banner: String::new(),
            race_pulse: None,
            place_shown: 0,
            place_cand: 0,
            place_cand_t: 0.0,
            place_pop_t: 9.0,
            prev_lap: 0,
            track_previews,
            sim: None,
        }
    }

    pub fn zh(&self) -> bool {
        self.save.is_zh()
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), 2.4));
    }

    fn music_level(&self) -> i8 {
        if !self.save.music_on { 0 } else if self.save.music_low { 1 } else { 2 }
    }

    fn music_label(&self) -> &'static str {
        match (self.zh(), self.music_level()) {
            (true, 0) => "音乐 关",
            (true, 1) => "音乐 低",
            (true, _) => "音乐 标准",
            (false, 0) => "Music Off",
            (false, 1) => "Music Low",
            (false, _) => "Music Full",
        }
    }

    fn change_music_level(&mut self, direction: i8) {
        let level = (self.music_level() + direction).rem_euclid(3);
        self.save.music_on = level != 0;
        self.save.music_low = level == 1;
        self.save.persist();
        self.audio.set_music_on(self.save.music_on);
        self.audio.set_music_volume(if self.save.music_low { 0.43 } else { 1.0 });
    }

    pub fn set_screen(&mut self, s: Screen) {
        self.screen = s;
        self.screen_t = 0.0;
        self.focus_t = 1.0;
    }

    pub fn start_race(
        &mut self,
        mode: RaceMode,
        track_id: &str,
        exam_id: Option<&'static str>,
        tour: Option<TourState>,
    ) {
        if self.reg.find_track(track_id).is_none() {
            self.notify(format!(
                "{} · {track_id}",
                if self.zh() { "缺少赛道" } else { "Missing circuit" }
            ));
            return;
        }
        let mut sim = RaceSession::new(&self.reg, &self.save, mode, track_id, exam_id, tour);
        // A test drive can borrow a preview without writing it to the garage.
        if mode == RaceMode::DriftLab && self.previewing_kit() {
            sim.racers[0].body_kit = self.garage_col;
        }
        if mode == RaceMode::DriftLab && self.gear_active() {
            sim.racers[0].cosmetics = self.gear_preview();
        }
        self.r3d.cam_initialized = false;
        self.r3d.clear_skids();
        self.sim = Some(sim);
        self.sim_accum = 0.0;
        self.pause_sel = None;
        self.hud_queue.clear();
        self.hud_cur = None;
        self.seen_tech = None;
        self.seen_banner.clear();
        self.race_pulse = None;
        self.place_shown = 0;
        self.place_cand = 0;
        self.place_cand_t = 0.0;
        self.place_pop_t = 9.0;
        self.prev_lap = 0;
        self.set_screen(Screen::Race);
    }

    /// Starts the checkered wipe; `p` takes effect while the wipe covers the screen.
    fn go(&mut self, p: Pending) {
        if self.pending.is_some() {
            return;
        }
        self.audio.ui(Ui::Whoosh);
        self.pending = Some(p);
        self.wipe_t = 0.0;
    }

    fn go_screen(&mut self, s: Screen) {
        self.go(Pending::Screen(s));
    }

    fn go_race(&mut self, mode: RaceMode, track: &str, exam: Option<&'static str>, tour: Option<TourState>) {
        let Some(def) = self.reg.find_track(track) else {
            self.notify(format!(
                "{} · {track}",
                if self.zh() { "缺少赛道" } else { "Missing circuit" }
            ));
            return;
        };
        if self.save.license < def.required_license() && exam.is_none() {
            self.audio.ui(Ui::Back);
            self.notify(crate::cups::Block::License(def.required_license()).label(self.zh()));
            return;
        }
        self.go(Pending::Race {
            mode,
            track: track.to_string(),
            exam,
            tour,
        });
    }

    fn apply(&mut self, p: Pending) {
        match p {
            Pending::Screen(s) => {
                if !matches!(s, Screen::Race | Screen::Result) {
                    self.sim = None;
                    self.pause_sel = None;
                }
                self.set_screen(s);
            }
            Pending::Race {
                mode,
                track,
                exam,
                tour,
            } => self.start_race(mode, &track, exam, tour),
        }
    }

    fn moved(&mut self) {
        self.audio.ui(Ui::Move);
        self.focus_t = 0.0;
    }

    /// Focus amount 0..1 for an item: 1 while focused, rising after a move.
    fn focus(&self, on: bool) -> f32 {
        if on {
            ui::ease_out_cubic(self.focus_t / 0.16)
        } else {
            0.0
        }
    }

    fn cycle_kart(&mut self, dir: i32) {
        let n = self.save.garage.len();
        if n < 2 {
            return;
        }
        let cur = self
            .save
            .garage
            .iter()
            .position(|k| k.uid == self.save.active_uid)
            .unwrap_or(0);
        let next = (cur as i32 + dir).rem_euclid(n as i32) as usize;
        self.save.active_uid = self.save.garage[next].uid;
        self.save.persist();
        self.moved();
    }

    pub fn update(&mut self, dt: f32, c: &mut Controls) {
        self.time_s += dt;
        self.screen_t += dt;
        self.focus_t += dt;
        self.place_pop_t += dt;
        // Loops must be fed every frame, wipes included.
        self.update_audio(dt, c);
        if let Some((_, ref mut t)) = self.toast {
            *t -= dt;
            if *t <= 0.0 {
                self.toast = None;
            }
        }
        if matches!(
            self.screen,
            Screen::Title | Screen::Garage | Screen::Modes | Screen::License
        ) {
            self.orbit_yaw += dt * 0.42;
        }
        if self.wipe_t >= 0.0 {
            self.wipe_t += dt / WIPE_S;
            if self.wipe_t >= 0.5 {
                if let Some(p) = self.pending.take() {
                    self.apply(p);
                }
            }
            if self.wipe_t >= 1.0 {
                self.wipe_t = -1.0;
            }
        }
        if self.pending.is_some() {
            return;
        }

        match self.screen {
            Screen::Title => self.update_title(c),
            Screen::Modes => self.update_modes(c),
            Screen::Garage => self.update_garage(c),
            Screen::License => self.update_license(c),
            Screen::Race => self.update_race(dt, c),
            Screen::Result => self.update_result(dt, c),
        }
    }

    fn update_title(&mut self, c: &Controls) {
        let sel = self.title_sel;
        let mut ns = sel;
        // Tile grid: 0 big on top; 1 2 / 3 4 below.
        if c.nav(Button::Up) {
            ns = match sel {
                1 | 2 => 0,
                3 => 1,
                4 => 2,
                x => x,
            };
        }
        if c.nav(Button::Down) {
            ns = match sel {
                0 => 1,
                1 => 3,
                2 => 4,
                x => x,
            };
        }
        if c.nav(Button::Left) {
            ns = match sel {
                2 => 1,
                4 => 3,
                x => x,
            };
        }
        if c.nav(Button::Right) {
            ns = match sel {
                1 => 2,
                3 => 4,
                x => x,
            };
        }
        if ns != sel && ns < LOBBY_TILES {
            self.title_sel = ns;
            self.moved();
        }
        if c.pressed(Button::L1) {
            self.cycle_kart(-1);
        }
        if c.pressed(Button::R1) {
            self.cycle_kart(1);
        }
        if c.pressed(Button::Select) {
            self.save.toggle_lang();
            self.audio.ui(Ui::Ok);
            let msg = if self.zh() {
                "语言已切换为 简体中文"
            } else {
                "Language switched to English"
            };
            self.notify(msg);
        }
        if c.pressed(Button::X) {
            self.change_music_level(1);
            self.audio.ui(Ui::Move);
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            self.audio.ui(Ui::Ok);
            match self.title_sel {
                0 => {
                    let tid = self.reg.tracks[self.track_sel].id.clone();
                    self.go_race(RaceMode::StreetRace, &tid, None, None);
                }
                1 => self.go_screen(Screen::Modes),
                2 => {
                    self.garage_tab = 0;
                    self.garage_row = 0;
                    self.go_screen(Screen::Garage);
                }
                3 => self.go_screen(Screen::License),
                _ => self.go_race(RaceMode::DriftLab, "drift_lab", None, None),
            }
        }
    }

    fn start_cup(&mut self, index: usize) {
        match self.reg.cups[index].resume(&self.reg, &self.save) {
            Ok(tour) => {
                let track = tour.station().track.clone();
                self.go_race(RaceMode::Tournament, &track, None, Some(tour));
            }
            Err(reason) => {
                self.audio.ui(Ui::Back);
                self.notify(reason.label(self.zh()));
            }
        }
    }

    fn update_modes(&mut self, c: &Controls) {
        let n = RaceMode::ALL.len();
        if c.nav(Button::Up) {
            self.mode_sel = (self.mode_sel + n - 1) % n;
            self.moved();
        }
        if c.nav(Button::Down) {
            self.mode_sel = (self.mode_sel + 1) % n;
            self.moved();
        }
        let mode = RaceMode::ALL[self.mode_sel];
        let cup = mode == RaceMode::Tournament;
        if mode != RaceMode::DriftLab {
            let (selection, count) = if cup {
                (&mut self.cup_sel, self.reg.cups.len())
            } else {
                (
                    &mut self.track_sel,
                    self.reg.tracks.iter().take_while(|track| !track.is_lab).count(),
                )
            };
            if count > 1 {
                if c.nav(Button::Left) || c.pressed(Button::L1) {
                    *selection = (*selection + count - 1) % count;
                    self.moved();
                } else if c.nav(Button::Right) || c.pressed(Button::R1) {
                    *selection = (*selection + 1) % count;
                    self.moved();
                }
            }
            if !cup && self.save.mirror_unlocked && c.pressed(Button::X) {
                self.save.mirrored = !self.save.mirrored;
                self.save.persist();
                self.moved();
            }
        }
        if c.pressed(Button::B) {
            self.audio.ui(Ui::Back);
            self.go_screen(Screen::Title);
            return;
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            self.audio.ui(Ui::Ok);
            let tid = if mode == RaceMode::DriftLab {
                "drift_lab".to_string()
            } else {
                self.reg.tracks[self.track_sel].id.clone()
            };
            if cup {
                self.start_cup(self.cup_sel);
            } else {
                self.go_race(mode, &tid, None, None);
            }
        }
    }

    fn previewing_kit(&self) -> bool {
        self.screen == Screen::Garage && self.garage_tab == 1 && self.garage_row == KIT_ROW
    }

    fn garage_rows(&self) -> usize {
        match self.garage_tab {
            0 => 4,
            1 => {
                let vehicle = self.reg.vehicle(&self.save.active_kart().vehicle_id);
                2 + usize::from(!vehicle.body_kits.is_empty())
            }
            DRIVER_TAB => DRIVER_COUNT,
            _ => self.reg.vehicles.len() + 1,
        }
    }

    fn update_garage(&mut self, c: &Controls) {
        if c.pressed(Button::L1) || c.pressed(Button::R1) {
            let step = if c.pressed(Button::L1) { TAB_ORDER.len() - 1 } else { 1 };
            let at = TAB_ORDER.iter().position(|&id| id == self.garage_tab).unwrap_or(0);
            self.garage_tab = TAB_ORDER[(at + step) % TAB_ORDER.len()];
            self.garage_row = if self.garage_tab == DRIVER_TAB {
                self.save.driver_index
            } else {
                0
            };
            self.garage_col = 0;
            if self.garage_tab == GEAR_TAB {
                self.enter_gear();
            }
            self.moved();
        }
        if self.garage_tab == GEAR_TAB {
            self.update_gear(c);
            return;
        }
        let rows = self.garage_rows();
        if c.nav(Button::Up) {
            self.garage_row = (self.garage_row + rows - 1) % rows;
            self.focus_swatch();
            self.moved();
        }
        if c.nav(Button::Down) {
            self.garage_row = (self.garage_row + 1) % rows;
            self.focus_swatch();
            self.moved();
        }
        if self.garage_tab == 1 {
            let n = self.swatch_count();
            if c.nav(Button::Left) {
                self.garage_col = (self.garage_col + n - 1) % n;
                self.moved();
            }
            if c.nav(Button::Right) {
                self.garage_col = (self.garage_col + 1) % n;
                self.moved();
            }
        } else {
            if c.nav(Button::Left) {
                self.cycle_kart(-1);
            }
            if c.nav(Button::Right) {
                self.cycle_kart(1);
            }
        }
        if c.pressed(Button::B) {
            self.audio.ui(Ui::Back);
            self.go_screen(Screen::Title);
            return;
        }
        if self.garage_tab == DRIVER_TAB && c.pressed(Button::X) {
            self.driver_closeup = !self.driver_closeup;
            self.audio.ui(Ui::Move);
            return;
        }
        let test_drive = c.pressed(Button::Y) && self.garage_tab != 2;
        if self.garage_tab == DRIVER_TAB && (test_drive || c.pressed(Button::A)) {
            self.save.driver_index = self.garage_row;
            self.save.persist();
            if !test_drive {
                self.audio.ui(Ui::Ok);
                self.focus_t = 0.0;
                return;
            }
        }
        if test_drive {
            // Test drive the current kart in the Drift Lab.
            self.audio.ui(Ui::Ok);
            self.go_race(RaceMode::DriftLab, "drift_lab", None, None);
            return;
        }
        if !c.pressed(Button::A) {
            return;
        }
        let zh = self.zh();
        match self.garage_tab {
            0 => {
                let slot = UpgradeSlot::ALL[self.garage_row.min(3)];
                match self.save.upgrade_active(slot) {
                    Ok(lv) => {
                        self.audio.ui(Ui::Buy);
                        self.notify(if zh {
                            format!("{} 已升至 Lv.{lv}!", slot.label(true))
                        } else {
                            format!("{} upgraded to Lv.{lv}!", slot.label(false))
                        });
                    }
                    Err("clunker_cannot_upgrade") => {
                        self.audio.ui(Ui::Back);
                        self.notify(if zh {
                            "报废车不能再改装，可以收藏或拆解换币"
                        } else {
                            "Clunkers can't be upgraded: keep it or scrap it"
                        });
                    }
                    Err("max_level") => {
                        self.audio.ui(Ui::Back);
                        self.notify(if zh { "已经满级 Lv.4" } else { "Already max Lv.4" });
                    }
                    Err(_) => {
                        self.audio.ui(Ui::Back);
                        self.notify(if zh { "金币不足！" } else { "Not enough coins!" });
                    }
                }
            }
            1 if self.garage_row == KIT_ROW => {
                self.save.equip_body_kit(&self.reg, self.garage_col);
                self.audio.ui(Ui::Ok);
                self.notify(if zh {
                    "已换上车身套件！"
                } else {
                    "Body kit equipped!"
                });
            }
            1 => {
                let (res, ok_msg, need) = if self.garage_row == 0 {
                    let def = self.reg.vehicle(&self.save.active_kart().vehicle_id);
                    let hex = paint_colors(&def.default_paint)
                        .chain(self.save.cup_paints.iter().map(String::as_str))
                        .nth(self.garage_col)
                        .unwrap_or(&def.default_paint)
                        .to_owned();
                    (
                        self.save.set_paint(&hex),
                        if zh { "涂装已换上！" } else { "Paint applied!" },
                        PAINT_COST,
                    )
                } else {
                    let hex = FLAME_PALETTE[self.garage_col.min(FLAME_PALETTE.len() - 1)];
                    (
                        self.save.set_flame(hex),
                        if zh {
                            "尾焰已换上！"
                        } else {
                            "Nitro flame applied!"
                        },
                        FLAME_COST,
                    )
                };
                match res {
                    Ok(()) => {
                        self.audio.ui(Ui::Buy);
                        self.notify(ok_msg);
                    }
                    Err(_) => {
                        self.audio.ui(Ui::Back);
                        self.notify(if zh {
                            format!("金币不足（需要 {need}）")
                        } else {
                            format!("Need {need} coins!")
                        });
                    }
                }
            }
            _ => {
                let shop_n = self.reg.vehicles.len();
                if self.garage_row < shop_n {
                    let def = self.reg.vehicles[self.garage_row].clone();
                    let owned = self.save.owned_free_vehicle(&def).is_some();
                    match self.save.buy_vehicle(&def) {
                        Ok(_) => {
                            self.audio.ui(Ui::Buy);
                            self.notify(if owned {
                                if zh {
                                    format!("已换上 {}", def.name_zh)
                                } else {
                                    format!("Selected {}", def.name)
                                }
                            } else if zh {
                                format!("买下了 {}！", def.name_zh)
                            } else {
                                format!("Bought {}!", def.name)
                            });
                        }
                        Err(_) => {
                            self.audio.ui(Ui::Back);
                            self.notify(if zh {
                                "金币不足！去跑比赛赚金币吧"
                            } else {
                                "Not enough coins!"
                            });
                        }
                    }
                } else {
                    match self.save.scrap_active(&self.reg) {
                        Ok(val) => {
                            self.audio.ui(Ui::Buy);
                            self.garage_row = 0;
                            self.notify(if zh {
                                format!("拆解回收 +{val} 金币")
                            } else {
                                format!("Scrapped for +{val} coins")
                            });
                        }
                        Err(_) => {
                            self.audio.ui(Ui::Back);
                            self.notify(if zh {
                                "最后一台车不能拆解"
                            } else {
                                "You can't scrap your last kart"
                            });
                        }
                    }
                }
            }
        }
    }

    fn focus_swatch(&mut self) {
        if self.previewing_kit() {
            let kart = self.save.active_kart();
            self.garage_col = self.reg.vehicle(&kart.vehicle_id).kit_index(&kart.body_kit);
        } else {
            self.garage_col = self.garage_col.min(self.swatch_count() - 1);
        }
    }

    fn swatch_count(&self) -> usize {
        match self.garage_row {
            0 => {
                paint_colors(&self.reg.vehicle(&self.save.active_kart().vehicle_id).default_paint).count()
                    + self.save.cup_paints.len()
            }
            KIT_ROW if self.garage_tab == 1 => self.reg.vehicle(&self.save.active_kart().vehicle_id).body_kits.len(),
            _ => FLAME_PALETTE.len(),
        }
    }

    fn update_license(&mut self, c: &Controls) {
        let n = LICENSE_EXAMS.len();
        if c.nav(Button::Up) {
            self.license_sel = (self.license_sel + n - 1) % n;
            self.moved();
        }
        if c.nav(Button::Down) {
            self.license_sel = (self.license_sel + 1) % n;
            self.moved();
        }
        if c.pressed(Button::B) {
            self.audio.ui(Ui::Back);
            self.go_screen(Screen::Title);
            return;
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            let ex = &LICENSE_EXAMS[self.license_sel];
            if let Some(required) = ex.locked_by(self.save.license) {
                self.audio.ui(Ui::Back);
                self.notify(crate::cups::Block::License(required).label(self.zh()));
                return;
            }
            self.audio.ui(Ui::Ok);
            self.go_race(ex.mode, ex.track_id, Some(ex.id), None);
        }
    }

    fn restart_race(&mut self) {
        if let Some(sim) = &self.sim {
            let (m, tid, ex, tour) = (sim.mode, sim.track_def.id.clone(), sim.exam_id, sim.tour.clone());
            self.go_race(m, &tid, ex, tour);
        }
    }

    fn update_race(&mut self, dt: f32, c: &mut Controls) {
        if c.pressed(Button::Start) {
            self.audio.ui(Ui::Ok);
            self.pause_sel = if self.pause_sel.is_some() { None } else { Some(0) };
            c.stop_rumble();
            self.focus_t = 0.0;
            return;
        }
        if let Some(sel) = self.pause_sel {
            if c.nav(Button::Up) {
                self.pause_sel = Some((sel + PAUSE_ITEMS - 1) % PAUSE_ITEMS);
                self.moved();
            }
            if c.nav(Button::Down) {
                self.pause_sel = Some((sel + 1) % PAUSE_ITEMS);
                self.moved();
            }
            if c.pressed(Button::B) {
                self.audio.ui(Ui::Back);
                self.pause_sel = None;
                return;
            }
            if sel == PAUSE_MUSIC && (c.pressed(Button::Left) || c.pressed(Button::Right)) {
                self.change_music_level(if c.pressed(Button::Left) { -1 } else { 1 });
                self.audio.ui(Ui::Move);
            }
            if c.pressed(Button::A) {
                self.audio.ui(Ui::Ok);
                match sel {
                    0 => self.pause_sel = None,
                    1 => self.restart_race(),
                    2 => {
                        self.save.novice_boost_assist = !self.save.novice_boost_assist;
                        self.save.persist();
                        if let Some(sim) = &mut self.sim {
                            sim.novice_assist = self.save.novice_boost_assist;
                        }
                    }
                    PAUSE_MUSIC => self.change_music_level(1),
                    4 => {
                        self.save.rumble_on = !self.save.rumble_on;
                        self.save.persist();
                        c.stop_rumble();
                    }
                    5 => self.save.toggle_lang(),
                    6 => {
                        self.save.motion_fx = !self.save.motion_fx;
                        if let Some(sim) = &mut self.sim {
                            sim.motion_fx = self.save.motion_fx;
                        }
                        self.save.persist();
                    }
                    _ => self.go_screen(Screen::Title),
                }
            }
            return;
        }
        if c.select_long() {
            self.audio.ui(Ui::Ok);
            c.stop_rumble();
            self.restart_race();
            return;
        }

        let zh = self.zh();
        self.race_pulse = self.race_pulse.take().and_then(|mut pulse| {
            pulse.left -= dt;
            (pulse.left > 0.0).then_some(pulse)
        });
        let Some(sim) = &mut self.sim else {
            self.set_screen(Screen::Title);
            return;
        };

        self.sim_accum = (self.sim_accum + dt).min(0.1);
        let mut steps = 0;
        while self.sim_accum >= SIM_DT && steps < 8 {
            let inp = if self.autopilot {
                sim.autopilot_input(0)
            } else {
                c.race_input()
            };
            sim.step(inp, &self.reg);
            self.sim_accum -= SIM_DT;
            steps += 1;
        }
        let mut rumble: Option<(f32, f32, u32)> = None;
        let mut hard_hit = false;
        while let Some(ev) = sim.sfx_queue.pop_front() {
            self.audio.play(ev);
            RacePulse::apply(&mut self.race_pulse, ev);
            hard_hit |= ev == SfxEvent::WallImpact;
            if ev == SfxEvent::PadBoost && sim.boost_fx.is_some_and(|(kind, _)| kind == BoostFxKind::Pad) {
                self.hud_cur = Some((
                    HudMsg {
                        text: if zh { "加速带" } else { "BOOST PAD" }.into(),
                        color: rgb(0xFFD584),
                        big: true,
                    },
                    0.0,
                ));
            }
            if let Some(pulse) = race_rumble(ev) {
                if rumble.is_none_or(|previous| pulse.0 + pulse.1 > previous.0 + previous.1) {
                    rumble = Some(pulse);
                }
            }
        }
        if self.save.rumble_on && !self.autopilot {
            if let Some((strong, weak, ms)) = rumble {
                c.rumble(strong, weak, ms);
            }
        }

        let p = sim.player();
        match p.last_tech {
            Some((tech, t)) => {
                let fresh = match self.seen_tech {
                    Some((old, ot)) => old != tech || t > ot + 0.05,
                    None => true,
                };
                let label = tech.label(zh);
                let repeat = self.hud_cur.as_ref().is_some_and(|(m, _)| m.text == label)
                    || self.hud_queue.back().is_some_and(|m| m.text == label);
                if fresh && !repeat && tech != Technique::Drift {
                    let color = match tech {
                        Technique::Nitro | Technique::DragDrift | Technique::Drs => pal::CYAN,
                        Technique::WallSlide => pal::CORAL,
                        _ => pal::GOLD,
                    };
                    let message = HudMsg {
                        text: tech.label(zh).to_string(),
                        color,
                        big: true,
                    };
                    if matches!(tech, Technique::LandingBoost | Technique::MiniBoost | Technique::DoubleBoost | Technique::CutDrift
                        | Technique::LaunchBoost | Technique::Nitro | Technique::DragDrift)
                    {
                        self.hud_cur = Some((message, 0.0));
                    } else {
                        self.hud_queue.push_back(message);
                    }
                }
                self.seen_tech = Some((tech, t));
            }
            None => self.seen_tech = None,
        }
        if hard_hit {
            self.hud_cur = Some((
                HudMsg {
                    text: if zh { "撞墙" } else { "WALL HIT" }.into(),
                    color: rgb(0xFF8B63),
                    big: true,
                },
                0.0,
            ));
        }
        match &sim.banner {
            Some((msg, _)) if *msg != self.seen_banner => {
                self.seen_banner = msg.clone();
                self.hud_queue.push_back(HudMsg {
                    text: msg.clone(),
                    color: pal::GOLD,
                    big: false,
                });
            }
            None => self.seen_banner.clear(),
            _ => {}
        }
        // Overtakes, being overtaken and the final lap.
        let eff = sim.effective_mode();
        let racing = sim.countdown_t <= 0.0 && sim.outcome.is_none();
        let live = if racing && sim.active_racer_count() > 1 && eff != RaceMode::CheckpointRush {
            sim.player_place()
        } else {
            0
        };
        if live != self.place_cand {
            self.place_cand = live;
            self.place_cand_t = 0.0;
        } else {
            self.place_cand_t += dt;
        }
        if live == 0 {
            self.place_shown = 0;
        } else if self.place_cand_t >= 0.35 && live != self.place_shown {
            let old = self.place_shown;
            self.place_shown = live;
            self.place_pop_t = 0.0;
            if old > 0 && live < old {
                self.audio.ui(Ui::Ok);
                self.hud_queue.push_front(HudMsg {
                    text: if zh {
                        format!("超车！第 {live} 名")
                    } else {
                        format!("OVERTAKE! P{live}")
                    },
                    color: pal::GOLD,
                    big: true,
                });
            } else if old > 0 {
                let me = sim.player().total_progress;
                let by = sim
                    .racers
                    .iter()
                    .skip(1)
                    .filter(|r| r.style != AiStyle::Ghost && !r.eliminated && r.total_progress > me)
                    .min_by(|a, b| {
                        a.total_progress
                            .partial_cmp(&b.total_progress)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|r| short_name(&r.name).to_string())
                    .unwrap_or_default();
                self.hud_queue.push_back(HudMsg {
                    text: if zh {
                        format!("{by} 超过了你 · 第 {live} 名")
                    } else {
                        format!("{by} passed you · P{live}")
                    },
                    color: pal::CORAL,
                    big: false,
                });
            }
        }
        let lap = sim.player().lap;
        if lap != self.prev_lap {
            let lap_race = !matches!(eff, RaceMode::DriftLab | RaceMode::CheckpointRush)
                && !(eff == RaceMode::CityF1GP && sim.f1_phase == F1Phase::Qualifying);
            if lap_race && racing && sim.total_laps >= 2 && lap == sim.total_laps && self.prev_lap + 1 == lap {
                self.hud_cur = Some((
                    HudMsg {
                        text: if zh { "最后一圈" } else { "FINAL LAP!" }.into(),
                        color: rgb(0xFF976B),
                        big: true,
                    },
                    0.0,
                ));
            }
            self.prev_lap = lap;
        }

        while self.hud_queue.len() > 3 {
            self.hud_queue.pop_back();
        }
        if let Some((_, t)) = &mut self.hud_cur {
            *t += dt;
        }
        if self
            .hud_cur
            .as_ref()
            .is_some_and(|(m, t)| *t >= if m.big { 0.95 } else { 1.6 })
        {
            self.hud_cur = None;
        }
        if self.hud_cur.is_none() {
            self.hud_cur = self.hud_queue.pop_front().map(|m| (m, 0.0));
        }

        if sim.outcome.is_some() {
            c.stop_rumble();
            sim.apply_outcome_to_save(&mut self.save);
            self.result_sel = 0;
            if sim.motion_fx {
                self.hud_queue.clear();
                self.hud_cur = Some((HudMsg {
                    text: if zh { "冲线" } else { "FINISH" }.into(),
                    color: rgb(0xFFD584),
                    big: true,
                }, 0.20));
                // The finish sound already marks this cut.
                self.pending = Some(Pending::Screen(Screen::Result));
                self.wipe_t = 0.0;
            } else {
                self.set_screen(Screen::Result);
            }
        }
    }

    fn update_result(&mut self, dt: f32, c: &Controls) {
        let promoted = self
            .sim
            .as_ref()
            .and_then(|s| s.outcome.as_ref())
            .is_some_and(|o| o.license_promoted.is_some());
        if promoted && self.screen_t - dt < STAMP_T && self.screen_t >= STAMP_T {
            self.audio.ui(Ui::Stamp);
        }
        if c.nav(Button::Left) {
            self.result_sel = (self.result_sel + 2) % 3;
            self.moved();
        }
        if c.nav(Button::Right) {
            self.result_sel = (self.result_sel + 1) % 3;
            self.moved();
        }
        if c.pressed(Button::B) {
            self.audio.ui(Ui::Back);
            self.go_screen(Screen::Title);
            return;
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            self.audio.ui(Ui::Ok);
            match self.result_sel {
                0 => {
                    let Some(sim) = &self.sim else { return };
                    if let Some(tour) = &sim.tour {
                        if let Some(index) = self.reg.cups.iter().position(|cup| cup.id == tour.cup.id) {
                            self.cup_sel = index;
                            self.start_cup(index);
                        } else {
                            self.notify(if self.zh() {
                                "赛历缺失，已保留进度"
                            } else {
                                "Schedule missing · progress kept"
                            });
                        }
                    } else {
                        self.restart_race();
                    }
                }
                1 => {
                    self.garage_tab = 0;
                    self.garage_row = 0;
                    self.go_screen(Screen::Garage);
                }
                _ => self.go_screen(Screen::Title),
            }
        }
    }

    /// Renders the 3D viewport into explicit framebuffer rectangle `(vp_x, vp_y, vp_w, vp_h)`.
    pub fn render_3d(&mut self, vp_x: i32, vp_y: i32, vp_w: i32, vp_h: i32, fb_w: i32, fb_h: i32) {
        let choosing_driver = self.screen == Screen::Garage && self.garage_tab == DRIVER_TAB;
        let active = self.save.active_kart();
        let cam = match self.screen {
            Screen::Race | Screen::Result => {
                if let Some(sim) = &self.sim {
                    self.r3d
                        .draw_race_3d(&self.reg, sim, self.time_s, vp_x, vp_y, vp_w, vp_h, fb_w, fb_h);
                }
                return;
            }
            Screen::Title => ShowCam::LOBBY,
            Screen::Garage if self.gear_active() => self.gear_camera(),
            Screen::Garage if choosing_driver && self.driver_closeup => {
                // The portrait studio uses the same eye line for every rider.
                // A narrow field of view keeps the nose and jaw true to the model.
                ShowCam {
                    x: 0.37,
                    y: 1.095,
                    tgt_y: 1.095,
                    dist: 5.9,
                    fov: 14.0,
                }
            }
            Screen::Garage if choosing_driver => {
                let bike = self.reg.vehicle(&self.save.active_kart().vehicle_id).bicycle();
                ShowCam {
                    x: 0.74,
                    y: 1.75,
                    tgt_y: if bike { 1.04 } else { 0.79 },
                    dist: 4.97,
                    fov: 34.0,
                }
            }
            // Leave room for the widest nose and wing between the Style panels.
            Screen::Garage if self.garage_tab == 1 && !self.reg.vehicle(&active.vehicle_id).body_kits.is_empty() => {
                ShowCam { dist: 7.55, ..ShowCam::GARAGE }
            }
            Screen::Garage => ShowCam::GARAGE,
            Screen::Modes | Screen::License => ShowCam::BACKDROP,
        };
        // Keep closed cars selected for races. Only the driver close-up
        // borrows an open kart so the player can see the character.
        let mut stand_in;
        let kart = if self.gear_active() {
            stand_in = active.clone();
            stand_in.cosmetics = self.gear_preview();
            &stand_in
        } else if choosing_driver && !self.reg.vehicle(&active.vehicle_id).has_rider() {
            stand_in = KartInstance::new(0, self.reg.vehicle("kart_base"));
            &stand_in
        } else {
            active
        };
        let driver_index = if choosing_driver {
            self.garage_row
        } else {
            self.save.driver_index
        };
        // Face the offset camera directly and sway only a few degrees.
        let yaw = if self.gear_active() {
            self.gear_yaw(cam)
        } else if !choosing_driver {
            self.orbit_yaw
        } else if self.driver_closeup {
            cam.x.atan2(cam.dist) + self.orbit_yaw.sin() * 0.08
        } else {
            0.45 + self.orbit_yaw.sin() * 0.69
        };
        let body_kit = if self.previewing_kit() {
            self.garage_col
        } else {
            self.reg.vehicle(&kart.vehicle_id).kit_index(&kart.body_kit)
        };
        self.r3d.draw_showroom_3d(
            &self.reg,
            kart,
            body_kit,
            yaw,
            self.time_s,
            cam,
            vp_x,
            vp_y,
            vp_w,
            vp_h,
            fb_w,
            fb_h,
            driver_index,
        );
    }

    pub fn sky_colors(&self) -> (Color, Color) {
        if let (Screen::Race | Screen::Result, Some(sim)) = (self.screen, &self.sim) {
            (
                parse_hex_color(&sim.track_def.sky_top),
                parse_hex_color(&sim.track_def.sky_horizon),
            )
        } else {
            (rgb(0x4488BF), rgb(0xF5D8BB))
        }
    }

    /// Draws the 640×480 logical 2D overlay for the active screen.
    pub fn draw_2d(&self, c: &Controls) {
        match self.screen {
            Screen::Title => self.draw_title(c),
            Screen::Modes => self.draw_modes(c),
            Screen::Garage => self.draw_garage(c),
            Screen::License => self.draw_license(c),
            Screen::Race => self.draw_race_hud(c),
            Screen::Result => self.draw_result(c),
        }
        if let Some((msg, t)) = &self.toast {
            let a = (t * 3.0).clamp(0.0, 1.0);
            let drop = ui::ease_out_back(((2.4 - t) / 0.3).clamp(0.0, 1.0));
            let w = ui::measure(msg, 13.0, true) + 40.0;
            let x = (ui::W - w) * 0.5;
            let y = -36.0 + 50.0 * drop;
            ui::plate(x, y, w, 28.0, Plate::new(rgba(0x16234A, 0.97 * a)), self.time_s);
            ui::coin(x + 16.0, y + 14.0, 6.0);
            ui::text(
                msg,
                x + 28.0,
                y + 7.0,
                13.0,
                ui::with_alpha(pal::GOLD, a),
                true,
                Align::Left,
            );
        }
        if self.wipe_t >= 0.0 {
            ui::wipe(self.wipe_t);
        }
    }

    // -----------------------------------------------------------------
    // Shared pieces
    // -----------------------------------------------------------------

    /// Slides `f` in from `dx` pixels away, `delay` s after the screen appears.
    fn slide_in(&self, delay: f32, dx: f32, dy: f32, f: impl FnOnce()) {
        let k = 1.0 - ui::ease_out_back(ui::phase(self.screen_t, delay, 0.42));
        if k.abs() > 1e-3 {
            unsafe {
                ffi::rlPushMatrix();
                ffi::rlTranslatef(dx * k, dy * k, 0.0);
            }
            f();
            unsafe { ffi::rlPopMatrix() };
        } else {
            f();
        }
    }

    fn license_badge(&self, x: f32, y: f32) -> f32 {
        let zh = self.zh();
        let lic = self.save.license;
        let name = lic.name(zh);
        let cw = (ui::measure(lic.code(), 11.0, true) + 14.0).max(26.0);
        let w = ui::measure(name, 12.0, true) + cw + 18.0;
        ui::rrect(x - 2.0, y - 2.0, w + 4.0, 32.0, 16.0, ui::INK);
        ui::rrect(x, y, w, 28.0, 14.0, rgba(0x16234A, 0.96));
        ui::rrect(x + 1.0, y + 1.0, cw, 26.0, 13.0, ui::INK);
        ui::rrect(x + 3.0, y + 3.0, cw - 4.0, 22.0, 11.0, pal::EMERALD);
        ui::text(
            lic.code(),
            x + 1.0 + cw * 0.5,
            y + 7.5,
            11.0,
            ui::INK,
            true,
            Align::Center,
        );
        ui::text(name, x + cw + 8.0, y + 7.0, 12.0, pal::WHITE, true, Align::Left);
        w
    }

    fn top_right_coins(&self) {
        ui::coin_chip(626.0, 12.0, &fmt_coins(self.save.coins), 16.0);
    }

    fn stat_rows(&self, x: f32, y: f32, w: f32, base: [u32; 4], gain: [u32; 4], gap: f32) {
        let zh = self.zh();
        let labels = if zh {
            ["极速", "漂移", "集气", "氮气"]
        } else {
            ["SPD", "DRF", "CHG", "N2O"]
        };
        let cols = [pal::GOLD, pal::CYAN, pal::EMERALD, rgb(0xFF5A7A)];
        for i in 0..4 {
            let yy = y + i as f32 * gap;
            ui::text(labels[i], x, yy, 11.5, pal::MUTED, true, Align::Left);
            let bx = x + 34.0;
            let bw = w - 34.0 - 30.0;
            let g = gain[i].saturating_sub(base[i]);
            ui::seg_bar(
                bx,
                yy + 2.0,
                bw,
                9.0,
                base[i] as f32 / 100.0,
                cols[i],
                g as f32 / 100.0,
                self.time_s,
            );
            let v = if g > 0 {
                format!("{}", gain[i])
            } else {
                format!("{}", base[i])
            };
            ui::text(
                &v,
                x + w,
                yy - 1.0,
                13.0,
                if g > 0 { pal::EMERALD } else { pal::WHITE },
                true,
                Align::Right,
            );
        }
    }

    // -----------------------------------------------------------------
    // Lobby
    // -----------------------------------------------------------------

    fn draw_title(&self, c: &Controls) {
        let zh = self.zh();
        let t = self.screen_t;
        let kart = self.save.active_kart();
        let vdef = self.reg.vehicle(&kart.vehicle_id);

        // Logo drops in with a bounce.
        let drop = ui::ease_out_back(ui::phase(t, 0.0, 0.55));
        let ly = -70.0 + 80.0 * drop;
        ui::text_outline("CITYCART", 24.0, ly, 34.0, pal::GOLD, Align::Left);
        let sub = if zh { "城市卡丁车" } else { "STREET KART" };
        ui::plate(
            30.0,
            ly + 44.0,
            ui::measure(sub, 13.0, true) + 26.0,
            22.0,
            Plate::new(pal::RED),
            self.time_s,
        );
        ui::text(sub, 43.0, ly + 48.0, 13.0, pal::WHITE, true, Align::Left);
        ui::checker_bar(30.0 + ui::measure(sub, 13.0, true) + 38.0, ly + 50.0, 108.0, 10.0);

        // Top-right status chips.
        self.slide_in(0.1, 0.0, -60.0, || {
            let cw = ui::coin_chip(626.0, 12.0, &fmt_coins(self.save.coins), 16.0);
            let cls = self.save.license.speed_class().label();
            let sw = ui::measure(cls, 12.0, true) + 22.0;
            let sx = 626.0 - cw - 10.0 - sw;
            ui::rrect(sx - 2.0, 12.0, sw + 4.0, 32.0, 16.0, ui::INK);
            ui::rrect(sx, 14.0, sw, 28.0, 14.0, rgba(0x16234A, 0.96));
            ui::text(cls, sx + 11.0, 21.0, 12.0, pal::CYAN, true, Align::Left);
            let lic = self.save.license;
            let lw =
                ui::measure(lic.name(zh), 12.0, true) + (ui::measure(lic.code(), 11.0, true) + 14.0).max(26.0) + 18.0;
            self.license_badge(sx - 10.0 - lw, 14.0);
        });

        // Mode tiles.
        let track = &self.reg.tracks[self.track_sel];
        let tname = if zh {
            track.name_zh.as_str()
        } else {
            track.name.as_str()
        };
        let quick_sub = if self.save.license < track.required_license() {
            crate::cups::Block::License(track.required_license()).label(zh)
        } else if zh {
            format!("{tname} · 4 车 · 3 圈")
        } else {
            format!("{tname} · 4 karts · 3 laps")
        };
        let lab_done = ["l3_1", "l2_1", "l1_1"]
            .iter()
            .filter(|e| self.save.passed_exams.contains(**e))
            .count();
        let owned = self.save.garage.len();
        let tune = kart.upgrades.total();
        let exams_passed = self.save.passed_exams.len();
        let tiles: [(f32, f32, f32, f32, Color, &str, String, Icon); 5] = [
            (
                26.0,
                98.0,
                306.0,
                102.0,
                pal::RED,
                if zh { "快速开跑" } else { "QUICK RACE" },
                quick_sub,
                Icon::Flag,
            ),
            (
                26.0,
                214.0,
                146.0,
                80.0,
                rgb(0x1E8FF0),
                if zh { "赛事" } else { "RACES" },
                if zh {
                    "7 种赛制 · 巡回杯".into()
                } else {
                    "7 modes · Tour".into()
                },
                Icon::Trophy,
            ),
            (
                186.0,
                214.0,
                146.0,
                80.0,
                rgb(0xF59E0B),
                if zh { "车库" } else { "GARAGE" },
                if zh {
                    format!("改装 {tune}/16 · {owned} 台车")
                } else {
                    format!("Tune {tune}/16 · {owned} rides")
                },
                Icon::Wrench,
            ),
            (
                26.0,
                306.0,
                146.0,
                80.0,
                rgb(0x16A866),
                if zh { "驾照" } else { "LICENSE" },
                if zh {
                    format!("已考过 {exams_passed}/{}", LICENSE_EXAMS.len())
                } else {
                    format!("Passed {exams_passed}/{}", LICENSE_EXAMS.len())
                },
                Icon::Card,
            ),
            (
                186.0,
                306.0,
                146.0,
                80.0,
                rgb(0x8B5CF6),
                if zh { "练习场" } else { "DRIFT LAB" },
                if zh {
                    format!("技巧考 {lab_done}/3")
                } else {
                    format!("Skill exams {lab_done}/3")
                },
                Icon::Cone,
            ),
        ];
        for (i, (x, y, w, h, fill, title, sub, icon)) in tiles.iter().enumerate() {
            let sel = i == self.title_sel;
            self.slide_in(0.08 + i as f32 * 0.06, -460.0, 0.0, || {
                let big = i == 0;
                let tile_fill = if big || sel { *fill } else { rgb(0x233B59) };
                let (px, py, pw, ph) = ui::plate(
                    *x,
                    *y,
                    *w,
                    *h,
                    Plate::new(tile_fill).focus(self.focus(sel)).dim(!sel && big),
                    self.time_s,
                );
                if !big && !sel {
                    let accent = ui::with_alpha(*fill, 0.86);
                    ui::slant(px + 7.0, py + 11.0, 3.0, ph - 22.0, accent, accent);
                }
                ui::icon(
                    *icon,
                    px + pw - ph * 0.42,
                    py + ph * 0.56,
                    ph * 0.66,
                    if sel { rgba(0xFFFFFF, 0.34) } else { ui::with_alpha(*fill, 0.64) },
                );
                ui::text_shadow(
                    title,
                    px + 16.0,
                    py + if big { 14.0 } else { 10.0 },
                    if big { 30.0 } else { 20.0 },
                    pal::WHITE,
                    true,
                    Align::Left,
                );
                ui::text(
                    sub,
                    px + 16.0,
                    py + ph - 24.0,
                    11.5,
                    rgba(0xFFFFFF, 0.92),
                    true,
                    Align::Left,
                );
            });
        }

        // Keep the kart unobstructed. The detailed setup stays in the garage.
        self.slide_in(0.22, 0.0, 130.0, || {
            let (x, y, w, h) = (358.0, 387.0, 251.0, 46.0);
            ui::plate(x, y, w, h, Plate::dark(), self.time_s);
            let name = if zh { &vdef.name_zh } else { &vdef.name };
            ui::text(name, x + 17.0, y + 6.0, 16.0, pal::GOLD, true, Align::Left);
            let state = if kart.clunker {
                if zh {
                    "报废车 -20%".to_string()
                } else {
                    "CLUNKER -20%".to_string()
                }
            } else if zh {
                format!("剩 {}/{} 场", kart.remaining_races(), kart.max_races)
            } else {
                format!("{}/{} races left", kart.remaining_races(), kart.max_races)
            };
            let meta = if zh {
                format!("改装 {tune}/16 · {state}")
            } else {
                format!("Tune {tune}/16 · {state}")
            };
            ui::text(
                &meta,
                x + 17.0,
                y + 27.0,
                11.0,
                if kart.clunker { pal::CORAL } else { pal::CYAN },
                true,
                Align::Left,
            );
        });

        let mut hints = vec![(c.label(Button::A), if zh { "确认" } else { "OK" })];
        if self.save.garage.len() > 1 {
            hints.push(("L1/R1", if zh { "换车" } else { "Ride" }));
        }
        hints.push((c.label(Button::Select), "中/EN"));
        hints.push((c.label(Button::X), self.music_label()));
        ui::hint_bar(&hints);
    }

    // -----------------------------------------------------------------
    // Modes
    // -----------------------------------------------------------------

    fn draw_modes(&self, c: &Controls) {
        let zh = self.zh();
        ui::rrect(0.0, 0.0, ui::W, ui::H, 0.0, rgba(0x0B1328, 0.38));
        self.slide_in(0.0, 0.0, -50.0, || {
            ui::ribbon(
                if zh { "选择赛事" } else { "PICK A RACE" },
                20.0,
                14.0,
                pal::RED,
                18.0,
                self.time_s,
            );
            self.top_right_coins();
        });

        for (i, &m) in RaceMode::ALL.iter().enumerate() {
            let sel = i == self.mode_sel;
            let y = 60.0 + i as f32 * 50.0;
            self.slide_in(0.05 + i as f32 * 0.05, -420.0, 0.0, || {
                let (px, py, _pw, ph) = ui::plate(
                    28.0,
                    y,
                    300.0,
                    42.0,
                    Plate::new(mode_color(m)).focus(self.focus(sel)).dim(!sel),
                    self.time_s,
                );
                ui::slant(px + 8.0, py + 6.0, 40.0, ph - 12.0, ui::INK, ui::INK);
                ui::icon(mode_icon(m), px + 28.0, py + ph * 0.5, 24.0, pal::WHITE);
                ui::text_shadow(m.name(zh), px + 58.0, py + 3.0, 14.0, pal::WHITE, true, Align::Left);
                let d = if m == RaceMode::Tournament {
                    self.reg.cups[self.cup_sel].title(zh)
                } else if zh {
                    MODE_DESC_ZH[i]
                } else {
                    MODE_DESC_EN[i]
                };
                ui::text(d, px + 58.0, py + 23.0, 10.0, rgba(0xFFFFFF, 0.9), true, Align::Left);
            });
        }

        let mode = RaceMode::ALL[self.mode_sel];
        if mode == RaceMode::Tournament {
            self.draw_cup_schedule(c);
            return;
        }
        let choose_circuit =
            mode != RaceMode::DriftLab && self.reg.tracks.iter().filter(|track| !track.is_lab).count() > 1;
        let ti = if mode == RaceMode::DriftLab {
            self.reg
                .tracks
                .iter()
                .position(|t| t.id == "drift_lab")
                .unwrap_or(self.track_sel)
        } else {
            self.track_sel
        };
        let track = &self.reg.tracks[ti];
        let mirror = !track.is_lab && self.save.mirrored && self.save.mirror_unlocked;
        let locked = self.save.license < track.required_license();
        self.slide_in(0.15, 360.0, 0.0, || {
            let (x, y, w, h) = (352.0, 62.0, 272.0, 344.0);
            ui::plate(x, y, w, h, Plate::dark(), self.time_s);
            // Track selector header.
            let name = if zh { &track.name_zh } else { &track.name };
            ui::slant(x + 12.0, y + 10.0, w - 24.0, 32.0, rgb(0x0E1730), rgb(0x0E1730));
            let max_width = if choose_circuit { 194.0 } else { 236.0 };
            let size = 15.0 * (max_width / ui::measure(name, 15., true).max(1.)).min(1.);
            ui::text(
                name,
                x + w * 0.5,
                y + 25. - size * 0.55,
                size,
                pal::GOLD,
                true,
                Align::Center,
            );
            if choose_circuit {
                let nudge = (self.time_s * 6.0).sin() * 2.0;
                arrow(x + 26.0 - nudge, y + 26.0, -1.0, pal::GOLD);
                arrow(x + w - 26.0 + nudge, y + 26.0, 1.0, pal::GOLD);
            }
            // Track outline.
            let (bx, by, bw, bh) = (x + 20.0, y + 54.0, w - 40.0, 140.0);
            ui::rrect(bx, by, bw, bh, 10.0, rgba(0x0B1328, 0.7));
            if track.is_lab {
                let [width, length] = track.arena_size.unwrap_or([220.0, 200.0]);
                let scale = ((bw - 42.0) / width).min((bh - 27.0) / length);
                let (cx, cy) = (bx + bw * 0.5, by + bh * 0.5);
                let (aw, al) = (width * scale, length * scale);
                ui::rrect(cx - aw * 0.5 - 2.0, cy - al * 0.5 - 2.0, aw + 4.0, al + 4.0, 3.0, rgb(0xB98F52));
                ui::rrect(cx - aw * 0.5, cy - al * 0.5, aw, al, 2.0, rgb(0x273D4B));
                ui::rrect(cx - 3.0, cy + al * 0.275 - 3.0, 6.0, 6.0, 3.0, pal::GOLD);
                let dimensions = if zh { format!("{width:.0} × {length:.0} 米") } else { format!("{width:.0} × {length:.0} m") };
                ui::text(&dimensions, cx, y + 214.0, 22.0, pal::WHITE, true, Align::Center);
                ui::text(
                    if zh { "自由选线，练习漂移和喷射" } else { "Pick your line and chain boosts" },
                    cx,
                    y + 255.0,
                    13.0,
                    pal::MUTED,
                    true,
                    Align::Center,
                );
                ui::text(
                    if zh { "轻点复位回到起点" } else { "Tap reset to return to the start" },
                    cx,
                    y + 280.0,
                    12.0,
                    pal::CYAN,
                    true,
                    Align::Center,
                );
                return;
            }
            if let Some(Some(course)) = self.track_previews.get(ti) {
                let pts = &course.points;
                let r = (bw.min(bh) * 0.5 - 12.0).max(10.0);
                let (cx, cy) = (bx + bw * 0.5, by + bh * 0.5);
                let map = |p: (f32, f32)| Vector2 {
                    x: cx + p.0 * r * if mirror { -1.25 } else { 1.25 },
                    y: cy + p.1 * r,
                };
                course.draw(cx, cy, r * 1.25, r, mirror);
                unsafe {
                    let n = pts.len().max(1);
                    let lap = (self.time_s * 0.12).fract();
                    let dot = map(pts[((lap * n as f32) as usize).min(n - 1)]);
                    ui::disc(dot, 6.0, ui::INK);
                    ui::disc(dot, 4.5, pal::GOLD);
                    let start = map(pts[0]);
                    ffi::DrawRectangleRec(
                        ffi::Rectangle {
                            x: start.x - 6.0,
                            y: start.y - 6.0,
                            width: 12.0,
                            height: 12.0,
                        },
                        ui::INK,
                    );
                    ffi::DrawRectangleRec(
                        ffi::Rectangle {
                            x: start.x - 4.0,
                            y: start.y - 4.0,
                            width: 4.0,
                            height: 4.0,
                        },
                        pal::WHITE,
                    );
                    ffi::DrawRectangleRec(
                        ffi::Rectangle {
                            x: start.x,
                            y: start.y,
                            width: 4.0,
                            height: 4.0,
                        },
                        pal::WHITE,
                    );
                }
            }
            // Records and medals.
            let rec = self.save.records.get(&track.key_for(mirror));
            let pb = rec
                .and_then(|r| r.best_ms)
                .map(format_time_ms)
                .unwrap_or_else(|| "--:--.--".into());
            let ry = y + 206.0;
            ui::text(
                if zh { "个人最佳" } else { "BEST" },
                x + 20.0,
                ry,
                11.5,
                pal::MUTED,
                true,
                Align::Left,
            );
            ui::text(&pb, x + w - 20.0, ry - 2.0, 16.0, pal::WHITE, true, Align::Right);
            let best_medal = rec.map_or(0, |r| r.best_medal);
            let medals = [
                (1u8, rgb(0xCD7F32), track.bronze_ms),
                (2, rgb(0xC0C8D4), track.silver_ms),
                (3, pal::GOLD, track.gold_ms),
            ];
            for (k, (lv, col, ms)) in medals.iter().enumerate() {
                let mx = x + 20.0 + k as f32 * 82.0;
                let my = ry + 32.0;
                let got = best_medal >= *lv;
                unsafe {
                    ffi::DrawCircleV(
                        Vector2 {
                            x: mx + 10.0,
                            y: my + 8.0,
                        },
                        10.5,
                        ui::INK,
                    );
                    ffi::DrawCircleV(
                        Vector2 {
                            x: mx + 10.0,
                            y: my + 8.0,
                        },
                        8.5,
                        if got { *col } else { rgba(0xFFFFFF, 0.14) },
                    );
                }
                ui::text(
                    &format_time_ms(*ms),
                    mx + 24.0,
                    my + 2.0,
                    11.0,
                    if got { *col } else { pal::MUTED },
                    true,
                    Align::Left,
                );
            }
            let rush = rec.map(|r| r.best_rush_gates).unwrap_or(0);
            let f1w = rec.map(|r| r.f1_wins).unwrap_or(0);
            let line = if zh {
                format!("卡点最多 {rush} 门 · F1 冠军 {f1w} 次")
            } else {
                format!("Most gates {rush} · F1 wins {f1w}")
            };
            ui::text(&line, x + 20.0, ry + 62.0, 11.5, pal::CYAN, true, Align::Left);
            let laps = match mode {
                RaceMode::StreetRace => {
                    if zh {
                        "3 圈 · 4 车"
                    } else {
                        "3 laps · 4 karts"
                    }
                }
                RaceMode::TimeAttack => {
                    if zh {
                        "2 圈"
                    } else {
                        "2 laps"
                    }
                }
                RaceMode::DriftLab => {
                    if zh {
                        "自由练习"
                    } else {
                        "Free run"
                    }
                }
                RaceMode::CityF1GP => {
                    if zh {
                        "排位 + 4 圈"
                    } else {
                        "Quali + 4 laps"
                    }
                }
                RaceMode::CheckpointRush => {
                    if zh {
                        "倒计时"
                    } else {
                        "Countdown"
                    }
                }
                RaceMode::Tournament => {
                    if zh {
                        "3 站"
                    } else {
                        "3 events"
                    }
                }
                _ => {
                    if zh {
                        "3 圈"
                    } else {
                        "3 laps"
                    }
                }
            };
            ui::plate(
                x + 20.0,
                y + h - 46.0,
                108.0,
                26.0,
                Plate::new(mode_color(mode)),
                self.time_s,
            );
            ui::text(laps, x + 74.0, y + h - 40.0, 12.0, pal::WHITE, true, Align::Center);
            let gate = if locked {
                crate::cups::Block::License(track.required_license()).label(zh)
            } else if mirror {
                if zh {
                    "镜像".into()
                } else {
                    "Mirror".into()
                }
            } else {
                track.required_license().code().to_string()
            };
            ui::text(
                &gate,
                x + w - 18.,
                y + h - 40.,
                11.0,
                if locked { pal::CORAL } else { pal::GOLD },
                true,
                Align::Right,
            );
        });

        let start = match (mode == RaceMode::DriftLab, zh) {
            (true, true) => "练习",
            (true, false) => "Practice",
            (false, true) => "发车",
            (false, false) => "Race",
        };
        let mut hints = vec![(
            c.label(Button::A),
            if locked {
                if zh {
                    "未解锁"
                } else {
                    "Locked"
                }
            } else {
                start
            },
        )];
        if self.save.mirror_unlocked && !track.is_lab {
            hints.push((c.label(Button::X), if zh { "镜像" } else { "Mirror" }));
        }
        if choose_circuit {
            hints.push(("◀▶", if zh { "赛道" } else { "Track" }));
        }
        hints.push((c.label(Button::B), if zh { "返回" } else { "Back" }));
        ui::hint_bar(&hints);
    }

    fn draw_cup_schedule(&self, c: &Controls) {
        let zh = self.zh();
        let cup = &self.reg.cups[self.cup_sel];
        let saved = self.save.cups.get(&cup.id);
        let next = saved
            .filter(|p| !p.settled)
            .map_or(0, |p| p.next)
            .min(cup.rounds.len() - 1);
        let blocked = cup.check(&self.reg, &self.save).err();
        let multi = self.reg.cups.len() > 1;
        self.slide_in(0.15, 360., 0., || {
            let (x, y, w) = (352., 62., 272.);
            ui::plate(x, y, w, 344., Plate::dark(), self.time_s);
            ui::slant(x + 12., y + 10., w - 24., 34., rgb(0x0E1730), rgb(0x0E1730));
            ui::text(cup.title(zh), x + w * 0.5, y + 18., 16., pal::GOLD, true, Align::Center);
            if multi {
                arrow(x + 25., y + 26., -1., pal::GOLD);
                arrow(x + w - 25., y + 26., 1., pal::GOLD);
            }
            let page = next / 3 * 3;
            for (i, round) in cup.rounds.iter().enumerate().skip(page).take(3) {
                let row = y + 57. + (i - page) as f32 * 63.;
                let here = i == next && blocked.is_none();
                let bg = if here { rgb(0x1F3A8A) } else { ui::INK };
                ui::slant(x + 14., row, w - 28., 55., bg, bg);
                let title = self
                    .reg
                    .find_track(&round.track)
                    .map(|t| if zh { &t.name_zh } else { &t.name })
                    .unwrap_or(&round.track);
                let status = saved
                    .and_then(|p| p.results.get(i))
                    .map(|r| format!("P{} +{}", r.ranks[0], r.points(0)));
                ui::text(
                    &format!("{:02}", i + 1),
                    x + 24.,
                    row + 15.,
                    16.,
                    if here { pal::GOLD } else { pal::MUTED },
                    true,
                    Align::Left,
                );
                let size = if ui::measure(title, 12., true) > 187. { 10. } else { 12. };
                ui::text(title, x + 54., row + 8., size, pal::WHITE, true, Align::Left);
                ui::text(
                    round.mode.name(zh),
                    x + 54.,
                    row + 30.,
                    11.,
                    pal::CYAN,
                    true,
                    Align::Left,
                );
                if let Some(text) = status {
                    ui::text(&text, x + w - 25., row + 29., 11., pal::EMERALD, true, Align::Right);
                }
            }
            let line = if let Some(block) = &blocked {
                block.label(zh)
            } else if let Some(p) = saved {
                let rank = p.standings().iter().position(|i| *i == 0).unwrap() + 1;
                if zh {
                    format!("积分榜第 {rank} 名 · {} 分", p.scores[0])
                } else {
                    format!("P{rank} overall · {} pts", p.scores[0])
                }
            } else if zh {
                format!("共 {} 站 · 10 / 6 / 4 / 2 分", cup.rounds.len())
            } else {
                format!("{} rounds · 10 / 6 / 4 / 2 pts", cup.rounds.len())
            };
            ui::text(
                &line,
                x + 20.,
                y + 255.,
                12.,
                if blocked.is_some() { pal::CORAL } else { pal::WHITE },
                true,
                Align::Left,
            );
            let award = if zh {
                format!("冠军 +{} 金币", fmt_coins(cup.champion_coins))
            } else {
                format!("Winner +{} coins", fmt_coins(cup.champion_coins))
            };
            ui::text(&award, x + 20., y + 293., 13., pal::GOLD, true, Align::Left);
            if let Some(hex) = &cup.paint {
                ui::slant(
                    x + w - 64.,
                    y + 291.,
                    42.,
                    20.,
                    parse_hex_color(hex),
                    parse_hex_color(hex),
                );
                let reward = match (cup.id.as_str(), zh) {
                    ("east", true) => "东方涂装",
                    ("east", false) => "Eastern paint",
                    (_, true) => "限定涂装",
                    (_, false) => "Cup paint",
                };
                ui::text(reward, x + 20., y + 313., 11., pal::MUTED, true, Align::Left);
            }
        });
        let start = match (blocked.is_some(), next > 0, zh) {
            (true, _, true) => "未解锁",
            (true, _, false) => "Locked",
            (_, true, true) => "续赛",
            (_, true, false) => "Resume",
            (_, _, true) => "发车",
            (_, _, false) => "Start",
        };
        let mut hints = vec![(c.label(Button::A), start)];
        if multi {
            hints.push(("◀▶", if zh { "杯赛" } else { "Cup" }));
        }
        hints.push((c.label(Button::B), if zh { "返回" } else { "Back" }));
        ui::hint_bar(&hints);
    }

    // -----------------------------------------------------------------
    // Garage
    // -----------------------------------------------------------------

    fn draw_garage(&self, c: &Controls) {
        let zh = self.zh();
        let kart = self.save.active_kart();
        let vdef = self.reg.vehicle(&kart.vehicle_id);
        let stats = kart.computed(vdef);
        let base = [stats.speed, stats.drift, stats.charge, stats.nitro];

        // Tabs strip.
        self.slide_in(0.0, 0.0, -50.0, || {
            let tabs = if zh {
                ["改装", "涂装", "车行", "饰品", "车手"]
            } else {
                ["TUNE", "STYLE", "DEALER", "GEAR", "DRIVERS"]
            };
            let widths: Vec<f32> = tabs.iter().map(|s| ui::measure(s, 13.0, true) + 22.0).collect();
            let total: f32 = widths.iter().sum::<f32>() + 4.0 * (tabs.len() - 1) as f32 + 76.0;
            let (x, y) = (16.0, 12.0);
            ui::slant(x - 2.0, y - 2.0, total + 4.0, 34.0, ui::INK, ui::INK);
            ui::slant(x, y, total, 30.0, rgba(0x16234A, 0.97), rgba(0x16234A, 0.97));
            let kw = ui::key_cap(c.label(Button::L1), x + 8.0, y + 15.0, 1.0);
            let mut tx = x + 8.0 + kw + 6.0;
            for (i, s) in tabs.iter().enumerate() {
                let on = TAB_ORDER[i] == self.garage_tab;
                if on {
                    ui::slant(tx, y + 4.0, widths[i], 22.0, pal::GOLD, rgb(0xF5B800));
                }
                ui::text(
                    s,
                    tx + widths[i] * 0.5,
                    y + 7.5,
                    13.0,
                    if on { ui::INK } else { pal::MUTED },
                    true,
                    Align::Center,
                );
                tx += widths[i] + 4.0;
            }
            ui::key_cap(c.label(Button::R1), tx + 4.0, y + 15.0, 1.0);
            self.top_right_coins();
        });

        if self.garage_tab == GEAR_TAB {
            self.draw_gear(c);
            return;
        }
        if self.garage_tab == DRIVER_TAB {
            self.draw_garage_drivers(c);
            return;
        }

        // Kart selector.
        let owned = self.save.garage.len();
        let idx = self
            .save
            .garage
            .iter()
            .position(|k| k.uid == self.save.active_uid)
            .unwrap_or(0);
        self.slide_in(0.08, 0.0, -80.0, || {
            let name = if zh { &vdef.name_zh } else { &vdef.name };
            let w = ui::measure(name, 16.0, true).max(150.0) + 40.0;
            let x = 300.0 - w * 0.5;
            let y = 54.0;
            let fill = if kart.clunker { rgb(0x7F1D1D) } else { ui::INK };
            ui::plate(x, y, w, 44.0, Plate::new(fill), self.time_s);
            ui::slant(x - 1.0, y - 1.0, w + 2.0, 3.0, pal::GOLD, pal::GOLD);
            ui::text(name, 300.0, y + 5.0, 16.0, pal::GOLD, true, Align::Center);
            let life = if kart.clunker {
                if zh {
                    "报废车 · 极速 -20%".to_string()
                } else {
                    "CLUNKER · -20% top speed".to_string()
                }
            } else if zh {
                format!(
                    "{}/{} · 剩 {}/{} 场",
                    idx + 1,
                    owned,
                    kart.remaining_races(),
                    kart.max_races
                )
            } else {
                format!(
                    "{}/{} · {}/{} races left",
                    idx + 1,
                    owned,
                    kart.remaining_races(),
                    kart.max_races
                )
            };
            ui::text(
                &life,
                300.0,
                y + 26.0,
                11.0,
                if kart.near_expiry() || kart.clunker {
                    pal::CORAL
                } else {
                    pal::MUTED
                },
                true,
                Align::Center,
            );
            if owned > 1 && self.garage_tab != 1 {
                let nudge = (self.time_s * 6.0).sin() * 2.5;
                arrow(x - 18.0 - nudge, y + 22.0, -1.0, pal::GOLD);
                arrow(x + w + 18.0 + nudge, y + 22.0, 1.0, pal::GOLD);
            }
        });

        // Stats with the focused upgrade's gain.
        let mut gain = base;
        if self.garage_tab == 0 && !kart.clunker {
            let slot = UpgradeSlot::ALL[self.garage_row.min(3)];
            let lv = kart.upgrades.get(slot);
            if lv < 4 {
                let mut k2 = kart.clone();
                k2.upgrades.set(slot, lv + 1);
                let s2 = k2.computed(vdef);
                gain = [s2.speed, s2.drift, s2.charge, s2.nitro];
            }
        }
        self.slide_in(0.12, -260.0, 0.0, || {
            let (x, y, w, h) = (18.0, 118.0, 160.0, 118.0);
            ui::plate(x, y, w, h, Plate::dark(), self.time_s);
            ui::text(
                if zh { "属性" } else { "STATS" },
                x + 12.0,
                y + 8.0,
                13.0,
                pal::GOLD,
                true,
                Align::Left,
            );
            self.stat_rows(x + 12.0, y + 32.0, w - 24.0, base, gain, 20.0);
            // Passive skill sticker.
            let pdesc = if zh { &vdef.passive_desc_zh } else { &vdef.passive_desc };
            let lines = ui::measure(pdesc, 10.5, true) > 280.0;
            let ph = if lines { 52.0 } else { 36.0 };
            ui::plate(
                18.0,
                388.0 - ph,
                300.0,
                ph,
                Plate::new(rgba(0x16234A, 0.93)),
                self.time_s,
            );
            ui::text(
                if zh { "被动" } else { "PASSIVE" },
                30.0,
                392.0 - ph,
                10.5,
                pal::GOLD,
                true,
                Align::Left,
            );
            draw_wrapped(pdesc, 30.0, 406.0 - ph, 280.0, 10.5, pal::WHITE);
        });

        // Right column.
        self.slide_in(0.1, 300.0, 0.0, || match self.garage_tab {
            0 => self.draw_garage_tune(),
            1 => self.draw_garage_style(),
            _ => self.draw_garage_dealer(),
        });

        let mut hints = vec![(
            c.label(Button::A),
            match self.garage_tab {
                0 => {
                    if zh {
                        "升级"
                    } else {
                        "Upgrade"
                    }
                }
                1 => {
                    if zh {
                        "换上"
                    } else {
                        "Apply"
                    }
                }
                _ => {
                    if zh {
                        "确定"
                    } else {
                        "OK"
                    }
                }
            },
        )];
        if self.previewing_kit() {
            hints.push(("◀▶", if zh { "预览" } else { "Preview" }));
        }
        if self.garage_tab != 2 {
            hints.push((c.label(Button::Y), if zh { "试驾" } else { "Test" }));
        }
        hints.push((c.label(Button::B), if zh { "返回" } else { "Back" }));
        ui::hint_bar(&hints);
    }

    fn draw_garage_drivers(&self, c: &Controls) {
        let zh = self.zh();
        let active = self.reg.vehicle(&self.save.active_kart().vehicle_id);
        let (x, w) = (433.0, 182.0);
        self.slide_in(0.08, 230.0, 0.0, || {
            ui::plate(x, 64.0, w, 32.0, Plate::dark(), self.time_s);
            ui::text(
                if zh { "选择车手" } else { "DRIVERS" },
                x + 12.0,
                71.0,
                15.0,
                pal::WHITE,
                true,
                Align::Left,
            );
            ui::text(
                &format!("{:02} / {:02}", self.garage_row + 1, DRIVER_COUNT),
                x + w - 12.0,
                72.0,
                13.0,
                pal::GOLD,
                true,
                Align::Right,
            );
            for (i, driver) in DRIVERS.iter().enumerate() {
                let selected = self.garage_row == i;
                let equipped = self.save.driver_index == i;
                let style = if selected {
                    Plate::new(driver.accent)
                } else {
                    Plate::dark()
                };
                let (px, py, pw, ph) = ui::plate(
                    x,
                    115.0 + i as f32 * 76.0,
                    w,
                    58.0,
                    style.focus(self.focus(selected)),
                    self.time_s,
                );
                let ink = if selected { ui::INK } else { pal::WHITE };
                let secondary = if selected { ui::INK } else { driver.accent };
                driver_portrait(i, px + 30.0, py + ph * 0.5, driver.accent);
                ui::text(
                    if zh { driver.name_zh } else { driver.name },
                    px + 57.0,
                    py + 9.0,
                    17.5,
                    ink,
                    true,
                    Align::Left,
                );
                let alias = if zh { driver.name } else { driver.name_zh };
                ui::text(alias, px + 57.0, py + 33.0, 11.5, secondary, true, Align::Left);
                if equipped {
                    ui::rrect(px + pw - 58.0, py + 18.0, 47.0, 21.0, 10.5, ui::INK);
                    ui::text(
                        if zh { "已选" } else { "SET" },
                        px + pw - 34.5,
                        py + 22.0,
                        11.0,
                        pal::EMERALD,
                        true,
                        Align::Center,
                    );
                }
            }
        });
        let caption = match (active.has_rider(), zh) {
            (false, true) => "封闭车不显示车手，使用极光预览",
            (false, false) => "Closed cabin · Preview on Aurora",
            (true, true) => &active.name_zh,
            (true, false) => &active.name,
        };
        let w = ui::measure(caption, 12.0, true).max(116.0) + 20.0;
        let x = 41.0;
        ui::slant(x, 446.0, w, 26.0, ui::INK, ui::INK);
        ui::text(caption, x + 0.5 * w, 452.0, 12.0, pal::WHITE, true, Align::Center);
        if self.save.garage.len() > 1 {
            arrow(x - 14.0, 459.0, -1.0, pal::GOLD);
            arrow(x + w + 14.0, 459.0, 1.0, pal::GOLD);
        }
        let view_action = match (self.driver_closeup, zh) {
            (true, true) => "全车",
            (false, true) => "特写",
            (true, false) => "Full view",
            (false, false) => "Face",
        };
        ui::hint_bar(&[
            (c.label(Button::X), view_action),
            (c.label(Button::A), if zh { "选用" } else { "Select" }),
            (c.label(Button::Y), if zh { "试驾" } else { "Test" }),
            (c.label(Button::B), if zh { "返回" } else { "Back" }),
        ]);
    }

    fn draw_garage_tune(&self) {
        let zh = self.zh();
        let kart = self.save.active_kart();
        let (x, w) = (436.0, 190.0);
        let mut y = 108.0;
        for (i, slot) in UpgradeSlot::ALL.iter().enumerate() {
            let sel = i == self.garage_row;
            let lv = kart.upgrades.get(*slot);
            let h = if sel { 84.0 } else { 46.0 };
            let fill = if sel { rgb(0x1F3A8A) } else { rgba(0x16234A, 0.94) };
            let (px, py, pw, _ph) = ui::plate(x, y, w, h, Plate::new(fill).focus(self.focus(sel)), self.time_s);
            ui::icon(slot_icon(*slot), px + 22.0, py + 22.0, 24.0, pal::GOLD);
            ui::text(slot.label(zh), px + 42.0, py + 6.0, 13.5, pal::WHITE, true, Align::Left);
            for k in 0..4u8 {
                let c = if k < lv { pal::GOLD } else { rgba(0xFFFFFF, 0.16) };
                ui::slant(px + 42.0 + k as f32 * 19.0, py + 28.0, 15.0, 6.0, c, c);
            }
            let lvs = if lv >= 4 { "MAX".to_string() } else { format!("LV.{lv}") };
            ui::text(
                &lvs,
                px + pw - 12.0,
                py + 8.0,
                14.0,
                if sel { pal::GOLD } else { pal::MUTED },
                true,
                Align::Right,
            );
            if sel {
                let part = self
                    .reg
                    .part_for_slot(slot.registry_key(), (lv + 1).min(4))
                    .map(|p| if zh { p.name_zh.as_str() } else { p.name.as_str() })
                    .unwrap_or("");
                ui::text(part, px + 12.0, py + 42.0, 11.0, pal::CYAN, true, Align::Left);
                if kart.clunker {
                    ui::text(
                        if zh { "报废车不能改装" } else { "Clunker: locked" },
                        px + 12.0,
                        py + 60.0,
                        12.0,
                        pal::CORAL,
                        true,
                        Align::Left,
                    );
                } else if lv >= 4 {
                    ui::text(
                        if zh { "已经满级" } else { "Fully upgraded" },
                        px + 12.0,
                        py + 60.0,
                        12.0,
                        pal::EMERALD,
                        true,
                        Align::Left,
                    );
                } else {
                    let cost = UPGRADE_COSTS[lv as usize];
                    let afford = self.save.coins >= cost;
                    let kw = ui::key_cap("A", px + 12.0, py + 67.0, 1.0);
                    ui::text(
                        if zh { "升级" } else { "Upgrade" },
                        px + 18.0 + kw,
                        py + 60.0,
                        12.0,
                        pal::WHITE,
                        true,
                        Align::Left,
                    );
                    ui::coin(px + pw - 70.0, py + 67.0, 6.5);
                    ui::text(
                        &fmt_coins(cost),
                        px + pw - 60.0,
                        py + 59.0,
                        14.0,
                        if afford { pal::GOLD } else { pal::CORAL },
                        true,
                        Align::Left,
                    );
                }
            }
            y += h + 10.0;
        }
    }

    fn draw_garage_style(&self) {
        let zh = self.zh();
        let kart = self.save.active_kart();
        let (x, w) = (436.0, 190.0);
        let vehicle = self.reg.vehicle(&kart.vehicle_id);
        let paints: Vec<_> = paint_colors(&vehicle.default_paint)
            .chain(self.save.cup_paints.iter().map(String::as_str))
            .collect();
        let rows: [(&str, &[&str], u32, &str); 2] = [
            (
                if zh { "车身涂装" } else { "BODY PAINT" },
                &paints,
                PAINT_COST,
                &kart.paint,
            ),
            (
                if zh { "氮气尾焰" } else { "NITRO FLAME" },
                &FLAME_PALETTE,
                FLAME_COST,
                &kart.flame,
            ),
        ];
        let mut y = 108.0;
        for (r, (title, pal_list, cost, cur)) in rows.iter().enumerate() {
            let sel_row = r == self.garage_row;
            let (px, py, pw, _) = ui::plate(
                x,
                y,
                w,
                76.0,
                Plate::new(if sel_row { rgb(0x1F3A8A) } else { rgba(0x16234A, 0.94) }).focus(self.focus(sel_row) * 0.5),
                self.time_s,
            );
            ui::text(title, px + 12.0, py + 6.0, 13.0, pal::WHITE, true, Align::Left);
            let owned = if r == 0 { &kart.owned_paints } else { &kart.owned_flames };
            let price = if sel_row
                && (owned.iter().any(|s| s == pal_list[self.garage_col])
                    || r == 0 && self.save.cup_paints.contains(pal_list[self.garage_col]))
            {
                0
            } else {
                *cost
            };
            ui::coin(px + pw - 46.0, py + 13.0, 5.5);
            ui::text(
                &price.to_string(),
                px + pw - 37.0,
                py + 6.0,
                12.0,
                pal::GOLD,
                true,
                Align::Left,
            );
            let step = (pw - 24.0) / pal_list.len() as f32;
            for (k, hex) in pal_list.iter().enumerate() {
                let cx = px + 12.0 + step * (k as f32 + 0.5);
                let cy = py + 48.0;
                let focused = sel_row && k == self.garage_col;
                let rr = if focused {
                    11.0 + 1.5 * ui::ease_out_back(self.focus_t / 0.2)
                } else {
                    9.0
                } * (step / 24.0).min(1.0);
                unsafe {
                    if focused {
                        ffi::DrawCircleV(Vector2 { x: cx, y: cy }, rr + 5.0, ui::INK);
                        ffi::DrawCircleV(Vector2 { x: cx, y: cy }, rr + 3.0, pal::WHITE);
                    }
                    ffi::DrawCircleV(Vector2 { x: cx, y: cy }, rr + 1.5, ui::INK);
                    ffi::DrawCircleV(Vector2 { x: cx, y: cy }, rr, parse_hex_color(hex));
                }
                if *cur == *hex {
                    ui::text("✓", cx, cy - 7.0, 11.0, ui::INK, true, Align::Center);
                }
            }
            y += 88.0;
        }
        let equipped = vehicle.kit_index(&kart.body_kit);
        if !vehicle.body_kits.is_empty() {
            let selected = self.previewing_kit();
            let pos = if selected { self.garage_col } else { equipped };
            let fill = if selected { rgb(0x1F3A8A) } else { rgba(0x16234A, 0.94) };
            let (px, py, pw, _) = ui::plate(
                x,
                y,
                w,
                76.0,
                Plate::new(fill).focus(self.focus(selected) * 0.5),
                self.time_s,
            );
            ui::text(
                if zh { "车身套件" } else { "BODY KIT" },
                px + 12.0,
                py + 6.0,
                13.0,
                pal::WHITE,
                true,
                Align::Left,
            );
            ui::text(
                if zh { "免费" } else { "FREE" },
                px + pw - 12.0,
                py + 6.0,
                12.0,
                pal::EMERALD,
                true,
                Align::Right,
            );
            let step = (pw - 18.0) / vehicle.body_kits.len() as f32;
            for (i, choice) in vehicle.body_kits.iter().enumerate() {
                let sx = px + 9.0 + step * i as f32;
                let on = i == pos;
                let color = if on { pal::GOLD } else { ui::INK };
                ui::slant(sx + 2.0, py + 32.0, step - 4.0, 29.0, color, color);
                ui::text(
                    if zh { &choice.name_zh } else { &choice.name },
                    sx + step * 0.5,
                    py + 39.0,
                    12.5,
                    if on { ui::INK } else { pal::MUTED },
                    true,
                    Align::Center,
                );
                if i == equipped {
                    ui::slant(sx + 8.0, py + 64.0, step - 16.0, 3.0, pal::EMERALD, pal::EMERALD);
                }
            }
            y += 88.0;
        }
        let (owned, eq) = match self.garage_row {
            0 => {
                let h = paints[self.garage_col];
                (
                    self.save.cup_paints.contains(h) || kart.owned_paints.iter().any(|p| p == h),
                    kart.paint == h,
                )
            }
            KIT_ROW => (true, equipped == self.garage_col),
            _ => {
                let h = FLAME_PALETTE[self.garage_col];
                (kart.owned_flames.iter().any(|p| p == h), kart.flame == h)
            }
        };
        let msg = if eq {
            if zh {
                "正在使用"
            } else {
                "Equipped"
            }
        } else if self.previewing_kit() {
            if zh {
                "预览中 · 按 A 换上"
            } else {
                "Preview · A to equip"
            }
        } else if self.garage_row == 0 && self.save.cup_paints.contains(paints[self.garage_col]) {
            if zh {
                "杯赛涂装 · 按 A 换上"
            } else {
                "Cup paint · A to equip"
            }
        } else if owned {
            if zh {
                "已拥有，按 A 换上"
            } else {
                "Owned · A to apply"
            }
        } else if zh {
            "按 A 购买并换上"
        } else {
            "A to buy and apply"
        };
        ui::plate(x, y, w, 30.0, Plate::new(rgba(0x0E1730, 0.94)), self.time_s);
        ui::text(
            msg,
            x + w * 0.5,
            y + 8.0,
            12.0,
            if eq { pal::EMERALD } else { pal::WHITE },
            true,
            Align::Center,
        );
    }

    fn draw_garage_dealer(&self) {
        let zh = self.zh();
        let kart = self.save.active_kart();
        let vdef = self.reg.vehicle(&kart.vehicle_id);
        let (x, w) = (436.0, 190.0);
        let mut y = 108.0;
        for (i, vd) in self.reg.vehicles.iter().enumerate() {
            let sel = i == self.garage_row;
            let h = if sel { 70.0 } else { 44.0 };
            let (px, py, pw, _) = ui::plate(
                x,
                y,
                w,
                h,
                Plate::new(if sel { rgb(0x0F766E) } else { rgba(0x16234A, 0.94) }).focus(self.focus(sel)),
                self.time_s,
            );
            ui::icon(Icon::Car, px + 20.0, py + 21.0, 22.0, pal::WHITE);
            let nm = if zh { &vd.name_zh } else { &vd.name };
            ui::text(nm, px + 38.0, py + 5.0, 12.5, pal::WHITE, true, Align::Left);
            let have = self.save.garage.iter().filter(|k| k.vehicle_id == vd.id).count();
            let sub = if have > 0 {
                if zh {
                    format!("已有 {have} 台")
                } else {
                    format!("Own {have}")
                }
            } else if zh {
                "未拥有".into()
            } else {
                "Not owned".into()
            };
            ui::text(&sub, px + 38.0, py + 24.0, 10.5, pal::MUTED, true, Align::Left);
            if vd.price == 0 {
                ui::text(
                    if zh { "免费" } else { "FREE" },
                    px + pw - 12.0,
                    py + 24.0,
                    12.0,
                    pal::EMERALD,
                    true,
                    Align::Right,
                );
            } else {
                let ps = fmt_coins(vd.price);
                let tw = ui::measure(&ps, 13.0, true);
                ui::coin(px + pw - 22.0 - tw, py + 31.0, 5.5);
                ui::text(
                    &ps,
                    px + pw - 12.0,
                    py + 23.0,
                    13.0,
                    if self.save.coins >= vd.price {
                        pal::GOLD
                    } else {
                        pal::CORAL
                    },
                    true,
                    Align::Right,
                );
            }
            if sel {
                let kw = ui::key_cap("A", px + 12.0, py + 55.0, 1.0);
                ui::text(
                    if self.save.owned_free_vehicle(vd).is_some() {
                        if zh {
                            "换上已有车辆"
                        } else {
                            "Select owned"
                        }
                    } else if zh {
                        "买一台新的"
                    } else {
                        "Buy a new one"
                    },
                    px + 18.0 + kw,
                    py + 48.0,
                    11.5,
                    pal::WHITE,
                    true,
                    Align::Left,
                );
            }
            y += h + 10.0;
        }
        let sel = self.garage_row == self.reg.vehicles.len();
        let h = if sel { 70.0 } else { 44.0 };
        let (px, py, pw, _) = ui::plate(
            x,
            y,
            w,
            h,
            Plate::new(rgb(0xB91C1C)).focus(self.focus(sel)).dim(!sel),
            self.time_s,
        );
        ui::icon(Icon::Scrap, px + 20.0, py + 21.0, 22.0, pal::WHITE);
        ui::text(
            if zh { "拆解当前车" } else { "Scrap this kart" },
            px + 38.0,
            py + 5.0,
            12.5,
            pal::WHITE,
            true,
            Align::Left,
        );
        let val = kart.scrap_value(vdef);
        ui::text(
            if zh { "回收金币" } else { "Get back" },
            px + 38.0,
            py + 24.0,
            10.5,
            rgba(0xFFFFFF, 0.8),
            true,
            Align::Left,
        );
        ui::coin(
            px + pw - 22.0 - ui::measure(&format!("+{val}"), 13.0, true),
            py + 31.0,
            5.5,
        );
        ui::text(
            &format!("+{val}"),
            px + pw - 12.0,
            py + 23.0,
            13.0,
            pal::GOLD,
            true,
            Align::Right,
        );
        if sel {
            let note = if self.save.garage.len() < 2 {
                if zh {
                    "最后一台车不能拆"
                } else {
                    "Can't scrap your last kart"
                }
            } else if zh {
                "按 A 拆解"
            } else {
                "A to scrap"
            };
            ui::text(note, px + 12.0, py + 48.0, 11.5, pal::WHITE, true, Align::Left);
        }
    }

    // -----------------------------------------------------------------
    // License hall
    // -----------------------------------------------------------------

    fn draw_license(&self, c: &Controls) {
        let zh = self.zh();
        ui::rrect(0.0, 0.0, ui::W, ui::H, 0.0, rgba(0x0B1328, 0.42));
        self.slide_in(0.0, 0.0, -50.0, || {
            ui::ribbon(
                if zh { "驾照考场" } else { "LICENSE HALL" },
                20.0,
                14.0,
                rgb(0x16A866),
                18.0,
                self.time_s,
            );
            self.top_right_coins();
        });

        // Tier ladder.
        self.slide_in(0.06, 0.0, -60.0, || {
            let (y, h, w, notch) = (60.0, 38.0, 112.0, 12.0);
            for (i, tier) in LicenseTier::ALL.iter().enumerate() {
                let x = 20.0 + i as f32 * (w + 6.0);
                let got = self.save.license >= *tier;
                let cur = self.save.license == *tier;
                let fill = if got { pal::GOLD } else { rgb(0x2A3555) };
                if cur {
                    let pulse = 0.5 + 0.5 * (self.time_s * 4.0).sin();
                    chevron(
                        x - 3.0,
                        y - 3.0,
                        w + 6.0,
                        h + 6.0,
                        notch,
                        ui::with_alpha(pal::WHITE, 0.5 + 0.5 * pulse),
                    );
                }
                chevron(x + 3.0, y + 3.0, w, h, notch, rgba(0x0B1328, 0.55));
                chevron(x - 1.5, y - 1.5, w + 3.0, h + 3.0, notch, ui::INK);
                chevron(x, y, w, h, notch, fill);
                let fg = if got { ui::INK } else { pal::MUTED };
                ui::text(tier.code(), x + w * 0.5 + 4.0, y + 4.0, 15.0, fg, true, Align::Center);
                ui::text(
                    tier.speed_class().label(),
                    x + w * 0.5 + 4.0,
                    y + 22.0,
                    9.5,
                    fg,
                    true,
                    Align::Center,
                );
            }
        });

        // Exams.
        let vis = 6usize;
        let n = LICENSE_EXAMS.len();
        let start = self.license_sel.saturating_sub(2).min(n.saturating_sub(vis));
        for vi in 0..vis {
            let idx = start + vi;
            if idx >= n {
                break;
            }
            let ex = &LICENSE_EXAMS[idx];
            let passed = self.save.passed_exams.contains(ex.id);
            let locked = ex.locked_by(self.save.license);
            let sel = idx == self.license_sel;
            let y = 112.0 + vi as f32 * 52.0;
            self.slide_in(0.1 + vi as f32 * 0.04, -560.0, 0.0, || {
                let fill = if sel { rgb(0x1F3A8A) } else { rgba(0x16234A, 0.94) };
                let (px, py, pw, ph) = ui::plate(
                    24.0,
                    y,
                    520.0,
                    44.0,
                    Plate::new(fill).focus(self.focus(sel)),
                    self.time_s,
                );
                let col = if passed {
                    pal::EMERALD
                } else if locked.is_some() {
                    pal::MUTED
                } else {
                    pal::AMBER
                };
                unsafe {
                    ffi::DrawCircleV(
                        Vector2 {
                            x: px + 26.0,
                            y: py + ph * 0.5,
                        },
                        16.0,
                        ui::INK,
                    );
                    ffi::DrawCircleV(
                        Vector2 {
                            x: px + 26.0,
                            y: py + ph * 0.5,
                        },
                        14.0,
                        col,
                    );
                }
                let code = ex.tier.code();
                ui::text(
                    code,
                    px + 26.0,
                    py + ph * 0.5 - 6.5,
                    if code.len() > 2 { 9.5 } else { 12.5 },
                    ui::INK,
                    true,
                    Align::Center,
                );
                ui::text(
                    if zh { ex.title_zh } else { ex.title },
                    px + 52.0,
                    py + 5.0,
                    14.0,
                    pal::WHITE,
                    true,
                    Align::Left,
                );
                ui::text(
                    if zh { ex.goal_zh } else { ex.goal },
                    px + 52.0,
                    py + 25.0,
                    10.5,
                    pal::MUTED,
                    true,
                    Align::Left,
                );
                if passed {
                    stamp(px + pw - 40.0, py + ph * 0.5, 17.0, -14.0, zh, 1.0);
                } else if let Some(required) = locked {
                    let label = if zh {
                        format!("需 {} 驾照", required.code())
                    } else {
                        format!("Needs {}", required.code())
                    };
                    ui::text(&label, px + pw - 16.0, py + 15.0, 11.5, pal::CORAL, true, Align::Right);
                } else if sel {
                    let kw = ui::key_cap("A", px + pw - 74.0, py + ph * 0.5, 1.0);
                    ui::text(
                        if zh { "考试" } else { "Go" },
                        px + pw - 70.0 + kw,
                        py + ph * 0.5 - 7.0,
                        12.0,
                        pal::GOLD,
                        true,
                        Align::Left,
                    );
                }
            });
        }
        // Scroll pips.
        for k in 0..n {
            let on = k >= start && k < start + vis;
            let cy = 116.0 + k as f32 * (300.0 / n as f32);
            ui::rrect(
                560.0,
                cy,
                6.0,
                300.0 / n as f32 - 3.0,
                3.0,
                if on { pal::GOLD } else { rgba(0xFFFFFF, 0.2) },
            );
        }

        let action = match (LICENSE_EXAMS[self.license_sel].locked_by(self.save.license), zh) {
            (Some(_), true) => "未解锁",
            (Some(_), false) => "Locked",
            (None, true) => "开始考试",
            (None, false) => "Take exam",
        };
        ui::hint_bar(&[
            (c.label(Button::A), action),
            (c.label(Button::B), if zh { "返回" } else { "Back" }),
        ]);
    }

    // -----------------------------------------------------------------
    // Race HUD
    // -----------------------------------------------------------------

    fn draw_street_readout(&self, sim: &RaceSession) {
        let p = sim.player();
        let place = if self.place_shown > 0 { self.place_shown } else { sim.player_place() };
        let lead = if place == 1 { rgb(0xFFD584) } else { pal::CREAM };
        let lap = p.lap.clamp(1, sim.total_laps);
        ui::race_card(14.0, 15.0, 166.0, 71.0);
        ui::rrect(23.0, 25.0, 3.0, 47.0, 1.0, lead);
        let motion = if sim.motion_fx { 1.0 + 0.21 * (1.0 - ui::ease_out_cubic(self.place_pop_t / 0.35)) } else { 1.0 };
        scaled(43.0, 52.0, motion, || {
            ui::text(&format!("{place}"), 33.0, 23.0, 42.0, lead, true, Align::Left);
        });
        ui::text(&format!("/{}", sim.active_racer_count()), 67.0, 46.0, 14.0, pal::MUTED, true, Align::Left);
        ui::rrect(93.0, 27.0, 1.0, 44.0, 0.0, rgba(0xE6EEFF, 0.22));
        let label = if self.zh() { format!("圈 {lap}/{}", sim.total_laps) } else { format!("LAP {lap}/{}", sim.total_laps) };
        ui::text(&label, 105.0, 26.0, 11.0, pal::MUTED, true, Align::Left);
        ui::text(&format_time_ms((sim.race_time_s * 1000.0) as u32), 105.0, 42.0, 14.0, pal::CREAM, true, Align::Left);
        let cell = 60.0 / sim.total_laps as f32;
        for k in 0..sim.total_laps {
            let color = if k + 1 == lap { lead } else if k < lap { rgb(0x779298) } else { rgb(0x283743) };
            ui::rrect(105.0 + cell * k as f32, 66.0, cell - 3.0, 4.0, 1.0, color);
        }
    }

    fn draw_power_instruments(&self, sim: &RaceSession) {
        let p = sim.player();
        let active = p.nitro_active_t > 0.0;
        let charge = rgb(0x77E6F2);
        let kick = rgb(0xFFD584);
        let speed_color = if active { charge } else if p.mini_boost_t > 0.0 || p.pad_boost_t > 0.0 { kick } else { pal::CREAM };
        let kmh = p.kmh(sim.class).round() as u32;
        let fill = (kmh as f32 / 320.0).clamp(0.0, 1.0);

        ui::race_card(16.0, 398.0, 177.0, 63.0);
        ui::text("N2O", 27.0, 410.0, 14.0, if active { charge } else { pal::CREAM }, true, Align::Left);
        for i in 0..2 {
            let x = 125.0 + i as f32 * 27.0;
            let ready = p.nitro_bottles > i;
            let edge = if ready { charge } else { rgb(0x445C68) };
            ui::rrect(x + 8.0, 408.0, 7.0, 4.0, 1.0, edge);
            ui::rrect(x, 411.0, 23.0, 13.0, 5.0, edge);
            ui::rrect(x + 2.0, 413.0, 19.0, 9.0, 4.0, if ready { rgb(0x2B91A5) } else { rgb(0x14212B) });
            if ready {
                ui::rrect(x + 4.0, 413.0, 14.0, 2.0, 1.0, rgba(0xE9FFFF, 0.82));
            }
        }
        let nitro_fill = if active { p.nitro_active_t / p.stats.nitro_dur_s.max(0.1) } else { p.nitro_gauge };
        ui::seg_bar(27.0, 437.0, 155.0, 11.0, nitro_fill, charge, 0.0, self.time_s);

        ui::race_card(503.0, 390.0, 121.0, 71.0);
        if let Some((kind, elapsed)) = sim.boost_fx {
            let (color, duration, power) = boost_overlay(kind);
            let flash = (1.0 - elapsed / duration).max(0.0) * power;
            if flash > 0.0 {
                ui::rrect(514.0, 392.0, 97.0, 2.0, 1.0, ui::with_alpha(color, flash));
            }
        }
        ui::text(&format!("{kmh:03}"), 514.0, 400.0, 34.0, speed_color, true, Align::Left);
        ui::text("km/h", 612.0, 421.0, 10.0, pal::MUTED, true, Align::Right);
        for i in 0..16 {
            let value = (fill * 16.0 - i as f32).clamp(0.0, 1.0);
            let x = 514.0 + i as f32 * 6.1;
            ui::rrect(x, 443.0, 4.6, 7.0, 0.8, rgb(0x31404D));
            if value > 0.0 {
                let color = if !active && i >= 12 { kick } else { speed_color };
                ui::rrect(x, 443.0, 4.6, 7.0, 0.8, ui::with_alpha(color, value));
            }
        }
    }

    fn draw_drift_instrument(&self, sim: &RaceSession) {
        let p = sim.player();
        let zh = self.zh();
        let yaw = p.slip_angle.to_degrees();
        if p.flight.airborne || p.flight.window>0.0 {
            let open=p.flight.window>0.0;
            let label=match (open,zh){
                (true,true)=>"点油门 · 落地喷",
                (true,false)=>"TAP GAS · LANDING",
                (false,true)=>"腾空 · 松油门",
                (false,false)=>"AIR · RELEASE GAS",
            };
            ui::race_card(236.,373.,168.,41.);
            ui::text(label,320.,379.,12.,if open {pal::GOLD}else{pal::CYAN},true,Align::Center);
            ui::bar(251.,397.,138.,5.,if open{p.flight.window/0.32}else{(p.flight.height/3.2).min(1.)},if open{pal::GOLD}else{pal::CYAN});
            return;
        }
        let mini = p.mini_window > 0.0;
        if !mini && yaw.abs() < 7.0 {
            return;
        }
        let teaching = sim.effective_mode() == RaceMode::StreetRace && p.lap <= 1 && p.drift_time > 0.20;
        let target_band = (19.0..=32.0).contains(&yaw.abs());
        let color = if mini || target_band { rgb(0xFFD584) } else { rgb(0x77E6F2) };
        let label = if mini {
            if zh { "松开再点油门" } else { "RELEASE, THEN TAP GAS" }.to_string()
        } else if teaching && p.drifting {
            if zh { "反打方向回正" } else { "COUNTER-STEER TO EXIT" }.to_string()
        } else if zh {
            format!("侧滑 {:02.0}°", yaw.abs())
        } else {
            format!("SLIP {:02.0}°", yaw.abs())
        };
        ui::race_card(236.0, 373.0, 168.0, 41.0);
        ui::text(&label, 320.0, 379.0, 12.0, color, true, Align::Center);
        ui::rrect(251.0, 397.0, 138.0, 5.0, 2.0, rgb(0x354450));
        if mini {
            ui::rrect(251.0, 397.0, 138.0 * (p.mini_window / 0.42).min(1.0), 5.0, 2.0, color);
        } else {
            for x in [268.0, 355.0] {
                ui::rrect(x, 397.0, 18.0, 5.0, 1.0, rgb(0x705D3C));
            }
            let signed = (-yaw / 38.0).clamp(-1.0, 1.0) * 67.0;
            ui::rrect(320.0 + signed.min(0.0), 397.0, signed.abs(), 5.0, 2.0, color);
            ui::rrect(318.5, 395.0, 3.0, 9.0, 1.0, pal::CREAM);
        }
    }

    fn draw_race_hud(&self, c: &Controls) {
        let Some(sim) = &self.sim else { return };
        let zh = self.zh();
        let p = sim.player();
        let eff = sim.effective_mode();

        if sim.motion_fx && self.pause_sel.is_none() {
            let mut boost = (sim.fov_kick / 13.5).clamp(0.0, 0.82);
            let mut color = if p.nitro_active_t > 0.0 { pal::CYAN } else { rgb(0xFFD584) };
            if let Some(pulse) = self.race_pulse {
                if pulse.contact {
                    ui::draw_contact_edges(pulse.color, pulse.intensity(), sim.impact_side);
                } else {
                    boost = boost.max(pulse.intensity());
                    color = pulse.color;
                }
            }
            ui::draw_speedlines(boost, self.time_s, color);
            if let Some((kind, elapsed)) = sim.boost_fx {
                let (accent, duration, power) = boost_overlay(kind);
                ui::draw_boost_rush(elapsed / duration, power, accent);
            }
        }

        self.draw_name_tags(sim);

        // Top left: place or timer, then lap / time / split plates.
        let mut y = 14.0;
        if eff == RaceMode::StreetRace {
            self.draw_street_readout(sim);
            y = 96.0;
        } else if eff == RaceMode::CheckpointRush {
            let low = sim.rush_timer_s < 6.0;
            let pulse = if low {
                1.0 + 0.08 * (self.time_s * 10.0).sin().abs()
            } else {
                1.0
            };
            scaled(18.0, 30.0, pulse, || {
                ui::text_outline(
                    &format!("{:.1}", sim.rush_timer_s.max(0.0)),
                    18.0,
                    4.0,
                    44.0,
                    if low { pal::CORAL } else { pal::GOLD },
                    Align::Left,
                );
            });
            y = 62.0;
            info_plate(
                18.0,
                y,
                &if zh {
                    format!("卡点门 {}", sim.rush_gates)
                } else {
                    format!("GATES {}", sim.rush_gates)
                },
                pal::EMERALD,
                ui::INK,
            );
            y += 30.0;
        } else {
            if sim.active_racer_count() > 1 {
                let place = if self.place_shown > 0 {
                    self.place_shown
                } else {
                    sim.player_place()
                };
                let suffix = match place {
                    1 => "ST",
                    2 => "ND",
                    3 => "RD",
                    _ => "TH",
                };
                let col = if place == 1 { pal::GOLD } else { pal::WHITE };
                let pop = 1.0 + 0.45 * (1.0 - ui::ease_out_cubic(self.place_pop_t / 0.45));
                let mut w = 0.0;
                scaled(34.0, 30.0, pop, || {
                    w = ui::text_outline(&place.to_string(), 18.0, 0.0, 54.0, col, Align::Left);
                    ui::text_outline(suffix, 22.0 + w, 6.0, 20.0, col, Align::Left);
                });
                ui::text_outline(
                    &format!("/{}", sim.active_racer_count()),
                    24.0 + w,
                    30.0,
                    18.0,
                    pal::WHITE,
                    Align::Left,
                );
                y = 66.0;
            }
            if eff == RaceMode::DriftLab {
                info_plate(
                    18.0,
                    y,
                    if zh { "自由漂移练习场" } else { "FREE DRIFT LAB" },
                    rgb(0x8B5CF6),
                    pal::WHITE,
                );
                y += 30.0;
            } else if eff == RaceMode::CityF1GP && sim.f1_phase == F1Phase::Qualifying {
                info_plate(
                    18.0,
                    y,
                    if zh { "排位飞驰圈" } else { "QUALIFYING LAP" },
                    pal::RED,
                    pal::WHITE,
                );
                y += 30.0;
            } else {
                info_plate(
                    18.0,
                    y,
                    &format!("LAP {}/{}", p.lap.clamp(1, sim.total_laps), sim.total_laps),
                    rgba(0x16234A, 0.95),
                    pal::WHITE,
                );
                y += 30.0;
            }
            if eff != RaceMode::DriftLab {
                info_plate(
                    18.0,
                    y,
                    &format_time_ms((sim.race_time_s * 1000.0) as u32),
                    rgba(0x16234A, 0.95),
                    pal::WHITE,
                );
                y += 30.0;
            }
            if let Some((k, ms, delta, t)) = sim.split {
                let a = (t / 0.25).clamp(0.0, 1.0);
                let (txt, fill) = match delta {
                    Some(d) if d <= 0 => (format!("S{k}  -{:.2}", -d as f32 / 1000.0), pal::EMERALD),
                    Some(d) => (format!("S{k}  +{:.2}", d as f32 / 1000.0), pal::CORAL),
                    None => (format!("S{k}  {:.2}", ms as f32 / 1000.0), rgb(0x1E8FF0)),
                };
                let k2 = ui::ease_out_back(((3.0 - t) / 0.25).clamp(0.0, 1.0));
                unsafe {
                    ffi::rlPushMatrix();
                    ffi::rlTranslatef(-160.0 * (1.0 - k2), 0.0, 0.0);
                }
                info_plate(18.0, y, &txt, ui::with_alpha(fill, a), ui::with_alpha(ui::INK, a));
                unsafe { ffi::rlPopMatrix() };
                y += 30.0;
            }
        }

        // Gaps to the rivals just ahead and behind.
        if eff != RaceMode::CheckpointRush && sim.countdown_t <= 0.0 && sim.active_racer_count() > 1 {
            let (ahead, behind) = neighbours(sim);
            // Under 0.1 s the karts are wheel to wheel; "0.0" would read as a glitch.
            let gap = |label_zh: &str, label_en: &str, name: &str, secs: f32| match (zh, secs < 0.1) {
                (true, true) => format!("{label_zh} {name}  并排"),
                (true, false) => format!("{label_zh} {name}  {secs:.1} 秒"),
                (false, true) => format!("{label_en} {name}  LEVEL"),
                (false, false) => format!("{label_en} {name}  {secs:.1}s"),
            };
            if let Some((name, secs)) = ahead {
                let t = gap("前车", "AHEAD", &name, secs);
                info_plate(18.0, y, &t, rgba(0x16234A, 0.95), pal::GOLD);
                y += 30.0;
            }
            if let Some((name, secs)) = behind {
                let t = gap("后车", "BEHIND", &name, secs);
                info_plate(18.0, y, &t, rgba(0x16234A, 0.95), pal::CORAL);
                y += 30.0;
            }
        }

        // Kart condition plates.
        if p.clunker {
            info_plate(
                18.0,
                y,
                if zh { "报废车 -20%" } else { "CLUNKER -20%" },
                pal::CORAL,
                pal::WHITE,
            );
            y += 30.0;
        } else if p.vehicle_def.passive == "tofu_water_cup" {
            ui::plate(18.0, y, 150.0, 24.0, Plate::new(rgba(0x16234A, 0.95)), self.time_s);
            ui::text(
                if zh { "水杯" } else { "WATER" },
                30.0,
                y + 5.0,
                11.5,
                pal::CYAN,
                true,
                Align::Left,
            );
            ui::seg_bar(72.0, y + 8.0, 84.0, 8.0, p.water_level, pal::SKY, 0.0, self.time_s);
            y += 30.0;
        }
        if eff == RaceMode::CityF1GP {
            let tire_col = if p.tire_wear < 0.35 { pal::CORAL } else { pal::EMERALD };
            ui::plate(18.0, y, 170.0, 54.0, Plate::new(rgba(0x16234A, 0.95)), self.time_s);
            ui::text(
                &if zh {
                    format!("轮胎 {:.0}%  进站 {}/1", p.tire_wear * 100.0, p.pit_stops_done)
                } else {
                    format!("TIRE {:.0}%  PIT {}/1", p.tire_wear * 100.0, p.pit_stops_done)
                },
                30.0,
                y + 5.0,
                11.5,
                tire_col,
                true,
                Align::Left,
            );
            ui::seg_bar(30.0, y + 22.0, 146.0, 8.0, p.tire_wear, tire_col, 0.0, self.time_s);
            let drs = if p.drs_active {
                if zh {
                    "DRS 已打开"
                } else {
                    "DRS OPEN"
                }
            } else if zh {
                "DRS 区内距前车 1 秒自动打开"
            } else {
                "DRS: auto within 1 s"
            };
            ui::text(
                drs,
                30.0,
                y + 35.0,
                10.5,
                if p.drs_active { pal::CYAN } else { pal::MUTED },
                true,
                Align::Left,
            );
        }
        if eff == RaceMode::DriftLab {
            let ty = y + 4.0;
            ui::plate(18.0, ty, 206.0, 82.0, Plate::new(rgba(0x16234A, 0.95)), self.time_s);
            let deg = p.slip_angle.to_degrees().abs();
            ui::text(
                &if zh {
                    format!("侧滑角 {deg:4.1}°")
                } else {
                    format!("SLIP {deg:4.1}°")
                },
                30.0,
                ty + 6.0,
                12.5,
                pal::CYAN,
                true,
                Align::Left,
            );
            let counts = if sim.exam_id == Some("l3_2") {
                let [left, right] = sim.practice_drift_sides.map(u8::from);
                if zh { format!("左漂 {left}/1 · 右漂 {right}/1") } else { format!("Left {left}/1 · Right {right}/1") }
            } else if zh {
                format!(
                    "小喷 {} · 双喷 {} · 断位 {} · 拖漂 {}",
                    p.mini_count, p.double_count, p.cut_count, p.drag_count
                )
            } else {
                format!(
                    "Mini {} · Dbl {} · Cut {} · Drag {}",
                    p.mini_count, p.double_count, p.cut_count, p.drag_count
                )
            };
            ui::text(&counts, 30.0, ty + 26.0, 10.5, pal::WHITE, true, Align::Left);
            let open = p.mini_window > 0.0 || p.double_window > 0.0;
            let hint = if p.mini_window > 0.0 {
                if zh {
                    "松开油门再点：小喷！"
                } else {
                    "Release, tap gas: MINI!"
                }
            } else if p.double_window > 0.0 {
                if zh {
                    "再点一次油门：双喷！"
                } else {
                    "Tap gas again: DOUBLE!"
                }
            } else if p.drifting {
                if zh {
                    "松开漂移，反打回正"
                } else {
                    "Release drift and counter-steer"
                }
            } else if zh {
                "轻点漂移键起漂"
            } else {
                "Tap drift to start sliding"
            };
            ui::text(
                hint,
                30.0,
                ty + 44.0,
                11.0,
                if open { pal::GOLD } else { pal::MUTED },
                true,
                Align::Left,
            );
            ui::seg_bar(
                30.0,
                ty + 64.0,
                182.0,
                7.0,
                (p.mini_window / 0.40).max(p.double_window / 0.85),
                pal::GOLD,
                0.0,
                self.time_s,
            );
        }

        if sim.track.arena.is_none() {
            // Top right: minimap and coins, then the next-turn sign.
            self.draw_minimap(sim);
            ui::coin_chip(626.0, 116.0, &format!("+{}", p.coins_collected), 13.0);
            if let Some((dir, deg, dist)) = next_turn(sim) {
                let hairpin = deg > 140.0;
                let pulse = (self.time_s * 5.0).sin().abs();
                ui::turn_sign(588.0, 190.0, 24.0, dir, hairpin, pulse);
                let label = if hairpin {
                    if zh {
                        "发卡弯".to_string()
                    } else {
                        "HAIRPIN".to_string()
                    }
                } else if zh {
                    format!(
                        "{} {:.0}°",
                        if dir < 0.0 { "左弯" } else { "右弯" },
                        (deg / 15.0).round() * 15.0
                    )
                } else {
                    format!(
                        "{} {:.0}°",
                        if dir < 0.0 { "LEFT" } else { "RIGHT" },
                        (deg / 15.0).round() * 15.0
                    )
                };
                ui::text_shadow(&label, 588.0, 222.0, 13.0, pal::WHITE, true, Align::Center);
                ui::text_shadow(
                    &format!("{:.0} m", dist),
                    588.0,
                    238.0,
                    12.0,
                    pal::GOLD,
                    true,
                    Align::Center,
                );
            }
        } else if let Some(exam) = LICENSE_EXAMS.iter().find(|exam| Some(exam.id) == sim.exam_id) {
            let goal = if zh { exam.goal_zh } else { exam.goal };
            let width = (ui::measure(goal, 10.5, true) + 24.0).max(142.0);
            ui::race_card(626.0 - width, 14.0, width, 46.0);
            ui::text(if zh { "练习目标" } else { "DRILL" }, 638.0 - width, 21.0, 11.0, pal::CYAN, true, Align::Left);
            ui::text(goal, 638.0 - width, 38.0, 10.5, pal::CREAM, true, Align::Left);
        }

        // Centre: countdown, then one message at a time.
        let starting = sim.countdown_t > 0.0;
        let green = !starting && eff != RaceMode::DriftLab && sim.race_time_s < 0.44;
        if starting || green {
            let n = sim.countdown_t.ceil().clamp(0.0, 3.0) as usize;
            let alpha = if green { (1.0 - ui::phase(sim.race_time_s, 0.26, 0.18)).max(0.0) } else { 1.0 };
            let cx = ui::W * 0.5;
            ui::plate(cx - 69.0, 79.0, 138.0, 48.0, Plate::new(rgba(0x14243A, 0.92 * alpha)), self.time_s);
            for i in 0..3 {
                let x = cx - 39.0 + i as f32 * 39.0;
                let lit = green || i + n <= 3;
                let color = if green { pal::EMERALD } else { pal::CORAL };
                ui::rrect(x - 16.0, 87.0, 32.0, 30.0, 8.0, rgba(0x091527, alpha));
                let lamp = if lit { color } else { rgb(0x3C4B60) };
                ui::rrect(x - 12.0, 91.0, 24.0, 22.0, 6.0, ui::with_alpha(lamp, alpha));
                if lit {
                    ui::rrect(x - 8.0, 93.0, 16.0, 4.0, 2.0, rgba(0xFFFFFF, alpha * 0.48));
                }
            }
            let prompt = if green { "GO!" } else if zh { "绿灯时按油门" } else { "HIT GAS ON GREEN" };
            let color = if green { pal::EMERALD } else { pal::WHITE };
            ui::text_outline(
                prompt,
                cx,
                133.0,
                if green { 32.0 } else { 15.0 },
                ui::with_alpha(color, alpha),
                Align::Center,
            );
        } else if let Some((m, t)) = &self.hud_cur {
            if m.big {
                let a = (0.55 + 0.45 * ui::phase(*t, 0.0, 0.085)) * (1.0 - ui::phase(*t, 0.70, 0.25));
                let w = (ui::measure(&m.text, 19.0, true) + 44.0).max(112.0);
                let x = (ui::W - w) * 0.5;
                let y = if sim.motion_fx { 128.0 + 6.0 * (1.0 - ui::ease_out_cubic(*t / 0.15)) } else { 128.0 };
                ui::slant(x, y, w, 36.0, rgba(0x17222B, 0.94 * a), rgba(0x101923, 0.94 * a));
                ui::slant(x + 10.0, y + 3.0, 2.5, 30.0, ui::with_alpha(m.color, a), ui::with_alpha(m.color, a * 0.58));
                ui::rrect(x + 24.0, y + 31.0, (w - 48.0) * (1.0 - ui::phase(*t, 0.07, 0.80)), 1.5, 0.5, ui::with_alpha(m.color, a * 0.84));
                ui::text(&m.text, ui::W * 0.5 + 1.0, y + 7.0, 19.0, ui::with_alpha(pal::CREAM, a), true, Align::Center);
            } else {
                let k = ui::ease_out_back(*t / 0.25);
                let a = 1.0 - ui::phase(*t, 1.35, 0.25);
                let w = ui::measure(&m.text, 13.5, true) + 34.0;
                let x = (ui::W - w) * 0.5 + (1.0 - k) * 300.0;
                ui::plate(
                    x,
                    92.0,
                    w,
                    28.0,
                    Plate::new(ui::with_alpha(rgb(0x16234A), a)),
                    self.time_s,
                );
                ui::slant(
                    x,
                    92.0,
                    6.0,
                    28.0,
                    ui::with_alpha(m.color, a),
                    ui::with_alpha(m.color, a),
                );
                ui::text(
                    &m.text,
                    x + w * 0.5,
                    98.0,
                    13.5,
                    ui::with_alpha(m.color, a),
                    true,
                    Align::Center,
                );
            }
        }

        if !starting && !green {
            self.draw_drift_instrument(sim);
        }
        self.draw_power_instruments(sim);

        if let Some(sel) = self.pause_sel {
            self.draw_pause(c, sel);
        }
    }

    fn draw_pause(&self, c: &Controls, sel: usize) {
        let zh = self.zh();
        ui::rrect(0.0, 0.0, ui::W, ui::H, 0.0, rgba(0x020617, 0.62));
        ui::plate(186.0, 82.0, 268.0, 330.0, Plate::dark(), self.time_s);
        ui::ribbon(
            if zh { "暂停" } else { "PAUSED" },
            170.0,
            62.0,
            pal::RED,
            18.0,
            self.time_s,
        );
        let opts: [String; PAUSE_ITEMS] = [
            if zh {
                "继续比赛".to_string()
            } else {
                "Resume".to_string()
            },
            if zh {
                "重新开始".to_string()
            } else {
                "Restart".to_string()
            },
            if zh {
                format!(
                    "新手单喷辅助：{}",
                    if self.save.novice_boost_assist { "开" } else { "关" }
                )
            } else {
                format!(
                    "Mini-boost assist: {}",
                    if self.save.novice_boost_assist { "ON" } else { "OFF" }
                )
            },
            self.music_label().to_string(),
            if zh {
                format!("震动反馈：{}", if self.save.rumble_on { "开" } else { "关" })
            } else {
                format!("Vibration: {}", if self.save.rumble_on { "ON" } else { "OFF" })
            },
            if zh {
                "语言：简体中文".to_string()
            } else {
                "Language: English".to_string()
            },
            if zh {
                format!("镜头特效：{}", if self.save.motion_fx { "开" } else { "关" })
            } else {
                format!("Camera effects: {}", if self.save.motion_fx { "ON" } else { "OFF" })
            },
            if zh {
                "退出到大厅".to_string()
            } else {
                "Quit to lobby".to_string()
            },
        ];
        for (i, o) in opts.iter().enumerate() {
            let on = i == sel;
            let fill = if i == PAUSE_ITEMS - 1 {
                rgb(0xB91C1C)
            } else if on {
                rgb(0x1E8FF0)
            } else {
                rgb(0x2A3555)
            };
            let (px, py, pw, _) = ui::plate(
                210.0,
                106.0 + i as f32 * 37.0,
                220.0,
                31.0,
                Plate::new(fill).focus(self.focus(on)).dim(!on),
                self.time_s,
            );
            ui::text(o, px + pw * 0.5, py + 7.0, 14.0, pal::WHITE, true, Align::Center);
        }
        ui::hint_bar(&[
            (c.label(Button::A), if zh { "确定" } else { "OK" }),
            (c.label(Button::B), if zh { "继续" } else { "Resume" }),
        ]);
    }

    /// Name plates over rival karts and the PB ghost: name and place, fading
    /// out with distance. Overlapping plates stack upward, nearest lowest.
    fn draw_name_tags(&self, sim: &RaceSession) {
        struct Tag {
            x: f32,
            px: f32,
            py: f32,
            w: f32,
            tw: f32,
            a: f32,
            name: String,
            place: Option<String>,
            stripe: Color,
        }
        let zh = self.zh();
        let mut order: Vec<(usize, f32)> = sim
            .racers
            .iter()
            .enumerate()
            .filter(|(_, r)| r.style != AiStyle::Ghost && !r.eliminated)
            .map(|(i, r)| (i, r.total_progress))
            .collect();
        order.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut seen: Vec<(usize, f32, f32, f32)> = sim
            .racers
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, r)| !r.eliminated)
            .filter_map(|(i, r)| self.r3d.project(r.pos + V3::UP * 2.0).map(|(x, y, d)| (i, x, y, d)))
            .filter(|&(_, x, y, d)| {
                (5.0..85.0).contains(&d) && (-80.0..ui::W + 80.0).contains(&x) && (10.0..ui::H - 40.0).contains(&y)
            })
            .collect();
        seen.sort_by(|a, b| a.3.partial_cmp(&b.3).unwrap_or(std::cmp::Ordering::Equal));
        const SIZE: f32 = 11.0;
        const H: f32 = 19.0;
        let mut tags: Vec<Tag> = Vec::with_capacity(seen.len());
        for (i, x, y, d) in seen {
            let r = &sim.racers[i];
            let ghost = r.style == AiStyle::Ghost;
            let name = match (ghost, zh, r.name.as_str()) {
                (true, true, "PB GHOST") => "PB 幽灵",
                (true, true, _) => "幽灵",
                (true, false, name) => name,
                _ => short_name(&r.name),
            }
            .to_string();
            let place = if ghost {
                None
            } else {
                order.iter().position(|(k, _)| *k == i).map(|p| format!("P{}", p + 1))
            };
            let tw = ui::measure(&name, SIZE, true);
            let pw = place.as_ref().map_or(0.0, |p| ui::measure(p, SIZE, true) + 6.0);
            let w = tw + pw + 24.0;
            let px = x - w * 0.5;
            let mut py = y - H - 7.0;
            // Nearest tags are placed first; later ones move up past any overlap.
            for _ in 0..4 {
                let hit = tags.iter().any(|t| {
                    px < t.px + t.w + 4.0 && t.px < px + w + 4.0 && py < t.py + H + 3.0 && t.py < py + H + 3.0
                });
                if !hit {
                    break;
                }
                py -= H + 5.0;
            }
            let stripe = if ghost {
                pal::CYAN
            } else {
                parse_hex_color(&r.paint_hex)
            };
            tags.push(Tag {
                x,
                px,
                py,
                w,
                tw,
                a: 1.0 - ui::phase(d, 55.0, 30.0),
                name,
                place,
                stripe,
            });
        }
        // A tag under the centre call-out (big trick text or small banner) fades so the call-out stays readable.
        let msg_rect = if sim.countdown_t > 0.0 || sim.race_time_s < 0.44 && sim.active_racer_count() > 1 {
            Some((238.0, 78.0, 402.0, 159.0))
        } else {
            self.hud_cur.as_ref().map(|(m, _)| {
                if m.big {
                    let w = (ui::measure(&m.text, 19.0, true) + 44.0).max(112.0);
                    ((ui::W - w) * 0.5, 126.0, (ui::W + w) * 0.5, 168.0)
                } else {
                    let w = ui::measure(&m.text, 13.5, true) + 34.0;
                    ((ui::W - w) * 0.5, 90.0, (ui::W + w) * 0.5, 122.0)
                }
            })
        };
        for t in tags.iter().rev() {
            let under_msg = msg_rect.is_some_and(|(x0, y0, x1, y1)| {
                t.px < x1 && x0 < t.px + t.w && t.py < y1 && y0 < t.py + H
            });
            let a = if under_msg { t.a * 0.3 } else { t.a };
            let ink = ui::with_alpha(ui::INK, a);
            ui::slant(t.px - 1.5, t.py - 1.5, t.w + 3.0, H + 3.0, ink, ink);
            let bg = ui::with_alpha(rgb(0x16234A), a * 0.95);
            ui::slant(t.px, t.py, t.w, H, bg, bg);
            let stripe = ui::with_alpha(t.stripe, a);
            ui::slant(t.px + 4.0, t.py + 3.0, 5.0, H - 6.0, stripe, stripe);
            ui::text(
                &t.name,
                t.px + 14.0,
                t.py + 3.0,
                SIZE,
                ui::with_alpha(pal::WHITE, a),
                true,
                Align::Left,
            );
            if let Some(p) = &t.place {
                ui::text(
                    p,
                    t.px + 20.0 + t.tw,
                    t.py + 3.0,
                    SIZE,
                    ui::with_alpha(pal::GOLD, a),
                    true,
                    Align::Left,
                );
            }
            let tip_x = t.x.clamp(t.px + 8.0, t.px + t.w - 8.0);
            unsafe {
                ffi::DrawTriangle(
                    Vector2 {
                        x: tip_x - 5.0,
                        y: t.py + H + 1.0,
                    },
                    Vector2 {
                        x: tip_x,
                        y: t.py + H + 7.0,
                    },
                    Vector2 {
                        x: tip_x + 5.0,
                        y: t.py + H + 1.0,
                    },
                    ink,
                );
            }
        }
    }

    /// Feeds music, engine and tyre loops (called every frame).
    fn update_audio(&mut self, dt: f32, c: &Controls) {
        let scene = match self.screen {
            Screen::Race if self.sim.as_ref().is_some_and(|race| race.countdown_t > 0.0) => Scene::Grid,
            Screen::Race => Scene::Race,
            Screen::Result => Scene::Result,
            _ => Scene::Menu,
        };
        let mut mix = EngineMix::default();
        if let (Screen::Race, Some(sim)) = (self.screen, &self.sim) {
            let p = sim.player();
            let top = (sim.class.cruise_mps() * p.stats.speed_mult).max(1.0);
            mix.on = sim.outcome.is_none();
            mix.speed = (p.speed / top).clamp(0.0, 1.6);
            mix.throttle = self.autopilot || c.race_input().throttle;
            mix.final_lap = sim.total_laps > 1 && p.lap == sim.total_laps
                && !matches!(sim.effective_mode(), RaceMode::CheckpointRush | RaceMode::DriftLab);
            let slide = (p.slip_angle.abs() * p.speed.max(0.0) / 18.0).min(1.0);
            mix.squeal = slide;
            mix.wall_scrape = p.wall_sliding;
            mix.boost = if p.nitro_active_t > 0.0 {
                1.0
            } else if p.mini_boost_t > 0.0 || p.pad_boost_t > 0.0 {
                0.55
            } else {
                0.0
            };
            mix.rival = sim
                .racers
                .iter()
                .skip(1)
                .filter(|r| r.style != AiStyle::Ghost && !r.eliminated)
                .map(|r| ((r.pos - p.pos).len(), r.speed / top))
                .filter(|(d, _)| *d < 28.0)
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(d, s)| (1.0 - d / 28.0, s));
        }
        let quiet = self.pause_sel.is_some();
        self.audio.frame(dt, scene, &mix, quiet);
    }

    fn draw_minimap(&self, sim: &RaceSession) {
        let (mx, my, mw, mh) = (520.0, 10.0, 106.0, 98.0);
        ui::race_card(mx, my, mw, mh);

        let Some(index) = self.reg.tracks.iter().position(|t| t.id == sim.track_def.id) else {
            return;
        };
        let Some(route) = &self.track_previews[index] else {
            return;
        };
        let mirror = sim.track_def.mirrored;
        let (cx, cy) = (mx + mw * 0.5, my + mh * 0.5);
        let radius = mh * 0.5 - 14.;
        route.draw(cx, cy, radius, radius, mirror);
        let centre_x = if mirror { -route.center.0 } else { route.center.0 };
        let scale = radius / route.half;
        for r in sim.racers.iter().rev().filter(|r| !r.eliminated) {
            let pt = Vector2 {
                x: cx + (r.pos.x - centre_x) * scale,
                y: cy + (r.pos.z - route.center.1) * scale,
            };
            let col = match r.style {
                AiStyle::Player => pal::GOLD,
                AiStyle::Ghost => pal::CYAN,
                _ => pal::CORAL,
            };
            let rad = if r.id == 0 { 4.6 } else { 3.4 };
            ui::disc(pt, rad + 1.5, ui::INK);
            ui::disc(pt, rad, col);
        }
    }

    // -----------------------------------------------------------------
    // Results
    // -----------------------------------------------------------------

    fn draw_result(&self, c: &Controls) {
        let Some(sim) = &self.sim else { return };
        let Some(out) = &sim.outcome else { return };
        let zh = self.zh();
        let t = self.screen_t;

        ui::rrect(
            0.0,
            0.0,
            ui::W,
            ui::H,
            0.0,
            rgba(0x020617, 0.5 * ui::phase(t, 0.0, 0.3)),
        );
        let won = out.won;
        ui::rays(
            ui::W * 0.5,
            48.0,
            420.0,
            18,
            self.time_s * 0.15,
            rgba(if won { 0xFFE680 } else { 0x9CC8FF }, 0.22),
        );

        // Headline drops in.
        let head = if zh { &out.headline_zh } else { &out.headline };
        let drop = ui::ease_out_back(ui::phase(t, 0.05, 0.5));
        let hw = ui::measure(head, 20.0, true) + 44.0;
        let hy = -60.0 + 76.0 * drop;
        ui::plate(
            (ui::W - hw) * 0.5,
            hy,
            hw,
            38.0,
            Plate::new(if won { pal::GOLD } else { rgb(0x1E8FF0) }),
            self.time_s,
        );
        ui::text_shadow(
            head,
            ui::W * 0.5,
            hy + 8.0,
            20.0,
            if won { ui::INK } else { pal::WHITE },
            true,
            Align::Center,
        );

        if let Some((tier, bonus)) = out.license_promoted {
            self.draw_license_card(tier, bonus, t);
        } else {
            // Time and coins.
            self.slide_in(0.2, -400.0, 0.0, || {
                let (x, y) = (40.0, 76.0);
                ui::plate(x, y, 250.0, 128.0, Plate::dark(), self.time_s);
                if out.total_racers > 1 {
                    let suffix = match out.place {
                        1 => "ST",
                        2 => "ND",
                        3 => "RD",
                        _ => "TH",
                    };
                    let col = if out.place == 1 { pal::GOLD } else { pal::WHITE };
                    let w = ui::text_outline(&out.place.to_string(), x + 18.0, y + 6.0, 50.0, col, Align::Left);
                    ui::text_outline(suffix, x + 22.0 + w, y + 12.0, 18.0, col, Align::Left);
                }
                let tx = if out.total_racers > 1 { x + 110.0 } else { x + 18.0 };
                ui::text(
                    if zh { "完赛用时" } else { "TIME" },
                    tx,
                    y + 14.0,
                    11.5,
                    pal::MUTED,
                    true,
                    Align::Left,
                );
                ui::text(
                    &format_time_ms(out.time_ms),
                    tx,
                    y + 32.0,
                    20.0,
                    pal::WHITE,
                    true,
                    Align::Left,
                );
                let roll = ui::ease_out_cubic(ui::phase(t, 0.45, 0.9));
                let shown = (out.coins_earned as f32 * roll).round() as u32;
                ui::coin(x + 30.0, y + 94.0, 10.0);
                ui::text(
                    &format!("+{}", fmt_coins(shown)),
                    x + 48.0,
                    y + 82.0,
                    22.0,
                    pal::GOLD,
                    true,
                    Align::Left,
                );
                if out.new_pb {
                    ui::plate(x + 150.0, y + 84.0, 84.0, 24.0, Plate::new(pal::EMERALD), self.time_s);
                    ui::text(
                        if zh { "新纪录！" } else { "NEW PB!" },
                        x + 192.0,
                        y + 89.0,
                        12.0,
                        ui::INK,
                        true,
                        Align::Center,
                    );
                } else if let Some(best_lap_ms) = sim.best_lap_ms {
                    ui::text(
                        if zh { "最快圈" } else { "BEST LAP" },
                        x + 134.0,
                        y + 75.0,
                        10.5,
                        pal::MUTED,
                        true,
                        Align::Left,
                    );
                    ui::text(
                        &format_time_ms(best_lap_ms),
                        x + 134.0,
                        y + 91.0,
                        16.0,
                        pal::CYAN,
                        true,
                        Align::Left,
                    );
                }
            });

            // Stickers.
            let mut sy = 216.0;
            let mut sticker = |text: &str, fill: Color, fg: Color, delay: f32| {
                let w = ui::measure(text, 12.0, true) + 30.0;
                let yy = sy;
                self.slide_in(delay, -420.0, 0.0, || {
                    ui::plate(40.0, yy, w.min(270.0), 28.0, Plate::new(fill), self.time_s);
                    ui::text(text, 55.0, yy + 7.0, 12.0, fg, true, Align::Left);
                });
                sy += 36.0;
            };
            if out.ofo_refund_unlocked {
                sticker(
                    if zh {
                        "成就：199 押金终于退回来了！"
                    } else {
                        "Trophy: the 199 deposit is back!"
                    },
                    pal::EMERALD,
                    ui::INK,
                    0.35,
                );
            }
            if out.just_clunked {
                let kart = self.save.active_kart();
                let vdef = self.reg.vehicle(&kart.vehicle_id);
                sticker(
                    if zh {
                        "爱车跑满寿命，变成报废车了！"
                    } else {
                        "Your kart just became a clunker!"
                    },
                    pal::CORAL,
                    pal::WHITE,
                    0.4,
                );
                sticker(
                    if zh { &vdef.clunker_gag_zh } else { &vdef.clunker_gag },
                    rgb(0x7F1D1D),
                    pal::CREAM,
                    0.45,
                );
            }
            if out.medal > 0 {
                let (name, col) = match out.medal {
                    3 => (if zh { "金牌" } else { "GOLD" }, pal::GOLD),
                    2 => (if zh { "银牌" } else { "SILVER" }, rgb(0xC0C8D4)),
                    _ => (if zh { "铜牌" } else { "BRONZE" }, rgb(0xCD7F32)),
                };
                sticker(name, col, ui::INK, 0.5);
            }

            // Standings / tour table / technique count.
            self.slide_in(0.25, 400.0, 0.0, || {
                let (x, y, w) = (330.0, 76.0, 270.0);
                if !out.tour_points_table.is_empty() {
                    ui::text_shadow(
                        if zh { "巡回赛积分" } else { "TOUR POINTS" },
                        x + 6.0,
                        y,
                        14.0,
                        pal::GOLD,
                        true,
                        Align::Left,
                    );
                    for (rank, (nm, pts)) in out.tour_points_table.iter().enumerate() {
                        let you = nm == "YOU";
                        let yy = y + 24.0 + rank as f32 * 40.0;
                        ui::plate(
                            x,
                            yy,
                            w,
                            32.0,
                            Plate::new(if you { rgb(0x1E8FF0) } else { rgba(0x16234A, 0.94) }),
                            self.time_s,
                        );
                        ui::text(
                            &format!("{}", rank + 1),
                            x + 18.0,
                            yy + 7.0,
                            15.0,
                            pal::GOLD,
                            true,
                            Align::Center,
                        );
                        ui::text(
                            if you && zh { "你" } else { nm },
                            x + 40.0,
                            yy + 8.0,
                            13.0,
                            pal::WHITE,
                            true,
                            Align::Left,
                        );
                        ui::text(
                            &format!("{pts}"),
                            x + w - 14.0,
                            yy + 7.0,
                            15.0,
                            pal::WHITE,
                            true,
                            Align::Right,
                        );
                    }
                    if let (Some(cup), Some(result)) = (&sim.tour, &out.cup_result) {
                        let row = result.results.last().unwrap();
                        let earned = row.points(0);
                        let station = if zh {
                            format!(
                                "{} · 第 {}/{} 站 · +{earned} 分",
                                cup.cup.name_zh,
                                result.next,
                                cup.cup.rounds.len()
                            )
                        } else {
                            format!(
                                "{} · {}/{} · +{earned} pts",
                                cup.cup.name,
                                result.next,
                                cup.cup.rounds.len()
                            )
                        };
                        ui::text_shadow(&station, x + 4., y + 192., 13., pal::WHITE, true, Align::Left);
                        if let (Some(driver), Some(ms)) = (row.fastest, row.fastest_ms) {
                            let best = format!(
                                "{} +1 · {} · {}",
                                if zh { "最快圈" } else { "Fast lap" },
                                sim.racers[driver].name,
                                format_time_ms(ms)
                            );
                            ui::text_shadow(&best, x + 4., y + 215., 11., pal::CYAN, true, Align::Left);
                        }
                        let message = if TourState::won(result) {
                            let paint = if cup.cup.paint.is_some() {
                                if zh && cup.cup.id == "east" {
                                    " + 东方涂装"
                                } else if zh {
                                    " + 涂装"
                                } else {
                                    " + paint"
                                }
                            } else {
                                ""
                            };
                            format!(
                                "{} +{}{paint}",
                                if zh { "总冠军" } else { "Champion" },
                                fmt_coins(cup.cup.champion_coins)
                            )
                        } else if let Some(round) = cup.cup.rounds.get(result.next) {
                            let t = self.reg.track(&round.track);
                            if zh {
                                format!("下一站 · {}", t.name_zh)
                            } else {
                                format!("Next · {}", t.name)
                            }
                        } else {
                            let place = result.standings().iter().position(|i| *i == 0).unwrap() + 1;
                            if zh {
                                format!("总排名第 {place} 名")
                            } else {
                                format!("P{place} overall")
                            }
                        };
                        ui::text_shadow(&message, x + 4., y + 242., 12., pal::GOLD, true, Align::Left);
                    }
                } else if out.total_racers > 1 {
                    ui::text_shadow(
                        if zh { "名次" } else { "STANDINGS" },
                        x + 6.0,
                        y,
                        14.0,
                        pal::GOLD,
                        true,
                        Align::Left,
                    );
                    for (rank, nm) in standings(sim, out.place).iter().enumerate() {
                        let you = nm == "YOU";
                        let yy = y + 24.0 + rank as f32 * 40.0;
                        let medal = [pal::GOLD, rgb(0xC0C8D4), rgb(0xCD7F32)];
                        ui::plate(
                            x,
                            yy,
                            w,
                            32.0,
                            Plate::new(if you { rgb(0x1E8FF0) } else { rgba(0x16234A, 0.94) }),
                            self.time_s,
                        );
                        unsafe {
                            ffi::DrawCircleV(
                                Vector2 {
                                    x: x + 18.0,
                                    y: yy + 16.0,
                                },
                                12.0,
                                ui::INK,
                            );
                            ffi::DrawCircleV(
                                Vector2 {
                                    x: x + 18.0,
                                    y: yy + 16.0,
                                },
                                10.0,
                                *medal.get(rank).unwrap_or(&rgb(0x2A3555)),
                            );
                        }
                        ui::text(
                            &format!("{}", rank + 1),
                            x + 18.0,
                            yy + 9.0,
                            12.0,
                            ui::INK,
                            true,
                            Align::Center,
                        );
                        ui::text(
                            if you && zh { "你" } else { nm },
                            x + 40.0,
                            yy + 8.0,
                            13.0,
                            pal::WHITE,
                            true,
                            Align::Left,
                        );
                    }
                } else {
                    let p = sim.player();
                    ui::text_shadow(
                        if zh { "本场技巧" } else { "TECHNIQUES" },
                        x + 6.0,
                        y,
                        14.0,
                        pal::GOLD,
                        true,
                        Align::Left,
                    );
                    let rows = [
                        (if zh { "小喷" } else { "Mini boost" }, p.mini_count),
                        (if zh { "双喷" } else { "Double boost" }, p.double_count),
                        (if zh { "断位" } else { "Cut drift" }, p.cut_count),
                        (if zh { "拖漂" } else { "Drag drift" }, p.drag_count),
                    ];
                    for (k, (nm, n)) in rows.iter().enumerate() {
                        let yy = y + 24.0 + k as f32 * 40.0;
                        ui::plate(x, yy, w, 32.0, Plate::new(rgba(0x16234A, 0.94)), self.time_s);
                        ui::text(nm, x + 16.0, yy + 8.0, 13.0, pal::WHITE, true, Align::Left);
                        ui::text(
                            &format!("×{n}"),
                            x + w - 14.0,
                            yy + 7.0,
                            15.0,
                            pal::GOLD,
                            true,
                            Align::Right,
                        );
                    }
                }
            });
        }

        // Buttons.
        let btn0 = if out.tour_round_done && !out.tour_finished {
            if zh {
                "下一站"
            } else {
                "Next round"
            }
        } else if zh {
            "再来一局"
        } else {
            "Race again"
        };
        let btns = [
            (btn0, pal::RED),
            (if zh { "去车库" } else { "Garage" }, rgb(0xF59E0B)),
            (if zh { "回大厅" } else { "Lobby" }, rgb(0x1E8FF0)),
        ];
        for (i, (b, col)) in btns.iter().enumerate() {
            let sel = i == self.result_sel;
            self.slide_in(0.5 + i as f32 * 0.06, 0.0, 140.0, || {
                let (px, py, pw, _) = ui::plate(
                    44.0 + i as f32 * 190.0,
                    386.0,
                    168.0,
                    40.0,
                    Plate::new(*col).focus(self.focus(sel)).dim(!sel),
                    self.time_s,
                );
                ui::text_shadow(b, px + pw * 0.5, py + 11.0, 15.0, pal::WHITE, true, Align::Center);
            });
        }
        ui::hint_bar(&[(c.label(Button::A), if zh { "确定" } else { "OK" })]);
    }

    /// Licence card flying in, then the PASSED stamp slamming onto it.
    fn draw_license_card(&self, tier: LicenseTier, bonus: u32, t: f32) {
        let zh = self.zh();
        let k = ui::ease_out_back(ui::phase(t, 0.15, 0.55));
        let shake = if t > STAMP_T && t < STAMP_T + 0.25 {
            ((t - STAMP_T) * 60.0).sin() * 5.0 * (1.0 - (t - STAMP_T) / 0.25)
        } else {
            0.0
        };
        let (cx, cy) = (ui::W * 0.5 + shake, 200.0 + (1.0 - k) * 380.0);
        let (w, h) = (400.0, 224.0);
        unsafe {
            ffi::rlPushMatrix();
            ffi::rlTranslatef(cx, cy, 0.0);
            ffi::rlRotatef(-3.0 + (1.0 - k) * 12.0, 0.0, 0.0, 1.0);
            ffi::rlTranslatef(-w * 0.5, -h * 0.5, 0.0);
        }
        ui::rrect(8.0, 8.0, w, h, 14.0, ui::INK);
        ui::rrect(-3.0, -3.0, w + 6.0, h + 6.0, 16.0, ui::INK);
        ui::rrect(0.0, 0.0, w, h, 13.0, pal::CREAM);
        ui::rrect(0.0, 0.0, w, 28.0, 13.0, ui::INK);
        ui::rrect(0.0, 14.0, w, 14.0, 0.0, ui::INK);
        ui::text("CITYCART LICENSE BUREAU", 14.0, 7.0, 12.0, pal::GOLD, true, Align::Left);
        ui::text(
            &format!("NO. 0199-{}", tier.code()),
            w - 14.0,
            7.0,
            12.0,
            pal::GOLD,
            true,
            Align::Right,
        );
        // Photo: helmet.
        ui::rrect(16.0, 42.0, 100.0, 120.0, 6.0, ui::INK);
        ui::rrect(19.0, 45.0, 94.0, 114.0, 5.0, rgb(0xCDEBFF));
        // Shoulders: a rounded block that stays inside the photo frame.
        ui::rrect(26.0, 122.0, 80.0, 40.0, 18.0, ui::INK);
        ui::rrect(29.0, 125.0, 74.0, 34.0, 15.0, rgb(0x2B6CE5));
        ui::rrect(19.0, 156.0, 94.0, 6.0, 0.0, rgb(0xCDEBFF));
        ui::rrect(16.0, 159.0, 100.0, 3.0, 0.0, ui::INK);
        unsafe {
            ffi::DrawCircleV(Vector2 { x: 66.0, y: 96.0 }, 35.0, ui::INK);
            ffi::DrawCircleV(Vector2 { x: 66.0, y: 96.0 }, 32.0, pal::WHITE);
        }
        ui::rrect(62.0, 62.0, 8.0, 26.0, 3.0, pal::RED);
        ui::rrect(36.0, 92.0, 60.0, 20.0, 10.0, ui::INK);
        ui::rrect(39.0, 95.0, 54.0, 14.0, 7.0, rgb(0x1F2A44));
        ui::rrect(45.0, 97.0, 18.0, 4.0, 2.0, rgba(0x9AD8FF, 0.7));
        // Body.
        ui::text(tier.name(zh), 132.0, 42.0, 17.0, ui::INK, true, Align::Left);
        ui::text_outline(tier.code(), 132.0, 66.0, 42.0, pal::GOLD, Align::Left);
        ui::text(
            tier.speed_class().label(),
            214.0,
            80.0,
            12.0,
            rgb(0x2B6CE5),
            true,
            Align::Left,
        );
        let passed: Vec<_> = LICENSE_EXAMS.iter().filter(|e| e.tier == tier).collect();
        for (i, e) in passed.iter().enumerate() {
            let yy = 128.0 + i as f32 * 22.0;
            ui::rrect(132.0, yy - 3.0, 150.0, 1.0, 0.0, rgba(0x131D36, 0.25));
            ui::text("✓", 134.0, yy, 11.5, rgb(0x16A34A), true, Align::Left);
            ui::text(
                if zh { e.title_zh } else { e.title },
                148.0,
                yy,
                11.5,
                ui::INK,
                true,
                Align::Left,
            );
        }
        if t >= STAMP_T {
            let s = 1.0 + 1.9 * (1.0 - ui::ease_out_cubic((t - STAMP_T) / 0.18));
            let a = ui::phase(t, STAMP_T, 0.08);
            stamp(w - 70.0, h - 62.0, 52.0 * s, -16.0, zh, a);
        }
        unsafe { ffi::rlPopMatrix() };

        // Bonus roll and unlocks under the card.
        let roll = ui::ease_out_cubic(ui::phase(t, STAMP_T + 0.2, 0.7));
        let txt = format!("+{}", fmt_coins((bonus as f32 * roll).round() as u32));
        let label = if zh { "奖金" } else { "BONUS" };
        let w2 = ui::measure(label, 13.0, true) + ui::measure(&txt, 22.0, true) + 64.0;
        let x2 = (ui::W - w2) * 0.5;
        if t > STAMP_T + 0.1 {
            ui::plate(x2, 326.0, w2, 36.0, Plate::dark(), self.time_s);
            ui::text(label, x2 + 14.0, 336.0, 13.0, pal::WHITE, true, Align::Left);
            let lx = x2 + 24.0 + ui::measure(label, 13.0, true);
            ui::coin(lx + 8.0, 344.0, 8.0);
            ui::text(&txt, lx + 22.0, 332.0, 22.0, pal::GOLD, true, Align::Left);
        }
    }
}

// ---------------------------------------------------------------------------
// Free helpers
// ---------------------------------------------------------------------------

/// Small slanted label plate on the HUD.
fn info_plate(x: f32, y: f32, text: &str, fill: Color, fg: Color) {
    let w = ui::measure(text, 13.0, true) + 26.0;
    ui::slant(x + 3.0, y + 3.0, w, 24.0, rgba(0x0B1328, 0.5), rgba(0x0B1328, 0.5));
    ui::slant(
        x - 2.0,
        y - 2.0,
        w + 4.0,
        28.0,
        ui::with_alpha(ui::INK, fill.a as f32 / 255.0),
        ui::with_alpha(ui::INK, fill.a as f32 / 255.0),
    );
    ui::slant(x, y, w, 24.0, fill, fill);
    ui::text(text, x + 13.0, y + 5.0, 13.0, fg, true, Align::Left);
}

/// A racer's short name: "MAX · 狂飙" → "MAX".
fn short_name(name: &str) -> &str {
    name.split(" · ").next().unwrap_or(name)
}

/// Closest rival ahead and behind the player: (short name, gap in seconds).
fn neighbours(sim: &RaceSession) -> (Option<(String, f32)>, Option<(String, f32)>) {
    let p = sim.player();
    let v = p.speed.max(12.0);
    let mut ahead: Option<(&str, f32)> = None;
    let mut behind: Option<(&str, f32)> = None;
    for r in sim.racers.iter().skip(1) {
        if r.style == AiStyle::Ghost || r.eliminated {
            continue;
        }
        let d = r.total_progress - p.total_progress;
        if d >= 0.0 {
            if ahead.is_none_or(|(_, a)| d < a) {
                ahead = Some((short_name(&r.name), d));
            }
        } else if behind.is_none_or(|(_, b)| -d < b) {
            behind = Some((short_name(&r.name), -d));
        }
    }
    let secs = |o: Option<(&str, f32)>| o.map(|(n, d)| (n.to_string(), d / v));
    (secs(ahead), secs(behind))
}

/// Runs `f` scaled by `s` about (cx, cy).
fn scaled(cx: f32, cy: f32, s: f32, f: impl FnOnce()) {
    unsafe {
        ffi::rlPushMatrix();
        ffi::rlTranslatef(cx, cy, 0.0);
        ffi::rlScalef(s, s, 1.0);
        ffi::rlTranslatef(-cx, -cy, 0.0);
    }
    f();
    unsafe { ffi::rlPopMatrix() };
}

/// Readable at 42 px: the same hair silhouettes and accessories as each racer.
fn driver_portrait(index: usize, x: f32, y: f32, accent: Color) {
    let pt = |dx: f32, dy: f32| Vector2 { x: x + dx, y: y + dy };
    let dot = |dx, dy, r, color| unsafe { ffi::DrawCircleV(pt(dx, dy), r, color) };
    let line = |x1, y1, x2, y2, width, color| unsafe { ffi::DrawLineEx(pt(x1, y1), pt(x2, y2), width, color) };
    let lock = |dx, top, half, tip_x, tip_y, color| unsafe {
        ffi::DrawTriangle(pt(dx - half, top), pt(tip_x, tip_y), pt(dx + half, top), color);
    };
    let hair = [rgb(0xF87529), rgb(0x39C5A2), rgb(0xFA7FA4), rgb(0x233662)][index];
    let suit = [rgb(0x18C0C8), pal::GOLD, rgb(0xB499FF), rgb(0xFF5355)][index];
    let iris = [rgb(0x317ED9), rgb(0x3AA49C), rgb(0x9660CE), rgb(0xE59A28)][index];
    dot(0.0, 0.0, 22.0, ui::INK);
    dot(0.0, 0.0, 20.0, ui::lighten(accent, 0.60));
    if index == 1 {
        for side in [-1.0, 1.0] {
            dot(side * 12.5, -10.0, 6.0, hair);
        }
    } else if index == 2 {
        ui::rrect(x + 10.0, y - 12.0, 8.0, 22.0, 4.0, ui::darken(hair, 0.14));
    }
    ui::rrect(x - 8.5, y + 10.0, 17.0, 8.0, 4.0, suit);
    dot(0.0, -1.5, 15.5, hair);
    ui::rrect(x - 12.5, y - 9.0, 25.0, 23.0, 11.0, rgb(0xFFDCBB));
    match index {
        0 => {
            ui::rrect(x - 13.5, y - 9.0, 27.0, 7.0, 3.0, rgb(0x2358BB));
            for dx in [-9.0, -3.0, 3.0, 9.0] {
                lock(dx, -12.0, 5.0, dx - 5.0, -4.0, hair);
            }
            line(-5.0, -12.0, 6.0, -15.0, 2.4, pal::GOLD);
        }
        1 => {
            for dx in [-8.0, 0.0, 8.0] {
                dot(dx, -8.5, 6.0, hair);
            }
            line(-5.0, -19.0, 0.0, -15.0, 3.0, rgb(0x83BB37));
            line(0.0, -15.0, 4.0, -19.0, 3.0, rgb(0xA5DC3E));
            line(9.0, -9.0, 9.0, -2.0, 2.0, pal::GOLD);
            line(5.5, -5.5, 12.5, -5.5, 2.0, pal::GOLD);
        }
        2 => {
            lock(-4.0, -11.0, 10.0, -12.0, 2.0, hair);
            lock(4.0, -11.0, 10.0, -9.0, -1.0, hair);
            lock(10.0, -10.0, 6.0, 13.0, 2.0, hair);
            dot(9.0, -8.0, 2.0, pal::WHITE);
            dot(11.5, -4.5, 1.6, pal::WHITE);
        }
        _ => {
            for dx in [-10.0, -4.0, 2.0, 8.0] {
                lock(dx, -11.0, 6.0, dx + 4.0, if dx < 0.0 { -1.0 } else { 1.0 }, hair);
            }
            lock(-5.0, -13.0, 2.5, 2.0, -2.0, pal::CYAN);
        }
    }
    for side in [-1.0, 1.0] {
        let eye = side * 5.5;
        dot(eye, 4.0, 2.8, ui::INK);
        dot(eye, 5.0, 1.7, iris);
        dot(eye - 0.7, 3.0, 0.95, pal::WHITE);
        dot(side * 9.0, 7.5, 1.6, rgb(0xFF988C));
        line(side * 2.0, 8.5, 0.0, 9.7, 1.1, rgb(0x963E47));
    }
}

/// A filled ◀ or ▶ with an ink rim.
fn arrow(cx: f32, cy: f32, dir: f32, col: Color) {
    let tri = |r: f32, c: Color| {
        let a = Vector2 {
            x: cx - dir * r * 0.6,
            y: cy - r,
        };
        let b = Vector2 {
            x: cx - dir * r * 0.6,
            y: cy + r,
        };
        let tip = Vector2 {
            x: cx + dir * r * 0.8,
            y: cy,
        };
        unsafe {
            if dir > 0.0 {
                ffi::DrawTriangle(a, b, tip, c);
            } else {
                ffi::DrawTriangle(a, tip, b, c);
            }
        }
    };
    tri(11.0, ui::INK);
    tri(8.0, col);
}

/// Arrow-shaped ladder step pointing right.
fn chevron(x: f32, y: f32, w: f32, h: f32, notch: f32, col: Color) {
    let v = |a: f32, b: f32| Vector2 { x: a, y: b };
    let mid = y + h * 0.5;
    ui::quad(v(x, y), v(x + w, y), v(x + w + notch, mid), v(x + notch, mid), col, col);
    ui::quad(
        v(x + notch, mid),
        v(x + w + notch, mid),
        v(x + w, y + h),
        v(x, y + h),
        col,
        col,
    );
}

/// Red rubber "合格 / PASSED" stamp, `r` its radius, rotated `deg`.
fn stamp(cx: f32, cy: f32, r: f32, deg: f32, zh: bool, alpha: f32) {
    let red = ui::with_alpha(rgb(0xE11D2E), alpha * 0.92);
    unsafe {
        ffi::rlPushMatrix();
        ffi::rlTranslatef(cx, cy, 0.0);
        ffi::rlRotatef(deg, 0.0, 0.0, 1.0);
        let c = Vector2 { x: 0.0, y: 0.0 };
        ffi::DrawRing(c, r - r * 0.12, r, 0.0, 360.0, 36, red);
        ffi::DrawRing(c, r * 0.74, r * 0.8, 0.0, 360.0, 36, red);
    }
    let big = if zh { "合格" } else { "OK" };
    ui::text(big, 0.0, -r * 0.42, r * 0.5, red, true, Align::Center);
    ui::text("PASSED", 0.0, r * 0.14, r * 0.22, red, true, Align::Center);
    unsafe { ffi::rlPopMatrix() };
}

/// Draws `s` wrapped to `max_w`, at most two lines.
fn draw_wrapped(s: &str, x: f32, y: f32, max_w: f32, size: f32, col: Color) {
    if ui::measure(s, size, true) <= max_w {
        ui::text(s, x, y, size, col, true, Align::Left);
        return;
    }
    let chars: Vec<char> = s.chars().collect();
    let mut cut = chars.len();
    while cut > 1 && ui::measure(&chars[..cut].iter().collect::<String>(), size, true) > max_w {
        cut -= 1;
    }
    let first: String = chars[..cut].iter().collect();
    let rest: String = chars[cut..].iter().collect();
    ui::text(&first, x, y, size, col, true, Align::Left);
    ui::text(rest.trim_start(), x, y + size + 4.0, size, col, true, Align::Left);
}

/// Racer names in finishing order, with the player at `place`.
fn standings(sim: &RaceSession, place: usize) -> Vec<String> {
    let mut others: Vec<_> = sim
        .racers
        .iter()
        .filter(|r| r.style != AiStyle::Ghost && r.id != 0)
        .collect();
    others.sort_by(|a, b| {
        (a.eliminated as u8).cmp(&(b.eliminated as u8)).then(
            b.total_progress
                .partial_cmp(&a.total_progress)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    let mut names: Vec<String> = others.iter().map(|r| r.name.clone()).collect();
    names.insert((place.max(1) - 1).min(names.len()), "YOU".into());
    names.truncate(4);
    names
}

/// Next real corner ahead of the player: (direction -1 left / 1 right,
/// angle in degrees, distance in metres), if one starts within 150 m.
pub fn next_turn(sim: &RaceSession) -> Option<(f32, f32, f32)> {
    let tr = &sim.track;
    let n = tr.segs.len();
    if n < 16 {
        return None;
    }
    let step = tr.seg_step.max(0.25);
    let i0 = ((sim.player().s / step).floor() as usize) % n;
    let k = ((10.0 / step).round() as usize).max(1);
    let seg = |i: usize| &tr.segs[i % n];
    // Signed turn between two segments: positive is to the driver's right.
    let turn = |a: usize, b: usize| {
        let fa = seg(a).fwd;
        let fb = seg(b).fwd;
        let right = fa.cross(V3::UP);
        let ang = fa.dot(fb).clamp(-1.0, 1.0).acos();
        if right.dot(fb) >= 0.0 {
            ang
        } else {
            -ang
        }
    };
    let look = (150.0 / step) as usize;
    let mut j = 0;
    while j < look {
        let d = turn(i0 + j, i0 + j + k);
        if d.abs() > 0.14 {
            let sign = d.signum();
            let mut m = j;
            let mut total = 0.0;
            let limit = j + (160.0 / step) as usize;
            while m < limit {
                let dd = turn(i0 + m, i0 + m + k);
                if dd.abs() < 0.05 || dd.signum() != sign {
                    break;
                }
                total += turn(i0 + m, i0 + m + 1);
                m += 1;
            }
            let deg = total.to_degrees().abs();
            if deg >= 35.0 {
                return Some((sign, deg, j as f32 * step));
            }
            j = m + 1;
            continue;
        }
        j += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coins_are_grouped_by_thousands() {
        assert_eq!(fmt_coins(0), "0");
        assert_eq!(fmt_coins(999), "999");
        assert_eq!(fmt_coins(3480), "3,480");
        assert_eq!(fmt_coins(1_234_567), "1,234,567");
    }

    #[test]
    fn bund_has_corners_ahead_from_the_grid() {
        let reg = Registry::load().unwrap();
        let save = SaveData::fresh(&reg);
        let sim = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
        let mut found = 0;
        let mut s = sim;
        for i in 0..40 {
            s.racers[0].s = (i as f32 * 0.025) * s.track.total_len;
            if next_turn(&s).is_some() {
                found += 1;
            }
        }
        assert!(found > 10, "turn signs should appear along the Bund ({found}/40)");
    }
}

#[cfg(test)]
mod route_map_tests {
    use super::*;

    #[test]
    fn cached_outline_closes_the_loop_and_keeps_the_middle_transparent() {
        let image = RouteMap::raster(&[(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]);
        let center = image.len() / 2 + RouteMap::SIZE / 2;
        assert_eq!(image[center - RouteMap::R as usize / 2], [229, 231, 235, 255]);
        assert_eq!(image[center][3], 0);
        assert_eq!(image[0][3], 0);
    }
}
