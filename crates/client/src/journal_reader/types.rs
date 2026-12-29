//! The plain data [`JournalData`] is made of: the system, its bodies and signals, stations,
//! the commander's ship, suit, inventory and status, as the views read them.

use super::*;

#[derive(Clone)]
pub struct ConflictData {
    pub war_type: String,
    pub status: String,
    pub opponent: String,
    pub our_won_days: i32,
    pub opponent_won_days: i32,
}

#[derive(Clone)]
pub struct FactionInfo {
    pub name: String,
    pub influence: f32,
    pub active_states: Vec<String>,
    pub pending_states: Vec<String>,
    pub recovering_states: Vec<String>,
    pub conflict: Option<ConflictData>,
}

#[derive(Clone)]
pub struct SystemData {
    pub name: String,
    pub system_address: i64,
    pub economy: String,
    pub second_economy: String,
    pub government: String,
    pub allegiance: String,
    pub security: String,
    pub population: i64,
    pub factions: Vec<FactionInfo>,
    pub system_faction: String,
    pub controlling_power: Option<String>,
    pub powers: Vec<String>,
    /// Galactic coordinates in ly (`StarPos`), when the event carried them.
    pub star_pos: Option<[f32; 3]>,
}

#[derive(Clone, Default)]
pub struct BodyScan {
    pub body_id: i32,
    pub body_name: String,
    pub planet_class: String,
    pub landable: bool,
    pub scan_type: String,
    pub distance_from_arrival_ls: f32,
    /// The server had no distance from the arrival point for it: `distance_from_arrival_ls` is then 0, not where it
    /// is (HIP 63835's four stars, 2026-12-12). The journal's scans always have one.
    pub distance_unknown: bool,
    pub radius: f32,
    pub mass_em: f32,
    pub surface_temperature: f32,
    pub surface_gravity: f32,
    pub tidal_lock: bool,
    /// Seconds for one turn (`RotationPeriod`; negative when it turns backwards); 0 when not known (the server's bodies).
    pub rotation_period: f32,
    pub volcanism: String,
    pub atmosphere: String,
    pub terraform_state: String,
    pub star_type: String,
    pub parents: Vec<BodyParent>,
    pub rings: Vec<BodyRing>,
    pub materials: Vec<BodyMaterial>,
    /// What the scan sells for, with [`BodyScan::mapped`]; `None` for barycentres and
    /// bodies only known from the server.
    pub value: Option<ScanValue>,
    /// The commander's own surface map (`SAAScanComplete`): whether it met the probe
    /// efficiency target.
    pub mapped: Option<bool>,
    /// The commander set foot on it (`Disembark` on the planet).
    pub footfall: bool,
    pub composition: Option<BodyComposition>,
    /// What the galaxy knew of the body when it was scanned; `None` for barycentres and
    /// scans from before 3.3.
    pub discovery: Option<Discovery>,
    /// What the exobiology prediction needs besides the fields above; `None` for bodies
    /// not scanned by the commander (barycentres, the server's bodies).
    pub exo: Option<ExoScan>,
    /// A star's mass and its orbit round its parent (`StellarMass`, `SemiMajorAxis`, `Eccentricity`,
    /// `OrbitalInclination`, `AscendingNode`): the black hole's accretion disc reads it (`black_hole`).
    /// `None` for barycentres, the server's bodies and planets.
    pub orbit: Option<OrbitScan>,
}

/// A scanned star's mass and orbit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrbitScan {
    /// Solar masses.
    pub stellar_mass: f32,
    /// Metres, round the body's parent (a barycentre for each star of a pair); 0 when not given.
    pub semi_major_axis: f32,
    pub eccentricity: f32,
    /// Degrees.
    pub inclination: f32,
    /// Degrees.
    pub ascending_node: f32,
    /// The argument of periapsis, degrees.
    pub periapsis: f32,
    /// Degrees, at `epoch`.
    pub mean_anomaly: f32,
    /// Seconds; 0 when not given.
    pub period: f64,
    /// When the scan was written, seconds since 1970 (UTC); 0 when not known.
    pub epoch: i64,
}

impl OrbitScan {
    /// A barycentre's or a star's orbit as the journal gives it.
    #[allow(clippy::too_many_arguments)]
    pub fn of(stellar_mass: f32, a: Option<f32>, e: Option<f32>, i: Option<f32>, node: Option<f32>, periapsis: Option<f32>, mean_anomaly: Option<f32>, period: Option<f32>, timestamp: &str) -> Self {
        OrbitScan {
            stellar_mass,
            semi_major_axis: a.unwrap_or(0.0),
            eccentricity: e.unwrap_or(0.0),
            inclination: i.unwrap_or(0.0),
            ascending_node: node.unwrap_or(0.0),
            periapsis: periapsis.unwrap_or(0.0),
            mean_anomaly: mean_anomaly.unwrap_or(0.0),
            period: f64::from(period.unwrap_or(0.0)),
            epoch: chrono::DateTime::parse_from_rfc3339(timestamp).map_or(0, |t| t.timestamp()),
        }
    }
}

/// Scan details only the exobiology prediction reads.
#[derive(Clone, Default)]
pub struct ExoScan {
    /// `AtmosphereType`, e.g. "CarbonDioxide"; "None" or empty when airless.
    pub atmosphere_type: String,
    /// Sulphur dioxide share of the atmosphere, in percent.
    pub so2_percent: f32,
    /// Pa.
    pub surface_pressure: f32,
    /// `AtmosphereComposition`: every gas and its share in percent; empty when airless or
    /// when the scan didn't carry it.
    pub composition: Vec<AtmosphereGas>,
}

/// One gas of a scanned atmosphere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AtmosphereGas {
    /// The game's name for it, e.g. "CarbonDioxide".
    pub name: String,
    pub percent: f32,
}

impl BodyScan {
    /// What its data sells for now, the commander's surface map included.
    pub fn credits(&self) -> Option<i64> {
        self.value.map(|v| v.credits(self.mapped))
    }

    /// What it would sell for after a surface map within the probe target, while that's
    /// still to do.
    pub fn credits_if_mapped(&self) -> Option<i64> {
        self.value.filter(|v| v.mappable() && self.mapped.is_none()).map(|v| v.credits(Some(true)))
    }
}

/// A scan's `WasDiscovered` / `WasMapped` / `WasFootfalled`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub discovered: bool,
    pub mapped: bool,
    /// Planets only, and only in journals since Odyssey started tracking it.
    pub footfalled: Option<bool>,
    /// Another commander's scan, reported through EDDN, not the commander's own.
    pub reported: bool,
}

/// How a scanned body's discovery stands for the commander.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    /// Nobody has discovered it: selling the data first earns the discoverer tag.
    First,
    Known,
    /// Reports itself undiscovered, but lies in populated space or is already mapped:
    /// charted before discovery tags existed, so it never gets one.
    PreCharted,
}

impl Discovery {
    /// How this scan's discovery stands; `populated` says the system is inhabited, where
    /// `WasDiscovered: false` marks pre-charted bodies (Sol, Sedna, ...), not a first find.
    /// The one rule the explorer and the in-game info panel share.
    pub fn standing(&self, populated: bool) -> Standing {
        if self.discovered || self.reported {
            // A body someone reported is known, whatever their scan said.
            Standing::Known
        } else if populated || self.mapped {
            Standing::PreCharted
        } else {
            Standing::First
        }
    }
}

impl BodyScan {
    /// A star at the arrival point (0 ls): the system's main star.
    pub fn is_main_star(&self) -> bool {
        !self.star_type.is_empty() && self.distance_from_arrival_ls == 0.0
    }
}

/// Whether nobody has been to the system before, from the commander's own scans in `bodies`
/// (the current system's). The main star's scan decides: the game scans it by itself on
/// arrival, so it is there first. A scan of another commander's (`reported`, through EDDN)
/// means someone was here: known. Where the main star has no scan, or one without
/// `WasDiscovered` (journals of before 3.3), any other scan of the commander's own may
/// decide: a body found in the system's own scan (FSS) is just as undiscovered when its star
/// is. Scans from the commander's earlier visits count as discovered
/// (`history::backfill_earlier_visits`: what nobody had found has been sold since), so a
/// second visit never reads "undiscovered".
pub fn undiscovered_system(bodies: &[BodyScan], populated: bool) -> bool {
    let mains: Vec<&BodyScan> = bodies.iter().filter(|b| b.is_main_star()).collect();
    if mains.iter().any(|b| b.discovery.is_some_and(|d| d.reported)) {
        return false;
    }
    let verdicts: Vec<Standing> = mains.iter().filter_map(|b| b.discovery).map(|d| d.standing(populated)).collect();
    if !verdicts.is_empty() {
        return verdicts.contains(&Standing::First);
    }
    bodies.iter().filter_map(|b| b.discovery).filter(|d| !d.reported).any(|d| d.standing(populated) == Standing::First)
}

#[derive(Clone)]
pub struct BodyComposition {
    pub ice: f32,
    pub rock: f32,
    pub metal: f32,
}

#[derive(Clone)]
pub struct BodyParent {
    pub body_id: i32,
}

#[derive(Clone)]
pub struct BodyRing {
    pub name: String,
    pub ring_class: String,
}

#[derive(Clone)]
pub struct BodyMaterial {
    pub name: String,
    pub percent: f64,
}

#[derive(Clone)]
pub struct BodySignal {
    pub signal_type: String,
    pub signal_type_localised: Option<String>,
    pub count: i32,
}

#[derive(Clone)]
pub struct DiscoveredSignal {
    pub display_name: String,
    /// Raw signal type string from the journal (e.g. "FleetCarrier", "StationAsteroid", USS types).
    pub signal_type: Option<String>,
    pub uss_type: Option<String>,
    pub spawning_state: Option<String>,
    pub spawning_faction: Option<String>,
    pub threat_level: Option<i32>,
    pub time_remaining: Option<f32>,
    pub is_station: bool,
    /// Set when the journal includes `BodyID` — lets us attach this signal to a body in the tree.
    pub body_id: Option<i32>,
}

impl DiscoveredSignal {
    pub fn from_event(e: &FssSignalDiscovered) -> Self {
        let display_name = e.signal_name_localised
            .as_deref()
            .unwrap_or_else(|| clean_signal_name(&e.signal_name))
            .to_string();
        let uss_type = e.uss_type_localised.clone().or_else(|| e.uss_type.clone());
        let spawning_state = e.spawning_state_localised.clone().or_else(|| e.spawning_state.clone());
        Self {
            display_name,
            signal_type: e.signal_type.clone(),
            uss_type,
            spawning_state,
            spawning_faction: e.spawning_faction.clone(),
            threat_level: e.threat_level,
            time_remaining: e.time_remaining,
            is_station: e.is_station,
            body_id: e.body_id,
        }
    }
}

pub(super) fn clean_signal_name(raw: &str) -> &str {
    raw.trim_start_matches('$').trim_end_matches(';')
}

/// Return `localised` if non-empty, otherwise strip `$..._name;` / `$...;` wrappers from `raw`.
pub(super) fn localised_or_clean(localised: &str, raw: &str) -> String {
    if !localised.is_empty() {
        return localised.to_owned();
    }
    raw.trim_start_matches('$')
        .trim_end_matches("_name;")
        .trim_end_matches(';')
        .to_owned()
}

impl BodySignal {
    pub fn is_biological(&self) -> bool {
        self.signal_type.contains("Biological")
    }
    pub fn is_geological(&self) -> bool {
        self.signal_type.contains("Geological")
    }
    pub fn display_type(&self) -> &str {
        self.signal_type_localised.as_deref().unwrap_or(&self.signal_type)
    }
}

#[derive(Clone)]
pub struct SaaBodyData {
    pub signals: Vec<BodySignal>,
    pub genuses: Vec<GenusSignal>,
}

/// A genus a surface scan found on a body.
#[derive(Clone)]
pub struct GenusSignal {
    /// The codex symbol (`$Codex_Ent_Bacterial_Genus_Name;`), the same in every language.
    pub symbol: String,
    /// The name in the game's language.
    pub name: String,
}

#[derive(Clone)]
pub struct StationData {
    pub name: String,
    pub station_type: String,
    pub system_name: String,
    pub dist_from_star_ls: f32,
    pub services: Vec<String>,
    pub economy: String,
    pub secondary_economies: Vec<(String, f32)>,
    pub faction: String,
    pub government: String,
    pub allegiance: String,
    pub landing_pads: Option<(i32, i32, i32)>,
    pub market_id: i64,
    /// Body the station orbits, taken from the SupercruiseExit or Location BodyID.
    pub host_body_id: Option<i32>,
    /// Locally-parsed commodities from Market.json at the time of docking.
    /// Empty until Market.json is detected for this station's market_id.
    pub commodities: Vec<edcas_common::api::CommodityResponse>,
}

#[derive(Clone, Default, PartialEq)]
pub struct InventoryItem {
    pub name: String,
    pub localised: String,
    pub count: i32,
}

#[derive(Clone, Default)]
pub struct CargoItem {
    pub name: String,
    pub localised: String,
    pub count: i32,
    pub stolen: i32,
}

#[derive(Clone, Default)]
pub struct OnFootInventory {
    pub items: Vec<InventoryItem>,
    pub components: Vec<InventoryItem>,
    pub consumables: Vec<InventoryItem>,
    pub data: Vec<InventoryItem>,
}

#[derive(Clone)]
pub struct EngineeringModifier {
    pub label: String,
    pub value: f32,
    pub original_value: f32,
    pub less_is_good: bool,
}

#[derive(Clone)]
pub struct EngineeringData {
    pub blueprint: String,
    /// The journal's `BlueprintName`: `FSD_LongRange`.
    pub blueprint_code: String,
    pub level: u8,
    /// How much of the grade is rolled, 0 to 1.
    pub quality: f32,
    pub engineer: String,
    pub experimental: String,
    /// The journal's `ExperimentalEffect`: `special_fsd_heavy`; empty without one.
    pub effect_code: String,
    pub modifiers: Vec<EngineeringModifier>,
}

/// How far the commander is with an engineer (`EngineerProgress`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineerStanding {
    /// `Known`, `Invited`, `Unlocked`, `Barred`.
    pub progress: String,
    /// 1 to 5 once unlocked, else 0.
    pub rank: u8,
}

/// A module the commander keeps in storage, as the last `StoredModules` listed it (the game
/// writes it when outfitting is opened).
#[derive(Clone, Debug, PartialEq)]
pub struct StoredModule {
    /// The symbol without the journal's dressing: `int_powerplant_size8_class5`.
    pub item: String,
    /// Where it lies; empty while in transit.
    pub system: String,
    /// `BlueprintName`, grade and quality, for an engineered one.
    pub engineering: Option<(String, u8, f32)>,
}

#[derive(Clone)]
pub struct ShipModule {
    pub slot: String,
    pub item: String,
    pub power: f32,
    pub priority: u8,
    pub health: Option<f32>,
    pub value: Option<i64>,
    pub engineering: Option<EngineeringData>,
}

#[derive(Clone)]
pub struct SuitWeapon {
    pub slot: String,
    pub name: String,
    pub class: u8,
    pub mods: Vec<String>,
}

#[derive(Clone)]
pub struct SuitData {
    pub suit_type: String,
    pub grade: u8,
    pub loadout_name: String,
    pub mods: Vec<String>,
    pub weapons: Vec<SuitWeapon>,
}

#[derive(Clone)]
pub struct PilotData {
    pub name: String,
    pub credits: i64,
    pub ship_type: String,
    pub ship_name: String,
    pub ship_ident: String,
    /// The ship's number in the commander's fleet (`ShipID`); -1 before a `Loadout`.
    pub ship_id: i64,
    /// The ship's code: `anacondamkii`.
    pub ship_code: String,
    /// Minimum landing pad size required by the current ship: 'S', 'M', or 'L'.
    /// Defaults to 'S' (no restriction) until a Loadout event is processed.
    pub ship_pad_size: char,
    /// Fuel in the main tank, in tons, as the last event told it: `LoadGame`, `FSDJump`,
    /// `FuelScoop`, a refuel, or Status.json while the commander sits in the ship. None
    /// after a ship swap until one of them comes.
    pub fuel_level: Option<f32>,
    pub fuel_capacity: f32,
    pub reserve_fuel_capacity: f32,
    pub hull_health: f32,
    pub max_jump_range: f32,
    pub unladen_mass: f32,
    pub cargo_capacity: i32,
    pub modules_value: i64,
    pub rebuy: i64,
    pub game_mode: String,
    pub horizons: bool,
    pub odyssey: bool,
    pub rank_combat: u8,
    pub rank_trade: u8,
    pub rank_explore: u8,
    pub rank_soldier: u8,
    pub rank_exobiologist: u8,
    pub rank_empire: u8,
    pub rank_federation: u8,
    pub rank_cqc: u8,
    pub progress_combat: u8,
    pub progress_trade: u8,
    pub progress_explore: u8,
    pub progress_soldier: u8,
    pub progress_exobiologist: u8,
    pub progress_empire: u8,
    pub progress_federation: u8,
    pub progress_cqc: u8,
    pub reputation_empire: f32,
    pub reputation_federation: f32,
    pub reputation_alliance: f32,
    pub power: String,
    pub power_merits: i64,
    pub suit: Option<SuitData>,
}

impl Default for PilotData {
    fn default() -> Self {
        Self {
            name: String::new(),
            credits: 0,
            ship_type: String::new(),
            ship_name: String::new(),
            ship_ident: String::new(),
            ship_id: -1,
            ship_code: String::new(),
            ship_pad_size: 'S',
            fuel_level: None,
            fuel_capacity: 0.0,
            reserve_fuel_capacity: 0.0,
            hull_health: 0.0,
            max_jump_range: 0.0,
            unladen_mass: 0.0,
            cargo_capacity: 0,
            modules_value: 0,
            rebuy: 0,
            game_mode: String::new(),
            horizons: false,
            odyssey: false,
            rank_combat: 0,
            rank_trade: 0,
            rank_explore: 0,
            rank_soldier: 0,
            rank_exobiologist: 0,
            rank_empire: 0,
            rank_federation: 0,
            rank_cqc: 0,
            progress_combat: 0,
            progress_trade: 0,
            progress_explore: 0,
            progress_soldier: 0,
            progress_exobiologist: 0,
            progress_empire: 0,
            progress_federation: 0,
            progress_cqc: 0,
            reputation_empire: 0.0,
            reputation_federation: 0.0,
            reputation_alliance: 0.0,
            power: String::new(),
            power_merits: 0,
            suit: None,
        }
    }
}

/// Live telemetry parsed from `Status.json`, the file the game rewrites continuously
/// while playing. Holds the most recent snapshot; `valid` is false until the first read.
#[derive(Clone, Default)]
pub struct StatusData {
    pub valid: bool,
    pub flags: u32,
    pub flags2: u32,
    /// System / Engine / Weapon pips, in half-pip units (0..=8 ⇒ 0.0..=4.0 when halved).
    pub pips_sys: u8,
    pub pips_eng: u8,
    pub pips_wep: u8,
    pub firegroup: u8,
    /// Current main-tank fuel in tons.
    pub fuel_main: f32,
    /// Whether Status.json held `Fuel` (in a ship; not on foot or at the main menu).
    pub fuel_known: bool,
    /// Cargo currently carried, in tons.
    pub cargo_tons: f32,
    pub legal_state: String,
    /// The commander's credits; `None` at the main menu.
    pub balance: Option<i64>,
    pub body_name: String,
    pub altitude: Option<f64>,
    /// Where on the body the commander is, in degrees, the way they face (0 north, 90 east)
    /// and the body's radius in metres: given only close to a surface.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub heading: Option<f32>,
    pub planet_radius: Option<f64>,
    pub destination: String,
    /// The targeted destination's system address and body ID (Status.json `Destination`);
    /// the ID names a body only when `destination` is that body's name.
    pub destination_system: i64,
    pub destination_body: i32,
    // On-foot (Odyssey) telemetry; None when in a ship/SRV.
    pub health: Option<f32>,
    pub oxygen: Option<f32>,
    pub temperature_k: Option<f32>,
    pub gravity: Option<f32>,
    /// What the game's screen shows (`GuiFocus`): 6 galaxy map, 7 system map, 8 orrery, 0 none of its panels.
    pub gui_focus: u8,
    /// Incremented every time this snapshot was produced by an actual fresh read of
    /// Status.json (i.e. its mtime changed), as opposed to being carried over unchanged
    /// into a `JournalData` broadcast triggered by some other file's change. Lets
    /// consumers (e.g. the alert debounce) tell a genuinely new poll of Status.json
    /// apart from a stale copy re-delivered alongside unrelated activity (Backpack.json/
    /// ShipLocker.json churn, journal-line updates, ...).
    pub status_seq: u64,
}

impl StatusData {
    #[inline]
    fn flag(&self, bit: u32) -> bool { self.flags & (1 << bit) != 0 }
    #[inline]
    fn flag2(&self, bit: u32) -> bool { self.flags2 & (1 << bit) != 0 }

    pub fn docked(&self) -> bool { self.flag(0) }
    pub fn landed(&self) -> bool { self.flag(1) }
    pub fn landing_gear(&self) -> bool { self.flag(2) }
    pub fn shields_up(&self) -> bool { self.flag(3) }
    pub fn supercruise(&self) -> bool { self.flag(4) }
    pub fn hardpoints(&self) -> bool { self.flag(6) }
    pub fn lights_on(&self) -> bool { self.flag(8) }
    pub fn cargo_scoop(&self) -> bool { self.flag(9) }
    pub fn silent_running(&self) -> bool { self.flag(10) }
    pub fn scooping_fuel(&self) -> bool { self.flag(11) }
    pub fn mass_locked(&self) -> bool { self.flag(16) }
    pub fn fsd_charging(&self) -> bool { self.flag(17) }
    pub fn fsd_cooldown(&self) -> bool { self.flag(18) }
    pub fn low_fuel(&self) -> bool { self.flag(19) }
    pub fn overheating(&self) -> bool { self.flag(20) }
    pub fn in_danger(&self) -> bool { self.flag(22) }
    pub fn being_interdicted(&self) -> bool { self.flag(23) }
    pub fn in_main_ship(&self) -> bool { self.flag(24) }
    pub fn in_fighter(&self) -> bool { self.flag(25) }
    pub fn in_srv(&self) -> bool { self.flag(26) }
    pub fn analysis_mode(&self) -> bool { self.flag(27) }
    pub fn night_vision(&self) -> bool { self.flag(28) }

    pub fn on_foot(&self) -> bool { self.flag2(0) }
    /// On foot under the open sky: `OnFootExterior`, not in a station, a hangar, a social space or a building.
    pub fn on_foot_outside(&self) -> bool { self.flag2(0) && self.flag2(15) && !self.flag2(3) && !self.flag2(13) && !self.flag2(14) }
    pub fn in_taxi(&self) -> bool { self.flag2(1) }

    pub fn low_oxygen(&self) -> bool { self.flag2(6) }
    pub fn low_health(&self) -> bool { self.flag2(7) }
}

/// Counters accumulated over the current game session (reset when a new journal file —
/// i.e. a fresh session — is opened).
#[derive(Clone, Default)]
pub struct SessionStats {
    pub jumps: u32,
    pub light_years: f64,
    pub systems_visited: u32,
    pub bodies_scanned: u32,
    pub bodies_mapped: u32,
    pub bio_samples: u32,
    pub bio_species_complete: u32,
    pub dockings: u32,
    /// Credits earned from selling exploration data (Universal Cartographics) this session.
    pub exploration_earned: i64,
    /// Credits earned from selling exobiology data (Vista Genomics) this session.
    pub exobio_earned: i64,
}

/// A construction depot the player has visited, ready to submit to the server.
#[derive(Clone)]
pub struct ConstructionDepotData {
    pub submission: ConstructionDepotSubmission,
    pub system_name: String,
}
