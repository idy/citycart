//! A championship is a sequence of four-driver classifications. Race inputs
//! and clocks are transient. Only completed rounds enter the player's save.
use crate::economy::{LicenseTier, RaceMode, SaveData};
use crate::registry::Registry;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Deserialize)]
pub struct Cup {
    pub id: String,
    pub name: String,
    pub name_zh: String,
    pub version: u32,
    pub champion_coins: u32,
    #[serde(default)]
    pub paint: Option<String>,
    #[serde(default)]
    pub calendar: bool,
    #[serde(default)]
    pub unlock_mirror: bool,
    pub rounds: Vec<Round>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Round {
    pub track: String,
    pub mode: RaceMode,
}

#[derive(Deserialize)]
struct Schedule {
    cups: Vec<Cup>,
}

#[derive(Debug, PartialEq)]
pub enum Block {
    Missing(usize, String),
    License(LicenseTier),
    ScheduleChanged,
}

impl Block {
    pub fn label(&self, zh: bool) -> String {
        match (self, zh) {
            (Self::Missing(n, id), true) => format!("第 {n} 站缺少赛道 {id}"),
            (Self::Missing(n, id), false) => format!("Round {n} missing · {id}"),
            (Self::License(t), true) => format!("需要 {} 驾照", t.code()),
            (Self::License(t), false) => format!("Requires {} license", t.code()),
            (Self::ScheduleChanged, true) => "赛历有变，已保留原进度".into(),
            (Self::ScheduleChanged, false) => "Schedule changed · progress kept".into(),
        }
    }
}

pub fn load(source: &str, reg: &Registry) -> Result<Vec<Cup>, String> {
    let Schedule { cups } = toml::from_str(source).map_err(|e| format!("cups.toml: {e}"))?;
    let mut ids = BTreeSet::new();
    if cups.is_empty() {
        return Err("no championship schedules".into());
    }
    for cup in &cups {
        if cup.id.is_empty()
            || !ids.insert(&cup.id)
            || cup.version == 0
            || cup.rounds.len() != if cup.calendar { 12 } else { 3 }
            || cup
                .paint
                .as_ref()
                .is_some_and(|p| !p.starts_with('#') || p.len() != 7 || !p[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(format!("invalid cup {}", cup.id));
        }
        let mut seen = BTreeSet::new();
        for round in &cup.rounds {
            if round.track.is_empty()
                || (cup.calendar && round.mode != RaceMode::CityF1GP)
                || !round
                    .track
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                || !seen.insert(&round.track)
                || !matches!(
                    round.mode,
                    RaceMode::CheckpointRush | RaceMode::Knockout | RaceMode::CityF1GP
                )
            {
                return Err(format!("{}: invalid or duplicate station {}", cup.id, round.track));
            }
            // Absent installations remain visible but cannot be entered.
            if let Some(t) = reg.find_track(&round.track) {
                if t.is_lab || t.mirrored || (round.mode == RaceMode::CheckpointRush && t.checkpoints.is_empty()) {
                    return Err(format!("{}: invalid race circuit {}", cup.id, round.track));
                }
            }
        }
    }
    Ok(cups)
}

impl Cup {
    pub fn title(&self, zh: bool) -> &str {
        if zh {
            &self.name_zh
        } else {
            &self.name
        }
    }

    pub fn required(&self, reg: &Registry) -> Result<LicenseTier, Block> {
        let mut gate = LicenseTier::Rookie;
        for (i, round) in self.rounds.iter().enumerate() {
            let track = reg
                .find_track(&round.track)
                .filter(|t| !t.is_lab && !t.mirrored)
                .ok_or_else(|| Block::Missing(i + 1, round.track.clone()))?;
            gate = gate.max(track.required_license());
        }
        Ok(gate)
    }

    pub fn check(&self, reg: &Registry, save: &SaveData) -> Result<(), Block> {
        let required = self.required(reg)?;
        if save.license < required {
            return Err(Block::License(required));
        }
        if let Some(last) = save.cups.get(&self.id) {
            if !last.settled
                && (last.cup_id != self.id
                    || last.version != self.version
                    || last.next >= self.rounds.len()
                    || last.next != last.results.len()
                    || !last
                        .results
                        .iter()
                        .zip(&self.rounds)
                        .all(|(r, s)| r.round == *s && r.valid())
                    || last.scores != std::array::from_fn(|i| last.results.iter().map(|r| r.points(i)).sum::<u32>()))
            {
                return Err(Block::ScheduleChanged);
            }
        }
        Ok(())
    }

    pub fn resume(&self, reg: &Registry, save: &SaveData) -> Result<TourState, Block> {
        self.check(reg, save)?;
        let before = save.cups.get(&self.id).cloned();
        let mut progress = CupProgress::new(self);
        if let Some(last) = &before {
            if last.settled {
                progress.attempt = last.attempt.checked_add(1).ok_or(Block::ScheduleChanged)?;
            } else {
                progress = last.clone();
            }
        }
        Ok(TourState {
            cup: self.clone(),
            before,
            progress,
        })
    }
}

/// Ranks are indexed by driver: player, Kai, Max, Leo. The knockout order and
/// pit penalties are resolved by the simulation before this receipt is stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultRow {
    pub round: Round,
    pub ranks: [u8; 4],
    pub fastest: Option<usize>,
    pub fastest_ms: Option<u32>,
}

impl ResultRow {
    fn valid(&self) -> bool {
        let mut ranks = self.ranks;
        ranks.sort_unstable();
        ranks == [1, 2, 3, 4]
            && match (self.fastest, self.fastest_ms) {
                (Some(i), Some(t)) => i < 4 && t > 0 && self.round.mode != RaceMode::CheckpointRush,
                (None, None) => true,
                _ => false,
            }
    }

    pub fn points(&self, driver: usize) -> u32 {
        [0, 10, 6, 4, 2].get(self.ranks[driver] as usize).copied().unwrap_or(0)
            + u32::from(self.fastest == Some(driver))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CupProgress {
    pub cup_id: String,
    pub version: u32,
    pub attempt: u32,
    pub next: usize,
    pub scores: [u32; 4],
    pub results: Vec<ResultRow>,
    pub settled: bool,
}

impl CupProgress {
    fn new(cup: &Cup) -> Self {
        Self {
            cup_id: cup.id.clone(),
            version: cup.version,
            attempt: 1,
            next: 0,
            scores: [0; 4],
            results: Vec::new(),
            settled: false,
        }
    }

    pub fn standings(&self) -> [usize; 4] {
        let mut order = [0, 1, 2, 3];
        order.sort_by_key(|&id| {
            let wins = self.results.iter().filter(|r| r.ranks[id] == 1).count();
            let last = self.results.last().map_or(0, |r| r.ranks[id]);
            (std::cmp::Reverse(self.scores[id]), std::cmp::Reverse(wins), last)
        });
        order
    }
}

/// The saved predecessor identifies the particular start of a round. Both a
/// retry and a stale result screen must match it before coins can be granted.
#[derive(Clone, Debug)]
pub struct TourState {
    pub cup: Cup,
    before: Option<CupProgress>,
    pub progress: CupProgress,
}

impl TourState {
    pub fn station(&self) -> &Round {
        &self.cup.rounds[self.progress.next]
    }

    pub fn classified(&self, ranks: [u8; 4], fastest: Option<(usize, u32)>) -> CupProgress {
        let mut result = self.progress.clone();
        let row = ResultRow {
            round: self.station().clone(),
            ranks,
            fastest: fastest.map(|t| t.0),
            fastest_ms: fastest.map(|t| t.1),
        };
        assert!(row.valid());
        for (driver, score) in result.scores.iter_mut().enumerate() {
            *score += row.points(driver);
        }
        result.results.push(row);
        result.next += 1;
        result.settled = result.next == self.cup.rounds.len();
        result
    }

    pub fn won(result: &CupProgress) -> bool {
        result.settled && result.standings()[0] == 0
    }

    /// All other race rewards and the final save flush share this transaction.
    pub fn commit(&self, result: &CupProgress, save: &mut SaveData) -> bool {
        if save.cups.get(&self.cup.id) != self.before.as_ref() {
            return false;
        }
        if Self::won(result) {
            save.tour_wins += 1;
            save.won_cups.insert(self.cup.id.clone());
            save.mirror_unlocked |= self.cup.unlock_mirror;
            if let Some(hex) = &self.cup.paint {
                save.cup_paints.insert(hex.clone());
            }
        }
        save.cups.insert(self.cup.id.clone(), result.clone());
        true
    }
}

#[derive(Default)]
pub struct CupClock {
    start: Option<f32>,
    thirds: u8,
    pub best_ms: Option<u32>,
    pub finished_at: Option<u32>,
    pub eliminated_at: Option<usize>,
}

impl CupClock {
    /// Ignore the launch straight, resets, backward crossings and skipped sectors.
    pub fn advance(&mut self, previous: f32, now: f32, seconds: f32, reset: bool) {
        if self.finished_at.is_some() || self.eliminated_at.is_some() {
            return;
        }
        if reset || (previous < 0.22 && now > 0.78) || (now - previous > 0.22) {
            self.start = None;
            self.thirds = 0;
        } else if previous > 0.78 && now < 0.22 {
            if let Some(start) = self.start.replace(seconds) {
                let ms = ((seconds - start) * 1000.).round() as u32;
                if self.thirds == 2 && ms > 0 {
                    self.best_ms = Some(self.best_ms.map_or(ms, |prior| prior.min(ms)));
                }
            }
            self.thirds = 0;
        } else if self.start.is_some() && self.thirds < 2 {
            let mark = (self.thirds + 1) as f32 / 3.;
            if previous < mark && now >= mark {
                self.thirds += 1;
            }
        }
    }
}

/// At the flag, finishers retain their order, running cars are classified by
/// distance and eliminated cars retain their actual knockout position.
pub fn classify(clocks: &[CupClock; 4], progress: [f32; 4], missed_pit: bool) -> [u8; 4] {
    let mut order = [0usize, 1, 2, 3];
    order.sort_by(|&a, &b| {
        let key = |i: usize| {
            (
                clocks[i].eliminated_at.unwrap_or(0),
                clocks[i].finished_at.unwrap_or(u32::MAX),
            )
        };
        key(a).cmp(&key(b)).then_with(|| progress[b].total_cmp(&progress[a]))
    });
    if missed_pit {
        let pos = order.iter().position(|i| *i == 0).unwrap();
        if pos < 3 {
            order.swap(pos, pos + 1);
        }
    }
    let mut ranks = [0; 4];
    for (pos, id) in order.into_iter().enumerate() {
        ranks[id] = pos as u8 + 1;
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{RaceInput, RaceSession};

    fn setup(case: &str) -> (Registry, SaveData) {
        let reg = Registry::load().unwrap();
        let mut save = SaveData::fresh(&reg);
        save.license = LicenseTier::L2;
        save.save_dir = std::env::temp_dir().join(format!("citycart_{case}_{}", std::process::id()));
        (reg, save)
    }

    fn reload(save: &SaveData) -> SaveData {
        let mut restored: SaveData =
            serde_json::from_slice(&std::fs::read(save.save_dir.join("save.json")).unwrap()).unwrap();
        restored.save_dir = save.save_dir.clone();
        restored
    }

    fn clean(save: &SaveData) {
        std::fs::remove_file(save.save_dir.join("save.json")).unwrap();
        std::fs::remove_dir(&save.save_dir).unwrap();
    }

    #[test]
    fn eastern_cup_uses_three_real_circuits_and_resumes_between_stations() {
        let (reg, mut save) = setup("eastern");
        let cup = reg.cups.iter().find(|c| c.id == "east").unwrap();
        let old_garage = save.garage.len();
        let mut old = serde_json::to_value(&save).unwrap();
        for key in ["cups", "cup_paints", "mirrored", "mirror_unlocked"] {
            old.as_object_mut().unwrap().remove(key);
        }
        let mut v031: SaveData = serde_json::from_value(old).unwrap();
        v031.save_dir = save.save_dir.clone();
        save = v031;
        save.active_kart_mut().upgrades.engine = 3;
        save.records.entry("shanghai_bund".into()).or_default().pb_ghost = vec![4, 9, 0];
        let mut expected = [0; 4];
        for (round, (id, mode)) in [
            ("shanghai_bund", RaceMode::CheckpointRush),
            ("beijing_axis", RaceMode::Knockout),
            ("chongqing_8d", RaceMode::CityF1GP),
        ]
        .into_iter()
        .enumerate()
        {
            let tour = cup.resume(&reg, &save).unwrap();
            assert_eq!(tour.progress.next, round);
            let mut race = RaceSession::new(&reg, &save, RaceMode::Tournament, id, None, Some(tour));
            assert_eq!(race.track_def.id, id);
            assert_eq!(race.effective_mode(), mode);
            assert_eq!(race.racers.len(), 4);
            for _ in 0..(120 * 360) {
                if race.outcome.is_some() {
                    break;
                }
                race.step(race.autopilot_input(0), &reg);
            }
            let result = race
                .outcome
                .as_ref()
                .unwrap_or_else(|| panic!("timeout {id}: lap={} s={:.1}", race.player().lap, race.player().s));
            let progress = result.cup_result.as_ref().unwrap();
            let row = &progress.results[round];
            eprintln!(
                "{id} {:?} ranks {:?} fastest {:?} time={}ms",
                mode, row.ranks, row.fastest, result.time_ms
            );
            assert_eq!(row.ranks[0], result.place as u8);
            assert_eq!(row.fastest.is_some(), round != 0);
            for i in 0..4 {
                expected[i] += [10, 6, 4, 2][row.ranks[i] as usize - 1] + u32::from(row.fastest == Some(i));
            }
            assert_eq!(progress.scores, expected);
            race.apply_outcome_to_save(&mut save);
            let balance = save.coins;
            save = reload(&save);
            race.applied_to_save = false;
            race.apply_outcome_to_save(&mut save);
            assert_eq!(save.coins, balance);
            assert_eq!(save.cups["east"].next, round + 1);
            assert_eq!(save.cups["east"].settled, round == 2);
            assert_eq!(save.active_kart().races_run, round as u32 + 1);
        }
        assert_eq!(save.garage.len(), old_garage);
        assert_eq!(save.active_kart().upgrades.engine, 3);
        assert_eq!(save.records["shanghai_bund"].pb_ghost, [4, 9, 0]);
        let next = cup.resume(&reg, &save).unwrap();
        assert_eq!((next.progress.attempt, next.progress.next), (2, 0));
        clean(&save);
    }

    #[test]
    fn locked_missing_and_revised_calendars_preserve_progress() {
        let (mut reg, mut save) = setup("locked");
        let cup = reg.cups[0].clone();
        let t = cup.resume(&reg, &save).unwrap();
        let result = t.classified([1, 4, 2, 3], None);
        assert!(t.commit(&result, &mut save));
        let mut changed = cup.clone();
        changed.version += 1;
        assert_eq!(changed.resume(&reg, &save).unwrap_err(), Block::ScheduleChanged);
        save.license = LicenseTier::L3;
        assert_eq!(cup.resume(&reg, &save).unwrap_err(), Block::License(LicenseTier::L2));
        reg.tracks.retain(|t| t.id != "beijing_axis");
        assert_eq!(
            cup.resume(&reg, &save).unwrap_err(),
            Block::Missing(2, "beijing_axis".into())
        );
        assert_eq!(save.cups["east"], result);
        let source = include_str!("../assets/cups.toml");
        for invalid in ["shanghai_bund", "drift_lab"] {
            assert!(load(&source.replace("beijing_axis", invalid), &reg).is_err());
        }
    }

    #[test]
    fn cup_ties_use_wins_then_last_place_and_penalties_keep_unique_ranks() {
        let (reg, save) = setup("tie");
        let cup = &reg.cups[0];
        let mut t = cup.resume(&reg, &save).unwrap();
        t.progress = t.classified([1, 2, 3, 4], None);
        t.progress = t.classified([2, 1, 4, 3], None);
        assert_eq!(t.progress.standings(), [1, 0, 3, 2]);
        t.progress = t.classified([1, 4, 3, 2], Some((3, 21_456)));
        t.progress.scores = [22, 22, 10, 10];
        assert_eq!(t.progress.standings(), [0, 1, 3, 2]);
        let mut c: [CupClock; 4] = Default::default();
        c[1].eliminated_at = Some(4);
        c[3].eliminated_at = Some(3);
        assert_eq!(classify(&c, [150., 20., 200., 5.], false), [2, 4, 1, 3]);
        assert_eq!(
            classify(&Default::default(), [400., 300., 200., 100.], true),
            [2, 1, 3, 4]
        );
    }

    #[test]
    fn a_twelve_round_calendar_resumes_independently_and_awards_once() {
        let (reg, mut save) = setup("world");
        let east = &reg.cups[0];
        let first = east.resume(&reg, &save).unwrap();
        let row = first.classified([3, 1, 2, 4], None);
        assert!(first.commit(&row, &mut save));
        let world = reg.cups.iter().find(|c| c.id == "world").unwrap();
        assert!(world.calendar && world.unlock_mirror);
        assert_eq!(world.champion_coins, 3500);
        assert_eq!(world.check(&reg, &save), Err(Block::License(LicenseTier::Pro)));
        save.license = LicenseTier::Pro;
        for (i, round) in world.rounds.iter().enumerate() {
            let request = world.resume(&reg, &save).unwrap();
            assert_eq!(request.progress.next, i);
            assert_eq!(request.station(), round);
            let result = request.classified([1, 2, 4, 3], Some((3, 39000)));
            assert!(request.commit(&result, &mut save));
            save.persist();
            save = reload(&save);
            assert!(!request.commit(&result, &mut save));
            assert_eq!(save.mirror_unlocked, i == 11);
            assert_eq!(save.cup_paints.contains("#FFD048"), i == 11);
            assert_eq!(save.won_cups.contains(&world.id), i == 11);
            assert_eq!(save.cups["east"], row);
        }
        assert_eq!(save.tour_wins, 1);
        assert_eq!(save.cups["world"].scores, [120, 72, 24, 60]);
        assert_eq!(east.resume(&reg, &save).unwrap().progress.next, 1);
        let wallet = save.coins;
        save.set_paint("#FFD048").unwrap();
        assert_eq!(save.coins, wallet);
        clean(&save);
    }

    #[test]
    fn each_regional_title_unlocks_its_own_gear_and_feeds_the_f1_calendar() {
        use crate::registry::cosmetics::Series;

        let (reg, mut save) = setup("regional");
        let mut rounds = Vec::new();
        let tiers = [LicenseTier::L2, LicenseTier::L1, LicenseTier::L1, LicenseTier::Pro];
        for (series, tier) in Series::ALL.into_iter().zip(tiers) {
            let cup = reg.cups.iter().find(|c| c.id == series.cup()).unwrap();
            assert_eq!(cup.required(&reg), Ok(tier));
            save.license = LicenseTier::L3;
            assert_eq!(cup.check(&reg, &save), Err(Block::License(tier)));
            save.license = tier;
            for (index, round) in cup.rounds.iter().enumerate() {
                rounds.push(round.track.as_str());
                let request = cup.resume(&reg, &save).unwrap();
                let result = request.classified([1, 2, 3, 4], None);
                assert!(request.commit(&result, &mut save));
                assert_eq!(save.won_cups.contains(series.cup()), index == 2);
                assert_eq!(save.cup_paints.contains(cup.paint.as_ref().unwrap()), index == 2);
                assert!(!save.mirror_unlocked);
            }
        }
        assert_eq!(save.cup_paints.len(), 4);
        let world = reg.cups.iter().find(|c| c.calendar).unwrap();
        assert_eq!(rounds.len(), 12);
        assert_eq!(rounds.len(), reg.tracks.iter().filter(|t| !t.is_lab).count());
        assert!(world.rounds.iter().all(|r| r.mode == RaceMode::CityF1GP));
        assert!(rounds.into_iter().eq(world.rounds.iter().map(|r| r.track.as_str())));
    }

    #[test]
    fn only_complete_clean_laps_can_score() {
        let mut clock = CupClock::default();
        clock.advance(0.99, 0.01, 0.5, false);
        assert_eq!(clock.best_ms, None);
        clock.advance(0.32, 0.34, 7., false);
        clock.advance(0.60, 0.62, 12., true);
        clock.advance(0.66, 0.70, 13., false);
        clock.advance(0.99, 0.01, 19., false);
        assert_eq!(clock.best_ms, None);
        clock.advance(0.32, 0.35, 23., false);
        clock.advance(0.65, 0.69, 28., false);
        clock.advance(0.99, 0.01, 34., false);
        assert_eq!(clock.best_ms, Some(15_000));
    }

    #[test]
    fn time_attack_records_replay_the_original_loadout_and_isolate_the_route() {
        let (mut reg, mut save) = setup("route");
        save.active_kart_mut().upgrades.engine = 4;
        let mut reference = None;
        for track in reg.tracks.iter().filter(|t| !t.is_lab) {
            let id = track.id.as_str();
            save.license = track.required_license().max(LicenseTier::L2);
            let mut tt = RaceSession::new(&reg, &save, RaceMode::TimeAttack, id, None, None);
            assert_eq!(tt.ref_sectors, [0; 3]);
            for _ in 0..(120 * 210) {
                if tt.outcome.is_some() {
                    break;
                }
                tt.step(tt.autopilot_input(0), &reg);
            }
            let outcome = tt.outcome.as_ref().unwrap();
            let ms = outcome.time_ms;
            let medal = outcome.medal;
            eprintln!("{id}: {ms} medal {medal} {:?}", tt.best_sectors);
            tt.apply_outcome_to_save(&mut save);
            save = reload(&save);
            let r = &save.records[id];
            assert_eq!(r.best_ms, Some(ms));
            assert_eq!(r.best_medal, medal);
            assert_eq!(r.best_sectors, tt.best_sectors);
            assert!(r.best_sectors.iter().all(|t| *t > 0));
            if id == "shanghai_bund" {
                reference = Some((tt.player().pos, tt.tick));
            }
        }
        let id = "shanghai_bund";
        let (target, ticks) = reference.unwrap();
        let play = |reg: &Registry, save: &SaveData| RaceSession::new(reg, save, RaceMode::TimeAttack, id, None, None);
        save.license = LicenseTier::Pro;
        save.novice_boost_assist = false;
        save.active_uid = 2;
        reg.tracks.iter_mut().find(|t| t.id == id).unwrap().sky_top = "#000000".into();
        let mut replay = play(&reg, &save);
        assert_eq!(replay.racers[1].vehicle_id, "kart_base");
        assert_eq!(replay.racers[1].upgrade_levels[0], 4);
        for _ in 0..ticks {
            replay.step(RaceInput::default(), &reg);
        }
        assert!(replay.racers[1].pos.xz_dist_sq(target) < 0.0001);
        save.mirrored = true;
        save.mirror_unlocked = true;
        let mirrored = play(&reg, &save);
        assert!(mirrored.track_def.mirrored);
        assert!(mirrored.ghost_racer_idx.is_none());
        assert_eq!(mirrored.ref_sectors, [0; 3]);
        save.mirrored = false;
        reg.tracks.iter_mut().find(|t| t.id == id).unwrap().route_revision += 1;
        assert!(play(&reg, &save).ghost_racer_idx.is_none());
        assert!(save.records[id].best_ms.is_some());
        clean(&save);
    }
}
