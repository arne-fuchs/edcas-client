//! The Commander tab's Ship view: every module of the ship, what engineering it has, what it
//! could get, and what is missing for it. The logic is in [`crate::ship_upgrades`].

mod gui;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use edcas_common::engineering;
use edcas_common::ship_builds::{Role, ShipEngineeringResponse};

use crate::api_client::ApiClient;
use crate::event_shim::{KeyCode, KeyEvent};
use crate::journal_reader::JournalData;
use crate::ship_upgrades::{role, rows, wishes, Goal, Row};
use crate::text::Color;
use crate::todo::TodoList;
use crate::views::ViewEvent;

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct ModulesView {
    selected: usize,
    /// The player's goals by slot, for the ship `goals_ship`; kept until EDCAS closes, and in the
    /// Todo list for good once added there.
    goals: HashMap<String, Goal>,
    goals_ship: i64,
    pub todo: TodoList,
    status: String,
    /// What the player picked the ship is for; else its modules tell ([`role`]).
    role: Option<Role>,
    /// What others have on the ship `told_ship`; `None` until the server answered.
    told: Option<ShipEngineeringResponse>,
    told_ship: String,
    told_slot: Slot<(String, ShipEngineeringResponse)>,
}

impl ModulesView {
    pub fn new() -> Self {
        Self { selected: 0, goals: HashMap::new(), goals_ship: -1, todo: TodoList::load(), status: String::new(), role: None, told: None, told_ship: String::new(), told_slot: Slot::default() }
    }

    /// Asks the server once per kind of ship what others have on it; without an answer the view
    /// works as before, only without suggestions.
    pub fn poll(&mut self, api: &ApiClient, journal: &JournalData) {
        let ship = &journal.pilot.ship_code;
        if let Some((of, told)) = self.told_slot.lock().unwrap().take() {
            if of == self.told_ship {
                self.told = Some(told);
            }
        }
        if ship.is_empty() || *ship == self.told_ship {
            return;
        }
        self.told_ship = ship.clone();
        self.told = None;
        let (slot, api_owned, ship) = (Arc::clone(&self.told_slot), api.clone(), ship.clone());
        api.spawn(async move {
            match api_owned.ship_engineering(&ship).await {
                Ok(told) => *slot.lock().unwrap() = Some((ship, told)),
                Err(e) => tracing::warn!("what others engineer on this ship: {e:#}"),
            }
        });
    }

    fn role(&self, journal: &JournalData) -> Role {
        self.role.or_else(|| role(journal)).unwrap_or(Role::Exploration)
    }

    /// The rows as they are drawn; the goals of a ship the commander left are forgotten.
    fn rows<'a>(&mut self, journal: &'a JournalData) -> Vec<Row<'a>> {
        if self.goals_ship != journal.pilot.ship_id {
            self.goals_ship = journal.pilot.ship_id;
            self.goals.clear();
            self.role = None;
        }
        let rows = rows(journal, &self.goals, &self.todo);
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        rows
    }

    pub fn handle_key(&mut self, key: &KeyEvent, journal: &JournalData) -> ViewEvent {
        let rows = self.rows(journal);
        let last = rows.len().saturating_sub(1);
        let Some(row) = rows.get(self.selected) else { return ViewEvent::None };
        match key.code {
            KeyCode::Up | KeyCode::Char('w') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('s') => self.selected = (self.selected + 1).min(last),
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(10),
            KeyCode::PageDown => self.selected = (self.selected + 10).min(last),
            KeyCode::Char('b') => {
                let all = engineering::blueprints_for(&row.kind);
                let at = row.goal.and_then(|g| all.iter().position(|b| *b == g.blueprint));
                if let Some(b) = all.get(at.map_or(0, |i| (i + 1) % all.len())) {
                    self.choose(row, Goal { blueprint: b, grade: b.max_grade(), effect: row.goal.and_then(|g| g.effect) });
                }
            }
            KeyCode::Enter => self.add(journal, row),
            KeyCode::Char('r') | KeyCode::Delete => self.remove(journal, row),
            _ => return ViewEvent::None,
        }
        ViewEvent::Consumed
    }

    fn choose(&mut self, row: &Row, goal: Goal) {
        self.status.clear();
        self.goals.insert(row.module.slot.clone(), goal);
    }

    /// Puts what the module still needs for its goal on the Todo list, in place of what the list
    /// held for its slot.
    fn add(&mut self, journal: &JournalData, row: &Row) {
        let Some(goal) = row.goal else { return };
        let wishes = wishes(journal, row.module, &goal);
        if wishes.is_empty() {
            self.status = format!("{} is done", row.name);
            return;
        }
        self.todo = TodoList::load();
        self.todo.set_slot(journal.pilot.ship_id, &row.module.slot, wishes);
        self.status = format!("{} is on your Todo list", goal.label());
    }

    fn remove(&mut self, journal: &JournalData, row: &Row) {
        if !self.on_todo(journal, row) {
            return;
        }
        // The goal stays in the view: only the list forgets it.
        if let Some(goal) = row.goal {
            self.goals.insert(row.module.slot.clone(), goal);
        }
        self.todo = TodoList::load();
        self.todo.set_slot(journal.pilot.ship_id, &row.module.slot, Vec::new());
        self.status = format!("{} is off your Todo list", row.name);
    }

    fn on_todo(&self, journal: &JournalData, row: &Row) -> bool {
        self.todo.for_slot(journal.pilot.ship_id, &row.module.slot).next().is_some()
    }
}

use edcas_common::format::group_thousands as fmt_credits;

fn condition_color(health: Option<f32>) -> Color {
    match health {
        Some(h) if h > 0.75 => Color::Green,
        Some(h) if h > 0.50 => Color::Yellow,
        Some(h) if h > 0.25 => crate::theme::accent(),
        Some(_) => Color::Red,
        None => Color::DarkGray,
    }
}
