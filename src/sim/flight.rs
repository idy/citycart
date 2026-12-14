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
    buffer:f32,
    pub window:f32,
    pub airborne:bool,
    eligible:bool,
    compression:f32,
}

#[derive(PartialEq,Eq,Debug)]
pub(super) enum Event {None, Takeoff, Land, Boost}

impl Flight {
    pub fn pitch(&self)->f32 {
        if self.airborne {(-self.velocity*0.022).clamp(-0.23,0.16)}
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
        self.compression=(self.compression-SIM_DT).max(0.);
        self.buffer=(self.buffer-SIM_DT).max(0.);
        if self.airborne && tap {self.buffer=BUFFER;}
        let mut event=Event::None;
        if self.airborne {
            self.height+=SIM_DT*(self.velocity-0.5*SIM_DT*GRAVITY);
            self.velocity-=SIM_DT*GRAVITY;
            if self.height<=0. {
                self.height=0.;
                self.velocity=0.;
                self.airborne=false;
                if self.eligible {
                    self.compression=0.22;
                    self.window=WINDOW;
                    event=Event::Land;
                }
            }
        } else {
            self.height=0.;
            for &[fraction,impulse] in ramps {
                let lip=fraction*length;
                if before<lip && now>=lip && now-before<4. && speed>0. {
                    self.height=LIP;
                    self.airborne=true;
                    self.eligible=speed>=17.;
                    self.buffer=0.;
                    self.window=0.;
                    self.velocity=if self.eligible {impulse*(speed/43.).clamp(0.72,1.12)} else {0.};
                    return if self.eligible {Event::Takeoff} else {Event::None};
                }
                let remaining=lip-now;
                if (0.0..RUN).contains(&remaining) {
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
}
