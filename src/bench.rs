//! Deterministic off-screen route inspections. Timed profiles never read back
//! the framebuffer. Use the reported peak frame in a separate capture run.

use crate::economy::{RaceMode, UpgradeLevels};
use crate::screens::App;

pub const VIEWS: u32 = 36;

pub fn track(app: &App) -> String {
    let id = std::env::var("CITYCART_TRACK").unwrap_or_else(|_| "shanghai_bund".to_owned());
    assert!(app.reg.tracks.iter().any(|d| d.id == id && !d.is_lab),
            "CITYCART_TRACK must name an installed circuit, got {id}");
    id
}

pub fn configure(app:&mut App,track_id:&str){
    app.track_sel=app.reg.tracks.iter().position(|d| d.id==track_id).unwrap();
    if let Ok(license)=std::env::var("CITYCART_LICENSE"){
        app.save.license=crate::economy::LicenseTier::parse(&license).expect("valid CITYCART_LICENSE");
    }
    if let Ok(s) = std::env::var("CITYCART_UPGRADES") {
        let level = s.parse::<u8>().ok().filter(|x| (1..=4).contains(x)).expect("CITYCART_UPGRADES=1..4");
        app.save.active_kart_mut().upgrades = UpgradeLevels { engine:level,wheels:level,nitro:level,ecu:level };
    }
    if std::env::var("CITYCART_MIRROR").is_ok_and(|s|s=="1") {
        app.save.mirror_unlocked=true;
        app.save.mirrored=true;
    }
}

pub fn mode() -> RaceMode {
    match std::env::var("CITYCART_PROFILE_MODE").as_deref() {
        Ok("knockout") => RaceMode::Knockout,
        Ok("rush") => RaceMode::CheckpointRush,
        Ok("time") => RaceMode::TimeAttack,
        Ok("f1") => RaceMode::CityF1GP,
        Ok("street") | Err(_) => RaceMode::StreetRace,
        Ok(id) => panic!("unknown CITYCART_PROFILE_MODE={id}"),
    }
}

pub fn survey(app: &mut App, i: u32) {
    let sim = app.sim.as_mut().expect("survey session");
    let edge = i >= 24;
    let step = if edge { (i-24)*2+1 } else { i };
    let fraction=std::env::var("CITYCART_AT").ok().map(|val|val.parse::<f32>().expect("CITYCART_AT=0..1"));
    let s = sim.track.total_len * fraction.unwrap_or(step as f32 / 24.0).rem_euclid(1.0);
    let seg = sim.track.sample(s);
    let side = if i%2==0 { -1.0 } else { 1.0 };
    let offset = if edge {side*(seg.half_width-1.1)} else {0.0};
    let offset=std::env::var("CITYCART_LATERAL").ok().and_then(|v|v.parse::<f32>().ok()).unwrap_or(offset);
    let p = &mut sim.racers[0];
    p.pos = seg.pos + seg.right * offset;
    p.heading = seg.fwd.x.atan2(seg.fwd.z);
    p.visual_yaw = p.heading;
    p.speed = 160.0 / sim.class.kmh_scale();
    p.lateral = offset;
    p.s = s;
    p.prev_s = s;
    p.total_progress = s;
    p.lap = 1;
    p.seg_hint = (s/sim.track.seg_step) as usize;
    sim.countdown_t = 0.0;
    sim.race_time_s = 1.0 + s/p.speed;
    app.time_s = sim.race_time_s;
    app.r3d.cam_initialized = false;
}

#[derive(Default)]
pub struct Profile {
    count: usize,
    draws: usize,
    tris: usize,
    max_draws: (usize,usize,f32),
    max_tris: (usize,usize,f32),
    work: f64,
    frame: f64,
    worst: f64,
    worst_index: usize,
}
impl Profile {
    pub fn sample(&mut self, app:&App, work:f64, frame:f64) {
        self.count+=1;
        let d=app.r3d.last_draws;
        let t=app.r3d.last_tris;
        self.draws+=d;
        self.tris+=t;
        let s=app.sim.as_ref().map_or(0.,|sim|sim.player().s);
        if d>self.max_draws.0 {self.max_draws=(d,self.count,s)}
        if t>self.max_tris.0 {self.max_tris=(t,self.count,s)}
        self.work+=work;
        self.frame+=frame;
        if self.worst<frame {self.worst=frame;self.worst_index=self.count;}
    }

    pub fn report(&self, track:&str, mode:RaceMode) {
        let n=self.count.max(1);
        let ms=1000./n as f64;
        let (draws,df,ds)=self.max_draws;
        let (tris,tf,ts)=self.max_tris;
        println!("PROFILE {n} frames: avg_ms={:.2} avg_draws={:.1} max_draws={draws} avg_tris={} max_tris={tris} track={track} mode={mode:?} draws_frame={df} draws_s={ds:.2} tris_frame={tf} tris_s={ts:.2} work_ms={:.2} worst_ms={:.2} worst_frame={}",
            self.frame*ms, self.draws as f64/n as f64, self.tris/n, self.work*ms,self.worst*1000.,self.worst_index);
    }
}
