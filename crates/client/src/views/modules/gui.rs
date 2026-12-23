//! Desktop-window drawing for [`ModulesView`]: the ship in a line, its modules as a table with
//! what each has and could get, and beside it the selected module: its values, the choices, what
//! they cost and who does them.

use eframe::egui::{self, pos2, vec2, Align, Color32, Layout, Rect, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use edcas_common::engineering;
use edcas_common::names;
use edcas_common::ship_builds::Role;

use super::{condition_color, fmt_credits, ModulesView};
use crate::gui::theme::{self, accent, accent_hi, CYAN, GREEN, GREY, RED, TEXT, TEXT_DIM, YELLOW};
use crate::gui::widgets;
use crate::journal_reader::{EngineeringData, JournalData};
use crate::ship_upgrades::{have, spares, suggestions, ship_label, trades, way, who, Goal, Row, State};
use crate::views::pilot::gui::{grade_pips, kv_grid, PURPLE};
use crate::views::{material_trades, ViewEvent};

/// Experimental-effect amber.
const EXPERIMENTAL: Color32 = Color32::from_rgb(255, 200, 80);

/// What the mouse asked for in the detail this frame.
enum Action {
    Choose(Goal),
    Add,
    Remove,
    Event(ViewEvent),
}

fn text(t: impl Into<String>, size: f32, col: Color32) -> RichText {
    RichText::new(t).font(theme::body(size)).color(col)
}

/// A row's state in words and its colour.
fn state_text(state: State) -> (String, Color32) {
    match state {
        State::NotOffered => ("—".into(), GREY),
        State::Open => ("Not engineered".into(), TEXT_DIM),
        State::Done => ("✓ Done".into(), GREEN),
        State::Locked => ("Engineer locked".into(), RED),
        State::Missing(1) => ("1 material short".into(), YELLOW),
        State::Missing(n) => (format!("{n} materials short"), YELLOW),
        State::Trade => ("Ready after trades".into(), CYAN),
        State::Ready => ("Materials ready".into(), CYAN),
    }
}

/// What the module has, by the catalogue's names: "Increased Range G5 + Mass Manager".
fn now_text(row: &Row) -> String {
    let Some(e) = &row.module.engineering else { return String::new() };
    let effect = if e.experimental.is_empty() { String::new() } else { format!(" + {}", effect_name(e)) };
    format!("{} G{}{effect}", blueprint_name(row, e), e.level)
}

fn blueprint_name(row: &Row, e: &EngineeringData) -> String {
    let known = engineering::catalogue().blueprints.iter().find(|b| b.module == row.kind && b.blueprint.eq_ignore_ascii_case(&e.blueprint_code));
    known.map_or_else(|| e.blueprint.clone(), |b| b.name.clone())
}

fn effect_name(e: &EngineeringData) -> String {
    let known = engineering::catalogue().experimentals.iter().find(|x| x.effect.eq_ignore_ascii_case(&e.effect_code));
    known.map_or_else(|| e.experimental.clone(), |x| x.name.clone())
}

impl ModulesView {
    pub fn ui(&mut self, ui: &mut Ui, journal: &JournalData) -> ViewEvent {
        // Labels must not take clicks meant for the rows they sit on.
        ui.style_mut().interaction.selectable_labels = false;
        let rows = self.rows(journal);
        if ship_line(ui, journal) {
            self.open_edsy(journal);
        }
        ui.add_space(4.0);
        let role = self.role(journal);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            label(ui, "Suggestions for");
            for r in Role::ALL {
                let tip = "What commanders have on ships fitted for this. EDCAS guesses it from your modules; click to change it";
                if widgets::tab_button(ui, r.label(), r == role, 22.0).on_hover_text(tip).clicked() {
                    self.role = Some(r);
                }
            }
        });
        ui.add_space(6.0);
        let full = ui.available_rect_before_wrap();
        let list_w = (full.width() * 0.6).floor();
        let list = Rect::from_min_size(full.min, vec2(list_w, full.height()));
        let detail = Rect::from_min_max(pos2(list.right() + 10.0, full.top()), full.max);

        let can = rows.iter().filter(|r| !engineering::blueprints_for(&r.kind).is_empty()).count();
        let has = rows.iter().filter(|r| r.module.engineering.is_some()).count();
        let caption = if self.status.is_empty() { format!("{has} of {} engineered", can.max(has)) } else { self.status.clone() };
        widgets::hud_panel_at(ui, list, "Modules", &caption, |ui| {
            if rows.is_empty() {
                widgets::empty_state(ui, "No module data yet. Set the journal folder in Settings; boarding your ship fills this.");
            } else {
                self.table(ui, &rows, role);
            }
        });
        let mut action = None;
        widgets::hud_panel_at(ui, detail, "Upgrade", "enter add to todo · b next blueprint", |ui| {
            egui::ScrollArea::vertical().id_salt("modules-detail").auto_shrink([false, false]).show(ui, |ui| match rows.get(self.selected) {
                Some(row) => action = self.detail(ui, journal, row, role),
                None => widgets::empty_state(ui, "No module selected."),
            });
        });
        if let (Some(action), Some(row)) = (action, rows.get(self.selected)) {
            match action {
                Action::Choose(goal) => self.choose(row, goal),
                Action::Add => self.add(journal, row),
                Action::Remove => self.remove(journal, row),
                Action::Event(e) => return e,
            }
        }
        ViewEvent::None
    }

    fn table(&mut self, ui: &mut Ui, rows: &[Row], role: Role) {
        let id = ui.scope_id().with("modules-prev-selected");
        let prev: Option<usize> = ui.data(|d| d.get_temp(id));
        let follow = prev != Some(self.selected);
        let mut clicked = None;
        let w = ui.available_width() - 150.0 - 24.0;
        let mut table = TableBuilder::new(ui)
            .id_salt("modules-table")
            .striped(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact((w * 0.42).max(120.0)).clip(true))
            .column(Column::remainder().at_least(100.0).clip(true))
            .column(Column::exact(150.0).clip(true))
            .auto_shrink([false, false]);
        if follow {
            table = table.scroll_to_row(self.selected, None);
        }
        table
            .header(22.0, |mut h| {
                for t in ["Module", "Now, and the goal", "Status"] {
                    h.col(|ui| {
                        widgets::th(ui, t);
                    });
                }
            })
            .body(|body| {
                body.rows(42.0, rows.len(), |mut row| {
                    let i = row.index();
                    let r = &rows[i];
                    let sel = i == self.selected;
                    row.set_selected(sel);
                    let dim = if sel { TEXT } else { TEXT_DIM };
                    let two = |ui: &mut Ui, a: RichText, b: RichText| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(3.0);
                            ui.add(egui::Label::new(a).truncate());
                            ui.add(egui::Label::new(b).truncate());
                        });
                    };
                    row.col(|ui| two(ui, text(&r.name, 15.0, TEXT), text(r.slot.clone(), 12.5, dim)));
                    row.col(|ui| {
                        let now = now_text(r);
                        // The goal is a line of its own only where it is more than what is there.
                        let goal = r.goal.filter(|_| r.state != State::Done).map(|g| format!("→ {}", g.label()));
                        let others = || {
                            let told = suggestions(self.told.as_ref()?, role, &r.kind).filter(|_| r.state == State::Open)?;
                            Some(format!("others: {}", told.goals[0].0.label()))
                        };
                        let goal = goal.or_else(others).unwrap_or_default();
                        let now = if now.is_empty() { text("plain", 15.0, if sel { TEXT } else { GREY }) } else { text(now, 15.0, if sel { TEXT } else { PURPLE }) };
                        two(ui, now, text(goal, 12.5, dim));
                    });
                    row.col(|ui| {
                        let (t, col) = state_text(r.state);
                        ui.label(text(t, 14.5, if sel { TEXT } else { col }));
                    });
                    if row.response().clicked() {
                        clicked = Some(i);
                    }
                });
            });
        if let Some(i) = clicked {
            self.selected = i;
            self.status.clear();
        }
        ui.data_mut(|d| d.insert_temp(id, self.selected));
    }

    fn detail(&self, ui: &mut Ui, journal: &JournalData, row: &Row, role: Role) -> Option<Action> {
        let mut action = None;
        let m = row.module;
        ui.label(RichText::new(&row.name).font(theme::body_semi(19.0)).color(accent_hi()));
        let mut facts = vec![row.slot.clone()];
        if m.power > 0.0 {
            facts.push(format!("{:.2} MW, priority {}", m.power, m.priority + 1));
        }
        if let Some(v) = m.value {
            facts.push(format!("{} Cr", fmt_credits(v)));
        }
        ui.add(egui::Label::new(text(facts.join(" · "), 14.0, TEXT_DIM)).wrap());
        if let Some(h) = m.health {
            ui.horizontal(|ui| {
                label(ui, "Condition");
                bar_value(ui, h, theme::hud_color(condition_color(m.health)), &format!("{:.1}%", h * 100.0));
            });
        }
        ui.add_space(8.0);

        if row.state == State::NotOffered {
            ui.add(egui::Label::new(text("No engineer works on this module.", 15.0, TEXT_DIM)).wrap());
            return None;
        }
        in_storage(ui, journal, row);
        action = self.others(ui, row, role).or(action);
        if let Some(goal) = row.goal {
            action = self.goal(ui, journal, row, &goal).or(action);
        }
        action = choices(ui, row).or(action);
        if let Some(eng) = &m.engineering {
            ui.add_space(10.0);
            engineering(ui, &blueprint_name(row, eng), eng);
        }
        action
    }

    /// Opens the ship as it is now in the browser, in EDSY.
    fn open_edsy(&mut self, journal: &JournalData) {
        let Some(build) = &journal.build else { return };
        let opened = crate::edsy::link(build).map_err(anyhow::Error::from).and_then(|link| Ok(opener::open(link)?));
        self.status = match opened {
            Ok(()) => "Opened in your browser".into(),
            Err(e) => format!("Can't open the browser: {e}"),
        };
    }

    /// What other commanders have on such a module: a few choices, never "the best".
    fn others(&self, ui: &mut Ui, row: &Row, role: Role) -> Option<Action> {
        let told = suggestions(self.told.as_ref()?, role, &row.kind)?;
        let mut action = None;
        widgets::section(ui, "What other commanders have", None);
        let ships = if told.this_ship { names::ship(&self.told_ship) } else { "ships of every kind".into() };
        let from = format!("On {ships}, fitted for {}. The rest left it plain or chose something rarer.", role.label().to_lowercase());
        ui.add(egui::Label::new(text(from, 13.0, TEXT_DIM)).wrap());
        for (goal, ships) in &told.goals {
            let on = row.goal.is_some_and(|g| g.blueprint == goal.blueprint && g.effect == goal.effect);
            let resp = widgets::selectable_row(ui, on, 24.0, |ui| {
                let col = widgets::row_text_color(on, TEXT);
                ui.label(text(goal.label(), 15.0, col));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(text(told.share(*ships), 14.0, widgets::row_text_color(on, TEXT_DIM)));
                });
            });
            let resp = resp.on_hover_text(format!("{}\nClick to make it your goal", goal.blueprint.effect()));
            if resp.clicked() && !on {
                action = Some(Action::Choose(*goal));
            }
        }
        ui.add_space(8.0);
        action
    }

    /// The goal: what it still costs, who does it, and the way onto the Todo list.
    fn goal(&self, ui: &mut Ui, journal: &JournalData, row: &Row, goal: &Goal) -> Option<Action> {
        let mut action = None;
        widgets::section(ui, "Goal", None);
        ui.add(egui::Label::new(RichText::new(goal.label()).font(theme::body_semi(17.0)).color(TEXT)).wrap());
        let effect = goal.blueprint.effect();
        if !effect.is_empty() {
            ui.add(egui::Label::new(text(effect, 14.0, TEXT_DIM)).wrap());
        }
        let way = way(row.module, goal);
        let on_todo = self.on_todo(journal, row);
        if way.rolls == 0 && way.materials.is_empty() {
            ui.label(text("✓ This module has it.", 15.0, GREEN));
            ui.add_space(8.0);
            return None;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if on_todo {
                if widgets::hud_button(ui, "Update todo").on_hover_text("Puts this goal in place of the one on the list (enter)").clicked() {
                    action = Some(Action::Add);
                }
                if widgets::hud_button(ui, "Take off todo").on_hover_text("r").clicked() {
                    action = Some(Action::Remove);
                }
            } else if widgets::hud_button(ui, "Add to todo").on_hover_text("It goes from the list by itself once the module has it (enter)").clicked() {
                action = Some(Action::Add);
            }
        });
        ui.add_space(8.0);

        let title = match way.rolls {
            0 => "Materials".to_string(),
            1 => "Materials for 1 roll".to_string(),
            n => format!("Materials for {n} rolls"),
        };
        widgets::section(ui, &title, None);
        egui::Grid::new("upgrade-materials").num_columns(2).striped(true).spacing([12.0, 4.0]).min_col_width(ui.available_width() * 0.6).show(ui, |ui| {
            for (name, need) in &way.materials {
                let have = have(journal, name);
                let col = if have >= *need { GREEN } else { YELLOW };
                ui.label(text(edcas_common::names::material(name), 15.0, TEXT));
                ui.label(RichText::new(format!("{have} / {need}")).font(theme::body_semi(15.0)).color(col));
                ui.end_row();
            }
        });
        if way.rolls > 0 {
            ui.add_space(3.0);
            ui.add(egui::Label::new(text("Counted for an engineer at rank 5; a lower rank needs more rolls.", 13.0, TEXT_DIM)).wrap());
        }
        if let Some(event) = material_trades::ui(ui, &trades(journal, &way.materials)) {
            action = Some(Action::Event(event));
        }
        ui.add_space(8.0);

        widgets::section(ui, "Who does it", None);
        for w in who(journal, goal) {
            let col = if w.unlocked { TEXT } else { TEXT_DIM };
            let ly = w.ly.map(|d| format!(" · {} ly", fmt_credits(d.round() as i64))).unwrap_or_default();
            let reach = if w.max_grade < goal.grade { format!(" · only to G{}", w.max_grade) } else { String::new() };
            let line = format!("{} · {}{reach}{ly}", w.engineer.name, w.standing);
            let tip = format!("{} / {}\n{}\nClick to copy the system's name", w.engineer.system, w.engineer.station, w.engineer.unlock);
            let resp = ui.add(egui::Label::new(text(format!("{} {line}", if w.unlocked { "✓" } else { "·" }), 15.0, col)).wrap().sense(Sense::click()));
            if resp.on_hover_text(tip).clicked() {
                ui.ctx().copy_text(w.engineer.system.clone());
            }
        }
        ui.add_space(8.0);
        action
    }
}

/// Engineered modules in storage that would go in here.
fn in_storage(ui: &mut Ui, journal: &JournalData, row: &Row) {
    let found = spares(journal, row);
    if found.is_empty() {
        return;
    }
    widgets::section(ui, "Engineered, in your storage", Some(found.len()));
    for s in &found {
        let place = if s.system.is_empty() { "on its way" } else { &s.system };
        ui.add(egui::Label::new(text(format!("{} · {}", s.name, s.engineering), 15.0, PURPLE)).wrap());
        ui.add(egui::Label::new(text(place, 13.0, TEXT_DIM)).wrap());
    }
    ui.add_space(8.0);
}

/// Every blueprint and experimental effect the module takes, and the grade to go for.
fn choices(ui: &mut Ui, row: &Row) -> Option<Action> {
    let blueprints = engineering::blueprints_for(&row.kind);
    if blueprints.is_empty() {
        return None;
    }
    let mut action = None;
    widgets::section(ui, "What it can take", Some(blueprints.len()));
    let effect = row.goal.and_then(|g| g.effect);
    for b in &blueprints {
        let on = row.goal.is_some_and(|g| g.blueprint == *b);
        let resp = widgets::selectable_row(ui, on, 24.0, |ui| {
            ui.label(text(&b.name, 15.0, widgets::row_text_color(on, TEXT)));
        });
        let what = b.effect();
        let resp = if what.is_empty() { resp } else { resp.on_hover_text(what) };
        if resp.clicked() && !on {
            action = Some(Action::Choose(Goal { blueprint: b, grade: b.max_grade(), effect }));
        }
    }
    let goal = row.goal?;
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        label(ui, "Up to grade");
        for g in 1..=goal.blueprint.max_grade() {
            if widgets::tab_button(ui, &g.to_string(), goal.grade == g, 22.0).clicked() {
                action = Some(Action::Choose(Goal { grade: g, ..goal }));
            }
        }
    });
    let effects = engineering::experimentals_for(&row.kind);
    if !effects.is_empty() {
        ui.add_space(4.0);
        label(ui, "Experimental effect");
        ui.horizontal_wrapped(|ui| {
            if widgets::tab_button(ui, "None", goal.effect.is_none(), 22.0).clicked() {
                action = Some(Action::Choose(Goal { effect: None, ..goal }));
            }
            for x in effects {
                if widgets::tab_button(ui, &x.name, goal.effect == Some(x), 22.0).clicked() {
                    action = Some(Action::Choose(Goal { effect: Some(x), ..goal }));
                }
            }
        });
    }
    action
}

/// The ship in one wrapping line: name, hull, jump range, fuel, cargo, rebuy. Returns whether
/// EDSY was asked for.
fn ship_line(ui: &mut Ui, journal: &JournalData) -> bool {
    let p = &journal.pilot;
    if p.ship_code.is_empty() {
        return false;
    }
    let mut edsy = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.label(RichText::new(ship_label(journal)).font(theme::body_semi(18.0)).color(accent_hi()));
        let mut fact = |name: &str, value: String, col: Color32| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                label(ui, name);
                ui.label(RichText::new(value).font(theme::body_semi(15.0)).color(col));
            });
        };
        if p.hull_health > 0.0 {
            let pct = (p.hull_health * 100.0) as u8;
            let col = if pct > 75 { GREEN } else if pct > 50 { YELLOW } else if pct > 25 { accent() } else { RED };
            fact("Hull", format!("{pct}%"), col);
        }
        if p.max_jump_range > 0.0 {
            fact("Max jump", format!("{:.2} ly", p.max_jump_range), GREEN);
        }
        if p.fuel_capacity > 0.0 {
            let (t, col) = match p.fuel_level {
                Some(l) => (format!("{l:.1} / {:.1} t", p.fuel_capacity), if l / p.fuel_capacity > 0.25 { TEXT } else { RED }),
                None => (format!("{:.1} t tank", p.fuel_capacity), TEXT),
            };
            fact("Fuel", t, col);
        }
        if p.cargo_capacity > 0 {
            fact("Cargo", format!("{} t", p.cargo_capacity), TEXT);
        }
        if p.unladen_mass > 0.0 {
            fact("Unladen", format!("{:.1} t", p.unladen_mass), TEXT);
        }
        if p.modules_value > 0 {
            fact("Modules", format!("{} Cr", fmt_credits(p.modules_value)), TEXT);
        }
        if p.rebuy > 0 {
            fact("Rebuy", format!("{} Cr", fmt_credits(p.rebuy)), RED);
        }
        if journal.build.is_some() {
            let tip = "Opens this ship in your browser at edsy.org, the ship planner: its modules and their engineering, not its name";
            edsy = widgets::hud_button(ui, "Open in EDSY").on_hover_text(tip).clicked();
        }
    });
    edsy
}

/// The blueprint, engineer, experimental effect and each modified stat against its original.
fn engineering(ui: &mut Ui, name: &str, eng: &EngineeringData) {
    // The journal rounds: 99 % is a finished grade.
    let part = if eng.quality < 0.99 { format!(", {:.0} % of the grade", eng.quality * 100.0) } else { String::new() };
    widgets::section(ui, "Now", None);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(format!("{name}  G{}{part}", eng.level)).font(theme::body_semi(16.0)).color(PURPLE));
        grade_pips(ui, eng.level, PURPLE);
    });
    kv_grid(ui, "modules-eng", |ui| {
        widgets::kv(ui, "Engineer", widgets::value(&eng.engineer));
        if !eng.experimental.is_empty() {
            widgets::kv(ui, "Experimental", widgets::value(effect_name(eng)).color(EXPERIMENTAL));
        }
    });
    if eng.modifiers.is_empty() {
        return;
    }
    ui.add_space(6.0);
    egui::Grid::new("modules-modifiers").num_columns(3).striped(true).spacing([12.0, 5.0]).show(ui, |ui| {
        widgets::th(ui, "Stat");
        widgets::th(ui, "Original → now");
        widgets::th(ui, "Change");
        ui.end_row();
        for m in &eng.modifiers {
            let improved = if m.less_is_good { m.value < m.original_value } else { m.value > m.original_value };
            let col = if improved { GREEN } else { RED };
            let arrow = if m.value > m.original_value { "▲" } else { "▼" };
            let pct = if m.original_value != 0.0 {
                ((m.value - m.original_value) / m.original_value.abs() * 100.0).round() as i32
            } else {
                0
            };
            ui.label(egui::RichText::new(&m.label).color(TEXT_DIM).font(theme::body(15.0)));
            ui.label(egui::RichText::new(format!("{:.2} → {:.2}", m.original_value, m.value)).color(col).font(theme::body_semi(15.0)));
            ui.label(egui::RichText::new(format!("{arrow} {pct:+}%")).color(col).font(theme::body_semi(15.0)));
            ui.end_row();
        }
    });
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(CYAN).font(theme::body(15.0)));
}

/// A bar with its reading beside it, for grid value cells.
fn bar_value(ui: &mut Ui, frac: f32, col: Color32, reading: &str) {
    ui.horizontal(|ui| {
        widgets::bar(ui, 120.0, frac, col);
        ui.label(egui::RichText::new(reading).font(theme::body_semi(15.0)).color(col));
    });
}
