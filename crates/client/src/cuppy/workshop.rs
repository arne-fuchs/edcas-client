//! At an engineer's workshop: an upgrade finished, an experimental effect put on, an engineer who
//! works for the commander now or does everything for them.
//!
//! What the journal writes there, counted on one veteran's journals (2,120 files, 193 stops with
//! an engineer's work):
//!
//! - **`EngineerCraft`**, one for each roll, 3,843 in all, seconds apart. A blueprint is finished with
//!   `Level` 5 and `Quality` 1.0 (208 times at 92 stops, up to 7 at one). Putting an effect on writes the
//!   same event with the module's level and quality once more, and `ApplyExperimentalEffect` (207
//!   times; at 60 stops nothing else happened).
//! - **`EngineerProgress`**: at every login with the whole list (`Engineers`), which is no news, and with one
//!   `Engineer` when something changed: unlocked 6 times, grade five 9 times, mostly minutes later.
//!
//! So one stop holds many of them, and Cuppy says one thing about it: [`super::brain`] keeps to that,
//! [`super::work`] counts the stops. The effect's own name comes in the game's language, and so it is not
//! said. The module's name is Cuppy's own ([`part`]).

use std::collections::HashSet;

use edcas_common::names;
use serde_json::Value;

use super::chronicle::Moment;

/// The highest grade there is, of a blueprint and of an engineer's trust.
const TOP: i64 = 5;

/// What was finished since docking.
#[derive(Clone, Default)]
pub struct Workshop {
    /// Slot, module and blueprint of each.
    finished: HashSet<[String; 3]>,
}

impl Workshop {
    /// Takes in an engineer's event; gives what is worth telling of it.
    pub fn apply(&mut self, v: &Value) -> Option<Moment> {
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        match text("event") {
            "EngineerCraft" if v["ApplyExperimentalEffect"].is_string() => Some(Moment::EffectApplied(part(text("Module")))),
            "EngineerCraft" => {
                let what = ["Slot", "Module", "BlueprintName"].map(|k| text(k).to_string());
                if v["Level"].as_i64() != Some(TOP) || v["Quality"].as_f64().is_none_or(|q| q < 1.0) {
                    // Another module in the same slot, begun after the first was finished.
                    self.finished.remove(&what);
                    return None;
                }
                let module = part(&what[1]);
                self.finished.insert(what).then_some(Moment::UpgradeFinished(module))
            }
            // With `Engineers` instead it is the list of a login.
            "EngineerProgress" if !text("Engineer").is_empty() => {
                let name = text("Engineer").to_string();
                match (text("Progress"), v["Rank"].as_i64()) {
                    (_, Some(TOP)) => Some(Moment::EngineerBest(name)),
                    ("Unlocked", _) => Some(Moment::EngineerUnlocked(name)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// A module's names in the game's code, by how they begin, and what one says to another in a cockpit.
/// The game's own short names are written for a narrow column ("Plasma Acc", "Chaff", "K-Warrant
/// Scanner"). All that an engineer works on.
const PARTS: &[(&str, &str)] = &[
    ("int_powerplant", "the power plant"),
    ("int_engine", "the thrusters"),
    ("int_mkiiagileboost_engine", "the thrusters"),
    ("int_hyperdrive", "the frame shift drive"),
    ("int_lifesupport", "life support"),
    ("int_powerdistributor", "the power distributor"),
    ("int_sensors", "the sensors"),
    ("int_shieldgenerator", "the shield generator"),
    ("int_shieldcellbank", "the shield cell bank"),
    ("int_fuelscoop", "the fuel scoop"),
    ("int_hullreinforcement", "the hull reinforcement"),
    ("int_guardianhullreinforcement", "the Guardian hull reinforcement"),
    ("int_guardianmodulereinforcement", "the Guardian module reinforcement"),
    ("int_guardianshieldreinforcement", "the Guardian shield reinforcement"),
    ("int_guardianfsdbooster", "the frame shift drive booster"),
    ("int_guardianpowerplant", "the power plant"),
    ("int_guardianpowerdistributor", "the power distributor"),
    ("int_detailedsurfacescanner", "the surface scanner"),
    ("int_dronecontrol", "the limpet controller"),
    ("int_multidronecontrol", "the limpet controller"),
    ("int_fsdinterdictor", "the interdictor"),
    ("int_refinery", "the refinery"),
    ("int_repairer", "the repair unit"),
    ("int_cargorack", "the cargo rack"),
    ("hpt_beamlaser", "the beam laser"),
    ("hpt_pulselaser", "the pulse laser"),
    ("hpt_pulselaserburst", "the burst laser"),
    ("hpt_multicannon", "the multi-cannon"),
    ("hpt_cannon", "the cannon"),
    ("hpt_slugshot", "the frag cannon"),
    ("hpt_railgun", "the rail gun"),
    ("hpt_plasmaaccelerator", "the plasma accelerator"),
    ("hpt_basicmissilerack", "the missile rack"),
    ("hpt_drunkmissilerack", "the missile rack"),
    ("hpt_dumbfiremissilerack", "the missile rack"),
    ("hpt_advancedtorppylon", "the torpedo pylon"),
    ("hpt_minelauncher", "the mine launcher"),
    ("hpt_guardian_gausscannon", "the Gauss cannon"),
    ("hpt_guardian_shardcannon", "the shard cannon"),
    ("hpt_guardian_plasmalauncher", "the plasma charger"),
    ("hpt_shieldbooster", "the shield booster"),
    ("hpt_heatsinklauncher", "the heat sink launcher"),
    ("hpt_causticsinklauncher", "the caustic sink launcher"),
    ("hpt_chafflauncher", "the chaff launcher"),
    ("hpt_plasmapointdefence", "the point defence"),
    ("hpt_electroniccountermeasure", "the electronic countermeasures"),
    ("hpt_cloudscanner", "the wake scanner"),
    ("hpt_crimescanner", "the warrant scanner"),
    ("hpt_cargoscanner", "the manifest scanner"),
];

/// A module as Cuppy calls it: "the frame shift drive". One it has no word for is "this module".
fn part(symbol: &str) -> String {
    let symbol = names::commodity_key(symbol);
    if symbol.contains("_armour") {
        return "the armour".to_string();
    }
    let begins = PARTS.iter().filter(|(code, _)| symbol.starts_with(code)).max_by_key(|(code, _)| code.len());
    begins.map_or("this module", |(_, words)| words).to_string()
}

#[cfg(test)]
pub(super) mod tests {
    use serde_json::json;

    use super::*;

    /// A roll on `slot`: its grade and how full that is.
    pub fn roll(slot: &str, module: &str, level: i64, quality: f64) -> Value {
        json!({ "event": "EngineerCraft", "Slot": slot, "Module": module, "BlueprintName": "Any", "Engineer": "Felicity Farseer", "EngineerID": 300_100, "Level": level, "Quality": quality })
    }

    /// The effect put on a module of that grade.
    pub fn effect(slot: &str, module: &str, level: i64, quality: f64) -> Value {
        let mut v = roll(slot, module, level, quality);
        v["ApplyExperimentalEffect"] = json!("special_fsd_heavy");
        v["ExperimentalEffect_Localised"] = json!("Massemanager");
        v
    }

    fn told(events: &[Value]) -> Vec<Moment> {
        let mut workshop = Workshop::default();
        events.iter().filter_map(|v| workshop.apply(v)).collect()
    }

    const DRIVE: &str = "int_hyperdrive_overcharge_size5_class5";
    const PACK: &str = "hpt_drunkmissilerack_fixed_medium";

    #[test]
    fn a_blueprint_is_finished_once_and_not_with_every_roll() {
        let drive = || Moment::UpgradeFinished("the frame shift drive".into());
        let rolls = [roll("FrameShiftDrive", DRIVE, 4, 1.0), roll("FrameShiftDrive", DRIVE, 5, 0.6), roll("FrameShiftDrive", DRIVE, 5, 0.98), roll("FrameShiftDrive", DRIVE, 5, 1.0)];
        assert_eq!(told(&rolls), [drive()]);
        assert_eq!(told(&[roll("FrameShiftDrive", DRIVE, 5, 1.0), roll("FrameShiftDrive", DRIVE, 5, 1.0)]), [drive()], "the same once more");
        // Two of a kind, one after the other in the same slot (it was in the journals).
        let two = [roll("MediumHardpoint4", PACK, 5, 1.0), roll("MediumHardpoint4", PACK, 5, 0.92), roll("MediumHardpoint4", PACK, 5, 1.0)];
        assert_eq!(told(&two), [Moment::UpgradeFinished("the missile rack".into()), Moment::UpgradeFinished("the missile rack".into())]);
    }

    #[test]
    fn an_effect_is_no_finished_upgrade_whatever_the_modules_grade() {
        for (level, quality) in [(5, 1.0), (3, 1.0), (5, 0.2)] {
            assert_eq!(told(&[effect("FrameShiftDrive", DRIVE, level, quality)]), [Moment::EffectApplied("the frame shift drive".into())]);
        }
    }

    #[test]
    fn the_list_of_a_login_is_no_news_and_one_engineer_is() {
        let list = json!({ "event": "EngineerProgress", "Engineers": [{ "Engineer": "Felicity Farseer", "EngineerID": 300_100, "Progress": "Unlocked", "RankProgress": 0, "Rank": 5 }] });
        let one = |more: Value| {
            let mut v = json!({ "event": "EngineerProgress", "Engineer": "The Dweller", "EngineerID": 300_180 });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            v
        };
        let events = [list, one(json!({ "Progress": "Invited" })), one(json!({ "Progress": "Unlocked", "Rank": 1 })), one(json!({ "Rank": 2 })), one(json!({ "Rank": 4 })), one(json!({ "Rank": 5 }))];
        assert_eq!(told(&events), [Moment::EngineerUnlocked("The Dweller".into()), Moment::EngineerBest("The Dweller".into())]);
    }

    /// Every kind of module with a blueprint or an effect in commanders' journals
    /// (`crates/common/data/engineering.json`, 2026-12-22).
    #[test]
    fn everything_an_engineer_works_on_has_a_name() {
        let kinds = "hpt_advancedtorppylon hpt_basicmissilerack hpt_beamlaser hpt_cannon hpt_cargoscanner hpt_causticsinklauncher hpt_chafflauncher hpt_cloudscanner hpt_crimescanner \
            hpt_drunkmissilerack hpt_dumbfiremissilerack hpt_electroniccountermeasure hpt_guardian_gausscannon hpt_guardian_shardcannon hpt_heatsinklauncher hpt_minelauncher hpt_multicannon \
            hpt_plasmaaccelerator hpt_plasmapointdefence hpt_pulselaser hpt_pulselaserburst hpt_railgun hpt_shieldbooster hpt_slugshot int_cargorack int_detailedsurfacescanner \
            int_dronecontrol_collection int_dronecontrol_fueltransfer int_dronecontrol_prospector int_dronecontrol_resourcesiphon int_engine int_fsdinterdictor int_fuelscoop int_guardianfsdbooster \
            int_guardianmodulereinforcement int_guardianshieldreinforcement int_hullreinforcement int_hyperdrive int_lifesupport int_powerdistributor int_powerplant int_refinery int_repairer int_sensors \
            int_shieldcellbank int_shieldgenerator";
        for kind in kinds.split_whitespace() {
            assert_ne!(part(kind), "this module", "{kind}");
        }
        for (symbol, words) in [
            ("$hpt_pulselaserburst_gimbal_medium_name;", "the burst laser"),
            ("hpt_pulselaser_gimbal_medium", "the pulse laser"),
            ("Anaconda_Armour_Grade3", "the armour"),
            ("int_shieldgenerator_size6_class3_fast", "the shield generator"),
            ("int_newthing_size6_class3", "this module"),
        ] {
            assert_eq!(part(symbol), words);
        }
    }
}
