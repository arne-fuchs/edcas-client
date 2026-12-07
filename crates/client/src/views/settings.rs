mod gui;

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
use crate::settings::game_graphics::{ColourBlindness, FadeWay, GaugeLook, OverrideChoice, PartLook, TintMode, DUST_REACH_RANGE, FOG_DEPTH_RANGE, HUD_BRIGHTNESS_RANGE, MAX_LOOK_PERCENT};
use crate::settings::journal_reader::ActionAtShutdownSignal;
use crate::views::ViewEvent;

#[derive(Default, Clone, Copy, PartialEq)]
enum SettingsSection {
    #[default]
    JournalReader,
    Appearance,
    Explorer,
    GalaxyMap,
    GameGraphics,
    Alerts,
    Icons,
    Stars,
    Planets,
    /// What EDCAS downloaded and changed by itself ([`crate::activity`]).
    Update,
    About,
}

impl SettingsSection {
    fn all() -> Vec<Self> {
        vec![
            SettingsSection::JournalReader,
            SettingsSection::Appearance,
            SettingsSection::Explorer,
            SettingsSection::GalaxyMap,
            SettingsSection::GameGraphics,
            SettingsSection::Alerts,
            SettingsSection::Icons,
            SettingsSection::Stars,
            SettingsSection::Planets,
            SettingsSection::Update,
            SettingsSection::About,
        ]
    }

    fn title(&self) -> &'static str {
        match self {
            SettingsSection::JournalReader => "Journal Reader",
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Explorer => "Explorer",
            SettingsSection::GalaxyMap => "Galaxy Map",
            SettingsSection::GameGraphics => "Game Graphics",
            SettingsSection::Alerts => "Alerts",
            SettingsSection::Icons => "Icons",
            SettingsSection::Stars => "Stars",
            SettingsSection::Planets => "Planets",
            SettingsSection::Update => "Update",
            SettingsSection::About => "About",
        }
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
        None => CellType::Info("⚠ The game folder wasn't found next to the journal folder — set it above".to_string(), true),
        Some(dir) if !dir.is_dir() => CellType::Info("⚠ That folder doesn't exist".to_string(), true),
        Some(dir) if !ground_tint::installed(&dir) => CellType::Info(
            "⚠ The shader mods aren't installed in this game folder yet — Install them under Shader Mods above".to_string(),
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
pub(crate) const INFO_PANEL_PARTS: [&str; 6] =
    ["  Show Bodies Worth Mapping", "  Show Bodies With Life Signals", "  Show Planet Facts", "  Show Planet Life", "  Show Next Fuel Star", "  Show Sample Compass"];

/// The switch of an info panel part by its row's label.
fn info_panel_part<'a>(parts: &'a mut crate::settings::game_graphics::PanelParts, label: &str) -> Option<&'a mut bool> {
    let i = INFO_PANEL_PARTS.iter().position(|l| *l == label)?;
    [&mut parts.mapping, &mut parts.life_signals, &mut parts.planet, &mut parts.planet_life, &mut parts.fuel_star, &mut parts.sample].into_iter().nth(i)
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

/// What the in-game info panel does, shown under its switch.
fn info_panel_status(settings: &Settings) -> CellType {
    if !settings.game_graphics.info_panel {
        return CellType::Info("Off — nothing is drawn inside the game".to_string(), false);
    }
    // The look at the dll (megabytes) holds for some seconds: this runs with every frame drawn.
    static READY: std::sync::Mutex<Option<(std::path::PathBuf, std::time::Instant, bool)>> = std::sync::Mutex::new(None);
    let ready = |dir: &std::path::Path| {
        let mut cache = READY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match &*cache {
            Some((d, at, ready)) if d == dir && at.elapsed() < std::time::Duration::from_secs(5) => *ready,
            _ => {
                let ready = shader_mods::live_textures(dir);
                *cache = Some((dir.to_path_buf(), std::time::Instant::now(), ready));
                ready
            }
        }
    };
    match crate::ground_tint::game_dir(settings) {
        Some(dir) if !ready(&dir) => CellType::Info("⚠ Needs the newer 3DMigoto file: close the game and press Update under Shader Mods".to_string(), true),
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

/// The Game Graphics page's topics, in their order on the page: each a header there and an entry
/// under Game Graphics in the sidebar that scrolls the page to it (2026-11-19). The override file's
/// groups (Galaxy Map, Sun Shadows ...) are headers under [`GRAPHICS_OVERRIDES`], not topics.
pub(super) const GRAPHICS_TOPICS: [&str; 8] = ["Shader Mods (3DMigoto)", "Planet Surface", "Weather", "Lighting", "Cockpit", "HUD", POST_EFFECTS, GRAPHICS_OVERRIDES];

/// The topic of the picture effects on Elite's tonemapped picture ([`crate::post_effects`]).
pub(super) const POST_EFFECTS: &str = "Post Effects";

/// The last topic of the Game Graphics page: the game's own override file.
const GRAPHICS_OVERRIDES: &str = "Graphics Overrides";

/// The Game Graphics topics that act only through the shader mods: greyed out and locked while the
/// mods are not in the game folder (the owner, 2026-11-19). Shader Mods itself (Install) and the
/// game's own override file stay usable.
pub(super) const MOD_TOPICS: [&str; 6] = ["Planet Surface", "Weather", "Lighting", "Cockpit", "HUD", POST_EFFECTS];

/// Whether the shader mods are in the game folder (installed, or by another client version): the
/// topics of [`MOD_TOPICS`] can be changed only then.
pub(super) fn mods_installed(settings: &Settings) -> bool {
    crate::ground_tint::game_dir(settings).filter(|d| d.is_dir()).is_some_and(|d| !matches!(shader_mods::status(&d, shader_mods::VERSION), shader_mods::Status::NotInstalled))
}

/// The Game Graphics topic row `idx` of `grid` stands under: the last of [`GRAPHICS_TOPICS`] whose
/// header comes before it.
fn topic_of(grid: &[GridRow], idx: usize) -> Option<&'static str> {
    grid.iter().take(idx + 1).filter_map(|r| match r.cells.first() {
        Some(CellType::Header(title)) => GRAPHICS_TOPICS.iter().find(|t| *t == title).copied(),
        _ => None,
    }).last()
}

pub struct SettingsView {
    section: SettingsSection,
    /// A Game Graphics topic the sidebar asked to scroll to; the page clears it once it has.
    pub(super) jump_to: Option<&'static str>,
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
    /// What the clouds of the planet the commander is at come to, kept by the app.
    pub cloud_status: String,
    /// What the black hole effects do where the commander is (`GroundTint::black_hole_status`).
    pub black_hole_status: String,
    /// The shader mods job that is running (install, update, remove), what it is doing now,
    /// and how the last one ended: (message, is_warning).
    shader_rx: Option<mpsc::Receiver<shader_mods::Event>>,
    shader_step: String,
    shader_result: Option<(String, bool)>,
    /// What another installer (EDHM's) has undone in the game folder, checked at most every
    /// few seconds: the check reads the dll and `d3dx.ini`.
    damage: std::cell::RefCell<Option<(std::time::Instant, Vec<&'static str>)>>,
    /// Whether the game folder's 3DMigoto is an older build of EDCAS's
    /// ([`shader_mods::runtime_outdated`]), looked up every few seconds as `damage` is.
    runtime_outdated: std::cell::Cell<Option<(std::time::Instant, bool)>>,
    /// The diagnostics zip being written, and the path of the last one written (for Copy Path).
    diagnostics_rx: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    diagnostics_path: Option<String>,
    clipboard: Option<arboard::Clipboard>,
}

enum FocusArea {
    Sidebar,
    Content,
}

impl SettingsView {
    pub fn new() -> Self {
        Self {
            section: SettingsSection::default(),
            jump_to: None,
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
            cloud_status: String::new(),
            black_hole_status: String::new(),
            shader_rx: None,
            shader_step: String::new(),
            shader_result: None,
            damage: std::cell::RefCell::new(None),
            runtime_outdated: std::cell::Cell::new(None),
            diagnostics_rx: None,
            diagnostics_path: None,
            clipboard: None,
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
                self.reset_content_position(settings);
                return ViewEvent::Consumed;
            }
            KeyCode::Char('w') | KeyCode::Up => match self.focus {
                FocusArea::Sidebar => {
                    if self.sidebar_focus > 0 {
                        self.sidebar_focus -= 1;
                        self.section = SettingsSection::all()[self.sidebar_focus];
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
                    if self.sidebar_focus + 1 < section_count {
                        self.sidebar_focus += 1;
                        self.section = SettingsSection::all()[self.sidebar_focus];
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

    fn reset_content_position(&mut self, settings: &Settings) {
        if self.section == SettingsSection::GameGraphics {
            self.refresh_graphics_status(settings);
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
        // The keyboard skips what the shader mods would do while they are not installed, as the
        // window greys it out.
        !(self.section == SettingsSection::GameGraphics && topic_of(&grid, idx).is_some_and(|t| MOD_TOPICS.contains(&t)) && !mods_installed(settings))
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

    /// Shows the Update page.
    pub fn open_update(&mut self) {
        self.section = SettingsSection::Update;
        self.sidebar_focus = SettingsSection::all().iter().position(|s| *s == SettingsSection::Update).unwrap_or(0);
    }

    fn build_grid(&self, settings: &Settings) -> Vec<GridRow> {
        if matches!(self.section, SettingsSection::About | SettingsSection::Update) {
            return Vec::new();
        }
        if self.is_icon_section() {
            self.build_icon_grid(settings)
        } else {
            self.build_regular_grid(settings)
        }
    }

    fn build_regular_grid(&self, settings: &Settings) -> Vec<GridRow> {
        match self.section {
            SettingsSection::JournalReader => vec![
                // ── Journal Reader ──────────────────────────────────────
                GridRow {
                    cells: vec![
                        CellType::Label("Journal Directory".to_string()),
                        CellType::StringValue(settings.journal_reader.journal_directory.clone()),
                    ],
                },
                GridRow { cells: vec![journal_directory_status(settings)] },
                GridRow {
                    cells: vec![
                        CellType::Label("Current Log File".to_string()),
                        CellType::Button("[ Open in default app ]"),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Action at Shutdown".to_string()),
                        CellType::StringValue(settings.journal_reader.action_at_shutdown_signal.to_string()),
                    ],
                },
                // ── edcas API ───────────────────────────────────────────
                GridRow {
                    cells: vec![CellType::Header("edcas API")],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("edcas API URL".to_string()),
                        CellType::StringValue(settings.api_url.clone()),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Send to edcas API".to_string()),
                        CellType::BoolValue(settings.edcas_api_enabled),
                    ],
                },
                GridRow {
                    cells: vec![CellType::Info(
                        "Uploads game data from your journal (systems, bodies, stations, markets, finds); \
                         never chat, friends, wing or crew names, your commander name or FID."
                            .to_string(),
                        false,
                    )],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Upload History".to_string()),
                        CellType::Button("[ Upload All Journal Logs ]"),
                    ],
                },
                // ── EDDN ────────────────────────────────────────────────
                GridRow {
                    cells: vec![CellType::Header("EDDN")],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Send to EDDN".to_string()),
                        CellType::BoolValue(settings.eddn_enabled),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("EDDN URL".to_string()),
                        CellType::StringValue(settings.eddn_url.clone()),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("EDDN Test Mode".to_string()),
                        CellType::BoolValue(settings.eddn_send_as_test),
                    ],
                },
            ],
            SettingsSection::Appearance => vec![GridRow {
                cells: vec![
                    CellType::Label("Accent Color (name, #rrggbb, or r,g,b)".to_string()),
                    CellType::StringValue(settings.appearance.color.clone()),
                ],
            }],
            SettingsSection::Explorer => vec![GridRow {
                cells: vec![
                    CellType::Label("Include System Name".to_string()),
                    CellType::BoolValue(settings.explorer.include_system_name),
                ],
            }],
            SettingsSection::GalaxyMap => vec![
                GridRow {
                    cells: vec![
                        CellType::Label("Stars Near Focus".to_string()),
                        CellType::StringValue(settings.galaxy_map.nearby_stars.to_string()),
                    ],
                },
                GridRow {
                    cells: vec![
                        CellType::Label("Stars Sampled Around".to_string()),
                        CellType::StringValue(settings.galaxy_map.sampled_stars.to_string()),
                    ],
                },
            ],
            SettingsSection::GameGraphics => {
                let g = &settings.game_graphics;
                let (status, warning) = self.graphics_status.clone().unwrap_or_default();
                // The topics of the page, in the order of GRAPHICS_TOPICS: the mods' own rows by what they
                // change, the install block first (Game Folder is its gate), then the planet's surface, its
                // weather, the light, the cockpit, the HUD (2026-11-16); the game's override file last, its
                // groups under it (2026-11-19: the sidebar jumps to each topic).
                let mut rows = self.shader_mod_rows(settings);
                rows.extend([
                    GridRow { cells: vec![CellType::Header("Planet Surface")] },
                    GridRow {
                        cells: vec![CellType::Label("Planet Ground Tint".to_string()), CellType::BoolValue(g.ground_tint)],
                    },
                    GridRow {
                        cells: vec![CellType::Label("  Tint Mode".to_string()), CellType::StringValue(tint_mode_name(g.ground_tint_mode).to_string())],
                    },
                ]);
                if g.ground_tint_mode == TintMode::Fixed {
                    rows.push(GridRow {
                        cells: vec![CellType::Label("  Tint Colour".to_string()), CellType::StringValue(g.ground_tint_colour.clone())],
                    });
                }
                let percent = |label: &str, value: u16| GridRow {
                    cells: vec![CellType::Label(label.to_string()), CellType::StringValue(value.to_string())],
                };
                let switch = |label: &str, on: bool| GridRow { cells: vec![CellType::Label(label.to_string()), CellType::BoolValue(on)] };
                rows.extend([
                    percent("  Tint Strength %", u16::from(g.ground_tint_strength)),
                    switch("Ground Detail", g.ground_detail),
                    percent("  Detail Strength (%)", g.ground_detail_strength),
                    GridRow { cells: vec![ground_tint_status(settings)] },
                    GridRow { cells: vec![CellType::Header("Weather")] },
                    switch("Planet Clouds", g.planet_clouds),
                    percent("  Cloud Strength %", u16::from(g.planet_clouds_strength)),
                    switch("  Volumetric Clouds (costs FPS)", g.planet_clouds_volumetric),
                    switch("  Cloud Shadows (costs FPS)", g.planet_cloud_shadows),
                    percent("  Cloud Thickness (%)", g.planet_cloud_thickness),
                    percent("  Cloud Edge Softness (%)", g.planet_cloud_softness),
                    switch("Ground Fog", g.planet_fog),
                    percent("  Fog Density (%)", g.planet_fog_density),
                    GridRow {
                        cells: vec![CellType::Label("  Fog Depth (m)".to_string()), CellType::StringValue(g.planet_fog_depth.to_string())],
                    },
                    percent("  Lamp Glow in Fog (%)", g.planet_lamp_glow),
                    switch("Wind-blown Dust", g.planet_dust),
                    percent("  Dust Strength (%)", g.planet_dust_strength),
                    GridRow {
                        cells: vec![CellType::Label("  Dust Reach (km)".to_string()), CellType::StringValue(g.planet_dust_reach_km.to_string())],
                    },
                    GridRow { cells: vec![planet_clouds_status(settings, &self.cloud_status)] },
                    GridRow { cells: vec![CellType::Header("Lighting")] },
                    switch("Star Light Colour", g.star_light),
                    percent("  Star Light Strength (%)", g.star_light_strength()),
                    switch("  Witch Space Rainbow", g.star_light_rainbow),
                    switch("Black Hole Lens and Disc", g.black_holes),
                    GridRow { cells: vec![black_holes_status(settings, &self.black_hole_status)] },
                    GridRow { cells: vec![CellType::Header("Cockpit")] },
                    switch("Canopy Frost", g.planet_canopy_frost),
                    percent("  Canopy Frost Strength (%)", g.planet_canopy_frost_strength),
                    GridRow { cells: vec![CellType::Header("HUD")] },
                    switch("HUD Colour", g.hud_colour),
                ]);
                for ((label, colour_label, fade_label), (_, part)) in HUD_PART_ROWS.iter().zip(g.hud_parts.list()) {
                    rows.push(GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(part_look_name(part.look).to_string())] });
                    if part.look == PartLook::Colour {
                        rows.push(GridRow { cells: vec![CellType::Label(colour_label.to_string()), CellType::StringValue(part.colour_text())] });
                        if part.fades() {
                            let way = FADE_WAYS[usize::from(part.fade_way == FadeWay::Up)];
                            rows.push(GridRow { cells: vec![CellType::Label(fade_label.to_string()), CellType::StringValue(way.to_string())] });
                        }
                    }
                }
                rows.extend([
                    GridRow { cells: vec![CellType::Label("  Hue Shift (°)".to_string()), CellType::StringValue(g.hud_hue_shift.to_string())] },
                    percent("  HUD Brightness (%)", g.hud_brightness),
                    switch(ACCENT_LABELS[0], g.hud_keep_accents),
                ]);
                if g.hud_keep_accents {
                    for (label, colour) in [(ACCENT_LABELS[1], &g.hud_marked_colour), (ACCENT_LABELS[2], &g.hud_active_colour), (ACCENT_LABELS[3], &g.hud_warning_colour)] {
                        let shown = if colour.is_empty() { ACCENT_ELITE.to_string() } else { colour.clone() };
                        rows.push(GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(shown)] });
                    }
                }
                for ((label, colour_label, _), (_, gauge)) in GAUGE_ROWS.iter().zip(g.hud_gauges.list()) {
                    rows.push(GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(gauge_look_name(gauge.look).to_string())] });
                    if gauge.look == GaugeLook::Colour {
                        rows.push(GridRow { cells: vec![CellType::Label(colour_label.to_string()), CellType::StringValue(gauge.shown())] });
                    }
                }
                for (label, colour_label, on, colour) in [(HOLOGRAM_ROWS[0].0, HOLOGRAM_ROWS[0].1, g.hud_hologram, &g.hud_hologram_colour), (HOLOGRAM_ROWS[1].0, HOLOGRAM_ROWS[1].1, g.hud_target_hologram, &g.hud_target_hologram_colour)] {
                    rows.push(switch(label, on));
                    if on {
                        rows.push(GridRow { cells: vec![CellType::Label(colour_label.to_string()), CellType::StringValue(colour.clone())] });
                    }
                }
                rows.extend(hud_status(settings).map(|cell| GridRow { cells: vec![cell] }));
                // The in-game info panel: its switch, then its colour and place as the HUD's parts have them.
                rows.push(switch(INFO_PANEL, g.info_panel));
                if g.info_panel {
                    let own = g.info_panel_colour.look == PartLook::Colour;
                    rows.push(GridRow { cells: vec![CellType::Label(INFO_PANEL_ROWS[0].to_string()), CellType::StringValue(INFO_PANEL_LOOKS[usize::from(own)].to_string())] });
                    if own {
                        rows.push(GridRow { cells: vec![CellType::Label(INFO_PANEL_ROWS[1].to_string()), CellType::StringValue(g.info_panel_colour.colour_text())] });
                        if g.info_panel_colour.fades() {
                            let way = FADE_WAYS[usize::from(g.info_panel_colour.fade_way == FadeWay::Up)];
                            rows.push(GridRow { cells: vec![CellType::Label(INFO_PANEL_ROWS[2].to_string()), CellType::StringValue(way.to_string())] });
                        }
                    }
                    rows.extend([percent(INFO_PANEL_ROWS[3], u16::from(g.info_panel_x)), percent(INFO_PANEL_ROWS[4], u16::from(g.info_panel_y))]);
                    let p = g.info_panel_parts;
                    let shown = [p.mapping, p.life_signals, p.planet, p.planet_life, p.fuel_star, p.sample];
                    rows.extend(INFO_PANEL_PARTS.iter().zip(shown).map(|(label, on)| switch(label, on)));
                }
                rows.push(GridRow { cells: vec![info_panel_status(settings)] });
                rows.push(GridRow { cells: vec![CellType::Header(POST_EFFECTS)] });
                let list = g.post.list();
                for group in crate::post_effects::GROUPS {
                    rows.push(GridRow { cells: vec![CellType::Header(group)] });
                    if group == crate::post_effects::AA {
                        rows.push(switch(crate::post_effects::DOWNSCALE_LABEL, g.post.supersampling_downscale));
                        rows.push(switch(crate::post_effects::TAA_LABEL, g.post.temporal_aa));
                        rows.push(GridRow { cells: vec![taa_status(settings)] });
                    }
                    for (effect, (_, setting)) in crate::post_effects::EFFECTS.iter().zip(list).filter(|(e, _)| e.group == group) {
                        rows.push(switch(effect.label, setting.on));
                        if !setting.on {
                            continue;
                        }
                        if let Some(label) = effect.strength_label {
                            rows.push(percent(label, setting.strength));
                        }
                        let text = |label: &str, value: String| GridRow { cells: vec![CellType::Label(label.to_string()), CellType::StringValue(value)] };
                        match effect.name {
                            "lift_gamma_gain" => rows.extend([
                                text(crate::post_effects::LIFT_LABEL, crate::post_effects::rgb_text(g.post.lift)),
                                text(crate::post_effects::GAMMA_LABEL, crate::post_effects::rgb_text(g.post.gamma)),
                                text(crate::post_effects::GAIN_LABEL, crate::post_effects::rgb_text(g.post.gain)),
                            ]),
                            "daltonize" => rows.push(text(crate::post_effects::COLOUR_BLINDNESS_LABEL, g.post.colour_blindness.name().to_string())),
                            "white_balance" => rows.push(text(crate::post_effects::TEMPERATURE_LABEL, g.post.colour_temperature.to_string())),
                            _ => {}
                        }
                    }
                }
                rows.extend([
                    GridRow { cells: vec![CellType::Header(GRAPHICS_OVERRIDES)] },
                    GridRow {
                        cells: vec![CellType::Label("Manage Override File".to_string()), CellType::BoolValue(g.manage)],
                    },
                    GridRow {
                        cells: vec![CellType::Label("Graphics Folder".to_string()), CellType::StringValue(g.folder.clone())],
                    },
                    GridRow { cells: vec![CellType::Info(status, warning)] },
                    GridRow {
                        cells: vec![
                            CellType::Label("Original File".to_string()),
                            CellType::Button("[ Restore Original File ]"),
                        ],
                    },
                ]);
                let mut group = "";
                for o in game_graphics::OPTIONS {
                    if o.group != group {
                        group = o.group;
                        rows.push(GridRow { cells: vec![CellType::Header(o.group)] });
                    }
                    let choice = g.options.get(o.id);
                    rows.push(GridRow {
                        cells: vec![
                            CellType::Label(o.label.to_string()),
                            CellType::BoolValue(choice.is_some_and(|c| c.enabled)),
                            CellType::StringValue(choice.map(|c| c.value.clone()).unwrap_or_default()),
                        ],
                    });
                }
                rows
            }
            SettingsSection::Alerts => {
                let a = &settings.alerts;
                let toggle = |label: &str, on: bool| GridRow {
                    cells: vec![CellType::Label(label.to_string()), CellType::BoolValue(on)],
                };
                vec![
                    toggle("Alerts Enabled", a.enabled),
                    toggle("Voice (TTS)", a.voice),
                    GridRow {
                        cells: vec![
                            CellType::Label("  Voice Volume %".to_string()),
                            CellType::StringValue(a.voice_volume.to_string()),
                        ],
                    },
                    GridRow {
                        cells: vec![
                            CellType::Label("  Test Voice".to_string()),
                            CellType::Button("[ Play Sample ]"),
                        ],
                    },
                    GridRow { cells: vec![CellType::Header("Hazards")] },
                    toggle("Low Fuel", a.low_fuel),
                    toggle("Overheating", a.overheating),
                    toggle("Being Interdicted", a.interdiction),
                    toggle("In Danger", a.in_danger),
                    toggle("Low Oxygen", a.low_oxygen),
                    toggle("Low Health", a.low_health),
                    GridRow { cells: vec![CellType::Header("Discoveries")] },
                    toggle("Non-Human Signal", a.non_human_signal),
                    toggle("Guardian Signal", a.guardian_signal),
                    toggle("Bio Signals", a.bio_signals),
                    toggle("High Bio Signals", a.high_bio_signals),
                    GridRow {
                        cells: vec![
                            CellType::Label("  Bio Threshold".to_string()),
                            CellType::StringValue(a.high_bio_threshold.to_string()),
                        ],
                    },
                    toggle("High Geo Signals", a.high_geo_signals),
                    GridRow {
                        cells: vec![
                            CellType::Label("  Geo Threshold".to_string()),
                            CellType::StringValue(a.high_geo_threshold.to_string()),
                        ],
                    },
                    toggle("Undiscovered Valuable Body", a.valuable_body),
                    GridRow { cells: vec![CellType::Header("Fleet Carrier")] },
                    toggle("Carrier Jump Ready", a.carrier_jump_ready),
                ]
            }
            _ => vec![],
        }
    }

    fn build_icon_grid(&self, settings: &Settings) -> Vec<GridRow> {
        let keys = self.get_icon_keys(settings);
        let icons: &HashMap<String, Icon> = match self.section {
            SettingsSection::Icons => &settings.icons,
            SettingsSection::Stars => &settings.stars,
            SettingsSection::Planets => &settings.planets,
            _ => &settings.icons,
        };

        keys.iter()
            .filter_map(|key| {
                icons.get(key).map(|icon| {
                    let mut cells = vec![CellType::Label(key.clone())];
                    if self.shows_symbol(key) {
                        cells.push(CellType::StringValue(icon.char.clone()));
                    }
                    cells.push(CellType::StringValue(icon.color.clone()));
                    cells.push(CellType::ToggleEnabled(icon.enabled));
                    GridRow { cells }
                })
            })
            .collect()
    }

    /// Whether an icon row of this section has a symbol to edit, before its colour; the
    /// rest are drawn as shapes and take only the colour.
    fn shows_symbol(&self, key: &str) -> bool {
        self.section == SettingsSection::Icons && crate::settings::icons::shows_symbol(key)
    }

    /// Validates and commits the current edit buffer. On success, clears `self.feedback`.
    /// On failure, sets `self.feedback` to an explanatory message and leaves `settings`
    /// unchanged so the caller can keep the field in edit mode.
    fn apply_edit(&mut self, settings: &mut Settings) {
        let value = self.edit_buffer.clone();
        self.feedback = None;

        if self.is_icon_section() {
            let icon_keys = self.get_icon_keys(settings);
            if let Some(key) = icon_keys.get(self.row) {
                let icon = match self.section {
                    SettingsSection::Icons => settings.icons.get_mut(key),
                    SettingsSection::Stars => settings.stars.get_mut(key),
                    SettingsSection::Planets => settings.planets.get_mut(key),
                    _ => None,
                };
                // Without a symbol cell the colour sits in the symbol's column.
                let field = if self.shows_symbol(key) { self.col } else { self.col + 1 };
                if let Some(icon) = icon {
                    match field {
                        1 => {
                            info!("Updated icon char for '{}': '{}'", key, value);
                            icon.char = value;
                        }
                        2 => {
                            if value.trim().is_empty() || crate::theme::parse_rgb(value.trim()).is_some() {
                                info!("Updated icon color for '{}': '{}'", key, value);
                                icon.color = value;
                            } else {
                                self.feedback = Some(
                                    "Invalid color. Use a name (e.g. orange), #rrggbb, or r,g,b".to_string(),
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
        } else {
            match self.section {
                SettingsSection::JournalReader => match self.row_label(settings).as_deref() {
                    Some("Journal Directory") => {
                        info!("Updated journal directory: '{}'", value);
                        settings.journal_reader.journal_directory = value;
                    }
                    Some("Action at Shutdown") => {
                        if let Ok(action) = ActionAtShutdownSignal::from_str(&value) {
                            info!("Updated shutdown action: {}", action);
                            settings.journal_reader.action_at_shutdown_signal = action;
                        } else {
                            warn!("Invalid shutdown action value: '{}'", value);
                            self.feedback = Some("Expected: Exit, Nothing, or Continue".to_string());
                        }
                    }
                    Some("edcas API URL") => {
                        info!("Updated edcas API URL: '{}'", value);
                        settings.api_url = value;
                    }
                    Some("EDDN URL") => {
                        info!("Updated EDDN URL: '{}'", value);
                        settings.eddn_url = value;
                    }
                    _ => {}
                },
                SettingsSection::Appearance => {
                    if self.row == 0 {
                        if value.trim().is_empty() || crate::theme::parse_rgb(value.trim()).is_some() {
                            info!("Updated appearance color: '{}'", value);
                            settings.appearance.color = value;
                        } else {
                            self.feedback = Some(
                                "Invalid color. Use a name (e.g. orange), #rrggbb, or r,g,b".to_string(),
                            );
                        }
                    }
                }
                SettingsSection::GalaxyMap => {
                    use crate::settings::galaxy_map::{MAX_STARS, MIN_STARS};
                    let label = self.row_label(settings);
                    match value.trim().replace(['_', ',', '.', ' '], "").parse::<u32>() {
                        Ok(n) if (MIN_STARS..=MAX_STARS).contains(&n) => match label.as_deref() {
                            Some("Stars Near Focus") => {
                                settings.galaxy_map.nearby_stars = n;
                                info!("Updated galaxy map stars near focus: {n}");
                            }
                            Some("Stars Sampled Around") => {
                                settings.galaxy_map.sampled_stars = n;
                                info!("Updated galaxy map sampled stars: {n}");
                            }
                            _ => {}
                        },
                        _ => {
                            self.feedback = Some(format!("Must be a whole number {MIN_STARS}-{MAX_STARS}"));
                        }
                    }
                }
                SettingsSection::GameGraphics => match self.row_label(settings).as_deref() {
                    Some("  Tint Strength %") => match value.trim().trim_end_matches('%').trim().parse::<u8>() {
                        Ok(n) if n <= 100 => {
                            settings.game_graphics.ground_tint_strength = n;
                            info!("Updated ground tint strength: {n} %");
                        }
                        _ => self.feedback = Some("Must be a whole number 0-100".to_string()),
                    },
                    Some("  Cloud Strength %") => match value.trim().trim_end_matches('%').trim().parse::<u8>() {
                        Ok(n) if n <= 100 => {
                            settings.game_graphics.planet_clouds_strength = n;
                            info!("Updated planet cloud strength: {n} %");
                        }
                        _ => self.feedback = Some("Must be a whole number 0-100".to_string()),
                    },
                    Some(label @ ("  Cloud Thickness (%)" | "  Cloud Edge Softness (%)" | "  Fog Density (%)" | "  Dust Strength (%)" | "  Detail Strength (%)" | "  Canopy Frost Strength (%)" | "  Lamp Glow in Fog (%)" | "  Star Light Strength (%)")) => {
                        match value.trim().trim_end_matches('%').trim().parse::<u16>() {
                            Ok(n) if n <= MAX_LOOK_PERCENT => {
                                let g = &mut settings.game_graphics;
                                match label {
                                    "  Cloud Thickness (%)" => g.planet_cloud_thickness = n,
                                    "  Cloud Edge Softness (%)" => g.planet_cloud_softness = n,
                                    "  Canopy Frost Strength (%)" => g.planet_canopy_frost_strength = n,
                                    "  Lamp Glow in Fog (%)" => g.planet_lamp_glow = n,
                                    "  Star Light Strength (%)" => g.set_star_light_strength(n),
                                    "  Dust Strength (%)" => g.planet_dust_strength = n,
                                    "  Detail Strength (%)" => g.ground_detail_strength = n,
                                    _ => g.planet_fog_density = n,
                                }
                                info!("Updated {label}: {n}");
                            }
                            _ => self.feedback = Some(format!("Must be a whole number 0-{MAX_LOOK_PERCENT}")),
                        }
                    }
                    Some(label @ (crate::post_effects::LIFT_LABEL | crate::post_effects::GAMMA_LABEL | crate::post_effects::GAIN_LABEL)) => match crate::post_effects::parse_rgb(&value) {
                        Some(v) => {
                            let p = &mut settings.game_graphics.post;
                            match label {
                                crate::post_effects::LIFT_LABEL => p.lift = v,
                                crate::post_effects::GAMMA_LABEL => p.gamma = v,
                                _ => p.gain = v,
                            }
                            info!("Updated {}: {}", label.trim(), crate::post_effects::rgb_text(v));
                        }
                        None => self.feedback = Some("Three numbers 0-2 (red, green, blue; 1 is neutral), or one for all three".to_string()),
                    },
                    Some(crate::post_effects::TEMPERATURE_LABEL) => match value.trim().trim_end_matches('K').trim().parse::<u16>() {
                        Ok(n) if crate::post_effects::TEMPERATURE_RANGE.contains(&n) => {
                            settings.game_graphics.post.colour_temperature = n;
                            info!("Updated colour temperature: {n} K");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (kelvin; 6500 is neutral)", crate::post_effects::TEMPERATURE_RANGE.start(), crate::post_effects::TEMPERATURE_RANGE.end())),
                    },
                    Some(crate::post_effects::COLOUR_BLINDNESS_LABEL) => match ColourBlindness::ALL.iter().find(|c| c.name().eq_ignore_ascii_case(value.trim())) {
                        Some(c) => {
                            settings.game_graphics.post.colour_blindness = *c;
                            info!("Updated colour blindness: {}", c.name());
                        }
                        None => self.feedback = Some("Expected: Protanopia, Deuteranopia or Tritanopia".to_string()),
                    },
                    Some(label) if crate::post_effects::EFFECTS.iter().any(|e| e.strength_label == Some(label)) => {
                        let (effect, top) = crate::post_effects::EFFECTS.iter().find(|e| e.strength_label == Some(label)).map(|e| (e.name, e.max)).unwrap_or_default();
                        match value.trim().trim_end_matches('%').trim().parse::<u16>() {
                            Ok(n) if n <= top => {
                                if let Some(e) = settings.game_graphics.post.get_mut(effect) {
                                    e.strength = n;
                                    info!("Updated post effect {effect} strength: {n} %");
                                }
                            }
                            _ => self.feedback = Some(format!("Must be a whole number 0-{top}")),
                        }
                    }
                    Some("  Dust Reach (km)") => match value.trim().trim_end_matches("km").trim().parse::<u16>() {
                        Ok(n) if DUST_REACH_RANGE.contains(&n) => {
                            settings.game_graphics.planet_dust_reach_km = n;
                            info!("Updated planet dust reach: {n} km");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (kilometres)", DUST_REACH_RANGE.start(), DUST_REACH_RANGE.end())),
                    },
                    Some("  Fog Depth (m)") => match value.trim().trim_end_matches('m').trim().parse::<u16>() {
                        Ok(n) if FOG_DEPTH_RANGE.contains(&n) => {
                            settings.game_graphics.planet_fog_depth = n;
                            info!("Updated planet fog depth: {n} m");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (metres)", FOG_DEPTH_RANGE.start(), FOG_DEPTH_RANGE.end())),
                    },
                    Some("  Hue Shift (°)") => match value.trim().trim_end_matches('°').trim().parse::<u16>() {
                        Ok(n) if n < 360 => {
                            settings.game_graphics.hud_hue_shift = n;
                            info!("Updated HUD hue shift: {n}°");
                        }
                        _ => self.feedback = Some("Must be a whole number 0-359 (degrees)".to_string()),
                    },
                    Some("  HUD Brightness (%)") => match value.trim().trim_end_matches('%').trim().parse::<u16>() {
                        Ok(n) if HUD_BRIGHTNESS_RANGE.contains(&n) => {
                            settings.game_graphics.hud_brightness = n;
                            info!("Updated HUD brightness: {n} %");
                        }
                        _ => self.feedback = Some(format!("Must be a whole number {}-{} (percent)", HUD_BRIGHTNESS_RANGE.start(), HUD_BRIGHTNESS_RANGE.end())),
                    },
                    Some(label) if GAUGE_ROWS.iter().any(|(look, colour, _)| *look == label || *colour == label) => {
                        let row = GAUGE_ROWS.iter().find(|(look, colour, _)| *look == label || *colour == label);
                        if let Some((&(look_label, _, _), gauge)) = row.and_then(|row| settings.game_graphics.hud_gauges.get_mut(row.2).map(|gauge| (row, gauge))) {
                            if look_label == label {
                                match GAUGE_LOOKS.iter().position(|l| l.eq_ignore_ascii_case(value.trim())) {
                                    Some(i) => {
                                        gauge.look = [GaugeLook::Elite, GaugeLook::Spectrum, GaugeLook::Colour][i];
                                        info!("Updated {label}: {}", GAUGE_LOOKS[i]);
                                    }
                                    None => self.feedback = Some("Expected: Elite, Spectrum or Colour".to_string()),
                                }
                            } else {
                                match parse_fade3(&value) {
                                    Some((colour, mid, to)) => {
                                        (gauge.colour, gauge.fade_mid, gauge.fade_to) = (colour, mid, to);
                                        info!("Updated {}: {}", label.trim(), gauge.shown());
                                    }
                                    None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name; two or three with > between them fade along the gauge".to_string()),
                                }
                            }
                        }
                    }
                    Some(label) if INFO_PANEL_ROWS.contains(&label) => {
                        let g = &mut settings.game_graphics;
                        let row = INFO_PANEL_ROWS.iter().position(|r| *r == label).unwrap_or(0);
                        match row {
                            0 => match INFO_PANEL_LOOKS.iter().position(|l| l.eq_ignore_ascii_case(value.trim())) {
                                Some(l) => {
                                    g.info_panel_colour.look = [PartLook::Elite, PartLook::Colour][l];
                                    info!("Updated the info panel's colour: {}", INFO_PANEL_LOOKS[l]);
                                }
                                None => self.feedback = Some("Expected: HUD or Colour".to_string()),
                            },
                            1 => match parse_fade(&value) {
                                Some((colour, fade_to)) => {
                                    (g.info_panel_colour.colour, g.info_panel_colour.fade_to) = (colour, fade_to);
                                    info!("Updated the info panel's own colour: {}", g.info_panel_colour.colour_text());
                                }
                                None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name; two with > between them fade".to_string()),
                            },
                            2 => match FADE_WAYS.iter().position(|w| w.eq_ignore_ascii_case(value.trim())) {
                                Some(w) => {
                                    g.info_panel_colour.fade_way = [FadeWay::Across, FadeWay::Up][w];
                                    info!("Updated the info panel's fade: {}", FADE_WAYS[w]);
                                }
                                None => self.feedback = Some("Expected: Across or Up".to_string()),
                            },
                            _ => match value.trim().trim_end_matches('%').trim().parse::<u8>() {
                                Ok(n) if n <= 100 => {
                                    if row == 3 {
                                        g.info_panel_x = n;
                                    } else {
                                        g.info_panel_y = n;
                                    }
                                    info!("Updated the info panel's place: {} % across, {} % down", g.info_panel_x, g.info_panel_y);
                                }
                                _ => self.feedback = Some("Must be a whole number 0-100".to_string()),
                            },
                        }
                    }
                    Some(label) if HUD_PART_ROWS.iter().any(|(look, colour, fade)| [*look, *colour, *fade].contains(&label)) => {
                        let i = HUD_PART_ROWS.iter().position(|(look, colour, fade)| [*look, *colour, *fade].contains(&label)).unwrap_or(0);
                        let name = settings.game_graphics.hud_parts.list()[i].0;
                        if let Some(part) = settings.game_graphics.hud_parts.get_mut(name) {
                            if label == HUD_PART_ROWS[i].0 {
                                match PART_LOOKS.iter().position(|l| l.eq_ignore_ascii_case(value.trim())) {
                                    Some(l) => {
                                        part.look = [PartLook::Elite, PartLook::Turned, PartLook::Colour][l];
                                        info!("Updated the HUD's {name}: {}", PART_LOOKS[l]);
                                    }
                                    None => self.feedback = Some("Expected: Elite, Turned or Colour".to_string()),
                                }
                            } else if label == HUD_PART_ROWS[i].2 {
                                match FADE_WAYS.iter().position(|w| w.eq_ignore_ascii_case(value.trim())) {
                                    Some(w) => {
                                        part.fade_way = [FadeWay::Across, FadeWay::Up][w];
                                        info!("Updated the fade of the HUD's {name}: {}", FADE_WAYS[w]);
                                    }
                                    None => self.feedback = Some("Expected: Across or Up".to_string()),
                                }
                            } else {
                                match parse_fade(&value) {
                                    Some((colour, fade_to)) => {
                                        (part.colour, part.fade_to) = (colour, fade_to);
                                        info!("Updated {}: {}", label.trim(), part.colour_text());
                                    }
                                    None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name; two with > between them fade".to_string()),
                                }
                            }
                        }
                    }
                    Some(label) if ACCENT_LABELS[1..].contains(&label) => {
                        let elite = value.trim().is_empty() || value.trim().eq_ignore_ascii_case(ACCENT_ELITE);
                        if elite || crate::theme::parse_rgb(&value).is_some() {
                            let g = &mut settings.game_graphics;
                            let colour = if label == ACCENT_LABELS[1] {
                                &mut g.hud_marked_colour
                            } else if label == ACCENT_LABELS[2] {
                                &mut g.hud_active_colour
                            } else {
                                &mut g.hud_warning_colour
                            };
                            *colour = if elite { String::new() } else { value.trim().to_string() };
                            info!("Updated {}: {}", label.trim(), if elite { ACCENT_ELITE } else { value.trim() });
                        } else {
                            self.feedback = Some("Use #rrggbb, r,g,b, a colour name or Elite".to_string());
                        }
                    }
                    Some(label) if HOLOGRAM_ROWS.iter().any(|(_, colour)| *colour == label) => match crate::theme::parse_rgb(&value) {
                        Some(_) => {
                            let g = &mut settings.game_graphics;
                            *(if label == HOLOGRAM_ROWS[0].1 { &mut g.hud_hologram_colour } else { &mut g.hud_target_hologram_colour }) = value.trim().to_string();
                            info!("Updated {}: {}", label.trim(), value.trim());
                        }
                        None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name".to_string()),
                    },
                    Some("  Tint Mode") => match TINT_MODES.iter().position(|m| m.eq_ignore_ascii_case(value.trim())) {
                        Some(i) => {
                            settings.game_graphics.ground_tint_mode = if i == 0 { TintMode::PerPlanet } else { TintMode::Fixed };
                            info!("Updated ground tint mode: {}", TINT_MODES[i]);
                        }
                        None => self.feedback = Some("Expected: Per planet or Fixed colour".to_string()),
                    },
                    Some("  Tint Colour") => match crate::theme::parse_rgb(&value) {
                        Some(_) => {
                            settings.game_graphics.ground_tint_colour = value.trim().to_string();
                            info!("Updated ground tint colour: {}", value.trim());
                        }
                        None => self.feedback = Some("Use #rrggbb, r,g,b or a colour name".to_string()),
                    },
                    Some("Game Folder") => {
                        info!("Updated game folder: '{}'", value.trim());
                        settings.game_graphics.game_folder = value.trim().to_string();
                    }
                    Some("Graphics Folder") => {
                        info!("Updated game graphics folder: '{}'", value.trim());
                        settings.game_graphics.folder = value.trim().to_string();
                        self.sync_graphics(settings);
                    }
                    Some(label) => {
                        if let Some(o) = game_graphics::option_by_label(label) {
                            match o.kind.normalize(&value) {
                                // Setting a value opts in to it.
                                Ok(v) => {
                                    info!("Game graphics override {}: {}", o.id, v);
                                    settings.game_graphics.options.insert(o.id.to_string(), OverrideChoice { enabled: true, value: v });
                                    self.sync_graphics(settings);
                                }
                                Err(e) => self.feedback = Some(e),
                            }
                        }
                    }
                    None => {}
                },
                SettingsSection::Alerts => {
                    let label = self.row_label(settings);
                    if let Ok(n) = value.trim().parse::<u8>() {
                        match label.as_deref() {
                            Some("  Bio Threshold") => {
                                settings.alerts.high_bio_threshold = n;
                                info!("Updated high bio threshold: {n}");
                            }
                            Some("  Geo Threshold") => {
                                settings.alerts.high_geo_threshold = n;
                                info!("Updated high geo threshold: {n}");
                            }
                            Some("  Voice Volume %") => {
                                if n <= 100 {
                                    settings.alerts.voice_volume = n;
                                    info!("Updated voice volume: {}%", settings.alerts.voice_volume);
                                } else {
                                    self.feedback = Some("Must be 0-100".to_string());
                                }
                            }
                            _ => {}
                        }
                    } else {
                        warn!("Invalid threshold value: '{}'", value);
                        self.feedback = Some("Must be a whole number 0-255".to_string());
                    }
                }
                _ => {}
            }
        }
    }

    /// The Shader Mods block of the Game Graphics section: the buttons that fit what the
    /// game folder has, what the mods stand at, how the last job ended, and, outside Windows,
    /// the Steam launch option Proton needs.
    fn shader_mod_rows(&self, settings: &Settings) -> Vec<GridRow> {
        use shader_mods::Status;
        let info = |text: String, warning: bool| GridRow { cells: vec![CellType::Info(text, warning)] };
        let mut rows = vec![
            GridRow { cells: vec![CellType::Header("Shader Mods (3DMigoto)")] },
            GridRow { cells: vec![CellType::Label("Game Folder".to_string()), CellType::StringValue(settings.game_graphics.game_folder.clone())] },
        ];
        // Save Diagnostics is always there, also when the game folder is the problem: that is
        // when a tester most needs to send us the zip.
        let diagnostics = |cells: &mut Vec<CellType>| {
            cells.push(CellType::Button("[ Save Diagnostics ]"));
            if self.diagnostics_path.is_some() {
                cells.push(CellType::Button("[ Copy Path ]"));
            }
        };
        let found = crate::ground_tint::game_dir(settings);
        let not_found = found.is_none();
        match found.filter(|d| d.is_dir()) {
            None => {
                let mut cells = vec![CellType::Label("Shader Mods".to_string())];
                diagnostics(&mut cells);
                rows.push(GridRow { cells });
                let why = if not_found { "wasn't found next to the journal folder" } else { "doesn't exist" };
                rows.push(info(format!("⚠ The game folder {why} — set Game Folder above"), true));
            }
            Some(dir) => {
                let status = shader_mods::status(&dir, shader_mods::VERSION);
                let want = shader_mods::Wanted::of(&settings.game_graphics);
                let (buttons, text): (&[&'static str], String) = match &status {
                    Status::NotInstalled => (
                        &["[ Install ]"],
                        "Not installed — Install downloads 3DMigoto and sets up ground tint, clouds, ground fog and canopy frost".to_string(),
                    ),
                    Status::Installed { ground_tint: true, star_light } if *star_light == shader_mods::StarLightShaders::TOTAL => {
                        (&["[ Remove ]"], format!("✓ Installed (EDCAS {}) — the ground tint and the star light are ready", shader_mods::VERSION))
                    }
                    Status::Installed { ground_tint: true, star_light } if !want.star_light => (
                        &["[ Remove ]"],
                        format!(
                            "✓ Installed (EDCAS {}) — the ground tint is ready; star light: {star_light} of {} game shaders copied. Star Light Colour is off, so the game is not asked for the rest",
                            shader_mods::VERSION,
                            shader_mods::StarLightShaders::TOTAL
                        ),
                    ),
                    Status::Installed { ground_tint: true, star_light } => (
                        &["[ Remove ]"],
                        format!(
                            "✓ Installed (EDCAS {}) — the ground tint is ready; star light: {star_light} of {} game shaders copied, the rest come as the game runs (space, then a planet with an atmosphere); EDCAS copies them when the game closes",
                            shader_mods::VERSION,
                            shader_mods::StarLightShaders::TOTAL
                        ),
                    ),
                    Status::Installed { ground_tint: false, .. } if !want.ground => (
                        &["[ Remove ]"],
                        "✓ Clouds, fog and frost are installed. Ground Tint, Ground Detail and the dust are off, so the game is not asked for its ground shaders".to_string(),
                    ),
                    Status::Installed { ground_tint: false, .. } => (
                        &["[ Remove ]"],
                        "✓ Clouds, fog and frost are installed. Ground tint: land on a planet once; EDCAS makes its ground shaders when the game closes, and they count from the next game start".to_string(),
                    ),
                    Status::UpdateAvailable { installed } => (
                        &["[ Update ]", "[ Remove ]"],
                        format!(
                            "Update available: installed {}, this EDCAS is {}",
                            installed.as_deref().map_or("by hand or unknown".to_string(), |v| format!("from EDCAS {v}")),
                            shader_mods::VERSION
                        ),
                    ),
                };
                // While a job of EDCAS's runs, the folder is half done (the version file comes last, so an
                // install in progress reads as one "by hand or unknown"): no buttons, which would only be
                // ignored, but what the job is doing (2026-11-19: "I neither can Update or Remove").
                let (buttons, text): (&[&'static str], String) = if self.shader_rx.is_some() {
                    (&[], format!("⏳ Working: {}", self.shader_step))
                } else if let Some(step) = shader_mods::auto_step() {
                    // The update the client runs by itself after a version change.
                    (&[], format!("⏳ Working: {step}…"))
                } else {
                    (buttons, text)
                };
                let damage = {
                    let mut cached = self.damage.borrow_mut();
                    match &*cached {
                        // Not while EDCAS's own job changes the folder: an install writes edcas.ini
                        // first and d3dx.ini's lines last, after the ground textures, and a check
                        // between them found "d3dx.ini no longer includes ShaderFixes\edcas.ini"
                        // (the owner, 2026-11-19: "the client complains that files have been moved").
                        _ if self.shader_rx.is_some() => Vec::new(),
                        Some((at, found)) if at.elapsed() < std::time::Duration::from_secs(5) => found.clone(),
                        _ => {
                            let found = shader_mods::damage(&dir);
                            // The warning goes to the log once each time it changes, so a
                            // diagnostics zip shows what Settings showed.
                            let before = cached.as_ref().map(|(_, f)| f.as_slice());
                            if !found.is_empty() && before != Some(found.as_slice()) {
                                warn!("Shader mods: Settings shows the 'another installer' warning: {}", found.join("; "));
                            }
                            *cached = Some((std::time::Instant::now(), found.clone()));
                            found
                        }
                    }
                };
                // An installed set whose 3DMigoto is an older build of EDCAS's: only a download
                // brings the new one, which Update is (the update the client runs by itself is not).
                let old_runtime = matches!(status, Status::Installed { .. }) && self.shader_rx.is_none() && shader_mods::auto_step().is_none() && {
                    let fresh = self.runtime_outdated.get().filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(5));
                    let (at, old) = fresh.unwrap_or_else(|| (std::time::Instant::now(), shader_mods::runtime_outdated(&dir)));
                    self.runtime_outdated.set(Some((at, old)));
                    old
                };
                let mut cells = vec![CellType::Label("Shader Mods".to_string())];
                if !damage.is_empty() {
                    cells.push(CellType::Button("[ Repair ]"));
                }
                if old_runtime {
                    cells.push(CellType::Button("[ Update ]"));
                }
                cells.extend(buttons.iter().map(|b| CellType::Button(b)));
                diagnostics(&mut cells);
                rows.push(GridRow { cells });
                rows.push(info(text, false));
                if old_runtime {
                    rows.push(info("A newer 3DMigoto build is ready: it keeps the compiled shaders, so the game no longer compiles them at every start (30 to 50 s), it reads every line of EDHM's settings (EDHM's cockpit lighting needs it), and it can run the Temporal Anti-Aliasing (beta). Press Update (close the game first on Windows).".to_string(), false));
                }
                if !damage.is_empty() {
                    rows.push(info("⚠ Another installer changed the game folder (most often EDHM's, or what EDHM left behind: uninstalling EDHM keeps its d3d11.dll). Press Repair (close the game first on Windows); EDCAS also repairs it by itself when the game closes.".to_string(), true));
                    rows.extend(damage.iter().map(|d| info(format!("   • {d}"), true)));
                }
            }
        }
        if let Some((message, warning)) = &self.shader_result {
            let prefix = if *warning { "" } else { "✓ " };
            rows.extend(message.lines().enumerate().map(|(i, l)| info(if i == 0 { format!("{prefix}{l}") } else { l.to_string() }, *warning)));
        }
        if cfg!(not(windows)) {
            rows.push(GridRow { cells: vec![CellType::Label("Steam Launch Option".to_string()), CellType::Button("[ Copy ]")] });
            rows.push(info(format!("Under Proton set this in Steam (game properties → Launch Options): {}", shader_mods::STEAM_LAUNCH_OPTION), false));
        }
        rows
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

    /// Toggles the boolean setting at the focused section/row.
    fn toggle_bool(&mut self, settings: &mut Settings) {
        match self.section {
            SettingsSection::GameGraphics => match self.row_label(settings).as_deref() {
                Some("Planet Ground Tint") => {
                    let g = &mut settings.game_graphics;
                    g.ground_tint = !g.ground_tint;
                    info!("Toggled planet ground tint: {}", g.ground_tint);
                }
                Some("Ground Detail") => {
                    let g = &mut settings.game_graphics;
                    g.ground_detail = !g.ground_detail;
                    info!("Toggled ground detail: {}", g.ground_detail);
                }
                Some("Planet Clouds") => {
                    let g = &mut settings.game_graphics;
                    g.planet_clouds = !g.planet_clouds;
                    info!("Toggled planet clouds: {}", g.planet_clouds);
                }
                Some("  Volumetric Clouds (costs FPS)") => {
                    let g = &mut settings.game_graphics;
                    g.planet_clouds_volumetric = !g.planet_clouds_volumetric;
                    info!("Toggled volumetric planet clouds: {}", g.planet_clouds_volumetric);
                }
                Some("  Cloud Shadows (costs FPS)") => {
                    let g = &mut settings.game_graphics;
                    g.planet_cloud_shadows = !g.planet_cloud_shadows;
                    info!("Toggled planet cloud shadows: {}", g.planet_cloud_shadows);
                }
                Some("Ground Fog") => {
                    let g = &mut settings.game_graphics;
                    g.planet_fog = !g.planet_fog;
                    info!("Toggled planet ground fog: {}", g.planet_fog);
                }
                Some("Wind-blown Dust") => {
                    let g = &mut settings.game_graphics;
                    g.planet_dust = !g.planet_dust;
                    info!("Toggled wind-blown dust: {}", g.planet_dust);
                }
                Some("Canopy Frost") => {
                    let g = &mut settings.game_graphics;
                    g.planet_canopy_frost = !g.planet_canopy_frost;
                    info!("Toggled canopy frost: {}", g.planet_canopy_frost);
                }
                Some(label) if INFO_PANEL_PARTS.contains(&label) => {
                    if let Some(part) = info_panel_part(&mut settings.game_graphics.info_panel_parts, label) {
                        *part = !*part;
                        info!("Toggled the info panel's part{label}: {}", *part);
                    }
                }
                Some(INFO_PANEL) => {
                    let g = &mut settings.game_graphics;
                    g.info_panel = !g.info_panel;
                    info!("Toggled the in-game info panel: {}", g.info_panel);
                }
                Some("HUD Colour") => {
                    let g = &mut settings.game_graphics;
                    g.hud_colour = !g.hud_colour;
                    info!("Toggled HUD colour: {}", g.hud_colour);
                }
                Some(label) if label == ACCENT_LABELS[0] => {
                    let g = &mut settings.game_graphics;
                    g.hud_keep_accents = !g.hud_keep_accents;
                    info!("Toggled keeping Elite's HUD accents: {}", g.hud_keep_accents);
                }
                Some("Ship Hologram Colour") => {
                    let g = &mut settings.game_graphics;
                    g.hud_hologram = !g.hud_hologram;
                    info!("Toggled ship hologram colour: {}", g.hud_hologram);
                }
                Some("Target Hologram Colour") => {
                    let g = &mut settings.game_graphics;
                    g.hud_target_hologram = !g.hud_target_hologram;
                    info!("Toggled target hologram colour: {}", g.hud_target_hologram);
                }
                Some(crate::post_effects::DOWNSCALE_LABEL) => {
                    let p = &mut settings.game_graphics.post;
                    p.supersampling_downscale = !p.supersampling_downscale;
                    info!("Toggled supersampling downscale: {}", p.supersampling_downscale);
                }
                Some(crate::post_effects::TAA_LABEL) => {
                    let p = &mut settings.game_graphics.post;
                    p.temporal_aa = !p.temporal_aa;
                    info!("Toggled temporal anti-aliasing (beta): {}", p.temporal_aa);
                }
                Some(label) if crate::post_effects::EFFECTS.iter().any(|e| e.label == label) => {
                    let effect = crate::post_effects::EFFECTS.iter().find(|e| e.label == label).map(|e| e.name).unwrap_or_default();
                    if let Some(e) = settings.game_graphics.post.get_mut(effect) {
                        e.on = !e.on;
                        info!("Toggled post effect {effect}: {}", e.on);
                    }
                }
                Some("Star Light Colour") => {
                    let g = &mut settings.game_graphics;
                    g.star_light = !g.star_light;
                    info!("Toggled star light colour: {}", g.star_light);
                }
                Some("  Witch Space Rainbow") => {
                    let g = &mut settings.game_graphics;
                    g.star_light_rainbow = !g.star_light_rainbow;
                    info!("Toggled witch space rainbow: {}", g.star_light_rainbow);
                }
                Some("Black Hole Lens and Disc") => {
                    let g = &mut settings.game_graphics;
                    g.black_holes = !g.black_holes;
                    info!("Toggled black hole lens and disc: {}", g.black_holes);
                }
                Some("Manage Override File") => {
                    let g = &mut settings.game_graphics;
                    g.manage = !g.manage;
                    info!("Toggled game graphics management: {}", g.manage);
                    if g.manage {
                        // Keep what the player already set in the file by hand.
                        if let Some(dir) = game_graphics::graphics_dir(settings) {
                            match game_graphics::adopt_existing(&mut settings.game_graphics, &dir) {
                                Ok(n) if n > 0 => info!("Adopted {n} override(s) from the game's file"),
                                Ok(_) => {}
                                Err(e) => warn!("{e}"),
                            }
                        }
                    }
                    self.sync_graphics(settings);
                }
                Some(label) => {
                    if let Some(o) = game_graphics::option_by_label(label) {
                        let choice = settings
                            .game_graphics
                            .options
                            .entry(o.id.to_string())
                            .or_insert_with(|| OverrideChoice { enabled: false, value: o.suggested.to_string() });
                        choice.enabled = !choice.enabled;
                        if choice.value.trim().is_empty() {
                            choice.value = o.suggested.to_string();
                        }
                        info!("Toggled game graphics override {}: {}", o.id, choice.enabled);
                        self.sync_graphics(settings);
                    }
                }
                None => {}
            },
            SettingsSection::Explorer => {
                settings.explorer.include_system_name = !settings.explorer.include_system_name;
                info!("Toggled include_system_name: {}", settings.explorer.include_system_name);
            }
            SettingsSection::JournalReader => match self.row_label(settings).as_deref() {
                Some("Send to edcas API") => {
                    settings.edcas_api_enabled = !settings.edcas_api_enabled;
                    info!("Toggled edcas API upload: {}", settings.edcas_api_enabled);
                }
                Some("Send to EDDN") => {
                    settings.eddn_enabled = !settings.eddn_enabled;
                    info!("Toggled EDDN upload: {}", settings.eddn_enabled);
                }
                Some("EDDN Test Mode") => {
                    settings.eddn_send_as_test = !settings.eddn_send_as_test;
                    info!("Toggled EDDN test mode: {}", settings.eddn_send_as_test);
                }
                _ => {}
            },
            SettingsSection::Alerts => {
                let label = self.row_label(settings);
                let a = &mut settings.alerts;
                match label.as_deref() {
                    Some("Alerts Enabled") => a.enabled = !a.enabled,
                    Some("Voice (TTS)") => a.voice = !a.voice,
                    Some("Low Fuel") => a.low_fuel = !a.low_fuel,
                    Some("Overheating") => a.overheating = !a.overheating,
                    Some("Being Interdicted") => a.interdiction = !a.interdiction,
                    Some("In Danger") => a.in_danger = !a.in_danger,
                    Some("Low Oxygen") => a.low_oxygen = !a.low_oxygen,
                    Some("Low Health") => a.low_health = !a.low_health,
                    Some("Non-Human Signal") => a.non_human_signal = !a.non_human_signal,
                    Some("Guardian Signal") => a.guardian_signal = !a.guardian_signal,
                    Some("Bio Signals") => a.bio_signals = !a.bio_signals,
                    Some("High Bio Signals") => a.high_bio_signals = !a.high_bio_signals,
                    Some("High Geo Signals") => a.high_geo_signals = !a.high_geo_signals,
                    Some("Undiscovered Valuable Body") => a.valuable_body = !a.valuable_body,
                    Some("Carrier Jump Ready") => a.carrier_jump_ready = !a.carrier_jump_ready,
                    _ => {}
                }
            }
            _ => {}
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
