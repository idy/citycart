//! Jump motion is integrated on the 120 Hz replay clock, in a local frame
//! relative to the current road deck. It never participates in route choice.
use super::SIM_DT;

const GRAVITY:f32 = 24.0;
const LIP:f32 = 0.48;
const RUN:f32 = 5.0;
const BUFFER:f32 = 0.12;
pub const WINDOW:f32 = 0.32;

#[derive(Clone, Copy, Default, Debug)]
pub struct Flight {
    pub height:f32,
    velocity:f32,
    pub deck:f32,
    pub slope:f32,
    buffer:f32,
    pub window:f32,
    pub airborne:bool,
    eligible:bool,
    compression:f32,
}

#[derive(PartialEq,Eq,Debug)]
pub(super) enum Event {None, Takeoff, Land, Boost}

impl Flight {
    // Both the car and the GLBs follow this single timed hinge function.
    // Keep the raised leaves stationary at the apex of each opening cycle.
    pub fn leaf_angle(clock:f32)->f32{
        let u=((clock*0.56).sin()*1.22+0.5).clamp(0.,1.);
        (6.0+12.0*u*u*(3.-2.*u)).to_radians()
    }
    pub fn bridge(&mut self,dist:f32,clock:f32){
        let angle=Self::leaf_angle(clock);
        let along=(14.0-dist.abs()).max(0.);
        self.deck=along.min(14.*angle.cos())*angle.tan();
        self.slope=if dist>0. {-angle}else{angle};
    }
    pub fn pitch(&self)->f32 {
        if self.airborne {(-self.velocity*0.022).clamp(-0.23,0.16)}
        else if self.deck>0. {-self.slope}
        else if self.height>0. {-0.09}
        else {self.landing_pulse()*0.18}
    }

    pub fn landing_pulse(&self)->f32{
        let phase=1.-self.compression/0.22;
        (phase*std::f32::consts::TAU).sin()*self.compression
    }

    pub(super) fn step(&mut self, ramps:&[[f32;2]], length:f32, before:f32, now:f32,
                       speed:f32, tap:bool, assisted:bool) -> Event {
        self.window=(self.window-SIM_DT).max(0.);
        if self.deck>0. && !self.airborne {self.height=self.deck;}
        self.compression=(self.compression-SIM_DT).max(0.);
        self.buffer=(self.buffer-SIM_DT).max(0.);
        if self.airborne && tap {self.buffer=BUFFER;}
        let mut event=Event::None;
        if self.airborne {
            self.height+=SIM_DT*(self.velocity-0.5*SIM_DT*GRAVITY);
            self.velocity-=SIM_DT*GRAVITY;
            if self.height<=self.deck {
                self.height=self.deck;
                self.velocity=0.;
                self.airborne=false;
                if self.eligible {
                    self.compression=0.22;
                    self.window=WINDOW;
                    event=Event::Land;
                }
            }
        } else {
            self.height=self.deck;
            for &[fraction,impulse] in ramps {
                let lip=fraction*length;
                if before<lip && now>=lip && now-before<4. && speed>0. {
                    self.height=LIP.max(self.deck);
                    self.airborne=true;
                    self.eligible=speed>=17.;
                    self.buffer=0.;
                    self.window=0.;
                    self.velocity = if self.eligible {
                        let mut launch = impulse * (speed / 43.).clamp(0.72, 1.12);
                        // A chain of downhill jumps needs a clear touch-down
                        // before the next run-up, even with stacked boosts.
                        for &[next, _] in ramps {
                            if next > fraction {
                                let time = (next * length - now - RUN - 2.0) / speed;
                                if time > 0.0 {
                                    launch = launch.min((GRAVITY * time * 0.5 - self.height / time).max(0.0));
                                }
                            }
                        }
                        launch
                    } else {
                        0.0
                    };
                    return if self.eligible {Event::Takeoff} else {Event::None};
                }
                let remaining=lip-now;
                if self.deck<=0. && (0.0..RUN).contains(&remaining) {
                    self.height=LIP*(1.-remaining/RUN);
                }
            }
        }
        if self.window>0. && (tap || self.buffer>0. || assisted){
            self.window=0.;
            self.buffer=0.;
            return Event::Boost;
        }
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn jump(f:&mut Flight,speed:f32,tap:bool)->Event{
        f.step(&[[0.5,8.0]],1000.,499.85,500.1,speed,tap,false)
    }
    #[test]
    fn landing_has_one_timed_boost_and_predictable_apex(){
        let mut f=Flight::default();
        assert_eq!(jump(&mut f,43.,false),Event::Takeoff);
        let mut peak=0.0f32;
        let mut frames=0;
        while f.airborne {
            peak=peak.max(f.height);
            f.step(&[],1000.,510.,510.3,43.,false,false);
            frames+=1;
            assert!(frames<100);
        }
        assert!((peak-(LIP+8.*8./(2.*GRAVITY))).abs()<0.01);
        assert!(f.window>0.);
        for want in [Event::Boost,Event::None] {
            assert_eq!(f.step(&[],1000.,520.,520.3,43.,true,false),want);
        }
    }
    #[test]
    fn cannot_farm_a_jump_by_reversing_or_crawling(){
        let mut f=Flight::default();
        assert_eq!(f.step(&[[0.5,8.]],1000.,501.,499.,-10.,true,true),Event::None);
        assert_eq!(jump(&mut f,9.,true),Event::None);
        for _ in 0..60 {assert_eq!(f.step(&[],1000.,501.,501.2,9.,true,true),Event::None);}
        assert_eq!(f.height,0.);
    }

    #[test]
    fn stacked_boosts_leave_room_for_every_landing_on_the_three_crest_descent() {
        let ramps = [[0.743, 7.7], [0.782, 8.1], [0.822, 8.7]];
        for speed in [43.0, 105.0, 132.0] {
            let mut flight = Flight::default();
            let mut distance = 0.735 * 2240.0;
            let mut launches = 0;
            let mut landings = 0;
            while distance < 0.9 * 2240.0 {
                let next = distance + speed * SIM_DT;
                match flight.step(&ramps, 2240.0, distance, next, speed, false, false) {
                    Event::Takeoff => {
                        assert_eq!(launches, landings);
                        // The ordinary approach speed and final jump keep their full arc.
                        if speed == 43.0 || launches == 2 {
                            assert_eq!(flight.velocity, ramps[launches][1] * (speed / 43.).min(1.12));
                        }
                        launches += 1;
                    }
                    Event::Land => {
                        landings += 1;
                        if landings < ramps.len() {
                            assert!(next < ramps[landings][0] * 2240.0 - RUN);
                        }
                    }
                    _ => {}
                }
                distance = next;
            }
            assert_eq!((launches, landings), (3, 3));
        }
    }
}
