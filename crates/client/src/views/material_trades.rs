//! The trades that fill a gap in ship materials, as the Ship view and the Todo list show them.

use eframe::egui::{Label, RichText, Ui};

use edcas_common::material_exchange::Plan;
use edcas_common::names::material;

use crate::gui::theme::{self, TEXT, TEXT_DIM, YELLOW};
use crate::gui::widgets;
use crate::views::ViewEvent;

/// Draws the plan; nothing when nothing is short. Returns the search a trader's button asked for.
pub fn ui(ui: &mut Ui, plan: &Plan) -> Option<ViewEvent> {
    let mut event = None;
    let line = |ui: &mut Ui, text: String, col| {
        ui.add(Label::new(RichText::new(text).font(theme::body(15.0)).color(col)).wrap());
    };
    if !plan.trades.is_empty() {
        ui.add_space(8.0);
        widgets::section(ui, "Trade at a material trader", None);
        for t in &plan.trades {
            line(ui, format!("Give {} {}, get {} {}", t.given, material(&t.give), t.received, material(&t.get)), TEXT);
        }
        ui.horizontal_wrapped(|ui| {
            for trader in plan.traders() {
                let label = format!("Nearest {} trader", trader.label().to_lowercase());
                if widgets::hud_button(ui, &label).on_hover_text("Opens Search, Services").clicked() {
                    event = Some(ViewEvent::OpenServiceSearch { service: "material-trader".into(), kind: Some(trader.code().to_string()) });
                }
            }
        });
    }
    if !plan.missing.is_empty() {
        ui.add_space(8.0);
        widgets::section(ui, "Still to collect", None);
        for (name, n) in &plan.missing {
            line(ui, format!("{n} {}", material(name)), YELLOW);
        }
        if !plan.trades.is_empty() {
            line(ui, "After the trades above.".into(), TEXT_DIM);
        }
    }
    event
}
