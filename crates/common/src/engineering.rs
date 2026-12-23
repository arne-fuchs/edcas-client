//! Ship engineering: what each blueprint and experimental effect costs, who applies it and what
//! it changes.
//!
//! All of it comes from `data/engineering.json`, which `scripts/engineering/build.py` derives
//! from the rolls commanders shared (`EngineerCraft` events since the rework of March 2018):
//! only blueprints someone rolled, only recipes someone paid ([`catalogue`]).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::names;

const DATA: &str = include_str!("../data/engineering.json");

/// One ingredient of one roll, by the journal's name (`disruptedwakeechoes`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ingredient {
    pub name: String,
    pub count: u32,
}

/// An engineer who works on a kind of module, and the highest grade they were seen to reach on it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Workshop {
    /// As the journal's `Engineer` names them.
    pub name: String,
    pub max_grade: u8,
}

/// What a blueprint does to one value of the module.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Change {
    /// The journal's label: `FSDOptimalMass`.
    pub stat: String,
    /// In percent, or in points when `points` (a resistance is a percentage itself).
    pub change: i32,
    pub points: bool,
    pub better: bool,
}

/// A blueprint on one kind of module.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Blueprint {
    /// The kind of module: `int_hyperdrive` (also for its SCO variant), `armour` for any hull.
    pub module: String,
    /// The kind's name where the name table has none that fits; read [`Blueprint::module_name`].
    #[serde(rename = "module_name")]
    module_label: String,
    /// The journal's `BlueprintName`: `FSD_LongRange`.
    pub blueprint: String,
    /// "Increased Range".
    pub name: String,
    /// How many rolls the evidence holds.
    pub rolls: u32,
    /// What one roll of each grade costs. A grade no commander rolled is missing.
    pub grades: BTreeMap<u8, Vec<Ingredient>>,
    pub engineers: Vec<Workshop>,
    /// The grade [`Blueprint::changes`] were measured at, 0 without any.
    pub changes_grade: u8,
    /// Improvements first, the strongest first.
    pub changes: Vec<Change>,
}

/// An experimental effect. Any engineer who works on the module applies it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Experimental {
    /// The journal's `ExperimentalEffect`: `special_fsd_heavy`.
    pub effect: String,
    /// "Mass Manager".
    pub name: String,
    /// The kinds of module it was seen on.
    pub modules: Vec<String>,
    pub rolls: u32,
    /// It is applied once.
    pub cost: Vec<Ingredient>,
}

#[derive(Debug, Deserialize)]
pub struct Catalogue {
    pub blueprints: Vec<Blueprint>,
    pub experimentals: Vec<Experimental>,
}

/// Every blueprint and experimental effect commanders paid for.
pub fn catalogue() -> &'static Catalogue {
    static PARSED: OnceLock<Catalogue> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(DATA).expect("data/engineering.json is valid"))
}

/// How many rolls finish a grade with an engineer who trusts the commander fully (rank 5):
/// as many as the grade. A lower standing needs more.
pub fn rolls_to_finish(grade: u8) -> u32 {
    u32::from(grade.max(1))
}

/// The kind of module an engineer works on, as [`Blueprint::module`] names it:
/// `int_hyperdrive_overcharge_size5_class5` is an `int_hyperdrive`, any hull is `armour`.
/// The same rule as `kind` in `scripts/engineering/build.py`.
pub fn module_kind(symbol: &str) -> String {
    let symbol = symbol.trim_start_matches('$').trim_end_matches(';').trim_end_matches("_name").to_lowercase();
    if symbol.contains("_armour_") {
        return "armour".into();
    }
    let is_size = |p: &str| {
        ["size", "class"].iter().any(|w| p.strip_prefix(w).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
            || matches!(p, "tiny" | "small" | "medium" | "large" | "huge" | "fixed" | "gimbal" | "turret")
    };
    let parts: Vec<&str> = symbol.split('_').filter(|p| !is_size(p)).collect();
    let plain = parts.join("_");
    match (plain.as_str(), parts.get(1)) {
        ("int_mkiiagileboost_engine", _) => "int_engine".into(),
        (_, Some(&"guardian" | &"dronecontrol")) => plain,
        _ => parts[..parts.len().min(2)].join("_"),
    }
}

/// The blueprints a kind of module takes, the most rolled first. Those only sold ready-made on a
/// pre-engineered module are left out: no engineer puts them on a plain one.
pub fn blueprints_for(kind: &str) -> Vec<&'static Blueprint> {
    let mut found: Vec<_> = catalogue().blueprints.iter().filter(|b| b.module == kind && !b.pre_engineered()).collect();
    found.sort_by_key(|b| std::cmp::Reverse(b.rolls));
    found
}

/// The experimental effects a kind of module takes, the most applied first.
pub fn experimentals_for(kind: &str) -> Vec<&'static Experimental> {
    let mut found: Vec<_> = catalogue().experimentals.iter().filter(|e| e.modules.iter().any(|m| m == kind)).collect();
    found.sort_by_key(|e| std::cmp::Reverse(e.rolls));
    found
}

/// How far a module is with a blueprint: `quality` 1 is a finished grade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reached {
    pub grade: u8,
    pub quality: f32,
}

impl Reached {
    /// A module without the blueprint.
    pub const NOTHING: Reached = Reached { grade: 0, quality: 1.0 };

    /// The rolls still to do for `grade`, at engineer rank 5.
    pub fn rolls_left(self, grade: u8) -> u32 {
        let full = rolls_to_finish(grade);
        match grade.cmp(&self.grade) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Greater => full,
            // The journal rounds: 0.99 and more is finished.
            std::cmp::Ordering::Equal if self.quality >= 0.99 => 0,
            std::cmp::Ordering::Equal => ((full as f32 * (1.0 - self.quality)).ceil() as u32).clamp(1, full),
        }
    }

    pub fn done(self, grade: u8) -> bool {
        self.rolls_left(grade) == 0
    }
}

/// Adds the ingredients of `times` rolls to a shopping list.
pub fn add_cost(list: &mut Vec<(String, u32)>, cost: &[Ingredient], times: u32) {
    for i in cost.iter().filter(|_| times > 0) {
        match list.iter_mut().find(|(n, _)| *n == i.name) {
            Some(same) => same.1 += i.count * times,
            None => list.push((i.name.clone(), i.count * times)),
        }
    }
}

impl Blueprint {
    /// Whether it exists only on modules sold with it.
    pub fn pre_engineered(&self) -> bool {
        self.name.contains("pre-engineered only")
    }

    /// The materials and rolls that lead from `from` to a finished `grade`.
    pub fn way_to(&self, from: Reached, grade: u8) -> (Vec<(String, u32)>, u32) {
        let (mut list, mut rolls) = (Vec::new(), 0);
        for (g, cost) in self.grades.range(..=grade) {
            let left = from.rolls_left(*g);
            add_cost(&mut list, cost, left);
            rolls += left;
        }
        (list, rolls)
    }

    /// "Frame Shift Drive", "Armour".
    pub fn module_name(&self) -> String {
        if self.module_label.is_empty() { names::module(&self.module) } else { self.module_label.clone() }
    }

    /// The highest grade any commander rolled.
    pub fn max_grade(&self) -> u8 {
        self.grades.keys().next_back().copied().unwrap_or(0)
    }

    /// What it does, in a line: "At grade 5: FSD optimal mass +55 %, but mass +30 %, integrity −15 %".
    pub fn effect(&self) -> String {
        let list = |better: bool, most: usize| -> String {
            self.changes.iter().filter(|c| c.better == better).take(most).map(Change::text).collect::<Vec<_>>().join(", ")
        };
        let (good, bad) = (list(true, 3), list(false, 3));
        let what = match (good.is_empty(), bad.is_empty()) {
            // Only drawbacks measured: the gain is a value the game does not log, so say nothing.
            (true, _) => return String::new(),
            (false, true) => good,
            (false, false) => format!("{good}, but {bad}"),
        };
        format!("At grade {}: {what}", self.changes_grade)
    }
}

impl Change {
    fn text(&self) -> String {
        let sign = if self.change < 0 { '−' } else { '+' };
        let unit = if self.points { "points" } else { "%" };
        format!("{} {sign}{} {unit}", stat_name(&self.stat), self.change.abs())
    }
}

/// A module value's name in the middle of a sentence: "FSD optimal mass" for `FSDOptimalMass`.
pub fn stat_name(label: &str) -> String {
    let known = match label {
        "ThermicResistance" => "thermal resistance",
        "DefenceModifierShieldMultiplier" => "shield boost",
        "DefenceModifierHealthMultiplier" => "hull boost",
        "DefenceModifierHealthAddition" => "hull reinforcement",
        "EngineOptPerformance" => "thrust",
        "EngineOptimalMass" => "optimal mass",
        "EngineHeatRate" | "FSDHeatRate" => "heat",
        "HeatEfficiency" => "heat per MW",
        "FSDOptimalMass" => "FSD optimal mass",
        "FSDInterdictorRange" => "interdiction range",
        "FSDInterdictorFacingLimit" => "capture arc",
        "DSS_PatchRadius" => "probe radius",
        "ShieldGenStrength" => "shield strength",
        "ShieldGenOptimalMass" => "optimal hull mass",
        "ShieldBankSpinUp" => "spin-up time",
        "ShieldBankDuration" => "duration",
        "ShieldBankReinforcement" => "shields restored",
        "ShieldBankHeat" => "heat",
        "SensorTargetScanAngle" | "MaxAngle" => "scan angle",
        "BrokenRegenRate" => "rebuild rate",
        "EnergyPerRegen" => "energy per rebuild",
        "AmmoMaximum" => "spare ammo",
        "AmmoClipSize" => "clip size",
        "ScannerTimeToScan" => "scan time",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let mut out = String::new();
    for c in label.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blueprint(module: &str, code: &str) -> &'static Blueprint {
        catalogue().blueprints.iter().find(|b| b.module == module && b.blueprint == code).unwrap()
    }

    #[test]
    fn increased_range_costs_what_commanders_paid() {
        // The recipe the hand-kept list had wrong until 2026-12-22.
        let b = blueprint("int_hyperdrive", "FSD_LongRange");
        let g5: Vec<(&str, u32)> = b.grades[&5].iter().map(|i| (i.name.as_str(), i.count)).collect();
        assert_eq!(g5, [("arsenic", 1), ("chemicalmanipulators", 1), ("dataminedwake", 1)]);
        assert_eq!((b.name.as_str(), b.module_name().as_str(), b.max_grade()), ("Increased Range", "Frame Shift Drive", 5));
        assert!(b.engineers.iter().any(|e| e.name == "Felicity Farseer" && e.max_grade == 5));
        assert_eq!(b.effect(), "At grade 5: FSD optimal mass +55 %, but mass +30 %, integrity −15 %, power draw +15 %");
    }

    #[test]
    fn every_entry_is_complete() {
        let c = catalogue();
        assert!(c.blueprints.len() > 100 && c.experimentals.len() > 70);
        for b in &c.blueprints {
            let what = format!("{} {}", b.module, b.blueprint);
            assert!(!b.grades.is_empty() && !b.engineers.is_empty(), "{what}");
            assert!((1..=5).contains(&b.max_grade()), "{what}");
            assert!(b.grades.values().all(|g| !g.is_empty() && g.iter().all(|i| i.count > 0)), "{what}");
            assert!(!b.module_name().contains('_'), "{what}: {}", b.module_name());
        }
        for e in &c.experimentals {
            assert!(!e.cost.is_empty() && !e.name.is_empty(), "{}", e.effect);
            assert!(e.modules.iter().all(|m| c.blueprints.iter().any(|b| &b.module == m)), "{}", e.effect);
        }
    }

    #[test]
    fn a_grade_takes_as_many_rolls_as_its_number() {
        assert_eq!((1..=5).map(rolls_to_finish).sum::<u32>(), 15);
        assert_eq!(rolls_to_finish(0), 1, "an experimental effect is applied once");
    }

    #[test]
    fn symbols_lead_to_their_kind() {
        for (symbol, kind) in [
            ("int_hyperdrive_overcharge_size8_class5", "int_hyperdrive"),
            ("Int_Engine_Size3_Class5_Fast", "int_engine"),
            ("int_mkiiagileboost_engine_size7_class5", "int_engine"),
            ("anaconda_armour_grade3", "armour"),
            ("hpt_beamlaser_gimbal_large", "hpt_beamlaser"),
            ("hpt_guardian_gausscannon_fixed_medium", "hpt_guardian_gausscannon"),
            ("int_dronecontrol_collection_size1_class5", "int_dronecontrol_collection"),
            ("int_guardianfsdbooster_size5", "int_guardianfsdbooster"),
            ("hpt_shieldbooster_size0_class5", "hpt_shieldbooster"),
            ("$hpt_cloudscanner_size0_class2_name;", "hpt_cloudscanner"),
            ("modularcargobaydoor", "modularcargobaydoor"),
        ] {
            assert_eq!(module_kind(symbol), kind, "{symbol}");
        }
        // Every kind in the data is what the rule makes of itself.
        for b in &catalogue().blueprints {
            assert_eq!(module_kind(&b.module), b.module);
        }
    }

    #[test]
    fn a_started_module_needs_only_the_rest() {
        let b = blueprint("int_hyperdrive", "FSD_LongRange");
        let (all, rolls) = b.way_to(Reached::NOTHING, 5);
        assert_eq!(rolls, 15);
        assert!(all.contains(&("dataminedwake".into(), 5)));
        let (rest, rolls) = b.way_to(Reached { grade: 4, quality: 1.0 }, 5);
        assert_eq!((rest.len(), rolls), (3, 5));
        assert_eq!(b.way_to(Reached { grade: 5, quality: 0.6 }, 5).1, 2);
        assert_eq!(b.way_to(Reached { grade: 5, quality: 1.0 }, 5), (vec![], 0));
    }

    #[test]
    fn ready_made_blueprints_are_not_offered() {
        assert!(blueprints_for("int_cargorack").is_empty());
        assert_eq!(blueprints_for("int_powerplant").len(), 3);
        assert_eq!(blueprints_for("int_engine")[0].blueprint, "Engine_Dirty");
        assert_eq!(experimentals_for("int_hyperdrive")[0].name, "Mass Manager");
    }

    #[test]
    fn no_blueprint_reads_as_pure_loss() {
        // The scanner's Long Range: the journal names its mass but not its reach.
        assert_eq!(blueprint("int_detailedsurfacescanner", "Sensor_LongRange").effect(), "");
    }

    #[test]
    fn stats_read_as_words() {
        assert_eq!(stat_name("PowerDraw"), "power draw");
        assert_eq!(stat_name("ThermicResistance"), "thermal resistance");
        for b in &catalogue().blueprints {
            for c in &b.changes {
                assert!(!stat_name(&c.stat).contains('_'), "{}", c.stat);
            }
        }
    }
}
