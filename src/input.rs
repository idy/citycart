//! Gizlet handheld/web/desktop controls via `gizlet-device-input v2.0.0`,
//! with PopKart keyboard shortcuts (`Shift` drift, `Ctrl`/`Space` nitro, `R` reset)
//! and Gizlet OS `/dev/input` mtime gating to prevent 2-second scan hitches.

use crate::sim::RaceInput;
use gizlet_device_input::{self as device, Frame, InputConfig};
use raylib_sys::{self as ffi, KeyboardKey as K};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L1,
    R1,
    L2,
    R2,
    Select,
    Start,
    L3,
    R3,
}

const BUTTONS: usize = device::BUTTONS;
const DIRS: [Button; 4] = [Button::Up, Button::Down, Button::Left, Button::Right];
const STEER: f32 = 0.55;

fn repeat(held: f32, down: bool, dt: f32) -> (f32, bool) {
    const FIRST: f32 = 0.36;
    const EVERY: f32 = 0.11;
    if !down {
        return (0.0, false);
    }
    let now = held + dt;
    let fires = held >= FIRST && ((held - FIRST) / EVERY).floor() != ((now - FIRST) / EVERY).floor();
    (now, fires)
}

pub struct Controls {
    input: device::Input,
    cur: [bool; BUTTONS],
    raw_dpad: [bool; 4], // true D-pad only (without analog stick bleed)
    prev: [bool; BUTTONS],
    taps: [bool; BUTTONS],
    held: [f32; 4],
    repeat: [bool; 4],
    stick: (f32, f32),
    swap_ab: bool,
    #[cfg(all(target_os = "linux", feature = "gizlet-os"))]
    evdev_mtime: Option<std::time::SystemTime>,
    #[cfg(all(target_os = "linux", feature = "gizlet-os"))]
    evdev_checked: f64,
    #[cfg(all(target_os = "linux", feature = "gizlet-os"))]
    evdev_scan_time: f64,
}

impl Controls {
    pub fn new() -> Self {
        let swap = std::env::var("GIZLET_SWAP_AB").is_ok_and(|v| v == "1");
        let mut config = InputConfig::load_mapping();
        config.swap_ab(swap);
        let swap_ab = swap && !config.from_file;
        Self {
            input: device::Input::new(config),
            cur: [false; BUTTONS],
            raw_dpad: [false; 4],
            prev: [false; BUTTONS],
            taps: [false; BUTTONS],
            held: [0.0; 4],
            repeat: [false; 4],
            stick: (0.0, 0.0),
            swap_ab,
            #[cfg(all(target_os = "linux", feature = "gizlet-os"))]
            evdev_mtime: None,
            #[cfg(all(target_os = "linux", feature = "gizlet-os"))]
            evdev_checked: -10.0,
            #[cfg(all(target_os = "linux", feature = "gizlet-os"))]
            evdev_scan_time: 0.0,
        }
    }

    pub fn poll(&mut self, dt: f32, time: f64) {
        #[cfg(all(target_os = "linux", feature = "gizlet-os"))]
        let read_time = {
            if time - self.evdev_checked >= 2.0 {
                self.evdev_checked = time;
                let mtime = std::fs::metadata("/dev/input").and_then(|m| m.modified()).ok();
                if self.evdev_mtime.is_none() {
                    self.evdev_mtime = mtime;
                } else if mtime != self.evdev_mtime {
                    self.evdev_mtime = mtime;
                    self.evdev_scan_time += 3.0;
                }
            }
            self.evdev_scan_time
        };
        #[cfg(not(all(target_os = "linux", feature = "gizlet-os")))]
        let read_time = time;

        let frame = self.input.read(read_time);
        self.apply_frame(&frame, dt);
    }

    fn apply_frame(&mut self, frame: &Frame, dt: f32) {
        let mut buttons = frame.mapped.buttons;
        self.raw_dpad = [
            buttons[Button::Up as usize],
            buttons[Button::Down as usize],
            buttons[Button::Left as usize],
            buttons[Button::Right as usize],
        ];
        self.stick = frame.mapped.sticks[0];
        let steer = STEER.max(self.input.config.deadzone[0]);
        let raw = frame.mapped.raw[0];
        for (b, on) in [
            (Button::Up, raw.1 < -steer),
            (Button::Down, raw.1 > steer),
            (Button::Left, raw.0 < -steer),
            (Button::Right, raw.0 > steer),
        ] {
            buttons[b as usize] |= on;
        }
        self.prev = self.cur;
        self.cur = buttons;
        self.taps = frame.presses;
        for (i, d) in DIRS.iter().enumerate() {
            (self.held[i], self.repeat[i]) = repeat(self.held[i], self.cur[*d as usize], dt);
        }
    }

    pub fn down(&self, b: Button) -> bool {
        self.cur[b as usize]
    }

    pub fn pressed(&self, b: Button) -> bool {
        (self.cur[b as usize] && !self.prev[b as usize]) || self.taps[b as usize]
    }

    pub fn nav(&self, b: Button) -> bool {
        self.pressed(b) || DIRS.iter().position(|d| *d == b).is_some_and(|i| self.repeat[i])
    }

    pub fn label(&self, b: Button) -> &'static str {
        match (b, self.swap_ab) {
            (Button::A, false) | (Button::B, true) => "A",
            (Button::A, true) | (Button::B, false) => "B",
            (Button::X, _) => "X",
            (Button::Y, _) => "Y",
            (Button::L1, _) => "L1",
            (Button::R1, _) => "R1",
            (Button::Start, _) => "Start",
            (Button::Select, _) => "Select",
            _ => "",
        }
    }

    /// Reads PopKart racing controls combining Gizlet handheld buttons + classic desktop keys.
    /// Analog stick diagonals never accidentally trigger Brake!
    pub fn race_input(&self) -> RaceInput {
        let mut steer = 0i8;
        if self.raw_dpad[2] || self.stick.0 < -0.22 {
            steer -= 1;
        }
        if self.raw_dpad[3] || self.stick.0 > 0.22 {
            steer += 1;
        }
        let (kb_shift, kb_ctrl, kb_r, kb_e) = if !cfg!(feature = "gizlet-os") {
            unsafe {
                (
                    ffi::IsKeyDown(K::KEY_LEFT_SHIFT as i32) || ffi::IsKeyDown(K::KEY_RIGHT_SHIFT as i32),
                    ffi::IsKeyDown(K::KEY_LEFT_CONTROL as i32) || ffi::IsKeyDown(K::KEY_RIGHT_CONTROL as i32),
                    ffi::IsKeyPressed(K::KEY_R as i32),
                    ffi::IsKeyDown(K::KEY_E as i32),
                )
            }
        } else {
            (false, false, false, false)
        };
        let throttle = self.down(Button::A) || self.raw_dpad[0] || self.down(Button::R2);
        let brake = self.raw_dpad[1] || self.down(Button::L2);
        let drift = self.down(Button::B) || self.down(Button::L1) || kb_shift;
        let nitro = self.down(Button::X) || self.down(Button::R1) || kb_ctrl;
        let reset = self.pressed(Button::Y) || kb_r;
        let drs = self.down(Button::R1) || self.down(Button::X) || kb_e;
        RaceInput { steer, throttle, brake, drift, nitro, reset, drs }
    }
}
