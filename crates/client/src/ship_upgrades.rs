//! The ship's modules and what engineering each could get: the logic of the Commander tab's Ship
//! view (`views/modules.rs` draws it).
//!
//! A module's [`Goal`] is what the player wants on it; until they choose, it is what the module
//! has, taken to its highest grade. [`State`] says how far away that is: materials, engineer.

use std::collections::HashMap;

use edcas_common::engineering::{self, Blueprint, Experimental, Reached};
use edcas_common::material_exchange::{self, Plan};
use edcas_common::names;
use edcas_common::ship_builds::{Role, ShipEngineeringResponse, ENOUGH_SHIPS};

use crate::engineering_data::{engineers, EngineerInfo, EXPERIMENTAL};
use crate::journal_reader::{InventoryItem, JournalData, ShipModule};
use crate::todo::{Fit, ModKind, TodoItem, TodoList};

/// The part of the ship a slot belongs to, in the order the view lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Core,
    Hardpoints,
    Utility,
    Optional,
    Other,
}

const CORE: [(&str, &str); 9] = [
    ("Armour", "Hull"),
    ("PowerPlant", "Power plant"),
    ("MainEngines", "Thrusters"),
    ("FrameShiftDrive", "Frame shift drive"),
    ("LifeSupport", "Life support"),
    ("PowerDistributor", "Power distributor"),
    ("Radar", "Sensors"),
    ("FuelTank", "Fuel tank"),
    ("CargoHatch", "Cargo hatch"),
];

/// A slot's section and its name; `None` for paint, decals, the cockpit and the built-in suites.
fn slot(code: &str) -> Option<(Section, String)> {
    if let Some((_, name)) = CORE.iter().find(|(c, _)| *c == code) {
        return Some((if code == "CargoHatch" { Section::Other } else { Section::Core }, name.to_string()));
    }
    let number = |rest: &str| rest.trim_start_matches('0').to_string();
    if let Some((size, n)) = code.split_once("Hardpoint") {
        return Some(if size == "Tiny" { (Section::Utility, format!("Utility {}", number(n))) } else { (Section::Hardpoints, format!("{size} hardpoint {}", number(n))) });
    }
    if let Some((n, size)) = code.strip_prefix("Slot").and_then(|r| r.split_once("_Size")) {
        return Some((Section::Optional, format!("Optional {}, size {size}", number(n))));
    }
    code.strip_prefix("Military").map(|n| (Section::Optional, format!("Military {}", number(n))))
}

/// "Thrusters", "Large hardpoint 1", "Optional 5, size 5".
pub fn slot_label(code: &str) -> String {
    slot(code).map_or_else(|| names::tidy(code), |(_, name)| name)
}

/// What the player wants on a module.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    pub blueprint: &'static Blueprint,
    pub grade: u8,
    pub effect: Option<&'static Experimental>,
}

impl Goal {
    /// "Increased Range G5 + Mass Manager".
    pub fn label(&self) -> String {
        let effect = self.effect.map(|e| format!(" + {}", e.name)).unwrap_or_default();
        format!("{} G{}{effect}", self.blueprint.name, self.grade)
    }
}

/// What the ship is fitted for, as its modules say.
pub fn role(journal: &JournalData) -> Option<Role> {
    let items: Vec<String> = journal.modules.iter().map(|m| m.item.to_lowercase()).collect();
    Role::of(items.iter().map(String::as_str))
}

/// What other commanders have on this kind of module.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestions {
    /// The goal and how many ships have it, the most frequent first.
    pub goals: Vec<(Goal, u32)>,
    /// The ships that carry such a module.
    pub ships: u32,
    /// Of this kind of ship, or of every kind when too few of this one carry the module.
    pub this_ship: bool,
}

impl Suggestions {
    /// "182 of 279", with the share where there are enough ships for one to mean something.
    pub fn share(&self, ships: u32) -> String {
        let share = if self.ships >= ENOUGH_SHIPS { format!(" ({:.0} %)", 100.0 * f64::from(ships) / f64::from(self.ships)) } else { String::new() };
        format!("{ships} of {}{share}", self.ships)
    }
}

/// What commanders put on a kind of module on ships fitted for `role`: from this kind of ship
/// where enough of them carry it, else from all.
pub fn suggestions(told: &ShipEngineeringResponse, role: Role, kind: &str) -> Option<Suggestions> {
    let of = |list: &[edcas_common::ship_builds::RoleTotals], this_ship: bool| {
        let module = list.iter().find(|r| r.role == role)?.modules.iter().find(|m| m.module == kind)?;
        let (blueprints, effects) = (engineering::blueprints_for(kind), engineering::experimentals_for(kind));
        let goals: Vec<(Goal, u32)> = module
            .choices
            .iter()
            .filter_map(|c| {
                let blueprint = blueprints.iter().find(|b| b.blueprint == c.blueprint)?;
                let effect = effects.iter().copied().find(|e| e.effect == c.effect);
                Some((Goal { blueprint, grade: blueprint.max_grade(), effect }, c.ships))
            })
            .collect();
        (!goals.is_empty()).then_some(Suggestions { goals, ships: module.ships, this_ship })
    };
    let own = of(&told.roles, true);
    match own {
        Some(s) if s.ships >= ENOUGH_SHIPS => Some(s),
        few => of(&told.any_ship, false).or(few),
    }
}

/// How far a module is from its goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No engineer works on this kind of module.
    NotOffered,
    /// It is plain, and nothing is chosen for it.
    Open,
    Done,
    /// None of the engineers who reach the goal is unlocked.
    Locked,
    /// This many kinds of material are short, also after every trade that helps.
    Missing(usize),
    /// Some are short, and a material trader gives all of them for others in store.
    Trade,
    Ready,
}

/// What is left to do for a goal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub materials: Vec<(String, u32)>,
    pub rolls: u32,
}

/// One module of the ship.
#[derive(Clone)]
pub struct Row<'a> {
    pub module: &'a ShipModule,
    pub section: Section,
    pub slot: String,
    pub kind: String,
    pub name: String,
    pub goal: Option<Goal>,
    pub state: State,
}

/// The rows of the ship the commander sits in, section by section. `chosen` holds the player's
/// goals by slot; a goal on the Todo list counts as chosen too.
pub fn rows<'a>(journal: &'a JournalData, chosen: &HashMap<String, Goal>, todo: &TodoList) -> Vec<Row<'a>> {
    let mut rows: Vec<Row<'a>> = journal
        .modules
        .iter()
        .filter_map(|module| {
            let (section, slot) = slot(&module.slot)?;
            let kind = engineering::module_kind(&module.item);
            let goal = chosen
                .get(&module.slot)
                .copied()
                .filter(|g| g.blueprint.module == kind)
                .or_else(|| wished(todo, journal.pilot.ship_id, module, &kind))
                .or_else(|| finished(module, &kind));
            let state = state(journal, module, &kind, goal);
            Some(Row { module, section, slot, name: names::module(&module.item), kind, goal, state })
        })
        .collect();
    // The journal lists hardpoints from huge to small and the slots by number already.
    rows.sort_by_key(|r| (r.section, CORE.iter().position(|(c, _)| *c == r.module.slot)));
    rows
}

/// The goal the Todo list holds for a module.
fn wished(todo: &TodoList, ship_id: i64, module: &ShipModule, kind: &str) -> Option<Goal> {
    let mut goal = finished(module, kind);
    let mut any = false;
    for item in todo.for_slot(ship_id, &module.slot) {
        let Some((_, code)) = item.mod_id.split_once('/').filter(|(k, _)| *k == kind) else { continue };
        if item.grade == EXPERIMENTAL {
            let Some(g) = goal.as_mut() else { continue };
            g.effect = engineering::experimentals_for(kind).into_iter().find(|e| e.effect == code);
        } else if let Some(blueprint) = engineering::blueprints_for(kind).into_iter().find(|b| b.blueprint == code) {
            let effect = goal.and_then(|g| g.effect);
            goal = Some(Goal { blueprint, grade: item.grade, effect });
        }
        any = true;
    }
    goal.filter(|_| any)
}

/// What the module has, at the highest grade commanders reached; `None` for a plain module and
/// for one with a blueprint only sold ready-made.
fn finished(module: &ShipModule, kind: &str) -> Option<Goal> {
    let e = module.engineering.as_ref()?;
    let blueprint = engineering::blueprints_for(kind).into_iter().find(|b| b.blueprint.eq_ignore_ascii_case(&e.blueprint_code))?;
    let effect = engineering::experimentals_for(kind).into_iter().find(|x| x.effect.eq_ignore_ascii_case(&e.effect_code));
    Some(Goal { blueprint, grade: blueprint.max_grade().max(e.level), effect })
}

/// How far the module is with the goal's blueprint; another one counts for nothing.
fn reached(module: &ShipModule, goal: &Goal) -> Reached {
    module
        .engineering
        .as_ref()
        .filter(|e| e.blueprint_code.eq_ignore_ascii_case(&goal.blueprint.blueprint))
        .map_or(Reached::NOTHING, |e| Reached { grade: e.level, quality: e.quality })
}

/// Whether the goal's experimental effect still has to be applied.
fn effect_open(module: &ShipModule, goal: &Goal) -> bool {
    goal.effect.is_some_and(|x| !module.engineering.as_ref().is_some_and(|e| e.effect_code.eq_ignore_ascii_case(&x.effect)))
}

/// The materials and rolls still to go.
pub fn way(module: &ShipModule, goal: &Goal) -> Way {
    let (mut materials, rolls) = goal.blueprint.way_to(reached(module, goal), goal.grade);
    if effect_open(module, goal) {
        engineering::add_cost(&mut materials, &goal.effect.expect("open means there is one").cost, 1);
    }
    Way { materials, rolls }
}

/// How many of a material the commander holds.
pub fn have(journal: &JournalData, material: &str) -> u32 {
    let lists = [&journal.materials_raw, &journal.materials_manufactured, &journal.materials_encoded];
    count(lists.into_iter().flatten(), material)
}

/// How many of a material a list holds.
pub fn count<'a>(list: impl Iterator<Item = &'a InventoryItem>, material: &str) -> u32 {
    list.filter(|i| i.name.eq_ignore_ascii_case(material)).map(|i| i.count.max(0) as u32).sum()
}

fn state(journal: &JournalData, module: &ShipModule, kind: &str, goal: Option<Goal>) -> State {
    let Some(goal) = goal else {
        // A ready-made module is as good as it gets.
        return match (&module.engineering, engineering::blueprints_for(kind).is_empty()) {
            (Some(_), _) => State::Done,
            (None, true) => State::NotOffered,
            (None, false) => State::Open,
        };
    };
    let way = way(module, &goal);
    if way.rolls == 0 && way.materials.is_empty() {
        return State::Done;
    }
    // Nobody known at all means the journal did not tell yet: then don't claim a locked door.
    if !journal.engineers.is_empty() && !who(journal, &goal).iter().any(|w| w.unlocked) {
        return State::Locked;
    }
    match way.materials.iter().filter(|(m, n)| have(journal, m) < *n).count() {
        0 => State::Ready,
        n if !trades(journal, &way.materials).complete() => State::Missing(n),
        _ => State::Trade,
    }
}

/// The trades that fill what the commander lacks of `materials`.
pub fn trades(journal: &JournalData, materials: &[(String, u32)]) -> Plan {
    material_exchange::plan(materials, &|m| have(journal, m))
}

/// An engineer who works on the goal's blueprint.
#[derive(Clone, Debug)]
pub struct Who {
    pub engineer: &'static EngineerInfo,
    pub max_grade: u8,
    /// Unlocked, and goes as far as the goal.
    pub unlocked: bool,
    /// "rank 5", "invited", "not met yet".
    pub standing: String,
    /// From where the commander is, in light years.
    pub ly: Option<f32>,
}

/// Everyone who does the goal's blueprint: first those who can do it for the commander, then those
/// who could; the nearest first.
pub fn who(journal: &JournalData, goal: &Goal) -> Vec<Who> {
    let here = journal.current_system.as_ref().and_then(|s| s.star_pos);
    let mut list: Vec<Who> = goal
        .blueprint
        .engineers
        .iter()
        .filter_map(|w| {
            let engineer = engineers().ship.iter().find(|e| e.name == w.name)?;
            let known = journal.engineers.get(&w.name);
            let open = known.is_some_and(|s| s.progress == "Unlocked");
            Some(Who {
                engineer,
                max_grade: w.max_grade,
                unlocked: open && w.max_grade >= goal.grade,
                standing: match known {
                    Some(s) if open => format!("rank {}", s.rank),
                    Some(s) if s.progress == "Known" => "known, no invitation yet".into(),
                    Some(s) => s.progress.to_lowercase(),
                    None if journal.engineers.is_empty() => "standing not known".into(),
                    None => "not met yet".into(),
                },
                ly: here.zip(engineer.pos).map(|(a, b)| a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>().sqrt()),
            })
        })
        .collect();
    list.sort_by(|a, b| {
        let reaches = |w: &Who| w.max_grade >= goal.grade;
        (b.unlocked, reaches(b)).cmp(&(a.unlocked, reaches(a))).then(a.ly.unwrap_or(f32::MAX).total_cmp(&b.ly.unwrap_or(f32::MAX)))
    });
    list
}

/// "Anaconda Mk II FE-13A", or the ship's own name with it.
pub fn ship_label(journal: &JournalData) -> String {
    let p = &journal.pilot;
    [names::ship(&p.ship_code).as_str(), p.ship_name.trim(), p.ship_ident.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

/// An engineered module in storage that would go into the same slot.
#[derive(Clone, Debug, PartialEq)]
pub struct Spare {
    pub name: String,
    /// "Increased Range G5".
    pub engineering: String,
    /// Where it lies; empty on its way.
    pub system: String,
}

/// `size5`, `medium`: what a slot goes by.
fn size(symbol: &str) -> Option<&str> {
    symbol.split('_').find(|p| {
        p.strip_prefix("size").is_some_and(|n| n.parse::<u8>().is_ok()) || matches!(*p, "tiny" | "small" | "medium" | "large" | "huge")
    })
}

/// The engineered modules in storage of the row's kind and size. A smaller one would go in too,
/// but is seldom what one wants there.
pub fn spares(journal: &JournalData, row: &Row) -> Vec<Spare> {
    let item = row.module.item.to_lowercase();
    let mut found: Vec<Spare> = journal
        .stored_modules
        .iter()
        .flatten()
        .filter(|s| engineering::module_kind(&s.item) == row.kind && size(&s.item) == size(&item))
        .filter_map(|s| {
            let (code, level, _) = s.engineering.as_ref()?;
            let known = engineering::catalogue().blueprints.iter().find(|b| b.module == row.kind && b.blueprint.eq_ignore_ascii_case(code));
            let blueprint = known.map_or_else(|| code.replace('_', " "), |b| b.name.clone());
            Some(Spare { name: names::module(&s.item), engineering: format!("{blueprint} G{level}"), system: s.system.clone() })
        })
        .collect();
    found.sort_by(|a, b| (&a.name, &a.engineering, &a.system).cmp(&(&b.name, &b.engineering, &b.system)));
    found
}

/// The Todo entries that bring a module to its goal: the blueprint's grades, the effect.
pub fn wishes(journal: &JournalData, module: &ShipModule, goal: &Goal) -> Vec<TodoItem> {
    let from = reached(module, goal);
    let entry = |code: &str, grade: u8, name: &str| TodoItem {
        mod_id: format!("{}/{code}", goal.blueprint.module),
        grade,
        mod_name: name.to_string(),
        module_type: goal.blueprint.module_name(),
        kind: ModKind::Ship,
        count: 1,
        fit: Some(Fit { ship_id: journal.pilot.ship_id, ship: ship_label(journal), slot: module.slot.clone(), grade: from.grade, quality: from.quality }),
    };
    let mut list = Vec::new();
    if way(module, &Goal { effect: None, ..*goal }).rolls > 0 {
        list.push(entry(&goal.blueprint.blueprint, goal.grade, &goal.blueprint.name));
    }
    if let Some(x) = goal.effect.filter(|_| effect_open(module, goal)) {
        list.push(entry(&x.effect, EXPERIMENTAL, &x.name));
    }
    list
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A ship with a half-done drive, a plain power plant, a done shield booster and some paint.
    pub fn ship() -> JournalData {
        let mut j = JournalData::new();
        j.process_line(r#"{"event":"Loadout","Ship":"python","ShipID":7,"ShipName":"","ShipIdent":"PY-01","Modules":[
            {"Slot":"TinyHardpoint1","Item":"hpt_shieldbooster_size0_class5","Health":1.0,"Engineering":{"Engineer":"Didi Vatermann","BlueprintName":"ShieldBooster_HeavyDuty","Level":5,"Quality":1.0}},
            {"Slot":"PaintJob","Item":"paintjob_python_black"},
            {"Slot":"PowerPlant","Item":"int_powerplant_size7_class5","Health":1.0},
            {"Slot":"Slot03_Size5","Item":"int_buggybay_size4_class2","Health":1.0},
            {"Slot":"FrameShiftDrive","Item":"int_hyperdrive_overcharge_size5_class5","Health":1.0,"Engineering":{"Engineer":"Felicity Farseer","BlueprintName":"FSD_LongRange","Level":4,"Quality":1.0,"ExperimentalEffect":"special_fsd_heavy"}}
        ]}"#.replace('\n', "").as_str());
        j.process_line(r#"{"event":"EngineerProgress","Engineers":[{"Engineer":"Felicity Farseer","Progress":"Unlocked","Rank":5},{"Engineer":"Hera Tani","Progress":"Invited"}]}"#);
        j.process_line(r#"{"event":"Materials","Raw":[{"Name":"arsenic","Count":9}],"Manufactured":[{"Name":"chemicalmanipulators","Count":4}],"Encoded":[{"Name":"dataminedwake","Count":5}]}"#);
        j
    }

    fn row<'a>(rows: &'a [Row<'a>], slot: &str) -> &'a Row<'a> {
        rows.iter().find(|r| r.module.slot == slot).unwrap()
    }

    #[test]
    fn the_rows_say_what_is_left() {
        let j = ship();
        let rows = rows(&j, &HashMap::new(), &TodoList::default());
        let order: Vec<&str> = rows.iter().map(|r| r.slot.as_str()).collect();
        assert_eq!(order, ["Power plant", "Frame shift drive", "Utility 1", "Optional 3, size 5"]);
        assert_eq!(row(&rows, "PowerPlant").state, State::Open);
        assert_eq!(row(&rows, "TinyHardpoint1").state, State::Done);
        assert_eq!(row(&rows, "Slot03_Size5").state, State::NotOffered);
        let fsd = row(&rows, "FrameShiftDrive");
        assert_eq!(fsd.goal.unwrap().label(), "Increased Range G5 + Mass Manager");
        assert_eq!(fsd.state, State::Missing(1), "4 of 5 chemical manipulators, and nothing to trade");
        assert_eq!(way(fsd.module, &fsd.goal.unwrap()).rolls, 5);
    }

    #[test]
    fn a_trade_that_fills_the_gap_shows() {
        let mut j = ship();
        j.process_line(r#"{"event":"MaterialCollected","Category":"Manufactured","Name":"pharmaceuticalisolators","Count":1}"#);
        let rows = rows(&j, &HashMap::new(), &TodoList::default());
        let fsd = row(&rows, "FrameShiftDrive");
        assert_eq!(fsd.state, State::Trade);
        let plan = trades(&j, &way(fsd.module, &fsd.goal.unwrap()).materials);
        assert_eq!((plan.trades[0].give.as_str(), plan.trades[0].given, plan.trades[0].received), ("pharmaceuticalisolators", 1, 3));
    }

    #[test]
    fn a_locked_engineer_is_told_before_the_materials() {
        let j = ship();
        let boosted = engineering::blueprints_for("int_powerplant")[0];
        let goal = Goal { blueprint: boosted, grade: 5, effect: None };
        let rows = rows(&j, &HashMap::from([("PowerPlant".to_string(), goal)]), &TodoList::default());
        assert_eq!(row(&rows, "PowerPlant").state, State::Locked);
        let who = who(&j, &goal);
        assert!(who.iter().any(|w| w.engineer.name == "Hera Tani" && w.standing == "invited" && !w.unlocked));
        assert!(who.iter().any(|w| w.engineer.name == "Felicity Farseer" && !w.unlocked), "unlocked, but stops at grade 1");
    }

    #[test]
    fn the_todo_list_remembers_the_goal() {
        let j = ship();
        let drive = j.modules.iter().find(|m| m.slot == "FrameShiftDrive").unwrap();
        let goal = Goal {
            blueprint: engineering::blueprints_for("int_hyperdrive").into_iter().find(|b| b.blueprint == "FSD_FastBoot").unwrap(),
            grade: 3,
            effect: engineering::experimentals_for("int_hyperdrive").into_iter().find(|e| e.name == "Stripped Down"),
        };
        let list = TodoList { items: wishes(&j, drive, &goal), construction_items: vec![] };
        assert_eq!(list.items.len(), 2);
        assert_eq!(list.items[0].rolls(), 6, "another blueprint starts at grade 1");
        assert_eq!(list.items[0].fit.as_ref().unwrap().ship, "Python PY-01");
        let rows = rows(&j, &HashMap::new(), &list);
        assert_eq!(row(&rows, "FrameShiftDrive").goal, Some(goal));
    }

    #[test]
    fn a_rare_ship_borrows_from_all_ships() {
        use edcas_common::ship_builds::{Choice, ModuleTotals, RoleTotals};
        let told = |ships: u32, blueprint: &str| {
            let choices = vec![Choice { blueprint: blueprint.into(), effect: "special_fsd_heavy".into(), ships: 9 }];
            let modules = vec![ModuleTotals { module: "int_hyperdrive".into(), ships, engineered: ships, choices }];
            vec![RoleTotals { role: Role::Trade, ships, modules }]
        };
        let mut answer = ShipEngineeringResponse { roles: told(40, "FSD_LongRange"), any_ship: told(900, "FSD_FastBoot"), cached_at: None };
        let s = suggestions(&answer, Role::Trade, "int_hyperdrive").unwrap();
        assert!(s.this_ship);
        assert_eq!(s.goals[0].0.label(), "Increased Range G5 + Mass Manager");
        assert_eq!(s.share(9), "9 of 40 (22 %)");
        answer.roles = told(12, "FSD_LongRange");
        let s = suggestions(&answer, Role::Trade, "int_hyperdrive").unwrap();
        assert_eq!((s.this_ship, s.ships), (false, 900));
        answer.any_ship.clear();
        assert_eq!(suggestions(&answer, Role::Trade, "int_hyperdrive").unwrap().share(9), "9 of 12");
        assert_eq!(suggestions(&answer, Role::Combat, "int_hyperdrive"), None);
    }

    #[test]
    fn engineered_modules_of_the_same_size_in_storage_are_offered() {
        let mut j = ship();
        let item = |name: &str, more: &str| format!(r#"{{"Name":"${name}_name;","StarSystem":"Sol"{more}}}"#);
        let boosted = r#","EngineerModifications":"PowerPlant_Boosted","Level":5,"Quality":1.0"#;
        let items = [item("int_powerplant_size7_class5", boosted), item("int_powerplant_size6_class5", boosted), item("int_powerplant_size7_class2", "")];
        j.process_line(&format!(r#"{{"event":"StoredModules","Items":[{}]}}"#, items.join(",")));
        let rows = rows(&j, &HashMap::new(), &TodoList::default());
        let found = spares(&j, row(&rows, "PowerPlant"));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].engineering.as_str(), found[0].system.as_str()), ("Overcharged G5", "Sol"));
        assert!(spares(&j, row(&rows, "FrameShiftDrive")).is_empty());
    }

    #[test]
    fn slots_have_names() {
        assert_eq!(slot_label("Slot05_Size5"), "Optional 5, size 5");
        assert_eq!(slot_label("HugeHardpoint1"), "Huge hardpoint 1");
        assert_eq!(slot_label("TinyHardpoint3"), "Utility 3");
        assert_eq!(slot_label("Military01"), "Military 1");
        assert!(slot("ShipCockpit").is_none() && slot("Decal1").is_none());
    }
}
