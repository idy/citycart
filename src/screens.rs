//! Application state machine and all 640×480 logical UI screens:
//! Title Hub, Mode & Track Selector, 3D Garage & Tuning Workshop,
//! 5-Tier License Hall, In-Race PopKart/F1 HUD, Pause Overlay, and Result Screen.

use crate::audio::AudioBank;
use crate::economy::{
    LicenseTier, RaceMode, SaveData, UpgradeSlot, FLAME_COST, FLAME_PALETTE, PAINT_COST,
    PAINT_PALETTE, UPGRADE_COSTS,
};
use crate::input::{Button, Controls};
use crate::m3::{parse_hex_color, rgb, rgba};
use crate::registry::Registry;
use crate::render3d::Renderer3D;
use crate::sim::{format_time_ms, F1Phase, RaceSession, TourState, LICENSE_EXAMS, SIM_DT};
use crate::ui::{self, pal, Align};
use raylib_sys::{self as ffi, Color};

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

pub struct App {
    pub reg: Registry,
    pub save: SaveData,
    pub audio: AudioBank,
    pub r3d: Renderer3D,
    pub screen: Screen,
    pub time_s: f32,
    pub orbit_yaw: f32,
    pub sim_accum: f32,
    pub autopilot: bool,

    // Menu cursors
    pub title_sel: usize,
    pub mode_sel: usize,
    pub track_sel: usize,
    pub garage_tab: usize, // 0=Fleet/Shop, 1=Upgrades, 2=Paint/Flame
    pub garage_row: usize,
    pub license_sel: usize,
    pub pause_sel: Option<usize>,
    pub result_sel: usize,
    pub toast: Option<(String, f32)>,

    // Active race
    pub sim: Option<RaceSession>,
}

impl App {
    pub fn new(reg: Registry, save: SaveData, audio: AudioBank, r3d: Renderer3D) -> Self {
        Self {
            reg,
            save,
            audio,
            r3d,
            screen: Screen::Title,
            time_s: 0.0,
            orbit_yaw: 0.55,
            sim_accum: 0.0,
            autopilot: false,
            title_sel: 0,
            mode_sel: 1, // Default TimeAttack or Shanghai street race
            track_sel: 0, // Shanghai Bund first
            garage_tab: 0,
            garage_row: 0,
            license_sel: 0,
            pause_sel: None,
            result_sel: 0,
            toast: None,
            sim: None,
        }
    }

    pub fn zh(&self) -> bool {
        self.save.is_zh()
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), 2.4));
    }

    pub fn start_race(&mut self, mode: RaceMode, track_id: &str, exam_id: Option<&'static str>, tour: Option<TourState>) {
        let sim = RaceSession::new(&self.reg, &self.save, mode, track_id, exam_id, tour);
        self.r3d.cam_initialized = false;
        self.r3d.clear_skids();
        self.sim = Some(sim);
        self.sim_accum = 0.0;
        self.pause_sel = None;
        self.screen = Screen::Race;
    }

    pub fn update(&mut self, dt: f32, c: &Controls) {
        self.time_s += dt;
        if let Some((_, ref mut t)) = self.toast {
            *t -= dt;
            if *t <= 0.0 {
                self.toast = None;
            }
        }
        // Showroom idle turntable orbit
        if matches!(self.screen, Screen::Title | Screen::Garage | Screen::Modes | Screen::License) {
            self.orbit_yaw += dt * 0.42;
        }

        match self.screen {
            Screen::Title => self.update_title(c),
            Screen::Modes => self.update_modes(c),
            Screen::Garage => self.update_garage(c),
            Screen::License => self.update_license(c),
            Screen::Race => self.update_race(dt, c),
            Screen::Result => self.update_result(c),
        }
    }

    fn update_title(&mut self, c: &Controls) {
        if c.nav(Button::Up) {
            self.title_sel = (self.title_sel + 3) % 4;
            self.audio.play_click();
        }
        if c.nav(Button::Down) {
            self.title_sel = (self.title_sel + 1) % 4;
            self.audio.play_click();
        }
        if c.pressed(Button::Select) {
            self.save.toggle_lang();
            self.audio.play_click();
            let msg = if self.zh() { "语言已切换为 简体中文" } else { "Language switched to English" };
            self.notify(msg);
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            self.audio.play_click();
            match self.title_sel {
                0 => {
                    // Instant Quick Street Race on Shanghai Bund!
                    let tid = self.reg.tracks[self.track_sel].id.clone();
                    self.start_race(RaceMode::TimeAttack, &tid, None, None);
                }
                1 => self.screen = Screen::Modes,
                2 => {
                    self.garage_tab = 0;
                    self.garage_row = 0;
                    self.screen = Screen::Garage;
                }
                _ => self.screen = Screen::License,
            }
        }
    }

    fn update_modes(&mut self, c: &Controls) {
        if c.nav(Button::Up) {
            self.mode_sel = (self.mode_sel + RaceMode::ALL.len() - 1) % RaceMode::ALL.len();
            self.audio.play_click();
        }
        if c.nav(Button::Down) {
            self.mode_sel = (self.mode_sel + 1) % RaceMode::ALL.len();
            self.audio.play_click();
        }
        if c.nav(Button::Left) || c.nav(Button::Right) || c.pressed(Button::L1) || c.pressed(Button::R1) {
            self.track_sel = (self.track_sel + 1) % self.reg.tracks.len();
            self.audio.play_click();
        }
        if c.pressed(Button::B) {
            self.audio.play_click();
            self.screen = Screen::Title;
            return;
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            self.audio.play_click();
            let mode = RaceMode::ALL[self.mode_sel];
            let tid = if mode == RaceMode::DriftLab {
                "drift_lab".to_string()
            } else {
                self.reg.tracks[self.track_sel].id.clone()
            };
            let tour = if mode == RaceMode::Tournament {
                Some(TourState { round: 0, scores: [0; 4] })
            } else {
                None
            };
            self.start_race(mode, &tid, None, tour);
        }
    }

    fn update_garage(&mut self, c: &Controls) {
        if c.down(Button::L1) {
            self.orbit_yaw -= 0.04;
        }
        if c.down(Button::R1) {
            self.orbit_yaw += 0.04;
        }
        if c.nav(Button::Left) {
            self.garage_tab = (self.garage_tab + 2) % 3;
            self.garage_row = 0;
            self.audio.play_click();
        }
        if c.nav(Button::Right) {
            self.garage_tab = (self.garage_tab + 1) % 3;
            self.garage_row = 0;
            self.audio.play_click();
        }
        let max_rows = match self.garage_tab {
            0 => self.save.garage.len() + self.reg.vehicles.len() + 1, // Owned cars + Buy shop + Scrap active
            1 => 4,                                                    // 4 upgrade slots
            _ => PAINT_PALETTE.len() + FLAME_PALETTE.len(),            // Paints + Flames
        };
        if c.nav(Button::Up) {
            self.garage_row = (self.garage_row + max_rows - 1) % max_rows;
            self.audio.play_click();
        }
        if c.nav(Button::Down) {
            self.garage_row = (self.garage_row + 1) % max_rows;
            self.audio.play_click();
        }
        if c.pressed(Button::B) {
            self.audio.play_click();
            self.screen = Screen::Title;
            return;
        }
        if c.pressed(Button::A) {
            let zh = self.zh();
            match self.garage_tab {
                0 => {
                    let owned_n = self.save.garage.len();
                    let shop_n = self.reg.vehicles.len();
                    if self.garage_row < owned_n {
                        self.save.active_uid = self.save.garage[self.garage_row].uid;
                        self.save.persist();
                        self.audio.play_click();
                        self.notify(if zh { "已切换驾驶车辆" } else { "Switched active kart" });
                    } else if self.garage_row < owned_n + shop_n {
                        let def = self.reg.vehicles[self.garage_row - owned_n].clone();
                        match self.save.buy_vehicle(&def) {
                            Ok(_) => {
                                self.audio.play(crate::sim::SfxEvent::CoinPickup);
                                self.notify(if zh {
                                    format!("成功购入 {}!", def.name_zh)
                                } else {
                                    format!("Purchased {}!", def.name)
                                });
                            }
                            Err(_) => {
                                self.notify(if zh { "金币不足！去跑比赛赚金币吧" } else { "Not enough coins!" });
                            }
                        }
                    } else {
                        match self.save.scrap_active(&self.reg) {
                            Ok(val) => {
                                self.audio.play(crate::sim::SfxEvent::CoinPickup);
                                self.garage_row = 0;
                                self.notify(if zh {
                                    format!("报废回收获得 +{val} 金币!")
                                } else {
                                    format!("Scrapped for +{val} coins!")
                                });
                            }
                            Err(_) => {
                                self.notify(if zh {
                                    "不可报废最后一台车（防卡死保护）"
                                } else {
                                    "Cannot scrap your last remaining vehicle!"
                                });
                            }
                        }
                    }
                }
                1 => {
                    let slot = UpgradeSlot::ALL[self.garage_row.min(3)];
                    match self.save.upgrade_active(slot) {
                        Ok(lv) => {
                            self.audio.play(crate::sim::SfxEvent::PitComplete);
                            self.notify(if zh {
                                format!("{} 已升至 Lv.{lv}!", slot.label(true))
                            } else {
                                format!("{} upgraded to Lv.{lv}!", slot.label(false))
                            });
                        }
                        Err("clunker_cannot_upgrade") => {
                            self.notify(if zh {
                                "报废车无法再改装！可保留收藏或报废换币"
                            } else {
                                "Clunkers cannot be upgraded — buy a fresh kart or scrap!"
                            });
                        }
                        Err("max_level") => self.notify(if zh { "已达满级 Lv.4" } else { "Already Max Lv.4" }),
                        Err(_) => self.notify(if zh { "金币不足！" } else { "Not enough coins!" }),
                    }
                }
                _ => {
                    if self.garage_row < PAINT_PALETTE.len() {
                        let hex = PAINT_PALETTE[self.garage_row];
                        match self.save.set_paint(hex) {
                            Ok(()) => {
                                self.audio.play_click();
                                self.notify(if zh { "涂装已应用!" } else { "Paint applied!" });
                            }
                            Err(_) => self.notify(if zh { "金币不足 (需 300 币)" } else { "Need 300 coins!" }),
                        }
                    } else {
                        let hex = FLAME_PALETTE[self.garage_row - PAINT_PALETTE.len()];
                        match self.save.set_flame(hex) {
                            Ok(()) => {
                                self.audio.play_click();
                                self.notify(if zh { "氮气尾焰已应用!" } else { "Nitro flame applied!" });
                            }
                            Err(_) => self.notify(if zh { "金币不足 (需 500 币)" } else { "Need 500 coins!" }),
                        }
                    }
                }
            }
        }
    }

    fn update_license(&mut self, c: &Controls) {
        if c.nav(Button::Up) {
            self.license_sel = (self.license_sel + LICENSE_EXAMS.len() - 1) % LICENSE_EXAMS.len();
            self.audio.play_click();
        }
        if c.nav(Button::Down) {
            self.license_sel = (self.license_sel + 1) % LICENSE_EXAMS.len();
            self.audio.play_click();
        }
        if c.pressed(Button::B) {
            self.audio.play_click();
            self.screen = Screen::Title;
            return;
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            self.audio.play_click();
            let ex = &LICENSE_EXAMS[self.license_sel];
            self.start_race(ex.mode, ex.track_id, Some(ex.id), None);
        }
    }

    fn update_race(&mut self, dt: f32, c: &Controls) {
        if c.pressed(Button::Start) {
            self.audio.play_click();
            self.pause_sel = if self.pause_sel.is_some() { None } else { Some(0) };
            return;
        }
        if let Some(sel) = &mut self.pause_sel {
            if c.nav(Button::Up) {
                *sel = (*sel + 3) % 4;
                self.audio.play_click();
            }
            if c.nav(Button::Down) {
                *sel = (*sel + 1) % 4;
                self.audio.play_click();
            }
            if c.pressed(Button::B) {
                self.pause_sel = None;
                return;
            }
            if c.pressed(Button::A) {
                self.audio.play_click();
                match *sel {
                    0 => self.pause_sel = None,
                    1 => {
                        self.save.novice_boost_assist = !self.save.novice_boost_assist;
                        self.save.persist();
                        if let Some(sim) = &mut self.sim {
                            sim.novice_assist = self.save.novice_boost_assist;
                        }
                    }
                    2 => {
                        if let Some(sim) = &self.sim {
                            let (m, tid, ex, tour) = (sim.mode, sim.track_def.id.clone(), sim.exam_id, sim.tour.clone());
                            self.start_race(m, &tid, ex, tour);
                        }
                    }
                    _ => {
                        self.sim = None;
                        self.pause_sel = None;
                        self.screen = Screen::Title;
                    }
                }
            }
            return;
        }

        // Exit Drift Lab free practice anytime with Select
        if c.pressed(Button::Select) {
            if let Some(sim) = &self.sim {
                if sim.effective_mode() == RaceMode::DriftLab {
                    self.sim = None;
                    self.screen = Screen::Title;
                    return;
                }
            }
        }

        let Some(sim) = &mut self.sim else {
            self.screen = Screen::Title;
            return;
        };

        self.sim_accum = (self.sim_accum + dt).min(0.1);
        let mut steps = 0;
        while self.sim_accum >= SIM_DT && steps < 8 {
            let inp = if self.autopilot { sim.autopilot_input(0) } else { c.race_input() };
            sim.step(inp, &self.reg);
            self.sim_accum -= SIM_DT;
            steps += 1;
        }
        while let Some(ev) = sim.sfx_queue.pop_front() {
            self.audio.play(ev);
        }

        if sim.outcome.is_some() {
            sim.apply_outcome_to_save(&mut self.save);
            self.result_sel = 0;
            self.screen = Screen::Result;
        }
    }

    fn update_result(&mut self, c: &Controls) {
        if c.nav(Button::Left) || c.nav(Button::Right) || c.nav(Button::Up) || c.nav(Button::Down) {
            self.result_sel = (self.result_sel + 1) % 3;
            self.audio.play_click();
        }
        if c.pressed(Button::B) {
            self.audio.play_click();
            self.sim = None;
            self.screen = Screen::Title;
            return;
        }
        if c.pressed(Button::A) || c.pressed(Button::Start) {
            self.audio.play_click();
            let (mode, tid, ex, tour, next_tour) = if let Some(sim) = &self.sim {
                let nt = sim.outcome.as_ref().and_then(|o| {
                    if o.tour_round_done && !o.tour_finished {
                        sim.tour.clone().map(|mut t| {
                            t.round += 1;
                            t
                        })
                    } else {
                        None
                    }
                });
                (sim.mode, sim.track_def.id.clone(), sim.exam_id, sim.tour.clone(), nt)
            } else {
                (RaceMode::TimeAttack, "shanghai_bund".into(), None, None, None)
            };
            match self.result_sel {
                0 => {
                    if let Some(nt) = next_tour {
                        self.start_race(RaceMode::Tournament, &tid, None, Some(nt));
                    } else {
                        let reset_tour = tour.map(|_| TourState { round: 0, scores: [0; 4] });
                        self.start_race(mode, &tid, ex, reset_tour);
                    }
                }
                1 => {
                    self.sim = None;
                    self.garage_tab = 0;
                    self.garage_row = 0;
                    self.screen = Screen::Garage;
                }
                _ => {
                    self.sim = None;
                    self.screen = Screen::Title;
                }
            }
        }
    }

    /// Renders the 3D viewport into explicit framebuffer rectangle `(vp_x, vp_y, vp_w, vp_h)`.
    pub fn render_3d(&mut self, vp_x: i32, vp_y: i32, vp_w: i32, vp_h: i32, fb_w: i32, fb_h: i32) {
        match self.screen {
            Screen::Race | Screen::Result => {
                if let Some(sim) = &self.sim {
                    self.r3d.draw_race_3d(&self.reg, sim, self.time_s, vp_x, vp_y, vp_w, vp_h, fb_w, fb_h);
                }
            }
            Screen::Title => {
                let kart = self.save.active_kart().clone();
                self.r3d.draw_showroom_3d(&self.reg, &kart, self.orbit_yaw, self.time_s, true, vp_x, vp_y, vp_w, vp_h, fb_w, fb_h);
            }
            Screen::Garage => {
                let kart = self.save.active_kart().clone();
                self.r3d.draw_showroom_3d(&self.reg, &kart, self.orbit_yaw, self.time_s, false, vp_x, vp_y, vp_w, vp_h, fb_w, fb_h);
            }
            Screen::Modes | Screen::License => {
                let kart = self.save.active_kart().clone();
                self.r3d.draw_showroom_3d(&self.reg, &kart, self.orbit_yaw, self.time_s, true, vp_x, vp_y, vp_w, vp_h, fb_w, fb_h);
            }
        }
    }

    pub fn sky_colors(&self) -> (Color, Color) {
        if let Some(sim) = &self.sim {
            (parse_hex_color(&sim.track_def.sky_top), parse_hex_color(&sim.track_def.sky_horizon))
        } else {
            (rgb(0x1677D2), rgb(0xBAE6FD))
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
            let a = (t * 2.0).clamp(0.0, 1.0);
            let w = ui::measure(msg, 13.5, true) + 28.0;
            ui::rrect((ui::W - w) * 0.5, 16.0, w, 28.0, 14.0, rgba(0x0F172A, 0.92 * a));
            ui::rrect((ui::W - w) * 0.5, 16.0, w, 2.0, 2.0, rgba(0xFACC15, 0.9 * a));
            ui::text(msg, ui::W * 0.5, 22.0, 13.5, pal::GOLD, true, Align::Center);
        }
    }

    fn draw_title(&self, c: &Controls) {
        let zh = self.zh();
        let kart = self.save.active_kart();
        let vdef = self.reg.vehicle(&kart.vehicle_id);

        // Open, vibrant PopKart Title Screen: NO dark opaque wall hiding the sunny Bund waterfront!
        // Top-right compact floating wallet + license badge
        ui::rrect(354.0, 14.0, 270.0, 32.0, 16.0, rgba(0x131D36, 0.84));
        ui::pill_tag(self.save.license.code(), 360.0, 20.0, pal::GOLD, pal::INK);
        ui::text(self.save.license.speed_class().label(), 432.0, 23.0, 11.5, pal::CYAN, true, Align::Left);
        ui::text(&format!("{} COINS", self.save.coins), 612.0, 22.0, 13.5, pal::GOLD, true, Align::Right);

        // Bold outlined arcade logo floating directly over sunny sky!
        ui::text_outline("CITYCART", 24.0, 18.0, 42.0, pal::GOLD, Align::Left);
        ui::checker_bar(24.0, 64.0, 236.0, 10.0);
        ui::text_outline(
            if zh { "城市卡丁车 · 上海外滩街头漂移" } else { "STREET POPKART DRIFT RACER" },
            24.0,
            78.0,
            15.0,
            pal::WHITE,
            Align::Left,
        );

        // Sleek floating active kart badge
        ui::rrect(22.0, 110.0, 258.0, 50.0, 12.0, rgba(0x131D36, 0.82));
        let kname = if zh { &vdef.name_zh } else { &vdef.name };
        ui::text(kname, 34.0, 118.0, 13.5, pal::WHITE, true, Align::Left);
        if kart.clunker {
            ui::pill_tag(if zh { "报废 -20%" } else { "CLUNKER" }, 204.0, 116.0, pal::CORAL, pal::WHITE);
        } else {
            let rem = format!("{}/{}", kart.remaining_races(), kart.max_races);
            ui::pill_tag(&rem, 222.0, 116.0, pal::EMERALD, pal::INK);
        }
        ui::text(
            &format!(
                "{} Lv.{}/{}/{}/{}",
                if zh { "四槽改装" } else { "TUNE" },
                kart.upgrades.engine,
                kart.upgrades.wheels,
                kart.upgrades.nitro,
                kart.upgrades.ecu
            ),
            34.0,
            138.0,
            11.5,
            pal::CYAN,
            true,
            Align::Left,
        );

        // Vibrant floating arcade menu pills!
        let items = if zh {
            [
                ("极速开跑 · 上海外滩", "立即发车计时赛 / 幽灵车对决"),
                ("六大赛事与赛道", "练习场 · 卡点 · 淘汰 · F1大奖赛 · 巡回赛"),
                ("3D 车库与改装工坊", "买名梗新车 · 四槽位改装 · 涂装 · 报废换币"),
                ("驾照考场 (L3 → PRO)", "解锁 S1-S4 极速等级与高额奖金"),
            ]
        } else {
            [
                ("QUICK RACE · SHANGHAI", "Launch straight into Bund Time Attack"),
                ("6 MODES & CIRCUITS", "Drift Lab · Hot Gate · Knockout · F1 GP · Tour"),
                ("3D GARAGE & TUNING", "Buy Cars · 4-Slot Upgrades · Paint · Scrap"),
                ("LICENSE HALL (L3 → PRO)", "Pass exams to unlock S1–S4 speed classes"),
            ]
        };

        for (i, (title, desc)) in items.iter().enumerate() {
            let y = 176.0 + i as f32 * 58.0;
            let sel = i == self.title_sel;
            let x = if sel { 30.0 } else { 22.0 };
            if sel {
                ui::panel_border(x, y, 266.0, 48.0, pal::RED, pal::GOLD);
                ui::text_shadow(title, x + 14.0, y + 7.0, 15.0, pal::GOLD, true, Align::Left);
                ui::text(desc, x + 14.0, y + 27.0, 11.0, pal::WHITE, true, Align::Left);
            } else {
                ui::panel_border(x, y, 258.0, 46.0, rgba(0x172442, 0.84), rgba(0xFFFFFF, 0.25));
                ui::text(title, x + 14.0, y + 6.0, 14.0, pal::WHITE, true, Align::Left);
                ui::text(desc, x + 14.0, y + 25.0, 10.5, pal::MUTED, false, Align::Left);
            }
        }

        // Right bottom badge naming the showcased kart passive
        let ptxt = if zh { &vdef.passive_desc_zh } else { &vdef.passive_desc };
        let pw = (ui::measure(ptxt, 10.8, true) + 24.0).min(312.0);
        let px = (ui::W - 14.0 - pw).max(314.0);
        ui::rrect(px, 398.0, pw, 32.0, 16.0, rgba(0x131D36, 0.84));
        ui::text(ptxt, px + pw * 0.5, 407.0, 10.8, pal::GOLD, true, Align::Center);

        ui::prompts(&[
            (c.label(Button::A), if zh { "确认" } else { "Select" }),
            (c.label(Button::Select), if zh { "中/EN" } else { "Lang" }),
        ]);
    }

    fn draw_modes(&self, c: &Controls) {
        let zh = self.zh();
        ui::panel(16.0, 16.0, 356.0, 418.0, 0.90);
        ui::text(
            if zh { "赛事模式与赛道选择" } else { "RACE MODES & CIRCUITS" },
            32.0,
            28.0,
            20.0,
            pal::GOLD,
            true,
            Align::Left,
        );

        let track = &self.reg.tracks[self.track_sel];
        ui::rrect(28.0, 58.0, 332.0, 38.0, 8.0, rgba(0x1E293B, 0.92));
        let tlabel = format!(
            "◀  {}  ▶",
            if zh { &track.name_zh } else { &track.name }
        );
        ui::text(&tlabel, 194.0, 68.0, 14.5, pal::CYAN, true, Align::Center);

        let descs_zh = [
            "自由练漂移 + 小喷/双喷遥测 · 不耗车辆里程!",
            "3 圈刷圈速 + 个人最佳幽灵车实时同屏对决",
            "26 秒倒计时冲过霓虹卡点门续命 · 冲刺 SS 级",
            "4 车同屏竞速 · 每圈末位立即淘汰决出冠军",
            "Q1 排位 + 4 圈正赛 + 2.5 秒进站换胎 + 双 DRS 区",
            "上海街头三连赛 (卡点 → 淘汰 → F1) 累积积分夺杯",
        ];
        let descs_en = [
            "Free practice + live drift telemetry · ZERO mileage cost!",
            "3-lap sprint vs your deterministic PB Ghost replay",
            "26s timer + neon Hot Gates (+8.5s) · chase SS rank",
            "4-kart pack · last place eliminated every lap!",
            "Q1 Qualifying + 4-Lap GP + 2.5s Pit Stop + Dual DRS",
            "3-Event Street Cup (Hot Gate -> Knockout -> F1 GP)",
        ];

        for (i, &m) in RaceMode::ALL.iter().enumerate() {
            let y = 108.0 + i as f32 * 52.0;
            let sel = i == self.mode_sel;
            if sel {
                ui::panel_border(28.0, y, 332.0, 45.0, rgba(0x1D4ED8, 0.88), pal::GOLD);
            } else {
                ui::rrect(28.0, y, 332.0, 45.0, 8.0, rgba(0x1E293B, 0.72));
            }
            ui::text(m.name(zh), 40.0, y + 6.0, 14.0, if sel { pal::GOLD } else { pal::CREAM }, true, Align::Left);
            ui::text(
                if zh { descs_zh[i] } else { descs_en[i] },
                40.0,
                y + 25.0,
                11.0,
                if sel { pal::CREAM } else { pal::MUTED },
                false,
                Align::Left,
            );
        }

        // Right-side track record panel
        ui::panel(386.0, 16.0, 238.0, 150.0, 0.86);
        ui::text(
            if zh { "当前赛道纪录" } else { "TRACK RECORDS" },
            400.0,
            26.0,
            14.5,
            pal::GOLD,
            true,
            Align::Left,
        );
        let rec = self.save.records.get(&track.id);
        let pb = rec
            .and_then(|r| r.best_ms)
            .map(format_time_ms)
            .unwrap_or_else(|| "--:--.--".into());
        let rush = rec.map(|r| format!("{} ({})", r.best_rush_gates, r.best_rush_rank)).unwrap_or_else(|| "-".into());
        let f1w = rec.map(|r| r.f1_wins).unwrap_or(0);
        ui::text(&format!("PB Time:  {pb}"), 400.0, 56.0, 13.0, pal::CREAM, true, Align::Left);
        ui::text(&format!("Hot Gate: {rush}"), 400.0, 80.0, 13.0, pal::EMERALD, false, Align::Left);
        ui::text(&format!("F1 Wins:  {f1w}"), 400.0, 104.0, 13.0, pal::CYAN, false, Align::Left);
        ui::text(
            &format!("Gold: {}", format_time_ms(track.gold_ms)),
            400.0,
            130.0,
            12.0,
            pal::GOLD,
            false,
            Align::Left,
        );

        ui::prompts(&[
            (c.label(Button::A), if zh { "发车" } else { "Race" }),
            ("◀▶", if zh { "换赛道" } else { "Track" }),
            (c.label(Button::B), if zh { "返回" } else { "Back" }),
        ]);
    }

    fn draw_garage(&self, c: &Controls) {
        let zh = self.zh();
        let kart = self.save.active_kart();
        let vdef = self.reg.vehicle(&kart.vehicle_id);
        let stats = kart.computed(vdef);

        // Left top header over 3D kart turntable
        ui::rrect(16.0, 14.0, 296.0, 62.0, 10.0, rgba(0x0F172A, 0.84));
        ui::text(
            if zh { &vdef.name_zh } else { &vdef.name },
            28.0,
            21.0,
            16.5,
            pal::GOLD,
            true,
            Align::Left,
        );
        if kart.clunker {
            ui::pill_tag(if zh { "⚠ 报废车 -20%速度" } else { "⚠ CLUNKER -20%" }, 28.0, 48.0, pal::CORAL, pal::CREAM);
        } else {
            let life_txt = if zh {
                format!("巅峰状态 · 剩余 {}/{} 场", kart.remaining_races(), kart.max_races)
            } else {
                format!("PEAK · {}/{} races left", kart.remaining_races(), kart.max_races)
            };
            ui::pill_tag(
                &life_txt,
                28.0,
                48.0,
                if kart.near_expiry() { pal::AMBER } else { pal::EMERALD },
                pal::NAVY,
            );
        }

        // Bottom-left stat bars over turntable
        ui::panel(16.0, 326.0, 296.0, 108.0, 0.86);
        let stat_rows = [
            (if zh { "极速 SPD" } else { "SPEED" }, stats.speed, pal::GOLD),
            (if zh { "漂移 DRF" } else { "DRIFT" }, stats.drift, pal::CYAN),
            (if zh { "集气 CHG" } else { "CHARGE" }, stats.charge, pal::EMERALD),
            (if zh { "氮气 N2O" } else { "NITRO" }, stats.nitro, pal::CORAL),
        ];
        for (i, (lbl, val, col)) in stat_rows.iter().enumerate() {
            let y = 338.0 + i as f32 * 23.0;
            ui::text(lbl, 28.0, y, 12.0, pal::CREAM, true, Align::Left);
            ui::bar(106.0, y + 3.0, 158.0, 11.0, *val as f32 / 100.0, *col);
            ui::text(&format!("{val}"), 298.0, y, 12.5, *col, true, Align::Right);
        }

        // Right-hand Garage Workshop panel
        ui::panel(324.0, 14.0, 300.0, 420.0, 0.92);
        ui::text(
            &format!("COINS  {}", self.save.coins),
            610.0,
            24.0,
            15.0,
            pal::GOLD,
            true,
            Align::Right,
        );
        ui::text(
            if zh { "车库工坊" } else { "WORKSHOP" },
            338.0,
            24.0,
            16.0,
            pal::CREAM,
            true,
            Align::Left,
        );

        // 3 Tabs
        let tabs = if zh { ["车库/买车", "四槽改装", "涂装/焰色"] } else { ["FLEET", "UPGRADES", "STYLE"] };
        for (i, t) in tabs.iter().enumerate() {
            let tx = 336.0 + i as f32 * 93.0;
            let active = i == self.garage_tab;
            ui::rrect(tx, 52.0, 88.0, 26.0, 7.0, if active { pal::GOLD } else { pal::SLATE });
            ui::text(t, tx + 44.0, 58.0, 12.0, if active { pal::NAVY } else { pal::MUTED }, true, Align::Center);
        }

        match self.garage_tab {
            0 => {
                // Owned vehicles + Dealer shop + Scrap active button
                let mut row = 0usize;
                let mut y = 88.0;
                ui::text(if zh { "我的车库" } else { "MY GARAGE" }, 338.0, y, 11.5, pal::CYAN, true, Align::Left);
                y += 18.0;
                for k in &self.save.garage {
                    let vd = self.reg.vehicle(&k.vehicle_id);
                    let sel = row == self.garage_row;
                    let active = k.uid == self.save.active_uid;
                    if sel {
                        ui::panel_border(336.0, y, 276.0, 36.0, rgba(0x1D4ED8, 0.85), pal::GOLD);
                    } else {
                        ui::rrect(336.0, y, 276.0, 36.0, 7.0, rgba(0x1E293B, 0.78));
                    }
                    let nm = if zh { &vd.name_zh } else { &vd.name };
                    ui::text(&format!("#{} {}", k.uid, nm), 346.0, y + 4.0, 12.5, pal::CREAM, true, Align::Left);
                    let tag = if k.clunker {
                        if zh { "报废车" } else { "CLUNKER" }.to_string()
                    } else {
                        format!("{}/{}", k.remaining_races(), k.max_races)
                    };
                    ui::text(&tag, 602.0, y + 5.0, 11.5, if k.clunker { pal::CORAL } else { pal::EMERALD }, true, Align::Right);
                    if active {
                        ui::text(if zh { "当前驾驶中" } else { "EQUIPPED" }, 346.0, y + 20.0, 10.5, pal::GOLD, false, Align::Left);
                    }
                    y += 41.0;
                    row += 1;
                }
                y += 6.0;
                ui::text(if zh { "购买新车 (全新巅峰)" } else { "BUY BRAND NEW" }, 338.0, y, 11.5, pal::GOLD, true, Align::Left);
                y += 18.0;
                for vd in &self.reg.vehicles {
                    let sel = row == self.garage_row;
                    if sel {
                        ui::panel_border(336.0, y, 276.0, 38.0, rgba(0x047857, 0.85), pal::GOLD);
                    } else {
                        ui::rrect(336.0, y, 276.0, 38.0, 7.0, rgba(0x1E293B, 0.78));
                    }
                    let nm = if zh { &vd.name_zh } else { &vd.name };
                    ui::text(nm, 346.0, y + 4.0, 12.5, pal::CREAM, true, Align::Left);
                    let price_s = if vd.price == 0 {
                        if zh { "免费领车" } else { "FREE" }.to_string()
                    } else {
                        format!("{} COINS", vd.price)
                    };
                    ui::text(&price_s, 602.0, y + 5.0, 12.0, pal::GOLD, true, Align::Right);
                    ui::text(
                        if zh { &vd.passive_desc_zh } else { &vd.passive_desc },
                        346.0,
                        y + 21.0,
                        10.0,
                        pal::MUTED,
                        false,
                        Align::Left,
                    );
                    y += 43.0;
                    row += 1;
                }
                // Scrap active car button
                let sel = row == self.garage_row;
                let sval = kart.scrap_value(vdef);
                if sel {
                    ui::panel_border(336.0, y + 4.0, 276.0, 36.0, rgba(0xBE123C, 0.88), pal::GOLD);
                } else {
                    ui::rrect(336.0, y + 4.0, 276.0, 36.0, 7.0, rgba(0x4C1D24, 0.82));
                }
                let scrap_lbl = if zh {
                    format!("报废当前车换金币 (+{sval} 币)")
                } else {
                    format!("SCRAP ACTIVE KART (+{sval} COINS)")
                };
                ui::text(&scrap_lbl, 474.0, y + 14.0, 12.5, pal::CREAM, true, Align::Center);
            }
            1 => {
                // 4-Slot Upgrades
                for (i, slot) in UpgradeSlot::ALL.iter().enumerate() {
                    let y = 92.0 + i as f32 * 76.0;
                    let lv = kart.upgrades.get(*slot);
                    let sel = i == self.garage_row;
                    if sel {
                        ui::panel_border(336.0, y, 276.0, 68.0, rgba(0x1D4ED8, 0.86), pal::GOLD);
                    } else {
                        ui::rrect(336.0, y, 276.0, 68.0, 8.0, rgba(0x1E293B, 0.78));
                    }
                    ui::text(slot.label(zh), 348.0, y + 8.0, 14.0, pal::CREAM, true, Align::Left);
                    ui::text(&format!("Lv.{lv} / 4"), 600.0, y + 8.0, 13.5, pal::GOLD, true, Align::Right);
                    let part_name = self
                        .reg
                        .part_for_slot(slot.registry_key(), lv)
                        .map(|p| if zh { p.name_zh.as_str() } else { p.name.as_str() })
                        .unwrap_or("Stock");
                    ui::text(part_name, 348.0, y + 29.0, 11.5, pal::CYAN, false, Align::Left);
                    let cost_s = if kart.clunker {
                        if zh { "报废车不可改装" } else { "CLUNKER LOCKED" }.into()
                    } else if lv >= 4 {
                        if zh { "已满级 MAX" } else { "MAX LEVEL" }.into()
                    } else {
                        format!("{} COINS -> Lv.{}", UPGRADE_COSTS[lv as usize], lv + 1)
                    };
                    ui::text(&cost_s, 348.0, y + 47.0, 11.5, pal::GOLD, true, Align::Left);
                }
            }
            _ => {
                // Paint & Flame Swatches
                ui::text(
                    &format!("{} ({} COINS)", if zh { "车身主涂装" } else { "BODY PAINT" }, PAINT_COST),
                    338.0,
                    90.0,
                    12.5,
                    pal::CYAN,
                    true,
                    Align::Left,
                );
                for (i, &hex) in PAINT_PALETTE.iter().enumerate() {
                    let y = 112.0 + i as f32 * 26.0;
                    let sel = i == self.garage_row;
                    let owned = kart.owned_paints.iter().any(|p| p == hex);
                    let eq = kart.paint == hex;
                    if sel {
                        ui::rrect(336.0, y, 276.0, 23.0, 6.0, rgba(0x1D4ED8, 0.8));
                    }
                    ui::rrect(342.0, y + 3.0, 28.0, 16.0, 4.0, parse_hex_color(hex));
                    ui::text(hex, 380.0, y + 4.0, 12.0, pal::CREAM, true, Align::Left);
                    let st = if eq {
                        if zh { "使用中" } else { "ACTIVE" }
                    } else if owned {
                        if zh { "已拥有" } else { "OWNED" }
                    } else {
                        "300"
                    };
                    ui::text(st, 602.0, y + 4.0, 11.5, if eq { pal::GOLD } else { pal::MUTED }, true, Align::Right);
                }
                ui::text(
                    &format!("{} ({} COINS)", if zh { "氮气尾焰色" } else { "NITRO FLAME" }, FLAME_COST),
                    338.0,
                    302.0,
                    12.5,
                    pal::GOLD,
                    true,
                    Align::Left,
                );
                for (i, &hex) in FLAME_PALETTE.iter().enumerate() {
                    let row = PAINT_PALETTE.len() + i;
                    let y = 322.0 + i as f32 * 22.0;
                    let sel = row == self.garage_row;
                    let eq = kart.flame == hex;
                    if sel {
                        ui::rrect(336.0, y, 276.0, 20.0, 6.0, rgba(0x1D4ED8, 0.8));
                    }
                    ui::rrect(342.0, y + 2.0, 28.0, 15.0, 4.0, parse_hex_color(hex));
                    ui::text(hex, 380.0, y + 2.5, 11.5, pal::CREAM, true, Align::Left);
                    ui::text(
                        if eq { "ON" } else { "500" },
                        602.0,
                        y + 2.5,
                        11.0,
                        if eq { pal::GOLD } else { pal::MUTED },
                        true,
                        Align::Right,
                    );
                }
            }
        }

        ui::prompts(&[
            (c.label(Button::A), if zh { "确认/购买" } else { "Apply/Buy" }),
            ("◀▶", if zh { "切换页签" } else { "Tab" }),
            ("L1/R1", if zh { "旋转视角" } else { "Spin" }),
            (c.label(Button::B), if zh { "返回" } else { "Back" }),
        ]);
    }

    fn draw_license(&self, c: &Controls) {
        let zh = self.zh();
        ui::panel(16.0, 14.0, 608.0, 420.0, 0.90);
        ui::text(
            if zh { "驾照考场 · 5 级晋升体系" } else { "LICENSE HALL · 5-TIER LADDER" },
            30.0,
            24.0,
            19.0,
            pal::GOLD,
            true,
            Align::Left,
        );

        // 5-Tier visual ladder bar
        for (i, tier) in LicenseTier::ALL.iter().enumerate() {
            let x = 28.0 + i as f32 * 118.0;
            let unlocked = self.save.license >= *tier;
            let fill = if unlocked { pal::GOLD } else { pal::SLATE };
            ui::rrect(x, 56.0, 110.0, 38.0, 8.0, fill);
            ui::text(
                tier.code(),
                x + 55.0,
                61.0,
                13.5,
                if unlocked { pal::NAVY } else { pal::MUTED },
                true,
                Align::Center,
            );
            ui::text(
                tier.speed_class().label(),
                x + 55.0,
                78.0,
                10.0,
                if unlocked { pal::NAVY } else { pal::MUTED },
                false,
                Align::Center,
            );
        }

        // Scrollable 11-exam window (shows 7 visible rows cleanly)
        let vis = 7usize;
        let start = self.license_sel.saturating_sub(3).min(LICENSE_EXAMS.len().saturating_sub(vis));
        for vi in 0..vis {
            let idx = start + vi;
            if idx >= LICENSE_EXAMS.len() {
                break;
            }
            let ex = &LICENSE_EXAMS[idx];
            let passed = self.save.passed_exams.contains(ex.id);
            let sel = idx == self.license_sel;
            let y = 106.0 + vi as f32 * 45.0;
            if sel {
                ui::panel_border(28.0, y, 584.0, 39.0, rgba(0x1D4ED8, 0.88), pal::GOLD);
            } else {
                ui::rrect(28.0, y, 584.0, 39.0, 7.0, rgba(0x1E293B, 0.78));
            }
            ui::pill_tag(ex.tier.code(), 36.0, y + 9.0, if passed { pal::EMERALD } else { pal::AMBER }, pal::NAVY);
            ui::text(
                if zh { ex.title_zh } else { ex.title },
                98.0,
                y + 4.0,
                13.5,
                pal::CREAM,
                true,
                Align::Left,
            );
            ui::text(
                if zh { ex.goal_zh } else { ex.goal },
                98.0,
                y + 21.0,
                11.0,
                pal::MUTED,
                false,
                Align::Left,
            );
            let badge = if passed {
                if zh { "✓ 已通过" } else { "✓ PASSED" }
            } else {
                if zh { "开始考试" } else { "ATTEMPT" }
            };
            ui::text(
                badge,
                598.0,
                y + 11.0,
                12.5,
                if passed { pal::EMERALD } else { pal::GOLD },
                true,
                Align::Right,
            );
        }

        ui::prompts(&[
            (c.label(Button::A), if zh { "进入考核" } else { "Start Exam" }),
            (c.label(Button::B), if zh { "返回" } else { "Back" }),
        ]);
    }

    fn draw_race_hud(&self, c: &Controls) {
        let Some(sim) = &self.sim else { return };
        let zh = self.zh();
        let p = sim.player();
        let eff = sim.effective_mode();

        // Anime radial boost speedlines whenever Nitro / Double-Boost / DRS is firing!
        let boost_lvl = if p.nitro_active_t > 0.0 || p.drs_active {
            1.0
        } else if p.mini_boost_t > 0.0 || p.pad_boost_t > 0.0 {
            0.65
        } else {
            0.0
        };
        if boost_lvl > 0.0 {
            ui::draw_speedlines(boost_lvl, self.time_s, if p.nitro_active_t > 0.0 { pal::CYAN } else { pal::GOLD });
        }

        // Clean, zero-clutter PopKart Top-Left Rank & Lap HUD!
        if eff == RaceMode::CheckpointRush {
            let tcol = if sim.rush_timer_s < 6.0 { pal::CORAL } else { pal::GOLD };
            ui::text_outline(&format!("{:.1}s", sim.rush_timer_s), 20.0, 12.0, 34.0, tcol, Align::Left);
            ui::pill_tag(&format!("HOT GATE #{}", sim.rush_gates), 20.0, 52.0, pal::EMERALD, pal::INK);
        } else {
            if sim.active_racer_count() > 1 {
                let place = sim.player_place();
                let ord = match place {
                    1 => "1st",
                    2 => "2nd",
                    3 => "3rd",
                    _ => "4th",
                };
                ui::text_outline(ord, 20.0, 10.0, 38.0, if place == 1 { pal::GOLD } else { pal::WHITE }, Align::Left);
                ui::text_outline(&format!("/ {}", sim.active_racer_count()), 94.0, 26.0, 17.0, pal::MUTED, Align::Left);
            }
            let lap_y = if sim.active_racer_count() > 1 { 54.0 } else { 14.0 };
            let lap_s = if eff == RaceMode::DriftLab {
                if zh { "自由漂移练习场".into() } else { "FREE DRIFT LAB".into() }
            } else if eff == RaceMode::CityF1GP && sim.f1_phase == F1Phase::Qualifying {
                if zh { "F1 Q1 排位飞驰圈".into() } else { "F1 Q1 QUALIFYING".into() }
            } else {
                format!("LAP {}/{}  ·  {}", p.lap.min(sim.total_laps), sim.total_laps, format_time_ms((sim.race_time_s * 1000.0) as u32))
            };
            let lw = ui::measure(&lap_s, 13.0, true) + 22.0;
            ui::rrect(18.0, lap_y, lw, 24.0, 12.0, rgba(0x131D36, 0.80));
            ui::text(&lap_s, 29.0, lap_y + 4.5, 13.0, pal::WHITE, true, Align::Left);
        }

        // Clunker or Tofu Water Cup badge
        let badge_y = if eff == RaceMode::CheckpointRush || sim.active_racer_count() > 1 { 84.0 } else { 46.0 };
        if p.clunker {
            ui::pill_tag(if zh { "⚠ 报废车 -20%" } else { "⚠ CLUNKER -20%" }, 18.0, badge_y, pal::CORAL, pal::WHITE);
        } else if p.vehicle_def.passive == "tofu_water_cup" {
            ui::rrect(18.0, badge_y, 172.0, 22.0, 11.0, rgba(0x131D36, 0.80));
            ui::text(if zh { "水杯" } else { "WATER" }, 28.0, badge_y + 4.0, 11.5, pal::CYAN, true, Align::Left);
            ui::bar(72.0, badge_y + 6.5, 108.0, 9.0, p.water_level, pal::SKY);
        }

        // City F1 GP compact Tire / Pit / DRS badge
        if eff == RaceMode::CityF1GP {
            ui::panel(18.0, 112.0, 178.0, 62.0, 0.82);
            ui::text(
                &format!("TIRE {:.0}%   PIT {}/1", p.tire_wear * 100.0, p.pit_stops_done),
                28.0,
                119.0,
                12.0,
                if p.tire_wear < 0.35 { pal::CORAL } else { pal::EMERALD },
                true,
                Align::Left,
            );
            ui::bar(28.0, 137.0, 158.0, 8.0, p.tire_wear, if p.tire_wear < 0.35 { pal::CORAL } else { pal::EMERALD });
            let drs_txt = if p.drs_active {
                "DRS OPEN +14%"
            } else if p.drs_available {
                "DRS READY [X/R1]"
            } else {
                "DRS STANDBY"
            };
            ui::text(
                drs_txt,
                28.0,
                151.0,
                11.5,
                if p.drs_active || p.drs_available { pal::CYAN } else { pal::MUTED },
                true,
                Align::Left,
            );
        }

        // Drift Lab Live Telemetry widget (bottom-left)
        if eff == RaceMode::DriftLab {
            ui::panel(16.0, 356.0, 224.0, 108.0, 0.84);
            ui::text(
                if zh { "漂移遥测 TELEMETRY" } else { "DRIFT TELEMETRY" },
                26.0,
                364.0,
                12.0,
                pal::GOLD,
                true,
                Align::Left,
            );
            let deg = p.slip_angle.to_degrees().abs();
            ui::text(&format!("SLIP: {deg:4.1}°"), 26.0, 384.0, 12.5, pal::CYAN, true, Align::Left);
            ui::text(
                &format!("MINI {} · DBL {} · CUT {} · DRAG {}", p.mini_count, p.double_count, p.cut_count, p.drag_count),
                26.0,
                404.0,
                11.0,
                pal::WHITE,
                false,
                Align::Left,
            );
            let win_label = if p.mini_window > 0.0 {
                if zh { "⚡ 小喷触发中!" } else { "⚡ MINI-BOOST!" }
            } else if p.double_window > 0.0 {
                if zh { "⚡⚡ 点按油门双喷!" } else { "⚡⚡ TAP GAS: DOUBLE!" }
            } else {
                if zh { "L1/B 漂移 · R1/X 氮气" } else { "L1/B Drift · R1/X Nitro" }
            };
            ui::text(win_label, 26.0, 424.0, 11.5, if p.mini_window > 0.0 || p.double_window > 0.0 { pal::GOLD } else { pal::MUTED }, true, Align::Left);
            ui::bar(26.0, 444.0, 204.0, 8.0, (p.mini_window / 0.40).max(p.double_window / 0.85), pal::GOLD);
        }

        // Top-Right Vector Minimap + Coins
        self.draw_minimap(sim);

        // Center-Top Countdown, Technique Popups, and Pit/Knockout Banners
        if sim.countdown_t > 0.0 {
            let n = sim.countdown_t.ceil() as i32;
            ui::text_outline(&format!("{n}"), ui::W * 0.5, 120.0, 72.0, pal::GOLD, Align::Center);
            ui::text_outline(
                if zh { "绿灯瞬间按油门触发起步超级喷!" } else { "TAP GAS ON GO FOR SUPER LAUNCH!" },
                ui::W * 0.5,
                205.0,
                14.5,
                pal::WHITE,
                Align::Center,
            );
        } else if let Some((ref msg, _)) = sim.banner {
            let w = ui::measure(msg, 14.0, true) + 28.0;
            ui::rrect((ui::W - w) * 0.5, 86.0, w, 28.0, 14.0, rgba(0x131D36, 0.86));
            ui::text(msg, ui::W * 0.5, 92.0, 14.0, pal::GOLD, true, Align::Center);
        }

        if let Some((tech, lt)) = p.last_tech {
            let y = 122.0 - (1.8 - lt).min(0.3) * 14.0;
            ui::text_outline(tech.label(zh), ui::W * 0.5, y, 24.0, pal::GOLD, Align::Center);
        }

        // Classic PopKart Bottom-Center N2O Charge Bar + 2 Glowing Bottles!
        let nx = 216.0;
        let ny = 434.0;
        for b in 0..2u8 {
            let bx = nx - 58.0 + b as f32 * 28.0;
            let filled = p.nitro_bottles > b;
            ui::panel_border(bx, ny - 10.0, 24.0, 34.0, if filled { pal::CYAN } else { rgba(0x1E293B, 0.72) }, if filled { pal::WHITE } else { rgba(0xFFFFFF, 0.25) });
            ui::text("N2", bx + 12.0, ny + 1.0, 10.5, if filled { pal::INK } else { pal::MUTED }, true, Align::Center);
        }
        ui::rrect(nx + 4.0, ny - 6.0, 206.0, 26.0, 13.0, rgba(0x131D36, 0.80));
        ui::text("N2O", nx + 14.0, ny, 12.0, pal::CYAN, true, Align::Left);
        ui::bar(nx + 48.0, ny + 1.0, 152.0, 12.0, p.nitro_gauge, if p.nitro_active_t > 0.0 { pal::GOLD } else { pal::CYAN });

        // Bottom-Right Bold Outlined Arcade Speedometer (zero heavy box!)
        let kmh = p.kmh(sim.class).round() as u32;
        let spd_col = if p.nitro_active_t > 0.0 {
            pal::CYAN
        } else if p.mini_boost_t > 0.0 {
            pal::GOLD
        } else {
            pal::WHITE
        };
        ui::text_outline(&format!("{kmh:3}"), 580.0, 412.0, 42.0, spd_col, Align::Right);
        ui::text_outline("km/h", 584.0, 434.0, 14.0, pal::GOLD, Align::Left);
        ui::bar(494.0, 456.0, 130.0, 7.0, (kmh as f32 / 270.0).clamp(0.0, 1.0), spd_col);

        // Pause Overlay
        if let Some(sel) = self.pause_sel {
            ui::rrect(0.0, 0.0, ui::W, ui::H, 0.0, rgba(0x020617, 0.65));
            ui::panel_border(180.0, 124.0, 280.0, 232.0, pal::CARD, pal::GOLD);
            ui::text(if zh { "游戏暂停" } else { "PAUSED" }, 320.0, 140.0, 22.0, pal::GOLD, true, Align::Center);
            let assist_s = if zh {
                format!("新手自动小喷: {}", if self.save.novice_boost_assist { "开" } else { "关" })
            } else {
                format!("Auto Mini-Boost: {}", if self.save.novice_boost_assist { "ON" } else { "OFF" })
            };
            let opts = [
                if zh { "继续比赛".into() } else { "Resume".into() },
                assist_s,
                if zh { "重新发车".into() } else { "Restart".into() },
                if zh { "返回主菜单".into() } else { "Quit to Title".into() },
            ];
            for (i, o) in opts.iter().enumerate() {
                let y = 180.0 + i as f32 * 40.0;
                let s = i == sel;
                ui::rrect(204.0, y, 232.0, 32.0, 8.0, if s { pal::GOLD } else { pal::SLATE });
                ui::text(o, 320.0, y + 8.0, 14.0, if s { pal::NAVY } else { pal::CREAM }, true, Align::Center);
            }
            ui::prompts(&[(c.label(Button::A), if zh { "确认" } else { "Select" })]);
        }
    }

    fn draw_minimap(&self, sim: &RaceSession) {
        let mx = 526.0;
        let my = 12.0;
        let mw = 100.0;
        let mh = 96.0;
        ui::panel(mx, my, mw, mh, 0.80);

        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_z = f32::MAX;
        let mut max_z = f32::MIN;
        for seg in sim.track.segs.iter().step_by(4) {
            min_x = min_x.min(seg.pos.x);
            max_x = max_x.max(seg.pos.x);
            min_z = min_z.min(seg.pos.z);
            max_z = max_z.max(seg.pos.z);
        }
        let span = (max_x - min_x).max(max_z - min_z).max(10.0);
        let pad = 12.0;
        let sc = (mw - pad * 2.0) / span;
        let ox = mx + mw * 0.5 - (min_x + max_x) * 0.5 * sc;
        let oy = my + mh * 0.5 - (min_z + max_z) * 0.5 * sc;

        let map_pt = |x: f32, z: f32| ffi::Vector2 { x: ox + x * sc, y: oy + z * sc };
        let step = 4usize;
        let n = sim.track.segs.len();
        unsafe {
            let mut i = 0;
            while i < n {
                let a = sim.track.segs[i].pos;
                let b = sim.track.segs[(i + step) % n].pos;
                ffi::DrawLineEx(map_pt(a.x, a.z), map_pt(b.x, b.z), 2.5, rgba(0xCBD5E1, 0.85));
                i += step;
            }
            for r in sim.racers.iter().rev() {
                if r.eliminated {
                    continue;
                }
                let pt = map_pt(r.pos.x, r.pos.z);
                let col = match r.style {
                    crate::sim::AiStyle::Player => pal::GOLD,
                    crate::sim::AiStyle::Ghost => pal::CYAN,
                    _ => pal::CORAL,
                };
                ffi::DrawCircleV(pt, if r.id == 0 { 4.2 } else { 3.0 }, col);
            }
        }
        // Race coin counter pill beneath minimap
        ui::rrect(mx, my + mh + 6.0, mw, 22.0, 8.0, rgba(0x0F172A, 0.82));
        ui::text(
            &format!("+{} COINS", sim.player().coins_collected),
            mx + mw * 0.5,
            my + mh + 10.0,
            11.5,
            pal::GOLD,
            true,
            Align::Center,
        );
    }

    fn draw_result(&self, c: &Controls) {
        let Some(sim) = &self.sim else { return };
        let Some(out) = &sim.outcome else { return };
        let zh = self.zh();

        ui::rrect(0.0, 0.0, ui::W, ui::H, 0.0, rgba(0x020617, 0.58));
        ui::panel_border(84.0, 42.0, 472.0, 384.0, pal::CARD, pal::GOLD);

        ui::text_shadow(
            if zh { &out.headline_zh } else { &out.headline },
            320.0,
            58.0,
            26.0,
            pal::GOLD,
            true,
            Align::Center,
        );

        let time_s = format_time_ms(out.time_ms);
        ui::text(
            &format!("{}  {}   |   +{} COINS", if zh { "完赛用时" } else { "TIME" }, time_s, out.coins_earned),
            320.0,
            96.0,
            15.5,
            pal::CYAN,
            true,
            Align::Center,
        );

        let mut y = 132.0;
        if out.new_pb {
            ui::pill_tag(if zh { "★ 刷新个人纪录 + 幽灵车已保存!" } else { "★ NEW PERSONAL BEST & GHOST SAVED!" }, 162.0, y, pal::EMERALD, pal::NAVY);
            y += 28.0;
        }
        if let Some((tier, bonus)) = out.license_promoted {
            let txt = if zh {
                format!("🎉 驾照晋级 {}! 奖励 +{bonus} 金币", tier.name(true))
            } else {
                format!("🎉 PROMOTED TO {}! +{bonus} COINS", tier.name(false))
            };
            ui::rrect(112.0, y, 416.0, 30.0, 8.0, pal::GOLD);
            ui::text(&txt, 320.0, y + 7.0, 13.5, pal::NAVY, true, Align::Center);
            y += 38.0;
        }
        if out.ofo_refund_unlocked {
            ui::rrect(112.0, y, 416.0, 28.0, 8.0, rgba(0x10B981, 0.9));
            ui::text(
                if zh { "🏆 成就解锁：199 押金终于退回来了!" } else { "🏆 TROPHY: 199 DEPOSIT FINALLY REFUNDED!" },
                320.0,
                y + 6.0,
                13.0,
                pal::NAVY,
                true,
                Align::Center,
            );
            y += 34.0;
        }
        if out.just_clunked {
            let kart = self.save.active_kart();
            let vdef = self.reg.vehicle(&kart.vehicle_id);
            ui::rrect(108.0, y, 424.0, 56.0, 8.0, rgba(0x9F1239, 0.92));
            ui::text(
                if zh { "⚠ 爱车达到寿命，瞬间变成【报废车】(-20% 速度)!" } else { "⚠ CLUNKER BREAKDOWN! (-20% TOP SPEED)" },
                320.0,
                y + 8.0,
                13.5,
                pal::GOLD,
                true,
                Align::Center,
            );
            ui::text(
                if zh { &vdef.clunker_gag_zh } else { &vdef.clunker_gag },
                320.0,
                y + 30.0,
                11.5,
                pal::CREAM,
                false,
                Align::Center,
            );
            y += 64.0;
        }

        if !out.tour_points_table.is_empty() {
            ui::text(if zh { "巡回赛总积分榜" } else { "WORLD TOUR STANDINGS" }, 320.0, y, 13.0, pal::GOLD, true, Align::Center);
            y += 20.0;
            for (rank, (nm, pts)) in out.tour_points_table.iter().enumerate() {
                ui::text(&format!("{}. {}  —  {} pts", rank + 1, nm, pts), 320.0, y, 12.5, pal::CREAM, false, Align::Center);
                y += 18.0;
            }
        } else {
            let p = sim.player();
            let tech_s = if zh {
                format!("本场技巧统计：小喷 {} · 双喷 {} · 断位 {} · 拖漂 {}", p.mini_count, p.double_count, p.cut_count, p.drag_count)
            } else {
                format!("TECHNIQUES: Mini {} · Double {} · Cut {} · Drag {}", p.mini_count, p.double_count, p.cut_count, p.drag_count)
            };
            ui::text(&tech_s, 320.0, y.max(255.0), 12.5, pal::MUTED, false, Align::Center);
        }

        let btn0 = if out.tour_round_done && !out.tour_finished {
            if zh { "下一轮赛事" } else { "Next Round" }
        } else {
            if zh { "再来一局" } else { "Race Again" }
        };
        let btns = [
            btn0,
            if zh { "去车库改装/买车" } else { "Open Garage" },
            if zh { "返回主菜单" } else { "Main Menu" },
        ];
        for (i, b) in btns.iter().enumerate() {
            let bx = 104.0 + i as f32 * 148.0;
            let sel = i == self.result_sel;
            ui::rrect(bx, 372.0, 136.0, 36.0, 8.0, if sel { pal::GOLD } else { pal::SLATE });
            ui::text(b, bx + 68.0, 382.0, 13.0, if sel { pal::NAVY } else { pal::CREAM }, true, Align::Center);
        }

        ui::prompts(&[(c.label(Button::A), if zh { "确认" } else { "Confirm" })]);
    }
}
