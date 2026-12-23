//! The engineers and what they offer, as the Workshop and the Todo list show it.
//!
//! Ship blueprints and experimental effects come from [`edcas_common::engineering`], built from
//! the rolls commanders shared. The engineers' places and what they ask for (`engineers.json`)
//! were checked against station data and `EngineerContribution` events on 2026-12-22. The on-foot
//! modifications (`modifications.json`) are still a hand-kept list.

use edcas_common::engineering::{self, Ingredient};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
pub struct EngineerInfo {
    pub id: String,
    pub name: String,
    pub system: String,
    /// The system's place in ly, from the stored star systems; the on-foot engineers have none yet.
    #[serde(default)]
    pub pos: Option<[f32; 3]>,
    pub station: String,
    pub unlock: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Modification {
    pub id: String,
    pub name: String,
    pub module_type: String,
    pub engineer_ids: Vec<String>,
    pub effect: String,
    pub max_grade: u8,
    /// How far each engineer goes, by id; an engineer who is not in it goes to `max_grade`.
    #[serde(default)]
    pub engineer_grades: std::collections::HashMap<String, u8>,
    /// What one roll costs, by grade ([`EXPERIMENTAL`] for an experimental effect).
    pub grades: std::collections::HashMap<String, Vec<Ingredient>>,
}

/// The "grade" of an experimental effect: it has none and is applied once.
pub const EXPERIMENTAL: u8 = 0;

impl Modification {
    pub fn is_experimental(&self) -> bool {
        self.max_grade == EXPERIMENTAL
    }

    /// The highest grade this engineer reaches with it.
    pub fn max_grade_at(&self, engineer_id: &str) -> u8 {
        self.engineer_grades.get(engineer_id).map_or(self.max_grade, |g| self.max_grade.min(*g))
    }
}

/// "G5", or "Experimental".
pub fn grade_label(grade: u8) -> String {
    if grade == EXPERIMENTAL { "Experimental".into() } else { format!("G{grade}") }
}

#[derive(Debug, Clone, Deserialize)]
pub struct EngineersFile {
    pub ship: Vec<EngineerInfo>,
    pub onfoot: Vec<EngineerInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModificationsFile {
    /// Filled from [`engineering::catalogue`], not from the file.
    #[serde(default)]
    pub ship: Vec<Modification>,
    pub onfoot: Vec<Modification>,
}

static ENGINEERS: OnceLock<EngineersFile> = OnceLock::new();
static MODIFICATIONS: OnceLock<ModificationsFile> = OnceLock::new();

const ENGINEERS_JSON: &str = include_str!("../engineers.json");
const MODIFICATIONS_JSON: &str = include_str!("../modifications.json");

pub fn engineers() -> &'static EngineersFile {
    ENGINEERS.get_or_init(|| {
        serde_json::from_str(ENGINEERS_JSON).expect("engineers.json is invalid")
    })
}

pub fn modifications() -> &'static ModificationsFile {
    MODIFICATIONS.get_or_init(|| {
        let mut file: ModificationsFile = serde_json::from_str(MODIFICATIONS_JSON).expect("modifications.json is invalid");
        file.ship = ship_modifications();
        file
    })
}

/// The catalogue's blueprints and experimental effects, one entry per kind of module.
fn ship_modifications() -> Vec<Modification> {
    let catalogue = engineering::catalogue();
    let id_of = |name: &str| engineers().ship.iter().find(|e| e.name == name).map(|e| e.id.clone());
    let mut mods: Vec<Modification> = catalogue
        .blueprints
        .iter()
        .map(|b| {
            let reach: std::collections::HashMap<String, u8> =
                b.engineers.iter().filter_map(|w| Some((id_of(&w.name)?, w.max_grade))).collect();
            Modification {
                id: format!("{}/{}", b.module, b.blueprint),
                name: b.name.clone(),
                module_type: b.module_name(),
                engineer_ids: reach.keys().cloned().collect(),
                effect: match b.max_grade() {
                    // Grade 1 alone is a real blueprint (ammo capacity); a gap above grade 2 to 4
                    // that an engineer could fill is only missing evidence.
                    top @ 2..=4 if b.engineers.iter().any(|w| w.max_grade > top) => {
                        format!("{} (no commander shared a roll above grade {top} yet)", b.effect())
                    }
                    _ => b.effect(),
                },
                max_grade: b.max_grade(),
                engineer_grades: reach,
                grades: b.grades.iter().map(|(g, c)| (g.to_string(), c.clone())).collect(),
            }
        })
        .collect();
    for e in &catalogue.experimentals {
        for module in &e.modules {
            let on_module = || catalogue.blueprints.iter().filter(|b| &b.module == module);
            let ids: std::collections::BTreeSet<String> =
                on_module().flat_map(|b| &b.engineers).filter_map(|w| id_of(&w.name)).collect();
            mods.push(Modification {
                id: format!("{module}/{}", e.effect),
                name: e.name.clone(),
                module_type: on_module().next().map(|b| b.module_name()).unwrap_or_default(),
                engineer_ids: ids.into_iter().collect(),
                effect: String::new(),
                max_grade: EXPERIMENTAL,
                engineer_grades: Default::default(),
                grades: [(EXPERIMENTAL.to_string(), e.cost.clone())].into(),
            });
        }
    }
    mods
}

/// The entry that took the place of one the hand-kept ship list had until client 0.43.483, for
/// saved Todo lists: the new id, and `None` for a blueprint that does not exist in the game.
pub fn replaced_ship_mod(old_id: &str) -> Option<Option<&'static str>> {
    Some(match old_id {
        "fsd_range" => Some("int_hyperdrive/FSD_LongRange"),
        "fsd_boot" => Some("int_hyperdrive/FSD_FastBoot"),
        "dirty_engines" => Some("int_engine/Engine_Dirty"),
        "clean_engines" => Some("int_engine/Engine_Tuned"),
        "pp_overcharged" => Some("int_powerplant/PowerPlant_Boosted"),
        "pp_armoured" => Some("int_powerplant/PowerPlant_Armoured"),
        "pp_low_emissions" => Some("int_powerplant/PowerPlant_Stealth"),
        "sg_reinforced" => Some("int_shieldgenerator/ShieldGenerator_Reinforced"),
        "sg_thermal" => Some("int_shieldgenerator/ShieldGenerator_Thermic"),
        "sg_kinetic" => Some("int_shieldgenerator/ShieldGenerator_Kinetic"),
        "sg_low_power" => Some("int_shieldgenerator/ShieldGenerator_Optimised"),
        "hrp_heavy_duty" => Some("int_hullreinforcement/HullReinforcement_HeavyDuty"),
        "hrp_thermal" => Some("int_hullreinforcement/HullReinforcement_Thermic"),
        "hrp_kinetic" => Some("int_hullreinforcement/HullReinforcement_Kinetic"),
        "armour_heavy_duty" => Some("armour/Armour_HeavyDuty"),
        "armour_thermal" => Some("armour/Armour_Thermic"),
        "armour_kinetic" => Some("armour/Armour_Kinetic"),
        "bl_efficient" => Some("hpt_beamlaser/Weapon_Efficient"),
        "bl_long_range" => Some("hpt_beamlaser/Weapon_LongRange"),
        "bl_overcharged" => Some("hpt_beamlaser/Weapon_Overcharged"),
        "bl_thermal_vent" => Some("hpt_beamlaser/special_thermal_vent"),
        "mc_overcharged" => Some("hpt_multicannon/Weapon_Overcharged"),
        "mc_rapid_fire" => Some("hpt_multicannon/Weapon_RapidFire"),
        "mc_long_range" => Some("hpt_multicannon/Weapon_LongRange"),
        "rg_long_range" => Some("hpt_railgun/Weapon_LongRange"),
        "rg_focused" | "rg_overcharged" => None,
        "sensors_long_range" => Some("int_sensors/Sensor_LongRange"),
        "sensors_wide_angle" => Some("int_sensors/Sensor_WideAngle"),
        "sb_heavy_duty" => Some("hpt_shieldbooster/ShieldBooster_HeavyDuty"),
        "sb_thermal" => Some("hpt_shieldbooster/ShieldBooster_Thermic"),
        "sb_kinetic" => Some("hpt_shieldbooster/ShieldBooster_Kinetic"),
        "sb_resistance_aug" => Some("hpt_shieldbooster/ShieldBooster_Resistive"),
        "pd_weapon_focused" => Some("int_powerdistributor/PowerDistributor_PriorityWeapons"),
        "pd_charge_enhanced" => Some("int_powerdistributor/PowerDistributor_HighFrequency"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engineer_who_rolled_is_in_the_list() {
        for b in &engineering::catalogue().blueprints {
            for w in &b.engineers {
                assert!(engineers().ship.iter().any(|e| e.name == w.name), "{} is missing in engineers.json", w.name);
            }
        }
        for e in &engineers().ship {
            assert!(modifications().ship.iter().any(|m| m.engineer_ids.contains(&e.id)), "{} offers nothing", e.name);
        }
    }

    #[test]
    fn an_engineer_stops_at_their_grade() {
        let dirty = modifications().ship.iter().find(|m| m.id == "int_engine/Engine_Dirty").unwrap();
        assert_eq!(dirty.max_grade_at("felicity_farseer"), 3);
        assert_eq!(dirty.max_grade_at("professor_palin"), 5);
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<&str> = modifications().ship.iter().map(|m| m.id.as_str()).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}
