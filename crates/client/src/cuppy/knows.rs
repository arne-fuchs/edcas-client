//! How well the commander knows a family of subjects: the Guardians, the Thargoids, life, mining, their
//! Power. The better, the more Cuppy tells of it in facts instead of hints (`docs/cuppy/DEEPER.md`,
//! "How much they know").
//!
//! | Level | They | Cuppy |
//! |---|---|---|
//! | [`Level::New`] | have hardly met it | hints and has a feeling, and gives nothing away |
//! | [`Level::Familiar`] | have met it a few times | says plain facts about what is in front of them |
//! | [`Level::Expert`] | know their way around | leaves the basics out and says how things connect |
//!
//! Counted from the journals each time EDCAS starts, like the picture of the play, and never saved. The
//! limits ([`FAMILIAR`], [`EXPERT`]) are for what a commander has *seen*, not for how often: the
//! hundredth visit to the same ruins teaches nothing new.

use std::collections::BTreeSet;

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Guardians,
    Thargoids,
    Exobiology,
    Mining,
    /// The Power they pledged to: known after some weeks ([`super::side::Pledge::is_recruit`]).
    Power,
}

const FAMILIES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    New,
    Familiar,
    Expert,
}

/// How well somebody knows each family; `None`: nobody told Cuppy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Knows([Option<Level>; FAMILIES]);

impl Knows {
    pub fn of(self, family: Family) -> Option<Level> {
        self.0[family as usize]
    }

    pub fn set(&mut self, family: Family, level: Level) {
        self.0[family as usize] = Some(level);
    }
}

/// What it takes to know a family, any one of its measures being enough.
struct Limits {
    /// Different Guardian sites.
    sites: usize,
    /// Kinds of Guardian modules, whatever their size.
    parts: usize,
    /// Kinds of Thargoid things in the codex.
    xeno_kinds: usize,
    /// Thargoids destroyed.
    xeno_kills: u32,
    /// Species of life met.
    species: u32,
    /// Tonnes mined.
    mined: u32,
}

/// One site may be a chance find and one kill luck, so a few of each. A Guardian module is no chance:
/// its blueprint has to be fetched from a structure. Five species are about two evenings of
/// exobiology, 500 t three to five full holds.
const FAMILIAR: Limits = Limits { sites: 2, parts: 1, xeno_kinds: 3, xeno_kills: 10, species: 5, mined: 500 };
/// More Guardian sites than any unlock asks for, or six of the nine kinds of modules there are for a
/// ship; a quarter of the codex' Thargoid kinds, or hundreds of kills; a third of all species.
/// Nobody is an expert at mining yet: there are no such lines.
const EXPERT: Limits = Limits { sites: 10, parts: 6, xeno_kinds: 8, xeno_kills: 200, species: 40, mined: u32::MAX };

/// What the journals show of somebody's experience. The sets stop at the expert's limit, for the whole
/// record is copied with each new snapshot.
#[derive(Clone, Debug, Default)]
pub struct Experience {
    sites: BTreeSet<(i64, i64, String)>,
    parts: BTreeSet<String>,
    xeno_kinds: BTreeSet<String>,
    xeno_kills: u32,
    species: u32,
    mined: u32,
}

impl Experience {
    pub fn apply(&mut self, v: &Value) {
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        let number = |v: &Value| u32::try_from(v.as_u64().unwrap_or(0)).unwrap_or(u32::MAX);
        match text("event") {
            "ApproachSettlement" if text("Name").starts_with("$Ancient") => {
                if self.sites.len() < EXPERT.sites {
                    self.sites.insert((v["SystemAddress"].as_i64().unwrap_or(0), v["BodyID"].as_i64().unwrap_or(0), text("Name").to_string()));
                }
            }
            "Loadout" => v["Modules"].as_array().into_iter().flatten().filter_map(|m| m["Item"].as_str()).for_each(|m| self.part(m)),
            "ModuleBuy" => self.part(text("BuyItem")),
            "CodexEntry" if text("SubCategory").contains("Thargoid") && self.xeno_kinds.len() < EXPERT.xeno_kinds => {
                self.xeno_kinds.insert(text("Name").to_string());
            }
            "FactionKillBond" if text("VictimFaction").contains("Thargoid") => self.xeno_kills = self.xeno_kills.saturating_add(1),
            // What the game itself counted over the whole career, also on another computer. A login
            // to the old game (Horizons) leaves life out.
            "Statistics" => {
                self.species = self.species.max(number(&v["Exobiology"]["Organic_Species_Encountered"]));
                self.mined = self.mined.max(number(&v["Mining"]["Quantity_Mined"]));
            }
            _ => {}
        }
    }

    /// A module fitted or bought, if a Guardian blueprint is behind it: `int_guardianpowerplant_size5_class5`
    /// and its other sizes are one kind. (`string_lights_guardianorb` is only a decoration.)
    fn part(&mut self, item: &str) {
        let item = item.trim_start_matches('$').to_lowercase();
        let Some(kind) = item.strip_prefix("int_guardian").or_else(|| item.strip_prefix("hpt_guardian_")) else { return };
        if self.parts.len() < EXPERT.parts {
            self.parts.insert(kind.split('_').next().unwrap_or(kind).to_string());
        }
    }

    /// `None` for the Power, which the pledge tells.
    pub fn level(&self, family: Family) -> Option<Level> {
        let reaches = |l: &Limits| match family {
            Family::Guardians => Some(self.sites.len() >= l.sites || self.parts.len() >= l.parts),
            Family::Thargoids => Some(self.xeno_kinds.len() >= l.xeno_kinds || self.xeno_kills >= l.xeno_kills),
            Family::Exobiology => Some(self.species >= l.species),
            Family::Mining => Some(self.mined >= l.mined),
            Family::Power => None,
        };
        Some(match (reaches(&FAMILIAR)?, reaches(&EXPERT)?) {
            (_, true) => Level::Expert,
            (true, _) => Level::Familiar,
            _ => Level::New,
        })
    }

    /// For the settings: "You know the Guardians and life well". Empty when they know none so.
    pub fn in_words(&self) -> String {
        let well: Vec<&str> = [(Family::Guardians, "the Guardians"), (Family::Thargoids, "the Thargoids"), (Family::Exobiology, "life")]
            .into_iter()
            .filter(|(family, _)| self.level(*family) == Some(Level::Expert))
            .map(|(_, name)| name)
            .collect();
        match well.as_slice() {
            [] => String::new(),
            [one] => format!("You know {one} well"),
            [first @ .., last] => format!("You know {} and {last} well", first.join(", ")),
        }
    }
}

#[cfg(test)]
impl Family {
    pub const ALL: [Family; FAMILIES] = [Family::Guardians, Family::Thargoids, Family::Exobiology, Family::Mining, Family::Power];

    /// As the lists for the owner name it.
    pub fn in_words(self) -> &'static str {
        match self {
            Family::Guardians => "the Guardians",
            Family::Thargoids => "the Thargoids",
            Family::Exobiology => "exobiology",
            Family::Mining => "mining",
            Family::Power => "their Power",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::chronicle::tests::ev;
    use super::*;

    fn after(events: impl IntoIterator<Item = String>) -> Experience {
        let mut e = Experience::default();
        for line in events {
            e.apply(&serde_json::from_str(&line).unwrap());
        }
        e
    }

    fn site(body: u32) -> String {
        ev(0, "ApproachSettlement", &format!(r#""Name":"$Ancient:#index=1;", "SystemAddress":77, "BodyID":{body}"#))
    }

    fn fitted(items: &[&str]) -> String {
        let modules: Vec<String> = items.iter().map(|i| format!(r#"{{"Slot":"x", "Item":"{i}"}}"#)).collect();
        ev(0, "Loadout", &format!(r#""Modules":[{}]"#, modules.join(",")))
    }

    #[test]
    fn different_guardian_sites_count_and_the_same_one_does_not() {
        let level = |events: Vec<String>| after(events).level(Family::Guardians).unwrap();
        assert_eq!(level(vec![]), Level::New);
        assert_eq!(level(vec![site(1), site(1), site(1)]), Level::New, "the same ruins three times");
        assert_eq!(level(vec![site(1), site(2)]), Level::Familiar);
        assert_eq!(level((0..9).map(site).collect()), Level::Familiar);
        assert_eq!(level((0..10).map(site).collect()), Level::Expert);
        assert_eq!(level(vec![ev(0, "ApproachSettlement", r#""Name":"Ancient Harbour", "BodyID":1"#), ev(0, "ApproachSettlement", r#""Name":"Ancient Rest", "BodyID":2"#)]), Level::New, "people named those");
    }

    #[test]
    fn the_modules_on_the_ship_tell_too_whatever_their_size() {
        let level = |items: &[&str]| after([fitted(items)]).level(Family::Guardians).unwrap();
        assert_eq!(level(&["int_powerplant_size5_class5", "string_lights_guardianorb"]), Level::New, "a decoration is no module");
        assert_eq!(level(&["int_guardianfsdbooster_size5"]), Level::Familiar);
        let sizes = ["int_guardianpowerplant_size2_class5", "int_guardianpowerplant_size3_class5", "int_guardianpowerplant_size4_class5", "int_guardianpowerplant_size5_class5", "int_guardianpowerplant_size6_class5", "int_guardianpowerplant_size7_class5"];
        assert_eq!(level(&sizes), Level::Familiar, "one kind in six sizes");
        let kinds = ["int_guardianpowerplant_size2_class5", "int_guardianfsdbooster_size5", "int_guardianhullreinforcement_size5_class2", "hpt_guardian_gausscannon_fixed_medium", "Hpt_Guardian_ShardCannon_Turret_Small", "hpt_guardian_plasmalauncher_fixed_small"];
        assert_eq!(level(&kinds), Level::Expert);
        assert_eq!(after([ev(0, "ModuleBuy", r#""BuyItem":"$int_guardianfsdbooster_size1_name;""#)]).level(Family::Guardians), Some(Level::Familiar));
    }

    #[test]
    fn thargoids_are_known_by_their_kinds_or_by_many_kills() {
        let codex = |n: u32| ev(0, "CodexEntry", &format!(r#""Name":"$Codex_Ent_Kind{n}_Name;", "SubCategory":"$Codex_SubCategory_Thargoid;""#));
        let kill = |_| ev(0, "FactionKillBond", r#""Reward":80000, "VictimFaction":"$faction_Thargoid;""#);
        let level = |events: Vec<String>| after(events).level(Family::Thargoids).unwrap();
        assert_eq!(level(vec![codex(1), codex(1), codex(2)]), Level::New);
        assert_eq!(level((0..3).map(codex).collect()), Level::Familiar);
        assert_eq!(level((0..8).map(codex).collect()), Level::Expert);
        assert_eq!(level((0..9).map(kill).collect()), Level::New);
        assert_eq!(level((0..10).map(kill).collect()), Level::Familiar);
        assert_eq!(level((0..200).map(kill).collect()), Level::Expert);
        assert_eq!(level((0..20).map(|_| ev(0, "FactionKillBond", r#""VictimFaction":"Somebody""#)).collect()), Level::New, "people");
    }

    #[test]
    fn life_and_mining_are_counted_by_the_game_itself() {
        let statistics = |species: u32, mined: u32| ev(0, "Statistics", &format!(r#""Mining":{{"Quantity_Mined":{mined}}}, "Exobiology":{{"Organic_Species_Encountered":{species}}}"#));
        let level = |species, mined, family| after([statistics(species, mined)]).level(family).unwrap();
        assert_eq!([4, 5, 39, 40].map(|n| level(n, 0, Family::Exobiology)), [Level::New, Level::Familiar, Level::Familiar, Level::Expert]);
        assert_eq!([499, 500, 1_000_000].map(|n| level(0, n, Family::Mining)), [Level::New, Level::Familiar, Level::Familiar], "no expert's lines on mining yet");
        let old_game = ev(1, "Statistics", r#""Mining":{"Quantity_Mined":600}"#);
        assert_eq!(after([statistics(40, 600), old_game]).level(Family::Exobiology), Some(Level::Expert), "the old game knows no life");
        assert_eq!(Experience::default().level(Family::Power), None);
    }

    #[test]
    fn the_settings_name_what_they_know_well() {
        let mut events: Vec<String> = (0..10).map(site).collect();
        assert_eq!(after([site(1), site(2)]).in_words(), "");
        assert_eq!(after(events.clone()).in_words(), "You know the Guardians well");
        events.push(ev(0, "Statistics", r#""Exobiology":{"Organic_Species_Encountered":50}"#));
        assert_eq!(after(events).in_words(), "You know the Guardians and life well");
    }
}
