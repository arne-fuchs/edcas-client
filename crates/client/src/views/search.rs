//! The Search tab: one field over everything edcas knows, as on edcas.de/search. All
//! shows a few matches of each kind; each other sub-tab searches one kind. Stations and
//! Factions are their full views (pins, history, details), fed from the shared field.
//! Stars finds the nearest known stars of a type, Bodies the nearest known planets of a
//! class with filters; there the field is the reference system. Brokers lists what
//! technology brokers sell, what one costs against the commander's materials and cargo, and
//! the brokers nearest the commander that sell it. Services finds the stations nearest the
//! commander with one service (a material trader of a kind, Interstellar Factors, a shipyard).

mod brokers;
mod gui;
mod services;

pub use brokers::station_search_error;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use edcas_common::api::{
    star_size, FactionRank, FactionSearchResult, NearestCommodityQuery, NearestCommodityResult, NearestModuleResult,
    BodyClassCatalog, NearestBodies, NearestStars, OutfittingModuleInfo, ShipInfo, ShipNearResponse, ShipNearRow, TechBrokerNearResponse, TechBrokerRow, ServiceNearResponse, ServiceRow, StarTypeCatalog, StarTypeGroup, PopularStation, PopularSystem, StationSuggestion, SystemSearchResult, SystemSuggestion,
};

use crate::api_client::{ApiClient, ServerMessage};
use crate::event_shim::{KeyCode, KeyEvent};
use crate::journal_reader::JournalData;
use crate::todo::TodoList;
use crate::views::{FactionsView, StationsView, ViewEvent};

/// A background request's answer, picked up by [`SearchView::poll`].
type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

/// How long the field has to rest before a search-as-you-type tab searches.
const TYPING_PAUSE: Duration = Duration::from_millis(300);
/// Matches of each kind on All.
const ALL_PER_KIND: usize = 6;
/// Rows a one-kind tab lists.
const TAB_ROWS: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchTab {
    #[default]
    All,
    Systems,
    Stations,
    Factions,
    Commodities,
    Modules,
    Ships,
    Stars,
    Bodies,
    Brokers,
    Services,
}

impl SearchTab {
    /// The order of the buttons and of `[` / `]`: places, then what you buy, then services.
    pub const TABS: [SearchTab; 11] = [
        SearchTab::All,
        SearchTab::Systems,
        SearchTab::Stars,
        SearchTab::Bodies,
        SearchTab::Stations,
        SearchTab::Factions,
        SearchTab::Commodities,
        SearchTab::Modules,
        SearchTab::Ships,
        SearchTab::Brokers,
        SearchTab::Services,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SearchTab::All => "All",
            SearchTab::Systems => "Systems",
            SearchTab::Stations => "Stations",
            SearchTab::Factions => "Factions",
            SearchTab::Commodities => "Commodities",
            SearchTab::Modules => "Modules",
            SearchTab::Ships => "Ships",
            SearchTab::Stars => "Stars",
            SearchTab::Bodies => "Bodies",
            SearchTab::Brokers => "Brokers",
            SearchTab::Services => "Services",
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            SearchTab::All => "System, station, faction, commodity or module…",
            SearchTab::Systems => "Search systems by name…",
            SearchTab::Stations => "Search stations & carriers by name, Enter…",
            SearchTab::Factions => "Search factions by name, Enter…",
            SearchTab::Commodities => "Commodity, e.g. Tritium…",
            SearchTab::Modules => "Module, e.g. Hpt_railgun…",
            SearchTab::Ships => "Ship, e.g. Python, Panther or Type-9…",
            SearchTab::Stars | SearchTab::Bodies => "Reference system (empty: your current system), Enter…",
            SearchTab::Brokers => "What a technology broker sells, e.g. SCO or Guardian…",
            SearchTab::Services => "A station service, e.g. Material Trader or Interstellar Factors…",
        }
    }

    /// Whether the tab searches as you type. Stations and Factions fetch whole records,
    /// and Stars and Bodies a search over millions of stars or planets, so they wait for
    /// Enter.
    fn live(self) -> bool {
        !matches!(self, SearchTab::Stations | SearchTab::Factions | SearchTab::Stars | SearchTab::Bodies)
    }

    /// Whether the field is the reference system of a nearest search (Stars, Bodies).
    fn takes_reference(self) -> bool {
        matches!(self, SearchTab::Stars | SearchTab::Bodies)
    }

    /// Whether the field takes a system's name (a search for systems, or the reference
    /// system of a nearest search): those tabs offer "Current system".
    pub fn takes_system(self) -> bool {
        matches!(self, SearchTab::All | SearchTab::Systems | SearchTab::Stars | SearchTab::Bodies)
    }

    fn index(self) -> usize {
        Self::TABS.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// A few matches of each kind the server searches, for All.
#[derive(Clone, Default)]
pub struct Matches {
    pub systems: Vec<SystemSuggestion>,
    pub stations: Vec<StationSuggestion>,
    pub factions: Vec<FactionSearchResult>,
}

/// What All shows before anything is typed: where commanders go most.
#[derive(Clone, Default)]
pub struct Overview {
    pub systems: Vec<PopularSystem>,
    pub stations: Vec<PopularStation>,
    pub factions: Vec<FactionRank>,
}

// ------------------------------------------------------------------- Stars

/// What the Stars sub-tab searches for: a group of star types or one type, by the name
/// the server takes in `star_type`, or every type (with a size only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StarChoice {
    Any,
    Group(String),
    Type(String),
}

impl StarChoice {
    /// The `star_type` token; none for every type.
    pub fn token(&self) -> Option<&str> {
        match self {
            StarChoice::Any => None,
            StarChoice::Group(g) | StarChoice::Type(g) => Some(g),
        }
    }

    pub fn label(&self) -> String {
        match self {
            StarChoice::Any => "Any kind".into(),
            StarChoice::Group(g) => group_label(g),
            StarChoice::Type(t) => t.clone(),
        }
    }

    /// "Main star only" as a pilot means it: a star to scoop at (Scoopable, or one of its
    /// types O B A F G K M) or to boost at (Neutron, type N) right on arrival. Other kinds
    /// (giants, white dwarfs, carbon stars …) are worth a detour to any star of the system.
    pub fn main_star_default(&self) -> bool {
        match self {
            StarChoice::Any => false,
            StarChoice::Group(g) => matches!(g.as_str(), "scoopable" | "neutron"),
            StarChoice::Type(t) => ["O", "B", "A", "F", "G", "K", "M", "N"].iter().any(|s| s.eq_ignore_ascii_case(t)),
        }
    }
}

/// The groups this client knows, with their readable labels. The picker sorts by label.
const STAR_GROUP_LABELS: &[(&str, &str)] = &[
    ("scoopable", "Scoopable (KGBFOAM)"),
    ("neutron", "Neutron"),
    ("white_dwarf", "White dwarf"),
    ("black_hole", "Black hole"),
    ("carbon", "Carbon"),
    ("wolf_rayet", "Wolf-Rayet"),
    ("s_type", "S-type"),
    ("brown_dwarf", "Brown dwarf"),
    ("proto", "Proto"),
    ("giant", "Giant"),
];

/// A group's readable label; a group this client does not know yet gets its name with
/// spaces for underscores.
pub fn group_label(name: &str) -> String {
    STAR_GROUP_LABELS
        .iter()
        .find(|(g, _)| *g == name)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| spaced_title(name))
}

/// `dark_matter` as "Dark matter".
fn spaced_title(name: &str) -> String {
    let spaced = name.replace('_', " ");
    let mut c = spaced.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// What a search is for, as the Stars sub-tab names it: the kind, the size, or both
/// ("Supergiant", "Scoopable (KGBFOAM) giant").
pub fn star_search_label(choice: &StarChoice, size: Option<&str>) -> String {
    match (choice, size.and_then(star_size)) {
        (StarChoice::Any, Some(s)) => s.label.to_string(),
        (c, Some(s)) => format!("{} {}", c.label(), s.label.to_lowercase()),
        (c, None) => c.label(),
    }
}

/// The picker's entries: "Any kind" (searches by size), the groups, then every single type
/// the data has with its count (`None` for a group). Groups and types are each in
/// alphabetical order of what the list shows, whatever order the server sends (it sends
/// the types by count). Without a catalog (the request failed) it falls back to the known
/// groups.
pub fn star_choices(catalog: Option<&StarTypeCatalog>) -> Vec<(StarChoice, Option<i64>)> {
    let groups: Vec<StarTypeGroup> = match catalog {
        Some(c) if !c.groups.is_empty() => c.groups.clone(),
        _ => STAR_GROUP_LABELS.iter().map(|(g, _)| StarTypeGroup { name: g.to_string(), types: Vec::new() }).collect(),
    };
    let by_label = |entries: &mut Vec<(StarChoice, Option<i64>)>| entries.sort_by_cached_key(|(c, _)| c.label().to_lowercase());
    let mut out: Vec<(StarChoice, Option<i64>)> = groups.into_iter().map(|g| (StarChoice::Group(g.name), None)).collect();
    by_label(&mut out);
    out.insert(0, (StarChoice::Any, None));
    if let Some(c) = catalog {
        let mut types: Vec<(StarChoice, Option<i64>)> = c.types.iter().map(|t| (StarChoice::Type(t.label.clone()), Some(t.count))).collect();
        by_label(&mut types);
        out.extend(types);
    }
    out
}

/// The query pairs for `GET /api/v1/nearest/stars`, or what is wrong with the input.
/// `size` is a key of `STAR_SIZES`; `system` is the reference system (already defaulted to
/// the current one); `max_distance` is the field's text, empty for no limit.
pub fn star_query(
    choice: &StarChoice,
    size: Option<&str>,
    system: &str,
    main_star: bool,
    max_distance: &str,
    limit: usize,
) -> Result<Vec<(&'static str, String)>, String> {
    if choice.token().is_none() && size.is_none() {
        return Err("Pick a size to search stars of any kind".into());
    }
    let system = system.trim();
    if system.is_empty() {
        return Err("Your current system isn't known yet — type a reference system".into());
    }
    let mut q = vec![("reference_system", system.to_string()), ("limit", limit.to_string())];
    if let Some(t) = choice.token() {
        q.push(("star_type", t.to_string()));
    }
    if let Some(s) = size {
        q.push(("size", s.to_string()));
    }
    if main_star {
        q.push(("main_star", "true".into()));
    }
    if let Some(d) = parse_max_distance(max_distance)? {
        q.push(("max_distance", d.to_string()));
    }
    Ok(q)
}

/// The max-distance field in light years: empty is no limit. One decimal separator, `.` or
/// `,`, is allowed ("12,5" is 12.5); a separator before exactly three digits ("1,000") could
/// be either a decimal or a thousands separator, so it is refused, as is more than one.
pub fn parse_max_distance(text: &str) -> Result<Option<f64>, String> {
    let raw = text.trim();
    let d = raw.strip_suffix("ly").unwrap_or(raw).trim();
    if d.is_empty() {
        return Ok(None);
    }
    let seps: Vec<usize> = d.char_indices().filter(|(_, c)| matches!(c, '.' | ',')).map(|(i, _)| i).collect();
    match seps.as_slice() {
        [] => {}
        [i] => {
            let (whole, frac) = (&d[..*i], &d[i + 1..]);
            if frac.len() == 3 && frac.chars().all(|c| c.is_ascii_digit()) {
                let small = format!("{whole}.{frac}").parse::<f64>().map(|v| v.to_string()).unwrap_or_else(|_| format!("{whole}.{frac}"));
                return Err(format!("{d} could be {small} or {whole}{frac}: write it without separators"));
            }
        }
        _ => return Err(format!("{d} has more than one separator: write it without separators")),
    }
    match d.replace(',', ".").parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => Ok(Some(v)),
        _ => Err(format!("Max distance '{d}' isn't a number of light years above 0")),
    }
}

/// The search's failure as a status line: for a time-out (503) the client's own advice,
/// otherwise the server's reason, capitalised (with the system for an unknown one), or the
/// connection error.
pub fn star_error(e: &anyhow::Error, system: &str) -> String {
    match e.downcast_ref::<ServerMessage>() {
        // The server's reason names its own parameters; say it the client's way.
        Some(m) if m.status == 503 => "The search took too long. Set a max distance and try again.".into(),
        Some(m) => {
            let mut c = m.text.chars();
            let text: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
            if m.status == 404 { format!("{text}: '{system}'") } else { text }
        }
        None => format!("Search failed: {e:#}"),
    }
}

/// `n` in words for the coverage line: "1,490 known stars of this kind".
pub fn known_line(n: i64) -> String {
    match n {
        0 => "No stars of this kind are known yet".into(),
        1 => "1 known star of this kind".into(),
        n => format!("{} known stars of this kind", edcas_common::format::group_thousands(n)),
    }
}

/// Rows the Stars sub-tab asks for.
const STAR_ROWS: usize = 25;

// ------------------------------------------------------------------ Bodies

/// What the Bodies sub-tab searches for: any planet, a group of planet classes or one
/// class, by the name the server takes in `planet_class`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BodyChoice {
    Any,
    Group(String),
    Class(String),
}

impl BodyChoice {
    /// The `planet_class` token; none for any planet.
    pub fn token(&self) -> Option<&str> {
        match self {
            BodyChoice::Any => None,
            BodyChoice::Group(g) | BodyChoice::Class(g) => Some(g),
        }
    }

    pub fn label(&self) -> String {
        match self {
            BodyChoice::Any => "Any planet".into(),
            BodyChoice::Group(g) => body_group_label(g),
            BodyChoice::Class(c) => c.clone(),
        }
    }

    /// The kind in a sentence: "No Earthlike world is known …".
    fn noun(&self) -> String {
        match self {
            BodyChoice::Any => "planet".into(),
            c => c.label(),
        }
    }
}

/// Planet class groups in the order the picker shows them, with their readable labels.
const BODY_GROUP_LABELS: &[(&str, &str)] = &[
    ("terrestrial", "Terrestrial"),
    ("high_value", "High value (ELW, WW, AW)"),
    ("elw", "Earthlike world"),
    ("ww", "Water world"),
    ("aw", "Ammonia world"),
    ("hmc", "High metal content"),
    ("gas_giant", "Gas giant"),
    ("life_giant", "Gas giant with life"),
];

/// A planet class group's readable label (a group this client does not know yet gets its
/// name with spaces for underscores).
pub fn body_group_label(name: &str) -> String {
    BODY_GROUP_LABELS.iter().find(|(g, _)| *g == name).map(|(_, l)| l.to_string()).unwrap_or_else(|| spaced_title(name))
}

/// The picker's entries: Any planet, the groups, then every class the data has; groups
/// and classes each in alphabetical order of what the list shows (the server sends the
/// classes by count). Counts come from the catalog: a class's own, a group's the sum of
/// its classes, Any the sum of all; `None` while the server has no counts. Without a
/// catalog: Any and the known groups.
pub fn body_choices(catalog: Option<&BodyClassCatalog>) -> Vec<(BodyChoice, Option<i64>)> {
    let counted = catalog.filter(|c| !c.classes.is_empty());
    let count_of = |class: &str| counted.map(|c| c.classes.iter().filter(|e| e.label == class).map(|e| e.count).sum::<i64>());
    let mut out = vec![(BodyChoice::Any, counted.map(|c| c.classes.iter().map(|e| e.count).sum()))];
    let groups: Vec<(String, Vec<String>)> = match catalog {
        Some(c) if !c.groups.is_empty() => c.groups.iter().map(|g| (g.name.clone(), g.classes.clone())).collect(),
        _ => BODY_GROUP_LABELS.iter().map(|(g, _)| (g.to_string(), Vec::new())).collect(),
    };
    let by_label = |entries: &mut Vec<(BodyChoice, Option<i64>)>| entries.sort_by_cached_key(|(c, _)| c.label().to_lowercase());
    let mut kinds: Vec<(BodyChoice, Option<i64>)> = groups
        .into_iter()
        .map(|(name, classes)| (BodyChoice::Group(name), counted.map(|_| classes.iter().filter_map(|c| count_of(c)).sum())))
        .collect();
    by_label(&mut kinds);
    out.extend(kinds);
    if let Some(c) = catalog {
        let mut classes: Vec<(BodyChoice, Option<i64>)> = c.classes.iter().map(|e| (BodyChoice::Class(e.label.clone()), Some(e.count))).collect();
        by_label(&mut classes);
        out.extend(classes);
    }
    out
}

/// A yes / no filter that may be off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tri {
    #[default]
    Any,
    Yes,
    No,
}

impl Tri {
    pub const ALL: [Tri; 3] = [Tri::Any, Tri::Yes, Tri::No];

    pub fn label(self) -> &'static str {
        match self {
            Tri::Any => "any",
            Tri::Yes => "yes",
            Tri::No => "no",
        }
    }

    fn param(self) -> Option<&'static str> {
        match self {
            Tri::Any => None,
            Tri::Yes => Some("true"),
            Tri::No => Some("false"),
        }
    }
}

/// The Bodies sub-tab's filters, as set in its controls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyFilters {
    pub landable: Tri,
    pub terraformable: Tri,
    pub ringed: Tri,
    pub volcanism: Tri,
    /// An atmosphere type as the server lists it (`CarbonDioxide`, `None` for none).
    pub atmosphere: Option<String>,
    /// At least this many biological / geological signals; 0 is off.
    pub min_bio: u32,
    pub min_geo: u32,
    /// Max gravity in g as typed; empty for none.
    pub max_gravity: String,
    /// Max distance in ly as typed; empty for none.
    pub max_distance: String,
}

impl BodyFilters {
    /// Whether anything but the distance narrows the search.
    fn any_set(&self) -> bool {
        [self.landable, self.terraformable, self.ringed, self.volcanism].iter().any(|t| *t != Tri::Any)
            || self.atmosphere.is_some()
            || self.min_bio > 0
            || self.min_geo > 0
            || !self.max_gravity.trim().is_empty()
    }
}

/// The query pairs for `GET /api/v1/nearest/bodies`, or what is wrong with the input.
/// `system` is the reference system (already defaulted to the current one).
pub fn body_query(choice: &BodyChoice, system: &str, f: &BodyFilters, limit: usize) -> Result<Vec<(&'static str, String)>, String> {
    let system = system.trim();
    if system.is_empty() {
        return Err("Your current system isn't known yet — type a reference system".into());
    }
    let mut q = Vec::new();
    if let Some(t) = choice.token() {
        q.push(("planet_class", t.to_string()));
    }
    q.push(("reference_system", system.to_string()));
    q.push(("limit", limit.to_string()));
    for (key, tri) in [("landable", f.landable), ("terraformable", f.terraformable), ("ringed", f.ringed), ("volcanism", f.volcanism)] {
        if let Some(v) = tri.param() {
            q.push((key, v.to_string()));
        }
    }
    if let Some(a) = f.atmosphere.as_deref() {
        q.push(("atmosphere_type", a.to_string()));
    }
    if f.min_bio > 0 {
        q.push(("min_bio", f.min_bio.to_string()));
    }
    if f.min_geo > 0 {
        q.push(("min_geo", f.min_geo.to_string()));
    }
    if let Some(g) = parse_max_gravity(&f.max_gravity)? {
        q.push(("max_gravity", g.to_string()));
    }
    if let Some(d) = parse_max_distance(&f.max_distance)? {
        q.push(("max_distance", d.to_string()));
    }
    Ok(q)
}

/// The max-gravity field in g: empty is no limit; `.` or `,` as the one decimal separator.
pub fn parse_max_gravity(text: &str) -> Result<Option<f64>, String> {
    let raw = text.trim();
    let g = raw.strip_suffix('g').unwrap_or(raw).trim();
    if g.is_empty() {
        return Ok(None);
    }
    if g.chars().filter(|c| matches!(c, '.' | ',')).count() > 1 {
        return Err(format!("Max gravity '{g}' has more than one separator"));
    }
    match g.replace(',', ".").parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => Ok(Some(v)),
        _ => Err(format!("Max gravity '{g}' isn't a number of g above 0")),
    }
}

/// The search's failure as a status line, as [`star_error`]; a 503 says whether the
/// server's index is still being built or the search took too long.
pub fn body_error(e: &anyhow::Error, system: &str) -> String {
    match e.downcast_ref::<ServerMessage>() {
        Some(m) if m.status == 503 && m.text.contains("still being built") => {
            "The body search index is still being built on the server. Try again in a few minutes.".into()
        }
        Some(m) if m.status == 503 => "The search took too long. Set a max distance or loosen the filters and try again.".into(),
        _ => star_error(e, system),
    }
}

/// `n` in words for the coverage line: "32,592 known planets of this kind".
pub fn known_bodies_line(n: i64) -> String {
    match n {
        0 => "No planets of this kind are known yet".into(),
        1 => "1 known planet of this kind".into(),
        n => format!("{} known planets of this kind", edcas_common::format::group_thousands(n)),
    }
}

/// Rows the Bodies sub-tab asks for.
const BODY_ROWS: usize = 25;

pub struct SearchView {
    pub tab: SearchTab,
    pub query: String,
    /// Put the caret in the field on the next frame.
    focus_field: bool,
    /// What the field showed last frame: a different `query` was set by a pick, and the
    /// caret goes to its end.
    field_text: String,
    /// When the field last changed, for the tabs that search as you type.
    edited: Option<Instant>,
    /// The query the shown All / Systems results are for.
    searched: String,
    status: String,
    loading: bool,
    /// The highlighted row of a one-kind tab's list.
    selected: usize,

    matches: Matches,
    matches_slot: Slot<Matches>,
    overview: Option<Overview>,
    overview_slot: Slot<Overview>,
    systems: Vec<SystemSearchResult>,
    systems_slot: Slot<Vec<SystemSearchResult>>,

    /// The commodity whose nearest markets are shown.
    commodity: Option<String>,
    commodity_rows: Vec<NearestCommodityResult>,
    commodity_slot: Slot<Vec<NearestCommodityResult>>,

    /// Every module some station sells, fetched once.
    modules: Vec<OutfittingModuleInfo>,
    modules_slot: Slot<Vec<OutfittingModuleInfo>>,
    modules_asked: bool,
    /// The module whose nearest sellers are shown.
    module: Option<String>,
    module_rows: Vec<NearestModuleResult>,
    module_slot: Slot<Vec<NearestModuleResult>>,

    /// Every ship some shipyard lists, fetched once.
    ships: Vec<ShipInfo>,
    ships_slot: Slot<Vec<ShipInfo>>,
    ships_asked: bool,
    /// The ship (its lower-case code) whose nearest shipyards are shown.
    ship: Option<String>,
    ship_rows: Vec<ShipNearRow>,
    ship_slot: Slot<ShipNearResponse>,

    /// The Stars sub-tab's reference system: what the field shows there.
    star_system: String,
    /// The type groups and types for the picker, fetched once.
    star_catalog: Option<StarTypeCatalog>,
    star_catalog_slot: Slot<StarTypeCatalog>,
    star_catalog_asked: bool,
    star_choice: Option<StarChoice>,
    /// The size filter, a key of `STAR_SIZES`; `None` for any size.
    star_size: Option<&'static str>,
    star_main_only: bool,
    /// Max distance in ly as typed; empty for none.
    star_max_distance: String,
    stars: Option<NearestStars>,
    stars_slot: Slot<NearestStars>,
    /// The highlighted picker entry, while no results are shown.
    star_pick: usize,

    /// The Bodies sub-tab's reference system: what the field shows there.
    body_system: String,
    /// The class groups, classes and atmosphere types for the picker, fetched once.
    body_catalog: Option<BodyClassCatalog>,
    body_catalog_slot: Slot<BodyClassCatalog>,
    body_catalog_asked: bool,
    body_choice: Option<BodyChoice>,
    body_filters: BodyFilters,
    bodies: Option<NearestBodies>,
    bodies_slot: Slot<NearestBodies>,
    /// The highlighted picker entry, while no results are shown.
    body_pick: usize,

    /// Brokers: the picked item's catalogue key.
    broker_item: Option<String>,
    /// The highlighted entry of the item list.
    broker_pick: usize,
    /// Brokers and Services: only stations with this pad: 'L', 'M', or 'S' for any. Preset
    /// from the ship on the first visit to either.
    station_pad: Option<char>,
    /// The system the shown stations are nearest to.
    broker_from: String,
    broker_rows: Vec<TechBrokerRow>,
    broker_slot: Slot<TechBrokerNearResponse>,

    /// Services: the picked service's key.
    service: Option<&'static str>,
    /// The highlighted entry of the service list.
    service_pick: usize,
    service_filters: services::ServiceFilters,
    /// The system the shown stations are nearest to.
    service_from: String,
    service_rows: Vec<ServiceRow>,
    service_slot: Slot<ServiceNearResponse>,
    clipboard: Option<arboard::Clipboard>,
}

fn slot<T>() -> Slot<T> {
    Arc::new(Mutex::new(None))
}

/// Runs `fetch` in the background and leaves its answer in `slot`.
fn fetch<T, F>(api: &ApiClient, slot: &Slot<T>, fetch: impl FnOnce(ApiClient) -> F + Send + 'static)
where
    T: Send + 'static,
    F: std::future::Future<Output = anyhow::Result<T>> + Send + 'static,
{
    let slot = Arc::clone(slot);
    let api_owned = api.clone();
    api.spawn(async move {
        let result = fetch(api_owned).await.map_err(|e| format!("{e:#}"));
        *slot.lock().unwrap() = Some(result);
    });
}

fn take<T>(slot: &Slot<T>) -> Option<Result<T, String>> {
    slot.lock().unwrap().take()
}

/// How far from the commander the ship search looks (the server's own limit).
const SHIP_RADIUS_LY: f64 = 1000.0;

/// The lower-case words of a ship's name or code: `Type-9 Heavy` → `type`, `9`, `heavy`.
fn ship_words(s: &str) -> Vec<String> {
    s.split(|c: char| c.is_whitespace() || c == '_' || c == '-').filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

impl Default for SearchView {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchView {
    pub fn new() -> Self {
        Self {
            tab: SearchTab::All,
            query: String::new(),
            focus_field: true,
            field_text: String::new(),
            edited: None,
            searched: String::new(),
            status: String::new(),
            loading: false,
            selected: 0,
            matches: Matches::default(),
            matches_slot: slot(),
            overview: None,
            overview_slot: slot(),
            systems: Vec::new(),
            systems_slot: slot(),
            commodity: None,
            commodity_rows: Vec::new(),
            commodity_slot: slot(),
            modules: Vec::new(),
            modules_slot: slot(),
            modules_asked: false,
            module: None,
            module_rows: Vec::new(),
            module_slot: slot(),
            ships: Vec::new(),
            ships_slot: slot(),
            ships_asked: false,
            ship: None,
            ship_rows: Vec::new(),
            ship_slot: slot(),
            star_system: String::new(),
            star_catalog: None,
            star_catalog_slot: slot(),
            star_catalog_asked: false,
            star_choice: None,
            star_size: None,
            star_main_only: false,
            star_max_distance: String::new(),
            stars: None,
            stars_slot: slot(),
            star_pick: 0,
            body_system: String::new(),
            body_catalog: None,
            body_catalog_slot: slot(),
            body_catalog_asked: false,
            body_choice: None,
            body_filters: BodyFilters::default(),
            bodies: None,
            bodies_slot: slot(),
            body_pick: 0,
            broker_item: None,
            broker_pick: 0,
            station_pad: None,
            broker_from: String::new(),
            broker_rows: Vec::new(),
            broker_slot: slot(),
            service: None,
            service_pick: 0,
            service_filters: services::ServiceFilters::default(),
            service_from: String::new(),
            service_rows: Vec::new(),
            service_slot: slot(),
            clipboard: None,
        }
    }

    /// Entering the tab: fetches what All and Modules need once, and refreshes the
    /// embedded view of the current sub-tab.
    pub fn on_enter(&mut self, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        self.focus_field = true;
        if self.overview.is_none() {
            fetch(api, &self.overview_slot, |api| async move {
                let (systems, stations, factions) = tokio::join!(api.popular_systems(), api.popular_stations(), api.top_factions());
                Ok(Overview { systems: systems?, stations: stations?, factions: factions? })
            });
        }
        if !self.modules_asked {
            self.modules_asked = true;
            fetch(api, &self.modules_slot, |api| async move { api.outfitting_modules().await });
        }
        if !self.ships_asked {
            self.ships_asked = true;
            fetch(api, &self.ships_slot, |api| async move { api.ships().await });
        }
        match self.tab {
            SearchTab::Stations => stations.on_enter(api, journal),
            SearchTab::Factions => factions.on_enter(api),
            SearchTab::Stars => self.stars_enter(api, journal),
            SearchTab::Bodies => self.bodies_enter(api, journal),
            SearchTab::Brokers | SearchTab::Services => self.preset_pad(journal),
            _ => {}
        }
    }

    /// Switches the sub-tab, searching the new one for what is in the field.
    pub fn set_tab(&mut self, tab: SearchTab, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        if tab == self.tab {
            return;
        }
        self.tab = tab;
        self.selected = 0;
        self.status.clear();
        self.focus_field = true;
        match tab {
            SearchTab::Stations => stations.on_enter(api, journal),
            SearchTab::Factions => factions.on_enter(api),
            SearchTab::Stars => {
                // The field is the reference system here; nothing typed elsewhere carries over.
                self.stars_enter(api, journal);
                return;
            }
            SearchTab::Bodies => {
                self.bodies_enter(api, journal);
                return;
            }
            SearchTab::Brokers | SearchTab::Services => {
                // The field filters the item / service list; nothing is searched until one is picked.
                self.preset_pad(journal);
                return;
            }
            _ => {}
        }
        if !self.query.trim().is_empty() {
            self.submit(api, journal, stations, factions);
        }
    }

    /// Opening Stars: the picker's list is fetched once, and the reference system starts
    /// as the commander's current one.
    fn stars_enter(&mut self, api: &ApiClient, journal: &JournalData) {
        if !self.star_catalog_asked {
            self.star_catalog_asked = true;
            fetch(api, &self.star_catalog_slot, |api| async move { api.star_types().await });
        }
        if self.star_system.trim().is_empty() {
            if let Some(s) = &journal.current_system {
                self.star_system = s.name.clone();
            }
        }
    }

    /// The picker's entries (see [`star_choices`]).
    pub fn star_choices(&self) -> Vec<(StarChoice, Option<i64>)> {
        star_choices(self.star_catalog.as_ref())
    }

    /// Picks what to search for; the main-star toggle takes that kind's default.
    fn pick_star(&mut self, choice: StarChoice, api: &ApiClient, journal: &JournalData) {
        self.star_main_only = choice.main_star_default();
        self.star_choice = Some(choice);
        self.search_stars(api, journal);
    }

    /// Searches the nearest stars of the picked kind from the reference system.
    fn search_stars(&mut self, api: &ApiClient, journal: &JournalData) {
        let Some(choice) = self.star_choice.clone() else {
            self.status = "Pick a kind of star first".into();
            return;
        };
        if self.star_system.trim().is_empty() {
            if let Some(s) = &journal.current_system {
                self.star_system = s.name.clone();
            }
        }
        let system = self.star_system.trim().to_string();
        let q = match star_query(&choice, self.star_size, &system, self.star_main_only, &self.star_max_distance, STAR_ROWS) {
            Ok(q) => q,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.stars = None;
        self.selected = 0;
        self.loading = true;
        self.status = format!("{} stars nearest {system}…", star_search_label(&choice, self.star_size));
        fetch(api, &self.stars_slot, move |api| async move {
            api.nearest_stars(&q).await.map_err(|e| anyhow::anyhow!(star_error(&e, &system)))
        });
    }

    /// Copies the selected star's system name.
    fn copy_star_system(&mut self) {
        let Some(name) = self.stars.as_ref().and_then(|s| s.results.get(self.selected)).map(|r| r.system_name.trim().to_string()) else {
            return;
        };
        self.copy_system_name(name);
    }

    /// Opening Bodies: the picker's list is fetched once, and the reference system starts
    /// as the commander's current one.
    fn bodies_enter(&mut self, api: &ApiClient, journal: &JournalData) {
        if !self.body_catalog_asked {
            self.body_catalog_asked = true;
            fetch(api, &self.body_catalog_slot, |api| async move { api.body_classes().await });
        }
        if self.body_system.trim().is_empty() {
            if let Some(s) = &journal.current_system {
                self.body_system = s.name.clone();
            }
        }
    }

    /// The picker's entries (see [`body_choices`]).
    pub fn body_choices(&self) -> Vec<(BodyChoice, Option<i64>)> {
        body_choices(self.body_catalog.as_ref())
    }

    /// Picks what to search for; the filters stay as they are.
    fn pick_body(&mut self, choice: BodyChoice, api: &ApiClient, journal: &JournalData) {
        self.body_choice = Some(choice);
        self.search_bodies(api, journal);
    }

    /// Searches the nearest planets of the picked kind from the reference system.
    fn search_bodies(&mut self, api: &ApiClient, journal: &JournalData) {
        let Some(choice) = self.body_choice.clone() else {
            self.status = "Pick a kind of planet first".into();
            return;
        };
        if self.body_system.trim().is_empty() {
            if let Some(s) = &journal.current_system {
                self.body_system = s.name.clone();
            }
        }
        let system = self.body_system.trim().to_string();
        let q = match body_query(&choice, &system, &self.body_filters, BODY_ROWS) {
            Ok(q) => q,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.bodies = None;
        self.selected = 0;
        self.loading = true;
        self.status = format!("{} nearest {system}…", choice.label());
        fetch(api, &self.bodies_slot, move |api| async move {
            api.nearest_bodies(&q).await.map_err(|e| anyhow::anyhow!(body_error(&e, &system)))
        });
    }

    /// Copies the selected planet's system name.
    fn copy_body_system(&mut self) {
        let Some(name) = self.bodies.as_ref().and_then(|b| b.results.get(self.selected)).map(|r| r.system_name.trim().to_string()) else {
            return;
        };
        self.copy_system_name(name);
    }

    /// Opening Brokers or Services: the pad filter starts as the current ship's pad size.
    fn preset_pad(&mut self, journal: &JournalData) {
        if self.station_pad.is_none() {
            self.station_pad = Some(journal.pilot.ship_pad_size);
        }
    }

    /// The `pad` a station search asks for (see [`brokers::pad_param`]).
    fn pad_param(&self, journal: &JournalData) -> Option<char> {
        brokers::pad_param(self.station_pad.unwrap_or(journal.pilot.ship_pad_size))
    }

    /// The items the field's text matches (every item for none).
    pub fn broker_items(&self) -> Vec<&'static edcas_common::tech_broker::BrokerItem> {
        brokers::matching_items(edcas_common::tech_broker::catalogue(), &self.query)
    }

    /// The picked item.
    fn broker_item(&self) -> Option<&'static edcas_common::tech_broker::BrokerItem> {
        self.broker_item.as_deref().and_then(edcas_common::tech_broker::find_item)
    }

    /// Picks an item and searches its brokers.
    fn pick_broker_item(&mut self, key: &str, api: &ApiClient, journal: &JournalData) {
        self.broker_item = Some(key.to_string());
        self.search_brokers(api, journal);
    }

    /// Sets the pad filter (Brokers and Services share it) and searches the open tab again.
    fn set_station_pad(&mut self, pad: char, api: &ApiClient, journal: &JournalData) {
        self.station_pad = Some(pad);
        match self.tab {
            SearchTab::Brokers if self.broker_item.is_some() => self.search_brokers(api, journal),
            SearchTab::Services if self.service.is_some() => self.search_services(api, journal),
            _ => {}
        }
    }

    /// Searches the brokers nearest the commander that sell the picked item.
    fn search_brokers(&mut self, api: &ApiClient, journal: &JournalData) {
        let Some(item) = self.broker_item() else {
            self.status = "Pick an item first".into();
            return;
        };
        let Some(system) = journal.current_system.as_ref().map(|s| s.name.trim().to_string()).filter(|s| !s.is_empty()) else {
            self.status = "Your current system isn't known yet — start the game first".into();
            return;
        };
        let types: Vec<String> = item.broker_types().iter().map(|t| t.code().to_string()).collect();
        let pad = self.pad_param(journal);
        self.broker_rows.clear();
        self.broker_from = system.clone();
        self.selected = 0;
        self.loading = true;
        self.status = format!("{} brokers nearest {system}…", brokers::types_text(item));
        fetch(api, &self.broker_slot, move |api| async move {
            api.nearest_tech_brokers(&system, &types, pad, 25).await.map_err(|e| anyhow::anyhow!(station_search_error(&e)))
        });
    }

    /// The services the field's text matches (every service for none).
    pub fn service_items(&self) -> Vec<&'static edcas_common::station_service::Service> {
        services::matching_services(&self.query)
    }

    /// The picked service.
    fn service(&self) -> Option<&'static edcas_common::station_service::Service> {
        self.service.and_then(edcas_common::station_service::find)
    }

    /// Picks a service and searches its stations; another service starts with all kinds.
    fn pick_service(&mut self, key: &'static str, api: &ApiClient, journal: &JournalData) {
        if self.service != Some(key) {
            self.service_filters.kind = None;
        }
        self.service = Some(key);
        self.search_services(api, journal);
    }

    /// Changes the Services filters and searches again.
    fn set_service_filters(&mut self, filters: services::ServiceFilters, api: &ApiClient, journal: &JournalData) {
        if filters != self.service_filters {
            self.service_filters = filters;
            if self.service.is_some() {
                self.search_services(api, journal);
            }
        }
    }

    /// Opens Services on `service` (a key of `SERVICES`) with one kind or all and no other
    /// filter but the pad, and searches, from another tab (the inventory's "nearest trader"
    /// links).
    pub fn open_service(
        &mut self,
        service: &str,
        kind: Option<&str>,
        api: &ApiClient,
        journal: &JournalData,
        stations: &mut StationsView,
        factions: &mut FactionsView,
    ) {
        let Some(found) = edcas_common::station_service::find(service) else {
            return;
        };
        self.set_tab(SearchTab::Services, api, journal, stations, factions);
        self.preset_pad(journal);
        self.query.clear();
        self.service = Some(found.key);
        self.service_pick = 0;
        // The plain nearest station: space / surface and arrival filters set earlier are dropped.
        let kind = kind.map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty());
        self.service_filters = services::ServiceFilters { kind, ..Default::default() };
        self.search_services(api, journal);
        // The results are what was asked for: w/s and Enter go to them, not into the field.
        self.focus_field = false;
    }

    /// Searches the stations nearest the commander with the picked service.
    fn search_services(&mut self, api: &ApiClient, journal: &JournalData) {
        let Some(service) = self.service() else {
            self.status = "Pick a service first".into();
            return;
        };
        let Some(system) = journal.current_system.as_ref().map(|s| s.name.trim().to_string()).filter(|s| !s.is_empty()) else {
            self.status = "Your current system isn't known yet — start the game first".into();
            return;
        };
        let f = self.service_filters.clone();
        let pad = self.pad_param(journal);
        self.service_rows.clear();
        self.service_from = system.clone();
        self.selected = 0;
        self.loading = true;
        self.status = format!("{} nearest {system}…", services::search_what(service, f.kind.as_deref()));
        let key = service.key;
        fetch(api, &self.service_slot, move |api| async move {
            api.nearest_services(&system, key, &f.kinds(), pad, f.placement, f.max_ls.map(f64::from), 25)
                .await
                .map_err(|e| anyhow::anyhow!(station_search_error(&e)))
        });
    }

    /// Row `i` of the open station list (Brokers or Services): market id, station, system.
    fn station_row(&self, i: usize) -> Option<(i64, String, String)> {
        match self.tab {
            SearchTab::Brokers => self.broker_rows.get(i).map(|r| (r.market_id, r.station_name.clone(), r.system_name.clone())),
            SearchTab::Services => self.service_rows.get(i).map(|r| (r.market_id, r.station_name.clone(), r.system_name.clone())),
            _ => None,
        }
    }

    /// Copies the selected Brokers / Services station's system name.
    fn copy_station_system(&mut self) {
        let Some((_, _, system)) = self.station_row(self.selected) else {
            return;
        };
        self.copy_system_name(system.trim().to_string());
    }

    fn copy_system_name(&mut self, name: String) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.status = match self.clipboard.as_mut().map(|cb| cb.set_text(&name)) {
            Some(Ok(())) => format!("Copied: {name}"),
            _ => "Couldn't reach the clipboard".into(),
        };
    }

    /// Opens Factions on `name`, from another tab (the explorer's faction links).
    pub fn open_faction(&mut self, name: &str, api: &ApiClient, factions: &mut FactionsView) {
        self.tab = SearchTab::Factions;
        self.query = name.to_string();
        factions.prefill_search(name, api);
    }

    /// The field changed.
    fn edited_now(&mut self) {
        self.edited = Some(Instant::now());
        self.selected = 0;
    }

    /// Enter in the field, or a sub-tab opened with something typed.
    /// "Current system": the commander's system goes into the field. A search for systems
    /// runs with it; a nearest search runs from it once a kind is picked.
    fn use_current_system(&mut self, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        let Some(name) = journal.current_system.as_ref().map(|s| s.name.trim().to_string()).filter(|n| !n.is_empty()) else {
            self.status = "Your current system isn't known yet".into();
            return;
        };
        match self.tab {
            SearchTab::Stars => {
                self.star_system = name;
                if self.star_choice.is_some() {
                    self.search_stars(api, journal);
                }
            }
            SearchTab::Bodies => {
                self.body_system = name;
                if self.body_choice.is_some() {
                    self.search_bodies(api, journal);
                }
            }
            SearchTab::All | SearchTab::Systems => {
                self.query = name;
                self.submit(api, journal, stations, factions);
            }
            _ => {}
        }
    }

    fn submit(&mut self, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        self.edited = None;
        let q = self.query.trim().to_string();
        match self.tab {
            SearchTab::All | SearchTab::Systems => self.search_live(api),
            SearchTab::Stations => stations.search_for(&q, api),
            SearchTab::Factions => factions.prefill_search(&q, api),
            SearchTab::Commodities => {
                if let Some(name) = self.commodity_matches(1).first().copied() {
                    self.pick_commodity(name, api, journal);
                }
            }
            SearchTab::Modules => {
                if let Some(name) = self.module_matches(1).first().map(|m| m.name.clone()) {
                    self.pick_module(&name, api, journal);
                }
            }
            SearchTab::Ships => {
                if let Some(code) = self.ship_matches(1).first().map(|s| s.name.clone()) {
                    self.pick_ship(&code, api, journal);
                }
            }
            SearchTab::Stars => {
                if self.star_choice.is_none() {
                    if let Some((c, _)) = self.star_choices().get(self.star_pick).cloned() {
                        self.pick_star(c, api, journal);
                        return;
                    }
                }
                self.search_stars(api, journal);
            }
            SearchTab::Bodies => {
                if self.body_choice.is_none() {
                    if let Some((c, _)) = self.body_choices().get(self.body_pick).cloned() {
                        self.pick_body(c, api, journal);
                        return;
                    }
                }
                self.search_bodies(api, journal);
            }
            SearchTab::Brokers => {
                let items = self.broker_items();
                if let Some(item) = items.get(self.broker_pick.min(items.len().saturating_sub(1))) {
                    let key = item.key.clone();
                    self.pick_broker_item(&key, api, journal);
                }
            }
            SearchTab::Services => {
                let items = self.service_items();
                if let Some(s) = items.get(self.service_pick.min(items.len().saturating_sub(1))) {
                    self.pick_service(s.key, api, journal);
                }
            }
        }
    }

    /// Searches All or Systems for the field's text.
    fn search_live(&mut self, api: &ApiClient) {
        let q = self.query.trim().to_string();
        self.searched = q.clone();
        if q.is_empty() {
            self.matches = Matches::default();
            self.systems.clear();
            self.loading = false;
            return;
        }
        self.loading = true;
        match self.tab {
            SearchTab::All => fetch(api, &self.matches_slot, move |api| async move {
                let n = ALL_PER_KIND as u32;
                let (systems, stations, factions) =
                    tokio::join!(api.suggest_systems(&q, n), api.suggest_stations(&q, n), api.find_factions(&q, n));
                Ok(Matches { systems: systems?, stations: stations?, factions: factions? })
            }),
            SearchTab::Systems => {
                fetch(api, &self.systems_slot, move |api| async move { api.search_systems(&q, TAB_ROWS as u32).await })
            }
            _ => self.loading = false,
        }
    }

    /// Shows the markets nearest the commander that sell `name`.
    fn pick_commodity(&mut self, name: &str, api: &ApiClient, journal: &JournalData) {
        let Some(system) = journal.current_system.as_ref().map(|s| s.name.clone()) else {
            self.status = "Your current system isn't known yet — start the game first".into();
            return;
        };
        self.commodity = Some(name.to_string());
        self.query = name.to_string();
        self.commodity_rows.clear();
        self.selected = 0;
        self.loading = true;
        self.status = format!("Markets selling {name} nearest {system}…");
        let query = NearestCommodityQuery { commodity: name.to_string(), reference_system: system, limit: Some(25) };
        fetch(api, &self.commodity_slot, move |api| async move { api.search_nearest_commodity(&query).await });
    }

    /// Shows the stations nearest the commander that sell module `name`.
    fn pick_module(&mut self, name: &str, api: &ApiClient, journal: &JournalData) {
        let Some(system) = journal.current_system.as_ref().map(|s| s.name.clone()) else {
            self.status = "Your current system isn't known yet — start the game first".into();
            return;
        };
        self.module = Some(name.to_string());
        self.query = name.to_string();
        self.module_rows.clear();
        self.selected = 0;
        self.loading = true;
        self.status = format!("Stations selling {name} nearest {system}…");
        let name = name.to_string();
        fetch(api, &self.module_slot, move |api| async move { api.nearest_outfitting(&name, &system, 20).await });
    }

    /// Shows the shipyards nearest the commander that sell the ship with `code`.
    fn pick_ship(&mut self, code: &str, api: &ApiClient, journal: &JournalData) {
        let Some(system) = journal.current_system.as_ref().map(|s| s.name.clone()) else {
            self.status = "Your current system isn't known yet — start the game first".into();
            return;
        };
        let name = edcas_common::names::ship(code);
        self.ship = Some(code.to_string());
        self.query = name.clone();
        self.ship_rows.clear();
        self.selected = 0;
        self.loading = true;
        self.status = format!("Shipyards selling {name} nearest {system}…");
        let code = code.to_string();
        fetch(api, &self.ship_slot, move |api| async move { api.ship_near(&code, &system, SHIP_RADIUS_LY, 20).await });
    }

    /// Ships whose game name ("Type-9 Heavy", never the journal's code) holds every word
    /// of the field's text, the most listed first. Hyphens count as spaces, so "type-9",
    /// "type 9" and "type9" all find the Type-9.
    fn ship_matches(&self, n: usize) -> Vec<&ShipInfo> {
        let words = ship_words(&self.query);
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<&ShipInfo> = self
            .ships
            .iter()
            .filter(|s| {
                let name = ship_words(&edcas_common::names::ship(&s.name));
                let (spaced, joined) = (name.join(" "), name.concat());
                words.iter().all(|w| spaced.contains(w.as_str()) || joined.contains(w.as_str()))
            })
            .collect();
        hits.sort_by_key(|s| std::cmp::Reverse(s.market_count));
        hits.truncate(n);
        hits
    }

    /// Commodities whose name contains the field's text, those starting with it first.
    fn commodity_matches(&self, n: usize) -> Vec<&'static str> {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let names = crate::views::search_nearest::commodity_names();
        let mut hits: Vec<&'static str> = names.iter().copied().filter(|c| c.to_lowercase().starts_with(&q)).collect();
        hits.extend(names.iter().copied().filter(|c| !c.to_lowercase().starts_with(&q) && c.to_lowercase().contains(&q)));
        hits.truncate(n);
        hits
    }

    /// Modules whose symbol holds every word of the field's text, the most stocked first.
    /// Symbols join their words with `_`: "railgun fixed" finds `Hpt_railgun_fixed_medium`.
    fn module_matches(&self, n: usize) -> Vec<&OutfittingModuleInfo> {
        let words: Vec<String> = self.query.split(|c: char| c.is_whitespace() || c == '_').filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<&OutfittingModuleInfo> =
            self.modules.iter().filter(|m| words.iter().all(|w| contains_ci(&m.name, w))).collect();
        hits.sort_by_key(|m| std::cmp::Reverse(m.market_count));
        hits.truncate(n);
        hits
    }

    /// Picks up finished requests, and searches once typing pauses.
    pub fn poll(&mut self, api: &ApiClient) {
        if self.edited.is_some_and(|t| t.elapsed() >= TYPING_PAUSE) {
            self.edited = None;
            if matches!(self.tab, SearchTab::All | SearchTab::Systems) {
                self.search_live(api);
            }
        }
        if let Some(r) = take(&self.overview_slot) {
            match r {
                Ok(o) => self.overview = Some(o),
                Err(e) => self.status = format!("Couldn't load what's popular: {e}"),
            }
        }
        if let Some(r) = take(&self.modules_slot) {
            match r {
                Ok(m) => self.modules = m,
                Err(e) => {
                    self.modules_asked = false;
                    self.status = format!("Couldn't load the module list: {e}");
                }
            }
        }
        if let Some(r) = take(&self.ships_slot) {
            match r {
                Ok(s) => self.ships = s,
                Err(e) => {
                    self.ships_asked = false;
                    self.status = format!("Couldn't load the ship list: {e}");
                }
            }
        }
        if let Some(r) = take(&self.ship_slot) {
            self.loading = false;
            match r {
                Ok(resp) => {
                    let name = self.ship.as_deref().map(edcas_common::names::ship).unwrap_or_default();
                    self.status = match (resp.reference_found, resp.rows.is_empty()) {
                        (false, _) => "Your current system isn't in the database yet".to_string(),
                        (true, true) => format!("No shipyard within {SHIP_RADIUS_LY:.0} ly is known to sell {name}"),
                        _ => String::new(),
                    };
                    self.ship_rows = resp.rows;
                }
                Err(e) => self.status = format!("Search failed: {e}"),
            }
        }
        if let Some(r) = take(&self.matches_slot) {
            self.loading = false;
            match r {
                Ok(m) => self.matches = m,
                Err(e) => self.status = format!("Search failed: {e}"),
            }
        }
        if let Some(r) = take(&self.systems_slot) {
            self.loading = false;
            match r {
                Ok(s) => {
                    self.status = if s.is_empty() { format!("No systems match '{}'", self.searched) } else { String::new() };
                    self.systems = s;
                }
                Err(e) => self.status = format!("Search failed: {e}"),
            }
        }
        if let Some(r) = take(&self.commodity_slot) {
            self.loading = false;
            match r {
                Ok(rows) => {
                    self.status = match &self.commodity {
                        Some(c) if rows.is_empty() => format!("No market is known to sell {c}"),
                        _ => String::new(),
                    };
                    self.commodity_rows = rows;
                }
                Err(e) => self.status = format!("Search failed: {e}"),
            }
        }
        if let Some(r) = take(&self.star_catalog_slot) {
            match r {
                Ok(c) => self.star_catalog = Some(c),
                // The groups still work without it (see `star_choices`).
                Err(e) => tracing::warn!(error = %e, "star types unavailable"),
            }
        }
        if let Some(r) = take(&self.stars_slot) {
            self.loading = false;
            match r {
                Ok(s) => {
                    self.status = if s.results.is_empty() {
                        let label = self.star_choice.as_ref().map(|c| star_search_label(c, self.star_size)).unwrap_or_default();
                        let main = if self.star_main_only { " as a main star" } else { "" };
                        match self.star_max_distance.trim() {
                            "" => format!("No {label} star is known{main}"),
                            d => format!("No {label} star is known{main} within {d} ly of {}", s.reference.name.as_deref().unwrap_or("there")),
                        }
                    } else {
                        String::new()
                    };
                    self.stars = Some(s);
                }
                Err(e) => self.status = e,
            }
        }
        if let Some(r) = take(&self.body_catalog_slot) {
            match r {
                Ok(c) => self.body_catalog = Some(c),
                // Any planet and the groups still work without it (see `body_choices`).
                Err(e) => tracing::warn!(error = %e, "planet classes unavailable"),
            }
        }
        if let Some(r) = take(&self.bodies_slot) {
            self.loading = false;
            match r {
                Ok(b) => {
                    self.status = if b.results.is_empty() {
                        let noun = self.body_choice.as_ref().map(BodyChoice::noun).unwrap_or_else(|| "planet".into());
                        let filters = if self.body_filters.any_set() { " that matches these filters" } else { "" };
                        match self.body_filters.max_distance.trim() {
                            "" => format!("No {noun} is known{filters}"),
                            d => format!("No {noun} is known{filters} within {d} ly of {}", b.reference.name.as_deref().unwrap_or("there")),
                        }
                    } else {
                        String::new()
                    };
                    self.bodies = Some(b);
                }
                Err(e) => self.status = e,
            }
        }
        if let Some(r) = take(&self.broker_slot) {
            self.loading = false;
            match r {
                Ok(resp) => {
                    let from = self.broker_from.clone();
                    self.status = if !resp.reference_found {
                        format!("The server doesn't know your current system, {from}, yet")
                    } else if resp.rows.is_empty() {
                        let types = self.broker_item().map(brokers::types_text).unwrap_or_default();
                        format!("No {types} broker is known near {from} with a pad for your ship")
                    } else {
                        String::new()
                    };
                    self.broker_rows = resp.rows;
                }
                Err(e) => {
                    self.broker_rows.clear();
                    self.status = e;
                }
            }
        }
        if let Some(r) = take(&self.service_slot) {
            self.loading = false;
            match r {
                Ok(resp) => {
                    let from = self.service_from.clone();
                    self.status = if !resp.reference_found {
                        format!("The server doesn't know your current system, {from}, yet")
                    } else if resp.rows.is_empty() {
                        let what = self.service().map(|s| services::search_what(s, self.service_filters.kind.as_deref())).unwrap_or_default();
                        let pad = self.station_pad.and_then(brokers::pad_param);
                        services::none_found(&what, &from, &self.service_filters, pad)
                    } else {
                        String::new()
                    };
                    self.service_rows = resp.rows;
                }
                Err(e) => {
                    self.service_rows.clear();
                    self.status = e;
                }
            }
        }
        if let Some(r) = take(&self.module_slot) {
            self.loading = false;
            match r {
                Ok(rows) => {
                    self.status = match &self.module {
                        Some(m) if rows.is_empty() => format!("No station is known to sell {m}"),
                        _ => String::new(),
                    };
                    self.module_rows = rows;
                }
                Err(e) => self.status = format!("Search failed: {e}"),
            }
        }
    }

    /// Keys while no text field has focus. `/` goes to the field, `[` / `]` change the
    /// sub-tab; Stations and Factions get the rest.
    pub fn handle_key(
        &mut self,
        key: &KeyEvent,
        api: &ApiClient,
        journal: &JournalData,
        todo: &mut TodoList,
        stations: &mut StationsView,
        factions: &mut FactionsView,
    ) -> ViewEvent {
        match key.code {
            KeyCode::Char('/') => {
                self.focus_field = true;
                return ViewEvent::Consumed;
            }
            KeyCode::Char('[') | KeyCode::Char(']') => {
                let i = self.tab.index() as isize + if key.code == KeyCode::Char(']') { 1 } else { -1 };
                let n = SearchTab::TABS.len() as isize;
                let tab = SearchTab::TABS[i.rem_euclid(n) as usize];
                self.set_tab(tab, api, journal, stations, factions);
                return ViewEvent::Consumed;
            }
            _ => {}
        }
        let event = match self.tab {
            SearchTab::Stations => stations.handle_key(key, api, journal, todo),
            SearchTab::Factions => factions.handle_key(key, api),
            _ => self.list_key(key, api, journal, stations, factions),
        };
        if matches!(event, ViewEvent::FocusSearch) {
            self.focus_field = true;
            return ViewEvent::Consumed;
        }
        event
    }

    /// w/s and Enter in a one-kind tab's list.
    fn list_key(&mut self, key: &KeyEvent, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) -> ViewEvent {
        let rows = match self.tab {
            SearchTab::Systems => self.systems.len(),
            SearchTab::Commodities if self.commodity_rows.is_empty() => self.commodity_matches(TAB_ROWS).len(),
            SearchTab::Commodities => self.commodity_rows.len(),
            SearchTab::Modules if self.module_rows.is_empty() => self.module_matches(TAB_ROWS).len(),
            SearchTab::Modules => self.module_rows.len(),
            SearchTab::Ships if self.ship_rows.is_empty() => self.ship_matches(TAB_ROWS).len(),
            SearchTab::Ships => self.ship_rows.len(),
            SearchTab::Stars => return self.stars_key(key, api, journal),
            SearchTab::Bodies => return self.bodies_key(key, api, journal),
            SearchTab::Brokers | SearchTab::Services => {
                if key.code == KeyCode::Enter && self.station_row(self.selected).is_some() {
                    return self.open_station_row(self.selected, api, journal, stations, factions);
                }
                return self.picker_key(key, api, journal);
            }
            _ => 0,
        };
        match key.code {
            KeyCode::Char('w') | KeyCode::Up if self.selected > 0 => self.selected -= 1,
            KeyCode::Char('s') | KeyCode::Down if self.selected + 1 < rows => self.selected += 1,
            KeyCode::Enter => return self.open_row(self.selected, api, journal, stations, factions),
            _ => return ViewEvent::None,
        }
        ViewEvent::Consumed
    }

    /// Stars without a focused field: w/s move through the results (or the picker while
    /// there are none), Enter shows the star's system on the galaxy map (or searches the
    /// highlighted kind), `c` copies the system name, `m` toggles "main star only".
    fn stars_key(&mut self, key: &KeyEvent, api: &ApiClient, journal: &JournalData) -> ViewEvent {
        let results = self.stars.as_ref().map_or(0, |s| s.results.len());
        let picking = results == 0;
        match key.code {
            KeyCode::Char('w') | KeyCode::Up => {
                if picking {
                    self.star_pick = self.star_pick.saturating_sub(1);
                } else {
                    self.selected = self.selected.saturating_sub(1);
                }
            }
            KeyCode::Char('s') | KeyCode::Down => {
                if picking {
                    if self.star_pick + 1 < self.star_choices().len() {
                        self.star_pick += 1;
                    }
                } else if self.selected + 1 < results {
                    self.selected += 1;
                }
            }
            KeyCode::Enter if picking => {
                if let Some((c, _)) = self.star_choices().get(self.star_pick).cloned() {
                    self.pick_star(c, api, journal);
                }
            }
            KeyCode::Enter => return self.open_star_row(self.selected),
            KeyCode::Char('c') => self.copy_star_system(),
            KeyCode::Char('m') => {
                self.star_main_only = !self.star_main_only;
                if self.star_choice.is_some() {
                    self.search_stars(api, journal);
                }
            }
            _ => return ViewEvent::None,
        }
        ViewEvent::Consumed
    }

    /// Bodies without a focused field: w/s move through the results (or the picker while
    /// there are none), Enter shows the planet's system on the galaxy map (or searches the
    /// highlighted kind), `c` copies the system name. The same keys as Stars, without `m`.
    fn bodies_key(&mut self, key: &KeyEvent, api: &ApiClient, journal: &JournalData) -> ViewEvent {
        let results = self.bodies.as_ref().map_or(0, |b| b.results.len());
        let picking = results == 0;
        match key.code {
            KeyCode::Char('w') | KeyCode::Up => {
                if picking {
                    self.body_pick = self.body_pick.saturating_sub(1);
                } else {
                    self.selected = self.selected.saturating_sub(1);
                }
            }
            KeyCode::Char('s') | KeyCode::Down => {
                if picking {
                    if self.body_pick + 1 < self.body_choices().len() {
                        self.body_pick += 1;
                    }
                } else if self.selected + 1 < results {
                    self.selected += 1;
                }
            }
            KeyCode::Enter if picking => {
                if let Some((c, _)) = self.body_choices().get(self.body_pick).cloned() {
                    self.pick_body(c, api, journal);
                }
            }
            KeyCode::Enter => return self.open_body_row(self.selected),
            KeyCode::Char('c') => self.copy_body_system(),
            _ => return ViewEvent::None,
        }
        ViewEvent::Consumed
    }

    /// Brokers and Services without a focused field: w/s move through the stations (or the
    /// item / service list while there are none), Enter picks the highlighted entry (opening
    /// a station is [`Self::list_key`]'s), `c` copies the system name.
    fn picker_key(&mut self, key: &KeyEvent, api: &ApiClient, journal: &JournalData) -> ViewEvent {
        let (results, entries) = match self.tab {
            SearchTab::Services => (self.service_rows.len(), self.service_items().len()),
            _ => (self.broker_rows.len(), self.broker_items().len()),
        };
        let picking = results == 0;
        let pick = match self.tab {
            SearchTab::Services => &mut self.service_pick,
            _ => &mut self.broker_pick,
        };
        match key.code {
            KeyCode::Char('w') | KeyCode::Up => {
                if picking {
                    *pick = pick.saturating_sub(1);
                } else {
                    self.selected = self.selected.saturating_sub(1);
                }
            }
            KeyCode::Char('s') | KeyCode::Down => {
                if picking {
                    if *pick + 1 < entries {
                        *pick += 1;
                    }
                } else if self.selected + 1 < results {
                    self.selected += 1;
                }
            }
            KeyCode::Enter if picking => match self.tab {
                SearchTab::Services => {
                    if let Some(k) = self.service_items().get(self.service_pick).map(|s| s.key) {
                        self.pick_service(k, api, journal);
                    }
                }
                _ => {
                    if let Some(k) = self.broker_items().get(self.broker_pick).map(|i| i.key.clone()) {
                        self.pick_broker_item(&k, api, journal);
                    }
                }
            },
            KeyCode::Char('c') => self.copy_station_system(),
            _ => return ViewEvent::None,
        }
        ViewEvent::Consumed
    }

    /// Opens Brokers / Services station `i` in the Stations sub-tab.
    fn open_station_row(&mut self, i: usize, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) -> ViewEvent {
        self.selected = i;
        if let Some((market_id, name, _)) = self.station_row(i) {
            self.open_station(market_id, &name, api, journal, stations, factions);
        }
        ViewEvent::Consumed
    }

    /// Shows result `i`'s system on the galaxy map.
    fn open_body_row(&mut self, i: usize) -> ViewEvent {
        self.selected = i;
        match self.bodies.as_ref().and_then(|b| b.results.get(i)) {
            Some(r) => ViewEvent::OpenSystem { address: r.system_address, name: r.system_name.clone() },
            None => ViewEvent::Consumed,
        }
    }

    /// Shows result `i`'s system on the galaxy map.
    fn open_star_row(&mut self, i: usize) -> ViewEvent {
        self.selected = i;
        match self.stars.as_ref().and_then(|s| s.results.get(i)) {
            Some(r) => ViewEvent::OpenSystem { address: r.system_address, name: r.system_name.clone() },
            None => ViewEvent::Consumed,
        }
    }

    /// Opens row `i` of a one-kind tab: a system on the galaxy map, a commodity's or
    /// module's nearest sellers, or a seller in Stations.
    fn open_row(&mut self, i: usize, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) -> ViewEvent {
        self.selected = i;
        match self.tab {
            SearchTab::Systems => {
                if let Some(s) = self.systems.get(i) {
                    return ViewEvent::OpenSystem { address: s.system_address, name: s.name.clone() };
                }
            }
            SearchTab::Commodities if self.commodity_rows.is_empty() => {
                if let Some(name) = self.commodity_matches(TAB_ROWS).get(i).copied() {
                    self.pick_commodity(name, api, journal);
                }
            }
            SearchTab::Commodities => {
                if let Some(r) = self.commodity_rows.get(i).cloned() {
                    self.open_station(r.market_id, &r.station_name, api, journal, stations, factions);
                }
            }
            SearchTab::Modules if self.module_rows.is_empty() => {
                if let Some(name) = self.module_matches(TAB_ROWS).get(i).map(|m| m.name.clone()) {
                    self.pick_module(&name, api, journal);
                }
            }
            SearchTab::Modules => {
                if let Some(r) = self.module_rows.get(i).cloned() {
                    self.open_station(r.market_id, &r.station_name, api, journal, stations, factions);
                }
            }
            SearchTab::Ships if self.ship_rows.is_empty() => {
                if let Some(code) = self.ship_matches(TAB_ROWS).get(i).map(|s| s.name.clone()) {
                    self.pick_ship(&code, api, journal);
                }
            }
            SearchTab::Ships => {
                if let Some(r) = self.ship_rows.get(i).cloned() {
                    self.open_station(r.market_id, &r.station_name, api, journal, stations, factions);
                }
            }
            _ => {}
        }
        ViewEvent::Consumed
    }

    /// Shows one station in the Stations sub-tab.
    fn open_station(&mut self, market_id: i64, name: &str, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        self.set_tab(SearchTab::Stations, api, journal, stations, factions);
        self.query = name.to_string();
        stations.open_station(market_id, name, api);
    }

    /// Shows one faction in the Factions sub-tab.
    fn open_faction_tab(&mut self, name: &str, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        self.set_tab(SearchTab::Factions, api, journal, stations, factions);
        self.open_faction(name, api, factions);
    }

    /// A commodity picked on All.
    fn open_commodity(&mut self, name: &str, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        self.query = name.to_string();
        self.set_tab(SearchTab::Commodities, api, journal, stations, factions);
        self.pick_commodity(name, api, journal);
    }

    /// A module picked on All.
    fn open_module(&mut self, name: &str, api: &ApiClient, journal: &JournalData, stations: &mut StationsView, factions: &mut FactionsView) {
        self.query = name.to_string();
        self.set_tab(SearchTab::Modules, api, journal, stations, factions);
        self.pick_module(name, api, journal);
    }

    /// The key hints for the status bar.
    pub fn hints(&self) -> &'static [(&'static str, &'static str)] {
        match self.tab {
            SearchTab::Stations => &[("/", "search"), ("[ ]", "kind"), ("w/s", "navigate"), ("tab", "panel"), ("a/d", "sub-tabs"), ("c", "copy system"), ("p", "pin"), ("m", "mark carrier"), ("t", "todo")],
            SearchTab::Factions => &[("/", "search"), ("[ ]", "kind"), ("w/s", "navigate"), ("tab", "panel"), ("a/d", "sub-tabs"), ("c", "copy system"), ("p", "pin")],
            SearchTab::Stars => &[("/", "reference system"), ("[ ]", "kind"), ("w/s", "navigate"), ("enter", "search / map"), ("c", "copy system"), ("m", "main star only")],
            SearchTab::Bodies => &[("/", "reference system"), ("[ ]", "kind"), ("w/s", "navigate"), ("enter", "search / map"), ("c", "copy system")],
            SearchTab::Brokers => &[("/", "filter items"), ("[ ]", "kind"), ("w/s", "navigate"), ("enter", "pick / open"), ("c", "copy system")],
            SearchTab::Services => &[("/", "filter services"), ("[ ]", "kind"), ("w/s", "navigate"), ("enter", "pick / open"), ("c", "copy system")],
            _ => &[("/", "search"), ("[ ]", "kind"), ("w/s", "navigate"), ("enter", "open")],
        }
    }
}

#[cfg(test)]
mod tests;
