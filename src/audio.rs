//! Procedural audio, all synthesized in memory (no audio files shipped).
//!
//! - One-shot race effects and menu sounds: short waves made once with
//!   `LoadSoundFromWave`.
//! - Loops: the player's engine, tyre squeal, the nearest rival's engine and
//!   the lobby / race music. Each is rendered to an in-memory WAV and played as
//!   a raylib music stream, so the engine can be pitched with speed. The two
//!   songs are rendered on a background thread at startup (inline on the web).
//!
//! Everything is a no-op when the audio device is missing (hidden captures,
//! `CITYCART_MUTE=1`).

use crate::sim::SfxEvent;
use raylib_sys::{self as ffi, Music, Sound, Wave};
use std::f32::consts::TAU;

const RATE: u32 = 22_050;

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

/// Which song plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Menu,
    Race,
}

/// What the race sounds like this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct EngineMix {
    /// Engine running (a race is on screen and not finished).
    pub on: bool,
    /// Player speed as a fraction of the kart's top speed (boosts go above 1).
    pub speed: f32,
    pub throttle: bool,
    /// Tyre squeal amount 0..1 (drifting, wall slides).
    pub squeal: f32,
    /// Nearest rival: (closeness 0..1, its speed fraction).
    pub rival: Option<(f32, f32)>,
}

/// A looping music stream over an in-memory WAV.
struct Loop {
    music: Music,
    _wav: Vec<u8>,
    started: bool,
    playing: bool,
    vol: f32,
}

impl Loop {
    fn load(wav: Vec<u8>) -> Option<Loop> {
        let mut music = unsafe { ffi::LoadMusicStreamFromMemory(c".wav".as_ptr(), wav.as_ptr(), wav.len() as i32) };
        if !unsafe { ffi::IsMusicValid(music) } {
            return None;
        }
        music.looping = true;
        Some(Loop {
            music,
            _wav: wav,
            started: false,
            playing: false,
            vol: 0.0,
        })
    }

    /// Eases the volume toward `target` at `rate` per second, applies `pitch`
    /// and keeps the stream fed; pauses it once silent.
    fn drive(&mut self, target: f32, rate: f32, pitch: f32, dt: f32) {
        let step = rate * dt;
        self.vol += (target - self.vol).clamp(-step, step);
        unsafe {
            if self.vol > 0.003 {
                if !self.playing {
                    if self.started {
                        ffi::ResumeMusicStream(self.music);
                    } else {
                        ffi::PlayMusicStream(self.music);
                        self.started = true;
                    }
                    self.playing = true;
                }
                ffi::SetMusicVolume(self.music, self.vol);
                ffi::SetMusicPitch(self.music, pitch.clamp(0.25, 3.0));
                ffi::UpdateMusicStream(self.music);
            } else if self.playing {
                ffi::PauseMusicStream(self.music);
                self.playing = false;
            }
        }
    }
}

impl Drop for Loop {
    fn drop(&mut self) {
        unsafe { ffi::UnloadMusicStream(self.music) };
    }
}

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
    engine: Option<Loop>,
    rival: Option<Loop>,
    squeal: Option<Loop>,
    lobby: Option<Loop>,
    race: Option<Loop>,
    #[cfg(not(target_os = "emscripten"))]
    pending_songs: Option<std::thread::JoinHandle<[Vec<u8>; 2]>>,
    music_on: bool,
}

fn synth_sound(dur_s: f32, f: impl Fn(f32, f32) -> f32) -> Sound {
    let rate = RATE;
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

fn render_songs() -> [Vec<u8>; 2] {
    [
        wav_bytes(&to_pcm(&lobby_song(), 0.82), RATE),
        wav_bytes(&to_pcm(&race_song(), 0.82), RATE),
    ]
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
                engine: None,
                rival: None,
                squeal: None,
                lobby: None,
                race: None,
                #[cfg(not(target_os = "emscripten"))]
                pending_songs: None,
                music_on: true,
            };
        }
        #[cfg(not(target_os = "emscripten"))]
        let pending_songs = std::thread::Builder::new()
            .name("citycart-music".into())
            .spawn(render_songs)
            .ok();
        #[cfg(target_os = "emscripten")]
        let [lobby_wav, race_wav] = render_songs();
        let engine_wav = wav_bytes(&to_pcm(&engine_loop(), 0.9), RATE);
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
            rival: Loop::load(engine_wav.clone()),
            engine: Loop::load(engine_wav),
            squeal: Loop::load(wav_bytes(&to_pcm(&squeal_loop(), 0.8), RATE)),
            #[cfg(not(target_os = "emscripten"))]
            lobby: None,
            #[cfg(not(target_os = "emscripten"))]
            race: None,
            #[cfg(target_os = "emscripten")]
            lobby: Loop::load(lobby_wav),
            #[cfg(target_os = "emscripten")]
            race: Loop::load(race_wav),
            #[cfg(not(target_os = "emscripten"))]
            pending_songs,
            music_on: true,
        }
    }

    pub fn set_music_on(&mut self, on: bool) {
        self.music_on = on;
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

    /// Feeds the loops once per frame: music for `scene`, engine and tyres
    /// from `mix`. `quiet` (pause menu) stops the kart and lowers the music.
    pub fn frame(&mut self, dt: f32, scene: Scene, mix: &EngineMix, quiet: bool) {
        if !self.enabled {
            return;
        }
        #[cfg(not(target_os = "emscripten"))]
        if self.pending_songs.as_ref().is_some_and(|h| h.is_finished()) {
            if let Some(Ok([lobby, race])) = self.pending_songs.take().map(|h| h.join()) {
                self.lobby = Loop::load(lobby);
                self.race = Loop::load(race);
            }
        }
        let m = if self.music_on { 1.0 } else { 0.0 };
        let (lobby_v, race_v) = match scene {
            Scene::Menu => (0.42 * m, 0.0),
            Scene::Race => (0.0, if quiet { 0.10 } else { 0.24 } * m),
        };
        if let Some(l) = &mut self.lobby {
            l.drive(lobby_v, 0.9, 1.0, dt);
        }
        if let Some(l) = &mut self.race {
            l.drive(race_v, 0.9, 1.0, dt);
        }

        let live = mix.on && !quiet;
        let s = mix.speed.clamp(0.0, 1.6);
        let gas = if mix.throttle { 1.0 } else { 0.0 };
        let engine_v = if live {
            0.15 + 0.10 * s.min(1.0) + 0.07 * gas
        } else {
            0.0
        };
        if let Some(l) = &mut self.engine {
            l.drive(engine_v, 2.5, 0.55 + 0.95 * s + 0.06 * gas, dt);
        }
        let squeal_v = if live {
            0.22 * mix.squeal.clamp(0.0, 1.0) * s.min(1.0)
        } else {
            0.0
        };
        if let Some(l) = &mut self.squeal {
            l.drive(squeal_v, 4.0, 0.9 + 0.3 * s, dt);
        }
        let (rival_v, rival_p) = match mix.rival {
            Some((near, rs)) if live => (0.13 * near.clamp(0.0, 1.0), 0.6 + 0.95 * rs.clamp(0.0, 1.6)),
            _ => (0.0, 1.0),
        };
        if let Some(l) = &mut self.rival {
            l.drive(rival_v, 3.0, rival_p, dt);
        }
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

// ---------------------------------------------------------------------------
// Loop synthesis. Every loop is exactly periodic: tones use whole numbers of
// cycles per loop, noise comes from a table of the loop's length, filters run
// over two periods and keep the second, and notes that ring past the end wrap
// to the start.
// ---------------------------------------------------------------------------

/// Little-endian 16-bit mono PCM WAV file.
pub fn wav_bytes(pcm: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Scales `buf` so its peak sits at `gain` of full scale.
pub fn to_pcm(buf: &[f32], gain: f32) -> Vec<i16> {
    let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-6);
    let k = gain.clamp(0.0, 1.0) * 32767.0 / peak;
    buf.iter()
        .map(|v| (v * k).round().clamp(-32767.0, 32767.0) as i16)
        .collect()
}

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn noise_table(n: usize, seed: u32) -> Vec<f32> {
    let mut r = Rng(seed);
    (0..n).map(|_| r.next()).collect()
}

/// One-pole low-pass at `fc` Hz over a periodic signal.
fn lowpass_periodic(x: &[f32], fc: f32) -> Vec<f32> {
    let a = 1.0 - (-TAU * fc / RATE as f32).exp();
    let n = x.len();
    let mut y = 0.0;
    let mut out = vec![0.0; n];
    for i in 0..2 * n {
        y += a * (x[i % n] - y);
        if i >= n {
            out[i - n] = y;
        }
    }
    out
}

/// Band-pass (RBJ biquad, constant peak gain) around `f0` over a periodic signal.
fn bandpass_periodic(x: &[f32], f0: f32, q: f32) -> Vec<f32> {
    let w0 = TAU * f0 / RATE as f32;
    let alpha = w0.sin() / (2.0 * q);
    let a0 = 1.0 + alpha;
    let (b0, b2) = (alpha / a0, -alpha / a0);
    let (a1, a2) = (-2.0 * w0.cos() / a0, (1.0 - alpha) / a0);
    let n = x.len();
    let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut out = vec![0.0; n];
    for i in 0..2 * n {
        let x0 = x[i % n];
        let y0 = b0 * x0 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x0;
        y2 = y1;
        y1 = y0;
        if i >= n {
            out[i - n] = y0;
        }
    }
    out
}

/// One second of buzzy kart engine at 110 Hz; pitched with speed in game.
pub fn engine_loop() -> Vec<f32> {
    let n = RATE as usize;
    let f0 = 110.0;
    let noise = noise_table(n, 0x1234_5678);
    let raw: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let saw = 2.0 * (t * f0).fract() - 1.0;
            // A firing thump every other cycle gives the two-stroke rattle.
            let fire = (t * f0 * 0.5).fract();
            let thump = (-fire * 10.0).exp() * 2.0 - 0.2;
            let sub = (TAU * f0 * 0.5 * t).sin();
            0.40 * saw + 0.36 * thump + 0.22 * sub + 0.10 * noise[i]
        })
        .collect();
    lowpass_periodic(&raw, 2600.0)
}

/// Half a second of tyre squeal: a wavering tone over band-passed noise.
pub fn squeal_loop() -> Vec<f32> {
    let n = (RATE / 2) as usize;
    let hiss = bandpass_periodic(&noise_table(n, 0x0BAD_5EED), 1700.0, 3.0);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // 1180 Hz ± 40 Hz at 8 Hz: whole cycles in 0.5 s.
            let tone = (TAU * 1180.0 * t + 5.0 * (TAU * 8.0 * t).sin()).sin();
            let wobble = 0.65 + 0.35 * (TAU * 16.0 * t).sin();
            0.45 * tone * wobble + 1.4 * hiss[i]
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Osc {
    Square(f32),
    Tri,
    Saw,
}

/// A loop of `beats` beats; notes that ring past the end wrap to the start.
struct Song {
    buf: Vec<f32>,
    beat_s: f32,
    rng: Rng,
}

impl Song {
    fn new(bpm: f32, beats: usize, seed: u32) -> Song {
        let beat_s = 60.0 / bpm;
        let n = (beat_s * beats as f32 * RATE as f32).round() as usize;
        Song {
            buf: vec![0.0; n],
            beat_s,
            rng: Rng(seed),
        }
    }

    fn put(&mut self, start: usize, k: usize, v: f32) {
        let n = self.buf.len();
        self.buf[(start + k) % n] += v;
    }

    fn start(&self, beat: f32) -> usize {
        (beat * self.beat_s * RATE as f32).round() as usize
    }

    fn note(&mut self, beat: f32, len: f32, midi: f32, amp: f32, osc: Osc) {
        let hz = 440.0 * 2f32.powf((midi - 69.0) / 12.0);
        let dur = len * self.beat_s * 0.92;
        let rel = 0.05;
        let start = self.start(beat);
        let total = ((dur + rel) * RATE as f32) as usize;
        let sus = |t: f32| 0.7 + 0.3 * (-t * 12.0).exp();
        let end = sus(dur);
        for k in 0..total {
            let t = k as f32 / RATE as f32;
            let env = if t < 0.004 {
                t / 0.004
            } else if t < dur {
                sus(t)
            } else {
                end * (1.0 - (t - dur) / rel).max(0.0)
            };
            let ph = (t * hz).fract();
            let v = match osc {
                Osc::Square(d) => {
                    if ph < d {
                        1.0
                    } else {
                        -1.0
                    }
                }
                Osc::Tri => 1.0 - 4.0 * (ph - 0.5).abs(),
                Osc::Saw => 2.0 * ph - 1.0,
            };
            self.put(start, k, v * env * amp);
        }
    }

    fn kick(&mut self, beat: f32, amp: f32) {
        let start = self.start(beat);
        let mut ph = 0.0f32;
        for k in 0..(0.28 * RATE as f32) as usize {
            let t = k as f32 / RATE as f32;
            ph += (48.0 + 110.0 * (-t * 32.0).exp()) / RATE as f32;
            self.put(start, k, (TAU * ph).sin() * (-t * 13.0).exp() * amp);
        }
    }

    fn snare(&mut self, beat: f32, amp: f32) {
        let start = self.start(beat);
        for k in 0..(0.2 * RATE as f32) as usize {
            let t = k as f32 / RATE as f32;
            let v = self.rng.next() * (-t * 20.0).exp() * 0.8 + (TAU * 185.0 * t).sin() * (-t * 28.0).exp() * 0.5;
            self.put(start, k, v * amp);
        }
    }

    fn hat(&mut self, beat: f32, amp: f32) {
        let start = self.start(beat);
        let mut lp = 0.0f32;
        for k in 0..(0.05 * RATE as f32) as usize {
            let t = k as f32 / RATE as f32;
            let x = self.rng.next();
            lp += 0.35 * (x - lp);
            self.put(start, k, (x - lp) * (-t * 70.0).exp() * amp);
        }
    }

    fn finish(self) -> Vec<f32> {
        lowpass_periodic(&self.buf, 6500.0)
    }
}

/// Lobby: 8 bars of sunny C major at 116 BPM (≈16.6 s).
pub fn lobby_song() -> Vec<f32> {
    const BASS: [f32; 8] = [36.0, 43.0, 45.0, 41.0, 36.0, 43.0, 41.0, 43.0];
    const CHORDS: [[f32; 3]; 8] = [
        [60.0, 64.0, 67.0],
        [59.0, 62.0, 67.0],
        [57.0, 60.0, 64.0],
        [57.0, 60.0, 65.0],
        [60.0, 64.0, 67.0],
        [59.0, 62.0, 67.0],
        [57.0, 60.0, 65.0],
        [59.0, 62.0, 67.0],
    ];
    // (bar, beat in bar, midi, length in beats)
    const MELODY: &[(f32, f32, f32, f32)] = &[
        (0.0, 0.0, 76.0, 1.0),
        (0.0, 1.0, 79.0, 1.0),
        (0.0, 2.0, 84.0, 1.5),
        (0.0, 3.5, 79.0, 0.5),
        (1.0, 0.0, 79.0, 1.0),
        (1.0, 1.0, 74.0, 1.0),
        (1.0, 2.0, 71.0, 1.0),
        (1.0, 3.0, 74.0, 1.0),
        (2.0, 0.0, 72.0, 1.5),
        (2.0, 1.5, 76.0, 0.5),
        (2.0, 2.0, 81.0, 1.0),
        (2.0, 3.0, 79.0, 1.0),
        (3.0, 0.0, 77.0, 1.0),
        (3.0, 1.0, 76.0, 1.0),
        (3.0, 2.0, 72.0, 2.0),
        (4.0, 0.0, 76.0, 0.5),
        (4.0, 0.5, 79.0, 0.5),
        (4.0, 1.0, 84.0, 1.0),
        (4.0, 2.0, 83.0, 0.5),
        (4.0, 2.5, 84.0, 0.5),
        (4.0, 3.0, 86.0, 1.0),
        (5.0, 0.0, 83.0, 1.5),
        (5.0, 1.5, 79.0, 0.5),
        (5.0, 2.0, 74.0, 2.0),
        (6.0, 0.0, 77.0, 1.0),
        (6.0, 1.0, 81.0, 1.0),
        (6.0, 2.0, 84.0, 1.0),
        (6.0, 3.0, 81.0, 1.0),
        (7.0, 0.0, 79.0, 2.0),
        (7.0, 2.0, 74.0, 1.0),
        (7.0, 3.0, 71.0, 1.0),
    ];
    let mut s = Song::new(116.0, 32, 0x2468_ACE1);
    for bar in 0..8 {
        let b0 = bar as f32 * 4.0;
        for (q, off) in [0.0, 0.0, 7.0, 0.0].iter().enumerate() {
            s.note(b0 + q as f32, 0.9, BASS[bar] + off, 0.30, Osc::Tri);
        }
        for e in 0..8 {
            let tone = CHORDS[bar][[0, 1, 2, 1][e % 4]] + 12.0;
            s.note(b0 + e as f32 * 0.5, 0.45, tone, 0.05, Osc::Square(0.25));
        }
        s.kick(b0, 0.55);
        s.kick(b0 + 2.0, 0.55);
        s.snare(b0 + 1.0, 0.26);
        s.snare(b0 + 3.0, 0.26);
        for e in 0..8 {
            s.hat(b0 + e as f32 * 0.5, if e % 2 == 0 { 0.10 } else { 0.06 });
        }
    }
    for &(bar, beat, midi, len) in MELODY {
        s.note(bar * 4.0 + beat, len, midi, 0.12, Osc::Square(0.5));
    }
    s.finish()
}

/// Race: 8 driving bars of A minor at 150 BPM (12.8 s).
pub fn race_song() -> Vec<f32> {
    const BASS: [f32; 8] = [45.0, 41.0, 48.0, 43.0, 45.0, 41.0, 43.0, 40.0];
    const ARP: [[f32; 4]; 8] = [
        [69.0, 72.0, 76.0, 81.0],
        [69.0, 72.0, 77.0, 81.0],
        [67.0, 72.0, 76.0, 79.0],
        [67.0, 71.0, 74.0, 79.0],
        [69.0, 72.0, 76.0, 81.0],
        [69.0, 72.0, 77.0, 81.0],
        [67.0, 71.0, 74.0, 79.0],
        [68.0, 71.0, 76.0, 80.0],
    ];
    const MELODY: &[(f32, f32, f32, f32)] = &[
        (0.0, 0.0, 76.0, 0.5),
        (0.0, 0.5, 76.0, 0.5),
        (0.0, 1.0, 79.0, 0.5),
        (0.0, 1.5, 81.0, 1.0),
        (0.0, 2.5, 79.0, 0.5),
        (0.0, 3.0, 76.0, 1.0),
        (1.0, 0.0, 77.0, 0.5),
        (1.0, 0.5, 77.0, 0.5),
        (1.0, 1.0, 81.0, 0.5),
        (1.0, 1.5, 84.0, 1.0),
        (1.0, 2.5, 81.0, 0.5),
        (1.0, 3.0, 77.0, 1.0),
        (2.0, 0.0, 79.0, 0.5),
        (2.0, 0.5, 79.0, 0.5),
        (2.0, 1.0, 84.0, 0.5),
        (2.0, 1.5, 88.0, 1.0),
        (2.0, 2.5, 86.0, 0.5),
        (2.0, 3.0, 84.0, 1.0),
        (3.0, 0.0, 83.0, 1.0),
        (3.0, 1.0, 79.0, 1.0),
        (3.0, 2.0, 74.0, 1.0),
        (3.0, 3.0, 83.0, 1.0),
    ];
    let mut s = Song::new(150.0, 32, 0x1357_9BDF);
    for bar in 0..8 {
        let b0 = bar as f32 * 4.0;
        for e in 0..8 {
            let midi = BASS[bar] + if e % 2 == 1 { 12.0 } else { 0.0 };
            s.note(b0 + e as f32 * 0.5, 0.42, midi, 0.30, Osc::Tri);
            s.note(b0 + e as f32 * 0.5, 0.30, midi, 0.05, Osc::Saw);
        }
        if bar >= 4 {
            for k in 0..16 {
                s.note(b0 + k as f32 * 0.25, 0.22, ARP[bar][k % 4], 0.07, Osc::Square(0.25));
            }
        }
        for q in 0..4 {
            s.kick(b0 + q as f32, 0.6);
        }
        s.snare(b0 + 1.0, 0.42);
        s.snare(b0 + 3.0, 0.42);
        for k in 0..16 {
            s.hat(b0 + k as f32 * 0.25, if k % 2 == 0 { 0.08 } else { 0.045 });
        }
    }
    for &(bar, beat, midi, len) in MELODY {
        s.note(bar * 4.0 + beat, len, midi, 0.12, Osc::Square(0.25));
    }
    s.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The jump across the loop point is no larger than the largest jump
    /// inside the loop, so loops play without a click.
    fn assert_seamless(name: &str, buf: &[f32]) {
        assert!(buf.iter().all(|v| v.is_finite()), "{name}: non-finite sample");
        let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.05, "{name}: silent");
        let inner = buf.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        let wrap = (buf[0] - buf[buf.len() - 1]).abs();
        assert!(
            wrap <= inner * 1.01 + 1e-6,
            "{name}: wrap jump {wrap} > largest inner jump {inner}"
        );
    }

    #[test]
    fn loops_are_seamless_and_the_right_length() {
        let engine = engine_loop();
        assert_eq!(engine.len(), RATE as usize);
        assert_seamless("engine", &engine);
        let squeal = squeal_loop();
        assert_eq!(squeal.len(), RATE as usize / 2);
        assert_seamless("squeal", &squeal);
        let lobby = lobby_song();
        assert!((lobby.len() as f32 / RATE as f32 - 32.0 * 60.0 / 116.0).abs() < 0.01);
        assert_seamless("lobby", &lobby);
        let race = race_song();
        assert!((race.len() as f32 / RATE as f32 - 12.8).abs() < 0.01);
        assert_seamless("race", &race);
    }

    #[test]
    fn wav_header_describes_16_bit_mono_pcm() {
        let pcm = to_pcm(&[0.0, 0.5, -1.0, 0.25], 0.5);
        assert_eq!(pcm, vec![0, 8192, -16384, 4096]);
        let wav = wav_bytes(&pcm, RATE);
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 8);
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), RATE);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
    }
}
