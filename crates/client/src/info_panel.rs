//! The in-game info panel: a small picture EDCAS paints and the game shows over its own frame,
//! so the commander sees it while flying, on one monitor too.
//!
//! EDCAS writes the picture as raw RGBA8 (512 x 512, straight alpha, as it goes to the display)
//! to `ShaderFixes/edcas_info_panel.rgba`. EDCAS's 3DMigoto build loads that file into a texture
//! again whenever it changes (`live_file`, `scripts/ed-shader/3dmigoto`), and
//! `edcas_info_panel.hlsl` lays it over the back buffer at the frame's end while
//! `$info_panel` is 1 (`edcas.ini`). The switch, the panel's place (`x620`, `y620`) and its size
//! in the picture (`z620`, `w620`) go
//! through the values file like every other value ([`crate::ground_tint`], whose thread also
//! runs this).
//!
//! The picture is drawn by egui off screen, with the client's own fonts, and turned into
//! pixels by a small rasteriser here: no window and no graphics card are needed, so it works
//! on the writer's background thread.
//!
//! It is drawn in the manner of Elite's own HUD panels and in the HUD's colour ([`hud_colour`]).
//!
//! What it shows: close to a planet (the game names a body in orbital cruise, landed and on
//! foot) that planet's facts and its life ([`planet`]); else the bodies of the current system
//! that are worth mapping and not yet mapped ([`worth_mapping`]); under either, with a route
//! plotted, the next star on it to scoop fuel at ([`fuel_stop`]); and, away from a planet, a
//! line first when nobody has been to the system before ([`undiscovered`]). A body with life
//! signals in the system's list shows its distance or, as chosen ([`LifeShows`]), the range of
//! what its life can pay ([`life_range`]). With nothing to show the
//! panel is off. While a species is being sampled, the distance to the samples taken and a
//! compass stand over the rows ([`sample`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;
use eframe::egui::epaint::{ClippedPrimitive, ImageData, Primitive, TextureId};
use eframe::egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Vec2};
use tracing::warn;

use crate::gui::theme;
use edcas_common::format::group_thousands as thousands;
use edcas_common::exploration::FIRST_FOOTFALL;
use edcas_common::exobiology::{all_species, closest_species, genus_name, possible_species, sort_by_likelihood, BodyFacts, Species};

use crate::body_finds::{BodyFinds, Find, FindKind};
use crate::journal_reader::{undiscovered_system, BodyScan, Place, RouteStop, Sampling, Stand};
use crate::settings::game_graphics::{FadeWay, GameGraphicsSettings, LifeShows, PanelParts, PartLook};

/// The picture's file in the game folder.
pub const FILE: &str = "ShaderFixes/edcas_info_panel.rgba";

/// The picture's width and height in pixels, as `[ResourceEdcasInfoPanel]` in `edcas.ini`
/// declares the texture: the DLL reads the file only when it is exactly this size.
pub const SIZE: usize = 512;

/// The switch in the values file.
pub const SWITCH: &str = "$\\ShaderFixes\\edcas.ini\\info_panel";

/// A body is listed from this estimated value on (credits, mapped with the efficiency
/// bonus): below it a detour for the probes rarely pays.
pub const MIN_MAPPED_VALUE: i64 = 500_000;

/// The most bodies listed; the rest are counted in the foot line.
const MAX_ROWS: usize = 6;

/// The most bodies with life signals listed in the system's list.
const MAX_SIGNAL_ROWS: usize = 4;

/// The most kinds of life listed for a planet, under its facts.
const MAX_LIFE_ROWS: usize = 6;

/// What the panel shows. Two equal contents are the same picture, so it is only painted
/// and written again when this changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    pub title: String,
    pub rows: Vec<Row>,
    pub foot: String,
    /// The colour of the lines and the text ([`paint_of`]).
    pub paint: Paint,
    /// Over the rows while a species is being sampled ([`sample`]).
    pub sample: Option<Sample>,
}

/// The way to the next sample of a species: how far the commander is from the samples taken,
/// what the species needs, and a compass.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// "312 / 500 m", or "Far enough" with the distance.
    pub distance: String,
    /// The species.
    pub note: String,
    /// The samples taken of it so far, drawn as dots after the species.
    pub taken: u8,
    /// The next sample can be taken here.
    pub far_enough: bool,
    /// The way the commander faces, degrees from north.
    pub heading: i32,
    /// Where the samples taken lie, degrees from north.
    pub marks: Vec<i32>,
}

/// The panel's colour: one, or one that fades into a second across the panel (left to
/// right) or up it (bottom to top), as a part of the HUD can
/// ([`crate::settings::game_graphics::PartSetting`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub colour: [u8; 3],
    pub fade: Option<([u8; 3], FadeWay)>,
}

impl Paint {
    pub const fn plain(colour: [u8; 3]) -> Self {
        Paint { colour, fade: None }
    }

    /// The colour at a place of the panel, `across` and `up` each 0 to 1.
    fn at(&self, across: f32, up: f32) -> [f32; 3] {
        let first = self.colour.map(|c| f32::from(c) / 255.0);
        let Some((second, way)) = self.fade else { return first };
        let t = if way == FadeWay::Up { up } else { across }.clamp(0.0, 1.0);
        std::array::from_fn(|i| first[i] + (f32::from(second[i]) / 255.0 - first[i]) * t)
    }
}

/// One body of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The body's name without the system's, as the system map shows it ("B 3 a").
    pub name: String,
    pub kind: String,
    /// Light seconds from the arrival star.
    pub distance: String,
    pub value: String,
    /// A plant the commander found: the samples taken of it (0 to 3), drawn as three dots in
    /// place of `kind`, as the explorer page's Life list has them.
    pub dots: Option<u8>,
}

/// The switch and the place as the values file takes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelLook {
    pub shown: bool,
    /// Across and down, 0 to 1 over the room the panel has in the picture.
    pub place: [f32; 2],
    /// The panel's width and height in the picture's pixels, from its top left corner: what
    /// the shader places and draws (the rest of the picture is empty).
    pub size: [f32; 2],
}

impl PanelLook {
    pub const NONE: PanelLook = PanelLook { shown: false, place: [1.0, 0.3], size: [WIDTH, 150.0] };

    /// The values file's lines: the switch always, the place and size only while shown (they
    /// then stay as they were in the file).
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        let mut ours = vec![(SWITCH, u8::from(self.shown).to_string())];
        if self.shown {
            ours.extend([("x620", format!("{:.3}", self.place[0])), ("y620", format!("{:.3}", self.place[1]))]);
            ours.extend([("z620", format!("{:.0}", self.size[0])), ("w620", format!("{:.0}", self.size[1]))]);
        }
        ours
    }
}

/// The current system's bodies worth mapping and not yet mapped by the commander, the nearest
/// to the arrival star first (the journal gives no distance to the ship); with more than
/// [`MAX_ROWS`] the most valuable are the ones listed. `None` when there is none. `system` is the system's name, cut from the
/// front of the bodies' names.
pub fn worth_mapping(system: &str, bodies: &[BodyScan]) -> Option<Content> {
    let mut worth: Vec<(i64, &BodyScan)> = bodies
        .iter()
        .filter(|b| b.mapped.is_none())
        .filter_map(|b| b.value.filter(|v| v.mappable()).map(|v| (v.credits(Some(true)), b)))
        .filter(|(credits, _)| *credits >= MIN_MAPPED_VALUE)
        .collect();
    if worth.is_empty() {
        return None;
    }
    worth.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.body_name.cmp(&b.1.body_name)));
    let total: i64 = worth.iter().map(|(credits, _)| credits).sum();
    let more = worth.len().saturating_sub(MAX_ROWS);
    worth.truncate(MAX_ROWS);
    worth.sort_by(|a, b| a.1.distance_from_arrival_ls.total_cmp(&b.1.distance_from_arrival_ls));
    let rows = worth
        .iter()
        .map(|(credits, b)| Row {
            dots: None,
            name: short_name(system, &b.body_name),
            kind: kind(b),
            distance: format!("{} ls", thousands(b.distance_from_arrival_ls.round() as i64)),
            value: millions(*credits),
        })
        .collect();
    let foot = if more > 0 { format!("+{more} more · {} in all · estimates", millions(total)) } else { format!("{} in all · estimates", millions(total)) };
    Some(Content { title: "WORTH MAPPING".to_string(), rows, foot, paint: Paint::plain(ELITE_ORANGE), sample: None })
}

/// The star classes a fuel scoop fills at: the main sequence and its giants (K G B F O A M).
pub fn scoopable(star_class: &str) -> bool {
    let class = star_class.split('_').next().unwrap_or_default();
    matches!(class, "K" | "G" | "B" | "F" | "O" | "A" | "M")
}

/// The row for the next star on the plotted route to scoop fuel at: how many jumps ahead,
/// its class, its system and the way there in light years along the route. A route without
/// one says so. `None` without a route ahead.
pub fn fuel_stop(ahead: &[RouteStop], from: Option<[f32; 3]>) -> Option<Row> {
    if ahead.is_empty() {
        return None;
    }
    let jumps = |n: usize| if n == 1 { "1 jump".to_string() } else { format!("{n} jumps") };
    let Some(i) = ahead.iter().position(|s| scoopable(&s.star_class)) else {
        return Some(Row { dots: None, name: "No fuel star".to_string(), kind: format!("On the route · {} left", jumps(ahead.len())), value: String::new(), distance: String::new() });
    };
    let leg = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
    let mut way = from.map(|p| leg(p, ahead[0].pos));
    for pair in ahead[..=i].windows(2) {
        way = way.map(|w| w + leg(pair[0].pos, pair[1].pos));
    }
    let name = if i == 0 { "Fuel star · next jump".to_string() } else { format!("Fuel star · {}", jumps(i + 1)) };
    Some(Row { dots: None, name, kind: ahead[i].name.clone(), value: ahead[i].star_class.replace('_', " "), distance: way.map(|w| format!("{w:.0} ly")).unwrap_or_default() })
}

/// The content with the route's fuel star as its last row ([`fuel_stop`]); with nothing else
/// to show, a panel of that row alone. `None` when there is neither.
pub fn with_route(content: Option<Content>, place: &Place) -> Option<Content> {
    let Some(row) = fuel_stop(&place.route_ahead, place.position) else { return content };
    Some(match content {
        Some(mut content) => {
            content.rows.push(row);
            content
        }
        None => Content { title: "Route".to_string(), rows: vec![row], foot: String::new(), paint: Paint::plain(ELITE_ORANGE), sample: None },
    })
}

/// The row that says nobody has been to the system before ([`crate::journal_reader::undiscovered_system`]).
/// `None` while the system is not known to be new, and with the part switched off.
pub fn undiscovered(place: &Place, parts: &PanelParts) -> Option<Row> {
    if !parts.undiscovered || place.jump.is_some() || !undiscovered_system(&place.bodies, place.populated) {
        return None;
    }
    Some(Row { dots: None, name: "Undiscovered system".to_string(), kind: String::new(), value: String::new(), distance: String::new() })
}

/// The content with the undiscovered-system row first; with nothing else to show, a panel of
/// that row alone.
pub fn with_undiscovered(content: Option<Content>, row: Option<Row>) -> Option<Content> {
    let Some(row) = row else { return content };
    Some(match content {
        Some(mut content) => {
            content.rows.insert(0, row);
            // The list is no longer only what is worth mapping.
            content.title = "System".to_string();
            content
        }
        None => Content { title: "System".to_string(), rows: vec![row], foot: String::new(), paint: Paint::plain(ELITE_ORANGE), sample: None },
    })
}

/// How far apart (m) the samples of a genus must be taken, as the genetic sampler shows it
/// (the codex articles' table); `None` for a genus it does not know.
fn colony_range(genus: &str) -> Option<u32> {
    edcas_common::codex::articles::families().iter().find(|f| f.genus == Some(genus)).and_then(|f| f.colony_range_m)
}

/// Metres and the compass bearing (degrees from north, east 90) from `stand` to a sample at
/// `point` (latitude, longitude in degrees). Over the few hundred metres between samples the
/// ground counts as flat.
fn way_to(stand: &Stand, point: [f64; 2], radius: f64) -> (f64, f64) {
    let north = (point[0] - stand.latitude).to_radians();
    let mut east = point[1] - stand.longitude;
    east = (east + 540.0).rem_euclid(360.0) - 180.0;
    let east = east.to_radians() * stand.latitude.to_radians().cos();
    (radius * north.hypot(east), east.atan2(north).to_degrees().rem_euclid(360.0))
}

/// The sample block for a species being sampled: the distance to the nearest sample taken,
/// against what its genus needs, and where the samples lie. `None` while no species is being
/// sampled, the samples' places are not known (taken before EDCAS ran), or the game gives no
/// position. `radius` is the body's from its scan, for when the game's own is missing.
pub fn sample(sampling: Option<&Sampling>, stand: Option<&Stand>, radius: f64) -> Option<Sample> {
    let (sampling, stand) = (sampling.filter(|s| !s.points.is_empty())?, stand?);
    let radius = if stand.radius > 0.0 { stand.radius } else { radius };
    if radius <= 0.0 {
        return None;
    }
    let ways: Vec<(f64, f64)> = sampling.points.iter().map(|p| way_to(stand, *p, radius)).collect();
    let nearest = ways.iter().map(|w| w.0).fold(f64::INFINITY, f64::min);
    let needed = colony_range(&sampling.genus);
    let far_enough = needed.is_some_and(|n| nearest >= f64::from(n));
    let distance = match needed {
        Some(_) if far_enough => format!("Far enough · {nearest:.0} m"),
        Some(n) => format!("{nearest:.0} / {n} m"),
        None => format!("{nearest:.0} m"),
    };
    Some(Sample {
        distance,
        note: sampling.name.clone(),
        taken: sampling.points.len().min(3) as u8,
        far_enough,
        heading: stand.heading.round() as i32,
        marks: ways.iter().map(|w| w.1.round() as i32).collect(),
    })
}

/// The content with the sample block over its rows; with nothing else to show, a panel of
/// the block alone.
pub fn with_sample(content: Option<Content>, sample: Option<Sample>) -> Option<Content> {
    let Some(sample) = sample else { return content };
    let content = content.unwrap_or_else(|| Content { title: "Sampling".to_string(), rows: Vec::new(), foot: String::new(), paint: Paint::plain(ELITE_ORANGE), sample: None });
    Some(Content { sample: Some(sample), ..content })
}

/// m/s² per g: the journal gives the gravity in m/s², the game shows g.
const STANDARD_GRAVITY: f32 = 9.80665;
/// Pascal per atmosphere.
const ATMOSPHERE_PA: f32 = 101_325.0;

/// The planet the commander is close to: its gravity, temperature, atmosphere and volcanism,
/// then its life, one row per kind: what the commander found of it (`found`, with the samples
/// taken), else the genera a surface map named, else the genera the body's conditions allow
/// ([`edcas_common::exobiology`]). `None` for a star or a body without a class.
pub fn planet(place: &Place, body: &BodyScan, found: &[Find], parts: &PanelParts) -> Option<Content> {
    if body.planet_class.is_empty() || !(parts.planet || parts.planet_life) {
        return None;
    }
    let mut rows = Vec::new();
    let row = |name: String, kind: &str, value: String, distance: &str| Row { dots: None, name, kind: kind.to_string(), value, distance: distance.to_string() };
    let gravity = if body.surface_gravity > 0.0 { format!("{:.2} g", body.surface_gravity / STANDARD_GRAVITY) } else { "?".to_string() };
    let temperature = if body.surface_temperature > 0.0 { format!("{:.0} K", body.surface_temperature) } else { "?".to_string() };
    rows.push(row(gravity, "Gravity", temperature, "Temperature"));
    let air = strip_word(&body.atmosphere, "atmosphere");
    let pressure = body.exo.as_ref().map(|e| e.surface_pressure).filter(|p| *p > 0.0);
    match (air.is_empty(), pressure) {
        (false, Some(p)) => rows.push(row(air, "Atmosphere", atmospheres(p), "Pressure")),
        (false, None) => rows.push(row(air, "Atmosphere", String::new(), "")),
        (true, _) => rows.push(row("None".to_string(), "Atmosphere", String::new(), "")),
    }
    let volcanism = strip_word(&body.volcanism, "volcanism");
    if !volcanism.is_empty() && !volcanism.eq_ignore_ascii_case("no") {
        rows.push(row(volcanism, "Volcanism", String::new(), ""));
    }

    if !parts.planet {
        rows.clear();
    }
    let (life, foot) = if parts.planet_life { life(place, body, found) } else { (Vec::new(), String::new()) };
    rows.extend(life);
    let landable = if body.landable { " · landable" } else { "" };
    let title = format!("{} · {}{landable}", short_name(&place.system_name, &body.body_name), class(body));
    Some(Content { title, rows, foot, paint: Paint::plain(ELITE_ORANGE), sample: None })
}

/// The life rows of [`planet`] and its foot line. The payouts include the first-footfall bonus
/// ([`footfall_bonus`]), as the system's list does; such a row says so under its value.
fn life(place: &Place, body: &BodyScan, found: &[Find]) -> (Vec<Row>, String) {
    if !body.landable {
        return (Vec::new(), "No landing here".to_string());
    }
    let signs = place.near_signs.clone().unwrap_or_default();
    let found: Vec<&Find> = found.iter().filter(|f| f.kind == FindKind::Biological).collect();
    // No biological signal on a scanned body, or none after a complete system scan: nothing grows.
    let barren = signs.bio == Some(0) || (signs.bio.is_none() && signs.all_found);
    let stars: Vec<&BodyScan> = place.bodies.iter().collect();
    let facts = crate::views::explorer::exobiology_facts_among(&stars, place.position, body)
        .filter(|_| !barren)
        .map(|facts| BodyFacts { bio_signals: signs.bio.map(|n| n as i32), ..facts });
    let mut likely = facts.as_ref().map(possible_species).unwrap_or_default();
    // The likeliest genus first, not the dearest: with one signal it's often Bacterium.
    sort_by_likelihood(&mut likely, |p| std::cmp::Reverse(value(p.species)));
    // Signals, yet no genus fits: something grows past the ranges of our finds; name the nearest.
    if likely.is_empty() && signs.bio.is_some_and(|n| n > 0) && signs.genuses.is_empty() {
        likely = facts.as_ref().map(closest_species).unwrap_or_default();
    }
    let guessed = likely.iter().any(|p| p.outside_known_range);
    let possible: Vec<&'static Species> = likely.into_iter().map(|p| p.species).collect();

    let bonus = footfall_bonus(body);
    let pays = |credits: i64| millions(credits * bonus);
    let bonus_note = |paid: bool| if paid && bonus > 1 { format!("First footfall ×{bonus}") } else { String::new() };
    let mut rows: Vec<Row> = Vec::new();
    let mut genera: Vec<String> = Vec::new();
    for f in &found {
        // "Stratum Tectonicas - Green": the colour says nothing a pilot acts on.
        let name = f.name.split(" - ").next().unwrap_or(&f.name).to_string();
        rows.push(Row { dots: Some(f.samples.min(3)), name, kind: String::new(), value: f.value.map(pays).unwrap_or_default(), distance: bonus_note(f.value.is_some()) });
        genera.extend(f.genus().map(str::to_string));
    }
    // A genus not yet found: the species of it that can grow here, the dearest first.
    let open = |symbol: &str, name: &str, state: &str| {
        let of: Vec<&&Species> = possible.iter().filter(|s| s.genus == symbol).collect();
        let (name, value, kind) = match of.as_slice() {
            [] => (name.to_string(), String::new(), state.to_string()),
            [one] => (one.name.clone(), pays(value(one)), state.to_string()),
            [best, ..] => (name.to_string(), format!("≤ {}", pays(value(best))), format!("{state} · {} species fit", of.len())),
        };
        let distance = bonus_note(!value.is_empty());
        Row { dots: None, name, kind, value, distance }
    };
    for g in &signs.genuses {
        if !genera.contains(&g.symbol) {
            genera.push(g.symbol.clone());
            rows.push(open(&g.symbol, &g.name, "Mapped from orbit"));
        }
    }
    if signs.genuses.is_empty() {
        for s in &possible {
            if !genera.contains(&s.genus) {
                genera.push(s.genus.clone());
                rows.push(open(&s.genus, genus_name(&s.genus).unwrap_or(&s.genus), if guessed { "Past our finds" } else { "Possible" }));
            }
        }
    }
    let more = rows.len().saturating_sub(MAX_LIFE_ROWS);
    rows.truncate(MAX_LIFE_ROWS);

    let analysed = found.iter().filter(|f| f.samples >= 3).count();
    let mut foot = match signs.bio {
        Some(0) => "No life signals".to_string(),
        Some(n) => format!("{n} bio signals · {analysed} analysed"),
        None if barren => "No life signals".to_string(),
        None if found.is_empty() => "Life not scanned yet".to_string(),
        None => format!("{analysed} analysed"),
    };
    if more > 0 {
        foot = format!("+{more} more · {foot}");
    }
    if let Some(geo) = signs.geo.filter(|n| *n > 0) {
        foot.push_str(&format!(" · {geo} geo"));
    }
    (rows, foot)
}

/// What a species' samples sell for (0 when the payout table doesn't know it).
fn value(species: &Species) -> i64 {
    edcas_common::exploration::exobio_value(&species.symbol, &species.genus).unwrap_or(0)
}

/// What a body's organic data pays times: [`FIRST_FOOTFALL`] when its scan says nobody has
/// walked there, else 1.
fn footfall_bonus(body: &BodyScan) -> i64 {
    if body.discovery.as_ref().is_some_and(|d| d.footfalled == Some(false)) { FIRST_FOOTFALL } else { 1 }
}

/// The scan's text without its last word ("thin ammonia atmosphere" is "thin ammonia").
fn strip_word(text: &str, word: &str) -> String {
    let text = text.trim();
    let cut = text.len().saturating_sub(word.len());
    if text.is_char_boundary(cut) && text[cut..].eq_ignore_ascii_case(word) { text[..cut].trim().to_string() } else { text.to_string() }
}

/// A pressure in atmospheres, with as many decimals as a thin one needs.
fn atmospheres(pascal: f32) -> String {
    let atm = pascal / ATMOSPHERE_PA;
    if atm >= 10.0 {
        format!("{atm:.0} atm")
    } else if atm >= 0.1 {
        format!("{atm:.2} atm")
    } else {
        format!("{atm:.3} atm")
    }
}

/// The system's bodies with biological signals whose kinds the commander has not all analysed,
/// the nearest to the arrival star first (of more than fit, those with the most signals): the body, its class, its distance from the arrival star, and the
/// signals ("5 bio", or "2 of 5 bio" with some analysed). Up to [`MAX_SIGNAL_ROWS`]; the second
/// value counts the rest.
pub fn life_signals(place: &Place, finds: Option<&BodyFinds>, shows: LifeShows) -> (Vec<Row>, usize) {
    let analysed = |body_id: i32| finds.map_or(0, |f| f.on(place.system_address, body_id).iter().filter(|f| f.kind == FindKind::Biological && f.samples >= 3).count() as u32);
    let mut open: Vec<(u32, u32, &BodyScan)> = place
        .bio_bodies
        .iter()
        .filter_map(|(id, signals)| place.bodies.iter().find(|b| b.body_id == *id).map(|b| (*signals, analysed(*id), b)))
        .filter(|(signals, done, _)| done < signals)
        .collect();
    open.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.distance_from_arrival_ls.total_cmp(&b.2.distance_from_arrival_ls)));
    let more = open.len().saturating_sub(MAX_SIGNAL_ROWS);
    open.truncate(MAX_SIGNAL_ROWS);
    open.sort_by(|a, b| a.2.distance_from_arrival_ls.total_cmp(&b.2.distance_from_arrival_ls));
    let rows = open
        .iter()
        .map(|(signals, done, b)| Row {
            dots: None,
            name: short_name(&place.system_name, &b.body_name),
            kind: class(b).to_string(),
            distance: (shows == LifeShows::ValueRange)
                .then(|| life_range(place, b, *signals))
                .flatten()
                .map(|(low, high)| million_range(low, high))
                .unwrap_or_else(|| format!("{} ls", thousands(b.distance_from_arrival_ls.round() as i64))),
            value: if *done > 0 { format!("{done} of {signals} bio") } else { format!("{signals} bio") },
        })
        .collect();
    (rows, more)
}

/// What the life of a landable body can pay at Vista Genomics, whole planet: `signals` genera
/// grow there, each once. Per genus the cheapest and the dearest species that can grow here;
/// the low end sums the `signals` cheapest of the cheapest, the high end the `signals` dearest
/// of the dearest (fewer genera fitting: what there is). After a surface map only the genera
/// it named count; a named genus none of whose species fits the conditions counts with all of
/// its species. A species without a known payout is left out. First footfall (the scan says nobody has walked there) pays [`FIRST_FOOTFALL`]
/// times, as on the explorer page. `None` without facts (not scanned in detail, not landable),
/// without signals or without a species with a payout.
fn life_range(place: &Place, body: &BodyScan, signals: u32) -> Option<(i64, i64)> {
    if signals == 0 {
        return None;
    }
    let stars: Vec<&BodyScan> = place.bodies.iter().collect();
    let facts = crate::views::explorer::exobiology_facts_among(&stars, place.position, body)
        .map(|facts| BodyFacts { bio_signals: Some(signals as i32), ..facts })?;
    let mut likely = possible_species(&facts);
    let named = place.mapped_genera.iter().find(|(id, _)| *id == body.body_id).map(|(_, genera)| genera.as_slice());
    if likely.is_empty() && named.is_none() {
        likely = closest_species(&facts);
    }
    let mut options: Vec<&Species> = likely.iter().map(|p| p.species).collect();
    if let Some(genera) = named {
        options.retain(|s| genera.iter().any(|g| s.in_genus(g)));
        for genus in genera {
            if !options.iter().any(|s| s.in_genus(genus)) {
                options.extend(all_species().iter().filter(|s| s.in_genus(genus)));
            }
        }
    }
    let bonus = footfall_bonus(body);
    let (low, high) = range_of(options.iter().map(|s| (s.genus.as_str(), value(s))), signals as usize)?;
    Some((low * bonus, high * bonus))
}

/// The range of `signals` genera from (genus, payout) options, see [`life_range`]. `None`
/// when no option has a payout.
fn range_of<'a>(options: impl Iterator<Item = (&'a str, i64)>, signals: usize) -> Option<(i64, i64)> {
    let mut by_genus: HashMap<&str, (i64, i64)> = HashMap::new();
    for (genus, v) in options.filter(|(_, v)| *v > 0) {
        let (low, high) = by_genus.entry(genus).or_insert((v, v));
        *low = (*low).min(v);
        *high = (*high).max(v);
    }
    if by_genus.is_empty() {
        return None;
    }
    let mut lows: Vec<i64> = by_genus.values().map(|v| v.0).collect();
    let mut highs: Vec<i64> = by_genus.values().map(|v| v.1).collect();
    lows.sort_unstable();
    highs.sort_unstable_by(|a, b| b.cmp(a));
    Some((lows.iter().take(signals).sum(), highs.iter().take(signals).sum()))
}

/// Two sums of credits as one range of millions with the unit once ("1.0–19.0 M"); one
/// figure where both round to the same.
fn million_range(low: i64, high: i64) -> String {
    let (low, high) = (format!("{:.1}", low as f64 / 1e6), format!("{:.1}", high as f64 / 1e6));
    if low == high { format!("{low} M") } else { format!("{low}–{high} M") }
}

/// The system's list: the bodies worth mapping ([`worth_mapping`]) and those with life
/// signals ([`life_signals`]), each when `parts` asks for it. `None` with neither.
pub fn system(place: &Place, finds: Option<&BodyFinds>, parts: &PanelParts) -> Option<Content> {
    let mapping = if parts.mapping { worth_mapping(&place.system_name, &place.bodies) } else { None };
    let (signals, more) = if parts.life_signals { life_signals(place, finds, parts.life_shows) } else { (Vec::new(), 0) };
    if signals.is_empty() {
        return mapping;
    }
    let bodies = signals.len() + more;
    let life = if bodies == 1 { "1 body with life".to_string() } else { format!("{bodies} bodies with life") };
    Some(match mapping {
        Some(mut content) => {
            content.title = "System".to_string();
            content.rows.extend(signals);
            content.foot = format!("{} · {life}", content.foot.trim_end_matches(" · estimates"));
            content
        }
        None => Content { title: "Life signals".to_string(), rows: signals, foot: life, paint: Paint::plain(ELITE_ORANGE), sample: None },
    })
}

/// The orange of Elite's own HUD, as its INFO panel's text comes out on screen.
pub const ELITE_ORANGE: [u8; 3] = [255, 130, 10];

/// The colour the panel is drawn in: the player's own HUD colour where EDCAS recolours the
/// HUD with one (the head-up lines' first, else the panels'), else Elite's orange. A HUD that
/// is only turned in hue or changed by another mod is not known here.
pub fn hud_colour(g: &GameGraphicsSettings) -> [u8; 3] {
    if !g.hud_colour {
        return ELITE_ORANGE;
    }
    [&g.hud_parts.lines, &g.hud_parts.panels]
        .into_iter()
        .filter(|part| part.look == PartLook::Colour)
        .find_map(|part| crate::theme::parse_rgb(&part.colour))
        .map_or(ELITE_ORANGE, |(r, g, b)| [r, g, b])
}

/// The panel's colour by the settings: the player's own for the panel (with its fade) when
/// they picked one, else the HUD's ([`hud_colour`]).
pub fn paint_of(g: &GameGraphicsSettings) -> Paint {
    let own = &g.info_panel_colour;
    let rgb = |text: &str| crate::theme::parse_rgb(text).map(|(r, g, b)| [r, g, b]);
    match rgb(&own.colour).filter(|_| own.look == PartLook::Colour) {
        Some(colour) => Paint { colour, fade: rgb(&own.fade_to).map(|to| (to, own.fade_way)) },
        None => Paint::plain(hud_colour(g)),
    }
}

/// The panel's place by the settings, as the shader takes it (0 to 1 across and down).
pub fn place_of(g: &GameGraphicsSettings) -> [f32; 2] {
    [g.info_panel_x, g.info_panel_y].map(|percent| f32::from(percent.min(100)) / 100.0)
}

/// A body's name without its system's in front; the whole name when it does not start with it
/// (a named planet) or is the system's main star.
fn short_name(system: &str, body: &str) -> String {
    match body.strip_prefix(system).map(str::trim) {
        Some(rest) if !system.is_empty() && !rest.is_empty() => rest.to_string(),
        _ => body.to_string(),
    }
}

/// The planet class in few letters.
fn class(b: &BodyScan) -> &str {
    let class = match b.planet_class.to_ascii_lowercase().as_str() {
        "earthlike body" => "Earth-like",
        "water world" => "Water world",
        "ammonia world" => "Ammonia world",
        "high metal content body" => "High metal",
        "metal rich body" => "Metal rich",
        "rocky body" => "Rocky",
        "rocky ice body" => "Rocky ice",
        "icy body" => "Icy",
        c if c.contains("gas giant") => "Gas giant",
        _ => "",
    };
    if class.is_empty() { b.planet_class.as_str() } else { class }
}

/// The planet class in few letters, with a mark for a terraformable one.
fn kind(b: &BodyScan) -> String {
    let class = class(b);
    let terraformable = !b.terraform_state.is_empty() && !b.terraform_state.eq_ignore_ascii_case("Not Terraformable");
    if terraformable && !b.planet_class.eq_ignore_ascii_case("Earthlike body") { format!("{class} · terraf.") } else { class.to_string() }
}

/// Credits as millions with one decimal ("1.2 M").
fn millions(credits: i64) -> String {
    format!("{:.1} M", credits as f64 / 1e6)
}

// ---------------------------------------------------------------- painting

/// The panel's width in the picture, from its left edge: about that of Elite's own INFO panel.
const WIDTH: f32 = 330.0;
const TITLE_HEIGHT: f32 = 32.0;
const ROW_HEIGHT: f32 = 37.0;

/// The height of a row with nothing under its name (the undiscovered system's).
const SHORT_ROW_HEIGHT: f32 = 25.0;

impl Row {
    fn height(&self) -> f32 {
        if self.dots.is_none() && self.kind.is_empty() && self.distance.is_empty() { SHORT_ROW_HEIGHT } else { ROW_HEIGHT }
    }
}
/// The sample block's height: its three lines beside the compass.
const SAMPLE_HEIGHT: f32 = 76.0;

/// Paints [`Content`] into pixels. Holds an egui context of its own (fonts, glyph atlas)
/// between paints.
pub struct Painter {
    ctx: egui::Context,
    /// egui's textures (its glyph atlas), kept up to date from each pass's changes.
    textures: HashMap<TextureId, Texture>,
}

struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

impl Default for Painter {
    fn default() -> Self {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        ctx.set_pixels_per_point(1.0);
        Painter { ctx, textures: HashMap::new() }
    }
}

impl Painter {
    /// The picture for `content`: [`SIZE`] x [`SIZE`] pixels of RGBA with straight alpha, row
    /// by row from the top. The panel takes the height it needs at the picture's top; the
    /// rest is transparent.
    pub fn paint(&mut self, content: &Content) -> Vec<u8> {
        let canvas = self.canvas([SIZE, SIZE], |ctx| draw(ctx, content));
        // The canvas holds weights (see `draw`): the colour for each pixel's place goes in here,
        // and premultiplied becomes straight alpha, as the shader reads the file.
        let height = panel_height(content);
        canvas
            .iter()
            .enumerate()
            .flat_map(|(i, &[weight, white, _, a])| {
                let (x, y) = ((i % SIZE) as f32 + 0.5, (i / SIZE) as f32 + 0.5);
                let colour = content.paint.at(x / WIDTH, 1.0 - y / height);
                let straight = |c: f32| if a > 0.0 { ((weight * c + white) / a * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 };
                [straight(colour[0]), straight(colour[1]), straight(colour[2]), (a * 255.0).round().clamp(0.0, 255.0) as u8]
            })
            .collect()
    }

    /// What `draw` paints, as `size[0]` x `size[1]` pixels of premultiplied RGBA (0 to 1), row by
    /// row from the top. Also for other pictures than the panel's (Cuppy's speech bubble,
    /// [`crate::cuppy`]).
    pub fn canvas(&mut self, size: [usize; 2], draw: impl Fn(&egui::Context)) -> Vec<[f32; 4]> {
        let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(size[0] as f32, size[1] as f32))), ..Default::default() };
        // Twice: the first pass may still be putting glyphs into the atlas.
        let mut output = self.ctx.run_pass(input(), &draw);
        self.take_textures(std::mem::take(&mut output.textures_delta));
        output = self.ctx.run_pass(input(), &draw);
        self.take_textures(std::mem::take(&mut output.textures_delta));
        let primitives = self.ctx.tessellate(output.shapes, 1.0);

        let mut canvas = vec![[0f32; 4]; size[0] * size[1]];
        for ClippedPrimitive { clip_rect, primitive } in &primitives {
            if let Primitive::Mesh(mesh) = primitive {
                let texture = self.textures.get(&mesh.texture_id);
                for triangle in mesh.indices.as_chunks::<3>().0 {
                    let corners = [0, 1, 2].map(|i| mesh.vertices[triangle[i] as usize]);
                    fill_triangle(&mut canvas, size, *clip_rect, corners, texture);
                }
            }
        }
        canvas
    }

    fn take_textures(&mut self, mut delta: egui::TexturesDelta) {
        for (id, change) in delta.set.iter().flat_map(|(id, changes)| changes.iter().map(move |c| (id, c))) {
            let ImageData::Color(image) = &change.image;
            match change.pos {
                None => {
                    self.textures.insert(*id, Texture { size: image.size, pixels: image.pixels.clone() });
                }
                Some([x, y]) => {
                    let Some(texture) = self.textures.get_mut(id) else { continue };
                    for row in 0..image.size[1] {
                        let (from, to) = (row * image.size[0], (y + row) * texture.size[0] + x);
                        if to + image.size[0] <= texture.pixels.len() {
                            texture.pixels[to..to + image.size[0]].copy_from_slice(&image.pixels[from..from + image.size[0]]);
                        }
                    }
                }
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
        // egui panics over a delta dropped with changes still in it.
        delta.clear();
    }
}

/// How far down the picture the panel reaches.
fn panel_height(content: &Content) -> f32 {
    let sample = if content.sample.is_some() { SAMPLE_HEIGHT } else { 0.0 };
    (TITLE_HEIGHT + sample + content.rows.iter().map(Row::height).sum::<f32>() + 22.0).min(SIZE as f32)
}

/// The panel's width and height in the picture for `content`, as [`PanelLook::size`] takes it.
pub fn size_of(content: &Content) -> [f32; 2] {
    [WIDTH, panel_height(content)]
}

/// The panel's shapes, in the manner of Elite's own HUD panels: no box, a rule with a short
/// bar over the title and a thin one under it, everything in capitals in the HUD's colour,
/// each body's name and value on one line and its class and distance smaller under it. The
/// text has a faint dark shadow, so it holds against a bright planet as Elite's glow does.
fn draw(ctx: &egui::Context, content: &Content) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    // Not in the colour itself: red is how much of the panel's colour a pixel takes, green how
    // much white, and `Painter::paint` puts the colour in by the pixel's place (a fade).
    let colour = Color32::from_rgb(255, 0, 0);
    let bright = Color32::from_rgb(179, 76, 0);
    let dim = theme::alpha(colour, 190);
    let (left, right) = (1.0, WIDTH - 1.0);
    let text = |pos: Pos2, anchor: Align2, text: &str, font: FontId, colour: Color32| {
        let text = text.to_uppercase();
        painter.text(pos + Vec2::splat(1.0), anchor, &text, font.clone(), Color32::from_black_alpha(150));
        painter.text(pos, anchor, &text, font, colour)
    };
    // The samples taken of a plant, as the explorer page's Life list shows them: three dots,
    // a filled one per sample, white once all three are taken.
    let dots = |left: f32, centre_y: f32, taken: u8| {
        let col = if taken >= 3 { Color32::WHITE } else { bright };
        for i in 0..3u8 {
            let c = Pos2::new(left + 5.0 + f32::from(i) * 14.0, centre_y);
            if i < taken {
                painter.circle_filled(c + Vec2::splat(1.0), 4.5, Color32::from_black_alpha(150));
                painter.circle_filled(c, 4.5, col);
            } else {
                painter.circle_stroke(c + Vec2::splat(1.0), 4.0, Stroke::new(1.2, Color32::from_black_alpha(150)));
                painter.circle_stroke(c, 4.0, Stroke::new(1.2, col));
            }
        }
    };

    painter.hline(left..=right, 1.5, Stroke::new(1.0, theme::alpha(colour, 200)));
    painter.rect_filled(Rect::from_min_max(Pos2::new(left, 1.0), Pos2::new(left + 46.0, 5.0)), CornerRadius::ZERO, colour);
    text(Pos2::new(left, 9.0), Align2::LEFT_TOP, &content.title, theme::head(14.0), colour);
    let mut y = TITLE_HEIGHT;
    painter.hline(left..=right, y - 4.5, Stroke::new(1.0, theme::alpha(colour, 110)));
    if let Some(sample) = &content.sample {
        text(Pos2::new(left, y), Align2::LEFT_TOP, "Next sample", theme::body(13.0), dim);
        text(Pos2::new(left, y + 15.0), Align2::LEFT_TOP, &sample.distance, theme::body_semi(24.0), if sample.far_enough { Color32::WHITE } else { bright });
        let note = text(Pos2::new(left, y + 47.0), Align2::LEFT_TOP, &sample.note, theme::body(13.0), dim);
        dots(note.right() + 10.0, note.center().y, sample.taken);
        // The compass, the commander's way up: an arrow for it, N where north is, a dot where
        // each sample taken lies.
        let (centre, radius) = (Pos2::new(right - 34.0, y + 34.0), 26.0);
        let at = |degrees: i32, r: f32| {
            let a = ((degrees - sample.heading) as f32).to_radians();
            centre + Vec2::new(a.sin(), -a.cos()) * r
        };
        painter.circle_stroke(centre, radius, Stroke::new(1.0, theme::alpha(colour, 150)));
        let tip = centre - Vec2::new(0.0, radius - 4.0);
        painter.add(egui::Shape::convex_polygon(vec![tip, tip + Vec2::new(-5.0, 10.0), tip + Vec2::new(5.0, 10.0)], bright, Stroke::NONE));
        text(at(0, radius + 1.0), Align2::CENTER_CENTER, "N", theme::body_semi(12.0), bright);
        for mark in &sample.marks {
            painter.circle_filled(at(*mark, radius), 4.5, Color32::WHITE);
        }
        text(centre + Vec2::new(0.0, 6.0), Align2::CENTER_CENTER, &format!("{:03}°", sample.heading.rem_euclid(360)), theme::body(12.0), dim);
        y += SAMPLE_HEIGHT;
        painter.hline(left..=right, y - 4.5, Stroke::new(1.0, theme::alpha(colour, 110)));
    }
    for row in &content.rows {
        text(Pos2::new(left, y), Align2::LEFT_TOP, &row.name, theme::body_semi(18.0), bright);
        text(Pos2::new(right, y), Align2::RIGHT_TOP, &row.value, theme::body_semi(18.0), bright);
        match row.dots {
            Some(taken) => dots(left, y + 27.0, taken),
            None => {
                text(Pos2::new(left, y + 19.0), Align2::LEFT_TOP, &row.kind, theme::body(13.0), dim);
            }
        }
        text(Pos2::new(right, y + 19.0), Align2::RIGHT_TOP, &row.distance, theme::body(13.0), dim);
        y += row.height();
    }
    painter.hline(left..=right, y + 0.5, Stroke::new(1.0, theme::alpha(colour, 110)));
    text(Pos2::new(right, y + 5.0), Align2::RIGHT_TOP, &content.foot, theme::body(13.0), dim);
}

/// Fills one triangle of egui's mesh into the canvas (premultiplied RGBA, 0 to 1): colour and
/// texture coordinate interpolated over it, the texture read bilinearly, laid over what is
/// there. egui's anti-aliasing is in the mesh itself (thin triangles fading to transparent),
/// so a pixel is in or out by its centre.
fn fill_triangle(canvas: &mut [[f32; 4]], size: [usize; 2], clip: Rect, v: [egui::epaint::Vertex; 3], texture: Option<&Texture>) {
    let [a, b, c] = v.map(|v| v.pos);
    let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if area.abs() < 1e-6 {
        return;
    }
    let [width, height] = size;
    let min_x = a.x.min(b.x).min(c.x).max(clip.min.x).max(0.0).floor() as usize;
    let min_y = a.y.min(b.y).min(c.y).max(clip.min.y).max(0.0).floor() as usize;
    let max_x = (a.x.max(b.x).max(c.x).min(clip.max.x).min(width as f32).ceil() as usize).min(width);
    let max_y = (a.y.max(b.y).max(c.y).min(clip.max.y).min(height as f32).ceil() as usize).min(height);
    let colours = v.map(|v| v.color.to_array().map(|c| f32::from(c) / 255.0));
    for y in min_y..max_y {
        for x in min_x..max_x {
            // The pixel's centre, a hair off: glyph quads are two triangles whose shared
            // diagonal runs through pixel centres, and a centre exactly on it would be
            // filled by both (or, with a strict test, by neither).
            let p = Pos2::new(x as f32 + 0.5 + 1.0 / 64.0, y as f32 + 0.5 + 1.0 / 128.0);
            if !clip.contains(p) {
                continue;
            }
            let w0 = ((b.x - p.x) * (c.y - p.y) - (b.y - p.y) * (c.x - p.x)) / area;
            let w1 = ((c.x - p.x) * (a.y - p.y) - (c.y - p.y) * (a.x - p.x)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }
            let mut src = [0f32; 4];
            for (i, s) in src.iter_mut().enumerate() {
                *s = w0 * colours[0][i] + w1 * colours[1][i] + w2 * colours[2][i];
            }
            if let Some(texture) = texture {
                let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                let t = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                let texel = texel_at(texture, u, t);
                for (s, t) in src.iter_mut().zip(texel) {
                    *s *= t;
                }
            }
            let dst = &mut canvas[y * width + x];
            let keep = 1.0 - src[3];
            for (d, s) in dst.iter_mut().zip(src) {
                *d = s + *d * keep;
            }
        }
    }
}

/// The texture at `u`, `v` (0 to 1), bilinear, clamped at its edge; premultiplied, 0 to 1.
fn texel_at(texture: &Texture, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = texture.size;
    if w == 0 || h == 0 {
        return [1.0; 4];
    }
    let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |dx: f32, dy: f32| {
        let xi = ((x.floor() + dx).max(0.0) as usize).min(w - 1);
        let yi = ((y.floor() + dy).max(0.0) as usize).min(h - 1);
        texture.pixels[yi * w + xi].to_array().map(|c| f32::from(c) / 255.0)
    };
    let (a, b, c, d) = (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0));
    std::array::from_fn(|i| (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy)
}

// ---------------------------------------------------------------- writing

/// Keeps the picture's file in step with what the panel shows.
#[derive(Default)]
pub struct Writer {
    painter: Option<Painter>,
    /// The file and the content last written to it.
    written: Option<(PathBuf, Content)>,
    /// The last write failed, so a broken folder is reported once.
    failing: bool,
    /// Whether the game folder's 3DMigoto shows live textures, and when that was looked up
    /// (the dll is some megabytes: not read at every tick).
    ready: Option<(PathBuf, std::time::Instant, bool)>,
}

/// How long a look at the dll holds: an Update from Settings is noticed within this time.
const READY_FOR: std::time::Duration = std::time::Duration::from_secs(10);

impl Writer {
    /// Writes the picture for `content` into the game folder `dir` when it is not the one
    /// there already. Returns whether the file holds `content`'s picture now, so the panel
    /// is only switched on over a picture that is its own.
    pub fn step(&mut self, dir: &Path, content: &Content) -> bool {
        if !self.ready(dir) {
            return false;
        }
        let path = dir.join(FILE);
        if self.written.as_ref().is_some_and(|(p, c)| *p == path && c == content) {
            return !self.failing;
        }
        let pixels = self.painter.get_or_insert_with(Painter::default).paint(content);
        let failed = write_atomically(&path, &pixels).map_err(|e| {
            if !self.failing {
                warn!("Info panel: can't write {}: {e}", path.display());
            }
        });
        self.failing = failed.is_err();
        self.written = Some((path, content.clone()));
        !self.failing
    }
}

impl Writer {
    /// Whether the 3DMigoto in `dir` is EDCAS's build with live textures; without it the
    /// panel's texture stays empty, so nothing is written or switched on.
    fn ready(&mut self, dir: &Path) -> bool {
        match &self.ready {
            Some((d, at, ready)) if d == dir && at.elapsed() < READY_FOR => return *ready,
            _ => {}
        }
        let ready = crate::shader_mods::live_textures(dir);
        self.ready = Some((dir.to_path_buf(), std::time::Instant::now(), ready));
        ready
    }
}

/// Replaces the file in one step, so the DLL never reads half a picture.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("rgba.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use edcas_common::exploration::ScanValue;
    use crate::settings::game_graphics::PartSetting;
    use edcas_common::journal::Scan;
    use crate::journal_reader::Discovery;

    use super::*;

    fn scanned(name: &str, class: &str, terraformable: bool, mass: f32, distance: f32) -> BodyScan {
        let scan: Scan = serde_json::from_value(serde_json::json!({
            "timestamp": "2026-11-27T20:00:00Z", "event": "Scan", "BodyName": name, "BodyID": 1, "StarSystem": "Sys", "SystemAddress": 1, "DistanceFromArrivalLS": 1.0,
            "PlanetClass": class, "TerraformState": if terraformable { "Terraformable" } else { "" },
            "MassEM": mass, "WasDiscovered": true, "WasMapped": true,
        }))
        .unwrap();
        BodyScan {
            body_name: name.to_string(),
            planet_class: class.to_string(),
            terraform_state: if terraformable { "Terraformable".to_string() } else { String::new() },
            distance_from_arrival_ls: distance,
            value: Some(ScanValue::of(&scan, true)),
            ..Default::default()
        }
    }

    fn sample_content() -> Content {
        worth_mapping("Sys AB-C d1", &sample_bodies()).unwrap()
    }

    fn sample_bodies() -> [BodyScan; 4] {
        [
            scanned("Sys AB-C d1 3", "Earthlike body", false, 1.0, 1234.4),
            scanned("Sys AB-C d1 B 2", "Water world", true, 0.8, 250_000.0),
            scanned("Sys AB-C d1 4", "High metal content body", true, 0.4, 88.0),
            scanned("Sys AB-C d1 5", "Icy body", false, 0.1, 3000.0),
        ]
    }

    /// A system as the reader sees it: its arrival (`population` as the jump says), then the
    /// star's scan with the given `WasDiscovered` text (empty: the field is missing).
    fn arrive(j: &mut crate::journal_reader::JournalData, address: i64, population: i64, star: &str) {
        j.process_line(&format!(r#"{{ "timestamp":"2026-12-17T10:00:00Z", "event":"FSDJump", "StarSystem":"S{address}", "SystemAddress":{address}, "StarPos":[0.0,0.0,0.0], "Population":{population} }}"#));
        if !star.is_empty() {
            j.process_line(&format!(r#"{{ "timestamp":"2026-12-17T10:00:05Z", "event":"Scan", "ScanType":"AutoScan", "BodyName":"S{address}", "BodyID":0, "StarSystem":"S{address}", "SystemAddress":{address}, "DistanceFromArrivalLS":0.0, "StarType":"G"{star} }}"#));
        }
    }

    fn line(j: &crate::journal_reader::JournalData) -> Option<Row> {
        undiscovered(&Place::of(j), &PanelParts::default())
    }

    #[test]
    fn says_so_when_the_main_star_is_undiscovered() {
        let mut j = crate::journal_reader::JournalData::new();
        arrive(&mut j, 1, 0, r#", "WasDiscovered":false, "WasMapped":false"#);
        let row = line(&j).expect("the line");
        assert_eq!(row.name, "Undiscovered system");
        // On its own the line is the whole panel.
        let content = with_undiscovered(None, Some(row.clone())).unwrap();
        assert_eq!((content.title.as_str(), content.rows.len()), ("System", 1));
        // Over other rows it comes first.
        let content = with_undiscovered(Some(sample_content()), Some(row)).unwrap();
        assert_eq!((content.rows[0].name.as_str(), content.title.as_str()), ("Undiscovered system", "System"));
        assert_eq!(content.rows.len(), sample_content().rows.len() + 1);
    }

    #[test]
    fn no_line_for_a_discovered_populated_reported_or_unknown_star() {
        let mut j = crate::journal_reader::JournalData::new();
        arrive(&mut j, 1, 0, r#", "WasDiscovered":true, "WasMapped":false"#);
        assert!(line(&j).is_none(), "discovered");
        // Sol and the bubble report WasDiscovered:false forever.
        arrive(&mut j, 2, 7_000_000, r#", "WasDiscovered":false, "WasMapped":false"#);
        assert!(line(&j).is_none(), "populated");
        // A scan without the field (old journals) is unknown.
        arrive(&mut j, 3, 0, "");
        assert!(line(&j).is_none(), "no scan yet");
        arrive(&mut j, 4, 0, r#", "StarType":"G""#);
        assert!(line(&j).is_none(), "WasDiscovered missing");
        // Another commander's scan, through EDDN: someone was there.
        let mut here = Place::of(&j);
        here.bodies = vec![BodyScan { star_type: "G".to_string(), discovery: Some(Discovery { discovered: false, mapped: false, footfalled: None, reported: true }), ..Default::default() }];
        assert!(undiscovered(&here, &PanelParts::default()).is_none(), "reported");
    }

    #[test]
    fn another_body_decides_only_without_a_verdict_of_the_main_star() {
        let own = |discovered: bool| Some(Discovery { discovered, mapped: false, footfalled: None, reported: false });
        let star = |discovery| BodyScan { star_type: "G".to_string(), distance_from_arrival_ls: 0.0, discovery, ..Default::default() };
        let planet = |discovered| BodyScan { planet_class: "Icy body".to_string(), distance_from_arrival_ls: 300.0, discovery: own(discovered), ..Default::default() };
        assert!(undiscovered_system(&[planet(false)], false), "no star scan: a planet of ours decides");
        assert!(undiscovered_system(&[star(None), planet(false)], false), "a star scan without the mark: so does it");
        assert!(!undiscovered_system(&[star(own(true)), planet(false)], false), "the main star's word wins");
        assert!(undiscovered_system(&[star(own(false)), planet(true)], false));
        assert!(!undiscovered_system(&[planet(false)], true), "populated");
        assert!(!undiscovered_system(&[], false), "nothing scanned");
    }

    #[test]
    fn nothing_of_the_last_system_stays_after_a_jump() {
        let mut j = crate::journal_reader::JournalData::new();
        arrive(&mut j, 1, 0, r#", "WasDiscovered":false, "WasMapped":false"#);
        assert!(line(&j).is_some());
        // The countdown and witch space: no line, though the old scans may still be held.
        j.process_line(r#"{ "timestamp":"2026-12-17T10:10:00Z", "event":"StartJump", "JumpType":"Hyperspace", "StarSystem":"S2", "SystemAddress":2, "StarClass":"G" }"#);
        j.process_line(r#"{ "timestamp":"2026-12-17T10:10:05Z", "event":"Music", "MusicTrack":"NoTrack" }"#);
        assert!(line(&j).is_none(), "in witch space");
        // Arrived, the star not scanned yet.
        arrive(&mut j, 2, 0, "");
        assert!(line(&j).is_none(), "before the scan");
        arrive(&mut j, 2, 0, r#", "WasDiscovered":false, "WasMapped":false"#);
        assert!(line(&j).is_some());
        // Back to a system the commander knows from an earlier visit: counts as discovered.
        arrive(&mut j, 1, 0, r#", "WasDiscovered":true"#);
        assert!(line(&j).is_none());
    }

    #[test]
    fn the_part_has_its_own_switch() {
        let mut j = crate::journal_reader::JournalData::new();
        arrive(&mut j, 1, 0, r#", "WasDiscovered":false, "WasMapped":false"#);
        let off = PanelParts { undiscovered: false, ..PanelParts::default() };
        assert!(undiscovered(&Place::of(&j), &off).is_none());
        // With nothing else to show and the line off, the panel is off.
        assert!(with_undiscovered(None, undiscovered(&Place::of(&j), &off)).is_none());
    }

    #[test]
    fn old_settings_files_have_the_part_on() {
        let parts: PanelParts = serde_json::from_str(r#"{ "mapping": false, "fuel_star": false }"#).unwrap();
        assert!(parts.undiscovered && !parts.mapping && !parts.fuel_star);
        let parts: PanelParts = serde_json::from_str("{}").unwrap();
        assert_eq!(parts, PanelParts::default());
        assert!(PanelParts::default().undiscovered);
    }

    #[test]
    fn paints_the_undiscovered_line() {
        let row = Row { dots: None, name: "Undiscovered system".to_string(), kind: String::new(), value: String::new(), distance: String::new() };
        let content = with_undiscovered(Some(sample_content()), Some(row)).unwrap();
        let pixels = Painter::default().paint(&content);
        if let Ok(path) = std::env::var("EDCAS_PANEL_OUT") {
            std::fs::write(path, &pixels).unwrap();
        }
        let [_, height] = size_of(&content);
        assert!((0..SIZE * SIZE).all(|i| pixels[i * 4 + 3] == 0 || ((i % SIZE) as f32 <= WIDTH && (i / SIZE) as f32 <= height)), "inside the size the shader is told");
    }

    #[test]
    fn lists_what_is_worth_mapping_nearest_first() {
        let content = sample_content();
        let names: Vec<_> = content.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["4", "3", "B 2"], "the icy body is under the minimum; {content:?}");
        assert_eq!(content.rows[1].kind, "Earth-like");
        assert_eq!(content.rows[2].kind, "Water world · terraf.");
        assert_eq!(content.rows[2].distance, "250,000 ls");
        assert!(content.foot.ends_with("in all · estimates"), "{}", content.foot);
    }

    #[test]
    fn nothing_to_show_without_a_body_worth_it_or_once_mapped() {
        assert_eq!(worth_mapping("Sys", &[scanned("Sys 1", "Icy body", false, 0.1, 10.0)]), None);
        let mut mapped = scanned("Sys 2", "Earthlike body", false, 1.0, 10.0);
        mapped.mapped = Some(true);
        assert_eq!(worth_mapping("Sys", &[mapped]), None);
        assert_eq!(worth_mapping("Sys", &[]), None);
    }

    #[test]
    fn more_bodies_than_rows_are_counted_in_the_foot() {
        let bodies: Vec<_> = (0..10).map(|i| scanned(&format!("Sys {i}"), "Earthlike body", false, 1.0, i as f32)).collect();
        let content = worth_mapping("Sys", &bodies).unwrap();
        assert_eq!(content.rows.len(), MAX_ROWS);
        assert!(content.foot.starts_with("+4 more"), "{}", content.foot);

        // Of more than fit the most valuable are listed, and those nearest first.
        let mut bodies: Vec<_> = (0..MAX_ROWS).map(|i| scanned(&format!("Sys w{i}"), "Water world", false, 1.0, (MAX_ROWS - i) as f32)).collect();
        bodies.push(scanned("Sys e", "Earthlike body", false, 1.0, 5000.0));
        let content = worth_mapping("Sys", &bodies).unwrap();
        assert_eq!(content.rows.last().unwrap().name, "e", "{content:?}");
        let near: Vec<_> = content.rows.iter().map(|r| r.distance.as_str()).collect();
        assert_eq!(near[..2], ["2 ls", "3 ls"], "the water world at 1 ls is the one left out; {content:?}");
    }

    /// A landable planet with a thin carbon dioxide atmosphere under a K star, as the
    /// prediction's own cases have it.
    fn living_planet() -> (Place, BodyScan) {
        use crate::journal_reader::{ExoScan, Signs};
        let star = BodyScan { body_id: 0, body_name: "Sys".to_string(), star_type: "K".to_string(), ..Default::default() };
        let body = BodyScan {
            body_id: 4,
            body_name: "Sys 2 a".to_string(),
            planet_class: "High metal content body".to_string(),
            landable: true,
            surface_gravity: 2.5,
            surface_temperature: 180.4,
            atmosphere: "thin carbon dioxide atmosphere".to_string(),
            exo: Some(ExoScan { atmosphere_type: "CarbonDioxide".to_string(), surface_pressure: 3000.0, ..Default::default() }),
            ..Default::default()
        };
        let place = Place {
            near_body_name: body.body_name.clone(),
            bodies: vec![star, body.clone()],
            system_name: "Sys".to_string(),
            near_signs: Some(Signs { bio: Some(3), geo: Some(2), ..Default::default() }),
            ..Default::default()
        };
        (place, body)
    }

    #[test]
    fn a_planets_facts_and_what_can_grow_there() {
        let (place, body) = living_planet();
        let content = planet(&place, &body, &[], &PanelParts::default()).unwrap();
        assert_eq!(content.title, "2 a · High metal · landable");
        let r = &content.rows;
        assert_eq!((r[0].name.as_str(), r[0].value.as_str()), ("0.25 g", "180 K"));
        assert_eq!((r[1].name.as_str(), r[1].value.as_str()), ("thin carbon dioxide", "0.030 atm"));
        assert!(r.len() > 2 && r.len() <= 2 + MAX_LIFE_ROWS, "possible genera follow: {r:?}");
        assert!(r.iter().any(|row| row.name.contains("Stratum")), "{r:?}");
        assert!(r[2..].iter().all(|row| row.kind.starts_with("Possible")), "{r:?}");
        assert!(content.foot.contains("3 bio signals · 0 analysed") && content.foot.ends_with("2 geo"), "{}", content.foot);
        if let Ok(path) = std::env::var("EDCAS_PLANET_OUT") {
            std::fs::write(path, Painter::default().paint(&content)).unwrap();
        }
        let erupting = BodyScan { volcanism: "minor silicate vapour geysers volcanism".to_string(), ..body };
        let content = planet(&place, &erupting, &[], &PanelParts::default()).unwrap();
        assert_eq!((content.rows[2].name.as_str(), content.rows[2].kind.as_str()), ("minor silicate vapour geysers", "Volcanism"));
        assert!((TITLE_HEIGHT + (3 + MAX_LIFE_ROWS) as f32 * ROW_HEIGHT + 22.0) <= SIZE as f32, "the fullest panel fits the picture");
    }

    #[test]
    fn a_surface_map_names_the_genera_and_a_barren_planet_has_none() {
        use crate::journal_reader::GenusSignal;
        let (mut place, body) = living_planet();
        let signs = place.near_signs.as_mut().unwrap();
        signs.genuses = vec![GenusSignal { symbol: "$Codex_Ent_Bacterial_Genus_Name;".to_string(), name: "Bacterium".to_string() }];
        let content = planet(&place, &body, &[], &PanelParts::default()).unwrap();
        assert_eq!(content.rows.len(), 3, "the mapped genus alone: {:?}", content.rows);
        assert!(content.rows[2].kind.starts_with("Mapped from orbit"), "{:?}", content.rows[3]);

        *place.near_signs.as_mut().unwrap() = crate::journal_reader::Signs { bio: Some(0), ..Default::default() };
        let content = planet(&place, &body, &[], &PanelParts::default()).unwrap();
        assert_eq!(content.rows.len(), 2);
        assert!(content.foot.starts_with("No life signals"), "{}", content.foot);

        let gas = BodyScan { planet_class: "Sudarsky class I gas giant".to_string(), body_name: "Sys 5".to_string(), surface_temperature: 90.0, ..Default::default() };
        let content = planet(&place, &gas, &[], &PanelParts::default()).unwrap();
        assert_eq!((content.title.as_str(), content.foot.as_str(), content.rows.len()), ("5 · Gas giant", "No landing here", 2));
        assert_eq!(planet(&place, &BodyScan { star_type: "K".to_string(), ..Default::default() }, &[], &PanelParts::default()), None, "a star");
    }

    #[test]
    fn the_commanders_finds_come_first_with_their_samples() {
        use crate::journal_follow::feed;
        let line = |kind: &str| format!(r#"{{ "timestamp":"2026-10-13T07:05:52Z", "event":"ScanOrganic", "ScanType":"{kind}", "Genus":"$Codex_Ent_Stratum_Genus_Name;", "Genus_Localised":"Stratum", "Species":"$Codex_Ent_Stratum_07_Name;", "Species_Localised":"Stratum Tectonicas", "Variant":"$Codex_Ent_Stratum_07_M_Name;", "Variant_Localised":"Stratum Tectonicas - Green", "SystemAddress":7, "Body":4 }}"#);
        let mut finds = crate::body_finds::BodyFinds::default();
        feed(&mut finds, format!("{}
{}
", line("Log"), line("Sample")).as_bytes());
        let (place, body) = living_planet();
        let content = planet(&place, &body, finds.on(7, 4), &PanelParts::default()).unwrap();
        let row = &content.rows[2];
        assert_eq!((row.name.as_str(), row.dots, row.value.as_str()), ("Stratum Tectonicas", Some(2), "19.0 M"));
        // Two dots filled and one ring, in the row's second line.
        let pixels = Painter::default().paint(&content);
        if let Ok(path) = std::env::var("EDCAS_DOTS_OUT") {
            std::fs::write(path, &pixels).unwrap();
        }
        let y = (TITLE_HEIGHT + 2.0 * ROW_HEIGHT + 27.0) as usize;
        let alpha = |x: usize| pixels[(y * SIZE + x) * 4 + 3];
        assert!(alpha(6) > 200 && alpha(20) > 200 && alpha(34) < 60 && alpha(30) > 60, "filled, filled, ring: {} {} {} {}", alpha(6), alpha(20), alpha(34), alpha(30));
        assert!(!content.rows[3..].iter().any(|r| r.name.contains("Stratum")), "its genus is not listed again: {:?}", content.rows);
    }

    #[test]
    fn the_next_star_to_scoop_at_on_the_route() {
        let stop = |name: &str, class: &str, x: f32| RouteStop { name: name.to_string(), system_address: 1, star_class: class.to_string(), pos: [x, 0.0, 0.0] };
        assert_eq!(fuel_stop(&[], None), None, "no route");
        let ahead = [stop("Dwarf", "L", 30.0), stop("Tauri", "TTS", 60.0), stop("Sun", "G", 100.0), stop("Far", "M", 150.0)];
        let row = fuel_stop(&ahead, Some([0.0; 3])).unwrap();
        assert_eq!((row.name.as_str(), row.kind.as_str(), row.value.as_str(), row.distance.as_str()), ("Fuel star · 3 jumps", "Sun", "G", "100 ly"));
        assert_eq!(fuel_stop(&ahead[2..], None).unwrap().name, "Fuel star · next jump");
        let none = fuel_stop(&ahead[..2], None).unwrap();
        assert_eq!((none.name.as_str(), none.kind.as_str()), ("No fuel star", "On the route · 2 jumps left"));
        assert!(scoopable("M_RedGiant") && scoopable("A_BlueWhiteSuperGiant") && !scoopable("N") && !scoopable("DA") && !scoopable("MS") && !scoopable(""));

        // Alone when nothing else is shown, else under the other rows.
        let place = Place { route_ahead: ahead.to_vec(), ..Default::default() };
        let alone = with_route(None, &place).unwrap();
        assert_eq!((alone.title.as_str(), alone.rows.len()), ("Route", 1));
        let under = with_route(Some(sample_content()), &place).unwrap();
        assert_eq!(under.rows.last().unwrap().kind, "Sun");
        assert_eq!(with_route(None, &Place::default()), None);
    }

    #[test]
    fn the_way_to_the_next_sample() {
        let sampling = Sampling { genus: "$Codex_Ent_Stratum_Genus_Name;".to_string(), species: "s".to_string(), name: "Stratum Tectonicas".to_string(), body_id: Some(4), points: vec![[0.0, 0.0]] };
        // A body of 1,000 km radius: a degree is 17,453 m. 0.01° north of the sample, facing east.
        let stand = Stand { latitude: 0.01, longitude: 0.0, heading: 90.0, radius: 1_000_000.0 };
        let s = sample(Some(&sampling), Some(&stand), 0.0).unwrap();
        assert_eq!((s.distance.as_str(), s.far_enough, s.marks.as_slice(), s.heading), ("175 / 500 m", false, &[180][..], 90), "the sample lies south");
        assert_eq!((s.note.as_str(), s.taken), ("Stratum Tectonicas", 1));
        let far = Stand { latitude: 0.0, longitude: -0.03, ..stand };
        let s = sample(Some(&sampling), Some(&far), 0.0).unwrap();
        assert_eq!((s.distance.as_str(), s.far_enough, s.marks.as_slice()), ("Far enough · 524 m", true, &[90][..]), "the sample lies east");
        // Two samples: the nearer one counts.
        let two = Sampling { points: vec![[0.0, 0.0], [0.0, -0.035]], ..sampling.clone() };
        let s = sample(Some(&two), Some(&far), 0.0).unwrap();
        assert_eq!((s.distance.as_str(), s.note.as_str(), s.marks.len()), ("87 / 500 m", "Stratum Tectonicas", 2));
        // The body's scanned radius where the game gives none; nothing without samples' places.
        assert!(sample(Some(&sampling), Some(&Stand { radius: 0.0, ..stand }), 1_000_000.0).is_some());
        assert_eq!(sample(Some(&sampling), Some(&Stand { radius: 0.0, ..stand }), 0.0), None);
        assert_eq!(sample(Some(&Sampling { points: Vec::new(), ..sampling.clone() }), Some(&stand), 0.0), None);
        assert_eq!(sample(None, Some(&stand), 0.0), None);
        assert_eq!(colony_range("$Codex_Ent_Bacterial_Genus_Name;"), Some(500));

        // Painted over the rows, and alone when there are none.
        let alone = with_sample(None, sample(Some(&two), Some(&far), 0.0)).unwrap();
        assert_eq!((alone.title.as_str(), size_of(&alone)[1]), ("Sampling", TITLE_HEIGHT + SAMPLE_HEIGHT + 22.0));
        let content = with_sample(Some(sample_content()), sample(Some(&two), Some(&far), 0.0)).unwrap();
        let pixels = Painter::default().paint(&content);
        if let Ok(path) = std::env::var("EDCAS_SAMPLE_OUT") {
            std::fs::write(path, &pixels).unwrap();
        }
        let [_, height] = size_of(&content);
        assert!((0..SIZE * SIZE).all(|i| pixels[i * 4 + 3] == 0 || ((i % SIZE) as f32 <= WIDTH && (i / SIZE) as f32 <= height)), "the compass stays inside the panel");
        assert!((TITLE_HEIGHT + SAMPLE_HEIGHT + (4 + MAX_LIFE_ROWS) as f32 * ROW_HEIGHT + 22.0) <= SIZE as f32, "the fullest panel fits the picture");
    }

    #[test]
    fn a_bodys_value_range_sums_its_cheapest_and_its_dearest_genera() {
        let (place, body) = living_planet();
        // One signal: the cheapest species of all to the dearest. Three: the three cheapest
        // genera's cheapest species, the three dearest genera's dearest (Osseus has two
        // species and counts once).
        assert_eq!(life_range(&place, &body, 1), Some((1_000_000, 19_010_800)));
        assert_eq!(life_range(&place, &body, 3), Some((3_483_000, 29_867_800)));
        // More signals than genera fit: what there is.
        assert_eq!(life_range(&place, &body, 7), life_range(&place, &body, 20));
        // No signals, not scanned in detail, not landable: nothing to say.
        assert_eq!(life_range(&place, &body, 0), None);
        assert_eq!(life_range(&place, &BodyScan { exo: None, ..body.clone() }, 3), None);
        assert_eq!(life_range(&place, &BodyScan { landable: false, ..body.clone() }, 3), None);
        // First footfall pays five times, only when the scan says nobody has walked there.
        let discovery = |footfalled| Some(crate::journal_reader::Discovery { discovered: true, mapped: false, footfalled, reported: false });
        let first = BodyScan { discovery: discovery(Some(false)), ..body.clone() };
        assert_eq!(life_range(&place, &first, 3), Some((17_415_000, 149_339_000)));
        for was in [Some(true), None] {
            assert_eq!(life_range(&place, &BodyScan { discovery: discovery(was), ..body.clone() }, 3), Some((3_483_000, 29_867_800)));
        }
    }

    /// Froalt XM-W b56-228 A 4: the system's list said 103.5 M, the planet's own
    /// panel 1.7 M and 19.0 M, without the first-footfall bonus.
    #[test]
    fn the_planets_panel_pays_the_footfall_bonus_as_the_systems_list_does() {
        use crate::journal_follow::feed;
        use crate::journal_reader::{Discovery, GenusSignal};
        let (mut place, body) = living_planet();
        let genus = |symbol: &str, name: &str| GenusSignal { symbol: symbol.to_string(), name: name.to_string() };
        place.near_signs.as_mut().unwrap().genuses = vec![genus("$Codex_Ent_Bacterial_Genus_Name;", "Bacterium"), genus("$Codex_Ent_Stratum_Genus_Name;", "Stratum")];
        let mut finds = crate::body_finds::BodyFinds::default();
        feed(&mut finds, &br#"{ "timestamp":"2026-01-01T00:00:00Z", "event":"ScanOrganic", "ScanType":"Log", "Genus":"$Codex_Ent_Bacterial_Genus_Name;", "Genus_Localised":"Bacterium", "Species":"$Codex_Ent_Bacterial_12_Name;", "Species_Localised":"Bacterium Cerbrus", "Variant":"$Codex_Ent_Bacterial_12_M_Name;", "Variant_Localised":"Bacterium Cerbrus - Teal", "SystemAddress":7, "Body":4 }
"#[..]);
        let paid = |footfalled| {
            let body = BodyScan { discovery: Some(Discovery { discovered: false, mapped: false, footfalled, reported: false }), ..body.clone() };
            let content = planet(&place, &body, finds.on(7, 4), &PanelParts::default()).unwrap();
            if let (Some(false), Ok(path)) = (footfalled, std::env::var("EDCAS_FOOTFALL_OUT")) {
                std::fs::write(path, Painter::default().paint(&content)).unwrap();
            }
            content.rows[2..].iter().map(|r| (r.value.trim_start_matches("≤ ").to_string(), r.distance.clone())).collect::<Vec<_>>()
        };
        let rows = |cerbrus: &str, stratum: &str, note: &str| vec![(cerbrus.to_string(), note.to_string()), (stratum.to_string(), note.to_string())];
        assert_eq!(paid(Some(false)), rows("8.4 M", "95.1 M", "First footfall ×5"));
        assert_eq!(paid(Some(true)), rows("1.7 M", "19.0 M", ""));
        assert_eq!(paid(None), rows("1.7 M", "19.0 M", ""));
    }

    #[test]
    fn a_species_without_a_payout_leaves_the_range_alone() {
        let options = [("a", 0), ("a", 3), ("a", 5), ("b", 0), ("c", 2), ("c", 9)];
        assert_eq!(range_of(options.into_iter(), 1), Some((2, 9)));
        assert_eq!(range_of(options.into_iter(), 2), Some((5, 14)));
        assert_eq!(range_of([("b", 0)].into_iter(), 2), None);
        assert_eq!(range_of(std::iter::empty(), 2), None);
    }

    #[test]
    fn a_range_is_written_with_the_unit_once() {
        assert_eq!(million_range(1_000_000, 19_010_800), "1.0–19.0 M");
        assert_eq!(million_range(3_483_000, 29_867_800), "3.5–29.9 M");
        assert_eq!(million_range(1_000_000, 1_040_000), "1.0 M");
        assert_eq!(million_range(1_000_000, 1_000_000), "1.0 M");
    }

    #[test]
    fn a_surface_map_narrows_the_value_range_to_the_genera_it_names() {
        let mut j = crate::journal_reader::JournalData::new();
        arrive(&mut j, 7, 0, "");
        j.process_line(r#"{ "timestamp":"2026-12-21T07:01:00Z", "event":"Scan", "ScanType":"AutoScan", "BodyName":"S7", "BodyID":0, "StarSystem":"S7", "SystemAddress":7, "DistanceFromArrivalLS":0.0, "StarType":"K", "WasDiscovered":true }"#);
        j.process_line(r#"{ "timestamp":"2026-12-21T07:02:00Z", "event":"Scan", "ScanType":"Detailed", "BodyName":"S7 2 a", "BodyID":4, "StarSystem":"S7", "SystemAddress":7, "DistanceFromArrivalLS":500.0, "PlanetClass":"High metal content body", "Atmosphere":"thin carbon dioxide atmosphere", "AtmosphereType":"CarbonDioxide", "Volcanism":"", "MassEM":0.05, "SurfaceGravity":2.5, "SurfaceTemperature":180.4, "SurfacePressure":3000.0, "Landable":true, "WasDiscovered":true, "WasMapped":true }"#);
        j.process_line(r#"{ "timestamp":"2026-12-21T07:03:00Z", "event":"FSSBodySignals", "BodyName":"S7 2 a", "BodyID":4, "SystemAddress":7, "Signals":[ { "Type":"$SAA_SignalType_Biological;", "Count":1 } ] }"#);
        let parts = PanelParts { life_shows: LifeShows::ValueRange, ..PanelParts::default() };
        let row = |j: &crate::journal_reader::JournalData| system(&Place::of(j), None, &parts).unwrap().rows.remove(0);
        let before = row(&j);
        assert_eq!((before.name.as_str(), before.distance.as_str()), ("2 a", "1.0–19.0 M"));
        j.process_line(r#"{ "timestamp":"2026-12-21T07:05:23Z", "event":"SAAScanComplete", "BodyName":"S7 2 a", "SystemAddress":7, "BodyID":4, "ProbesUsed":4, "EfficiencyTarget":6 }"#);
        j.process_line(r#"{ "timestamp":"2026-12-21T07:05:23Z", "event":"SAASignalsFound", "BodyName":"S7 2 a", "SystemAddress":7, "BodyID":4, "Signals":[ { "Type":"$SAA_SignalType_Biological;", "Count":1 } ], "Genuses":[ { "Genus":"$Codex_Ent_Bacterial_Genus_Name;", "Genus_Localised":"Bacterium" } ] }"#);
        let after = row(&j);
        assert_eq!((after.name.as_str(), after.distance.as_str()), ("2 a", "1.0 M"));
    }

    #[test]
    fn the_life_row_shows_the_range_in_place_of_the_distance_when_asked_and_known() {
        let (mut place, body) = living_planet();
        place.system_address = 7;
        place.bio_bodies = vec![(4, 3)];
        let row = |place: &Place, shows| life_signals(place, None, shows).0.remove(0);
        assert_eq!(row(&place, LifeShows::Distance).distance, "0 ls");
        let ranged = row(&place, LifeShows::ValueRange);
        assert_eq!((ranged.distance.as_str(), ranged.value.as_str(), ranged.name.as_str()), ("3.5–29.9 M", "3 bio", "2 a"));
        // Some analysed already: the range stays the planet's.
        let mut finds = BodyFinds::default();
        let line = r#"{ "timestamp":"2026-10-13T07:05:52Z", "event":"ScanOrganic", "ScanType":"Analyse", "Genus":"$Codex_Ent_Stratum_Genus_Name;", "Species":"$Codex_Ent_Stratum_07_Name;", "Species_Localised":"Stratum 7", "SystemAddress":7, "Body":4 }"#;
        crate::journal_follow::feed(&mut finds, format!("{line}\n").as_bytes());
        let ranged = life_signals(&place, Some(&finds), LifeShows::ValueRange).0.remove(0);
        assert_eq!((ranged.distance.as_str(), ranged.value.as_str()), ("3.5–29.9 M", "1 of 3 bio"));
        // Without facts the distance stays, never an empty place.
        place.bodies.iter_mut().for_each(|b| b.exo = None);
        assert_eq!(row(&place, LifeShows::ValueRange).distance, "0 ls");
        // The mapping rows and the planet keep their distance.
        let all = PanelParts { life_shows: LifeShows::ValueRange, ..PanelParts::default() };
        assert!(system(&place, None, &all).unwrap().rows.iter().all(|r| r.distance.ends_with(" ls")));
        let _ = body;
    }

    /// With `EDCAS_PANEL_RANGE_OUT` set (a folder), the long range's panel and the distance's
    /// are written there as raw RGBA, to look at.
    #[test]
    fn paints_the_long_range() {
        let (mut place, body) = living_planet();
        place.system_address = 7;
        place.bio_bodies = vec![(4, 5), (5, 4), (6, 3)];
        let discovery = Some(crate::journal_reader::Discovery { discovered: true, mapped: false, footfalled: Some(false), reported: false });
        let mut bodies = vec![BodyScan { discovery, distance_from_arrival_ls: 1902.0, ..body.clone() }];
        bodies[0].body_name = "Sys 2 a".to_string();
        for (id, name) in [(5, "Sys 3"), (6, "Sys 12 b")] {
            bodies.push(BodyScan { body_id: id, body_name: name.to_string(), discovery, distance_from_arrival_ls: 120_000.0 * f32::from(id as u8), ..body.clone() });
        }
        place.bodies.extend(bodies.into_iter().skip(0).map(|mut b| {
            b.discovery = discovery;
            b
        }));
        place.bodies.retain(|b| b.body_id != 4 || b.discovery.is_some());
        let painter = &mut Painter::default();
        for shows in [LifeShows::Distance, LifeShows::ValueRange] {
            let parts = PanelParts { life_shows: shows, mapping: false, ..PanelParts::default() };
            let content = system(&place, None, &parts).unwrap();
            if shows == LifeShows::ValueRange {
                assert!(content.rows.iter().any(|r| r.distance.contains('–')), "{:?}", content.rows);
            }
            let pixels = painter.paint(&content);
            let [_, height] = size_of(&content);
            assert!((0..SIZE * SIZE).all(|i| pixels[i * 4 + 3] == 0 || ((i % SIZE) as f32 <= WIDTH && (i / SIZE) as f32 <= height)));
            if let Ok(dir) = std::env::var("EDCAS_PANEL_RANGE_OUT") {
                std::fs::write(format!("{dir}/{shows:?}.rgba"), &pixels).unwrap();
            }
        }
    }

    #[test]
    fn the_systems_bodies_with_life_signals_and_the_parts_switched_off() {
        let (mut place, body) = living_planet();
        place.system_address = 7;
        place.bio_bodies = vec![(4, 3)];
        let all = PanelParts::default();
        let content = system(&place, None, &all).unwrap();
        assert_eq!((content.title.as_str(), content.foot.as_str()), ("Life signals", "1 body with life"));
        assert_eq!((content.rows[0].name.as_str(), content.rows[0].value.as_str(), content.rows[0].kind.as_str()), ("2 a", "3 bio", "High metal"));
        assert_eq!(system(&place, None, &PanelParts { life_signals: false, ..all }), None);

        // With bodies worth mapping: one list, the mapping first.
        place.bodies.extend(sample_bodies());
        let content = system(&place, None, &all).unwrap();
        assert_eq!((content.title.as_str(), content.rows.len(), content.rows.last().unwrap().value.as_str()), ("System", 4, "3 bio"));
        assert!(content.foot.ends_with("in all · 1 body with life"), "{}", content.foot);
        assert_eq!(system(&place, None, &PanelParts { mapping: false, ..all }).unwrap().title, "Life signals");
        assert_eq!(system(&place, None, &PanelParts { life_signals: false, ..all }).unwrap().title, "WORTH MAPPING");

        // The kinds analysed count down; a body with all of them done leaves the list.
        use crate::journal_follow::feed;
        let line = |n: u8| format!(r#"{{ "timestamp":"2026-10-13T07:05:52Z", "event":"ScanOrganic", "ScanType":"Analyse", "Genus":"$Codex_Ent_Stratum_Genus_Name;", "Species":"$Codex_Ent_Stratum_0{n}_Name;", "Species_Localised":"Stratum {n}", "SystemAddress":7, "Body":4 }}"#);
        let mut finds = BodyFinds::default();
        feed(&mut finds, format!("{}\n", line(7)).as_bytes());
        assert_eq!(life_signals(&place, Some(&finds), LifeShows::Distance).0[0].value, "1 of 3 bio");
        feed(&mut finds, format!("{}\n{}\n", line(1), line(2)).as_bytes());
        assert!(life_signals(&place, Some(&finds), LifeShows::Distance).0.is_empty());

        // The planet's parts.
        let facts = planet(&place, &body, &[], &PanelParts { planet_life: false, ..all }).unwrap();
        assert_eq!((facts.rows.len(), facts.foot.as_str()), (2, ""));
        let life = planet(&place, &body, &[], &PanelParts { planet: false, ..all }).unwrap();
        assert!(life.rows.iter().all(|r| r.kind.starts_with("Possible")) && !life.rows.is_empty(), "{:?}", life.rows);
        assert_eq!(planet(&place, &body, &[], &PanelParts { planet: false, planet_life: false, ..all }), None);
    }

    #[test]
    fn names_and_numbers() {
        assert_eq!(strip_word("thin ammonia atmosphere", "atmosphere"), "thin ammonia");
        assert_eq!(strip_word("", "atmosphere"), "");
        assert_eq!(atmospheres(101_325.0), "1.00 atm");
        assert_eq!(atmospheres(6_000_000.0), "59 atm");
        assert_eq!(short_name("Sol", "Sol 3 a"), "3 a");
        assert_eq!(short_name("Sol", "Earth"), "Earth");
        assert_eq!(short_name("Sol", "Sol"), "Sol");
        assert_eq!(short_name("", "Sol 3"), "Sol 3");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
        assert_eq!(millions(1_250_000), "1.2 M");
    }

    /// The painted picture: the right size, the rule over the title in the HUD's colour, no
    /// box (transparent left of the panel, between its lines and under it), the names in the
    /// brightened colour. With `EDCAS_PANEL_OUT` set the raw picture is also written there, to
    /// look at.
    #[test]
    fn paints_the_panel() {
        let content = sample_content();
        let pixels = Painter::default().paint(&content);
        assert_eq!(pixels.len(), SIZE * SIZE * 4);
        if let Ok(path) = std::env::var("EDCAS_PANEL_OUT") {
            std::fs::write(path, &pixels).unwrap();
        }
        let at = |x: usize, y: usize| -> [u8; 4] { pixels[(y * SIZE + x) * 4..][..4].try_into().unwrap() };
        let [r, g, b, a] = at(200, 1);
        assert!(r > 200 && (90..170).contains(&g) && b < 60 && a > 120, "the rule over the title is Elite's orange: {:?}", at(200, 1));
        assert_eq!(at(WIDTH as usize + 40, 20), [0, 0, 0, 0], "nothing right of the panel");
        assert_eq!(at(180, 30), [0, 0, 0, 0], "no box behind the text");
        let [_, height] = size_of(&content);
        assert!((0..SIZE * SIZE).all(|i| pixels[i * 4 + 3] == 0 || ((i % SIZE) as f32 <= WIDTH && (i / SIZE) as f32 <= height)), "all of it inside the size the shader is told");
        assert_eq!(at(SIZE / 2, SIZE - 5), [0, 0, 0, 0], "transparent under the panel");
        let lit = (0..SIZE * SIZE).filter(|i| pixels[i * 4 + 3] > 200 && pixels[i * 4] > 220 && pixels[i * 4 + 1] > 120 && pixels[i * 4 + 2] < 140).count();
        assert!(lit > 300, "the text is painted in the HUD's colour: {lit} such pixels");

        let blue = Content { paint: Paint::plain([40, 120, 255]), ..content.clone() };
        let pixels = Painter::default().paint(&blue);
        let [r, _, b, a] = <[u8; 4]>::try_from(&pixels[(SIZE + 200) * 4..][..4]).unwrap();
        assert!(b > 200 && r < 90 && a > 120, "the rule follows the content's colour");

        // A fade across: the rule over the title red at its left end, blue at its right one.
        let fade = Content { paint: Paint { colour: [255, 0, 0], fade: Some(([0, 0, 255], FadeWay::Across)) }, ..content };
        let pixels = Painter::default().paint(&fade);
        let at = |x: usize, y: usize| -> [u8; 4] { pixels[(y * SIZE + x) * 4..][..4].try_into().unwrap() };
        let (l, r) = (at(60, 1), at(WIDTH as usize - 6, 1));
        assert!(l[0] > 180 && l[2] < 80 && r[2] > 220 && r[0] < 40, "left {l:?}, right {r:?}");
    }

    #[test]
    fn the_hud_colour_is_the_players_own_where_edcas_recolours_the_hud() {
        let mut g = GameGraphicsSettings::default();
        assert_eq!(hud_colour(&g), ELITE_ORANGE);
        g.hud_colour = true;
        g.hud_parts.panels.look = PartLook::Colour;
        g.hud_parts.panels.colour = "#2878ff".to_string();
        assert_eq!(hud_colour(&g), [0x28, 0x78, 0xff], "the panels' colour while the lines are Elite's");
        g.hud_parts.lines.look = PartLook::Colour;
        g.hud_parts.lines.colour = "#ffffff".to_string();
        assert_eq!(hud_colour(&g), [255, 255, 255], "the head-up lines' colour first");
        g.hud_colour = false;
        assert_eq!(hud_colour(&g), ELITE_ORANGE, "HUD colours switched off");
    }

    #[test]
    fn the_panels_own_colour_and_place_come_from_the_settings() {
        let mut g = GameGraphicsSettings::default();
        assert_eq!(paint_of(&g), Paint::plain(ELITE_ORANGE), "the HUD's unless the player picks one");
        assert_eq!(place_of(&g), [1.0, 0.3]);
        g.info_panel_colour = PartSetting { look: PartLook::Colour, colour: "#00ff80".to_string(), fade_to: String::new(), fade_way: FadeWay::Across };
        assert_eq!(paint_of(&g), Paint::plain([0, 255, 128]));
        g.info_panel_colour.fade_to = "255,0,0".to_string();
        g.info_panel_colour.fade_way = FadeWay::Up;
        assert_eq!(paint_of(&g), Paint { colour: [0, 255, 128], fade: Some(([255, 0, 0], FadeWay::Up)) });
        g.info_panel_colour.colour = "no colour".to_string();
        assert_eq!(paint_of(&g), Paint::plain(ELITE_ORANGE), "a colour that is none: the HUD's");
        (g.info_panel_x, g.info_panel_y) = (0, 100);
        assert_eq!(place_of(&g), [0.0, 1.0]);
    }

    #[test]
    fn the_same_content_paints_the_same_picture() {
        let content = sample_content();
        let mut painter = Painter::default();
        assert_eq!(painter.paint(&content), painter.paint(&content));
    }

    #[test]
    fn writes_the_file_once_per_content() {
        let dir = std::env::temp_dir().join(format!("edcas-info-panel-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
        let mut writer = Writer::default();
        assert!(!writer.step(&dir, &sample_content()), "no dll that shows live textures: nothing written");
        assert!(!dir.join(FILE).exists());
        // EDCAS's 3DMigoto is known by the keys it reads: params_file (bytes) and live_file (wide).
        let mut dll = b"params_file=".to_vec();
        dll.extend("live_file".encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(dir.join("d3d11.dll"), dll).unwrap();
        let mut writer = Writer::default();
        let content = sample_content();
        assert!(writer.step(&dir, &content));
        let path = dir.join(FILE);
        assert_eq!(std::fs::metadata(&path).unwrap().len(), (SIZE * SIZE * 4) as u64);
        let first = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(writer.step(&dir, &content));
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), first, "not written again");
        let other = Content { title: "OTHER".to_string(), ..content };
        assert!(writer.step(&dir, &other));
        assert_ne!(std::fs::metadata(&path).unwrap().modified().unwrap(), first);
        assert!(!Writer::default().step(&dir.join("missing"), &other), "no folder: not shown");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_values_files_lines() {
        assert_eq!(PanelLook::NONE.assignments(), [(SWITCH, "0".to_string())]);
        let shown = PanelLook { shown: true, place: [1.0, 0.3], size: [330.0, 202.0] };
        assert_eq!(shown.assignments(), [(SWITCH, "1".to_string()), ("x620", "1.000".to_string()), ("y620", "0.300".to_string()), ("z620", "330".to_string()), ("w620", "202".to_string())]);
    }
}
