//! The Gear tab previews a single change. A commits it; a test drive
//! borrows that choice while keeping the saved vehicle unchanged.
use super::*;
use crate::economy::Cosmetics;
use crate::registry::{cosmetics::Series, VehicleDef};

const NUMBER: usize = 0;
const RIM: usize = 1;
const VINYL: usize = 2;
const HELMET: usize = 3;
const OPTIONS: [usize; 4] = [101, 2, 5, 5];

fn available(row: usize, vehicle: &VehicleDef) -> bool {
    match row {
        NUMBER | VINYL => !vehicle.body_kits.is_empty(),
        RIM => !vehicle.bicycle(),
        HELMET => vehicle.has_rider(),
        _ => false,
    }
}

fn next_row(row: usize, step: usize, def: &VehicleDef) -> usize {
    let mut row = row;
    for _ in 0..OPTIONS.len() {
        row = (row + step) % OPTIONS.len();
        if available(row, def) {
            return row;
        }
    }
    row
}

fn current(style: Cosmetics, row: usize) -> usize {
    match row {
        NUMBER => style.number.map_or(0, |n| if n == 0 { 100 } else { n as usize }),
        RIM => usize::from(style.rim),
        VINYL => style.vinyl.map_or(0, |s| s as usize + 1),
        _ => style.helmet.map_or(0, |s| s as usize + 1),
    }
}

fn preview(mut look: Cosmetics, row: usize, col: usize) -> Cosmetics {
    let series = || col.checked_sub(1).and_then(|i| Series::ALL.get(i).copied());
    match row {
        NUMBER => look.number = (col > 0).then_some((col % 100) as u8),
        RIM => look.rim = col != 0,
        VINYL => look.vinyl = series(),
        HELMET => look.helmet = series(),
        _ => {}
    }
    look
}

impl App {
    pub(super) fn gear_active(&self) -> bool {
        self.screen == Screen::Garage && self.garage_tab == GEAR_TAB
    }
    pub(super) fn gear_preview(&self) -> Cosmetics {
        preview(self.save.active_kart().cosmetics, self.garage_row, self.garage_col)
    }

    fn gear_locked(&self) -> Option<Series> {
        let look = self.gear_preview();
        let choice = match self.garage_row {
            VINYL => look.vinyl,
            HELMET => look.helmet,
            _ => None,
        };
        choice.filter(|s| !self.save.won_cups.contains(s.cup()))
    }

    pub(super) fn enter_gear(&mut self) {
        let kart = self.save.active_kart();
        self.garage_row = next_row(HELMET, 1, self.reg.vehicle(&kart.vehicle_id));
        self.garage_col = current(kart.cosmetics, self.garage_row);
        self.gear_closeup = true;
    }

    pub(super) fn update_gear(&mut self, c: &Controls) {
        if c.pressed(Button::B) {
            self.audio.ui(Ui::Back);
            self.go_screen(Screen::Title);
            return;
        }
        let up = c.nav(Button::Up);
        if up || c.nav(Button::Down) {
            let kart = self.save.active_kart();
            self.garage_row = next_row(
                self.garage_row,
                if up { 3 } else { 1 },
                self.reg.vehicle(&kart.vehicle_id),
            );
            self.garage_col = current(kart.cosmetics, self.garage_row);
            self.moved();
        }
        let count = OPTIONS[self.garage_row];
        if c.nav(Button::Left) || c.nav(Button::Right) {
            let step = if c.nav(Button::Left) { count - 1 } else { 1 };
            self.garage_col = (self.garage_col + step) % count;
            self.moved();
        }
        if c.pressed(Button::X) {
            match self.garage_row {
                NUMBER => self.garage_col = (self.garage_col + 9) % 100 + 1,
                HELMET => self.gear_closeup = !self.gear_closeup,
                _ => return,
            }
            self.moved();
        }
        if c.pressed(Button::A) || c.pressed(Button::Y) {
            if let Some(series) = self.gear_locked() {
                self.audio.ui(Ui::Back);
                let name = series.cup_name(self.zh());
                self.notify(if self.zh() {
                    format!("赢得{name}后解锁")
                } else {
                    format!("Win the {name} to unlock")
                });
                return;
            }
            if c.pressed(Button::Y) {
                self.audio.ui(Ui::Ok);
                self.go_race(RaceMode::DriftLab, "drift_lab", None, None);
            } else if self.save.equip_cosmetics(&self.reg, self.gear_preview()) {
                self.audio.ui(Ui::Ok);
                self.focus_t = 0.;
            }
        }
    }

    pub(super) fn gear_camera(&self) -> ShowCam {
        let bike = self.reg.vehicle(&self.save.active_kart().vehicle_id).bicycle();
        match self.garage_row {
            HELMET if self.gear_closeup => ShowCam {
                x: 0.37,
                y: 1.10,
                tgt_y: 1.10,
                dist: 5.9,
                fov: 14.0,
            },
            NUMBER => ShowCam {
                x: 0.83,
                y: 3.09,
                tgt_y: 0.52,
                dist: 3.65,
                fov: 34.0,
            },
            HELMET if bike => ShowCam {
                x: 0.87,
                y: 1.88,
                tgt_y: 1.04,
                dist: 4.92,
                fov: 35.0,
            },
            _ => ShowCam {
                x: 0.89,
                y: 1.42,
                tgt_y: 0.72,
                dist: 5.45,
                fov: 34.0,
            },
        }
    }

    pub(super) fn gear_yaw(&self, cam: ShowCam) -> f32 {
        let turn = self.orbit_yaw.sin();
        cam.x.atan2(cam.dist)
            + match self.garage_row {
                NUMBER => 0.28 * turn,
                RIM | VINYL => 1.39 + 0.25 * turn,
                HELMET if self.gear_closeup => 0.26 + 0.45 * turn,
                _ => 0.71 + 0.51 * turn,
            }
    }

    pub(super) fn draw_gear(&self, c: &Controls) {
        let zh = self.zh();
        let kart = self.save.active_kart();
        let vehicle = self.reg.vehicle(&kart.vehicle_id);
        let look = self.gear_preview();
        let locked = self.gear_locked();
        let titles = if zh {
            ["车头号码", "轮圈线", "赛区贴花", "车手头盔"]
        } else {
            ["RACE NO.", "RIM BAND", "LIVERY", "HELMET"]
        };
        let off = if zh { "无" } else { "Off" };
        let (x, w) = (414., 200.);
        self.slide_in(0.09, 240., 0., || {
            for (row, title) in titles.iter().enumerate() {
                let enabled = available(row, vehicle);
                let on = self.garage_row == row;
                let equipped = current(look, row) == current(kart.cosmetics, row);
                let color = if on { rgb(0x20489F) } else { rgba(0x16234A, 0.96) };
                let (px, py, pw, _) = ui::plate(
                    x,
                    64. + row as f32 * 77.,
                    w,
                    62.,
                    Plate::new(color).focus(self.focus(on) * 0.35).dim(!enabled),
                    self.time_s,
                );
                ui::text(
                    title,
                    px + 14.,
                    py + 6.,
                    11.,
                    if on { pal::GOLD } else { pal::MUTED },
                    true,
                    Align::Left,
                );
                let label = if !enabled {
                    if zh {
                        "此车型不适用".into()
                    } else {
                        "Unavailable".into()
                    }
                } else {
                    match row {
                        NUMBER => look.number.map_or_else(|| off.into(), |n| format!("{n:02}")),
                        RIM => {
                            if look.rim {
                                if zh {
                                    "金色 / 冰蓝".into()
                                } else {
                                    "Gold / Ice".into()
                                }
                            } else {
                                off.into()
                            }
                        }
                        VINYL => look.vinyl.map_or(off, |s| s.item_name(false, zh)).into(),
                        _ => look.helmet.map_or(off, |s| s.item_name(true, zh)).into(),
                    }
                };
                if enabled && current(look, row) != 0 {
                    let state = match (equipped, on && locked.is_some(), zh) {
                        (true, _, true) => "已装备",
                        (true, _, false) => "SET",
                        (_, true, true) => "未解锁",
                        (_, true, false) => "LOCKED",
                        (_, _, true) => "预览",
                        (_, _, false) => "PREVIEW",
                    };
                    let ink = if equipped {
                        pal::EMERALD
                    } else if locked.is_some() {
                        pal::CORAL
                    } else {
                        pal::CYAN
                    };
                    ui::text(state, px + pw - 14., py + 6., 10.5, ink, true, Align::Right);
                }
                if on {
                    arrow(px + 21., py + 39., -1., pal::GOLD);
                    arrow(px + pw - 21., py + 39., 1., pal::GOLD);
                }
                ui::text(
                    &label,
                    px + pw * 0.5,
                    py + 28.,
                    if enabled { 16. } else { 12. },
                    if enabled { pal::WHITE } else { pal::MUTED },
                    true,
                    Align::Center,
                );
            }
            let status = if let Some(series) = locked {
                let name = series.cup_name(zh);
                if zh {
                    format!("赢得{name}后解锁")
                } else {
                    format!("Win the {name}")
                }
            } else if look == kart.cosmetics {
                if zh {
                    "当前外观".into()
                } else {
                    "Current look".into()
                }
            } else if zh {
                "免费换装".into()
            } else {
                "Free to equip".into()
            };
            ui::plate(x, 377., w, 35., Plate::dark(), self.time_s);
            ui::text(
                &status,
                x + w * 0.5,
                386.,
                12.,
                if locked.is_some() { pal::GOLD } else { pal::CYAN },
                true,
                Align::Center,
            );
        });
        let mut hints = vec![("◀▶", if zh { "预览" } else { "Preview" })];
        if self.garage_row == NUMBER {
            hints.push((c.label(Button::X), "+10"));
        }
        if self.garage_row == HELMET {
            let label = match (self.gear_closeup, zh) {
                (true, true) => "全车",
                (true, false) => "Ride",
                (false, true) => "近看",
                (false, false) => "Face",
            };
            hints.push((c.label(Button::X), label));
        }
        if locked.is_none() {
            hints.push((c.label(Button::A), if zh { "装备" } else { "Apply" }));
            hints.push((c.label(Button::Y), if zh { "试驾" } else { "Test" }));
        }
        hints.push((c.label(Button::B), if zh { "返回" } else { "Back" }));
        ui::hint_bar(&hints);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cosmetics_cycle_without_crossing_vehicle_layouts() {
        let reg = Registry::load().unwrap();
        let kart = reg.vehicle("kart_base");
        let bike = reg.vehicle("ofo199");
        let closed = reg.vehicle("tofu86");
        for row in 0..4 {
            assert!(available(row, kart));
            assert_eq!(available(row, bike), row == HELMET);
            assert_eq!(available(row, closed), row == RIM);
            for col in 0..OPTIONS[row] {
                let style = preview(Cosmetics::default(), row, col);
                assert_eq!(current(style, row), col);
                assert_eq!(style.fitted(kart), style);
                if row != RIM {
                    assert_eq!(style.fitted(closed), Cosmetics::default());
                }
                if row != HELMET {
                    assert_eq!(style.fitted(bike), Cosmetics::default());
                }
            }
        }
        assert_eq!(next_row(HELMET, 1, bike), HELMET);
        assert_eq!(next_row(HELMET, 1, closed), RIM);
        assert_eq!(preview(Cosmetics::default(), NUMBER, 100).number, Some(0));
    }
}
