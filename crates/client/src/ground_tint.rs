//! The writer of `ShaderFixes/edcas_params.txt`, the values 3DMigoto's IniParams take while the
//! game runs, and the planet ground tint, whose module this began as. Which row is what is in
//! `scripts/ed-shader/README.md`; the shaders that read them are `scripts/ed-shader/edcas.ini`,
//! `*.hlsl` and the patched game shaders of [`crate::shader_mods`].
//!
//! The ground tint colours the ground of the planet the commander is at after what
//! it is made of — ice towards frost, metal towards steel grey, rock left as the game
//! draws it — or, in the fixed mode, gives every planet's ground one colour the player
//! picked.
//!
//! The drawing is done by 3DMigoto with a tinted copy of the game's ground shader and a
//! patch that applies new values while the game runs (`scripts/ed-shader`). EDCAS only
//! writes those values: `ShaderFixes/edcas_params.txt` in the game folder, with the
//! tint's strength in `x` and its colour in `y`, `z` and `w`.
//!
//! The ground detail (craters, ripples, cracks, stones under foot: `scripts/ed-shader/ground_detail_tex.py`)
//! has a look per kind of ground, [`GroundType`], worked out from the body's scan
//! ([`ground_type`]); `x511` and `z511` are its strength.
//!
//! The same file carries the star's light colour (`x526` to `w526`, `x527` the witch-space rainbow, see [`crate::star_light`]) and the planet's clouds (`x503` to `w504`, `z505`, `x501` to `w501`, `x502`, `y502`, the haze's `x522` to `w522` and `x528` to `z528`, `x508`, `x509` (the canopy frost), `w509` (the lamps' glow in fog) and the
//! ground fog's `x507`, `y507` and `w507`, see [`crate::planet_clouds`]).
//! The file is replaced as a whole, so both are written here, together, and any other
//! line already in it (the glow scale `x505` the player tunes by hand) is kept.
//!
//! The file is written by a thread of its own ([`GroundTint`]), not from the GUI's frames:
//! while the game is in front EDCAS's window isn't drawn (on Wayland a hidden window gets
//! no frames at all), yet the values have to follow the game. Only the wanted values are
//! written, when they change; the fade from the old ones to the new is 3DMigoto's
//! (`[System] params_fade`, per frame).

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tracing::{info, warn};

use crate::journal_reader::{BodyScan, JournalData, Place};
use crate::planet_clouds::{self, Clouds, Forecast};
use crate::aurora::{self, Aurora};
use crate::planet_dust::{self, Dust};
use crate::black_hole;
use crate::cuppy::{brain::Flight, companion::Companion, CuppyLook};
use crate::info_panel::{self, PanelLook};
use crate::post_effects::PostLook;
use crate::star_light::{self, StarLight};
use crate::settings::game_graphics::{FadeWay, GameGraphicsSettings, GaugeLook, PartLook, TintMode, DUST_REACH_RANGE, FOG_DEPTH_RANGE, MAX_LOOK_PERCENT};
use crate::settings::Settings;
use crate::weather::{self, StormPatch, Weather};

/// The values file, in the game folder.
pub const PARAMS_FILE: &str = "ShaderFixes/edcas_params.txt";
/// Present when the shader mods are installed (Settings → Game Graphics → Shader Mods, or `scripts/ed-shader/install.py`).
const INSTALLED_MARK: &str = "ShaderFixes/edcas.ini";

/// The tint colour of pure ice and of pure metal, as a multiple of the ground's brightness.
const ICE: [f32; 3] = [1.10, 1.30, 1.60];
const METAL: [f32; 3] = [1.00, 1.05, 1.12];

/// What a body is made of, as shares of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Makeup {
    pub ice: f32,
    pub rock: f32,
    pub metal: f32,
}

/// The kinds of ground the detail textures have a look for, in the order of their slices
/// (`TYPES` in `ground_detail_tex.py`, `ground_detail.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundType {
    /// Rock under a thin atmosphere: wind ripples and a pebble lag, as Mars.
    Sand,
    /// Airless rock or metal: craters and rocks, as the Moon.
    Regolith,
    /// Airless ice: thermal-contraction cracks, as Europa.
    Ice,
    /// Ice under a thin atmosphere: sublimation pits and frost, as Pluto.
    Frost,
    /// Ice mixed with rock: a dust lag, knobs and boulders, as comet 67P.
    RockyIce,
    /// Rock or metal with magma or silicate volcanism: slabs, ropes and vesicles, as Io.
    Lava,
}

impl GroundType {
    /// The slice of the texture arrays (`x514` in the shader).
    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        crate::ground_detail::TYPES[self as usize]
    }
}

/// From this surface pressure (Pa) a body has an atmosphere for the ground's look: the journals'
/// scans of 15 000 landable bodies show every body with an `AtmosphereType` at 100 Pa or more
/// and a trace of pressure (under 100 Pa) on 1 070 without one.
const ATMOSPHERE_PA: f32 = 100.0;

/// The ground detail's look for the ground of `body`; `None` for what has no ground (stars, gas
/// giants). Rock and metal (`Rocky body`, `High metal content body`, `Metal rich body`) with
/// magma or silicate-vapour volcanism are lava, else sand under an atmosphere and regolith
/// without one; icy bodies are frost under an atmosphere and ice without one; rocky ice bodies
/// are rocky ice. (Water, CO2 and ammonia geysers and magma are cryovolcanism and leave the
/// ice as it is.)
pub fn ground_type(body: &BodyScan) -> Option<GroundType> {
    let airy = match &body.exo {
        Some(exo) => exo.surface_pressure >= ATMOSPHERE_PA,
        None => !body.atmosphere.trim().is_empty(),
    };
    let volcanism = body.volcanism.to_ascii_lowercase();
    let lava = ["metallic magma", "rocky magma", "silicate vapour"].iter().any(|v| volcanism.contains(v));
    match body.planet_class.as_str() {
        "Rocky body" | "High metal content body" | "Metal rich body" if lava => Some(GroundType::Lava),
        "Rocky body" | "High metal content body" | "Metal rich body" if airy => Some(GroundType::Sand),
        "Rocky body" | "High metal content body" | "Metal rich body" => Some(GroundType::Regolith),
        "Rocky ice body" => Some(GroundType::RockyIce),
        "Icy body" if airy => Some(GroundType::Frost),
        "Icy body" => Some(GroundType::Ice),
        _ => None,
    }
}

/// The variable `edcas.ini` copies into `x514` when the ground is drawn. A variable, not an
/// IniParam: 3DMigoto fades IniParams over seconds, and the ground type is a slice number that
/// must not run through the others on its way.
const GROUND_TYPE_VARIABLE: &str = "$\\ShaderFixes\\edcas.ini\\ground_type";

/// What 3DMigoto gets for the ground detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detail {
    /// The look for the ground the commander is at; `None` switches the detail off.
    pub ground: Option<GroundType>,
    /// `x511` and `z511`: the colour's and the relief's strength, 1 = as designed.
    pub strength: f32,
}

impl Detail {
    pub const NONE: Detail = Detail { ground: None, strength: 0.0 };

    /// The values file's lines. Off, that is `x511` and `z511` of 0.0001 (the shader reads 0 as
    /// its own 1, so "off" is too small to see) and nothing else but the ice look's switches: the
    /// type stays, so the look that fades out is not another one. The ice look (the gloss and
    /// sparkle `x520`, `z520`, the colours `w520`) belongs to the detail, and its rows read 0 as on,
    /// so they are written too: -1 (off) with the detail off, 0 (the shader's default) with it on,
    /// clearing a -1 from before.
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        match self.ground {
            Some(ground) if self.strength > 0.0 => vec![
                ("x511", format!("{:.3}", self.strength.max(0.001))),
                ("z511", format!("{:.3}", self.strength.max(0.001))),
                (GROUND_TYPE_VARIABLE, ground.index().to_string()),
                ("x520", "0".to_string()),
                ("w520", "0".to_string()),
            ],
            _ => vec![("x511", "0.0001".to_string()), ("z511", "0.0001".to_string()), ("x520", "-1".to_string()), ("w520", "-1".to_string())],
        }
    }
}

/// What 3DMigoto gets: how far to tint (0–1) and towards which colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub strength: f32,
    pub colour: [f32; 3],
}

impl Tint {
    pub const NONE: Tint = Tint { strength: 0.0, colour: [1.0; 3] };

    /// The values file's lines: strength, then colour. Without a tint that is `x = 0`
    /// alone, like the clouds: the colour stays as it was, so 3DMigoto's fade only takes
    /// the strength down (a colour fading to white at the same time would show twice).
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        if self.strength <= 0.0 {
            return vec![("x500", "0.000".to_string())];
        }
        let [r, g, b] = self.colour;
        vec![("x500", format!("{:.3}", self.strength)), ("y500", format!("{r:.3}")), ("z500", format!("{g:.3}")), ("w500", format!("{b:.3}"))]
    }
}

/// The values file's text: the tint's, the clouds' and the dust's lines, then every other
/// assignment of the `existing` text (like the hand-tuned `x505`). Comments and lines that are ours
/// but aren't written now (the cloud look while there are no clouds, the tint colour while there
/// is no tint) stay as they were.
pub fn params_text(existing: &str, look: &Look) -> String {
    let ours = look.assignments();
    let mut text = String::from("; written by EDCAS: planet ground tint (x500 y500 z500 w500), ground detail (x511, z511, $ground_type) and its ice look's switches (x520, w520), clouds (x503 to w504, z505, x501 to w501, x502, y502, their shadow z502, the air's Rayleigh depth x550 y550 z550 and methane w550, x507, w507, y507, x508, the deep haze z508, x509, w509, x521 to w521, the waves x529 y529, the deck's cells and rows z529 w529, the fall streaks x530, the smooth veil and its halo y530 z530, a droplet layer's edges w530, the wind's belts x618 to w619, the haze x522 to w522 and x528 to z528), dust (x515 to z516, x519 to w519, the haze x531 y531, a storm's patch x625 to w626), the aurora (x614 to w617), the star's light (x526 y526 z526 w526, x527 the witch-space rainbow, y527 the least strength of a planet's air), the HUD (the gauges x533 to w533 and x535 to w539, their fades x554 to w559 and y592 to w597, the colour's turn and brightness x534 y534 on the panels, x542 y542 on the head-up lines, x543 y543 on the radar, a part's own colour y z w of 544 to 546, the holograms' colours y540 z540 w540 and y541 z541 w541, the ship kit in the ship's x540, the accents x598 to w598, y599 to w599 and y613 to w613), a black hole's accretion disc (x551 to w551, x552 to z552, the blackbody table x560 to z591) whether EDCAS's lens is on (x553), the post effects (x600 to z611), the thread placement ($place), the info panel (x620 to w620, $info_panel) Cuppy (x621 to w621, its bubble's reading time x624, $cuppy, $cuppy_mood, $cuppy_say) and the shaders the running game is to load (load_shaders)\n");
    for (name, value) in &ours {
        text.push_str(&format!("{name} = {value}\n"));
    }
    for line in existing.lines().map(str::trim).filter(|l| !l.starts_with(';') && !l.starts_with('#')) {
        let Some((name, value)) = line.split_once('=') else { continue };
        let name = moved_row(name.trim());
        if !ours.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
            text.push_str(&format!("{name} = {}\n", value.trim()));
        }
    }
    text
}

/// The IniParams rows moved from N to N + 500 with client 0.43.81, out of the way of EDHM
/// (the HUD mod), whose presets set rows 1 to 333 and drove the clouds' `x3` and `x4` (a
/// Windows tester, 2026-11-08: clouds switching with the radar's ground view). A key of the
/// old numbering in an existing file is renamed, so a hand-tuned `x5` goes on as `x505` and
/// the old lines stop setting EDHM's rows. Anything else (a `$variable`, `X1`) stays.
fn moved_row(name: &str) -> String {
    let (letter, digits) = name.split_at(name.len().min(1));
    if matches!(letter, "x" | "y" | "z" | "w") && digits.len() <= 2 && digits.chars().all(|c| c.is_ascii_digit()) {
        let n: u32 = digits.parse().unwrap_or(0);
        return format!("{letter}{}", n + 500);
    }
    name.to_string()
}

/// The body's makeup from the commander's scan, or a typical one for its planet class
/// when the scan has none (bodies only known from the server).
pub fn makeup(body: &BodyScan) -> Option<Makeup> {
    if let Some(c) = &body.composition {
        return Some(Makeup { ice: c.ice, rock: c.rock, metal: c.metal });
    }
    let (ice, rock, metal) = match body.planet_class.as_str() {
        "Icy body" => (0.85, 0.10, 0.05),
        "Rocky ice body" => (0.45, 0.45, 0.10),
        "Rocky body" => (0.0, 0.85, 0.15),
        "High metal content body" => (0.0, 0.65, 0.35),
        "Metal rich body" => (0.0, 0.30, 0.70),
        _ => return None,
    };
    Some(Makeup { ice, rock, metal })
}

/// The tint for a makeup at the player's strength (0–1): the ice and metal shares pull
/// towards their colours, rock keeps the game's own.
pub fn tint(m: Makeup, strength: f32) -> Tint {
    let (ice, metal) = (m.ice.max(0.0), m.metal.max(0.0));
    let tinted = ice + metal;
    if tinted <= 0.0 || strength <= 0.0 {
        return Tint::NONE;
    }
    let colour = [0, 1, 2].map(|i| (ice * ICE[i] + metal * METAL[i]) / tinted);
    Tint { strength: (strength * tinted.min(1.0)).clamp(0.0, 1.0), colour }
}

/// A tint towards the hue of `rgb` that keeps the ground's own light and dark: the colour
/// divided by its brightness. Black has no hue to give, so it tints nothing.
pub fn fixed(rgb: (u8, u8, u8), strength: f32) -> Tint {
    let c = [rgb.0, rgb.1, rgb.2].map(|v| f32::from(v) / 255.0);
    let brightness = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    if brightness < 0.01 || strength <= 0.0 {
        return Tint::NONE;
    }
    Tint { strength: strength.clamp(0.0, 1.0), colour: c.map(|v| v / brightness) }
}

/// The game folder holding 3DMigoto (`…/Products/elite-dangerous-odyssey-64`): the one set
/// in the settings, or, in a Steam Proton prefix, the one the journal folder belongs to
/// (`…/steamapps/compatdata/359320/pfx/…` → `…/steamapps/common/Elite Dangerous/…`).
pub fn game_dir(settings: &Settings) -> Option<PathBuf> {
    game_dir_of(&settings.game_graphics.game_folder, &settings.journal_reader.journal_directory)
}

/// [`game_dir`] from the two settings it depends on.
fn game_dir_of(game_folder: &str, journal_directory: &str) -> Option<PathBuf> {
    let set = game_folder.trim();
    if !set.is_empty() {
        return Some(PathBuf::from(set));
    }
    let journal = PathBuf::from(journal_directory.trim());
    journal
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "359320") && p.parent().and_then(Path::file_name).is_some_and(|n| n == "compatdata"))
        .and_then(|prefix| prefix.parent()?.parent().map(|steamapps| steamapps.join("common").join("Elite Dangerous").join("Products").join("elite-dangerous-odyssey-64")))
        .filter(|dir| dir.is_dir())
}

/// Whether the game folder has EDCAS's ground tint installed.
pub fn installed(dir: &Path) -> bool {
    dir.join(INSTALLED_MARK).is_file()
}

/// How often the background thread looks at the game state and writes the file when
/// the wanted values changed. 3DMigoto re-reads the file four times a second.
const TICK: Duration = Duration::from_millis(250);

/// Everything the values file holds from us: the ground tint, the clouds, the dust and the
/// ground detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub tint: Tint,
    pub clouds: Clouds,
    pub dust: Dust,
    /// The aurora over the night side (see [`crate::aurora`]).
    pub aurora: Aurora,
    pub detail: Detail,
    /// The colour of the system's star's light (see [`crate::star_light`]).
    pub star: StarLight,
    /// Planets keep their air's light in analysis mode ([`AIR_KEPT`]).
    pub keep_air: bool,
    /// The ship's HUD in other colours (see [`crate::shader_mods::hud`]): the player's choice,
    /// whatever the place.
    pub hud: HudLook,
    /// The accretion disc of the black hole the commander is at (see [`crate::black_hole`]).
    pub disc: black_hole::Disc,
    /// The post effects on the tonemapped picture (see [`crate::post_effects`]): the player's
    /// choice, whatever the place.
    pub post: PostLook,
    /// The in-game info panel's switch and place (see [`crate::info_panel`]).
    pub panel: PanelLook,
    /// Cuppy, the flight companion (see [`crate::cuppy`]): the player's choice of place and size, and what it makes of the flight.
    pub cuppy: CuppyLook,
    /// The copies of the game's star shader the running game is to load (see [`crate::shader_mods::black_hole_lens`]).
    pub load_stars: crate::shader_mods::LoadStars,
}

/// The rows of the HUD's shader copies ([`crate::shader_mods::hud`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudLook {
    /// The parts of the HUD in the order of [`HUD_COLOUR_ROWS`] (the panels, the head-up lines,
    /// the radar), each: how far its hue is turned, in degrees (`x` of its row); its brightness
    /// over Elite's, 0 Elite's and 1 twice that (`y`); and its own colour (linear light, the
    /// largest part 1; `y z w` of its row in [`HUD_OWN_ROWS`]), all 0 for none; then the way
    /// that colour fades into a second one (0 none, 1 across the picture, 2 up it) and the
    /// second colour, as the first is given (`x` and `y z w` of its row in [`HUD_FADE_ROWS`]).
    /// A part left Elite's is all 0.
    pub parts: [[f32; 9]; 3],
    /// The gauges in the order of [`GAUGE_ROWS`]: how far each is taken to the spectrum, and its
    /// own colour (linear light, its largest part 1) times how far it is taken to that.
    pub gauges: [[f32; 4]; 6],
    /// The gauges' fades along themselves, in the same order: the switch (0 one colour, 1 a
    /// fade), the colour half way and the last colour, each as the own colour is given
    /// (`x y z w` of the gauge's row in [`GAUGE_FADE_ROWS`], `y z w` of its row in
    /// [`GAUGE_FADE_END_ROWS`]). A fade of two colours has their mix half way.
    pub gauge_fades: [[f32; 7]; 6],
    /// The holograms' own colours, the ship's and the target's (linear light, the largest part
    /// 1; `y540 z540 w540` and `y541 z541 w541`), all 0 for Elite's.
    pub holograms: [[f32; 3]; 2],
    /// The ship's kit in the ship's hologram ([`SHIP_KIT_ROW`]).
    pub ship_kit: bool,
    /// Elite's accents under the parts' looks ([`crate::shader_mods::ACCENT_ROWS`]): the way (0
    /// kept, 1 folded into the looks), the active's colour, the warnings' and the marked's (each
    /// linear light, its largest part 1, all 0 for Elite's).
    pub accents: [f32; 10],
}

/// The rows of the accents, as [`crate::shader_mods::ACCENT_ROWS`] has them: the way and the
/// active's colour, the warnings' colour, the marked's colour.
const ACCENT_ROWS: [&str; 10] = ["x598", "y598", "z598", "w598", "y599", "z599", "w599", "y613", "z613", "w613"];

/// The rows of the gauges, as [`crate::shader_mods::GAUGES`] has them: the fuel bar, the heat,
/// the speed, the shields, the hull, the distributor.
const GAUGE_ROWS: [[&str; 4]; 6] = [
    ["x533", "y533", "z533", "w533"],
    ["x535", "y535", "z535", "w535"],
    ["x536", "y536", "z536", "w536"],
    ["x537", "y537", "z537", "w537"],
    ["x538", "y538", "z538", "w538"],
    ["x539", "y539", "z539", "w539"],
];

/// The rows of the gauges' fades (as [`crate::shader_mods::GAUGE_FADE_ROWS`] has them): the
/// switch and the colour half way along the gauge.
const GAUGE_FADE_ROWS: [[&str; 4]; 6] = [
    ["x554", "y554", "z554", "w554"],
    ["x555", "y555", "z555", "w555"],
    ["x556", "y556", "z556", "w556"],
    ["x557", "y557", "z557", "w557"],
    ["x558", "y558", "z558", "w558"],
    ["x559", "y559", "z559", "w559"],
];

/// The rows of the last colours of the gauges' fades
/// ([`crate::shader_mods::GAUGE_FADE_END_AFTER`] after their fade rows).
const GAUGE_FADE_END_ROWS: [[&str; 3]; 6] =
    [["y592", "z592", "w592"], ["y593", "z593", "w593"], ["y594", "z594", "w594"], ["y595", "z595", "w595"], ["y596", "z596", "w596"], ["y597", "z597", "w597"]];

/// The colour half way between two (each linear light, its largest part 1), as bright as they
/// are: what the fade of two colours passes there.
fn half_way(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let mix = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.0);
    let most = mix.iter().copied().fold(0.0, f32::max);
    if most > 0.0 { mix.map(|c| c / most) } else { [1.0; 3] }
}

/// A picked colour as light (the HUD is drawn in linear light), its largest part 1: what takes
/// it keeps the brightness Elite drew each pixel with.
fn hud_light(colour: &str) -> [f32; 3] {
    let (red, green, blue) = crate::theme::parse_rgb(colour).unwrap_or((255, 255, 255));
    let light = [red, green, blue].map(|c| (f32::from(c) / 255.0).powf(2.2));
    let most = light.iter().copied().fold(0.0, f32::max);
    if most > 0.0 { light.map(|c| c / most) } else { [1.0; 3] }
}

/// The rows of the HUD's colour, a part of the HUD each (as [`crate::shader_mods::HUD_ROW`] and
/// [`crate::shader_mods::HUD_COLOUR_ROWS`] have them): the panels, the head-up lines, the radar.
const HUD_COLOUR_ROWS: [[&str; 2]; 3] = [["x534", "y534"], ["x542", "y542"], ["x543", "y543"]];

/// The rows of the parts' own colours (as [`crate::shader_mods::HUD_OWN_ROW`] and
/// [`crate::shader_mods::HUD_OWN_ROWS`] have them): the panels, the head-up lines, the radar.
const HUD_OWN_ROWS: [[&str; 3]; 3] = [["y544", "z544", "w544"], ["y545", "z545", "w545"], ["y546", "z546", "w546"]];

/// The rows of the parts' fades ([`crate::shader_mods::HUD_FADE_AFTER`] after their own
/// colours'): the panels, the head-up lines, the radar.
const HUD_FADE_ROWS: [[&str; 4]; 3] = [["x547", "y547", "z547", "w547"], ["x548", "y548", "z548", "w548"], ["x549", "y549", "z549", "w549"]];

/// The rows of the holograms' colours, as [`crate::shader_mods::HOLOGRAMS`] has them: the
/// ship's, the target's.
const HOLOGRAM_ROWS: [[&str; 3]; 2] = [["y540", "z540", "w540"], ["y541", "z541", "w541"]];

/// The switch EDCAS's 3DMigoto reads for the ship's kit in the ship's hologram (`params-file.patch`, HologramKit.cpp).
const SHIP_KIT_ROW: &str = "x540";

impl HudLook {
    pub const NONE: HudLook = HudLook { parts: [[0.0; 9]; 3], gauges: [[0.0; 4]; 6], gauge_fades: [[0.0; 7]; 6], holograms: [[0.0; 3]; 2], ship_kit: false, accents: [0.0; 10] };

    /// What the settings ask for.
    pub fn of(g: &GameGraphicsSettings) -> Self {
        let mut gauges = [[0.0; 4]; 6];
        let mut gauge_fades = [[0.0; 7]; 6];
        for ((row, fade), (_, gauge)) in gauges.iter_mut().zip(&mut gauge_fades).zip(g.hud_gauges.list()) {
            *row = match gauge.look {
                GaugeLook::Elite => [0.0; 4],
                GaugeLook::Spectrum => [1.0, 0.0, 0.0, 0.0],
                GaugeLook::Colour => {
                    let light = hud_light(&gauge.colour);
                    if gauge.fade().is_some() {
                        let to = hud_light(&gauge.fade_to);
                        let mid = if crate::theme::parse_rgb(&gauge.fade_mid).is_some() { hud_light(&gauge.fade_mid) } else { half_way(light, to) };
                        *fade = [1.0, mid[0], mid[1], mid[2], to[0], to[1], to[2]];
                    }
                    [0.0, light[0], light[1], light[2]]
                }
            };
        }
        let (hue, brightness) = (f32::from(g.hud_hue_shift), f32::from(g.hud_brightness) / 100.0 - 1.0);
        let parts = g.hud_parts.list().map(|(_, part)| match part.look {
            _ if !g.hud_colour => [0.0; 9],
            PartLook::Elite => [0.0; 9],
            PartLook::Turned => [hue, brightness, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            PartLook::Colour => {
                let light = hud_light(&part.colour);
                let (way, to) = if part.fades() { (if part.fade_way == FadeWay::Up { 2.0 } else { 1.0 }, hud_light(&part.fade_to)) } else { (0.0, [0.0; 3]) };
                [0.0, brightness, light[0], light[1], light[2], way, to[0], to[1], to[2]]
            }
        });
        let hologram = |on: bool, colour: &str| if on { hud_light(colour) } else { [0.0; 3] };
        let holograms = [hologram(g.hud_hologram, &g.hud_hologram_colour), hologram(g.hud_target_hologram, &g.hud_target_hologram_colour)];
        let accent = |colour: &str| if crate::theme::parse_rgb(colour).is_some() { hud_light(colour) } else { [0.0; 3] };
        let accents = match (g.hud_colour, g.hud_keep_accents) {
            (false, _) => [0.0; 10],
            (true, false) => [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            (true, true) => {
                let (active, warn, marked) = (accent(&g.hud_active_colour), accent(&g.hud_warning_colour), accent(&g.hud_marked_colour));
                [0.0, active[0], active[1], active[2], warn[0], warn[1], warn[2], marked[0], marked[1], marked[2]]
            }
        };
        HudLook { parts, gauges, gauge_fades, holograms, ship_kit: g.hud_ship_kit, accents }
    }

    /// The values file's lines: every row always, so a switch that goes off is written as 0.
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        let mut ours = Vec::new();
        for (names, values) in GAUGE_ROWS.iter().zip(&self.gauges) {
            ours.extend(names.iter().zip(values).map(|(name, value)| (*name, format!("{value:.3}"))));
        }
        for (names, part) in HUD_COLOUR_ROWS.iter().zip(&self.parts) {
            ours.extend([(names[0], format!("{:.1}", part[0])), (names[1], format!("{:.3}", part[1]))]);
        }
        for (names, values) in HOLOGRAM_ROWS.iter().zip(&self.holograms) {
            ours.extend(names.iter().zip(values).map(|(name, value)| (*name, format!("{value:.3}"))));
        }
        ours.push((SHIP_KIT_ROW, u8::from(self.ship_kit).to_string()));
        for (names, part) in HUD_OWN_ROWS.iter().zip(&self.parts) {
            ours.extend(names.iter().zip(&part[2..5]).map(|(name, value)| (*name, format!("{value:.3}"))));
        }
        for (names, part) in HUD_FADE_ROWS.iter().zip(&self.parts) {
            ours.extend(names.iter().zip(&part[5..]).map(|(name, value)| (*name, format!("{value:.3}"))));
        }
        for ((names, ends), fade) in GAUGE_FADE_ROWS.iter().zip(&GAUGE_FADE_END_ROWS).zip(&self.gauge_fades) {
            ours.extend(names.iter().chain(ends).zip(fade).map(|(name, value)| (*name, format!("{value:.3}"))));
        }
        ours.extend(ACCENT_ROWS.iter().zip(&self.accents).map(|(name, value)| (*name, format!("{value:.3}"))));
        ours
    }
}

/// The strength Elite gives a planet's air in combat mode (the sky pass's `cb1[24].x`: the same on two bodies of
/// different size, from orbit and on the ground, 2026-12-29); in analysis mode it is 0. The sky pass's copies take
/// at least `y527` (`shader_mods::asm_patch::air_block`).
pub const AIR_KEPT: f32 = 0.7;

impl Look {
    pub const NONE: Look = Look { tint: Tint::NONE, clouds: Clouds::NONE, dust: Dust::NONE, aurora: Aurora::NONE, detail: Detail::NONE, star: StarLight::NONE, keep_air: false, hud: HudLook::NONE, disc: black_hole::Disc::NONE, post: PostLook::NONE, panel: PanelLook::NONE, cuppy: CuppyLook::NONE, load_stars: crate::shader_mods::LoadStars::NONE };

    /// The values file's lines for it.
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        let mut ours = self.tint.assignments();
        ours.extend(self.clouds.assignments());
        ours.extend(self.dust.assignments());
        ours.extend(self.aurora.assignments());
        ours.extend(self.detail.assignments());
        ours.extend(self.star.assignments());
        ours.push(("y527", if self.keep_air { AIR_KEPT.to_string() } else { "0".to_string() }));
        ours.extend(self.hud.assignments());
        ours.extend(self.disc.assignments());
        ours.extend(self.post.assignments());
        ours.extend(self.panel.assignments());
        ours.extend(self.cuppy.assignments());
        ours.extend(self.load_stars.assignments());
        ours
    }
}

impl Default for Look {
    fn default() -> Self {
        Look::NONE
    }
}

/// The body the commander is at (see [`JournalData::body_name_here`]), when its scan is in one of the lists.
fn body_here<'a>(name: &str, lists: &[&'a [BodyScan]]) -> Option<&'a BodyScan> {
    lists.iter().find_map(|bodies| bodies.iter().find(|b| !name.is_empty() && b.body_name == name))
}

/// The tint for `body` (where the commander is), given the settings.
fn tint_at(g: &GameGraphicsSettings, body: Option<&BodyScan>) -> Tint {
    if !g.ground_tint {
        return Tint::NONE;
    }
    let strength = f32::from(g.ground_tint_strength) / 100.0;
    if g.ground_tint_mode == TintMode::Fixed {
        return crate::theme::parse_rgb(&g.ground_tint_colour).map_or(Tint::NONE, |rgb| fixed(rgb, strength));
    }
    body.and_then(makeup).map_or(Tint::NONE, |m| tint(m, strength))
}

/// What the explorer says of a body's clouds ([`cloud_outlook`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudOutlook {
    /// EDCAS draws clouds there: the forecast, and when it fogs up.
    Clouds { forecast: String, fog: Option<&'static str> },
    /// The air makes none: why.
    Clear(String),
    /// The air would make clouds, but they are switched off in the settings: the forecast.
    Off(String),
    /// The body has air, but its pressure or gas mix isn't known, so none are drawn whatever
    /// the air is. `server`: only the server's copy of the body is held, which has neither.
    NoData { server: bool },
}

/// What the clouds of `body` come to with the settings, for the explorer; `None` where EDCAS
/// draws none in any case: not a landable planet, or no air.
///
/// Issue 14 (2026-12-13): a methane moon showed "thin methane atmosphere" in the explorer,
/// from the server, while no clouds were drawn for want of the scan's numbers. Nothing on
/// screen told the two apart; [`CloudOutlook::NoData`] does.
pub fn cloud_outlook(g: &GameGraphicsSettings, body: &BodyScan) -> Option<CloudOutlook> {
    if !body.landable || body.planet_class.is_empty() {
        return None;
    }
    let Some(exo) = &body.exo else {
        let air = body.atmosphere.trim().to_ascii_lowercase();
        let airless = air.is_empty() || air == "none" || air.starts_with("no atmosphere");
        return (!airless).then_some(CloudOutlook::NoData { server: true });
    };
    if exo.composition.is_empty() && (exo.atmosphere_type.is_empty() || exo.atmosphere_type == "None") {
        return None;
    }
    // While they are off, what they would be at the lowest strength that draws any.
    let would = |strength: u8| planet_clouds::for_body(body, f32::from(strength.max(1)) / 100.0);
    let forecast = if g.planet_clouds { clouds_at(g, Some(body)) } else { would(g.planet_clouds_strength) };
    let words = |text: String, prefix: &str| text.strip_prefix(prefix).map(str::to_string).unwrap_or(text);
    Some(match forecast.source {
        // The scan has air but no pressure, or a type without its gas mix (before game 3.0).
        Err(planet_clouds::NoClouds::Airless) => CloudOutlook::NoData { server: false },
        Err(_) => CloudOutlook::Clear(words(forecast.summary(), "No clouds: ")),
        Ok(_) if !g.planet_clouds => CloudOutlook::Off(words(forecast.summary(), "Clouds: ")),
        Ok(_) => CloudOutlook::Clouds { forecast: words(forecast.summary(), "Clouds: "), fog: fog_words(&forecast) },
    })
}

/// When the ground fog of `forecast` shows (`edcas_fog.hlsl`'s own conditions), so a clear
/// day there isn't taken for a fault; `None` where it never fogs up.
fn fog_words(forecast: &Forecast) -> Option<&'static str> {
    (forecast.clouds.fog > 0.0).then_some("Ground fog in the low ground at night and while the sun is low, dark without lamps")
}

/// The smallest `x508` written: 0 would mean the shader's own softness.
const MIN_SOFTNESS: f32 = 0.01;

/// The `x509` written for no frost: the shader reads 0 as its own 1 (full strength), so "off" and 0 %
/// ask for a strength too small to see instead.
const MIN_FROST: f32 = 0.001;

/// A look setting in percent (0 to 300) as the factor it scales the forecast's value by.
fn look_scale(percent: u16) -> f32 {
    f32::from(percent.min(MAX_LOOK_PERCENT)) / 100.0
}

/// The clouds for `body` (where the commander is), given the settings: none while they
/// are off or the commander is at no scanned body; while off, the body's radius and air still.
fn clouds_at(g: &GameGraphicsSettings, body: Option<&BodyScan>) -> Forecast {
    if !g.planet_clouds {
        // The shade pass's switch stays the player's: a dust storm dims the ground through the same pass.
        return body.map_or(Forecast::AIRLESS, |b| {
            let mut bare = planet_clouds::for_body(b, 0.0).body_only();
            (bare.clouds.volumetric, bare.clouds.shadows) = (g.planet_clouds_volumetric, g.planet_cloud_shadows);
            bare
        });
    }
    let strength = f32::from(g.planet_clouds_strength) / 100.0;
    let mut forecast = body.map_or(Forecast::AIRLESS, |b| planet_clouds::for_body(b, strength));
    if forecast.source.is_ok() {
        let c = &mut forecast.clouds;
        c.volumetric = g.planet_clouds_volumetric;
        c.shadows = g.planet_cloud_shadows;
        c.thickness *= look_scale(g.planet_cloud_thickness);
        c.thickness_m *= look_scale(g.planet_cloud_thickness);
        // The shader reads x508 = 0 as its own default, so 0 % asks for the least it takes instead.
        c.softness = (c.softness * look_scale(g.planet_cloud_softness)).max(MIN_SOFTNESS);
        c.fog_depth_m = f32::from(g.planet_fog_depth.clamp(*FOG_DEPTH_RANGE.start(), *FOG_DEPTH_RANGE.end()));
        c.frost = if g.planet_canopy_frost && g.planet_canopy_frost_strength > 0 {
            (c.frost * look_scale(g.planet_canopy_frost_strength)).max(MIN_FROST)
        } else {
            MIN_FROST
        };
        c.lamp_glow = look_scale(g.planet_lamp_glow);
        if g.planet_fog {
            c.fog *= look_scale(g.planet_fog_density);
        } else {
            c.fog = 0.0;
        }
    }
    forecast
}

/// The wind-blown dust for `body` in `weather`, given the settings: none while it is off or the commander
/// is at no scanned body.
fn dust_at(g: &GameGraphicsSettings, body: Option<&BodyScan>, weather: &Weather) -> Dust {
    let wind = if g.planet_dust { look_scale(g.planet_dust_strength) } else { 0.0 };
    let dust = body.map_or(Dust::NONE, |b| planet_dust::in_weather(b, wind, weather));
    let reach_m = 1000.0 * f32::from(g.planet_dust_reach_km.clamp(*DUST_REACH_RANGE.start(), *DUST_REACH_RANGE.end()));
    // The lifted dust's height and steady part, and the grains, by their dials; a height of 0 % is the lowest the shader takes.
    let layer_m = (dust.layer_m * look_scale(g.planet_dust_height)).max(planet_dust::LOWEST_LAYER_M);
    Dust { reach_m, layer_m, steady: dust.steady * look_scale(g.planet_dust_steady), ..dust }
}

/// The ground detail for `body` (where the commander is), given the settings: none while it is
/// off or the body is unknown (a wrong kind of ground would be worse than the game's own).
fn detail_at(g: &GameGraphicsSettings, body: Option<&BodyScan>) -> Detail {
    match body.and_then(ground_type) {
        Some(ground) if g.ground_detail => Detail { ground: Some(ground), strength: look_scale(g.ground_detail_strength) },
        _ => Detail::NONE,
    }
}

/// The star's light at `near` (the body the game says the commander is close to; with none,
/// the arrival point), given the settings. Not the targeted body: marking a far star must not
/// move the light. In witch space (`jump` the class of the star being jumped to) that star's
/// colour, with the rainbow on it unless that is off: 3DMigoto's fade then slides out of the
/// rainbow into the new star's light at arrival, as the light comes up when the tunnel opens.
fn star_at(g: &GameGraphicsSettings, near: Option<&BodyScan>, lists: &[&[BodyScan]], jump: Option<&str>) -> StarLight {
    if !g.star_light {
        return StarLight::NONE;
    }
    let strength = look_scale(g.star_light_strength());
    match jump {
        Some(class) => StarLight { rainbow: g.star_light_rainbow, ..star_light::of_class(class, strength) },
        None => star_light::at(near, lists, strength),
    }
}

/// How fast a storm's patch travels east on `body`, radians a second: with the weather of its belt
/// (`edcas_clouds.hlsl` `weatherTurn`: [`planet_clouds::REGION_DRIFT`] of the cloud layer's wind; of 20 m/s
/// where the body has no clouds). From the body alone, whatever the settings: the storm is at the same place for
/// every player (the review of 2026-12-28: with the clouds switched off it stood up to a third of the way round).
fn storm_turn(body: Option<&BodyScan>, weather: &Weather) -> f64 {
    let Some(radius) = body.map(|b| f64::from(b.radius)).filter(|r| *r > 0.0) else { return 0.0 };
    let forecast = body.map_or(Forecast::AIRLESS, |b| planet_clouds::for_body(b, 1.0));
    let wind = if forecast.clouds.wind_ms > 0.0 { f64::from(forecast.clouds.wind_ms) } else { 20.0 };
    forecast.clouds.belts.turn_at(weather.storm_latitude()) * planet_clouds::REGION_DRIFT * wind / radius
}

/// What the settings want for `body` (the one at or targeted) and `near` (the one the game
/// says the commander is close to); `lists` are the bodies known of the system (the journal's
/// and the server's), for the stars that light it; `weather` is the one at `body`.
fn look_at(g: &GameGraphicsSettings, body: Option<&BodyScan>, near: Option<&BodyScan>, lists: &[&[BodyScan]], jump: Option<&str>, weather: &Weather) -> Look {
    // The body's rows are the weather outside a storm; the storm's patch says what differs inside it.
    let outside = weather.outside();
    let mut dust = dust_at(g, body, &outside);
    let forecast = clouds_at(g, body);
    if let (Some(b), Some(patch)) = (body, weather.patch(storm_turn(body, weather))) {
        let inside = dust_at(g, body, weather);
        let cover = f64::from(forecast.clouds.coverage);
        // The ratios against the values as they are written (3 and 4 decimals): on very thin air the rounding is a
        // fifth of the value. Without dust (switched off, or none here) the patch still thins the low clouds.
        let (written, written_haze) = ((dust.strength * 1e3).round() / 1e3, (dust.haze * 1e4).round() / 1e4);
        let dusty = written > 0.0 && written_haze > 0.0;
        if b.radius > 0.0 && (dusty || cover > 0.0) {
            let clouds = if cover > 0.0 { f64::from(forecast.in_weather(weather).coverage) / cover } else { 1.0 };
            let (centre, radius) = (patch.centre().map(|v| v as f32), patch.radius as f32);
            dust.storm = if dusty {
                StormPatch { centre, radius, dust: inside.strength / written, haze: inside.haze / written_haze, activity: inside.activity, clouds: clouds as f32, layer_m: inside.layer_m, steady: inside.steady }
            } else {
                StormPatch { centre, radius, clouds: clouds as f32, ..StormPatch::NONE }
            };
        }
    }
    // The aurora stands by the air's scale height, which the clouds' forecast works out with or without clouds.
    let aurora = match body {
        Some(b) if g.planet_aurora => aurora::for_body(b, lists, forecast.clouds.scale_height_m, look_scale(g.planet_aurora_strength)),
        _ => Aurora::NONE,
    };
    let clouds = forecast.in_weather(&outside);
    let disc = if g.black_holes { black_hole::at(near, lists) } else { black_hole::Disc::NONE };
    Look { tint: tint_at(g, body), clouds, dust, aurora, detail: detail_at(g, body), star: star_at(g, near, lists, jump), keep_air: g.analysis_air, hud: HudLook::of(g), disc, post: PostLook::of(g), panel: PanelLook::NONE, cuppy: CuppyLook::of(g), load_stars: crate::shader_mods::LoadStars::NONE }
}

/// What the GUI and the journal reader hand to the background thread. Each part is its
/// own lock so none of them waits on another; the thread takes them in this order.
pub struct Feed {
    config: Mutex<Config>,
    /// Where the commander is and the bodies the journal reader knows; the reader fills it.
    place: Arc<Mutex<Place>>,
    /// The current system's bodies from the server, for those the journal never scanned.
    api_bodies: Mutex<Vec<BodyScan>>,
    /// The server's bodies of the system a jump goes to, asked for at its countdown: a black hole's disc fades in
    /// over 4 s, so it starts in witch space (2026-12-17, the owner at GRS 1915+105: Elite's own hole for seconds,
    /// then "suddenly" the disc). They stand in for `api_bodies` at arrival until those are there.
    next_bodies: Mutex<(i64, Vec<BodyScan>)>,
    /// The commander's finds per body, as the journal scan of the GUI keeps them
    /// ([`crate::body_finds::Finds::handle`]); the info panel shows the samples taken.
    finds: Mutex<Option<FindsHandle>>,
    /// The last Todo entry whose materials got complete, counted up with each.
    complete: Mutex<(u64, String)>,
    /// What the black hole effects do where the commander is ([`black_hole::status`]); the writer sets it.
    black_hole_status: Mutex<String>,
}

type FindsHandle = Arc<Mutex<Arc<crate::body_finds::BodyFinds>>>;

/// The settings the writer depends on.
#[derive(Clone)]
struct Config {
    graphics: GameGraphicsSettings,
    journal_directory: String,
}

impl Config {
    fn of(settings: &Settings) -> Self {
        Config { graphics: settings.game_graphics.clone(), journal_directory: settings.journal_reader.journal_directory.clone() }
    }
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Feed {
    pub fn new(settings: &Settings) -> Self {
        Feed { config: Mutex::new(Config::of(settings)), place: Arc::default(), api_bodies: Mutex::default(), next_bodies: Mutex::default(), finds: Mutex::default(), complete: Mutex::default(), black_hole_status: Mutex::default() }
    }

    /// The current settings; picked up at the thread's next tick.
    pub fn set_settings(&self, settings: &Settings) {
        *locked(&self.config) = Config::of(settings);
    }

    /// The bodies the server knows of the current system.
    pub fn set_api_bodies(&self, bodies: &[BodyScan]) {
        *locked(&self.api_bodies) = bodies.to_vec();
    }

    /// The bodies the server knows of the system `address` a jump goes to.
    pub fn set_next_bodies(&self, address: i64, bodies: &[BodyScan]) {
        *locked(&self.next_bodies) = (address, bodies.to_vec());
    }

    /// Where the journal reader publishes where the commander is.
    pub fn place(&self) -> Arc<Mutex<Place>> {
        Arc::clone(&self.place)
    }

    /// A Todo entry's materials are all there now.
    pub fn materials_complete(&self, what: String) {
        let mut last = locked(&self.complete);
        *last = (last.0 + 1, what);
    }

    /// The finds' journal scan; `None` while there is none.
    pub fn set_finds(&self, finds: Option<FindsHandle>) {
        *locked(&self.finds) = finds;
    }
}

/// Runs the writer on its own thread, so the values follow the game also while the GUI
/// has no window to draw (on Wayland a hidden window gets no frames). The GUI only feeds
/// it ([`Self::sync`], [`Self::set_api_bodies`]); the journal reader fills [`Self::place`].
pub struct GroundTint {
    feed: Arc<Feed>,
    /// Dropping it (or sending) stops the thread, which then resets the file.
    stop: Option<mpsc::Sender<()>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl GroundTint {
    pub fn start(settings: &Settings) -> Self {
        let feed = Arc::new(Feed::new(settings));
        let (stop, stopped) = mpsc::channel::<()>();
        let thread_feed = Arc::clone(&feed);
        let handle = thread::Builder::new()
            .name("planet-params".into())
            .spawn(move || {
                let mut updater = Updater::default();
                loop {
                    tick(&thread_feed, &mut updater, |body| weather::at(body, weather::now()));
                    // A message or the sender going away both mean: stop.
                    if !matches!(stopped.recv_timeout(TICK), Err(mpsc::RecvTimeoutError::Timeout)) {
                        break;
                    }
                }
                // `updater` drops here, after the last tick: the file is reset before
                // the thread ends, which `GroundTint::drop` waits for.
            })
            .map_err(|e| warn!("Planet params: can't start the writer thread: {e}"))
            .ok();
        GroundTint { feed, stop: Some(stop), handle }
    }

    /// Hands over the current settings. Cheap; called every frame.
    pub fn sync(&self, settings: &Settings) {
        self.feed.set_settings(settings);
    }

    pub fn set_api_bodies(&self, bodies: &[BodyScan]) {
        self.feed.set_api_bodies(bodies);
    }

    pub fn set_next_bodies(&self, address: i64, bodies: &[BodyScan]) {
        self.feed.set_next_bodies(address, bodies);
    }

    /// Lets Cuppy tell that a Todo entry's materials are complete.
    pub fn materials_complete(&self, what: String) {
        self.feed.materials_complete(what);
    }

    /// Hands over the finds' journal scan. Cheap; called every frame.
    pub fn set_finds(&self, finds: Option<FindsHandle>) {
        self.feed.set_finds(finds);
    }

    /// What the black hole effects do where the commander is, as the writer last saw it; empty while they are off or
    /// no black hole or neutron star of the system is known.
    pub fn black_hole_status(&self) -> String {
        locked(&self.feed.black_hole_status).clone()
    }

    /// Where the journal reader publishes where the commander is.
    pub fn place(&self) -> Arc<Mutex<Place>> {
        self.feed.place()
    }

    /// The body the commander is at (Status.json's body, else the targeted one), when the scan is known.
    fn body_here(journal: &JournalData) -> Option<&BodyScan> {
        body_here(journal.body_name_here(), &[&journal.bodies])
    }

    /// The clouds for the body the commander is at, given the settings: none while they
    /// are off or the commander is at no scanned body.
    pub fn wanted_clouds(settings: &Settings, journal: &JournalData) -> Forecast {
        clouds_at(&settings.game_graphics, Self::body_here(journal))
    }

    /// What the clouds at the commander's body come to, and whether it fogs up, for the
    /// settings; empty while they are off or the commander is at no scanned body.
    pub fn cloud_status(settings: &Settings, journal: &JournalData) -> String {
        if !settings.game_graphics.planet_clouds || Self::body_here(journal).is_none() {
            return String::new();
        }
        let forecast = Self::wanted_clouds(settings, journal);
        let summary = forecast.summary();
        if forecast.source.is_err() {
            return summary;
        }
        let fog = fog_words(&forecast).map_or("no ground fog here".to_string(), |f| f.to_lowercase());
        format!("{summary} · {fog}")
    }

    /// The weather at the commander's body at `unix_s`, for the settings; empty while neither the clouds nor
    /// the dust are on, or there is no body with air here.
    pub fn weather_status(settings: &Settings, journal: &JournalData, unix_s: f64) -> String {
        let g = &settings.game_graphics;
        match Self::body_here(journal) {
            Some(body) if (g.planet_clouds || g.planet_dust) && weather::has_air(body) => {
                let weather = weather::at(body, unix_s);
                let here = journal.status.latitude.zip(journal.status.longitude);
                weather.status(here, storm_turn(Some(body), &weather))
            }
            _ => String::new(),
        }
    }
}

impl Drop for GroundTint {
    /// Stops the thread and waits until it has reset the file.
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// The bodies known where the commander is: the journal's, and the server's or, at arrival until those are there, the
/// ones asked for ahead.
fn known_bodies<'a>(place: &'a Place, api: &'a [BodyScan], next: &'a (i64, Vec<BodyScan>)) -> [&'a [BodyScan]; 2] {
    let arrived = api.is_empty() && next.0 != 0 && next.0 == place.system_address;
    [&place.bodies, if arrived { &next.1 } else { api }]
}

/// In witch space, the disc of the system jumped to, when its bodies are there.
fn next_disc(place: &Place, next: &(i64, Vec<BodyScan>)) -> Option<black_hole::Disc> {
    (place.jump.is_some() && next.0 != 0 && place.jump_system == Some(next.0)).then(|| black_hole::at(None, &[&next.1]))
}

/// One tick of the background thread: looks at the settings and where the commander is
/// and writes the file when that changed. Everything the thread does, bar the sleeping. `weather_of` is the
/// weather at a body now.
pub fn tick(feed: &Feed, updater: &mut Updater, weather_of: impl Fn(&BodyScan) -> Weather) {
    let config = locked(&feed.config).clone();
    let dir = game_dir_of(&config.graphics.game_folder, &config.journal_directory).filter(|d| installed(d));
    let cuppy = config.graphics.cuppy;
    let (body_name, wanted, panel, gui_focus, flight) = {
        let place = locked(&feed.place);
        let api = locked(&feed.api_bodies);
        let next = locked(&feed.next_bodies);
        let lists = known_bodies(&place, &api, &next);
        let body = body_here(&place.body_name, &lists);
        let near = body_here(&place.near_body_name, &lists);
        // The copy's files are looked at only at a black hole.
        let at_hole = config.graphics.black_holes && black_hole::lens_body(near, &lists).is_some_and(black_hole::is_black_hole);
        let copy = match dir.as_deref() {
            Some(d) if at_hole => crate::shader_mods::lens_copy(d),
            _ => black_hole::LensCopy::NotInstalled,
        };
        let said = black_hole::status(config.graphics.black_holes, near, &lists, copy);
        let mut status = locked(&feed.black_hole_status);
        if *status != said {
            if !said.is_empty() {
                info!("Black hole here: {said}");
            }
            *status = said;
        }
        drop(status);
        updater.note_body(&place.body_name, body, &config.graphics);
        // The commander's own scans only: the server's bodies carry no value.
        // Close to a body: that body. Else the system's bodies worth mapping.
        let panel = if config.graphics.info_panel {
            let parts = &config.graphics.info_panel_parts;
            let finds = locked(&feed.finds).as_ref().map(|f| Arc::clone(&locked(f)));
            let found = finds.as_deref().map_or(&[][..], |f| f.on(place.system_address, near.map_or(-1, |b| b.body_id)));
            let planet = near.and_then(|b| info_panel::planet(&place, b, found, parts));
            // Near a planet its own facts fill the panel: the line stands in the system's view only.
            let content = match planet {
                Some(content) => Some(content),
                None => info_panel::with_undiscovered(info_panel::system(&place, finds.as_deref(), parts), info_panel::undiscovered(&place, parts)),
            };
            let radius = near.map_or(0.0, |b| f64::from(b.radius));
            // Only on the body the samples were taken on.
            let sampling = place.sampling.as_ref().filter(|s| near.is_some_and(|b| s.body_id.is_none_or(|id| id == b.body_id)));
            let content = if parts.sample { info_panel::with_sample(content, info_panel::sample(sampling, place.stand.as_ref(), radius)) } else { content };
            if parts.fuel_star { info_panel::with_route(content, &place) } else { content }
        } else {
            None
        };
        let panel = panel.map(|content| info_panel::Content { paint: info_panel::paint_of(&config.graphics), ..content });
        let weather = body.map_or(Weather::CALM, |b| updater.hold_wind(b, weather_of(b)));
        let mut look = look_at(&config.graphics, body, near, &lists, place.jump.as_deref(), &weather);
        // The sand grains round a commander on foot outside, and past the windows of a ship, a vehicle and the Nomad's cabin.
        let seat = planet_dust::Seat::of(&place.status, updater.lander.holds(&place.status));
        look.dust = look.dust.seen_from(seat, look_scale(config.graphics.planet_dust_grains));
        // In witch space the next system's hole already, so its disc is there on arrival.
        if let Some(disc) = next_disc(&place, &next).filter(|_| config.graphics.black_holes) {
            look.disc = disc;
        }
        (place.body_name.clone(), look, panel, place.gui_focus, cuppy.enabled.then(|| Flight { complete: locked(&feed.complete).clone(), ..Flight::of(&place) }))
    };
    // EDCAS's lens only with the star lens's copy running in the game (else Elite's stars stand in the physical shadow).
    let mut wanted = wanted;
    if let Some(d) = dir.as_deref() {
        let lens = crate::shader_mods::black_hole_lens(d, wanted.disc.hole);
        (wanted.disc.hole, wanted.load_stars) = (lens.on, lens.load);
    }
    // The info panel: its picture first, then the switch, so it never shows another content's picture.
    if let (Some(d), Some(content)) = (dir.as_deref(), &panel) {
        wanted.panel = PanelLook { shown: updater.panel.step(d, content), place: info_panel::place_of(&config.graphics), size: info_panel::size_of(content) };
    }
    // Cuppy, only where its bubble can show: a line's picture is written here, its number below.
    match (dir.as_deref(), &flight) {
        (Some(d), Some(flight)) if updater.cuppy.can_show(d, Instant::now()) => {
            updater.cuppy.step(Instant::now(), d, Path::new(config.journal_directory.trim()), cuppy, flight, &mut wanted.cuppy);
        }
        _ => {
            updater.cuppy.rest();
            wanted.cuppy = CuppyLook::NONE;
        }
    }
    // The temporal anti-aliasing only where it can run (EDCAS's DLL with the camera's shift, no ED-UP temporal
    // anti-aliasing, not in VR): a temporal filter without the shift only blurs, and two must never run together.
    if wanted.post.taa {
        wanted.post.taa = dir.as_deref().is_some_and(|d| updater.taa_gate(d) == crate::post_effects::TaaGate::Ready);
    }
    // Also with the filter off: `edcas.ini` keeps the info panel and Cuppy off the maps by it (0.43.480).
    wanted.post.map = crate::post_effects::map_open(gui_focus);
    let keep_tint_on_close = config.graphics.ground_tint && config.graphics.ground_tint_mode == TintMode::Fixed;
    updater.step(dir.as_deref(), keep_tint_on_close, &body_name, wanted);
}

/// Keeps the values file in step with what is wanted. Resets the file when dropped.
#[derive(Default)]
pub struct Updater {
    /// The last scanned body the commander was at, and the wind's factor there at the arrival ([`Self::hold_wind`]).
    arrival: Option<(String, f64)>,
    /// Where the Nomad stands, for its cabin.
    lander: planet_dust::Lander,
    /// The body last logged by [`Self::note_body`].
    noted_body: Option<String>,
    /// What the file was last asked to hold (ours), once known.
    target: Option<Look>,
    written: Option<Written>,
    /// The in-game info panel's picture file.
    panel: info_panel::Writer,
    /// Cuppy, the flight companion.
    cuppy: Companion,
    /// The temporal anti-aliasing's gate for a game folder and when it was looked at ([`Self::taa_gate`]).
    taa: Option<(PathBuf, Instant, crate::post_effects::TaaGate)>,
}

/// The file and the values last written to it.
struct Written {
    path: PathBuf,
    ours: Vec<(&'static str, String)>,
    /// A fixed colour stays when EDCAS closes; a planet's tint and clouds don't.
    keep_tint_on_close: bool,
    /// The last write failed, so a broken folder is reported once, not every tick.
    failing: bool,
}

impl Updater {
    /// `weather` at `body` with the wind rows' factor of the arrival there: a wind that changes while the
    /// commander looks moves the whole pattern ([`crate::weather`]).
    fn hold_wind(&mut self, body: &BodyScan, weather: Weather) -> Weather {
        match &self.arrival {
            Some((name, drift)) if *name == body.body_name => weather.with_drift(*drift),
            _ => {
                info!("{} at '{}'", weather.line(), body.body_name);
                self.arrival = Some((body.body_name.clone(), weather.drift));
                weather
            }
        }
    }

    /// [`crate::shader_mods::taa_gate`] for `dir`, looked at again after 5 s: it reads the DLL (megabytes), and
    /// this runs four times a second. An Update or Repair counts within 5 s.
    fn taa_gate(&mut self, dir: &Path) -> crate::post_effects::TaaGate {
        match &self.taa {
            Some((d, at, gate)) if d == dir && at.elapsed() < Duration::from_secs(5) => *gate,
            _ => {
                let gate = crate::shader_mods::taa_gate(dir);
                if self.taa.as_ref().is_none_or(|(d, _, was)| d != dir || *was != gate) {
                    info!("Temporal anti-aliasing in {}: {gate:?}", dir.display());
                }
                self.taa = Some((dir.to_path_buf(), Instant::now(), gate));
                gate
            }
        }
    }

    /// Logs the body the commander is at once per change (2026-11-08: a tester's "no clouds"
    /// or wrong tint could not be told from the log without knowing what the scan held):
    /// its scan data as far as `BodyScan` has it, and, when the forecast gives no clouds,
    /// why. Whether the mods are installed does not matter, the log is for diagnosing that too.
    pub fn note_body(&mut self, body_name: &str, body: Option<&BodyScan>, graphics: &GameGraphicsSettings) {
        if self.noted_body.as_deref() == Some(body_name) {
            return;
        }
        self.noted_body = Some(body_name.to_string());
        if body_name.is_empty() {
            info!("Body here: none (not at a body, or Status.json names none)");
            return;
        }
        let Some(b) = body else {
            info!("Body here: '{body_name}', but no scan of it is known (journal or server): no tint, clouds or detail without one");
            return;
        };
        let (atmosphere, pressure) = b.exo.as_ref().map_or(("no scan data".to_string(), "unknown".to_string()), |e| {
            (e.atmosphere_type.clone(), format!("{:.0} Pa", e.surface_pressure))
        });
        info!(
            "Body here: '{body_name}', class '{}', atmosphere '{atmosphere}', surface pressure {pressure}, temperature {:.0} K, landable {}",
            b.planet_class, b.surface_temperature, b.landable
        );
        if !graphics.planet_clouds {
            info!("Clouds for '{body_name}': switched off in the settings");
        } else if let Err(why) = clouds_at(graphics, Some(b)).source {
            let why = match why {
                planet_clouds::NoClouds::Airless => "no atmosphere, or the scan has no atmosphere data",
                planet_clouds::NoClouds::NothingFreezes => "there is air but none of its gases freeze into clouds",
                planet_clouds::NoClouds::TooWarm => "every gas that could is too warm to freeze at any height, or more than 90 K above its frost point",
            };
            info!("Clouds for '{body_name}': none, {why}");
        }
    }

    /// Writes `wanted` to the file when it differs from what was written. `dir` is the game
    /// folder when the mod is installed in it; without one nothing is written. 3DMigoto
    /// fades from the old values to the new ones.
    pub fn step(&mut self, dir: Option<&Path>, keep_tint_on_close: bool, body_name: &str, wanted: Look) {
        let Some(dir) = dir else { return };
        let path = dir.join(PARAMS_FILE);

        if self.target != Some(wanted) {
            let target: Vec<_> = wanted.assignments().iter().map(|(n, v)| format!("{n}={v}")).collect();
            let ground = wanted.detail.ground.map_or("no detail", GroundType::name);
            info!("Planet params for '{body_name}' ({ground}): {}", target.join(" "));
            self.target = Some(wanted);
        }

        let ours = wanted.assignments();
        let mut failing = false;
        if let Some(w) = &mut self.written {
            if w.path == path && w.ours == ours {
                w.keep_tint_on_close = keep_tint_on_close;
                return;
            }
            failing = w.failing;
        }
        let text = params_text(&std::fs::read_to_string(&path).unwrap_or_default(), &wanted);
        // Remembered either way, so a broken folder isn't retried (and reported) with every value.
        let failed = write_atomically(&path, &text).map_err(|e| {
            if !failing {
                warn!("Planet params: can't write {}: {e}", path.display());
            }
        });
        self.written = Some(Written { path, ours, keep_tint_on_close, failing: failed.is_err() });
    }
}

impl Drop for Updater {
    /// Without EDCAS running nobody would change a planet's tint, clouds, dust or ground detail
    /// at the next planet, nor the star's light (or the witch-space rainbow) at the next system,
    /// so they go; a fixed colour stays, and so do the HUD's colours and the post effects,
    /// choices of the player's that no place changes.
    fn drop(&mut self) {
        if let Some(w) = &self.written {
            let tint = if w.keep_tint_on_close { self.target.map_or(Tint::NONE, |t| t.tint) } else { Tint::NONE };
            let reset = Look { tint, hud: self.target.map_or(HudLook::NONE, |t| t.hud), post: self.target.map_or(PostLook::NONE, |t| t.post), ..Look::NONE };
            if w.ours != reset.assignments() {
                let text = params_text(&std::fs::read_to_string(&w.path).unwrap_or_default(), &reset);
                let _ = write_atomically(&w.path, &text);
            }
        }
    }
}

/// Replaces the file in one step, so 3DMigoto never reads it half-written.
fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests;
