//! The Settings tab: its pages (sections), the grid of rows each page shows, and what a press on
//! a row does. [`SettingsView`] keeps the selection and the running jobs (shader mods, bulk
//! upload, diagnostics).
//!
//! - this file: the pages, the status cells, [`SettingsView`]'s state, keys and jobs;
//! - `settings/grid.rs`: the rows of each page (`build_grid`), the shader mods' rows;
//! - `settings/edit.rs`: editing a value and switching a toggle;
//! - `settings/gui.rs`: drawing it in the window;
//! - `settings/thanks.rs`: the names on the Thanks page.

mod edit;
mod grid;
mod gui;
mod thanks;

use crate::event_shim::{KeyCode, KeyEvent};
use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::mpsc;
use tracing::{info, warn, error};

use crate::journal_reader::{find_all_journal_files, find_latest_journal_file, start_bulk_upload, BulkUploadProgress};

use crate::settings::Settings;
use crate::settings::icons::Icon;
use crate::game_graphics;
use crate::shader_mods;
use crate::cuppy::who::Trade;
use crate::settings::game_graphics::{ColourBlindness, FadeWay, CuppyReading, CuppyTalk, GaugeLook, LifeShows, OverrideChoice, PartLook, TintMode, CUPPY_SIZE_RANGE, DUST_REACH_RANGE, FOG_DEPTH_RANGE, HUD_BRIGHTNESS_RANGE, MAX_LOOK_PERCENT};
use crate::settings::journal_reader::ActionAtShutdownSignal;
use crate::views::ViewEvent;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum SettingsSection {
    #[default]
    JournalReader,
    Appearance,
    Explorer,
    GalaxyMap,
    /// The shader mods ([`crate::shader_mods`]) and everything they draw: its pages are [`SHADER_PAGES`], each an
    /// entry under it in the sidebar and a page of its own (2026-12-29: the one long Game Graphics page was overloaded).
    ShaderMods,
    /// What makes the game run faster: one line in `dxvk.conf`, the placing of the game's threads.
    GameOptimizations,
    /// Elite's own graphics values beyond its menu: `GraphicsConfigurationOverride.xml` ([`crate::game_graphics`])
    /// and the model draw distance in `Custom.x.y.fxcfg` beside it ([`crate::draw_distance`]).
    GraphicsOverrides,
    /// The companion in the cockpit ([`crate::cuppy`]). Its values are the game graphics' (`game_graphics.cuppy`).
    Cuppy,
    Alerts,
    Icons,
    Stars,
    Planets,
    /// What EDCAS downloaded and changed by itself ([`crate::activity`]).
    Update,
    About,
    /// The people who helped EDCAS ([`thanks`]). No settings.
    Thanks,
}

impl SettingsSection {
    fn all() -> Vec<Self> {
        vec![
            SettingsSection::JournalReader,
            SettingsSection::Appearance,
            SettingsSection::Explorer,
            SettingsSection::GalaxyMap,
            SettingsSection::ShaderMods,
            SettingsSection::GameOptimizations,
            SettingsSection::GraphicsOverrides,
            SettingsSection::Cuppy,
            SettingsSection::Alerts,
            SettingsSection::Icons,
            SettingsSection::Stars,
            SettingsSection::Planets,
            SettingsSection::Update,
            SettingsSection::About,
            SettingsSection::Thanks,
        ]
    }

    fn title(&self) -> &'static str {
        match self {
            SettingsSection::JournalReader => "Journal Reader",
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Explorer => "Explorer",
            SettingsSection::GalaxyMap => "Galaxy Map",
            SettingsSection::ShaderMods => "Shader Mods",
            SettingsSection::GameOptimizations => GAME_OPTIMIZATIONS,
            SettingsSection::GraphicsOverrides => GRAPHICS_OVERRIDES,
            SettingsSection::Cuppy => "Cuppy",
            SettingsSection::Alerts => "Alerts",
            SettingsSection::Icons => "Icons",
            SettingsSection::Stars => "Stars",
            SettingsSection::Planets => "Planets",
            SettingsSection::Update => "Update",
            SettingsSection::About => "About",
            SettingsSection::Thanks => "Thanks",
        }
    }

    /// The three sections whose values are `settings.game_graphics`: they share the rows' drawing, editing and statuses.
    pub(super) fn is_graphics(self) -> bool {
        matches!(self, SettingsSection::ShaderMods | SettingsSection::GameOptimizations | SettingsSection::GraphicsOverrides)
    }
}

#[derive(Clone, PartialEq)]
enum CellType {
    /// A non-interactive group heading that starts a new "paragraph" of related settings.
    /// Navigation skips over these and they have no editable value.
    Header(&'static str),
    /// A non-interactive, non-selectable status line (message, is_warning) shown under a
    /// field to report computed/live state (e.g. how many journal files were found).
    Info(String, bool),
    Label(String),
    StringValue(String),
    BoolValue(bool),
    ToggleEnabled(bool),
    Button(&'static str),
}

pub(super) struct GridRow {
    cells: Vec<CellType>,
}

/// Computes the live "is this path right?" status shown under the Journal Directory field.
fn journal_directory_status(settings: &Settings) -> CellType {
    let dir = settings.journal_reader.journal_directory.trim();
    if dir.is_empty() {
        return CellType::Info("  (not set)".to_string(), true);
    }
    let count = find_all_journal_files(&PathBuf::from(dir)).len();
    if count == 0 {
        CellType::Info("  ⚠ 0 journal files found at this path".to_string(), true)
    } else {
        CellType::Info(format!("  ✓ {count} journal file(s) found"), false)
    }
}

/// The ground tint modes as the settings show them.
pub(crate) const TINT_MODES: [&str; 2] = ["Per planet", "Fixed colour"];

fn tint_mode_name(mode: TintMode) -> &'static str {
    match mode {
        TintMode::PerPlanet => TINT_MODES[0],
        TintMode::Fixed => TINT_MODES[1],
    }
}

/// Whether the planet ground tint can reach the game, shown under its settings.
fn ground_tint_status(settings: &Settings) -> CellType {
    use crate::ground_tint;
    match ground_tint::game_dir(settings) {
        None => CellType::Info("⚠ The game folder wasn't found next to the journal folder — set it under Shader Mods, Installation".to_string(), true),
        Some(dir) if !dir.is_dir() => CellType::Info("⚠ That folder doesn't exist".to_string(), true),
        Some(dir) if !ground_tint::installed(&dir) => CellType::Info(
            "⚠ The shader mods aren't installed in this game folder yet — Install them under Shader Mods, Installation".to_string(),
            true,
        ),
        Some(_) if settings.game_graphics.ground_tint && settings.game_graphics.ground_tint_mode == TintMode::Fixed => CellType::Info(
            "✓ Every planet's ground takes this colour, also with EDCAS closed".to_string(),
            false,
        ),
        Some(_) if settings.game_graphics.ground_tint => CellType::Info(
            "✓ The ground follows the planet you are at".to_string(),
            false,
        ),
        Some(_) => CellType::Info("Off — 3DMigoto shows the game's own ground colours".to_string(), false),
    }
}

/// The looks of a HUD gauge as the settings show them.
pub(crate) const GAUGE_LOOKS: [&str; 3] = ["Elite", "Spectrum", "Colour"];

fn gauge_look_name(look: GaugeLook) -> &'static str {
    match look {
        GaugeLook::Elite => GAUGE_LOOKS[0],
        GaugeLook::Spectrum => GAUGE_LOOKS[1],
        GaugeLook::Colour => GAUGE_LOOKS[2],
    }
}

/// The HUD gauges with a look of their own: the row's label, the label of its colour row, and
/// the gauge's name in the settings ([`crate::settings::game_graphics::HudGauges`]).
pub(crate) const GAUGE_ROWS: [(&str, &str, &str); 6] = [
    ("Fuel Bar", "  Fuel Bar Colour", "fuel"),
    ("Heat Gauge", "  Heat Gauge Colour", "heat"),
    ("Speed Gauge", "  Speed Gauge Colour", "speed"),
    ("Shield Rings", "  Shield Rings Colour", "shields"),
    ("Hull Blocks", "  Hull Blocks Colour", "hull"),
    ("Power Distributor", "  Power Distributor Colour", "distributor"),
];

/// The parts of the HUD that take the HUD's colour, each with a look of its own under HUD
/// Colour: the panels (the gauges and the side panels), the head-up lines, the radar (its disc
/// and its rings). The look's label, the label of the colour row shown with the look Colour
/// (one colour, or `first > second` for a fade), and the label of the fade's way shown with a
/// second colour, in the order of [`crate::settings::game_graphics::HudParts::list`].
pub(crate) const HUD_PART_ROWS: [(&str, &str, &str); 3] =
    [("  Panels and Gauges", "  Panels Colour", "  Panels Fade"), ("  Head-up Lines", "  Lines Colour", "  Lines Fade"), ("  Radar", "  Radar Colour", "  Radar Fade")];

/// The in-game info panel's switch ([`crate::info_panel`]).
pub(crate) const INFO_PANEL: &str = "In-game Info Panel";

/// The info panel's rows under its switch: whose colour it takes, its own colour (one, or
/// `first > second` for a fade), the fade's way, and its place across and down the picture.
pub(crate) const INFO_PANEL_ROWS: [&str; 5] = ["  Info Panel Colour", "  Info Panel Own Colour", "  Info Panel Fade", "  Info Panel Across (%)", "  Info Panel Down (%)"];

/// The info panel's parts, each a switch under its place: what it shows.
pub(crate) const INFO_PANEL_PARTS: [&str; 7] =
    ["  Show Bodies Worth Mapping", "  Show Bodies With Life Signals", "  Show Planet Facts", "  Show Planet Life", "  Show Next Fuel Star", "  Show Sample Compass", "  Show Undiscovered System"];

/// What a body with life signals shows at the lower right of its row in the info panel's
/// system list: its label, and the choices as the settings show them (the enum's order).
pub(crate) const LIFE_SHOWS_ROW: &str = "  Life Signals Show";
pub(crate) const LIFE_SHOWS: [&str; 2] = ["Distance", "Value Range"];

/// The rows of Cuppy's page ([`crate::cuppy`]): its switch, then how often it talks, its place across and down the
/// picture (only while it does not stand beside the scanner: they count only then) and its size.
pub(crate) const CUPPY: &str = "Cuppy";
pub(crate) const CUPPY_ROWS: [&str; 4] = ["How Often", "  Across (%)", "  Down (%)", "Size (%)"];

/// The row with the way to the shader mods, while Cuppy can't be drawn without something from there.
pub(crate) const CUPPY_MODS: &str = "  What It Needs";
pub(crate) const OPEN_MODS: &str = "[ Open Shader Mods ]";

/// Whether Cuppy remarks on special planets.
pub(crate) const CUPPY_PLANETS: &str = "Special Planets";

/// Whether Cuppy stands in the ship's HUD beside the scanner, and only there.
pub(crate) const CUPPY_IN_HUD: &str = "Beside the Scanner";

/// Whether Cuppy notices how the commander plays ([`crate::cuppy::play`]); under it their trade, with the choices as
/// the settings show them, and what each is.
pub(crate) const CUPPY_PLAY: &str = "How You Play";
pub(crate) const CUPPY_TRADE: &str = "  Your Trade";
pub(crate) const CUPPY_TRADES: [&str; 8] = ["As I Play", "Exploring", "Exobiology", "Trading", "Mining", "Fighting", "Hunting Thargoids", "Work on Foot"];
const CUPPY_TRADE_CHOICES: [Option<Trade>; 8] =
    [None, Some(Trade::Explorer), Some(Trade::Exobiologist), Some(Trade::Trader), Some(Trade::Miner), Some(Trade::Fighter), Some(Trade::XenoHunter), Some(Trade::Mercenary)];

/// Whether Cuppy takes the side of the commander's Power ([`crate::cuppy::side`]).
pub(crate) const CUPPY_SIDE: &str = "Your Power";

/// Whether Cuppy tells what it knows of places and things ([`crate::cuppy::lore`]).
pub(crate) const CUPPY_LORE: &str = "The Galaxy";

/// The row of what Cuppy remembers ([`crate::cuppy::memory`]), with its Forget button.
pub(crate) const CUPPY_MEMORY: &str = "Time Together";
/// The second press of Forget counts between so many seconds after the first: a double click is
/// one press, and one long ago is none.
const FORGET_AGAIN: (f32, f32) = (0.6, 15.0);

/// What Cuppy is, said at the top of its page: there it can be read also while the switch is locked.
const CUPPY_IS: &str = "Cuppy is a small companion in your cockpit. It warns you, reacts to what you do, and speaks in a bubble beside it.";

/// What a switch of Cuppy's page does, said beside it.
fn cuppy_about(label: &str) -> Option<&'static str> {
    Some(match label {
        CUPPY_PLANETS => "Speaks up when a planet you scan is a rare one",
        CUPPY_PLAY => "Picks its lines by what you do most",
        CUPPY_SIDE => "Takes the side of the Power you are pledged to",
        CUPPY_LORE => "Tells what it knows about places, stars, ships and finds",
        CUPPY_IN_HUD => "Part of the ship's HUD, across from the compass. Off: at a place you choose",
        _ => return None,
    })
}

/// How often Cuppy talks, as the settings show it, and what each choice is.
pub(crate) const CUPPY_TALKS: [&str; 4] = ["Warnings Only", "Rarely", "Sometimes", "Often"];
const CUPPY_TALK_CHOICES: [CuppyTalk; 4] = [CuppyTalk::WarningsOnly, CuppyTalk::Rarely, CuppyTalk::Sometimes, CuppyTalk::Often];

/// How long Cuppy's bubble stays ([`CuppyReading`]): the row, its choices as the settings show
/// them, and what each is.
pub(crate) const CUPPY_READING: &str = "Reading Time";
pub(crate) const CUPPY_READINGS: [&str; 3] = ["Normal", "Long", "Very Long"];
const CUPPY_READING_CHOICES: [CuppyReading; 3] = [CuppyReading::Normal, CuppyReading::Long, CuppyReading::VeryLong];

/// The switch of an info panel part by its row's label.
fn info_panel_part<'a>(parts: &'a mut crate::settings::game_graphics::PanelParts, label: &str) -> Option<&'a mut bool> {
    let i = INFO_PANEL_PARTS.iter().position(|l| *l == label)?;
    [&mut parts.mapping, &mut parts.life_signals, &mut parts.planet, &mut parts.planet_life, &mut parts.fuel_star, &mut parts.sample, &mut parts.undiscovered].into_iter().nth(i)
}

/// Whose colour the info panel takes, as the settings show it.
pub(crate) const INFO_PANEL_LOOKS: [&str; 2] = ["HUD", "Colour"];

/// The ways a part's colour fades into its second one, as the settings show them.
pub(crate) const FADE_WAYS: [&str; 2] = ["Across", "Up"];

/// A part's colour as typed: one colour, or two with `>` between them for a fade. `None` when
/// a colour is not one.
pub(crate) fn parse_fade(value: &str) -> Option<(String, String)> {
    let (first, mid, last) = parse_fade3(value)?;
    mid.is_empty().then_some((first, last))
}

/// A gauge's colour as typed: one colour, two with `>` between them for a fade, or three for a
/// fade through the middle one: the first, the middle one (empty for none) and the last (empty
/// for one colour). `None` when a colour is not one.
pub(crate) fn parse_fade3(value: &str) -> Option<(String, String, String)> {
    let mut colours: Vec<&str> = value.split('>').map(str::trim).collect();
    // "red >" is red alone: the second colour is not typed yet.
    if colours.len() == 2 && colours[1].is_empty() {
        colours.pop();
    }
    if colours.len() > 3 || colours.iter().any(|c| crate::theme::parse_rgb(c).is_none()) {
        return None;
    }
    let of = |i: usize| colours.get(i).map_or_else(String::new, |c| c.to_string());
    Some(if colours.len() == 3 { (of(0), of(1), of(2)) } else { (of(0), String::new(), of(1)) })
}

/// The looks a part of the HUD can have, as the settings show them.
pub(crate) const PART_LOOKS: [&str; 3] = ["Elite", "Turned", "Colour"];

fn part_look_name(look: PartLook) -> &'static str {
    match look {
        PartLook::Elite => PART_LOOKS[0],
        PartLook::Turned => PART_LOOKS[1],
        PartLook::Colour => PART_LOOKS[2],
    }
}

/// The holograms with a colour of their own, the ship's and the target's: the switch's label and
/// the label of its colour row.
pub(crate) const HOLOGRAM_ROWS: [(&str, &str); 2] = [("Ship Hologram Colour", "  Ship Colour"), ("Target Hologram Colour", "  Target Colour")];

/// The switch that puts the ship's kit into the ship's hologram.
pub(crate) const SHIP_KIT_LABEL: &str = "Ship Kit in Hologram";

/// The accents' rows under HUD Colour: the switch that keeps Elite's colours other than its orange,
/// the marked's colour (Elite's yellow), the active's (Elite's cyan and blue), the warnings' (Elite's red).
pub(crate) const ACCENT_LABELS: [&str; 4] = ["  Keep Elite's Accents", "  Marked Colour", "  Active Colour", "  Warning Colour"];

/// What an accent colour shows while it is Elite's own.
pub(crate) const ACCENT_ELITE: &str = "Elite";

/// How the HUD's shader copies stand, shown under the HUD's rows while one of them is on and the
/// shader mods are installed (without them the Shader Mods row says what to do).
fn hud_status(settings: &Settings) -> Option<CellType> {
    use crate::shader_mods::{self, Hud, HudWanted};
    let want = shader_mods::Wanted::of(&settings.game_graphics).hud;
    if want == HudWanted::NOTHING {
        return None;
    }
    let dir = crate::ground_tint::game_dir(settings).filter(|d| crate::ground_tint::installed(d))?;
    Some(match shader_mods::hud_state(&dir, want) {
        Hud::Done => CellType::Info("✓ Changes show while the game runs; what is switched on for the first time needs a game restart".to_string(), false),
        Hud::NeedsExport => CellType::Info(
            "Start the game and sit in a cockpit once; after the game closes, the colours show from its next start".to_string(),
            false,
        ),
        Hud::OtherMod => CellType::Info(
            "⚠ Another mod (EDHM) replaces the game's HUD shaders; EDCAS leaves its files alone, the HUD keeps that mod's colours".to_string(),
            true,
        ),
        Hud::Failed(why) => CellType::Info(format!("⚠ {why}"), true),
    })
}

/// Whether the 3DMigoto in `dir` can show pictures EDCAS repaints while the game runs
/// ([`shader_mods::live_textures`]). The look at the dll (megabytes) holds for some seconds:
/// this runs with every frame drawn.
fn live_textures(dir: &std::path::Path) -> bool {
    static READY: std::sync::Mutex<Option<(std::path::PathBuf, std::time::Instant, bool)>> = std::sync::Mutex::new(None);
    let mut cache = READY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match &*cache {
        Some((d, at, ready)) if d == dir && at.elapsed() < std::time::Duration::from_secs(5) => *ready,
        _ => {
            let ready = shader_mods::live_textures(dir);
            *cache = Some((dir.to_path_buf(), std::time::Instant::now(), ready));
            ready
        }
    }
}

/// Whether a newer 3DMigoto build has something for this player: what everybody needs, or what a part they have
/// switched on needs (the ship kit in the hologram, the black hole's star shader brought into the running game,
/// Cuppy knowing whether it is on the screen). Reads the dll (megabytes): the caller keeps the answer a while.
fn offers_new_runtime(g: &crate::settings::game_graphics::GameGraphicsSettings, dir: &std::path::Path) -> bool {
    shader_mods::runtime_outdated(dir)
        || (g.hud_ship_kit && shader_mods::lacks_ship_kit(dir))
        || (g.black_holes && shader_mods::lacks_live_shaders(dir))
        || (g.cuppy.enabled && shader_mods::lacks_sight(dir))
}

/// Why Cuppy can't be drawn in the game: nothing it runs on is there. `None` when it can.
fn cuppy_missing(settings: &Settings) -> Option<&'static str> {
    match crate::ground_tint::game_dir(settings) {
        Some(dir) if !crate::ground_tint::installed(&dir) => Some("Needs the shader mods: install them in Shader Mods, Installation"),
        Some(dir) if !live_textures(&dir) => Some("Needs the newer 3DMigoto file: close the game and press Update in Shader Mods, Installation"),
        Some(_) => None,
        None => Some("Needs the game folder: it wasn't found next to the journal folder, set it in Shader Mods, Installation"),
    }
}

/// How Cuppy stands, or what it lacks, shown under its switch.
fn cuppy_status(settings: &Settings) -> CellType {
    match cuppy_missing(settings) {
        Some(missing) => CellType::Info(format!("⚠ {missing}"), true),
        None if !settings.game_graphics.cuppy.enabled => CellType::Info("Off — nothing of it is drawn in the game".to_string(), false),
        None => CellType::Info("✓ In the cockpit. It speaks only while you can see it, and tells you later what happened meanwhile".to_string(), false),
    }
}

/// What the choice of how often it talks comes to, shown under it.
fn cuppy_talk_status(talk: CuppyTalk) -> CellType {
    CellType::Info(
        match crate::cuppy::brain::gap(talk) {
            None => "Speaks only to warn: low fuel, heat, interdictions, a broken hull. The rest shows on its face".to_string(),
            Some(g) => format!("At least {} minutes between two lines. Warnings come at once: low fuel, heat, interdictions, a broken hull", g.as_secs() / 60),
        },
        false,
    )
}

/// What Cuppy knows of the commander, `about` one of the readout's lines; it only knows while the
/// game can show it.
fn cuppy_knows(about: fn(&crate::cuppy::Readout) -> &String) -> CellType {
    CellType::Info(crate::cuppy::readout().map_or_else(|| "Cuppy tells here what it makes of your journals once it stands in the cockpit".to_string(), |r| about(&r).clone()), false)
}

/// What the in-game info panel does, shown under its switch.
fn info_panel_status(settings: &Settings) -> CellType {
    if !settings.game_graphics.info_panel {
        return CellType::Info("Off — nothing is drawn inside the game".to_string(), false);
    }
    match crate::ground_tint::game_dir(settings) {
        Some(dir) if !live_textures(&dir) => CellType::Info("⚠ Needs the newer 3DMigoto file: close the game and press Update under Shader Mods".to_string(), true),
        _ => CellType::Info("✓ Inside the game, with the cockpit's HUD: close to a planet its facts and life, else the system's bodies worth mapping and those with life signals, the next star on the route to scoop fuel at, and between a plant's samples the distance walked with a compass; off while there is nothing to show".to_string(), false),
    }
}

/// The temporal anti-aliasing's line under its switch: on, or why it stands back ([`crate::post_effects::taa_status`]).
fn taa_status(settings: &Settings) -> CellType {
    if !settings.game_graphics.post.temporal_aa {
        let (text, warn) = crate::post_effects::taa_status(false, crate::post_effects::TaaGate::NotInstalled);
        return CellType::Info(text, warn);
    }
    // The look at the dll (megabytes) holds for some seconds: this runs with every frame drawn.
    static GATE: std::sync::Mutex<Option<(std::path::PathBuf, std::time::Instant, crate::post_effects::TaaGate)>> = std::sync::Mutex::new(None);
    let gate = match crate::ground_tint::game_dir(settings) {
        Some(dir) => {
            let mut cache = GATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            match &*cache {
                Some((d, at, gate)) if *d == dir && at.elapsed() < std::time::Duration::from_secs(5) => *gate,
                _ => {
                    let gate = shader_mods::taa_gate(&dir);
                    *cache = Some((dir, std::time::Instant::now(), gate));
                    gate
                }
            }
        }
        None => crate::post_effects::TaaGate::NotInstalled,
    };
    let (text, warn) = crate::post_effects::taa_status(true, gate);
    CellType::Info(text, warn)
}

/// The line under [`SHIP_KIT_LABEL`] while it is on: what to expect, or why nothing shows
/// ([`shader_mods::ship_kit_problem`]).
fn ship_kit_status(settings: &Settings) -> CellType {
    // The look at the dll (megabytes) holds for some seconds: this runs with every frame drawn.
    static FOUND: std::sync::Mutex<Option<(std::path::PathBuf, std::time::Instant, Option<&'static str>)>> = std::sync::Mutex::new(None);
    let Some(dir) = crate::ground_tint::game_dir(settings) else {
        return CellType::Info(shader_mods::SHIP_KIT_WAITS.to_string(), false);
    };
    let mut cache = FOUND.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let problem = match &*cache {
        Some((of, at, found)) if *of == dir && at.elapsed() < std::time::Duration::from_secs(5) => *found,
        _ => {
            let found = shader_mods::ship_kit_problem(&dir);
            *cache = Some((dir, std::time::Instant::now(), found));
            found
        }
    };
    match problem {
        // On by default: no warning for who never installed the shader mods.
        Some(text) => CellType::Info(text.to_string(), text != shader_mods::SHIP_KIT_WAITS),
        None => CellType::Info("✓ The kit shows a few seconds after you sit in the cockpit, or after the switch. A ship without a kit keeps Elite's hologram".to_string(), false),
    }
}

/// What the planet clouds do, shown under their settings.
fn planet_clouds_status(settings: &Settings, now: &str) -> CellType {
    if !settings.game_graphics.planet_clouds {
        return CellType::Info("Off — 3DMigoto shows the game's own sky".to_string(), false);
    }
    if now.is_empty() {
        return CellType::Info("✓ The sky follows the planet you are at, while EDCAS runs".to_string(), false);
    }
    CellType::Info(format!("✓ {now}"), false)
}

/// What the black hole effects do, shown under their switch: why a hole has no disc, or what the lens waits for.
fn black_holes_status(settings: &Settings, now: &str) -> CellType {
    if !settings.game_graphics.black_holes {
        return CellType::Info("Off — 3DMigoto shows the game's own black holes".to_string(), false);
    }
    if now.is_empty() {
        return CellType::Info("✓ In a system with a black hole, once the game or edcas.de knows its scan: the lens to scale, a disc only where a companion star feeds one, Sagittarius A*'s faint flow".to_string(), false);
    }
    CellType::Info(format!("✓ {now}"), false)
}

/// Rank of a star class key for display ordering: the Harvard spectral sequence (O B A F G K M,
/// hot→cool), then the cool brown-dwarf classes, giants/supergiants, proto stars, Wolf-Rayet,
/// carbon, S-type, white dwarfs, compact remnants and finally non-stellar bodies. Keys not in
/// the table rank last and fall back to alphabetical order, so unknown future classes still sort
/// deterministically.
fn star_class_rank(key: &str) -> usize {
    const ORDER: &[&str] = &[
        // Main sequence, hot → cool
        "O", "B", "A", "F", "G", "K", "M",
        // Cool dwarfs
        "L", "T", "Y",
        // Giants & supergiants
        "A_BlueWhiteSuperGiant", "F_WhiteSuperGiant", "K_OrangeGiant", "M_RedGiant",
        "M_RedSuperGiant",
        // Proto stars
        "TTS", "AeBe",
        // Wolf-Rayet
        "W", "WN", "WNC", "WC", "WO",
        // Carbon stars
        "C", "CN", "CJ", "CH", "CHd", "CS",
        // S-type
        "S", "MS", "MS S",
        // White dwarfs
        "D", "DA", "DAB", "DAV", "DAZ", "DAO", "DB", "DBV", "DBZ", "DC", "DCV", "DO", "DOV",
        "DQ", "DX",
        // Compact remnants
        "N", "H", "SupermassiveBlackHole",
        // Non-stellar / exotic
        "X", "RoguePlanet", "Nebula", "StellarRemnantNebula",
    ];
    ORDER.iter().position(|&c| c == key).unwrap_or(usize::MAX)
}

/// The pages of the Shader Mods section, in the sidebar's order: each is the header that starts its rows in
/// [`SettingsView::shader_rows`] and an entry under Shader Mods in the sidebar. All but the first act only through
/// the shader mods: greyed out and locked while the mods are not in the game folder (the owner, 2026-11-19).
pub(super) const SHADER_PAGES: [&str; 9] = [INSTALLATION, "Planet Surface", CLOUDS_FOG, "Dust", "Light & Cockpit", "HUD", "Info Panel", "Anti-Aliasing", PICTURE_EFFECTS];
/// The first page: the game folder, Install, Update, Remove, the diagnostics.
pub(super) const INSTALLATION: &str = "Installation";
pub(super) const CLOUDS_FOG: &str = "Clouds & Fog";
/// The page of the picture effects on Elite's tonemapped picture ([`crate::post_effects`]) but the anti-aliasing group.
pub(super) const PICTURE_EFFECTS: &str = "Picture Effects";

pub(super) const GAME_OPTIMIZATIONS: &str = "Game Optimizations";
/// The game's own override file.
pub(super) const GRAPHICS_OVERRIDES: &str = "Graphics Overrides";
/// The group for the one DXVK setting ([`crate::dxvk_config`]).
pub(super) const DXVK_GROUP: &str = "Linux (DXVK)";

/// The rows of one page out of all of the Shader Mods section's: from the page's header to the next page's.
pub(super) fn page_rows(rows: Vec<GridRow>, page: &str) -> Vec<GridRow> {
    let is_page = |r: &GridRow, of: Option<&str>| matches!(r.cells.first(), Some(CellType::Header(t)) if of.map_or(SHADER_PAGES.contains(t), |p| *t == p));
    rows.into_iter().skip_while(|r| !is_page(r, Some(page))).enumerate().take_while(|(i, r)| *i == 0 || !is_page(r, None)).map(|(_, r)| r).collect()
}

/// Whether the shader mods are in the game folder (installed, or by another client version): the
/// pages of [`SHADER_PAGES`] after the first can be changed only then.
pub(super) fn mods_installed(settings: &Settings) -> bool {
    crate::ground_tint::game_dir(settings).filter(|d| d.is_dir()).is_some_and(|d| !matches!(shader_mods::status(&d, shader_mods::VERSION), shader_mods::Status::NotInstalled))
}

pub struct SettingsView {
    section: SettingsSection,
    /// Which of [`SHADER_PAGES`] the Shader Mods section shows.
    pub(super) page: usize,
    sidebar_focus: usize,
    row: usize,
    col: usize,
    editing: bool,
    edit_buffer: String,
    /// Validation error from the last edit attempt, or a short status message from the last
    /// button press (e.g. a precondition that wasn't met). Shown inline; cleared on the next
    /// edit/button interaction.
    feedback: Option<String>,
    focus: FocusArea,
    bulk_upload_rx: Option<mpsc::Receiver<BulkUploadProgress>>,
    bulk_upload_progress: Option<BulkUploadProgress>,
    /// What the game graphics section last found or wrote: (message, is_warning).
    graphics_status: Option<(String, bool)>,
    /// What the model draw distance in the game's Custom file last came to ([`crate::draw_distance`]):
    /// (message, is_warning).
    draw_status: Option<(String, bool)>,
    /// What `dxvk.conf` in the game folder last came to ([`crate::dxvk_config`]): (message, is_warning).
    dxvk_status: Option<(String, bool)>,
    /// What the clouds of the planet the commander is at come to, kept by the app.
    pub cloud_status: String,
    /// The weather at the commander's body ([`crate::ground_tint::GroundTint::weather_status`]); empty for none.
    pub weather_status: String,
    /// What the black hole effects do where the commander is (`GroundTint::black_hole_status`).
    pub black_hole_status: String,
    /// The shader mods job that is running (install, update, remove), what it is doing now,
    /// and how the last one ended: (message, is_warning).
    shader_rx: Option<mpsc::Receiver<shader_mods::Event>>,
    shader_step: String,
    shader_result: Option<(String, bool)>,
    /// What another installer (EDHM's) has undone in the game folder, checked at most every
    /// few seconds: the check reads the dll and `d3dx.ini`.
    damage: std::cell::RefCell<Option<(std::time::Instant, Vec<String>)>>,
    /// Whether the game folder's 3DMigoto is an older build of EDCAS's
    /// ([`shader_mods::runtime_outdated`]), looked up every few seconds as `damage` is.
    runtime_outdated: std::cell::Cell<Option<(std::time::Instant, bool)>>,
    /// The diagnostics zip being written, and the path of the last one written (for Copy Path).
    diagnostics_rx: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    diagnostics_path: Option<String>,
    clipboard: Option<arboard::Clipboard>,
    /// What Cuppy remembers, read from its file every few seconds.
    cuppy_memory: std::cell::RefCell<Option<(std::time::Instant, Option<crate::cuppy::memory::Memory>)>>,
    /// When Forget was pressed and asked whether that was meant.
    forget_asked: Option<std::time::Instant>,
}

enum FocusArea {
    Sidebar,
    Content,
}

impl SettingsView {
    pub fn new() -> Self {
        Self {
            section: SettingsSection::default(),
            page: 0,
            sidebar_focus: 0,
            row: 0,
            col: 0,
            editing: false,
            edit_buffer: String::new(),
            feedback: None,
            focus: FocusArea::Sidebar,
            bulk_upload_rx: None,
            bulk_upload_progress: None,
            graphics_status: None,
            draw_status: None,
            dxvk_status: None,
            cloud_status: String::new(),
            weather_status: String::new(),
            black_hole_status: String::new(),
            shader_rx: None,
            shader_step: String::new(),
            shader_result: None,
            damage: std::cell::RefCell::new(None),
            runtime_outdated: std::cell::Cell::new(None),
            diagnostics_rx: None,
            diagnostics_path: None,
            clipboard: None,
            cuppy_memory: std::cell::RefCell::new(None),
            forget_asked: None,
        }
    }

    /// What Cuppy remembers of the time together; `None`: nothing.
    fn cuppy_memory(&self) -> Option<crate::cuppy::memory::Memory> {
        use crate::cuppy::memory;
        let mut cache = self.cuppy_memory.borrow_mut();
        match &*cache {
            Some((at, known)) if at.elapsed() < std::time::Duration::from_secs(3) => known.clone(),
            _ => {
                let found = memory::file().and_then(|f| memory::read(&f));
                *cache = Some((std::time::Instant::now(), found.clone()));
                found
            }
        }
    }

    fn forget_armed(&self) -> bool {
        self.forget_asked.is_some_and(|t| t.elapsed().as_secs_f32() < FORGET_AGAIN.1)
    }

    /// Forget: the first press asks, the second deletes.
    fn press_forget(&mut self) {
        self.feedback = None;
        if !self.forget_armed() {
            self.forget_asked = Some(std::time::Instant::now());
            return;
        }
        if self.forget_asked.is_some_and(|t| t.elapsed().as_secs_f32() < FORGET_AGAIN.0) {
            return;
        }
        self.forget_asked = None;
        *self.cuppy_memory.get_mut() = None;
        if let Some(Err(e)) = crate::cuppy::memory::file().map(|f| crate::cuppy::memory::forget(&f)) {
            self.feedback = Some(format!("Cuppy's memory could not be deleted: {e}"));
        }
    }

    pub fn handle_key(&mut self, key: &KeyEvent, settings: &mut Settings) -> ViewEvent {
        if self.editing {
            match key.code {
                KeyCode::Enter => {
                    self.apply_edit(settings);
                    if self.feedback.is_none() {
                        self.editing = false;
                        self.edit_buffer.clear();
                        return ViewEvent::SettingsChanged;
                    }
                    // Invalid input: stay in edit mode so the user can correct it.
                }
                KeyCode::Esc => {
                    self.editing = false;
                    self.edit_buffer.clear();
                    self.feedback = None;
                }
                KeyCode::Char(c) => {
                    self.edit_buffer.push(c);
                }
                KeyCode::Backspace => {
                    self.edit_buffer.pop();
                }
                _ => {}
            }
            return ViewEvent::Consumed;
        }

        // Any navigation/action key starts fresh — stale feedback from a previous field or
        // button press shouldn't linger once the user has moved on.
        self.feedback = None;

        match key.code {
            KeyCode::Tab => {
                let sections = SettingsSection::all();
                self.sidebar_focus = (self.sidebar_focus + 1) % sections.len();
                self.section = sections[self.sidebar_focus];
                self.page = 0;
                self.reset_content_position(settings);
                return ViewEvent::Consumed;
            }
            KeyCode::Char('w') | KeyCode::Up => match self.focus {
                // The Shader Mods section's pages are stops of the sidebar between it and its neighbours.
                FocusArea::Sidebar => {
                    if self.section == SettingsSection::ShaderMods && self.page > 0 {
                        self.page -= 1;
                        self.reset_content_position(settings);
                    } else if self.sidebar_focus > 0 {
                        self.sidebar_focus -= 1;
                        self.section = SettingsSection::all()[self.sidebar_focus];
                        self.page = if self.section == SettingsSection::ShaderMods { SHADER_PAGES.len() - 1 } else { 0 };
                        self.reset_content_position(settings);
                    }
                }
                FocusArea::Content => {
                    self.move_to_prev_selectable(settings);
                }
            },
            KeyCode::Char('s') | KeyCode::Down => match self.focus {
                FocusArea::Sidebar => {
                    let section_count = SettingsSection::all().len();
                    if self.section == SettingsSection::ShaderMods && self.page + 1 < SHADER_PAGES.len() {
                        self.page += 1;
                        self.reset_content_position(settings);
                    } else if self.sidebar_focus + 1 < section_count {
                        self.sidebar_focus += 1;
                        self.section = SettingsSection::all()[self.sidebar_focus];
                        self.page = 0;
                        self.reset_content_position(settings);
                    }
                }
                FocusArea::Content => {
                    self.move_to_next_selectable(settings);
                }
            },
            KeyCode::Char('a') | KeyCode::Left => match self.focus {
                FocusArea::Sidebar => {}
                FocusArea::Content => {
                    if self.col > 0 {
                        self.col -= 1;
                    } else {
                        self.focus = FocusArea::Sidebar;
                    }
                }
            },
            KeyCode::Char('d') | KeyCode::Right => match self.focus {
                FocusArea::Sidebar => {
                    self.focus = FocusArea::Content;
                }
                FocusArea::Content => {
                    let grid = self.build_grid(settings);
                    let max_col = if self.row < grid.len() {
                        grid[self.row].cells.len()
                    } else {
                        0
                    };
                    if self.col + 1 < max_col {
                        self.col += 1;
                    }
                }
            },
            KeyCode::Char(' ') | KeyCode::Enter => {
                if matches!(self.focus, FocusArea::Content) {
                    let grid = self.build_grid(settings);
                    if self.row < grid.len() && self.col < grid[self.row].cells.len() {
                        let cell = grid[self.row].cells[self.col].clone();
                        match cell {
                            CellType::StringValue(ref s) => {
                                self.editing = true;
                                self.edit_buffer = s.clone();
                                self.feedback = None;
                            }
                            CellType::BoolValue(_) => {
                                self.toggle_bool(settings);
                                return ViewEvent::SettingsChanged;
                            }
                            CellType::ToggleEnabled(_) => {
                                self.toggle_enabled(settings);
                                return ViewEvent::SettingsChanged;
                            }
                            CellType::Button("[ Open in default app ]") => {
                                self.feedback = self.open_current_log(settings).err();
                            }
                            CellType::Button("[ Upload All Journal Logs ]") => {
                                self.feedback = self.start_bulk_upload(settings).err();
                            }
                            CellType::Button("[ Play Sample ]") => {
                                return ViewEvent::TestVoice;
                            }
                            CellType::Button("[ Install ]" | "[ Update ]") => self.start_shader_job(settings, shader_mods::Job::Install),
                            CellType::Button("[ Repair ]") => self.start_shader_job(settings, shader_mods::Job::Repair),
                            CellType::Button("[ Remove ]") => self.start_shader_job(settings, shader_mods::Job::Remove),
                            CellType::Button("[ Save Diagnostics ]") => return ViewEvent::SaveDiagnostics,
                            CellType::Button("[ Copy Path ]") => self.copy_diagnostics_path(),
                            CellType::Button("[ Copy ]") => self.copy_launch_option(),
                            CellType::Button("[ Restore Original File ]") => {
                                self.restore_graphics(settings);
                                return ViewEvent::SettingsChanged;
                            }
                            CellType::Button("[ Forget ]" | "[ Really Forget? ]") => self.press_forget(),
                            CellType::Button(OPEN_MODS) => self.open_shader_mods(settings),
                            CellType::Button(_) => {}
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }

        ViewEvent::None
    }

    pub(super) fn reset_content_position(&mut self, settings: &Settings) {
        if self.section.is_graphics() {
            self.refresh_graphics_status(settings);
            // The page opened: the game may have put its own draw distance back since.
            self.sync_draw_distance(settings);
            self.sync_dxvk(settings);
        }
        self.row = 0;
        self.col = 0;
        // The first row may be a group header; land on the first selectable row instead.
        if !self.row_selectable(self.row, settings) {
            self.move_to_next_selectable(settings);
        }
        self.clamp_col(settings);
    }

    /// A row is selectable unless its first cell is a [`CellType::Header`] (a group heading).
    fn row_selectable(&self, idx: usize, settings: &Settings) -> bool {
        let grid = self.build_grid(settings);
        if matches!(grid.get(idx).and_then(|r| r.cells.first()), Some(CellType::Header(_)) | Some(CellType::Info(_, _))) {
            return false;
        }
        // The keyboard skips what the shader mods would do while they are not installed, as the window greys it out.
        let label = match grid.get(idx).and_then(|r| r.cells.first()) {
            Some(CellType::Label(l)) => l.as_str(),
            _ => "",
        };
        !(self.needs_mods(label) && !mods_installed(settings))
    }

    /// Whether the row `label` acts only through the shader mods: every row of the Shader Mods section's pages but
    /// Installation. On Cuppy's page all do but the way to the mods and the memory, which can always be deleted.
    fn needs_mods(&self, label: &str) -> bool {
        match self.section {
            SettingsSection::ShaderMods => self.page != 0,
            SettingsSection::Cuppy => label != CUPPY_MODS && label != CUPPY_MEMORY,
            _ => false,
        }
    }

    /// Moves the cursor up to the nearest selectable row, skipping headers.
    fn move_to_prev_selectable(&mut self, settings: &Settings) {
        let mut i = self.row;
        while i > 0 {
            i -= 1;
            if self.row_selectable(i, settings) {
                self.row = i;
                self.clamp_col(settings);
                return;
            }
        }
    }

    /// Moves the cursor down to the nearest selectable row, skipping headers.
    fn move_to_next_selectable(&mut self, settings: &Settings) {
        let row_count = self.build_grid(settings).len();
        let mut i = self.row + 1;
        while i < row_count {
            if self.row_selectable(i, settings) {
                self.row = i;
                self.clamp_col(settings);
                return;
            }
            i += 1;
        }
    }

    /// Label of the row the cursor is on, if its first cell is a [`CellType::Label`]. Used by
    /// the edit/toggle handlers so they key off the setting's name rather than a row index
    /// (which shifts when rows are regrouped or headers are inserted).
    fn row_label(&self, settings: &Settings) -> Option<String> {
        let grid = self.build_grid(settings);
        match grid.get(self.row).and_then(|r| r.cells.first()) {
            Some(CellType::Label(s)) => Some(s.clone()),
            _ => None,
        }
    }

    fn clamp_col(&mut self, settings: &Settings) {
        let grid = self.build_grid(settings);
        if self.row < grid.len() {
            let max_col = grid[self.row].cells.len();
            if self.col >= max_col {
                self.col = max_col.saturating_sub(1);
            }
        }
    }

    fn is_icon_section(&self) -> bool {
        matches!(
            self.section,
            SettingsSection::Icons | SettingsSection::Stars | SettingsSection::Planets
        )
    }

    fn get_icon_keys(&self, settings: &Settings) -> Vec<String> {
        let icons: &HashMap<String, Icon> = match self.section {
            SettingsSection::Icons => &settings.icons,
            SettingsSection::Stars => &settings.stars,
            SettingsSection::Planets => &settings.planets,
            _ => &settings.icons,
        };
        let mut keys: Vec<String> = icons.keys().cloned().collect();
        if self.section == SettingsSection::Stars {
            // Order by the Harvard spectral sequence rather than alphabetically, with the key
            // name as a stable tie-breaker for any classes sharing a rank.
            keys.sort_by(|a, b| {
                star_class_rank(a)
                    .cmp(&star_class_rank(b))
                    .then_with(|| a.cmp(b))
            });
        } else {
            keys.sort();
        }
        keys
    }

    fn show(&mut self, section: SettingsSection) {
        self.section = section;
        self.page = 0;
        self.sidebar_focus = SettingsSection::all().iter().position(|s| *s == section).unwrap_or(0);
    }

    /// Shows the Shader Mods section at its Installation page.
    fn open_shader_mods(&mut self, settings: &Settings) {
        self.show(SettingsSection::ShaderMods);
        self.reset_content_position(settings);
    }

    /// Shows the Update page.
    pub fn open_update(&mut self) {
        self.show(SettingsSection::Update);
    }

    /// Starts install/update/remove on a thread of its own; [`Self::poll_shader_mods`] picks up the end.
    fn start_shader_job(&mut self, settings: &Settings, job: shader_mods::Job) {
        if self.shader_rx.is_some() {
            return;
        }
        let Some(dir) = crate::ground_tint::game_dir(settings) else {
            self.feedback = Some("The game folder wasn't found: set Game Folder above".to_string());
            return;
        };
        info!("Shader mods: {job:?} in {}", dir.display());
        self.shader_result = None;
        self.shader_step = "Working…".to_string();
        self.shader_rx = Some(shader_mods::start(job, dir, settings.api_url.clone(), shader_mods::Wanted::of(&settings.game_graphics)));
    }

    /// Starts the diagnostics zip on a thread of its own; [`Self::poll_shader_mods`] picks up the end.
    pub fn start_diagnostics(&mut self, settings: &Settings, live: crate::diagnostics::Live) {
        if self.diagnostics_rx.is_some() {
            return;
        }
        info!("Diagnostics: writing the zip");
        self.shader_result = None;
        self.shader_step = "Collecting diagnostics…".to_string();
        self.diagnostics_rx = Some(crate::diagnostics::start(settings, live));
    }

    /// Takes in what the running shader mods job and the diagnostics zip reported.
    pub fn poll_shader_mods(&mut self) {
        if let Some(rx) = &self.diagnostics_rx {
            if let Ok(result) = rx.try_recv() {
                self.shader_result = Some(match result {
                    Ok(path) => {
                        let path = path.display().to_string();
                        self.diagnostics_path = Some(path.clone());
                        (format!("Diagnostics saved: {path}\nSend this file with your bug report; Copy Path puts its location on the clipboard."), false)
                    }
                    Err(e) => (format!("⚠ Diagnostics failed: {e}"), true),
                });
                self.diagnostics_rx = None;
            }
        }
        let Some(rx) = &self.shader_rx else { return };
        let mut done = None;
        while let Ok(event) = rx.try_recv() {
            match event {
                shader_mods::Event::Step(s) => self.shader_step = format!("{s}…"),
                shader_mods::Event::Done(r) => done = Some(r),
            }
        }
        if let Some(result) = done {
            self.shader_result = Some(match result {
                Ok(message) => (message, false),
                Err(e) => {
                    let mut chars = e.chars();
                    let first = chars.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
                    (format!("⚠ {first}{}", chars.as_str()), true)
                }
            });
            self.shader_rx = None;
            // The folder is as the job left it: check it afresh, not by a result from before or during it.
            *self.damage.borrow_mut() = None;
            self.runtime_outdated.set(None);
        }
    }

    /// Puts the saved diagnostics zip's path on the clipboard.
    fn copy_diagnostics_path(&mut self) {
        let Some(path) = self.diagnostics_path.clone() else { return };
        let copied = self.copy_text(&path);
        self.shader_result = Some(if copied {
            (format!("Path copied: {path}"), false)
        } else {
            (format!("⚠ The clipboard isn't available: the zip is at {path}"), true)
        });
    }

    fn copy_text(&mut self, text: &str) -> bool {
        // Created on first use and kept: on X11/Wayland the clipboard is served by this
        // object's thread, so dropping it takes the text with it.
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard.as_mut().is_some_and(|c| c.set_text(text).is_ok())
    }

    /// Puts the Steam launch option on the clipboard.
    fn copy_launch_option(&mut self) {
        let copied = self.copy_text(shader_mods::STEAM_LAUNCH_OPTION);
        self.shader_result = Some(if copied {
            ("Launch option copied".to_string(), false)
        } else {
            ("⚠ The clipboard isn't available: copy the launch option from the line below".to_string(), true)
        });
    }

    fn start_bulk_upload(&mut self, settings: &Settings) -> Result<(), String> {
        let Some(api_url) = settings.edcas_api_url() else {
            warn!("edcas API upload disabled or URL not configured — cannot upload journal history");
            return Err("edcas API upload is disabled — enable it above first".to_string());
        };
        let dir = settings.journal_reader.journal_directory.trim().to_string();
        if dir.is_empty() {
            warn!("Journal directory not configured");
            return Err("No journal directory configured — set one above first".to_string());
        }
        info!("Starting bulk journal upload from: {}", dir);
        let rx = start_bulk_upload(PathBuf::from(dir), api_url);
        self.bulk_upload_rx = Some(rx);
        self.bulk_upload_progress = None;
        Ok(())
    }

    pub fn poll_bulk_upload(&mut self) {
        if let Some(ref rx) = self.bulk_upload_rx {
            // Drain all pending updates, keeping the last one.
            let mut last = None;
            while let Ok(p) = rx.try_recv() {
                last = Some(p);
            }
            if let Some(p) = last {
                let done = p.done || p.error.is_some();
                self.bulk_upload_progress = Some(p);
                if done {
                    self.bulk_upload_rx = None;
                }
            }
        }
    }

    fn open_current_log(&self, settings: &Settings) -> Result<(), String> {
        let dir = &settings.journal_reader.journal_directory;
        if dir.is_empty() {
            warn!("Journal directory not configured");
            return Err("No journal directory configured — set one above first".to_string());
        }
        match find_latest_journal_file(&PathBuf::from(dir)) {
            Some(path) => {
                info!("Opening log file: {}", path.display());
                if let Err(e) = opener::open(&path) {
                    error!("Failed to open log file: {}", e);
                    return Err(format!("Failed to open log file: {e}"));
                }
                Ok(())
            }
            None => {
                warn!("No journal log file found in: {}", dir);
                Err(format!("No journal log file found in: {dir}"))
            }
        }
    }

    /// Writes the overrides into the game's file when EDCAS manages it, and says how that
    /// went.
    fn sync_graphics(&mut self, settings: &Settings) {
        if !settings.game_graphics.manage {
            self.refresh_graphics_status(settings);
            return;
        }
        let Some(dir) = game_graphics::graphics_dir(settings) else {
            self.refresh_graphics_status(settings);
            return;
        };
        self.graphics_status = Some(match game_graphics::write(&settings.game_graphics, &dir) {
            Ok(w) => {
                info!("Wrote {} game graphics override(s) to {}", w.ours, w.path.display());
                let others = match w.others {
                    0 => String::new(),
                    1 => " · 1 other value kept".to_string(),
                    n => format!(" · {n} other values kept"),
                };
                (format!("✓ {} override(s) written{others} — restart the game to see them", w.ours), false)
            }
            Err(e) => {
                warn!("Game graphics: {e}");
                (e, true)
            }
        });
    }

    /// Where the game's file is, without writing it.
    fn refresh_graphics_status(&mut self, settings: &Settings) {
        let g = &settings.game_graphics;
        self.graphics_status = Some(match game_graphics::graphics_dir(settings) {
            // The folder is in the field above, so the status names only the file.
            Some(dir) if dir.is_dir() => {
                let file = game_graphics::FILE_NAME;
                let what = if dir.join(file).exists() { file.to_string() } else { format!("{file} (not there yet)") };
                if g.manage {
                    (format!("✓ EDCAS manages {what}"), false)
                } else {
                    (format!("Off — EDCAS leaves {what} as it is"), false)
                }
            }
            Some(_) => ("⚠ That folder doesn't exist".to_string(), true),
            None => ("⚠ The game's Options/Graphics folder wasn't found next to the journal folder — set it above".to_string(), true),
        });
    }

    /// Brings `dxvk.conf` in the game folder to the player's choice (EDCAS's line in it, or out of it)
    /// and says what the file holds.
    pub(super) fn sync_dxvk(&mut self, settings: &Settings) {
        let on = settings.game_graphics.dxvk_cached_buffers;
        let Some(dir) = crate::ground_tint::game_dir(settings) else {
            self.dxvk_status = Some(if on {
                ("⚠ The game folder wasn't found — set Game Folder under Shader Mods".to_string(), true)
            } else {
                crate::dxvk_config::Outcome::Off.message()
            });
            return;
        };
        self.dxvk_status = Some(match crate::dxvk_config::sync(&dir, on) {
            Ok(o) => {
                if o.changed() {
                    info!("DXVK setting: {}", o.message().0);
                }
                o.message()
            }
            Err(e) => {
                warn!("DXVK setting: {e}");
                (format!("⚠ {e}"), true)
            }
        });
    }

    /// Brings the model draw distance in the game's Custom file to the player's choice when the game
    /// is closed (the original value back when it is off), and says what the file holds or why it
    /// waits.
    pub(super) fn sync_draw_distance(&mut self, settings: &Settings) {
        let Some(dir) = game_graphics::graphics_dir(settings) else {
            self.draw_status = Some(("⚠ The game's Options/Graphics folder wasn't found next to the journal folder — set Graphics Folder above".to_string(), true));
            return;
        };
        let result = crate::draw_distance::wanted(&settings.game_graphics).and_then(|want| crate::draw_distance::sync(&dir, want.as_deref(), crate::draw_distance::game_running()));
        self.draw_status = Some(match result {
            Ok(o) => {
                if o.changed() {
                    info!("Draw distance: {}", o.message().0);
                }
                o.message()
            }
            Err(e) => {
                warn!("Draw distance: {e}");
                (format!("⚠ {e}"), true)
            }
        });
    }

    /// Puts the game's file back as it was and stops managing it; the choices stay, so
    /// turning management on again brings them back.
    fn restore_graphics(&mut self, settings: &mut Settings) {
        let Some(dir) = game_graphics::graphics_dir(settings) else {
            self.feedback = Some("The game's Options/Graphics folder wasn't found".to_string());
            return;
        };
        match game_graphics::restore(&settings.game_graphics, &dir) {
            Ok(msg) => {
                info!("Game graphics: {msg}");
                settings.game_graphics.manage = false;
                self.graphics_status = Some((format!("✓ {msg}"), false));
            }
            Err(e) => {
                warn!("Game graphics: {e}");
                self.feedback = Some(e);
            }
        }
    }

    fn toggle_enabled(&self, settings: &mut Settings) {
        let icon_keys = self.get_icon_keys(settings);
        if let Some(key) = icon_keys.get(self.row) {
            let icon = match self.section {
                SettingsSection::Icons => settings.icons.get_mut(key),
                SettingsSection::Stars => settings.stars.get_mut(key),
                SettingsSection::Planets => settings.planets.get_mut(key),
                _ => None,
            };
            if let Some(icon) = icon {
                icon.enabled = !icon.enabled;
                info!("Toggled icon '{}' enabled: {}", key, icon.enabled);
            }
        }
    }

    pub fn save_settings(&self, settings: &Settings) {
        {
            let json = serde_json::to_string_pretty(settings).expect("Failed to serialize settings");
            let settings_path = crate::settings::config_dir().join("settings.json");

            if let Some(parent) = settings_path.parent() {
                let _ = std::fs::create_dir_all(parent);
                let tmp = parent.join("settings.json.tmp");
                if std::fs::write(&tmp, &json).is_ok() {
                    match std::fs::rename(&tmp, &settings_path) {
                        Ok(_) => tracing::info!("Settings saved to {}", settings_path.display()),
                        Err(e) => tracing::error!("Failed to save settings to {}: {}", settings_path.display(), e),
                    }
                } else {
                    tracing::error!("Failed to write settings tmp file");
                }
            }
        }
    }
}

#[cfg(test)]
mod thanks_tests {
    use super::*;

    fn key(view: &mut SettingsView, settings: &mut Settings, code: KeyCode) -> ViewEvent {
        view.handle_key(&KeyEvent::from(code), settings)
    }

    // The Thanks page holds no settings: the keys move over it as over About.
    #[test]
    fn the_keys_reach_and_leave_the_thanks_page() {
        let mut settings = Settings::template_defaults();
        let mut view = SettingsView::new();
        let sections = SettingsSection::all();
        assert_eq!(sections.last().copied(), Some(SettingsSection::Thanks), "after the existing ones");
        while view.section != SettingsSection::Thanks {
            key(&mut view, &mut settings, KeyCode::Tab);
        }
        assert_eq!(view.sidebar_focus, sections.len() - 1);
        // Into the page and around in it: nothing to select, nothing changes.
        for code in [KeyCode::Char('d'), KeyCode::Char('s'), KeyCode::Char('w'), KeyCode::Enter, KeyCode::Char(' '), KeyCode::Char('d')] {
            assert!(matches!(key(&mut view, &mut settings, code), ViewEvent::None | ViewEvent::Consumed));
        }
        assert!(matches!(view.focus, FocusArea::Content));
        assert!(view.build_grid(&settings).is_empty());
        key(&mut view, &mut settings, KeyCode::Char('a'));
        assert!(matches!(view.focus, FocusArea::Sidebar));
        key(&mut view, &mut settings, KeyCode::Char('s'));
        assert_eq!(view.section, SettingsSection::Thanks, "the last section");
        key(&mut view, &mut settings, KeyCode::Tab);
        assert_eq!(view.section, sections[0], "tab goes round");
        key(&mut view, &mut settings, KeyCode::Char('w'));
        assert_eq!(view.section, sections[0]);
    }

    #[test]
    fn the_names_are_in_alphabetical_order_and_none_twice() {
        assert!(thanks::THANKED.windows(2).all(|w| w[0].to_lowercase() < w[1].to_lowercase()));
    }
}

#[cfg(test)]
mod cuppy_tests {
    use super::*;

    impl SettingsView {
        fn new_at_cuppy() -> SettingsView {
            let mut view = SettingsView::new();
            view.section = SettingsSection::Cuppy;
            view
        }
    }

    /// A view with the cursor on the row `label` of Cuppy's page.
    fn at(settings: &Settings, label: &str) -> SettingsView {
        let mut view = SettingsView::new_at_cuppy();
        view.row = row_of(&view, settings, label).unwrap_or_else(|| panic!("no row {label}"));
        view.col = 1;
        view
    }

    fn row_of(view: &SettingsView, settings: &Settings, label: &str) -> Option<usize> {
        view.build_grid(settings).iter().position(|r| matches!(r.cells.first(), Some(CellType::Label(l)) if l == label))
    }

    /// The status line under Cuppy's switch, and whether it warns.
    fn status(settings: &Settings) -> (String, bool) {
        match cuppy_status(settings) {
            CellType::Info(text, warns) => (text, warns),
            _ => panic!("no status line"),
        }
    }

    #[test]
    fn cuppy_is_switched_on_only_with_the_dll_that_can_show_it() {
        let game = std::env::temp_dir().join(format!("edcas-cuppy-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        std::fs::create_dir_all(game.join("ShaderFixes")).unwrap();
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = game.display().to_string();
        let press = |settings: &mut Settings| {
            let mut view = at(settings, CUPPY);
            view.toggle_bool(settings);
            view.feedback
        };

        assert!(press(&mut settings).is_some_and(|why| why.contains("shader mods")), "nothing installed");
        std::fs::write(game.join("ShaderFixes/edcas.ini"), "").unwrap();
        std::fs::write(game.join("d3d11.dll"), b"MZ an older build params_file=%S").unwrap();
        assert!(press(&mut settings).is_some_and(|why| why.contains("Update")), "no live textures");
        assert!(!settings.game_graphics.cuppy.enabled, "stays off");
        let (text, warns) = status(&settings);
        assert!(warns && text.contains("newer 3DMigoto"), "said under the switch: {text}");
        assert!(row_of(&at(&settings, CUPPY), &settings, CUPPY_ROWS[0]).is_none(), "its rows show only while it is on");

        // Another folder, as the look at the first one's dll holds for some seconds.
        let ready = game.join("ready");
        std::fs::create_dir_all(ready.join("ShaderFixes")).unwrap();
        std::fs::write(ready.join("ShaderFixes/edcas.ini"), "").unwrap();
        let live: Vec<u8> = b"MZ params_file=%S".iter().copied().chain("live_file".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        std::fs::write(ready.join("d3d11.dll"), live).unwrap();
        settings.game_graphics.game_folder = ready.display().to_string();
        assert_eq!(press(&mut settings), None);
        assert!(settings.game_graphics.cuppy.enabled);
        assert!(!status(&settings).1);

        // Switching off needs nothing.
        settings.game_graphics.game_folder = game.display().to_string();
        assert_eq!(press(&mut settings), None);
        assert!(!settings.game_graphics.cuppy.enabled);
        std::fs::remove_dir_all(&game).unwrap();
    }

    #[test]
    fn the_remarks_on_special_planets_have_a_switch_while_cuppy_is_on() {
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        let old: crate::settings::game_graphics::CuppySettings = serde_json::from_str(r#"{ "enabled": true, "talk": "often" }"#).unwrap();
        assert!(old.special_planets, "a settings file from before has them on");
        assert!(row_of(&at(&settings, CUPPY), &settings, CUPPY_PLANETS).is_none(), "hidden while Cuppy is off");
        settings.game_graphics.cuppy = old;
        for on in [false, true] {
            at(&settings, CUPPY_PLANETS).toggle_bool(&mut settings);
            assert_eq!(settings.game_graphics.cuppy.special_planets, on);
        }
    }

    #[test]
    fn cuppy_has_a_page_of_its_own_and_none_of_its_rows_are_among_the_graphics() {
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        settings.game_graphics.cuppy.enabled = true;
        let labels = |section: SettingsSection, settings: &Settings| {
            let mut view = SettingsView::new();
            view.section = section;
            let rows = if section == SettingsSection::ShaderMods { view.shader_rows(settings) } else { view.build_grid(settings) };
            rows.into_iter().filter_map(|r| if let Some(CellType::Label(l)) = r.cells.into_iter().next() { Some(l) } else { None }).collect::<Vec<_>>()
        };
        let own = labels(SettingsSection::Cuppy, &settings);
        let graphics = labels(SettingsSection::ShaderMods, &settings);
        assert!(own.iter().all(|l| !graphics.contains(l)), "{own:?}");
        assert!(!graphics.iter().any(|l| l.contains("Cuppy")));
        // Its place counts only while it does not stand beside the scanner.
        let place = |own: &[String]| CUPPY_ROWS[1..3].iter().filter(|r| own.iter().any(|l| l == *r)).count();
        assert_eq!(place(&own), 0);
        settings.game_graphics.cuppy.in_hud = false;
        assert_eq!(place(&labels(SettingsSection::Cuppy, &settings)), 2);
    }

    #[test]
    fn without_the_mods_the_page_leads_to_them() {
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        let mut view = SettingsView::new_at_cuppy();
        view.reset_content_position(&settings);
        assert_eq!(view.row_label(&settings).as_deref(), Some(CUPPY_MODS), "the switch is locked, the way to the mods is not");
        view.focus = FocusArea::Content;
        view.col = 1;
        view.handle_key(&KeyEvent::from(KeyCode::Char(' ')), &mut settings);
        assert!(view.section == SettingsSection::ShaderMods && view.page == 0);
        assert_eq!(SettingsSection::all()[view.sidebar_focus], SettingsSection::ShaderMods);
    }

    #[test]
    fn cuppy_stands_in_the_ships_hud_unless_switched_off() {
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        let old: crate::settings::game_graphics::CuppySettings = serde_json::from_str(r#"{ "enabled": true, "talk": "often" }"#).unwrap();
        assert!(old.in_hud, "a settings file from before has it in the HUD");
        assert!(row_of(&at(&settings, CUPPY), &settings, CUPPY_IN_HUD).is_none(), "hidden while Cuppy is off");
        settings.game_graphics.cuppy = old;
        for on in [false, true] {
            at(&settings, CUPPY_IN_HUD).toggle_bool(&mut settings);
            assert_eq!(settings.game_graphics.cuppy.in_hud, on);
            let look = crate::cuppy::CuppyLook::of(&settings.game_graphics);
            assert!(look.assignments().contains(&("y624", u8::from(on).to_string())));
        }
    }

    #[test]
    fn how_you_play_has_a_switch_a_trade_by_hand_and_a_line_that_says_what_cuppy_thinks() {
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        let old: crate::settings::game_graphics::CuppySettings = serde_json::from_str(r#"{ "enabled": true, "talk": "often" }"#).unwrap();
        assert!(old.play && old.trade.is_none(), "a settings file from before has it on, as they play");
        assert!(row_of(&at(&settings, CUPPY), &settings, CUPPY_PLAY).is_none(), "hidden while Cuppy is off");
        settings.game_graphics.cuppy = old;
        let view = at(&settings, CUPPY_TRADE);
        assert!(matches!(&view.build_grid(&settings)[view.row + 1].cells[0], CellType::Info(words, false) if words.contains("your journals")));
        at(&settings, CUPPY_PLAY).toggle_bool(&mut settings);
        assert!(!settings.game_graphics.cuppy.play);
        assert!(row_of(&view, &settings, CUPPY_TRADE).is_none(), "nothing to set while it doesn't notice");
        at(&settings, CUPPY_PLAY).toggle_bool(&mut settings);
        assert!(settings.game_graphics.cuppy.play);
        // The side of their Power, with what Cuppy knows of it under the switch.
        let view = at(&settings, CUPPY_SIDE);
        assert!(settings.game_graphics.cuppy.side && matches!(&view.build_grid(&settings)[view.row + 1].cells[0], CellType::Info(..)));
        at(&settings, CUPPY_SIDE).toggle_bool(&mut settings);
        assert!(!settings.game_graphics.cuppy.side);
        assert!(!matches!(&view.build_grid(&settings)[view.row + 1].cells[0], CellType::Info(..)));
        // And what it tells of the galaxy.
        let view = at(&settings, CUPPY_LORE);
        assert!(settings.game_graphics.cuppy.lore && matches!(&view.build_grid(&settings)[view.row + 1].cells[0], CellType::Info(..)));
        at(&settings, CUPPY_LORE).toggle_bool(&mut settings);
        assert!(!settings.game_graphics.cuppy.lore);
        assert!(!matches!(&view.build_grid(&settings)[view.row + 1].cells[0], CellType::Info(..)));
    }

    #[test]
    fn forget_wants_a_second_press_and_the_row_says_what_is_remembered() {
        use crate::cuppy::memory::tests::Scratch;
        let scratch = Scratch::new("settings");
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        let row = |view: &SettingsView, settings: &Settings| {
            let grid = view.build_grid(settings);
            row_of(view, settings, CUPPY_MEMORY).map(|i| match (grid[i].cells.get(1).cloned(), &grid[i + 1].cells[0]) {
                (Some(CellType::Button(b)), CellType::Info(words, false)) => (b, words.clone()),
                (None, CellType::Info(words, false)) => ("", words.clone()),
                _ => panic!("not the memory's rows"),
            })
        };
        assert_eq!(row(&SettingsView::new_at_cuppy(), &settings), None, "off, and nothing remembered");
        settings.game_graphics.cuppy.enabled = true;
        let (button, words) = row(&SettingsView::new_at_cuppy(), &settings).unwrap();
        assert!(button.is_empty() && words.starts_with("Nothing yet"), "{words}");

        // Also with Cuppy off it can be read and forgotten.
        settings.game_graphics.cuppy.enabled = false;
        scratch.put(1_204, "2026-12-20T12:00:00Z".parse().unwrap());
        let mut view = at(&settings, CUPPY_MEMORY);
        let (button, words) = row(&view, &settings).unwrap();
        assert!(button == "[ Forget ]" && words.starts_with("Together since 20 December 2026: 1,204 jumps"), "{words}");
        let mut press = |view: &mut SettingsView| {
            view.focus = FocusArea::Content;
            view.handle_key(&KeyEvent::from(KeyCode::Char(' ')), &mut settings);
            assert!(view.feedback.is_none());
        };
        press(&mut view);
        press(&mut view);
        assert!(scratch.read().is_some(), "a double click is one press");
        view.forget_asked = view.forget_asked.and_then(|t| t.checked_sub(std::time::Duration::from_secs(1)));
        press(&mut view);
        assert_eq!(scratch.read(), None);
        assert_eq!(row(&view, &settings), None);
    }

    #[test]
    fn cuppys_rows_take_their_values_and_refuse_others() {
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        settings.game_graphics.cuppy.enabled = true;
        settings.game_graphics.cuppy.in_hud = false;
        let mut set = |label: &str, value: &str| {
            let mut view = at(&settings, label);
            view.editing = true;
            view.edit_buffer = value.to_string();
            view.apply_edit(&mut settings);
            (view.feedback.is_none(), settings.game_graphics.cuppy)
        };
        for (i, talk) in CUPPY_TALKS.iter().enumerate() {
            assert_eq!(set(CUPPY_ROWS[0], talk).1.talk, CUPPY_TALK_CHOICES[i]);
        }
        assert!(!set(CUPPY_ROWS[0], "Never").0);
        for (i, reading) in CUPPY_READINGS.iter().enumerate() {
            assert_eq!(set(CUPPY_READING, reading).1.reading, CUPPY_READING_CHOICES[i]);
        }
        assert_eq!(set(CUPPY_READING, "very long").1.reading, CuppyReading::VeryLong);
        assert!(!set(CUPPY_READING, "Forever").0);
        for (i, trade) in CUPPY_TRADES.iter().enumerate() {
            assert_eq!(set(CUPPY_TRADE, trade).1.trade, CUPPY_TRADE_CHOICES[i]);
        }
        assert!(!set(CUPPY_TRADE, "Piracy").0);
        assert_eq!(set(CUPPY_ROWS[1], "12").1.x, 12);
        assert_eq!(set(CUPPY_ROWS[2], "88 %").1.y, 88);
        assert!(!set(CUPPY_ROWS[2], "101").0);
        assert_eq!(set(CUPPY_ROWS[3], "150").1.size, 150);
        for wrong in ["49", "301", "large"] {
            let (taken, cuppy) = set(CUPPY_ROWS[3], wrong);
            assert!(!taken && cuppy.size == 150, "{wrong}");
        }
    }
}

#[cfg(test)]
mod graphics_pages_tests {
    use super::*;

    fn labels(rows: Vec<GridRow>) -> Vec<String> {
        rows.into_iter().filter_map(|r| if let Some(CellType::Label(l)) = r.cells.into_iter().next() { Some(l) } else { None }).collect()
    }

    fn at(section: SettingsSection, page: usize) -> SettingsView {
        let mut view = SettingsView::new();
        view.show(section);
        view.page = page;
        view
    }

    // The pages are cut out of one list of rows: none may be empty, and together they must hold every row.
    #[test]
    fn the_shader_pages_hold_every_row_once() {
        let settings = Settings::template_defaults();
        let all = SettingsView::new().shader_rows(&settings).len();
        let mut sum = 0;
        for (p, page) in SHADER_PAGES.iter().enumerate() {
            let rows = at(SettingsSection::ShaderMods, p).build_grid(&settings);
            assert!(matches!(rows.first().and_then(|r| r.cells.first()), Some(CellType::Header(t)) if t == page), "{page} starts with its header");
            assert!(rows.len() > 1, "{page} has rows");
            sum += rows.len();
        }
        assert_eq!(sum, all);
    }

    // The owner, 2026-12-29: Graphics Overrides is for Elite's own graphics values (the override file, and the draw
    // distance beside it), Game Optimizations for what makes the game faster.
    #[test]
    fn the_override_page_holds_elites_own_values_only() {
        let settings = Settings::template_defaults();
        let overrides = labels(at(SettingsSection::GraphicsOverrides, 0).build_grid(&settings));
        let mut expected = vec!["Manage Override File".to_string(), "Graphics Folder".to_string(), "Original File".to_string()];
        expected.push(game_graphics::DRAW_DISTANCE.label.to_string());
        expected.extend(game_graphics::OPTIONS.iter().map(|o| o.label.to_string()));
        assert_eq!(overrides, expected);
        let optimizations = labels(at(SettingsSection::GameOptimizations, 0).build_grid(&settings));
        assert_eq!(optimizations, [crate::dxvk_config::LABEL, crate::thread_placement::LABEL]);
    }

    #[test]
    fn the_sidebars_keys_walk_the_shader_pages() {
        let mut settings = Settings::template_defaults();
        let mut view = at(SettingsSection::ShaderMods, 0);
        let mut press = |view: &mut SettingsView, code| view.handle_key(&KeyEvent::from(code), &mut settings);
        for p in 1..SHADER_PAGES.len() {
            press(&mut view, KeyCode::Char('s'));
            assert!(view.section == SettingsSection::ShaderMods && view.page == p);
        }
        press(&mut view, KeyCode::Char('s'));
        assert!(view.section == SettingsSection::GameOptimizations);
        press(&mut view, KeyCode::Char('w'));
        assert!(view.section == SettingsSection::ShaderMods && view.page == SHADER_PAGES.len() - 1, "back up onto the last page");
        press(&mut view, KeyCode::Tab);
        assert!(view.section == SettingsSection::GameOptimizations, "tab goes to the next section, past the pages");
    }

    // A switch on a page still reaches its setting: the rows are found by their label, whatever page shows them.
    #[test]
    fn a_switch_on_a_later_page_changes_its_setting() {
        let mut settings = Settings::template_defaults();
        settings.game_graphics.game_folder = std::env::temp_dir().join("edcas-no-such-game").display().to_string();
        let mut view = at(SettingsSection::GameOptimizations, 0);
        view.focus = FocusArea::Content;
        view.row = view.build_grid(&settings).iter().position(|r| matches!(r.cells.first(), Some(CellType::Label(l)) if l == crate::thread_placement::LABEL)).unwrap();
        view.col = 1;
        let before = settings.game_graphics.thread_placement;
        view.handle_key(&KeyEvent::from(KeyCode::Char(' ')), &mut settings);
        assert_ne!(settings.game_graphics.thread_placement, before);
    }
}
