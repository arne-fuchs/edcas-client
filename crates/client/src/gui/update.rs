//! The update's controls: one line that says where the client's own update stands
//! ([`crate::updater`]) and takes the click that moves it on. The status bar shows it small
//! on every tab, the Update page shows it with its explanation.

use eframe::egui::{self, RichText, Sense, Ui};

use super::theme;
use crate::updater::{self, Phase};

/// What a click on the control asks of the caller.
#[derive(PartialEq)]
pub(crate) enum Clicked {
    Nothing,
    /// Show the Update page: it has the text the control has no room for.
    OpenUpdate,
}

/// The control's words and what they say on hover, by the update's state. `None`: this build
/// is the newest the server has, there is nothing to show.
fn words() -> Option<(String, egui::Color32, String)> {
    let build = crate::build_info::BUILD;
    Some(match updater::phase() {
        Phase::Running => return None,
        Phase::Restart { build: new } => (
            format!("RESTART TO USE BUILD {new}"),
            theme::GREEN,
            format!("Build {new} is in place. Click: EDCAS closes and starts again as build {new}."),
        ),
        Phase::Package { build: new, command } => {
            (format!("BUILD {new} DOWNLOADED"), theme::GREEN, format!("Close EDCAS and run:\n{command}\nClick for the Update page, where this line can be read again."))
        }
        phase => {
            let new = updater::offer()?;
            if !updater::has_key() {
                ("UPDATE AVAILABLE".to_string(), theme::RED, format!("Build {new} is available at edcas.de. This build ({build}) can't update itself."))
            } else if let Phase::Failed(why) = phase {
                ("UPDATE FAILED · TRY AGAIN".to_string(), theme::RED, format!("{why}\nClick to try the update to build {new} again."))
            } else {
                (
                    format!("UPDATE TO BUILD {new}"),
                    theme::RED,
                    format!(
                        "This is build {build}; build {new} is available. Click: EDCAS downloads it from the server in Settings > edcas API, \
                         checks its signature and checksum and puts it in its own place. Nothing restarts until you say so."
                    ),
                )
            }
        }
    })
}

/// Draws the control and acts on its click: starts the update, or the restart that ends it.
pub(crate) fn control(ui: &mut Ui, api_url: &str, font: egui::FontId) -> Clicked {
    let Some((text, colour, hover)) = words() else { return Clicked::Nothing };
    let r = ui.add(egui::Label::new(RichText::new(text).color(colour).font(font)).sense(Sense::click())).on_hover_text(hover).on_hover_cursor(egui::CursorIcon::PointingHand);
    if !r.clicked() {
        return Clicked::Nothing;
    }
    match updater::phase() {
        Phase::Restart { .. } => match updater::restart() {
            Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                tracing::warn!("Updater: {e}");
                crate::activity::note("EDCAS restart", Err(&format!("{e}\nClose EDCAS and start it by hand: the new build is in place.")));
            }
        },
        Phase::Package { .. } => return Clicked::OpenUpdate,
        Phase::Running => {}
        Phase::Idle | Phase::Failed(_) => {
            if updater::has_key() {
                updater::start(api_url.to_string());
            } else if let Err(e) = opener::open(format!("{}/client", crate::download::url(api_url, "").trim_end_matches("/download/"))) {
                tracing::warn!("Couldn't open the download page: {e}");
            }
        }
    }
    Clicked::Nothing
}
