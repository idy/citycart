//! End-to-end route regressions run against the shipped registry.
use super::*;
use crate::economy::{LicenseTier, UpgradeLevels};

fn setup() -> (Registry, SaveData) {
    let reg = Registry::load().unwrap();
    let mut save = SaveData::fresh(&reg);
    save.license = LicenseTier::Pro;
    (reg, save)
}

#[test]
fn license_gates_reject_skips_but_keep_legacy_grades_and_marks() {
    let reg = Registry::load().unwrap();
    let mut save = SaveData::fresh(&reg);
    for ex in LICENSE_EXAMS {
        let required = ex.tier.prerequisite().unwrap();
        for held in LicenseTier::ALL {
            assert_eq!(ex.locked_by(held), (held < required).then_some(required));
        }
    }
    save.passed_exams.extend(["pro_1".into(), "pro_2".into()]);
    let wallet = save.coins;
    assert_eq!(save.check_license_promotion(), None);
    assert_eq!(save.license, LicenseTier::Rookie);
    // Old versions allowed a PRO license with no lower-tier marks.
    save.license = LicenseTier::Pro;
    let mut legacy: SaveData = serde_json::from_slice(&serde_json::to_vec(&save).unwrap()).unwrap();
    assert_eq!(legacy.check_license_promotion(), None);
    assert_eq!(legacy.license, LicenseTier::Pro);
    assert_eq!(legacy.passed_exams, save.passed_exams);
    assert_eq!(legacy.coins, wallet);
    assert!(LICENSE_EXAMS.iter().all(|ex| ex.locked_by(legacy.license).is_none()));
}

#[test]
fn license_failure_and_retries_do_not_use_the_last_race() {
    let reg = Registry::load().unwrap();
    let mut save = SaveData::fresh(&reg);
    save.save_dir = std::env::temp_dir().join(format!("citycart_retry_{}", std::process::id()));
    save.active_kart_mut().races_run = save.active_kart().max_races - 1;
    for exam in [Some("l3_3"), Some("l3_3"), None] {
        let mut race = RaceSession::new(&reg, &save, RaceMode::TimeAttack, "shanghai_bund", exam, None);
        race.finish_race(false, 1, 100_000, None);
        race.apply_outcome_to_save(&mut save);
        assert_eq!(save.active_kart().remaining_races(), u32::from(exam.is_some()));
        assert_eq!(save.active_kart().clunker, exam.is_none());
        assert_eq!(race.outcome.unwrap().just_clunked, exam.is_none());
    }
    std::fs::remove_file(save.save_dir.join("save.json")).unwrap();
    std::fs::remove_dir(save.save_dir).unwrap();
}

// Alternate sides, cut, tap twice and engage nitro on the next slide.
fn drive_lab_exam(race: &mut RaceSession, reg: &Registry) {
    let gas = RaceInput { throttle: true, ..Default::default() };
    let mut drive = |ticks, input| {
        for _ in 0..ticks {
            race.step(input, reg);
        }
    };
    for steer in [-1, 1, -1] {
        let drift = RaceInput { steer, drift: true, ..gas };
        drive(1, RaceInput { reset: true, ..Default::default() });
        drive(175, gas);
        drive(48, drift);
        drive(4, RaceInput { steer: -steer, ..gas });
        drive(1, RaceInput { steer: -steer, ..drift });
        drive(1, RaceInput::default());
        drive(21, gas);
        drive(1, RaceInput::default());
        drive(1, gas);
        drive(10, drift);
        drive(1, RaceInput { nitro: true, ..drift });
    }
}

#[test]
fn license_ladder_unlocks_twelve_tracks_and_the_world_finals() {
    let reg = Registry::load().unwrap();
    let mut save = SaveData::fresh(&reg);
    save.save_dir = std::env::temp_dir().join(format!("citycart_ladder_{}", std::process::id()));
    let world = reg.cups.iter().find(|c| c.calendar).unwrap();
    for ex in LICENSE_EXAMS {
        assert_eq!(ex.tier.prerequisite(), Some(save.license));
        assert!(world.check(&reg, &save).is_err());
        if ex.mode == RaceMode::Knockout {
            // Buy two engine upgrades from exam winnings through the ordinary garage.
            for _ in 0..2 {
                save.upgrade_active(crate::economy::UpgradeSlot::Engine).unwrap();
            }
        }
        let mut race = RaceSession::new(&reg, &save, ex.mode, ex.track_id, Some(ex.id), None);
        if ex.mode == RaceMode::DriftLab {
            drive_lab_exam(&mut race, &reg);
        } else {
            for _ in 0..120 * 360 {
                let input = if race.rush_gates >= 6 { RaceInput::default() } else { race.autopilot_input(0) };
                race.step(input, &reg);
                if race.outcome.is_some() {
                    break;
                }
            }
        }
        let outcome = race.outcome.as_ref().unwrap_or_else(|| panic!("{} timed out", ex.id));
        assert_eq!(outcome.exam_passed, Some(ex.id), "{} P{} in {} ms", ex.id, outcome.place, outcome.time_ms);
        let balance = save.coins + outcome.coins_earned;
        race.apply_outcome_to_save(&mut save);
        assert!(save.passed_exams.contains(ex.id));
        assert_eq!(save.active_kart().races_run, 0);
        let bonus = race.outcome.unwrap().license_promoted;
        assert_eq!(save.coins, balance + bonus.map_or(0, |(_, coins)| coins));
        if let Some((tier, coins)) = bonus {
            assert_eq!((tier, coins), (ex.tier, ex.tier.pass_bonus()));
            eprintln!("{} reached after {}", tier.code(), ex.id);
        }
    }
    assert_eq!(save.license, LicenseTier::Pro);
    assert_eq!(reg.tracks.iter().filter(|t| !t.is_lab && t.required_license() <= save.license).count(), 12);
    assert!(world.resume(&reg, &save).is_ok());
    std::fs::remove_file(save.save_dir.join("save.json")).unwrap();
    std::fs::remove_dir(save.save_dir).unwrap();
}

#[test]
fn every_route_can_be_driven_and_mirrored_in_both_tunes() {
    let (reg, mut save) = setup();
    for t in reg.tracks.iter().filter(|t| !t.is_lab) {
        assert!(0 < t.gold_ms && t.gold_ms < t.silver_ms && t.silver_ms < t.bronze_ms);
        for level in [1, 4] {
            save.license = if level == 1 {
                t.required_license()
            } else {
                LicenseTier::Pro
            };
            save.active_kart_mut().upgrades = UpgradeLevels {
                engine: level,
                wheels: level,
                nitro: level,
                ecu: level,
            };
            for mirrored in [false, true] {
                save.mirror_unlocked = true;
                save.mirrored = mirrored;
                let mut race = RaceSession::new(&reg, &save, RaceMode::TimeAttack, &t.id, None, None);
                assert_eq!(race.track_def.mirrored, mirrored);
                assert_eq!(race.track_def.record_key(), t.key_for(mirrored));
                let (start, end, lane) = race.track.pit_range;
                for seg in &race.track.segs {
                    if (start..=end).contains(&seg.s) {
                        // The racing surface, including the line along the kerb, must be safe.
                        for edge in [-seg.half_width, 0., seg.half_width] {
                            assert!(
                                !race.track.in_pit_lane(seg.s, edge),
                                "{} unexpected pit at {}",
                                t.id,
                                seg.s
                            );
                        }
                        assert!(race.track.in_pit_lane(seg.s, lane), "{} pit unreachable", t.id);
                    }
                }
                let mut jumps = 0;
                let mut landings = 0;
                let mut peak = 0.0_f32;
                let mut last = 0.;
                for _ in 0..120 * 280 {
                    let inp = race.autopilot_input(0);
                    let was = race.player().flight.airborne;
                    race.step(inp, &reg);
                    let p = race.player();
                    if !was && p.flight.airborne {
                        jumps += 1;
                    }
                    if was && !p.flight.airborne {
                        landings += 1;
                    }
                    peak = peak.max(p.flight.height);
                    assert!(p.pos.y.is_finite() && p.flight.height.is_finite());
                    if race.race_time_s > 0. && last > 0. {
                        assert!(
                            (p.total_progress - last).abs() < 8.,
                            "{} progress jumped from {} to {}",
                            t.id,
                            last,
                            p.total_progress
                        );
                    }
                    last = p.total_progress;
                    if race.outcome.is_some() {
                        break;
                    }
                }
                let result = race.outcome.as_ref().unwrap_or_else(|| {
                    panic!(
                        "{} mirror={} level={} timeout s={} lap={}",
                        t.id,
                        mirrored,
                        level,
                        race.player().s,
                        race.player().lap
                    )
                });
                assert!(race.player().lap > race.total_laps, "{} incomplete", t.id);
                assert_eq!(
                    result.medal,
                    3,
                    "{} gold target unreachable at tier {}",
                    t.id,
                    save.license.code()
                );
                assert!(race.best_sectors.iter().all(|&ms| ms > 0));
                assert_eq!(jumps, t.jumps.len() * race.total_laps as usize, "{} jump count", t.id);
                assert_eq!(landings, jumps, "{} landing count", t.id);
                if t.id == "london_bridge" {
                    assert!(peak > 4.0, "tower bridge never lifted");
                }
                eprintln!(
                    "ROUTE {} mirror={} level={} time_ms={} medal={} sectors={:?} jumps={}",
                    t.id, mirrored, level, result.time_ms, result.medal, race.best_sectors, jumps
                );
            }
        }
    }
}

#[test]
fn stacked_lanes_keep_their_projection_coins_and_contacts_separate() {
    let (reg, save) = setup();
    let mut race = RaceSession::new(&reg, &save, RaceMode::StreetRace, "chongqing_8d", None, None);
    race.countdown_t = 0.;
    let track = &race.track;
    let mut crossings = Vec::new();
    for (i, a) in track.segs.iter().enumerate() {
        for (j, b) in track.segs.iter().enumerate().skip(i + 20) {
            if (a.pos.y - b.pos.y).abs() > 10. && a.pos.xz_dist_sq(b.pos) < 12. {
                crossings.push((i, j));
            }
        }
    }
    assert!(crossings.len() >= 2);
    for (a, b) in crossings {
        for (i, j) in [(a, b), (b, a)] {
            let p = race.track.segs[i];
            let q = race.track.segs[j];
            for side in [-1., 1.] {
                let mut hint = i;
                for k in 0..40 {
                    let sample = race.track.sample(p.s + side * (k as f32 - 20.) * 0.5);
                    let (idx, got, lat) = race.track.project(sample.pos + sample.right * 3., Some(hint));
                    hint = idx;
                    assert!(
                        (got.s - sample.s).abs() < 1. && (lat - 3.).abs() < 0.5,
                        "wrong deck at {i}/{j}"
                    );
                }
            }
            race.racers[0].pos = p.pos;
            race.racers[0].s = p.s;
            race.racers[0].seg_hint = i;
            race.racers[1].pos = v3(p.pos.x, q.pos.y, p.pos.z);
            race.racers[1].s = q.s;
            race.racers[1].seg_hint = j;
            race.resolve_kart_contacts();
            assert!((race.player().pos - p.pos).len() < 0.001);
            race.track.coins[0].pos = race.racers[1].pos;
            race.coin_taken[0] = false;
            race.step(
                RaceInput {
                    reset: true,
                    ..Default::default()
                },
                &reg,
            );
            assert!(!race.coin_taken[0]);
            assert!((race.player().s - p.s).abs() < 1.);
            assert!((race.player().pos.y - p.pos.y).abs() < 1.);
        }
    }
}

#[test]
fn real_championships_classify_all_four_drivers_in_order() {
    let (reg, initial) = setup();
    for cup in &reg.cups {
        let mut save = initial.clone();
        save.save_dir = std::env::temp_dir().join(format!("citycart_tour_{}_{}", cup.id, std::process::id()));
        save.mirrored = true;
        if cup.calendar {
            // Test a complete season with a fully upgraded, longer-lived car.
            *save.active_kart_mut() = KartInstance::new(1, reg.vehicle("tofu86"));
            save.active_kart_mut().upgrades = UpgradeLevels {
                engine: 4,
                wheels: 4,
                nitro: 4,
                ecu: 4,
            };
        }
        for (index, round) in cup.rounds.iter().enumerate() {
            let tour = cup.resume(&reg, &save).unwrap();
            assert_eq!(tour.progress.next, index);
            let mut race = RaceSession::new(&reg, &save, RaceMode::Tournament, &round.track, None, Some(tour));
            assert_eq!(race.track_def.id, round.track);
            assert!(!race.track_def.mirrored);
            assert_eq!(race.effective_mode(), round.mode);
            assert_eq!(race.racers.len(), 4);
            let mut landings = [0; 4];
            for _ in 0..120 * 420 {
                let input = race.autopilot_input(0);
                let was_airborne: [bool; 4] = std::array::from_fn(|i| race.racers[i].flight.airborne);
                race.step(input, &reg);
                for (i, racer) in race.racers.iter().enumerate() {
                    if was_airborne[i] && !racer.flight.airborne {
                        landings[i] += 1;
                    }
                }
                if race.outcome.is_some() {
                    break;
                }
            }
            let result = race.outcome.as_ref().unwrap_or_else(|| {
                panic!(
                    "{} timeout {} s={} lap={}",
                    cup.id,
                    round.track,
                    race.player().s,
                    race.player().lap
                )
            });
            let progress = result.cup_result.as_ref().unwrap();
            let row = &progress.results[index];
            let mut order = row.ranks;
            order.sort();
            assert_eq!(order, [1, 2, 3, 4]);
            assert_eq!(row.ranks[0], result.place as u8);
            assert_eq!(row.fastest.is_some(), round.mode != RaceMode::CheckpointRush);
            if round.mode == RaceMode::CheckpointRush {
                assert_eq!(result.gates_cleared as usize, race.track.gates.len());
            } else if round.mode == RaceMode::CityF1GP {
                for (i, racer) in race.racers.iter().enumerate() {
                    assert_eq!(racer.pit_stops_done, 1, "{} driver {i} pit stops", round.track);
                    assert!(racer.lap >= race.total_laps, "{} driver {i} stalled", round.track);
                    let laps = (racer.lap - 1).min(race.total_laps) as usize;
                    assert!(
                        landings[i] >= race.track_def.jumps.len() * laps,
                        "{} driver {i} missed a jump",
                        round.track
                    );
                }
            }
            assert_eq!(progress.next, index + 1);
            eprintln!(
                "CUP {} #{} {} {:?} {:?} {}ms",
                cup.id,
                index + 1,
                round.track,
                row.ranks,
                row.fastest,
                result.time_ms
            );
            let balance = save.coins + result.coins_earned;
            let dir = save.save_dir.clone();
            race.apply_outcome_to_save(&mut save);
            save = serde_json::from_slice(&std::fs::read(dir.join("save.json")).unwrap()).unwrap();
            save.save_dir = dir;
            race.applied_to_save = false;
            race.apply_outcome_to_save(&mut save);
            assert_eq!(save.coins, balance);
            assert_eq!(save.cups[&cup.id].next, index + 1);
            assert_eq!(save.active_kart().races_run, index as u32 + 1);
        }
        assert!(save.cups[&cup.id].settled);
        assert_eq!(
            save.mirror_unlocked,
            cup.unlock_mirror && save.cups[&cup.id].standings()[0] == 0
        );
        std::fs::remove_file(save.save_dir.join("save.json")).unwrap();
        std::fs::remove_dir(save.save_dir).unwrap();
    }
}

#[test]
fn monaco_license_includes_qualifying_and_the_mandatory_stop() {
    let (reg, mut save) = setup();
    save.license = LicenseTier::L2;
    save.mirrored = true;
    save.mirror_unlocked = true;
    save.active_kart_mut().upgrades = UpgradeLevels {
        engine: 4,
        wheels: 4,
        nitro: 4,
        ecu: 4,
    };
    let exam = LICENSE_EXAMS.iter().find(|e| e.id == "l1_3").unwrap();
    assert_eq!(exam.track_id, "monaco_gp");
    let mut race = RaceSession::new(&reg, &save, exam.mode, exam.track_id, Some(exam.id), None);
    assert_eq!(race.f1_phase, F1Phase::Qualifying);
    assert!(!race.track_def.mirrored);
    for _ in 0..120 * 360 {
        race.step(race.autopilot_input(0), &reg);
        if race.outcome.is_some() {
            break;
        }
    }
    assert_eq!(race.f1_phase, F1Phase::GrandPrix);
    let result = race.outcome.unwrap();
    assert_eq!(race.racers[0].pit_stops_done, 1);
    assert_eq!(result.exam_passed, Some(exam.id));
}
