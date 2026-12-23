use serde::{Deserialize, Serialize};

use edcas_common::engineering::{add_cost, Reached};

use crate::engineering_data;
use crate::journal_reader::JournalData;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ModKind {
    Ship,
    OnFoot,
}

fn default_count() -> u32 { 1 }

/// The module of one ship an entry is for (the Ship view adds these). Such an entry holds the
/// whole way to its grade, and goes by itself once the module has it ([`TodoList::settle`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Fit {
    /// The journal's `ShipID`.
    pub ship_id: i64,
    /// "Anaconda Mk II FE-13A".
    pub ship: String,
    /// The journal's `Slot`.
    pub slot: String,
    /// What the module has of the blueprint so far, as last seen.
    pub grade: u8,
    pub quality: f32,
}

impl Fit {
    fn same_place(&self, other: &Fit) -> bool {
        self.ship_id == other.ship_id && self.slot == other.slot
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub mod_id: String,
    pub grade: u8,
    pub mod_name: String,
    pub module_type: String,
    pub kind: ModKind,
    #[serde(default = "default_count")]
    pub count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
}

impl TodoItem {
    fn modification(&self) -> Option<&'static engineering_data::Modification> {
        let all = match self.kind {
            ModKind::Ship => &engineering_data::modifications().ship,
            ModKind::OnFoot => &engineering_data::modifications().onfoot,
        };
        all.iter().find(|m| m.id == self.mod_id)
    }

    /// The grades it covers with the rolls each still takes: its own grade, or for a fitted
    /// module every grade up to it.
    fn steps(&self) -> Vec<(u8, u32)> {
        match &self.fit {
            Some(f) if self.grade != engineering_data::EXPERIMENTAL => {
                let from = Reached { grade: f.grade, quality: f.quality };
                (1..=self.grade).map(|g| (g, from.rolls_left(g))).filter(|(_, n)| *n > 0).collect()
            }
            _ => vec![(self.grade, rolls(&self.kind, self.grade) * self.count)],
        }
    }

    /// How many rolls it takes in all: a ship's grade as many as its number, everything else one.
    pub fn rolls(&self) -> u32 {
        self.steps().iter().map(|(_, n)| n).sum()
    }

    /// What it costs in all, by material.
    pub fn costs(&self) -> Vec<(String, u32)> {
        let mut list = Vec::new();
        for (grade, times) in self.steps() {
            if let Some(cost) = self.modification().and_then(|m| m.grades.get(&grade.to_string())) {
                add_cost(&mut list, cost, times);
            }
        }
        list
    }

    /// Whether both are the same wish: the same module and grade, for the same ship's slot or
    /// for none.
    fn same_as(&self, other: &TodoItem) -> bool {
        let same_fit = match (&self.fit, &other.fit) {
            (None, None) => true,
            (Some(a), Some(b)) => a.same_place(b),
            _ => false,
        };
        same_fit && self.mod_id == other.mod_id && self.grade == other.grade
    }
}

/// See [`TodoItem::rolls`].
pub fn rolls(kind: &ModKind, grade: u8) -> u32 {
    match kind {
        ModKind::Ship => edcas_common::engineering::rolls_to_finish(grade),
        ModKind::OnFoot => 1,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConstructionTodoResource {
    pub commodity_name: String,
    pub display_name: String,
    pub required_amount: i32,
    pub provided_amount: i32,
    pub payment: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConstructionTodoItem {
    pub market_id: i64,
    pub station_name: String,
    pub system_name: String,
    pub resources: Vec<ConstructionTodoResource>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TodoList {
    pub items: Vec<TodoItem>,
    #[serde(default)]
    pub construction_items: Vec<ConstructionTodoItem>,
}

impl TodoList {
    pub fn load() -> Self {
        let mut list: Self = {
            let path = Self::native_path();
            std::fs::read_to_string(&path)
                .ok()
                .and_then(|data| serde_json::from_str(&data).ok())
                .unwrap_or_default()
        };
        list.replace_old_ship_mods();
        list.sort_items();
        list
    }

    /// Points ship entries saved before client 0.43.484 at the blueprints commanders' rolls
    /// proved, with their names; two entries that became one are added up. An entry for a
    /// blueprint that never existed goes, as nobody can roll it.
    fn replace_old_ship_mods(&mut self) {
        let mut kept: Vec<TodoItem> = Vec::new();
        for mut item in std::mem::take(&mut self.items) {
            if item.kind == ModKind::Ship {
                if let Some(new_id) = engineering_data::replaced_ship_mod(&item.mod_id) {
                    let found = new_id.and_then(|id| engineering_data::modifications().ship.iter().find(|m| m.id == id));
                    let Some(m) = found else {
                        tracing::info!("todo list: {} for the {} does not exist in the game, removed", item.mod_name, item.module_type);
                        continue;
                    };
                    item.mod_id = m.id.clone();
                    item.mod_name = m.name.clone();
                    item.module_type = m.module_type.clone();
                    if m.is_experimental() {
                        item.grade = engineering_data::EXPERIMENTAL;
                        item.count = 1;
                    }
                }
            }
            match kept.iter_mut().find(|i| i.same_as(&item)) {
                Some(_) if item.grade == engineering_data::EXPERIMENTAL => {}
                Some(same) => same.count += item.count,
                None => kept.push(item),
            }
        }
        self.items = kept;
    }

    /// Alphabetic by mod name (case-insensitive), grade as a tiebreaker — keeps
    /// the Todo tab and the Engineers tab's queued list in the same order.
    fn sort_items(&mut self) {
        self.items.sort_by(|a, b| {
            a.mod_name.to_lowercase().cmp(&b.mod_name.to_lowercase()).then(a.grade.cmp(&b.grade))
        });
    }

    pub fn save(&self) {
        {
            let path = Self::native_path();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(data) = serde_json::to_string_pretty(self) {
                // Write to a temp file in the same directory, then rename atomically.
                // This ensures a crash during write never leaves a corrupt todo.json.
                if let Some(parent) = path.parent() {
                    let tmp = parent.join("todo.json.tmp");
                    if std::fs::write(&tmp, &data).is_ok() {
                        let _ = std::fs::rename(&tmp, &path);
                    }
                }
            }
        }
    }

    pub fn add(&mut self, item: TodoItem) {
        if let Some(existing) = self.items.iter_mut().find(|i| i.same_as(&item)) {
            // A module has one place for it: wishing twice changes nothing.
            existing.count += u32::from(item.fit.is_none());
        } else {
            self.items.push(item);
            self.sort_items();
        }
        self.save();
    }

    /// The entries for one slot of a ship.
    pub fn for_slot<'a>(&'a self, ship_id: i64, slot: &'a str) -> impl Iterator<Item = &'a TodoItem> {
        self.items.iter().filter(move |i| i.fit.as_ref().is_some_and(|f| f.ship_id == ship_id && f.slot == slot))
    }

    /// Puts `wishes` in the place of what the list held for that slot; none takes it off.
    pub fn set_slot(&mut self, ship_id: i64, slot: &str, wishes: Vec<TodoItem>) {
        self.items.retain(|i| !i.fit.as_ref().is_some_and(|f| f.ship_id == ship_id && f.slot == slot));
        self.items.extend(wishes);
        self.sort_items();
        self.save();
    }

    /// Follows the rolls on the ship the commander sits in: entries for its modules learn how far
    /// they are, finished ones go. Returns whether anything changed (the caller saves).
    pub fn settle(&mut self, journal: &JournalData) -> bool {
        let mut changed = false;
        self.items.retain_mut(|item| {
            let Some(fit) = item.fit.as_mut().filter(|f| f.ship_id == journal.pilot.ship_id) else { return true };
            let Some(module) = journal.modules.iter().find(|m| m.slot == fit.slot) else { return true };
            let Some((kind, code)) = item.mod_id.split_once('/') else { return true };
            // Another kind of module in the slot: the wish waits for its own to come back.
            let here = edcas_common::engineering::module_kind(&module.item) == kind;
            let fitted = module.engineering.as_ref().filter(|_| here);
            if item.grade == engineering_data::EXPERIMENTAL {
                let done = fitted.is_some_and(|e| e.effect_code.eq_ignore_ascii_case(code));
                changed |= done;
                return !done;
            }
            let reached = fitted
                .filter(|e| e.blueprint_code.eq_ignore_ascii_case(code))
                .map_or(Reached::NOTHING, |e| Reached { grade: e.level, quality: e.quality });
            changed |= (fit.grade, fit.quality) != (reached.grade, reached.quality);
            (fit.grade, fit.quality) = (reached.grade, reached.quality);
            let done = reached.done(item.grade);
            changed |= done;
            !done
        });
        changed
    }

    /// The ship upgrades whose materials were not all there `before` and are now: "Increased Range G5".
    pub fn completed(&self, before: &dyn Fn(&str) -> u32, now: &dyn Fn(&str) -> u32) -> Vec<String> {
        let all_there = |costs: &[(String, u32)], have: &dyn Fn(&str) -> u32| costs.iter().all(|(m, n)| have(m) >= *n);
        self.items
            .iter()
            .filter(|i| i.kind == ModKind::Ship)
            .filter(|i| {
                let costs = i.costs();
                all_there(&costs, now) && !all_there(&costs, before)
            })
            .map(|i| if i.grade == engineering_data::EXPERIMENTAL { i.mod_name.clone() } else { format!("{} G{}", i.mod_name, i.grade) })
            .collect()
    }

    pub fn decrement_or_remove(&mut self, idx: usize) -> bool {
        if idx >= self.items.len() { return false; }
        if self.items[idx].count > 1 {
            self.items[idx].count -= 1;
            self.save();
            false
        } else {
            self.items.remove(idx);
            self.save();
            true
        }
    }


    pub fn add_construction_item(&mut self, item: ConstructionTodoItem) {
        if !self.construction_items.iter().any(|i| i.market_id == item.market_id) {
            self.construction_items.push(item);
            self.save();
        }
    }

    pub fn remove_construction_item(&mut self, market_id: i64) {
        let before = self.construction_items.len();
        self.construction_items.retain(|i| i.market_id != market_id);
        if self.construction_items.len() != before {
            self.save();
        }
    }

    /// Update a pinned construction item's resource snapshot (e.g. after re-docking).
    pub fn update_construction_item(&mut self, item: ConstructionTodoItem) {
        if let Some(existing) = self.construction_items.iter_mut().find(|i| i.market_id == item.market_id) {
            *existing = item;
            self.save();
        }
    }

    fn native_path() -> std::path::PathBuf {
        crate::settings::config_dir().join("todo.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(mod_id: &str, grade: u8, count: u32) -> TodoItem {
        TodoItem { mod_id: mod_id.into(), grade, mod_name: "old".into(), module_type: "old".into(), kind: ModKind::Ship, count, fit: None }
    }

    #[test]
    fn an_entry_is_complete_with_its_last_material_and_only_once() {
        let mut list = TodoList::default();
        list.items.push(TodoItem { mod_name: "Increased Range".into(), ..saved("int_hyperdrive/FSD_LongRange", 1, 1) });
        list.items.push(TodoItem { kind: ModKind::OnFoot, ..saved("suit_extra_ammo", 5, 1) });
        let need = list.items[0].costs();
        assert!(!need.is_empty());
        let (none, all) = (|_: &str| 0, |m: &str| need.iter().find(|(n, _)| n == m).map_or(0, |(_, c)| *c));
        assert_eq!(list.completed(&none, &all), ["Increased Range G1"]);
        assert!(list.completed(&all, &all).is_empty(), "it was complete before");
        assert!(list.completed(&none, &none).is_empty());
    }

    #[test]
    fn saved_ship_entries_move_to_the_real_blueprints() {
        let mut list = TodoList {
            items: vec![
                saved("fsd_range", 5, 2),
                saved("bl_thermal_vent", 4, 1),
                saved("bl_thermal_vent", 5, 1),
                saved("rg_focused", 5, 1),
                saved("int_engine/Engine_Dirty", 3, 1),
            ],
            construction_items: vec![],
        };
        list.items.push(TodoItem { kind: ModKind::OnFoot, ..saved("suit_extra_ammo", 5, 1) });
        list.replace_old_ship_mods();
        let got: Vec<(&str, u8, u32)> = list.items.iter().map(|i| (i.mod_id.as_str(), i.grade, i.count)).collect();
        assert_eq!(got, [
            ("int_hyperdrive/FSD_LongRange", 5, 2),
            ("hpt_beamlaser/special_thermal_vent", 0, 1),
            ("int_engine/Engine_Dirty", 3, 1),
            ("suit_extra_ammo", 5, 1),
        ]);
        assert_eq!(list.items[0].mod_name, "Increased Range");
        assert_eq!(list.items[0].module_type, "Frame Shift Drive");
    }

    #[test]
    fn every_old_blueprint_leads_to_a_real_one() {
        for id in ["fsd_range", "fsd_boot", "dirty_engines", "clean_engines", "pp_overcharged", "pp_armoured", "pp_low_emissions",
            "sg_reinforced", "sg_thermal", "sg_kinetic", "sg_low_power", "hrp_heavy_duty", "hrp_thermal", "hrp_kinetic",
            "armour_heavy_duty", "armour_thermal", "armour_kinetic", "bl_efficient", "bl_long_range", "bl_overcharged",
            "bl_thermal_vent", "mc_overcharged", "mc_rapid_fire", "mc_long_range", "rg_long_range", "sensors_long_range",
            "sensors_wide_angle", "sb_heavy_duty", "sb_thermal", "sb_kinetic", "sb_resistance_aug", "pd_weapon_focused",
            "pd_charge_enhanced"]
        {
            let new = engineering_data::replaced_ship_mod(id).flatten().unwrap_or_else(|| panic!("{id}"));
            assert!(engineering_data::modifications().ship.iter().any(|m| m.id == new), "{id} -> {new}");
        }
    }

    fn wish(mod_id: &str, grade: u8) -> TodoItem {
        let fit = Fit { ship_id: 7, ship: "Python".into(), slot: "FrameShiftDrive".into(), grade: 0, quality: 1.0 };
        TodoItem { fit: Some(fit), ..saved(mod_id, grade, 1) }
    }

    #[test]
    fn a_fitted_modules_entry_follows_the_rolls_and_goes() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{"event":"Loadout","Ship":"python","ShipID":7,"Modules":[{"Slot":"FrameShiftDrive","Item":"int_hyperdrive_size5_class5","Health":1.0}]}"#);
        let mut list = TodoList { items: vec![wish("int_hyperdrive/FSD_LongRange", 5), wish("int_hyperdrive/special_fsd_heavy", 0)], construction_items: vec![] };
        assert!(!list.settle(&journal), "nothing rolled yet");
        assert_eq!(list.items[0].rolls(), 15);
        let roll = |level: u8, quality: f32, effect: &str| {
            format!(r#"{{"event":"EngineerCraft","Slot":"FrameShiftDrive","Module":"int_hyperdrive_size5_class5","Engineer":"Felicity Farseer","BlueprintName":"FSD_LongRange","Level":{level},"Quality":{quality}{effect}}}"#)
        };
        journal.process_line(&roll(4, 1.0, ""));
        assert!(list.settle(&journal));
        assert_eq!(list.items[0].rolls(), 5);
        assert!(list.items[0].costs().contains(&("dataminedwake".into(), 5)));
        assert!(!list.items[0].costs().iter().any(|(m, _)| m == "disruptedwakeechoes"));
        journal.process_line(&roll(5, 1.0, ""));
        assert!(list.settle(&journal));
        assert_eq!(list.items.len(), 1, "the effect is still open");
        journal.process_line(&roll(5, 1.0, r#","ExperimentalEffect":"special_fsd_heavy""#));
        assert!(list.settle(&journal));
        assert!(list.items.is_empty());
    }

    #[test]
    fn another_ship_leaves_the_entry_alone() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{"event":"Loadout","Ship":"python","ShipID":8,"Modules":[{"Slot":"FrameShiftDrive","Item":"int_hyperdrive_size5_class5","Engineering":{"BlueprintName":"FSD_LongRange","Level":5,"Quality":1.0}}]}"#);
        let mut list = TodoList { items: vec![wish("int_hyperdrive/FSD_LongRange", 5)], construction_items: vec![] };
        assert!(!list.settle(&journal));
        assert_eq!(list.items.len(), 1);
    }

    #[test]
    fn a_ship_grade_counts_its_rolls() {
        assert_eq!(saved("x", 5, 1).rolls(), 5);
        assert_eq!(saved("x", 0, 1).rolls(), 1);
        assert_eq!(TodoItem { kind: ModKind::OnFoot, ..saved("x", 5, 1) }.rolls(), 1);
    }
}
