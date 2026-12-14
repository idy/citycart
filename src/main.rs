//! CityCart · 城市卡丁车: PopKart-style 3D arcade street drift racer for
//! Gizlet handhelds, macOS, Windows, Linux, and WebAssembly.
//!
//! Environment:
//! - `GIZLET_APP_DIR`: package root holding `assets/`.
//! - `GIZLET_SAVE_DIR`: save directory (`save.json`).
//! - `GIZLET_LANG=en`: English UI (Simplified Chinese otherwise).
//! - `GIZLET_SWAP_AB=1`: swap controller A/B face buttons.
//! - `CITYCART_WINDOW=WxH`: desktop window size (default 1024x768).
//! - `CITYCART_MUTE=1`: disable audio.
//! - `CITYCART_AUTOPILOT=1`: AI drives the player kart.
//! - `CITYCART_CAPTURE=FILE.png` + `CITYCART_SCENE=title|modes|grid|race|boost|impact|lab|lab-drift|garage|style|dealer|rush|f1|license|pause|result|stamp`:
//!   render one deterministic hidden-window frame to PNG and exit.
//! - `CITYCART_BODY_KIT=aurora|gale|blaze`: select a body for hidden captures and profiling.
//! - `CITYCART_PROFILE_FRAMES=N`: benchmark N autopilot race frames and print 3D stats.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(dead_code)]

mod audio;
mod economy;
mod glb;
mod input;
mod m3;
mod registry;
mod render3d;
mod screens;
mod sim;
mod track;
mod ui;

use crate::audio::AudioBank;
use crate::economy::{LicenseTier, RaceMode, SaveData};
use crate::input::Controls;
use crate::registry::Registry;
use crate::render3d::Renderer3D;
use crate::screens::{App, Screen};
use crate::sim::{F1Phase, RaceInput, RaceSession, Technique};
use raylib_sys::{self as ffi, ConfigFlags as F};
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};

const KMS: bool = cfg!(feature = "gizlet-os");

static STOP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
fn install_sigterm() {
    extern "C" fn on_term(_: libc::c_int) {
        STOP.store(true, Ordering::Relaxed);
    }
    unsafe {
        libc::signal(
            libc::SIGTERM,
            on_term as extern "C" fn(libc::c_int) as libc::sighandler_t,
        );
    }
}

#[cfg(not(unix))]
fn install_sigterm() {}

#[cfg(target_os = "emscripten")]
fn browser_framebuffer() -> (i32, i32) {
    unsafe extern "C" {
        fn cc_screen_pixels(axis: i32) -> i32;
    }
    unsafe { (cc_screen_pixels(0).max(320), cc_screen_pixels(1).max(240)) }
}

#[cfg(target_os = "emscripten")]
fn window_in_front() -> bool {
    unsafe extern "C" {
        fn emscripten_run_script_int(script: *const std::ffi::c_char) -> i32;
    }
    let s =
        c"globalThis.gizletInput?.active ? (globalThis.gizletInput.active() ? 1 : 0) : (document.hasFocus() ? 1 : 0)";
    unsafe { emscripten_run_script_int(s.as_ptr()) == 1 }
}

#[cfg(not(target_os = "emscripten"))]
fn window_in_front() -> bool {
    unsafe { ffi::IsWindowFocused() }
}

fn env_size(name: &str) -> Option<(i32, i32)> {
    let v = std::env::var(name).ok()?;
    let (w, h) = v.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

fn run_check_install() {
    let reg = Registry::load().expect("load CityCart registries");
    for v in &reg.vehicles {
        let p = v.dir.join(&v.body_glb);
        assert!(p.is_file(), "missing {}", p.display());
        let p_lite = v.dir.join(&v.lite_glb);
        assert!(p_lite.is_file(), "missing {}", p_lite.display());
        for kit in v.body_kits.iter().skip(1) {
            for file in [&kit.body_glb, &kit.lite_glb] {
                let path = v.dir.join(file);
                assert!(path.is_file(), "missing {}", path.display());
            }
        }
    }
    for name in registry::DRIVER_MODELS {
        for suffix in ["", "_bike", "_ai", "_bike_ai", "_close", "_bike_close", "_studio"] {
            let path = reg.root.join("vehicles/common").join(format!("{name}{suffix}.glb"));
            assert!(path.is_file(), "missing {}", path.display());
        }
    }
    assert!(reg.root.join("vehicles/common/racers.png").is_file(), "missing driver atlas");
    let save = SaveData::fresh(&reg);
    let mut sim = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", None, None);
    sim.countdown_t = 0.0;
    for _ in 0..18_000 {
        let inp = sim.autopilot_input(0);
        sim.step(inp, &reg);
        if sim.outcome.is_some() {
            break;
        }
    }
    let out = sim.outcome.as_ref().unwrap_or_else(|| {
        panic!(
            "autopilot did not finish Shanghai Bund Time Attack (lap={}/{} s={:.1} speed={:.1} lat={:.1} pos={:?})",
            sim.player().lap,
            sim.total_laps,
            sim.player().s,
            sim.player().speed,
            sim.player().lateral,
            sim.player().pos
        )
    });
    println!(
        "CityCart install check OK: {} vehicles, {} parts, {} tracks; Shanghai Bund Time Attack finished in {}.",
        reg.vehicles.len(),
        reg.parts.len(),
        reg.tracks.len(),
        sim::format_time_ms(out.time_ms)
    );
}

fn setup_capture_scene(app: &mut App, scene: &str) -> u32 {
    // Captures show screens after their entrance animations have finished.
    app.screen_t = 5.0;
    app.focus_t = 5.0;
    match scene {
        "drivers" | "portraits" => {
            app.screen = Screen::Garage;
            app.garage_tab = screens::DRIVER_TAB;
            app.garage_row = app.save.driver_index;
            app.driver_closeup = scene == "portraits";
            app.orbit_yaw = 0.46;
        }
        "title" => {
            app.screen = Screen::Title;
            app.orbit_yaw = 0.58;
            app.title_sel = 0;
        }
        "grid" => {
            app.start_race(RaceMode::StreetRace, "shanghai_bund", None, None);
            return 4;
        }
        "lab" | "lab-drift" => {
            app.start_race(RaceMode::DriftLab, "drift_lab", None, None);
            if scene == "lab-drift" {
                if let Some(sim) = &mut app.sim {
                    let gas = RaceInput { throttle: true, ..RaceInput::default() };
                    for _ in 0..145 {
                        sim.step(gas, &app.reg);
                    }
                    let turn = RaceInput { drift: true, steer: 1, ..gas };
                    for _ in 0..40 {
                        sim.step(turn, &app.reg);
                    }
                }
            }
            return 4;
        }
        "boost" | "impact" => {
            app.start_race(RaceMode::StreetRace, "shanghai_bund", None, None);
            if let Some(sim) = &mut app.sim {
                sim.countdown_t = 0.0;
                for _ in 0..155 {
                    let input = sim.autopilot_input(0);
                    sim.step(input, &app.reg);
                }
                sim.sfx_queue.clear();
                let mut input = RaceInput { throttle: true, ..RaceInput::default() };
                if scene == "boost" {
                    let kart = &mut sim.racers[0];
                    kart.nitro_active_t = 0.0;
                    kart.nitro_bottles = 1;
                    kart.prev_nitro = false;
                    input.nitro = true;
                } else {
                    let road = sim.track.segs[60];
                    let kart = &mut sim.racers[0];
                    kart.pos = road.pos + road.right * (road.half_width + 0.75);
                    kart.heading = road.fwd.x.atan2(road.fwd.z) + 1.18;
                    kart.visual_yaw = kart.heading;
                    kart.speed = 34.0;
                    kart.s = road.s;
                    kart.seg_hint = 60;
                }
                sim.step(input, &app.reg);
            }
            return 5;
        }
        "race" => {
            // Showcase TOFU-86 mid-drift with sparks & boost on sunlit Shanghai Bund!
            let tofu = app.reg.vehicle("tofu86").clone();
            let _ = app.save.earn_coins(2000);
            let _ = app.save.buy_vehicle(&tofu);
            app.save.active_kart_mut().upgrades.engine = 3;
            app.save.active_kart_mut().upgrades.ecu = 3;
            app.start_race(RaceMode::StreetRace, "shanghai_bund", None, None);
            if let Some(sim) = &mut app.sim {
                sim.countdown_t = 0.0;
                for _ in 0..300 {
                    let inp = sim.autopilot_input(0);
                    sim.step(inp, &app.reg);
                }
                // Trigger an iconic drift + nitro flame + double-boost banner for dynamic action shot!
                sim.racers[0].nitro_bottles = 2;
                sim.racers[0].nitro_gauge = 0.72;
                sim.racers[0].nitro_active_t = 1.6;
                sim.racers[0].drifting = true;
                sim.racers[0].drift_dir = 1.0;
                sim.racers[0].slip_angle = -0.42;
                sim.racers[0].last_tech = Some((Technique::DoubleBoost, 1.5));
                for _ in 0..18 {
                    let mut inp = sim.autopilot_input(0);
                    inp.drift = true;
                    inp.steer = 1;
                    sim.step(inp, &app.reg);
                }
            }
            let zh = app.zh();
            app.hud_cur = Some((
                crate::screens::HudMsg {
                    text: Technique::DoubleBoost.label(zh).into(),
                    color: ui::pal::GOLD,
                    big: true,
                },
                0.4,
            ));
            return 4;
        }
        "garage" => {
            let tofu = app.reg.vehicle("tofu86").clone();
            let _ = app.save.earn_coins(3200);
            let _ = app.save.buy_vehicle(&tofu);
            app.save.active_kart_mut().upgrades.engine = 3;
            app.save.active_kart_mut().upgrades.wheels = 2;
            app.save.active_kart_mut().upgrades.nitro = 3;
            app.save.active_kart_mut().upgrades.ecu = 3;
            app.screen = Screen::Garage;
            app.garage_tab = 0;
            app.garage_row = 0;
            app.orbit_yaw = 0.65;
        }
        "style" | "dealer" => {
            app.screen = Screen::Garage;
            app.garage_tab = if scene == "style" { 1 } else { 2 };
            app.garage_row = 0;
            app.garage_col = 2;
            let kart = app.save.active_kart();
            let def = app.reg.vehicle(&kart.vehicle_id);
            if scene == "style" && !def.body_kits.is_empty() {
                app.garage_row = screens::KIT_ROW;
                app.garage_col = def.kit_index(&kart.body_kit);
            }
            app.orbit_yaw = 0.9;
        }
        "modes" => {
            app.screen = Screen::Modes;
            app.mode_sel = 0;
        }
        "pause" | "result" | "stamp" => {
            if scene == "stamp" {
                for id in ["l3_1", "l3_2"] {
                    app.save.passed_exams.insert(id.to_string());
                }
                app.start_race(RaceMode::TimeAttack, "shanghai_bund", Some("l3_3"), None);
            } else {
                app.start_race(RaceMode::Knockout, "shanghai_bund", None, None);
            }
            if let Some(sim) = &mut app.sim {
                sim.countdown_t = 0.0;
                for _ in 0..600 {
                    let inp = sim.autopilot_input(0);
                    sim.step(inp, &app.reg);
                }
            }
            if scene == "pause" {
                app.pause_sel = Some(2);
                return 4;
            }
            // Finish the race for the results screen.
            app.autopilot = true;
            if let Some(sim) = &mut app.sim {
                for _ in 0..40_000 {
                    let inp = sim.autopilot_input(0);
                    sim.step(inp, &app.reg);
                    if sim.outcome.is_some() {
                        break;
                    }
                }
                sim.apply_outcome_to_save(&mut app.save);
            }
            app.set_screen(Screen::Result);
            app.screen_t = 5.0;
            app.focus_t = 5.0;
            return 4;
        }
        "rush" => {
            app.start_race(RaceMode::CheckpointRush, "shanghai_bund", None, None);
            if let Some(sim) = &mut app.sim {
                sim.countdown_t = 0.0;
                for _ in 0..320 {
                    let inp = sim.autopilot_input(0);
                    sim.step(inp, &app.reg);
                }
                sim.rush_gates = 3;
                sim.rush_timer_s = 19.8;
                sim.racers[0].nitro_bottles = 1;
                sim.racers[0].nitro_gauge = 0.68;
                sim.banner = Some(("HOT GATE #3  +8.2s!".into(), 1.2));
            }
            return 4;
        }
        "f1" => {
            let tofu = app.reg.vehicle("tofu86").clone();
            let _ = app.save.earn_coins(2500);
            let _ = app.save.buy_vehicle(&tofu);
            app.save.license = LicenseTier::L1;
            app.start_race(RaceMode::CityF1GP, "shanghai_bund", None, None);
            if let Some(sim) = &mut app.sim {
                // Jump straight into 4-lap Grand Prix pack racing right on the Bund DRS straight!
                sim.countdown_t = 0.0;
                sim.f1_phase = F1Phase::Qualifying;
                for _ in 0..4200 {
                    let inp = sim.autopilot_input(0);
                    sim.step(inp, &app.reg);
                    if sim.f1_phase == F1Phase::GrandPrix {
                        break;
                    }
                }
                sim.countdown_t = 0.0;
                for _ in 0..170 {
                    let inp = sim.autopilot_input(0);
                    sim.step(inp, &app.reg);
                }
                sim.racers[0].drs_available = true;
                sim.racers[0].drs_active = true;
                sim.racers[0].tire_wear = 0.78;
                sim.racers[0].nitro_bottles = 1;
                sim.racers[0].nitro_gauge = 0.55;
                sim.racers[0].last_tech = Some((Technique::Drs, 1.5));
            }
            return 4;
        }
        "license" => {
            app.save.license = LicenseTier::L2;
            for id in ["l3_1", "l3_2", "l3_3", "l2_1", "l2_2", "l2_3"] {
                app.save.passed_exams.insert(id.to_string());
            }
            app.screen = Screen::License;
            app.license_sel = 6; // Highlight L1 exam
        }
        _ => {
            app.screen = Screen::Title;
        }
    }
    4
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        let ver = option_env!("GIZLET_APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        println!("citycart {ver}");
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--check-install") {
        run_check_install();
        return;
    }

    install_sigterm();

    let capture = std::env::var("CITYCART_CAPTURE").ok();
    let scene = std::env::var("CITYCART_SCENE").unwrap_or_else(|_| "title".into());
    let profile_frames: Option<usize> = std::env::var("CITYCART_PROFILE_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&n| n > 0 && n <= 10_000);
    let hidden = capture.is_some() || profile_frames.is_some();

    let mut flags = F::FLAG_VSYNC_HINT as u32;
    if !KMS && !cfg!(target_os = "emscripten") {
        flags |= F::FLAG_MSAA_4X_HINT as u32;
        if !hidden || std::env::var("CITYCART_TEST_HIDPI").is_ok_and(|v| v == "1") {
            flags |= F::FLAG_WINDOW_RESIZABLE as u32 | F::FLAG_WINDOW_HIGHDPI as u32;
        }
    }
    if hidden {
        flags |= F::FLAG_WINDOW_HIDDEN as u32;
    }

    let asked = env_size("CITYCART_WINDOW");
    #[cfg(not(target_os = "emscripten"))]
    let (win_w, win_h) = if KMS { (0, 0) } else { asked.unwrap_or((1024, 768)) };
    #[cfg(target_os = "emscripten")]
    let (win_w, win_h) = browser_framebuffer();

    // Hidden runs (captures, profiling) must never take focus or show in the
    // Dock: keep GLFW from switching the app to the regular activation policy.
    #[cfg(all(target_os = "macos", not(feature = "gizlet-os")))]
    if hidden {
        unsafe extern "C" {
            fn glfwInitHint(hint: std::ffi::c_int, value: std::ffi::c_int);
        }
        const GLFW_COCOA_MENUBAR: std::ffi::c_int = 0x0005_1002;
        unsafe { glfwInitHint(GLFW_COCOA_MENUBAR, 0) };
    }

    let batch = unsafe {
        ffi::SetTraceLogLevel(if KMS {
            ffi::TraceLogLevel::LOG_INFO
        } else {
            ffi::TraceLogLevel::LOG_ERROR
        } as i32);
        ffi::SetConfigFlags(flags);
        ffi::InitWindow(win_w, win_h, c"CityCart · 城市卡丁车".as_ptr());
        if !ffi::IsWindowReady() || ffi::rlGetShaderIdDefault() == 0 {
            eprintln!("citycart: failed to initialize graphics window");
            std::process::exit(1);
        }
        let mut batch = Box::new(if KMS {
            ffi::rlLoadRenderBatch(24, 4096)
        } else {
            ffi::rlLoadRenderBatch(32, 2048)
        });
        ffi::rlSetRenderBatchActive(batch.as_mut());
        ffi::SetExitKey(0);
        ffi::SetTargetFPS(if profile_frames.is_some() { 0 } else { 60 });
        if !KMS && !cfg!(target_os = "emscripten") && !hidden {
            ffi::SetWindowMinSize(320, 240);
        }
        batch
    };

    let audio_ready = !hidden
        && std::env::var("CITYCART_MUTE").map_or(true, |v| v != "1")
        && unsafe {
            ffi::InitAudioDevice();
            ffi::IsAudioDeviceReady()
        };

    let reg = Registry::load().unwrap_or_else(|e| {
        eprintln!("citycart: failed to load registries: {e}");
        unsafe { ffi::CloseWindow() };
        std::process::exit(1);
    });
    let save = if capture.is_some() {
        SaveData::fresh(&reg)
    } else {
        SaveData::load(&reg)
    };
    let r3d = Renderer3D::new(&reg).unwrap_or_else(|e| {
        eprintln!("citycart: failed to load 3D assets: {e}");
        unsafe { ffi::CloseWindow() };
        std::process::exit(1);
    });
    let audio = AudioBank::new(audio_ready);

    let mut controls = Controls::new();
    let mut app = App::new(reg, save, audio, r3d);
    if capture.is_some() {
        if let Ok(vehicle) = std::env::var("CITYCART_VEHICLE") {
            if let Some(def) = app.reg.vehicles.iter().find(|v| v.id == vehicle) {
                *app.save.active_kart_mut() = crate::economy::KartInstance::new(app.save.active_uid, def);
            }
        }
        if let Some(driver) = std::env::var("CITYCART_DRIVER")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
        {
            app.save.driver_index = driver.min(crate::economy::DRIVER_COUNT - 1);
        }
    }
    if hidden {
        if let Ok(id) = std::env::var("CITYCART_BODY_KIT") {
            let kart = app.save.active_kart_mut();
            let def = app.reg.vehicle(&kart.vehicle_id);
            if let Some(kit) = def.body_kits.get(def.kit_index(&id)) {
                kart.body_kit.clone_from(&kit.id);
            }
        }
    }
    app.autopilot = std::env::var("CITYCART_AUTOPILOT").is_ok_and(|v| v == "1") || profile_frames.is_some();

    let mut frames_left = capture.as_ref().map(|_| setup_capture_scene(&mut app, &scene));
    if profile_frames.is_some() {
        // CITYCART_PROFILE_MODE=knockout profiles the v0.2 benchmark race.
        let mode = if std::env::var("CITYCART_PROFILE_MODE").is_ok_and(|v| v == "knockout") {
            RaceMode::Knockout
        } else {
            RaceMode::StreetRace
        };
        app.start_race(mode, "shanghai_bund", None, None);
        if let Some(sim) = &mut app.sim {
            sim.countdown_t = 0.0;
        }
    }

    let start = unsafe { ffi::GetTime() };
    #[cfg(target_os = "emscripten")]
    let mut last_fb = unsafe { (ffi::GetScreenWidth(), ffi::GetScreenHeight()) };
    #[cfg(target_os = "emscripten")]
    let mut last_js_screen: Option<(Screen, bool)> = None;

    let mut prof_count = 0usize;
    let mut prof_draws_sum = 0usize;
    let mut prof_draws_max = 0usize;
    let mut prof_tris_sum = 0usize;
    let mut prof_tris_max = 0usize;
    let prof_t0 = unsafe { ffi::GetTime() };

    while !STOP.load(Ordering::Relaxed) && !unsafe { ffi::WindowShouldClose() } {
        #[cfg(target_os = "emscripten")]
        {
            let next = browser_framebuffer();
            if next != last_fb {
                unsafe { ffi::SetWindowSize(next.0, next.1) };
                last_fb = next;
            }
        }

        let dt = if hidden {
            1.0 / 60.0
        } else {
            unsafe { ffi::GetFrameTime() }.min(0.1)
        };
        let now = unsafe { ffi::GetTime() } - start;
        controls.poll(dt, now);

        let focused = KMS || hidden || window_in_front();
        if !focused && app.screen == Screen::Race && app.pause_sel.is_none() {
            controls.stop_rumble();
            app.pause_sel = Some(0);
        }

        if capture.is_none() || frames_left.is_some_and(|n| n > 1) {
            app.update(dt, &mut controls);
        }

        #[cfg(target_os = "emscripten")]
        {
            let cur = (app.screen, app.pause_sel.is_some());
            if last_js_screen != Some(cur) {
                unsafe extern "C" {
                    fn emscripten_run_script(script: *const std::ffi::c_char);
                }
                let js = CString::new(format!(
                    "globalThis.ccScreen && globalThis.ccScreen('{}', {})",
                    cur.0.js_name(),
                    cur.1
                ))
                .unwrap();
                unsafe { emscripten_run_script(js.as_ptr()) };
                last_js_screen = Some(cur);
            }
        }

        let view = ui::begin_frame();
        let (sky_top, sky_hor) = app.sky_colors();
        let (cx, cy, cw, ch, fw, fh) = ui::canvas_rect(view);

        // Pre-BeginDrawing() 448x336 offscreen FBO pass on Gizlet OS (single main-FB pass on Panfrost!)
        let used_fbo = app.r3d.begin_handheld_fbo();
        if used_fbo {
            unsafe { ffi::ClearBackground(sky_hor) };
            let fbo_cam = ffi::Camera2D {
                offset: ffi::Vector2 { x: 0.0, y: 0.0 },
                target: ffi::Vector2 { x: 0.0, y: 0.0 },
                rotation: 0.0,
                zoom: 448.0 / ui::W,
            };
            if !app.r3d.has_panorama() {
                unsafe { ffi::BeginMode2D(fbo_cam) };
                ui::draw_sky_backdrop(sky_top, sky_hor, app.time_s);
                unsafe { ffi::EndMode2D() };
            }
            app.render_3d(0, 0, 448, 336, 448, 336);
            app.r3d.end_handheld_fbo();
        }

        let (sw, sh) = unsafe {
            if cfg!(target_os = "macos") {
                (ffi::GetRenderWidth() as f32, ffi::GetRenderHeight() as f32)
            } else {
                (ffi::GetScreenWidth() as f32, ffi::GetScreenHeight() as f32)
            }
        };

        unsafe {
            ffi::BeginDrawing();
            ffi::ClearBackground(app.r3d.sky_clear_color());
        }

        if used_fbo {
            let scale = fw as f32 / unsafe { ffi::GetScreenWidth() }.max(1) as f32;
            app.r3d.blit_handheld_fbo(
                cx as f32 / scale,
                cy as f32 / scale,
                cw as f32 / scale,
                ch as f32 / scale,
            );
        } else {
            if !app.r3d.has_panorama() {
                unsafe { ffi::BeginMode2D(ui::camera2d(view)) };
                ui::draw_sky_backdrop(sky_top, sky_hor, app.time_s);
                unsafe { ffi::EndMode2D() };
            }
            app.render_3d(cx, fh - cy - ch, cw, ch, fw, fh);
        }

        unsafe { ffi::BeginMode2D(ui::camera2d(view)) };
        app.draw_2d(&controls);
        unsafe { ffi::EndMode2D() };

        ui::letterbox(sw, sh, view);

        if let Some(target_n) = profile_frames {
            prof_count += 1;
            prof_draws_sum += app.r3d.last_draws;
            prof_draws_max = prof_draws_max.max(app.r3d.last_draws);
            prof_tris_sum += app.r3d.last_tris;
            prof_tris_max = prof_tris_max.max(app.r3d.last_tris);
            if prof_count >= target_n {
                let elapsed = (unsafe { ffi::GetTime() } - prof_t0).max(1e-4);
                println!(
                    "PROFILE {prof_count} frames: avg_ms={:.2} avg_draws={:.1} max_draws={} avg_tris={} max_tris={}",
                    (elapsed * 1000.0) / prof_count as f64,
                    prof_draws_sum as f64 / prof_count as f64,
                    prof_draws_max,
                    prof_tris_sum / prof_count,
                    prof_tris_max
                );
                unsafe { ffi::EndDrawing() };
                break;
            }
        }

        if let (Some(path), Some(rem)) = (&capture, &mut frames_left) {
            *rem -= 1;
            if *rem == 0 {
                unsafe {
                    ffi::rlDrawRenderBatchActive();
                    let img = ffi::LoadImageFromScreen();
                    if let Ok(c) = CString::new(path.as_str()) {
                        ffi::ExportImage(img, c.as_ptr());
                    }
                    ffi::UnloadImage(img);
                    ffi::EndDrawing();
                }
                break;
            }
        }

        unsafe { ffi::EndDrawing() };
    }

    drop(app);
    ui::unload();
    unsafe {
        if audio_ready {
            ffi::CloseAudioDevice();
        }
        ffi::rlSetRenderBatchActive(std::ptr::null_mut());
        ffi::rlUnloadRenderBatch(*batch);
        ffi::CloseWindow();
    }
}
