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
const SCORE_PEAK: f32 = 0.90;
const RACE_SCORE_LEVEL: f32 = 0.62;
const SLIDE_LEVEL: f32 = 0.22;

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
    Grid,
    Race,
    Result,
}

/// What the race sounds like this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct EngineMix {
    /// Engine running (a race is on screen and not finished).
    pub on: bool,
    /// Player speed as a fraction of the kart's top speed (boosts go above 1).
    pub speed: f32,
    pub throttle: bool,
    /// Boost load, from a short kick through full nitro.
    pub boost: f32,
    /// Tyre squeal amount 0..1, based on lateral slip speed.
    pub squeal: f32,
    pub wall_scrape: bool,
    /// Nearest rival: (closeness 0..1, its speed fraction).
    pub rival: Option<(f32, f32)>,
    pub final_lap: bool,
}

/// A looping music stream over an in-memory WAV.
struct Loop {
    music: Music,
    _wav: Vec<u8>,
    started: bool,
    playing: bool,
    vol: f32,
    pitch: f32,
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
            pitch: 1.0,
        })
    }

    /// Eases the volume toward `target` at `rate` per second, applies `pitch`
    /// and keeps the stream fed; pauses it once silent.
    fn drive(&mut self, target: f32, rate: f32, pitch: f32, dt: f32) {
        let step = rate * dt;
        self.vol += (target - self.vol).clamp(-step, step);
        self.pitch += (pitch - self.pitch) * (1.0 - (-16.0 * dt).exp());
        unsafe {
            if self.vol > 0.003 {
                ffi::SetMusicVolume(self.music, self.vol);
                ffi::SetMusicPitch(self.music, self.pitch.clamp(0.25, 3.0));
                if !self.playing {
                    if self.started {
                        ffi::ResumeMusicStream(self.music);
                    } else {
                        ffi::PlayMusicStream(self.music);
                        self.started = true;
                    }
                    self.playing = true;
                }
                ffi::UpdateMusicStream(self.music);
            } else if self.playing {
                ffi::PauseMusicStream(self.music);
                self.playing = false;
            }
        }
    }

    fn rewind(&mut self) {
        if self.started {
            unsafe { ffi::StopMusicStream(self.music) };
        }
        self.started = false;
        self.playing = false;
        self.vol = 0.0;
        self.pitch = 1.0;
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
    launch: Sound,
    pad: Sound,
    mini: Sound,
    double_b: Sound,
    nitro: Sound,
    drift_bite: Sound,
    landing: Sound,
    lift: Sound,
    bell: Sound,
    drift_cut: Sound,
    coin: Sound,
    gate: Sound,
    scrape: Sound,
    impact: Sound,
    kart_contact: Sound,
    cough: Sound,
    pit: Sound,
    lap: Sound,
    last_lap: Sound,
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
    pending_songs: Option<std::sync::mpsc::Receiver<(Score, Vec<u8>)>>,
    music_on: bool,
    music_volume: f32,
    music_duck: f32,
    scene: Scene,
    gear: u8,
    shift_t: f32,
}

#[derive(Clone, Copy)]
enum Score {
    Lobby,
    Race,
}

fn load_sound(mut pcm: Vec<i16>) -> Sound {
    unsafe {
        let wave = Wave {
            frameCount: pcm.len() as u32,
            sampleRate: RATE,
            sampleSize: 16,
            channels: 1,
            data: pcm.as_mut_ptr().cast(),
        };
        ffi::LoadSoundFromWave(wave)
    }
}

fn synth_sound(dur_s: f32, f: impl Fn(f32, f32) -> f32) -> Sound {
    let count = ((dur_s * RATE as f32) as usize).max(64);
    let pcm = (0..count)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let u = i as f32 / (count - 1) as f32;
            let edge = (t / 0.004).min(dur_s * (1.0 - u) / 0.012).clamp(0.0, 1.0);
            (f(t, u).clamp(-1.0, 1.0) * edge * 26000.0) as i16
        })
        .collect();
    load_sound(pcm)
}

fn render_score(score: Score) -> Vec<u8> {
    let pcm = match score {
        Score::Lobby => lobby_song(),
        Score::Race => race_song(),
    };
    wav_bytes(&to_pcm(&pcm, SCORE_PEAK), RATE)
}

impl AudioBank {
    pub fn new(ready: bool) -> Self {
        if !ready {
            return Self {
                enabled: false,
                beep: Sound::default(),
                go: Sound::default(),
                launch: Sound::default(),
                pad: Sound::default(),
                mini: Sound::default(),
                double_b: Sound::default(),
                nitro: Sound::default(),
                drift_bite: Sound::default(),
                landing: Sound::default(),
                lift: Sound::default(),
                bell: Sound::default(),
                drift_cut: Sound::default(),
                coin: Sound::default(),
                gate: Sound::default(),
                scrape: Sound::default(),
                impact: Sound::default(),
                kart_contact: Sound::default(),
                cough: Sound::default(),
                pit: Sound::default(),
                lap: Sound::default(),
                last_lap: Sound::default(),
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
                music_volume: 1.0,
                music_duck: 0.0,
                scene: Scene::Menu,
                gear: 0,
                shift_t: 0.0,
            };
        }
        #[cfg(not(target_os = "emscripten"))]
        let (pending_songs, lobby, race) = {
            let (sender, receiver) = std::sync::mpsc::channel();
            match std::thread::Builder::new()
                .name("citycart-music".into())
                .spawn(move || {
                    for score in [Score::Lobby, Score::Race] {
                        if sender.send((score, render_score(score))).is_err() {
                            break;
                        }
                    }
                }) {
                Ok(_) => (Some(receiver), None, None),
                Err(err) => {
                    eprintln!("CityCart: could not start music worker ({err}); loading scores at startup");
                    (
                        None,
                        Loop::load(render_score(Score::Lobby)),
                        Loop::load(render_score(Score::Race)),
                    )
                }
            }
        };
        #[cfg(target_os = "emscripten")]
        let (lobby, race) = (
            Loop::load(render_score(Score::Lobby)),
            Loop::load(render_score(Score::Race)),
        );
        let engine_wav = wav_bytes(&to_pcm(&engine_loop(), 0.9), RATE);
        Self {
            enabled: true,
            beep: load_sound(ScoreCue::Count.pcm()),
            go: load_sound(ScoreCue::Go.pcm()),
            launch: load_sound(RaceCue::Launch.pcm()),
            pad: load_sound(RaceCue::Pad.pcm()),
            mini: load_sound(RaceCue::Mini.pcm()),
            double_b: load_sound(RaceCue::Double.pcm()),
            nitro: load_sound(RaceCue::Nitro.pcm()),
            drift_bite: load_sound(RaceCue::Bite.pcm()),
            landing:synth_sound(0.22,|t,u|{
                let thud=(TAU*(149.-59.*u)*t).sin();
                let rim=(TAU*473.*t).sin()*(TAU*1681.*t).sin();
                0.61*thud*(1.-u).powi(3)+0.24*rim*(-42.*t).exp()
            }),
            lift:synth_sound(0.28,|t,u| (TAU*(183.+u*380.)*t).sin()*(TAU*792.*t).cos()*0.26*(1.-u)),
            bell:synth_sound(0.75,|t,_|{
                let ring=|t:f32|((TAU*1506.*t).sin()*0.29+(TAU*2271.*t).sin()*0.16+(TAU*3030.*t).sin()*0.09)*(-8.*t).exp();
                ring(t)+if t>0.126{ring(t-0.126)*0.83}else{0.}
            }),
            drift_cut: load_sound(RaceCue::Cut.pcm()),
            coin: synth_sound(0.16, |t, u| {
                let f = if u < 0.35 { 988.0 } else { 1318.5 };
                (TAU * f * t).sin() * (1.0 - u) * 0.42
            }),
            gate: synth_sound(0.24, |t, u| {
                let f = if u < 0.5 { 660.0 } else { 990.0 };
                (TAU * f * t).sin() * (1.0 - u * 0.8) * 0.45
            }),
            scrape: load_sound(RaceCue::Scrape.pcm()),
            impact: load_sound(RaceCue::Impact.pcm()),
            kart_contact: load_sound(RaceCue::Contact.pcm()),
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
            lap: load_sound(ScoreCue::Lap.pcm()),
            last_lap: load_sound(ScoreCue::FinalLap.pcm()),
            finish: load_sound(ScoreCue::Finish.pcm()),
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
            lobby,
            race,
            #[cfg(not(target_os = "emscripten"))]
            pending_songs,
            music_on: true,
            music_volume: 1.0,
            music_duck: 0.0,
            scene: Scene::Menu,
            gear: 0,
            shift_t: 0.0,
        }
    }

    pub fn set_music_on(&mut self, on: bool) {
        self.music_on = on;
    }

    pub fn set_music_volume(&mut self, gain: f32) {
        self.music_volume = gain.clamp(0.0, 1.0);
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

    pub fn play(&mut self, ev: SfxEvent) {
        if !self.enabled {
            return;
        }
        let (s, duck): (Sound, f32) = match ev {
            SfxEvent::CountdownBeep => (self.beep, 0.15),
            SfxEvent::CountdownGo => (self.go, 0.0),
            SfxEvent::LaunchBoost => (self.launch, 0.12),
            SfxEvent::PadBoost => (self.pad, 0.09),
            SfxEvent::MiniBoost => (self.mini, 0.08),
            SfxEvent::DoubleBoost => (self.double_b, 0.12),
            SfxEvent::NitroFire => (self.nitro, 0.16),
            SfxEvent::Bell => (self.bell,0.12),
            SfxEvent::Lift => (self.lift,0.06),
            SfxEvent::Land => (self.landing,0.12),
            SfxEvent::DriftBite => (self.drift_bite, 0.0),
            SfxEvent::DriftCut => (self.drift_cut, 0.07),
            SfxEvent::CoinPickup => (self.coin, 0.0),
            SfxEvent::GatePass => (self.gate, 0.0),
            SfxEvent::WallScrape => (self.scrape, 0.0),
            SfxEvent::WallImpact => (self.impact, 0.13),
            SfxEvent::KartContact => (self.kart_contact, 0.0),
            SfxEvent::ClunkerCough => (self.cough, 0.0),
            SfxEvent::PitComplete => (self.pit, 0.07),
            SfxEvent::LapChime => (self.lap, 0.10),
            SfxEvent::FinalLap => (self.last_lap, 0.34),
            SfxEvent::FinishFanfare => (self.finish, 0.52),
        };
        self.music_duck = self.music_duck.max(duck);
        unsafe { ffi::PlaySound(s) };
    }

    /// Feeds the loops once per frame: music for `scene`, engine and tyres
    /// from `mix`. `quiet` (pause menu) stops the kart and lowers the music.
    pub fn frame(&mut self, dt: f32, scene: Scene, mix: &EngineMix, quiet: bool) {
        if !self.enabled {
            return;
        }
        #[cfg(not(target_os = "emscripten"))]
        if let Some(pending) = &self.pending_songs {
            loop {
                match pending.try_recv() {
                    Ok((score, wav)) => match score {
                        Score::Lobby => self.lobby = Loop::load(wav),
                        Score::Race => self.race = Loop::load(wav),
                    },
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.pending_songs = None;
                        break;
                    }
                }
            }
        }
        if scene == Scene::Race && matches!(self.scene, Scene::Menu | Scene::Grid | Scene::Result) {
            if let Some(race) = &mut self.race {
                race.rewind();
            }
        }
        self.scene = scene;
        let live = mix.on && !quiet;
        let s = mix.speed.clamp(0.0, 1.6);
        let gas = if mix.throttle { 1.0 } else { 0.0 };
        let boost = mix.boost.clamp(0.0, 1.0);
        let slide = mix.squeal.clamp(0.0, 1.0);
        self.music_duck *= (-3.6 * dt).exp();
        let master = if self.music_on { self.music_volume } else { 0.0 };
        let m = master * (1.0 - self.music_duck);
        let (lobby_v, race_v, race_pitch) = match scene {
            Scene::Menu => (0.58 * m, 0.0, 1.0),
            Scene::Grid => (0.24 * m, 0.0, 1.0),
            Scene::Race if quiet => (0.0, 0.18 * m, 1.0),
            Scene::Race => (0.0, RACE_SCORE_LEVEL * m, if mix.final_lap { 1.06 } else { 1.0 }),
            Scene::Result => (0.42 * m, 0.0, 1.0),
        };
        if let Some(l) = &mut self.lobby {
            l.drive(lobby_v, 1.8, 1.0, dt);
        }
        if let Some(l) = &mut self.race {
            l.drive(race_v, 5.0, race_pitch, dt);
        }

        let gear = engine_gear(s, self.gear);
        if gear != self.gear && live && mix.throttle {
            self.shift_t = 0.105;
        } else {
            self.shift_t = (self.shift_t - dt).max(0.0);
        }
        self.gear = gear;
        let shift = self.shift_t / 0.105;
        let turn_volume = if master > 0.01 { 1.0 } else { 1.15 };
        let engine_v = if live {
            (0.075 + 0.049 * s.min(1.0) + 0.083 * gas + 0.042 * boost) * (1.0 - 0.28 * shift) * turn_volume
        } else {
            0.0
        };
        let engine_pitch = 0.54 + 0.98 * s - 0.14 * gear as f32 + 0.16 * gas + 0.08 * slide + 0.19 * boost;
        if let Some(l) = &mut self.engine {
            l.drive(engine_v, 3.0, engine_pitch, dt);
        }
        let scrape = if mix.wall_scrape { 0.055 * s.min(1.0) } else { 0.0 };
        let squeal_v = if live {
            (SLIDE_LEVEL * slide).max(scrape) * turn_volume
        } else {
            0.0
        };
        if let Some(l) = &mut self.squeal {
            l.drive(squeal_v, 6.0, 0.76 + 0.28 * s + 0.13 * slide, dt);
        }
        let (rival_v, rival_p) = match mix.rival {
            Some((near, rs)) if live => (0.10 * near.clamp(0.0, 1.0).powi(2), 0.69 + 0.83 * rs.clamp(0.0, 1.6)),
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
                self.launch,
                self.pad,
                self.mini,
                self.double_b,
                self.nitro,
                self.drift_bite,
                self.lift,
                self.bell,
                self.landing,
                self.drift_cut,
                self.coin,
                self.gate,
                self.scrape,
                self.impact,
                self.kart_contact,
                self.cough,
                self.pit,
                self.lap,
                self.last_lap,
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

fn engine_gear(speed: f32, gear: u8) -> u8 {
    const UPSHIFTS: [f32; 4] = [0.28, 0.51, 0.75, 0.98];
    let mut gear = usize::from(gear);
    while gear < UPSHIFTS.len() && speed >= UPSHIFTS[gear] {
        gear += 1;
    }
    while gear > 0 && speed < UPSHIFTS[gear - 1] - 0.065 {
        gear -= 1;
    }
    gear as u8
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

#[derive(Clone, Copy, Debug)]
enum RaceCue {
    Launch,
    Pad,
    Mini,
    Double,
    Nitro,
    Bite,
    Cut,
    Scrape,
    Impact,
    Contact,
}

/// Sine with a linear frequency glide. The phase is the integral of frequency.
fn glide(t: f32, start_hz: f32, end_hz: f32, duration: f32) -> f32 {
    let progress = (t / duration).min(1.0);
    let span = t.min(duration);
    (TAU * (span * (start_hz + (end_hz - start_hz) * progress * 0.5) + (t - span) * end_hz)).sin()
}

fn boost_pulse(t: f32, air: f32, grit: f32, pitch: f32) -> f32 {
    let pressure = glide(t, 145.0 * pitch, 75.0 * pitch, 0.062) * (-t * 32.0).exp();
    let whistle = glide(t, 390.0 * pitch, 990.0 * pitch, 0.145) * (-t * 13.0).exp();
    let hiss = (0.72 * air + 0.28 * grit) * (-t * 12.0).exp();
    0.64 * pressure + 0.15 * whistle + 0.55 * hiss
}

impl RaceCue {
    fn pcm(self) -> Vec<i16> {
        let (duration, gain) = match self {
            Self::Launch => (0.38, 0.47),
            Self::Pad => (0.29, 0.38),
            Self::Mini => (0.23, 0.42),
            Self::Double => (0.36, 0.47),
            Self::Nitro => (0.57, 0.53),
            Self::Bite => (0.15, 0.32),
            Self::Cut => (0.18, 0.36),
            Self::Scrape => (0.15, 0.27),
            Self::Impact => (0.24, 0.52),
            Self::Contact => (0.11, 0.24),
        };
        let count = (duration * RATE as f32) as usize;
        let noise = noise_table(count, 0xC173_8A61 + self as u32);
        let grit = bandpass_periodic(&noise, 960.0, 0.88);
        let air = bandpass_periodic(&noise, 2790.0, 0.91);
        let samples: Vec<f32> = (0..count)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let u = i as f32 / (count - 1) as f32;
                let scratch = grit[i];
                let hiss = air[i];
                let sample = match self {
                    Self::Launch => {
                        let rev = glide(t, 116.0, 306.0, 0.25) * (-t * 5.0).exp();
                        let second = glide(t, 236.0, 606.0, 0.25) * (-t * 8.0).exp();
                        0.55 * boost_pulse(t, hiss, scratch, 0.74) + 0.31 * rev + 0.15 * second
                    }
                    Self::Pad => {
                        let field = glide(t, 640.0, 1280.0, 0.15) * (-t * 7.5).exp();
                        let motor = glide(t, 106.0, 220.0, 0.09) * (-t * 13.0).exp();
                        0.23 * field + 0.39 * motor + (0.65 * hiss + 0.45 * scratch) * (-t * 11.0).exp()
                    }
                    Self::Mini => boost_pulse(t, hiss, scratch, 1.0),
                    Self::Double => {
                        let first = boost_pulse(t, hiss, scratch, 0.91) * 0.58;
                        first
                            + if t >= 0.087 {
                                let delay = t - 0.087;
                                boost_pulse(delay, hiss, scratch, 1.27) * (delay / 0.009).min(1.0)
                            } else {
                                0.0
                            }
                    }
                    Self::Nitro => {
                        let pop = glide(t, 195.0, 96.0, 0.095) * (-t * 18.0).exp();
                        let jet = glide(t, 270.0, 880.0, 0.27) * (t * 13.0).min(1.0);
                        0.72 * pop + (jet * 0.19 + 1.12 * hiss + 0.52 * scratch) * (-t * 4.8).exp()
                    }
                    Self::Bite => {
                        let chirp = glide(t, 560.0, 1140.0, 0.092) * (-t * 25.0).exp();
                        (0.95 * scratch + 0.56 * hiss) * (-t * 15.0).exp() + 0.25 * chirp
                    }
                    Self::Cut => {
                        let rubber = glide(t, 1070.0, 370.0, 0.122) * (-t * 15.0).exp();
                        let snap = (scratch + 0.65 * hiss) * (-t * 61.0).exp();
                        0.42 * rubber + 0.85 * snap + 0.23 * glide(t, 184.0, 90.0, 0.09) * (-t * 27.0).exp()
                    }
                    Self::Scrape => {
                        let ring = (TAU * 743.0 * t).sin() + 0.36 * (TAU * 1441.0 * t).sin();
                        (0.96 * scratch + 0.82 * hiss + 0.20 * ring) * (-t * 20.0).exp()
                    }
                    Self::Impact => {
                        let thud = glide(t, 174.0, 79.0, 0.078) * (-t * 29.0).exp();
                        let rattle = (0.64 * scratch + 0.44 * hiss) * (0.72 + 0.28 * (TAU * 39.0 * t).cos());
                        0.90 * thud + rattle * (-t * 21.0).exp()
                    }
                    Self::Contact => {
                        let bumper = glide(t, 233.0, 118.0, 0.044) * (-t * 42.0).exp();
                        0.67 * bumper + (0.78 * scratch + 0.31 * hiss) * (-t * 36.0).exp()
                    }
                };
                let edge = (t / 0.005).min((1.0 - u) / 0.17).clamp(0.0, 1.0);
                sample * edge
            })
            .collect();
        to_pcm(&samples, gain)
    }
}

/// One second of engine tone with exhaust pulses and a light upper rasp.
pub fn engine_loop() -> Vec<f32> {
    let n = RATE as usize;
    let f0 = 110.0;
    let noise = noise_table(n, 0x1234_5678);
    let raw: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let f = TAU * f0 * t;
            let fire = (t * f0).fract();
            let pulse = (-fire * 7.0).exp() - 0.143;
            let firing = 0.82 + 0.18 * (0.5 * f).cos();
            let exhaust = 0.34 * f.sin() + 0.18 * (2.0 * f + 0.4).sin() + 0.08 * (3.0 * f).sin();
            let rasp = (5.0 * f + 0.24 * (0.5 * f).sin()).sin();
            exhaust + firing * (0.58 * pulse + 0.08 * rasp + 0.13 * noise[i] * (0.25 + 0.75 * pulse.abs()))
        })
        .collect();
    lowpass_periodic(&raw, 2600.0)
}

/// Half a second of tyre squeal, with asphalt grit under the rubber resonance.
pub fn squeal_loop() -> Vec<f32> {
    let n = (RATE / 2) as usize;
    let source = noise_table(n, 0x0BAD_5EED);
    let grit = bandpass_periodic(&source, 690.0, 0.96);
    let hiss = bandpass_periodic(&source, 1890.0, 1.28);
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // Whole cycles in 0.5 s, including the slow modulation.
            let tone = (TAU * 1072.0 * t + 5.0 * (TAU * 8.0 * t).sin()).sin();
            let overtone = (TAU * 2186.0 * t + 2.0 * (TAU * 6.0 * t).sin()).sin();
            let chatter = 0.80 + 0.14 * (TAU * 12.0 * t).sin();
            (0.25 * tone + 0.085 * overtone + 0.94 * grit[i]) * chatter + 0.63 * hiss[i]
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Voice {
    Bass,
    Keys,
    Pluck,
    Lead,
    Brass,
}

type PhraseNote = (usize, f32, f32, f32);

/// Each note and drum tail wraps into the next iteration of the loop.
struct Song {
    buf: Vec<f32>,
    beat_s: f32,
    rng: Rng,
}

impl Song {
    fn new(bpm: f32, beats: usize, seed: u32) -> Self {
        let beat_s = 60.0 / bpm;
        let samples = (beat_s * beats as f32 * RATE as f32).round() as usize;
        Self {
            buf: vec![0.0; samples],
            beat_s,
            rng: Rng(seed),
        }
    }

    fn put(&mut self, start: usize, offset: usize, sample: f32) {
        let index = (start + offset) % self.buf.len();
        self.buf[index] += sample;
    }

    fn start(&self, beat: f32) -> usize {
        (beat * self.beat_s * RATE as f32).round() as usize
    }

    fn note(&mut self, beat: f32, length: f32, midi: f32, gain: f32, voice: Voice) {
        let hz = 440.0 * 2f32.powf((midi - 69.0) / 12.0);
        let (attack, release) = match voice {
            Voice::Bass => (0.009, 0.045),
            Voice::Keys => (0.015, 0.115),
            Voice::Pluck => (0.003, 0.065),
            Voice::Lead => (0.009, 0.082),
            Voice::Brass => (0.022, 0.078),
        };
        let duration = length * self.beat_s * 0.94;
        let start = self.start(beat);
        for i in 0..((duration + release) * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            let gate = (t / attack).min(1.0) * (1.0 - (t - duration).max(0.0) / release).max(0.0);
            let phase = TAU * hz * t;
            let wave = match voice {
                Voice::Bass => {
                    let punch = (-t * 7.0).exp();
                    // Octave and fifth partials retain the bass line on small speakers.
                    0.50 * phase.sin()
                        + (0.32 + 0.11 * punch) * (phase * 2.0).sin()
                        + 0.13 * (phase * 3.0 + 0.30).sin()
                        + 0.10 * punch * (phase * 5.0 + 0.2).sin()
                }
                Voice::Keys => {
                    let bell = 0.7 * (-t * 12.0).exp();
                    (0.68 * (phase + bell * (phase * 2.0).sin()).sin()
                        + 0.23 * (phase * 1.004 + 0.15).sin()
                        + 0.07 * (phase * 3.0).sin())
                        * (0.28 + 0.72 * (-t * 4.5).exp())
                }
                Voice::Pluck => {
                    let brightness = (-t * 21.0).exp();
                    (0.66 * phase.sin()
                        + (0.13 + brightness * 0.24) * (phase * 2.0).sin()
                        + 0.14 * brightness * (phase * 4.0 + 0.5).sin())
                        * (0.27 + 0.73 * (-t * 9.0).exp())
                }
                Voice::Lead => {
                    let bend = -1.15 * (-t * 44.0).exp();
                    let p = phase + bend + (TAU * 5.2 * t).sin() * 0.095 * (t * 4.0).min(1.0);
                    (0.57 * (p + 0.25 * (p * 2.0).sin()).sin()
                        + 0.18 * (p * 1.006 + 0.4).sin()
                        + 0.12 * (p * 3.0).sin())
                        * (0.72 + 0.28 * (-t * 9.0).exp())
                }
                Voice::Brass => {
                    (0.57 * phase.sin()
                        + 0.25 * (phase * 2.0 + 0.15).sin()
                        + 0.12 * (phase * 3.0).sin()
                        + 0.05 * (phase * 4.0 + 0.3).sin())
                        * (0.55 + 0.45 * (-t * 7.0).exp())
                }
            };
            self.put(start, i, wave * gate * gain);
        }
    }

    fn chord(&mut self, beat: f32, length: f32, notes: &[f32], gain: f32, voice: Voice) {
        for (i, &midi) in notes.iter().enumerate() {
            self.note(beat + i as f32 * 0.014, length, midi, gain, voice);
        }
    }

    fn phrase(&mut self, bar: usize, notes: &[PhraseNote], gain: f32, voice: Voice, echo: bool) {
        for &(offset, beat, midi, length) in notes {
            let start = (bar + offset) as f32 * 4.0 + beat;
            self.note(start, length, midi, gain, voice);
            if echo {
                self.note(start + 0.75, length.min(0.48), midi, gain * 0.18, Voice::Pluck);
            }
        }
    }

    fn kick(&mut self, beat: f32, gain: f32) {
        let start = self.start(beat);
        let mut phase = 0.0;
        for i in 0..(0.24 * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            phase += TAU * (52.0 + 102.0 * (-t * 35.0).exp()) / RATE as f32;
            let thump = (phase.sin() + 0.24 * (phase * 2.0).sin() + 0.10 * (phase * 3.0).sin()) * (-t * 15.0).exp();
            let click = self.rng.next() * (-t * 285.0).exp() * 0.13;
            self.put(start, i, (thump + click) * (t * 620.0).min(1.0) * gain);
        }
    }

    fn snare(&mut self, beat: f32, gain: f32) {
        let start = self.start(beat);
        let mut low = 0.0;
        for i in 0..(0.19 * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            let noise = self.rng.next();
            low += 0.31 * (noise - low);
            let clap = |delay| {
                let time: f32 = t - delay;
                (time * 850.0).clamp(0.0, 1.0) * (-time.max(0.0) * 68.0).exp()
            };
            let rattle = 0.41 * clap(0.0) + 0.27 * clap(0.011) + 0.24 * clap(0.024);
            let body = glide(t, 236.0, 177.0, 0.052) * (-t * 33.0).exp();
            let sample =
                (0.42 * body + low * (-t * 31.0).exp() * 0.25 + (noise - low) * rattle * 0.72) * (t * 460.0).min(1.0);
            self.put(start, i, sample * gain);
        }
    }

    fn hat(&mut self, beat: f32, gain: f32, open: bool) {
        let start = self.start(beat);
        let decay = if open { 21.0 } else { 64.0 };
        let mut previous = 0.0;
        let mut low = 0.0;
        for i in 0..(4.5 / decay * RATE as f32) as usize {
            let t = i as f32 / RATE as f32;
            let x = self.rng.next();
            let high = x - previous;
            previous = x;
            low += 0.61 * (high - low);
            let metal = (TAU * 4560.0 * t).sin() * (TAU * 2730.0 * t).sin();
            let sample = (0.7 * low + 0.16 * metal) * (-t * decay).exp() * (t * 560.0).min(1.0);
            self.put(start, i, sample * gain);
        }
    }

    fn finish(self) -> Vec<f32> {
        let low = lowpass_periodic(&self.buf, 31.0);
        let mut signal = lowpass_periodic(&self.buf, 6300.0);
        for (sample, dc) in signal.iter_mut().zip(low) {
            let clean = *sample - dc;
            // Trim drum peaks before normalization to preserve the tune underneath.
            *sample = clean / (1.0 + 0.42 * clean.abs());
        }
        signal
    }
}

#[derive(Clone, Copy)]
enum ScoreCue {
    Count,
    Go,
    Lap,
    FinalLap,
    Finish,
}

impl ScoreCue {
    fn pcm(self) -> Vec<i16> {
        let (bpm, beats, gain) = match self {
            Self::Count => (300.0, 1, 0.39),
            Self::Go => (148.0, 1, 0.48),
            Self::Lap => (148.0, 1, 0.35),
            Self::FinalLap => (148.0, 2, 0.55),
            Self::Finish => (148.0, 4, 0.59),
        };
        let mut s = Song::new(bpm, beats, 0x42C9_F761);
        match self {
            Self::Count => s.note(0.0, 0.38, 73.0, 0.72, Voice::Pluck),
            Self::Go => {
                s.chord(0.0, 0.64, &[66.0, 73.0, 81.0], 0.36, Voice::Brass);
                s.note(0.35, 0.32, 85.0, 0.42, Voice::Pluck);
            }
            Self::Lap => {
                s.note(0.0, 0.32, 81.0, 0.44, Voice::Pluck);
                s.note(0.30, 0.42, 85.0, 0.57, Voice::Keys);
            }
            Self::FinalLap => {
                s.kick(0.0, 0.56);
                s.chord(0.0, 0.33, &[66.0, 73.0, 76.0], 0.38, Voice::Brass);
                s.chord(0.37, 0.36, &[69.0, 76.0, 81.0], 0.38, Voice::Brass);
                s.chord(0.76, 0.86, &[73.0, 78.0, 85.0], 0.41, Voice::Lead);
            }
            Self::Finish => {
                s.kick(0.0, 0.50);
                s.note(0.0, 0.62, 78.0, 0.46, Voice::Brass);
                s.note(0.48, 0.50, 81.0, 0.48, Voice::Brass);
                s.note(0.87, 0.65, 85.0, 0.51, Voice::Lead);
                s.chord(1.41, 1.72, &[54.0, 66.0, 73.0, 81.0, 90.0], 0.40, Voice::Brass);
                s.snare(1.41, 0.37);
            }
        }
        let mut samples = s.finish();
        let last = samples.len() - 1;
        let edge = (0.006 * RATE as f32).round() as usize;
        for i in 0..edge {
            let fade = i as f32 / edge as f32;
            samples[i] *= fade;
            samples[last - i] *= fade;
        }
        to_pcm(&samples, gain)
    }
}

const LOBBY_BPM: f32 = 108.0;
const LOBBY_BARS: usize = 24;

// A swung electric-key arrangement: a warm turnaround and a pentatonic
// answer trade places under the same theme used by the race score.
pub fn lobby_song() -> Vec<f32> {
    const ROOTS: [f32; 8] = [50.0, 47.0, 40.0, 45.0, 43.0, 42.0, 40.0, 45.0];
    const CHORDS: [[f32; 4]; 8] = [
        [54.0, 57.0, 61.0, 64.0],
        [54.0, 57.0, 61.0, 62.0],
        [55.0, 59.0, 62.0, 66.0],
        [55.0, 59.0, 61.0, 66.0],
        [55.0, 59.0, 62.0, 69.0],
        [54.0, 57.0, 61.0, 64.0],
        [55.0, 59.0, 62.0, 66.0],
        [57.0, 61.0, 64.0, 67.0],
    ];
    const THEME: &[PhraseNote] = &[
        (0, 0.0, 78.0, 0.43),
        (0, 0.82, 81.0, 0.39),
        (0, 1.50, 85.0, 0.84),
        (0, 2.75, 83.0, 0.44),
        (0, 3.40, 81.0, 0.45),
        (1, 0.12, 78.0, 0.70),
        (1, 1.10, 76.0, 0.41),
        (1, 1.75, 73.0, 0.39),
        (1, 2.48, 76.0, 0.75),
        (1, 3.42, 78.0, 0.40),
        (2, 0.0, 81.0, 0.43),
        (2, 0.82, 83.0, 0.39),
        (2, 1.50, 86.0, 0.83),
        (2, 2.72, 85.0, 0.42),
        (2, 3.42, 81.0, 0.45),
        (3, 0.14, 79.0, 0.40),
        (3, 1.10, 76.0, 0.44),
        (3, 1.78, 73.0, 0.54),
        (3, 2.75, 76.0, 0.83),
    ];
    const ANSWER: &[PhraseNote] = &[
        (0, 0.22, 78.0, 0.58),
        (0, 1.25, 79.0, 0.48),
        (0, 2.62, 83.0, 0.94),
        (1, 0.5, 81.0, 0.42),
        (1, 1.1, 85.0, 0.58),
        (1, 2.31, 81.0, 0.49),
        (1, 3.35, 76.0, 0.50),
        (2, 0.30, 79.0, 0.64),
        (2, 1.25, 78.0, 0.43),
        (2, 2.60, 74.0, 0.63),
        (3, 0.68, 73.0, 0.43),
        (3, 1.57, 76.0, 0.97),
        (3, 3.05, 81.0, 0.67),
    ];
    let mut s = Song::new(LOBBY_BPM, LOBBY_BARS * 4, 0x2468_ACE1);
    for bar in 0..LOBBY_BARS {
        let chord = bar % ROOTS.len();
        let base = bar as f32 * 4.0;
        let section = bar / 8;
        let root = ROOTS[chord];
        for (beat, length, offset, gain) in [
            (0.0, 0.62, 0.0, 0.36),
            (0.92, 0.40, 12.0, 0.24),
            (1.58, 0.49, 7.0, 0.30),
            (2.46, 0.55, 0.0, 0.35),
            (3.32, 0.40, 7.0, 0.25),
        ] {
            s.note(base + beat, length, root + offset, gain, Voice::Bass);
        }
        let keys = CHORDS[chord];
        s.chord(base, 1.44, &keys, 0.107, Voice::Keys);
        s.chord(base + 1.55, 0.51, &keys, 0.124, Voice::Keys);
        s.chord(base + 2.67, 0.82, &keys[1..], 0.09, Voice::Keys);
        if section > 0 {
            for (i, midi) in keys.iter().enumerate() {
                s.note(base + 2.0 + i as f32 * 0.41, 0.31, midi + 12.0, 0.062, Voice::Pluck);
            }
        }
        s.kick(base, 0.43);
        s.kick(base + 2.48, 0.36);
        if bar % 4 == 3 {
            s.kick(base + 3.68, 0.23);
        }
        s.snare(base + 1.0, 0.32);
        s.snare(base + 3.0, 0.35);
        if bar % 4 == 1 {
            s.snare(base + 2.68, 0.097);
        }
        for i in 0..8 {
            let swung = i as f32 * 0.5 + if i % 2 == 1 { 0.067 } else { 0.0 };
            s.hat(
                base + swung,
                if i % 2 == 1 { 0.13 } else { 0.076 },
                section > 0 && i == 5,
            );
        }
    }
    s.phrase(0, THEME, 0.34, Voice::Keys, true);
    s.phrase(4, ANSWER, 0.28, Voice::Pluck, true);
    s.phrase(8, ANSWER, 0.31, Voice::Keys, true);
    s.phrase(12, THEME, 0.28, Voice::Pluck, true);
    s.phrase(16, THEME, 0.31, Voice::Lead, true);
    s.phrase(20, ANSWER, 0.29, Voice::Keys, true);
    s.finish()
}

const RACE_BPM: f32 = 148.0;
const RACE_BARS: usize = 40;

/// A full street-race arrangement: the opening hook, two different
/// breakdowns, and two returns with added harmony and a busier rhythm.
pub fn race_song() -> Vec<f32> {
    const ROOTS: [f32; 8] = [42.0, 38.0, 45.0, 40.0, 47.0, 38.0, 43.0, 37.0];
    const CHORDS: [[f32; 4]; 8] = [
        [57.0, 61.0, 64.0, 66.0],
        [54.0, 57.0, 61.0, 64.0],
        [57.0, 61.0, 64.0, 71.0],
        [56.0, 59.0, 62.0, 66.0],
        [57.0, 62.0, 66.0, 69.0],
        [57.0, 61.0, 64.0, 66.0],
        [55.0, 59.0, 62.0, 66.0],
        [56.0, 59.0, 61.0, 65.0],
    ];
    const HOOK: &[PhraseNote] = &[
        (0, 0.0, 78.0, 0.42),
        (0, 0.80, 81.0, 0.42),
        (0, 1.50, 85.0, 0.93),
        (0, 2.75, 83.0, 0.39),
        (0, 3.25, 81.0, 0.63),
        (1, 0.22, 78.0, 0.57),
        (1, 1.0, 76.0, 0.38),
        (1, 1.52, 73.0, 0.80),
        (1, 2.82, 76.0, 0.40),
        (1, 3.35, 78.0, 0.42),
        (2, 0.0, 81.0, 0.42),
        (2, 0.80, 83.0, 0.43),
        (2, 1.51, 85.0, 0.49),
        (2, 2.22, 88.0, 0.97),
        (2, 3.45, 85.0, 0.43),
        (3, 0.22, 83.0, 0.54),
        (3, 1.0, 81.0, 0.43),
        (3, 1.76, 76.0, 0.64),
        (3, 2.82, 73.0, 0.88),
    ];
    const RESPONSE: &[PhraseNote] = &[
        (0, 0.46, 78.0, 0.48),
        (0, 1.07, 81.0, 0.44),
        (0, 1.69, 86.0, 0.89),
        (0, 2.94, 85.0, 0.46),
        (0, 3.50, 83.0, 0.36),
        (1, 0.10, 81.0, 1.03),
        (1, 1.50, 78.0, 0.54),
        (1, 2.32, 76.0, 0.43),
        (1, 3.08, 73.0, 0.73),
        (2, 0.35, 79.0, 0.59),
        (2, 1.13, 83.0, 0.64),
        (2, 2.09, 86.0, 1.18),
        (3, 0.36, 85.0, 0.69),
        (3, 1.36, 80.0, 0.54),
        (3, 2.39, 77.0, 0.45),
        (3, 3.02, 73.0, 0.94),
    ];
    let mut s = Song::new(RACE_BPM, RACE_BARS * 4, 0x1357_9BDF);
    for bar in 0..RACE_BARS {
        let section = bar / 8;
        let chord = bar % ROOTS.len();
        let base = bar as f32 * 4.0;
        let root = ROOTS[chord];
        let strip = matches!(section, 1 | 3);
        let keys = CHORDS[chord];

        for (beat, length, offset, gain) in [
            (0.0, 0.38, 0.0, 0.42),
            (0.58, 0.29, 12.0, 0.28),
            (1.23, 0.42, 0.0, 0.39),
            (1.83, 0.26, 7.0, 0.23),
            (2.45, 0.38, 0.0, 0.43),
            (3.04, 0.29, 12.0, 0.29),
            (3.56, 0.35, 7.0, 0.33),
        ] {
            s.note(base + beat, length, root + offset, gain, Voice::Bass);
        }
        s.chord(base, 0.8, &keys, 0.091, Voice::Keys);
        s.chord(base + 2.0, 0.55, &keys, 0.109, Voice::Keys);
        if !strip {
            s.chord(base + 0.79, 0.30, &keys[1..], 0.079, Voice::Brass);
            s.chord(base + 3.46, 0.25, &keys[1..], 0.087, Voice::Brass);
        }
        if section > 0 {
            for (i, index) in [0, 2, 1, 3, 1, 2].into_iter().enumerate() {
                s.note(
                    base + 0.38 + i as f32 * 0.53,
                    0.27,
                    keys[index] + 12.0,
                    0.078,
                    Voice::Pluck,
                );
            }
        }

        s.kick(base, 0.57);
        s.kick(base + 2.45, 0.52);
        if !strip || chord >= 4 {
            s.kick(base + 1.58, 0.45);
            s.kick(base + 3.55, 0.46);
        }
        s.snare(base + 1.0, 0.43);
        s.snare(base + 3.0, 0.45);
        if chord == 3 || chord == 7 {
            s.snare(base + 3.48, 0.19);
            s.snare(base + 3.75, 0.23);
        } else if chord % 2 == 0 {
            s.snare(base + 2.76, 0.11);
        }
        for i in 0..8 {
            s.hat(
                base + i as f32 * 0.5,
                if i % 2 == 1 { 0.15 } else { 0.078 },
                i == 3 || i == 7,
            );
        }
        if section == 4 {
            for beat in [0.77, 2.76, 3.77] {
                s.hat(base + beat, 0.11, false);
            }
        }
    }
    for bar in [0, 16, 32] {
        s.phrase(bar, HOOK, 0.38, Voice::Lead, true);
        s.phrase(bar + 4, RESPONSE, 0.35, Voice::Lead, true);
    }
    s.phrase(8, HOOK, 0.29, Voice::Pluck, true);
    s.phrase(12, RESPONSE, 0.32, Voice::Keys, true);
    s.phrase(24, RESPONSE, 0.30, Voice::Pluck, true);
    s.phrase(28, HOOK, 0.32, Voice::Brass, true);
    s.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaker_band_rms(samples: &[f32], peak: f32, level: f32) -> f32 {
        let low = lowpass_periodic(samples, 300.0);
        let high = lowpass_periodic(samples, 4000.0);
        let source_peak = samples.iter().fold(0.0f32, |max, value| max.max(value.abs()));
        let sum: f32 = high.iter().zip(low).map(|(h, l)| (h - l).powi(2)).sum();
        (sum / samples.len() as f32).sqrt() * peak * level / source_peak
    }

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
        assert!((lobby.len() as f32 / RATE as f32 - LOBBY_BARS as f32 * 240.0 / LOBBY_BPM).abs() < 0.01);
        assert_seamless("lobby", &lobby);
        let race = race_song();
        assert!((race.len() as f32 / RATE as f32 - RACE_BARS as f32 * 240.0 / RACE_BPM).abs() < 0.01);
        assert_seamless("race", &race);
        // Keep the lead above either steady effect at their full race levels on a small speaker.
        let music = speaker_band_rms(&race, SCORE_PEAK, RACE_SCORE_LEVEL);
        let motor = speaker_band_rms(&engine, 0.9, 0.25);
        let tire = speaker_band_rms(&squeal, 0.8, SLIDE_LEVEL);
        assert!(
            music > 1.4 * motor.max(tire),
            "music={music:.3}, motor={motor:.3}, tire={tire:.3}"
        );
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

    #[test]
    fn short_race_cues_have_clean_edges_and_headroom() {
        for cue in [
            RaceCue::Launch,
            RaceCue::Pad,
            RaceCue::Mini,
            RaceCue::Double,
            RaceCue::Nitro,
            RaceCue::Bite,
            RaceCue::Cut,
            RaceCue::Scrape,
            RaceCue::Impact,
            RaceCue::Contact,
        ] {
            let pcm = cue.pcm();
            let peak = pcm.iter().copied().map(i16::abs).max().unwrap();
            assert_eq!((pcm[0], pcm[pcm.len() - 1]), (0, 0), "{cue:?}");
            assert!((7000..18000).contains(&peak), "{cue:?}: peak {peak}");
        }
        let impact = RaceCue::Impact.pcm();
        let contact = RaceCue::Contact.pcm();
        assert!(impact.len() > contact.len() * 2);
        for cue in [
            ScoreCue::Count,
            ScoreCue::Go,
            ScoreCue::Lap,
            ScoreCue::FinalLap,
            ScoreCue::Finish,
        ] {
            let pcm = cue.pcm();
            let peak = pcm.iter().copied().map(i16::abs).max().unwrap();
            assert_eq!((pcm[0], pcm[pcm.len() - 1]), (0, 0));
            assert!((11000..20000).contains(&peak));
        }
    }
}
