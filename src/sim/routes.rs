//! End-to-end route regressions run against the shipped registry.
use super::*;
use crate::economy::{LicenseTier, UpgradeLevels};

fn setup() -> (Registry,SaveData) {
    let reg=Registry::load().unwrap();
    let mut save=SaveData::fresh(&reg);
    save.license=LicenseTier::Pro;
    (reg,save)
}

#[test]
fn every_route_can_be_driven_and_mirrored_in_both_tunes() {
    let (reg,mut save)=setup();
    for t in reg.tracks.iter().filter(|t|!t.is_lab){
        for level in [1,4]{
            save.active_kart_mut().upgrades=UpgradeLevels{engine:level,wheels:level,nitro:level,ecu:level};
            for mirrored in [false,true] {
                save.mirror_unlocked=true;
                save.mirrored=mirrored;
                let mut race=RaceSession::new(&reg,&save,RaceMode::TimeAttack,&t.id,None,None);
                assert_eq!(race.track_def.mirrored,mirrored);
                let mut jumps=0;
                let mut last=0.;
                for _ in 0..120*280 {
                    let inp=race.autopilot_input(0);
                    let was=race.player().flight.airborne;
                    race.step(inp,&reg);
                    let p=race.player();
                    if !was && p.flight.airborne {jumps+=1;}
                    assert!(p.pos.y.is_finite() && p.flight.height.is_finite());
                    if race.race_time_s>0. && last>0. {assert!((p.total_progress-last).abs()<8.,"{} progress jumped from {} to {}",t.id,last,p.total_progress);}
                    last=p.total_progress;
                    if race.outcome.is_some(){break;}
                }
                let result=race.outcome.as_ref().unwrap_or_else(||panic!("{} mirror={} level={} timeout s={} lap={}",t.id,mirrored,level,race.player().s,race.player().lap));
                assert!(race.player().lap>race.total_laps,"{} incomplete",t.id);
                assert_eq!(jumps,t.jumps.len()*race.total_laps as usize,"{} jump count",t.id);
                eprintln!("ROUTE {} mirror={} level={} time_ms={} medal={} sectors={:?} jumps={}",t.id,mirrored,level,result.time_ms,result.medal,race.best_sectors,jumps);
            }
        }
    }
}

#[test]
fn stacked_lanes_keep_their_projection_coins_and_contacts_separate(){
    let (reg,save)=setup();
    let mut race=RaceSession::new(&reg,&save,RaceMode::StreetRace,"chongqing_8d",None,None);
    race.countdown_t=0.;
    let track=&race.track;
    let mut crossings=Vec::new();
    for (i,a) in track.segs.iter().enumerate(){
        for (j,b) in track.segs.iter().enumerate().skip(i+20){
            if (a.pos.y-b.pos.y).abs()>10. && a.pos.xz_dist_sq(b.pos)<12. {
                crossings.push((i,j));
            }
        }
    }
    assert!(crossings.len()>=2);
    for (a,b) in crossings{
        for (i,j) in [(a,b),(b,a)] {
            let p=race.track.segs[i];
            let q=race.track.segs[j];
            for side in [-1.,1.]{
                let mut hint=i;
                for k in 0..40{
                    let sample=race.track.sample(p.s+side*(k as f32-20.)*0.5);
                    let (idx,got,lat)=race.track.project(sample.pos+sample.right*3.,Some(hint));
                    hint=idx;
                    assert!((got.s-sample.s).abs()<1. && (lat-3.).abs()<0.5,"wrong deck at {i}/{j}");
                }
            }
            race.racers[0].pos=p.pos;
            race.racers[0].s=p.s;
            race.racers[0].seg_hint=i;
            race.racers[1].pos=v3(p.pos.x,q.pos.y,p.pos.z);
            race.racers[1].s=q.s;
            race.racers[1].seg_hint=j;
            race.resolve_kart_contacts();
            assert!((race.player().pos-p.pos).len()<0.001);
            race.track.coins[0].pos=race.racers[1].pos;
            race.coin_taken[0]=false;
            race.step(RaceInput{reset:true,..Default::default()},&reg);
            assert!(!race.coin_taken[0]);
            assert!((race.player().s-p.s).abs()<1.);
            assert!((race.player().pos.y-p.pos.y).abs()<1.);
        }
    }
}

#[test]
fn real_championships_classify_all_four_drivers_in_order(){
    let (reg,mut save)=setup();
    for cup in &reg.cups {
        for (index,round) in cup.rounds.iter().enumerate(){
            let tour=cup.resume(&reg,&save).unwrap();
            assert_eq!(tour.progress.next,index);
            let mut race=RaceSession::new(&reg,&save,RaceMode::Tournament,&round.track,None,Some(tour));
            assert_eq!(race.track_def.id,round.track);
            assert_eq!(race.effective_mode(),round.mode);
            assert_eq!(race.racers.len(),4);
            for _ in 0..120*420 {
                let input=race.autopilot_input(0);
                race.step(input,&reg);
                if race.outcome.is_some(){break}
            }
            let result=race.outcome.as_ref().unwrap_or_else(||panic!("{} timeout {} s={} lap={}",cup.id,round.track,race.player().s,race.player().lap));
            let progress=result.cup_result.as_ref().unwrap();
            let row=&progress.results[index];
            let mut order=row.ranks;
            order.sort();
            assert_eq!(order,[1,2,3,4]);
            assert_eq!(progress.next,index+1);
            assert!(race.tour.as_ref().unwrap().commit(progress,&mut save));
            assert!(!race.tour.as_ref().unwrap().commit(progress,&mut save));
            let bytes=serde_json::to_vec(&save).unwrap();
            save=serde_json::from_slice(&bytes).unwrap();
            eprintln!("CUP {} #{} {} {:?} {:?} {}ms",cup.id,index+1,round.track,row.ranks,row.fastest,result.time_ms);
        }
        assert!(save.cups[&cup.id].settled);
    }
}
