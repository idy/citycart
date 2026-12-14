//! Visual inventory IDs are independent of the four performance slots.
//! The number plate and paired rim stripe are free. Winning one of the
//! four regional cups unlocks the two matching pieces, across the garage.
use serde::{Deserialize, Serialize};

pub const NUMBER_ID: &str = "trim_race_number";
pub const RIM_ID: &str = "trim_rim";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Series {
    East,
    West,
    Euro,
    Fantasy,
}

impl Series {
    pub const ALL: [Self; 4] = [Self::East, Self::West, Self::Euro, Self::Fantasy];

    pub fn from_cup(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.cup() == id)
    }

    pub fn cup(self) -> &'static str {
        ["east", "west", "euro", "fantasy"][self as usize]
    }

    pub fn item_id(self, helmet: bool) -> &'static str {
        if helmet {
            ["helm_wind", "helm_orbit", "helm_neon", "helm_mask"][self as usize]
        } else {
            ["trim_east", "trim_west", "trim_euro", "trim_fantasy"][self as usize]
        }
    }

    pub fn cup_name(self, zh: bool) -> &'static str {
        if zh {
            ["东方杯", "北美杯", "欧陆杯", "幻想杯"][self as usize]
        } else {
            ["Eastern Cup", "North America Cup", "European Cup", "Fantasy Cup"][self as usize]
        }
    }

    pub fn item_name(self, helmet: bool, zh: bool) -> &'static str {
        (match (helmet, zh) {
            (false, true) => ["云纹", "星轨", "方格", "极夜"],
            (false, false) => ["Cloud", "Stars", "Checker", "Aurora"],
            (true, true) => ["疾风竞速盔", "太空宇航盔", "赛博面罩盔", "朱红武士盔"],
            (true, false) => ["Wind", "Orbit", "Neon", "Samurai"],
        })[self as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visuals_do_not_collide_with_levels_or_body_kits() {
        let reg = super::super::Registry::load().unwrap();
        let mut ids = std::collections::BTreeSet::new();
        for p in &reg.parts {
            assert!(ids.insert(p.id.as_str()));
        }
        for kit in &reg.vehicle("kart_base").body_kits {
            assert!(ids.insert(kit.id.as_str()));
        }
        for id in [NUMBER_ID, RIM_ID] {
            assert!(ids.insert(id));
        }
        for series in Series::ALL {
            assert_eq!(Series::from_cup(series.cup()), Some(series));
            for helmet in [true, false] {
                assert!(ids.insert(series.item_id(helmet)));
            }
        }
        // Includes Aurora, the built-in body. The catalog counts only its
        // two alternatives, sixteen numbered parts and ten cosmetic pieces.
        assert_eq!(ids.len(), 29);
    }
}
