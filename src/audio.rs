//! Procedural zero-asset Web/Desktop/Handheld arcade sound effects synthesized
//! once in memory via `LoadSoundFromWave` (zero disk I/O, safe when muted/headless).

use crate::sim::SfxEvent;
use raylib_sys::{self as ffi, Sound, Wave};
use std::f32::consts::TAU;

pub struct AudioBank {
    enabled: bool,
    beep: Sound,
    go: Sound,
    mini: Sound,
    double_b: Sound,
    nitro: Sound,
    coin: Sound,
    gate: Sound,
    scrape: Sound,
    cough: Sound,
    pit: Sound,
    lap: Sound,
    finish: Sound,
    click: Sound,
    ui_move: Sound,
    ui_ok: Sound,
    ui_back: Sound,
    ui_buy: Sound,
    ui_stamp: Sound,
    ui_whoosh: Sound,
}

/// Menu sounds.
#[derive(Clone, Copy, Debug)]
pub enum Ui {
    Move,
    Ok,
    Back,
    Buy,
    Stamp,
    Whoosh,
}

fn synth_sound(dur_s: f32, f: impl Fn(f32, f32) -> f32) -> Sound {
    let rate = 22050u32;
    let count = ((dur_s * rate as f32) as usize).max(64);
    let mut pcm = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / rate as f32;
        let u = i as f32 / count as f32;
        let sample = (f(t, u).clamp(-1.0, 1.0) * 26000.0) as i16;
        pcm.push(sample);
    }
    unsafe {
        let wave = Wave {
            frameCount: count as u32,
            sampleRate: rate,
            sampleSize: 16,
            channels: 1,
            data: pcm.as_mut_ptr().cast(),
        };
        ffi::LoadSoundFromWave(wave)
    }
}

impl AudioBank {
    pub fn new(ready: bool) -> Self {
        if !ready {
            return Self {
                enabled: false,
                beep: Sound::default(),
                go: Sound::default(),
                mini: Sound::default(),
                double_b: Sound::default(),
                nitro: Sound::default(),
                coin: Sound::default(),
                gate: Sound::default(),
                scrape: Sound::default(),
                cough: Sound::default(),
                pit: Sound::default(),
                lap: Sound::default(),
                finish: Sound::default(),
                click: Sound::default(),
                ui_move: Sound::default(),
                ui_ok: Sound::default(),
                ui_back: Sound::default(),
                ui_buy: Sound::default(),
                ui_stamp: Sound::default(),
                ui_whoosh: Sound::default(),
            };
        }
        Self {
            enabled: true,
            beep: synth_sound(0.14, |t, u| (TAU * 520.0 * t).sin() * (1.0 - u) * 0.45),
            go: synth_sound(0.28, |t, u| {
                ((TAU * 880.0 * t).sin() + 0.5 * (TAU * 1320.0 * t).sin()) * (1.0 - u) * 0.4
            }),
            mini: synth_sound(0.22, |t, u| {
                (TAU * (380.0 + u * 620.0) * t).sin() * (1.0 - u * 0.85) * 0.42
            }),
            double_b: synth_sound(0.32, |t, u| {
                let freq = if u < 0.4 { 480.0 + u * 800.0 } else { 720.0 + u * 900.0 };
                (TAU * freq * t).sin() * (1.0 - u * 0.8) * 0.45
            }),
            nitro: synth_sound(0.45, |t, u| {
                let noise = ((t * 17923.0).sin() * 43758.5453).fract() * 2.0 - 1.0;
                ((TAU * (220.0 + u * 540.0) * t).sin() * 0.5 + noise * 0.28) * (1.0 - u * 0.7) * 0.45
            }),
            coin: synth_sound(0.16, |t, u| {
                let f = if u < 0.35 { 988.0 } else { 1318.5 };
                (TAU * f * t).sin() * (1.0 - u) * 0.42
            }),
            gate: synth_sound(0.24, |t, u| {
                let f = if u < 0.5 { 660.0 } else { 990.0 };
                (TAU * f * t).sin() * (1.0 - u * 0.8) * 0.45
            }),
            scrape: synth_sound(0.18, |t, u| {
                let noise = ((t * 9811.0).sin() * 21317.1).fract() * 2.0 - 1.0;
                noise * (1.0 - u) * 0.28
            }),
            cough: synth_sound(0.26, |t, u| {
                let pulse = if (u * 5.0).fract() < 0.45 { 1.0 } else { 0.15 };
                (TAU * (110.0 - u * 45.0) * t).sin() * pulse * (1.0 - u) * 0.42
            }),
            pit: synth_sound(0.34, |t, u| {
                let f = if u < 0.33 {
                    523.0
                } else if u < 0.66 {
                    659.0
                } else {
                    784.0
                };
                (TAU * f * t).sin() * (1.0 - u * 0.6) * 0.45
            }),
            lap: synth_sound(0.30, |t, u| {
                let f = if u < 0.5 { 784.0 } else { 1046.5 };
                (TAU * f * t).sin() * (1.0 - u * 0.7) * 0.45
            }),
            finish: synth_sound(0.55, |t, u| {
                let f = if u < 0.25 {
                    523.2
                } else if u < 0.5 {
                    659.2
                } else if u < 0.75 {
                    784.0
                } else {
                    1046.5
                };
                ((TAU * f * t).sin() + 0.35 * (TAU * f * 1.5 * t).sin()) * (1.0 - u * 0.55) * 0.40
            }),
            click: synth_sound(0.06, |t, u| (TAU * 720.0 * t).sin() * (1.0 - u) * 0.32),
            ui_move: synth_sound(0.045, |t, u| (TAU * 1180.0 * t).sin() * (1.0 - u).powi(2) * 0.30),
            ui_ok: synth_sound(0.16, |t, u| {
                let f = if u < 0.4 { 880.0 } else { 1318.5 };
                ((TAU * f * t).sin() + 0.3 * (TAU * f * 2.0 * t).sin()) * (1.0 - u) * 0.36
            }),
            ui_back: synth_sound(0.12, |t, u| (TAU * (620.0 - 260.0 * u) * t).sin() * (1.0 - u) * 0.30),
            ui_buy: synth_sound(0.42, |t, u| {
                let f = [1046.5, 1318.5, 1568.0, 2093.0][((u * 4.0) as usize).min(3)];
                (TAU * f * t).sin() * (1.0 - u * 0.7) * 0.34
            }),
            ui_stamp: synth_sound(0.34, |t, u| {
                let noise = ((t * 12011.0).sin() * 31871.3).fract() * 2.0 - 1.0;
                let thump = (TAU * (95.0 - 50.0 * u) * t).sin();
                (thump * 0.8 + noise * 0.5 * (1.0 - u).powi(6)) * (1.0 - u).powi(2) * 0.55
            }),
            ui_whoosh: synth_sound(0.30, |t, u| {
                let noise = ((t * 7919.0).sin() * 15731.7).fract() * 2.0 - 1.0;
                noise * (u * (1.0 - u) * 4.0) * 0.22
            }),
        }
    }

    pub fn play_click(&self) {
        if self.enabled {
            unsafe { ffi::PlaySound(self.click) };
        }
    }

    pub fn ui(&self, kind: Ui) {
        if !self.enabled {
            return;
        }
        let s = match kind {
            Ui::Move => self.ui_move,
            Ui::Ok => self.ui_ok,
            Ui::Back => self.ui_back,
            Ui::Buy => self.ui_buy,
            Ui::Stamp => self.ui_stamp,
            Ui::Whoosh => self.ui_whoosh,
        };
        unsafe { ffi::PlaySound(s) };
    }

    pub fn play(&self, ev: SfxEvent) {
        if !self.enabled {
            return;
        }
        let s = match ev {
            SfxEvent::CountdownBeep => self.beep,
            SfxEvent::CountdownGo => self.go,
            SfxEvent::MiniBoost => self.mini,
            SfxEvent::DoubleBoost => self.double_b,
            SfxEvent::NitroFire => self.nitro,
            SfxEvent::CoinPickup => self.coin,
            SfxEvent::GatePass => self.gate,
            SfxEvent::WallScrape => self.scrape,
            SfxEvent::ClunkerCough => self.cough,
            SfxEvent::PitComplete => self.pit,
            SfxEvent::LapChime => self.lap,
            SfxEvent::FinishFanfare => self.finish,
        };
        unsafe { ffi::PlaySound(s) };
    }
}

impl Drop for AudioBank {
    fn drop(&mut self) {
        if !self.enabled {
            return;
        }
        unsafe {
            for s in [
                self.beep,
                self.go,
                self.mini,
                self.double_b,
                self.nitro,
                self.coin,
                self.gate,
                self.scrape,
                self.cough,
                self.pit,
                self.lap,
                self.finish,
                self.click,
                self.ui_move,
                self.ui_ok,
                self.ui_back,
                self.ui_buy,
                self.ui_stamp,
                self.ui_whoosh,
            ] {
                ffi::UnloadSound(s);
            }
        }
    }
}
