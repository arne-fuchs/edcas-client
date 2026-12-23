//! What commanders fit and engineer on a kind of ship: the totals behind the client's
//! suggestions and the website's engineering page.
//!
//! The server adds up the newest `Loadout` of each ship ([`totals`]). Only totals leave it: a
//! choice fewer than [`FEWEST_SHIPS`] ships made is left out.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::engineering::{blueprints_for, catalogue, module_kind};

/// A choice fewer ships than this made is not told.
pub const FEWEST_SHIPS: u32 = 3;
/// From this many ships on a share is worth a percentage; below, only the count is.
pub const ENOUGH_SHIPS: u32 = 20;
/// Choices told per module: the player gets a few to weigh, not one answer.
const CHOICES: usize = 3;

/// What a ship is fitted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Exploration,
    Combat,
    Trade,
    Mining,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Exploration, Role::Combat, Role::Trade, Role::Mining];

    pub fn label(self) -> &'static str {
        match self {
            Role::Exploration => "Exploration",
            Role::Combat => "Combat",
            Role::Trade => "Trade",
            Role::Mining => "Mining",
        }
    }

    /// What a ship with these modules (symbols, lower case) is for; `None` when they do not tell.
    ///
    /// Checked on 2026-12-22 against 3,873 ships: the ships built for one thing land there (279 of
    /// 362 Caspian Explorers in exploration, 116 of 122 Corvettes in combat, 125 of 137 Lakon
    /// Miners in mining, 213 of 224 Panther Clippers in trade), and 8 % stay without.
    pub fn of<'a>(modules: impl Iterator<Item = &'a str>) -> Option<Role> {
        let has = |m: &str, words: &[&str]| words.iter().any(|w| m.contains(w));
        let (mut mining, mut weapons, mut tough, mut cargo, mut room, mut explores) = (0, 0, 0, 0, 0, false);
        for m in modules {
            let space = m.split('_').find_map(|p| p.strip_prefix("size")?.parse::<u32>().ok()).map_or(1, |s| 1 << s.min(8));
            if has(m, &["mining", "int_refinery", "abrasion", "seismic", "subsurface", "displacement", "mrascanner"]) {
                mining += 1;
            } else if m.starts_with("hpt_")
                && !has(m, &["scanner", "shieldbooster", "chaff", "heatsink", "plasmapoint", "electroniccounter", "causticsink", "antiunknown"])
            {
                weapons += 1;
            }
            tough += u32::from(has(m, &["hullreinforcement", "shieldcellbank", "modulereinforcement", "guardianshieldreinforcement", "shieldbooster"]));
            explores |= has(m, &["fuelscoop", "detailedsurface"]);
            let core = ["powerplant", "engine", "hyperdrive", "lifesupport", "powerdistributor", "sensors", "fueltank"];
            if m.starts_with("int_") && !has(m, &core) {
                room += space;
                cargo += if m.contains("cargorack") { space } else { 0 };
            }
        }
        let hauls = cargo >= 16 && 2 * cargo >= room;
        if mining >= 2 {
            Some(Role::Mining)
        } else if weapons >= 2 && tough >= 3 && !hauls {
            Some(Role::Combat)
        } else if hauls {
            Some(Role::Trade)
        } else if explores {
            Some(Role::Exploration)
        } else if weapons >= 2 {
            Some(Role::Combat)
        } else {
            None
        }
    }
}

/// `GET /api/v1/ship-engineering?ship=`: what commanders engineered on one kind of ship.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct ShipEngineeringResponse {
    /// By what the ships are fitted for.
    pub roles: Vec<RoleTotals>,
    /// The same over every kind of ship, for a module too few ships of this kind carry.
    pub any_ship: Vec<RoleTotals>,
    pub cached_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct RoleTotals {
    pub role: Role,
    pub ships: u32,
    pub modules: Vec<ModuleTotals>,
}

/// One kind of module on the ships of a role.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ModuleTotals {
    /// [`crate::engineering::Blueprint::module`].
    pub module: String,
    /// The ships that carry one.
    pub ships: u32,
    /// Of these, the ones with any engineering on it.
    pub engineered: u32,
    /// The most frequent first, at most three.
    pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Choice {
    pub blueprint: String,
    /// The experimental effect; empty for none.
    pub effect: String,
    pub ships: u32,
}

/// A fitted module as the server stores it: `symbol|blueprint|effect`.
pub fn pack(item: &str, blueprint: &str, effect: &str) -> String {
    format!("{}|{blueprint}|{effect}", item.to_lowercase())
}

fn unpack(module: &str) -> (&str, &str, &str) {
    let mut p = module.splitn(3, '|');
    (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""))
}

/// What a ship's packed modules say it is for.
pub fn role_of(modules: &[String]) -> Option<Role> {
    Role::of(modules.iter().map(|m| unpack(m).0))
}

/// Adds up ships (their packed modules) by role. A ship counts once per kind of module and choice,
/// however many of them it carries.
pub fn totals<'a>(ships: impl Iterator<Item = &'a [String]>) -> Vec<RoleTotals> {
    #[derive(Default)]
    struct Sum<'a> {
        ships: u32,
        engineered: u32,
        choices: BTreeMap<(&'a str, &'a str), u32>,
    }
    let mut roles: BTreeMap<Role, (u32, BTreeMap<String, Sum>)> = BTreeMap::new();
    for modules in ships {
        let Some(role) = role_of(modules) else { continue };
        let (n, kinds) = roles.entry(role).or_default();
        *n += 1;
        let (mut carries, mut engineered, mut chosen) = (BTreeSet::new(), BTreeSet::new(), HashSet::new());
        for m in modules {
            let (item, blueprint, effect) = unpack(m);
            let kind = module_kind(item);
            if !blueprint.is_empty() {
                engineered.insert(kind.clone());
                chosen.insert((kind.clone(), blueprint, effect));
            }
            carries.insert(kind);
        }
        for kind in carries {
            let sum = kinds.entry(kind.clone()).or_default();
            sum.ships += 1;
            sum.engineered += u32::from(engineered.contains(&kind));
        }
        for (kind, blueprint, effect) in chosen {
            *kinds.entry(kind).or_default().choices.entry((blueprint, effect)).or_default() += 1;
        }
    }
    // Anybody can upload a ship: only what the game has is told on, never a text of theirs.
    let is_effect = |e: &str| e.is_empty() || catalogue().experimentals.iter().any(|x| x.effect == e);
    roles
        .into_iter()
        .map(|(role, (ships, kinds))| RoleTotals {
            role,
            ships,
            modules: kinds
                .into_iter()
                .filter_map(|(module, sum)| {
                    let known = blueprints_for(&module);
                    let mut choices: Vec<Choice> = sum
                        .choices
                        .into_iter()
                        .filter(|((b, e), n)| *n >= FEWEST_SHIPS && known.iter().any(|k| k.blueprint == *b) && is_effect(e))
                        .map(|((b, e), ships)| Choice { blueprint: b.into(), effect: e.into(), ships })
                        .collect();
                    choices.sort_by_key(|c| std::cmp::Reverse(c.ships));
                    choices.truncate(CHOICES);
                    (!choices.is_empty()).then_some(ModuleTotals { module, ships: sum.ships, engineered: sum.engineered, choices })
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(modules: &[&str]) -> Option<Role> {
        Role::of(modules.iter().copied())
    }

    #[test]
    fn the_modules_tell_what_a_ship_is_for() {
        assert_eq!(role(&["int_fuelscoop_size8_class5", "int_detailedsurfacescanner_tiny", "hpt_beamlaser_fixed_small"]), Some(Role::Exploration));
        assert_eq!(role(&["int_cargorack_size7_class1", "int_cargorack_size6_class1", "int_fuelscoop_size3_class5"]), Some(Role::Trade));
        assert_eq!(role(&["hpt_mininglaser_fixed_medium", "int_refinery_size4_class5", "int_cargorack_size7_class1"]), Some(Role::Mining));
        let fighter = ["hpt_multicannon_gimbal_large", "hpt_beamlaser_gimbal_large", "hpt_shieldbooster_size0_class5", "int_hullreinforcement_size5_class2", "int_shieldcellbank_size6_class5"];
        assert_eq!(role(&fighter), Some(Role::Combat));
        assert_eq!(role(&["int_supercruiseassist", "int_dockingcomputer_advanced"]), None);
    }

    fn explorer(drive: (&str, &str)) -> Vec<String> {
        vec![pack("int_fuelscoop_size6_class5", "", ""), pack("Int_Hyperdrive_Overcharge_Size6_Class5", drive.0, drive.1)]
    }

    #[test]
    fn only_totals_of_several_ships_come_out() {
        let mut ships = vec![explorer(("FSD_LongRange", "special_fsd_heavy")); 5];
        ships.extend(vec![explorer(("FSD_LongRange", "")); 3]);
        ships.extend(vec![explorer(("FSD_FastBoot", "")); 2]);
        ships.push(explorer(("", "")));
        ships.extend(vec![explorer(("FSD_LongRange", "Visit my shop")); 6]);
        // Two drives do not exist, but two boosters do: a ship counts once.
        let drive = ships[0][1].clone();
        ships[0].push(drive);
        let all = totals(ships.iter().map(Vec::as_slice));
        assert_eq!((all.len(), all[0].role, all[0].ships), (1, Role::Exploration, 17));
        let drive = all[0].modules.iter().find(|m| m.module == "int_hyperdrive").unwrap();
        assert_eq!((drive.ships, drive.engineered), (17, 16));
        let got: Vec<(&str, &str, u32)> = drive.choices.iter().map(|c| (c.blueprint.as_str(), c.effect.as_str(), c.ships)).collect();
        assert_eq!(got, [("FSD_LongRange", "special_fsd_heavy", 5), ("FSD_LongRange", "", 3)], "two ships are too few to tell, and no effect of that name exists");
    }
}
