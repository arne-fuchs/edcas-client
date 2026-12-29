//! The commander's state from the game's journals: [`JournalData`] is what every view reads, and
//! [`JournalData`]'s methods apply one journal event (or companion file) to it.
//!
//! - this file: [`JournalData`] and the event handling, with the helpers that turn events into
//!   systems and bodies;
//! - `journal_reader/types.rs`: the data types it is made of;
//! - `journal_reader/reader.rs`: [`JournalReader`], the thread that loads and follows the journal
//!   folder and feeds the uploads; the bulk upload of old journals;
//! - `journal_reader/files.rs`: the companion files (`Cargo.json`, `Status.json`, …);
//! - `journal_reader/scans.rs`: a system's scans for the explorer and the body tree;
//! - `journal_reader/tests.rs`: the tests.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime};

use edcas_common::exploration::ScanValue;
use edcas_common::api::{ConstructionDepotSubmission, ConstructionResourceSubmission};
use edcas_common::journal::{
    CarrierJump, FsdJump, FssSignalDiscovered, JournalEvent, Location, Scan,
};
use edcas_common::journal::types::Conflict;
use tracing::{debug, error, info, warn};
use serde_json;

mod files;
mod history;
mod reader;
mod scans;
mod types;
#[cfg(test)]
mod tests;

pub use files::*;
pub use history::ScanIndex;
use history::backfill_earlier_visits;
pub use reader::*;
pub use scans::*;
pub use types::*;

/// Upper bound on the most-recent-first session history lists (`visited_systems`,
/// `visited_stations`). These are never cleared, only ever prepended to, and are read purely
/// as recent-activity logs, so on a long exploration session they would otherwise grow without
/// limit (and the whole struct is cloned per event). Cap to the most recent N — dropping the
/// oldest entries does not change what the UI shows.
const MAX_VISITED_HISTORY: usize = 4096;

#[derive(Clone)]
pub struct JournalData {
    pub current_system: Option<SystemData>,
    pub bodies: Vec<BodyScan>,
    pub fss_signals: HashMap<i32, Vec<BodySignal>>,
    pub saa_data: HashMap<i32, SaaBodyData>,
    pub stations: Vec<StationData>,
    pub discovered_signals: Vec<DiscoveredSignal>,
    pub materials_raw: Vec<InventoryItem>,
    pub materials_manufactured: Vec<InventoryItem>,
    pub materials_encoded: Vec<InventoryItem>,
    pub cargo: Vec<CargoItem>,
    pub backpack: OnFootInventory,
    pub shiplocker: OnFootInventory,
    pub modules: Vec<ShipModule>,
    /// What the last `Loadout` listed, with the rolls since; it knows no power draw.
    loadout_modules: Vec<ShipModule>,
    /// What `ModulesInfo.json` listed; it knows neither the hull nor any engineering.
    modules_info: Vec<ShipModule>,
    /// The last `Loadout` with the rolls since, as EDSY takes it ([`crate::edsy`]).
    pub build: Option<std::sync::Arc<serde_json::Value>>,
    /// Counts up with every `Loadout` and roll, for those who act on a change.
    pub loadout_changes: u64,
    /// The engineers the commander knows, by name.
    pub engineers: HashMap<String, EngineerStanding>,
    /// The modules in storage; `None` until a `StoredModules` was read.
    pub stored_modules: Option<Vec<StoredModule>>,
    pub pilot: PilotData,
    /// Live telemetry from Status.json (fuel, hull, pips, flags). File-based.
    pub status: StatusData,
    /// In witch space: a hyperspace `StartJump` was followed by the music stopping (`Music`
    /// "NoTrack", 5 s later, when the ship leaves the system; `Status.json`'s jump flag is set
    /// during the countdown already), and no `FSDJump` has come yet.
    pub witch_space: bool,
    /// A hyperspace `StartJump` without its `FSDJump` so far (the countdown or the jump).
    jump_pending: bool,
    /// The `StarClass` of the star the pending hyperspace jump goes to (its light at arrival).
    jump_star_class: String,
    /// The system that jump goes to (0 without one).
    jump_system: i64,
    /// Scheduled fleet-carrier jump arrival time, from CarrierJumpRequest; cleared on
    /// CarrierJumpCancelled or once the jump completes.
    pub carrier_jump_departure: Option<chrono::DateTime<chrono::Utc>>,
    /// Counters accumulated over the current game session.
    pub session: SessionStats,
    /// Most recently visited construction depots, keyed by market_id.
    pub construction_depots: HashMap<i64, ConstructionDepotData>,
    /// Systems claimed by the player via ColonisationSystemClaim, keyed by system_address.
    pub claimed_systems: HashMap<i64, String>,
    /// (market_id, station_name, system_name, system_address) of the last Docked event.
    pub last_docked: Option<(i64, String, String, i64)>,
    /// Running tally of cargo transferred to each fleet carrier this session,
    /// keyed by carrier market_id → commodity name (lowercase) → count.
    /// Populated live from CargoTransfer events; no snapshot file exists so it
    /// starts at zero each session.
    pub carrier_cargo: HashMap<i64, HashMap<String, i32>>,
    /// Best-known localised display name for a normalised commodity key, built up from any
    /// event that carries a `Type_Localised` field alongside `Type`.
    pub commodity_names: HashMap<String, String>,
    /// On-foot materials stored on each fleet carrier, loaded from FCMaterials.json.
    /// Keyed by carrier market_id → (localised_name, stock).
    pub carrier_fc_materials: HashMap<i64, Vec<(String, i32)>>,
    /// BodyID from the most recent SupercruiseExit where BodyType != "Station".
    /// Cleared after consumption by the next Docked event or system jump.
    pending_host_body_id: Option<i32>,
    /// The planet the journal puts the commander at in normal space: the `Body` of the `Location` a
    /// game starts with or of the `SupercruiseExit`, when its `BodyType` is "Planet". Empty in
    /// supercruise and after a jump ([`Self::body_name_here`]).
    pub planet_here: String,
    /// All visited systems this session, most recent first.
    pub visited_systems: Vec<SystemData>,
    /// All docked non-carrier stations this session, most recent first.
    pub visited_stations: Vec<StationData>,
    /// All docked fleet carriers this session, most recent first.
    pub visited_carriers: Vec<StationData>,
    pub fss_body_count: Option<u32>,
    pub fss_non_body_count: Option<u32>,
    pub fss_all_bodies_found: bool,
    /// The plotted route (`NavRoute.json`), from the system it was plotted in to its end;
    /// empty without one.
    pub route: Vec<RouteStop>,
    /// The species the commander is taking samples of right now ([`Sampling`]).
    pub sampling: Option<Sampling>,
    pub nav_beacon_bodies: Option<u32>,
    /// The body the commander last turned to in the current system — targeted it, approached
    /// it, dropped out of supercruise at it, or scanned it in detail (FSS or surface map) —
    /// with a count of such moments so far, so the explorer can tell a new one from the
    /// last it followed.
    pub body_in_focus: Option<(u64, i32)>,
    /// Timestamp of the most recently processed journal event (ISO 8601 string).
    pub latest_event_timestamp: String,
    /// `event` name of the most recently processed journal event.
    pub latest_event: String,
    /// When set, CargoTransfer events for seeded carriers with timestamp ≤ this value
    /// are skipped to avoid double-counting after an in-session restart.
    /// Cleared after the initial file load so live events are never skipped.
    pub carrier_cargo_skip_before: Option<String>,
    /// Market IDs that were seeded from my_carriers.json on this startup.
    pub carrier_cargo_seeded: std::collections::HashSet<i64>,
    /// Locally-parsed commodity data from Market.json, as (market_id, commodities).
    /// Set by the watcher whenever Market.json changes; used to show market data
    /// immediately without waiting for the API round-trip.
    pub local_market: Option<(i64, Vec<edcas_common::api::CommodityResponse>)>,
    /// Set by a `Location` that arrived in another system than the one held, or found no
    /// scans of this one: earlier journals may hold the scans. The watcher answers it with
    /// [`backfill_current_system`], which clears it.
    pub needs_backfill: bool,
    /// Set by an arrival in a system (`FSDJump`, `CarrierJump`, and [`backfill_current_system`]
    /// for a `Location`): the commander may have scanned it on a visit long before. The watcher
    /// answers it with [`backfill_earlier_visits`] once the scan index is built, which clears it.
    pub needs_history: bool,
}

impl JournalData {
    pub fn new() -> Self {
        Self {
            witch_space: false,
            jump_pending: false,
            jump_star_class: String::new(),
            jump_system: 0,
            current_system: None,
            bodies: Vec::new(),
            fss_signals: HashMap::new(),
            saa_data: HashMap::new(),
            stations: Vec::new(),
            discovered_signals: Vec::new(),
            materials_raw: Vec::new(),
            materials_manufactured: Vec::new(),
            materials_encoded: Vec::new(),
            cargo: Vec::new(),
            backpack: OnFootInventory::default(),
            shiplocker: OnFootInventory::default(),
            modules: Vec::new(),
            loadout_modules: Vec::new(),
            modules_info: Vec::new(),
            build: None,
            loadout_changes: 0,
            engineers: HashMap::new(),
            stored_modules: None,
            pilot: PilotData::default(),
            status: StatusData::default(),
            carrier_jump_departure: None,
            session: SessionStats::default(),
            construction_depots: HashMap::new(),
            claimed_systems: HashMap::new(),
            last_docked: None,
            carrier_cargo: HashMap::new(),
            commodity_names: HashMap::new(),
            carrier_fc_materials: HashMap::new(),
            pending_host_body_id: None,
            planet_here: String::new(),
            visited_systems: Vec::new(),
            visited_stations: Vec::new(),
            visited_carriers: Vec::new(),
            fss_body_count: None,
            fss_non_body_count: None,
            fss_all_bodies_found: false,
            route: Vec::new(),
            sampling: None,
            nav_beacon_bodies: None,
            body_in_focus: None,
            latest_event_timestamp: String::new(),
            latest_event: String::new(),
            carrier_cargo_skip_before: None,
            carrier_cargo_seeded: std::collections::HashSet::new(),
            local_market: None,
            needs_backfill: false,
            needs_history: false,
        }
    }

    /// Add (positive) or remove (negative) `count` of a material in a specific
    /// Raw/Manufactured/Encoded list, keyed by its internal short name. The
    /// "Materials" event only gives a full snapshot at session start; this
    /// keeps counts live afterward as MaterialCollected/Discarded/Trade fire.
    fn adjust_material_in_category(&mut self, category: &str, name: &str, name_localised: &str, delta: i32) {
        let list = match category.to_lowercase().as_str() {
            "raw" => &mut self.materials_raw,
            "manufactured" => &mut self.materials_manufactured,
            "encoded" => &mut self.materials_encoded,
            _ => return,
        };
        adjust_material_count(list, name, name_localised, delta);
    }

    /// Same as `adjust_material_in_category`, but for events that don't state
    /// which category the material belongs to (EngineerCraft's Ingredients,
    /// Synthesis's Materials, EngineerContribution) — finds whichever of the
    /// three lists already holds it.
    fn adjust_material_any_category(&mut self, name: &str, name_localised: &str, delta: i32) {
        let lower = name.to_lowercase();
        for list in [&mut self.materials_raw, &mut self.materials_manufactured, &mut self.materials_encoded] {
            if list.iter().any(|i| i.name.to_lowercase() == lower) {
                adjust_material_count(list, name, name_localised, delta);
                return;
            }
        }
    }

    /// The fitted modules from both sources: the `Loadout`'s, each with its power draw from
    /// `ModulesInfo.json`; that file's alone before the first `Loadout`.
    fn merge_modules(&mut self) {
        if self.loadout_modules.is_empty() {
            self.modules = self.modules_info.clone();
            return;
        }
        self.modules = self.loadout_modules.clone();
        for m in &mut self.modules {
            if let Some(info) = self.modules_info.iter().find(|i| i.slot == m.slot && i.item.eq_ignore_ascii_case(&m.item)) {
                m.power = info.power;
            }
        }
    }

    /// The body the commander is at, for the planet tint and clouds: `Status.json`'s body
    /// when it names one, else the targeted destination when that is a scanned body of the
    /// current system; empty otherwise. The one place this is decided.
    ///
    /// 2026-10-26: Status.json names the body only from orbital cruise on, so the clouds
    /// switched on only then; the target is already known in supercruise.
    ///
    /// 2026-12-02: a game started in normal space beside a planet, out of Status.json's range and
    /// with nothing targeted, had no clouds until the commander flew off and targeted it. The
    /// journal names that planet ([`Self::planet_here`]); it comes before the target, which may
    /// be another body.
    pub fn body_name_here(&self) -> &str {
        let status = &self.status;
        if !status.body_name.is_empty() {
            return &status.body_name;
        }
        if !self.planet_here.is_empty() {
            return &self.planet_here;
        }
        let here = self.current_system.as_ref().is_some_and(|s| s.system_address == status.destination_system);
        let a_body = self.bodies.iter().any(|b| b.body_id == status.destination_body && b.body_name == status.destination);
        if here && a_body {
            &status.destination
        } else {
            ""
        }
    }

    /// Marks `body_id` as the body the commander just turned to (see [`Self::body_in_focus`]).
    fn focus_body(&mut self, body_id: i32) {
        let n = self.body_in_focus.map_or(0, |(n, _)| n);
        self.body_in_focus = Some((n + 1, body_id));
    }

    /// Takes a fresh Status.json snapshot. Targeting a body of the current system in the
    /// game focuses it; a station or another system's target doesn't.
    /// Keeps [`PilotData::fuel_level`] with the journal's fuel events.
    fn track_fuel(&mut self, v: &serde_json::Value) {
        let p = &mut self.pilot;
        match v["event"].as_str() {
            Some("LoadGame" | "FSDJump") => {
                if let Some(level) = v["FuelLevel"].as_f64() {
                    p.fuel_level = Some(level as f32);
                }
            }
            Some("FuelScoop") => {
                if let Some(total) = v["Total"].as_f64() {
                    p.fuel_level = Some(total as f32);
                }
            }
            Some("RefuelAll") if p.fuel_capacity > 0.0 => p.fuel_level = Some(p.fuel_capacity),
            Some("RefuelPartial") => {
                let amount = v["Amount"].as_f64().unwrap_or(0.0) as f32;
                p.fuel_level = p.fuel_level.map(|level| {
                    let full = level + amount;
                    if p.fuel_capacity > 0.0 { full.min(p.fuel_capacity) } else { full }
                });
            }
            // Another ship: its tank is unknown until the next fuel event or Status.json.
            Some("ShipyardSwap" | "ShipyardNew") => p.fuel_level = None,
            _ => {}
        }
    }

    pub fn take_status(&mut self, status: StatusData) {
        let retargeted = (status.destination_system, status.destination_body, &status.destination)
            != (self.status.destination_system, self.status.destination_body, &self.status.destination);
        let here = self.current_system.as_ref().is_some_and(|s| s.system_address == status.destination_system);
        let a_body = self.bodies.iter().any(|b| b.body_id == status.destination_body && b.body_name == status.destination);
        if retargeted && here && a_body {
            self.focus_body(status.destination_body);
        }
        // In an SRV, fighter or taxi Status.json's fuel is that vehicle's, not the ship's.
        if status.fuel_known && !status.in_srv() && !status.in_fighter() && !status.on_foot() && !status.in_taxi() {
            self.pilot.fuel_level = Some(status.fuel_main);
        }
        let before = self.body_name_here().to_string();
        self.status = status;
        // Debug only, once per change: which body the tint and clouds follow is what a
        // "wrong planet" report turns on (2026-11-08).
        let after = self.body_name_here();
        if before != after {
            tracing::debug!("Body here changed: '{before}' -> '{after}'");
        }
    }

    /// The system the pending hyperspace jump goes to, from its countdown on.
    pub fn jump_system(&self) -> Option<i64> {
        (self.jump_pending && self.jump_system != 0).then_some(self.jump_system)
    }

    pub fn process_line(&mut self, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }

        let value: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => return,
        };

        if let Some(ts) = value.get("timestamp").and_then(|v| v.as_str()) {
            self.latest_event_timestamp = ts.to_string();
        }
        if let Some(event) = value.get("event").and_then(|v| v.as_str()) {
            self.latest_event = event.to_string();
        }
        // Witch space, for the star light's rainbow: between the music stopping after a hyperspace
        // countdown and the arrival.
        match value.get("event").and_then(|e| e.as_str()) {
            Some("StartJump") => {
                self.jump_pending = value["JumpType"].as_str() == Some("Hyperspace");
                self.jump_star_class = value["StarClass"].as_str().unwrap_or("").to_string();
                self.jump_system = value["SystemAddress"].as_i64().filter(|_| self.jump_pending).unwrap_or(0);
                self.witch_space = false;
            }
            Some("Music") if self.jump_pending && value["MusicTrack"].as_str() == Some("NoTrack") => self.witch_space = true,
            Some("FSDJump" | "CarrierJump" | "Location" | "SupercruiseEntry" | "SupercruiseExit" | "Docked" | "Shutdown") => {
                self.jump_pending = false;
                self.witch_space = false;
            }
            _ => {}
        }
        match value.get("event").and_then(|e| e.as_str()) {
            Some("Location" | "SupercruiseExit") => {
                let planet = value["BodyType"].as_str() == Some("Planet");
                self.planet_here = if planet { value["Body"].as_str().unwrap_or("").to_string() } else { String::new() };
            }
            Some("FSDJump" | "CarrierJump" | "SupercruiseEntry") => self.planet_here.clear(),
            _ => {}
        }

        self.track_fuel(&value);

        // Loadout carries per-module health and detailed ship stats not in the typed event system.
        // Extract it before from_json consumes value.
        if value.get("event").and_then(|e| e.as_str()) == Some("Loadout") {
            let ship_internal = value["Ship"].as_str().unwrap_or("");
            self.pilot.ship_type = value["Ship_Localised"].as_str()
                .or_else(|| value["Ship"].as_str())
                .unwrap_or("").to_string();
            self.pilot.ship_pad_size = ship_pad_size(ship_internal);
            self.pilot.ship_name  = value["ShipName"].as_str().unwrap_or("").to_string();
            self.pilot.ship_ident = value["ShipIdent"].as_str().unwrap_or("").to_string();
            self.pilot.hull_health    = value["HullHealth"].as_f64().unwrap_or(0.0) as f32;
            self.pilot.max_jump_range = value["MaxJumpRange"].as_f64().unwrap_or(0.0) as f32;
            self.pilot.unladen_mass   = value["UnladenMass"].as_f64().unwrap_or(0.0) as f32;
            self.pilot.cargo_capacity = value["CargoCapacity"].as_i64().unwrap_or(0) as i32;
            self.pilot.modules_value  = value["ModulesValue"].as_i64().unwrap_or(0);
            self.pilot.rebuy          = value["Rebuy"].as_i64().unwrap_or(0);
            self.pilot.fuel_capacity  = value["FuelCapacity"]["Main"].as_f64().unwrap_or(0.0) as f32;
            self.pilot.reserve_fuel_capacity = value["FuelCapacity"]["Reserve"].as_f64().unwrap_or(0.0) as f32;

            self.pilot.ship_id = value["ShipID"].as_i64().unwrap_or(-1);
            self.pilot.ship_code = ship_internal.to_lowercase();

            if let Some(mods) = value["Modules"].as_array() {
                self.build = Some(std::sync::Arc::new(crate::edsy::build(&value)));
                self.loadout_modules = mods.iter().map(|m| ShipModule {
                    slot: m["Slot"].as_str().unwrap_or("").to_string(),
                    item: m["Item"].as_str().unwrap_or("").to_string(),
                    power: 0.0,
                    priority: m["Priority"].as_u64().unwrap_or(0) as u8,
                    health: m["Health"].as_f64().map(|h| h as f32),
                    value: m["Value"].as_i64(),
                    engineering: parse_engineering(&m["Engineering"]),
                }).collect();
                self.loadout_changes += 1;
                self.merge_modules();
            }
        }

        match JournalEvent::from_json(value) {
            Some(JournalEvent::FsdJump(e)) => {
                debug!("FSDJump to {}", e.star_system);
                self.pending_host_body_id = None;
                self.session.jumps += 1;
                self.session.systems_visited += 1;
                self.session.light_years += e.jump_dist.unwrap_or(0.0) as f64;
                let sys = system_from_fsdjump(&e);
                let addr = sys.system_address;
                self.visited_systems.retain(|s| s.system_address != addr);
                self.visited_systems.insert(0, sys.clone());
                self.visited_systems.truncate(MAX_VISITED_HISTORY);
                self.current_system = Some(sys);
                self.clear_scan_data();
                self.fss_body_count = None;
                self.fss_non_body_count = None;
                self.fss_all_bodies_found = false;
                self.nav_beacon_bodies = None;
                self.needs_history = true;
            }
            Some(JournalEvent::Location(e)) => {
                debug!("Location: {}", e.star_system);
                let sys = system_from_location(&e);
                let addr = sys.system_address;
                // Every game start writes a Location, also when the commander never left
                // the system. 2026-10-26: after a game restart (EDCAS kept running) this
                // wiped the scans of Hegoea CX-B d13-3, so only a system change clears.
                let same_system = self.current_system.as_ref().map(|s| s.system_address) == Some(addr);
                self.visited_systems.retain(|s| s.system_address != addr);
                self.visited_systems.insert(0, sys.clone());
                self.visited_systems.truncate(MAX_VISITED_HISTORY);
                self.current_system = Some(sys);
                if !same_system {
                    self.clear_scan_data();
                    self.fss_body_count = None;
                    self.fss_non_body_count = None;
                    self.fss_all_bodies_found = false;
                    self.nav_beacon_bodies = None;
                }
                // Another system, or nothing held of this one: the scans are in earlier journals.
                self.needs_backfill = !same_system || self.bodies.is_empty();
                // When the game starts while docked, Location carries the station data.
                if e.docked {
                    if let (Some(name), Some(market_id)) = (e.station_name, e.market_id) {
                        let station_type = e.station_type.unwrap_or_default();
                        self.last_docked = Some((market_id, name.clone(), e.star_system.clone(), e.system_address));
                        let raw_economy = e.station_economy.unwrap_or_default();
                        let raw_government = e.station_government.unwrap_or_default();
                        let secondary_economies = e.station_economies.as_ref()
                            .map(|v| v.iter().skip(1)
                                .map(|se| (localised_or_clean("", &se.name), se.proportion))
                                .collect())
                            .unwrap_or_default();
                        // Location body_id is the body the station sits on (when BodyType != "Star").
                        let host_body_id = if e.body_type != "Star" && e.body_id != 0 {
                            Some(e.body_id)
                        } else {
                            None
                        };
                        let station = StationData {
                            name: name.clone(),
                            station_type: station_type.clone(),
                            system_name: e.star_system.clone(),
                            dist_from_star_ls: e.dist_from_star_ls.unwrap_or(0.0),
                            services: e.station_services.unwrap_or_default(),
                            economy: localised_or_clean(&e.station_economy_localised, &raw_economy),
                            secondary_economies,
                            faction: e.station_faction.as_ref().map(|f| f.name.clone()).unwrap_or_default(),
                            government: localised_or_clean(&e.station_government_localised, &raw_government),
                            allegiance: e.station_allegiance.unwrap_or_default(),
                            landing_pads: e.landing_pads.as_ref().map(|lp| (lp.small, lp.medium, lp.large)),
                            market_id,
                            host_body_id,
                            commodities: Vec::new(),
                        };
                        if !self.stations.iter().any(|s| s.market_id == market_id) {
                            self.stations.push(station.clone());
                        }
                        if station_type == "FleetCarrier" {
                            self.visited_carriers.retain(|s| s.market_id != market_id);
                            self.visited_carriers.insert(0, station);
                        } else {
                            let prior_commodities = self.visited_stations.iter()
                                .find(|s| s.market_id == market_id)
                                .map(|s| s.commodities.clone())
                                .unwrap_or_default();
                            self.visited_stations.retain(|s| s.market_id != market_id);
                            let mut station = station;
                            if station.commodities.is_empty() {
                                station.commodities = prior_commodities;
                            }
                            self.visited_stations.insert(0, station);
                            self.visited_stations.truncate(MAX_VISITED_HISTORY);
                        }
                    }
                }
            }
            Some(JournalEvent::CarrierJump(e)) => {
                debug!("CarrierJump to {}", e.star_system);
                // The jump has completed; clear any pending arrival timer.
                self.carrier_jump_departure = None;
                let sys = system_from_carrier_jump(&e);
                let addr = sys.system_address;
                self.visited_systems.retain(|s| s.system_address != addr);
                self.visited_systems.insert(0, sys.clone());
                self.visited_systems.truncate(MAX_VISITED_HISTORY);
                self.current_system = Some(sys);
                self.clear_scan_data();
                self.fss_body_count = None;
                self.fss_non_body_count = None;
                self.fss_all_bodies_found = false;
                self.nav_beacon_bodies = None;
                self.needs_history = true;
            }
            Some(JournalEvent::Scan(e)) => {
                debug!("Scan: {}", e.body_name);
                // Count each body once per system visit (auto + detailed scans share a body_id).
                if !self.bodies.iter().any(|b| b.body_id == e.body_id) {
                    self.session.bodies_scanned += 1;
                }
                upsert_body(&mut self.bodies, body_from_scan(&e, self.pilot.odyssey));
                // Not the AutoScans of the bodies near the arrival point.
                if e.scan_type.as_deref() == Some("Detailed") {
                    self.focus_body(e.body_id);
                }
            }
            Some(JournalEvent::ScanBaryCentre(e)) => {
                let parents = e.parents.as_ref()
                    .map(|pv| pv.iter()
                        .filter_map(|p| p.parent_id().map(|pid| BodyParent {
                            body_id: pid,
                        }))
                        .collect())
                    .unwrap_or_default();
                upsert_body(&mut self.bodies, BodyScan {
                    body_id: e.body_id,
                    body_name: format!("{} Barycentre", e.star_system),
                    // its own orbit: the frame its children's orbits are counted in (black_hole.rs)
                    orbit: Some(OrbitScan::of(0.0, e.semi_major_axis, e.eccentricity, e.orbital_inclination, e.ascending_node, e.periapsis, e.mean_anomaly, e.orbital_period, &e.timestamp)),
                    planet_class: String::new(),
                    landable: false,
                    scan_type: "AutoScan".into(),
                    distance_from_arrival_ls: e.distance_from_arrival_ls,
                    distance_unknown: false,
                    radius: 0.0,
                    mass_em: 0.0,
                    surface_temperature: 0.0,
                    surface_gravity: 0.0,
                    tidal_lock: false,
                    rotation_period: 0.0,
                    volcanism: String::new(),
                    atmosphere: String::new(),
                    terraform_state: String::new(),
                    star_type: String::new(),
                    parents,
                    rings: vec![],
                    materials: vec![],
                    value: None,
                    mapped: None,
                    footfall: false,
                    composition: None,
                    discovery: None,
                    exo: None,
                });
            }
            Some(JournalEvent::FssBodySignals(e)) => {
                debug!("FSSBodySignals for body {}", e.body_id);
                let signals = e.signals.iter().map(|s| BodySignal {
                    signal_type: s.signal_type.clone(),
                    signal_type_localised: s.signal_type_localised.clone(),
                    count: s.count,
                }).collect();
                self.fss_signals.insert(e.body_id, signals);
            }
            Some(JournalEvent::SaaSignalsFound(e)) => {
                debug!("SAASignalsFound for body {}", e.body_id);
                let signals = e.signals.iter().map(|s| BodySignal {
                    signal_type: s.signal_type.clone(),
                    signal_type_localised: s.signal_type_localised.clone(),
                    count: s.count,
                }).collect();
                let genuses = e.genuses.as_ref()
                    .map(|gv| gv.iter()
                        .map(|g| GenusSignal {
                            symbol: g.genus.clone(),
                            name: g.genus_localised.clone().unwrap_or_else(|| g.genus.trim_end_matches(';').replace('_', " ")),
                        })
                        .collect())
                    .unwrap_or_default();
                self.saa_data.insert(e.body_id, SaaBodyData { signals, genuses });
            }
            Some(JournalEvent::FssSignalDiscovered(e)) => {
                debug!("FSSSignalDiscovered: {}", e.signal_name);
                self.discovered_signals.push(DiscoveredSignal::from_event(&e));
            }
            Some(JournalEvent::FssDiscoveryScan(e)) => {
                debug!("FSSDiscoveryScan: {} bodies", e.body_count);
                self.fss_body_count = Some(e.body_count);
                self.fss_non_body_count = Some(e.non_body_count);
                self.fss_all_bodies_found = false;
            }
            Some(JournalEvent::FssAllBodiesFound(_)) => {
                debug!("FSSAllBodiesFound");
                self.fss_all_bodies_found = true;
            }
            Some(JournalEvent::NavBeaconScan(e)) => {
                debug!("NavBeaconScan: {} bodies", e.num_bodies);
                self.nav_beacon_bodies = Some(e.num_bodies);
            }
            Some(JournalEvent::ScanOrganic(e)) => {
                // A body's organics are followed across journals by crate::body_finds.
                debug!("ScanOrganic: {} {}", e.genus, e.scan_type);
                self.session.bio_samples += 1;
                // "Analyse" is the third and final sample — the species is now complete and sellable.
                if e.scan_type.eq_ignore_ascii_case("Analyse") {
                    self.session.bio_species_complete += 1;
                    self.sampling = None;
                } else {
                    // A first sample ("Log") or one of another species starts over, as the
                    // sampler does. The event carries no place: Status.json's is the
                    // commander's at most a second ago.
                    let same = self.sampling.as_ref().is_some_and(|s| s.species == e.species && s.body_id == e.body_id);
                    if !same || e.scan_type.eq_ignore_ascii_case("Log") {
                        let name = e.species_localised.clone().or(e.genus_localised.clone()).unwrap_or_else(|| e.species.clone());
                        self.sampling = Some(Sampling { genus: e.genus.clone(), species: e.species.clone(), name, body_id: e.body_id, points: Vec::new() });
                    }
                    if let (Some(sampling), Some(lat), Some(lon)) = (self.sampling.as_mut(), self.status.latitude, self.status.longitude) {
                        sampling.points.push([lat, lon]);
                    }
                }
            }
            None => {
                // Handle events not in the typed enum
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    match v.get("event").and_then(|e| e.as_str()) {
                        Some("Materials") => {
                            self.materials_raw = parse_inventory_array(&v["Raw"]);
                            self.materials_manufactured = parse_inventory_array(&v["Manufactured"]);
                            self.materials_encoded = parse_inventory_array(&v["Encoded"]);
                            debug!(
                                "Materials: {} raw, {} manufactured, {} encoded",
                                self.materials_raw.len(),
                                self.materials_manufactured.len(),
                                self.materials_encoded.len()
                            );
                        }
                        // The events below keep materials_raw/manufactured/encoded live for
                        // the rest of the session — "Materials" above is only a snapshot at
                        // session start, so without these the have-counts shown in the Todo
                        // and Engineers tabs go stale the moment you collect or spend anything.
                        Some("MaterialCollected") => {
                            let category = v["Category"].as_str().unwrap_or("");
                            let name = v["Name"].as_str().unwrap_or("");
                            let name_localised = v["Name_Localised"].as_str().unwrap_or("");
                            let count = v["Count"].as_i64().unwrap_or(0) as i32;
                            if !name.is_empty() {
                                self.adjust_material_in_category(category, name, name_localised, count);
                            }
                        }
                        Some("MaterialDiscarded") => {
                            let category = v["Category"].as_str().unwrap_or("");
                            let name = v["Name"].as_str().unwrap_or("");
                            let name_localised = v["Name_Localised"].as_str().unwrap_or("");
                            let count = v["Count"].as_i64().unwrap_or(0) as i32;
                            if !name.is_empty() {
                                self.adjust_material_in_category(category, name, name_localised, -count);
                            }
                        }
                        Some("MaterialTrade") => {
                            let paid = &v["Paid"];
                            let paid_name = paid["Material"].as_str().unwrap_or("");
                            if !paid_name.is_empty() {
                                self.adjust_material_in_category(
                                    paid["Category"].as_str().unwrap_or(""),
                                    paid_name,
                                    paid["Material_Localised"].as_str().unwrap_or(""),
                                    -(paid["Quantity"].as_i64().unwrap_or(0) as i32),
                                );
                            }
                            let received = &v["Received"];
                            let received_name = received["Material"].as_str().unwrap_or("");
                            if !received_name.is_empty() {
                                self.adjust_material_in_category(
                                    received["Category"].as_str().unwrap_or(""),
                                    received_name,
                                    received["Material_Localised"].as_str().unwrap_or(""),
                                    received["Quantity"].as_i64().unwrap_or(0) as i32,
                                );
                            }
                        }
                        // At the start all of them, later one at a time.
                        Some("EngineerProgress") => {
                            for (name, standing) in engineer_standings(&v) {
                                self.engineers.insert(name, standing);
                            }
                        }
                        Some("StoredModules") => self.stored_modules = Some(parse_stored_modules(&v)),
                        Some("EngineerCraft") => {
                            // The game rarely writes a `Loadout` after the last roll.
                            let slot = v["Slot"].as_str().unwrap_or("");
                            if let Some(m) = self.loadout_modules.iter_mut().find(|m| m.slot == slot) {
                                m.engineering = parse_engineering(&v);
                                if let Some(build) = &mut self.build {
                                    crate::edsy::roll(std::sync::Arc::make_mut(build), &v);
                                }
                                self.loadout_changes += 1;
                                self.merge_modules();
                            }
                            if let Some(ingredients) = v["Ingredients"].as_array() {
                                for ing in ingredients {
                                    let name = ing["Name"].as_str().unwrap_or("");
                                    if !name.is_empty() {
                                        self.adjust_material_any_category(
                                            name,
                                            ing["Name_Localised"].as_str().unwrap_or(""),
                                            -(ing["Count"].as_i64().unwrap_or(0) as i32),
                                        );
                                    }
                                }
                            }
                        }
                        Some("Synthesis") => {
                            if let Some(materials) = v["Materials"].as_array() {
                                for mat in materials {
                                    let name = mat["Name"].as_str().unwrap_or("");
                                    if !name.is_empty() {
                                        self.adjust_material_any_category(
                                            name,
                                            mat["Name_Localised"].as_str().unwrap_or(""),
                                            -(mat["Count"].as_i64().unwrap_or(0) as i32),
                                        );
                                    }
                                }
                            }
                        }
                        Some("EngineerContribution") if v["Type"].as_str() == Some("Materials") => {
                            let name = v["Material"].as_str().unwrap_or("");
                            if !name.is_empty() {
                                self.adjust_material_any_category(
                                    name,
                                    v["Material_Localised"].as_str().unwrap_or(""),
                                    -(v["Quantity"].as_i64().unwrap_or(0) as i32),
                                );
                            }
                        }
                        Some("Commander") => {
                            self.pilot.name = v["Name"].as_str().unwrap_or("").to_string();
                            debug!("Commander read from the journal"); // no name: the log goes into diagnostics zips
                        }
                        Some("LoadGame") => {
                            if let Some(name) = v["Commander"].as_str() {
                                if !name.is_empty() { self.pilot.name = name.to_string(); }
                            }
                            self.pilot.credits = v["Credits"].as_i64().unwrap_or(0);
                            let ship_internal = v["Ship"].as_str().unwrap_or("");
                            self.pilot.ship_type = v["Ship_Localised"].as_str()
                                .or_else(|| v["Ship"].as_str())
                                .unwrap_or("").to_string();
                            self.pilot.ship_pad_size = ship_pad_size(ship_internal);
                            self.pilot.ship_name = v["ShipName"].as_str().unwrap_or("").to_string();
                            self.pilot.ship_ident = v["ShipIdent"].as_str().unwrap_or("").to_string();
                            self.pilot.game_mode = v["GameMode"].as_str().unwrap_or("").to_string();
                            self.pilot.horizons = v["Horizons"].as_bool().unwrap_or(false);
                            self.pilot.odyssey = v["Odyssey"].as_bool().unwrap_or(false);
                            debug!(
                                "LoadGame: commander={}, credits={}, ship={}",
                                self.pilot.name, self.pilot.credits, self.pilot.ship_type
                            );
                        }
                        Some("Rank") => {
                            self.pilot.rank_combat = v["Combat"].as_u64().unwrap_or(0) as u8;
                            self.pilot.rank_trade = v["Trade"].as_u64().unwrap_or(0) as u8;
                            self.pilot.rank_explore = v["Explore"].as_u64().unwrap_or(0) as u8;
                            self.pilot.rank_soldier = v["Soldier"].as_u64().unwrap_or(0) as u8;
                            self.pilot.rank_exobiologist = v["Exobiologist"].as_u64().unwrap_or(0) as u8;
                            self.pilot.rank_empire = v["Empire"].as_u64().unwrap_or(0) as u8;
                            self.pilot.rank_federation = v["Federation"].as_u64().unwrap_or(0) as u8;
                            self.pilot.rank_cqc = v["CQC"].as_u64().unwrap_or(0) as u8;
                        }
                        Some("Progress") => {
                            self.pilot.progress_combat = v["Combat"].as_u64().unwrap_or(0) as u8;
                            self.pilot.progress_trade = v["Trade"].as_u64().unwrap_or(0) as u8;
                            self.pilot.progress_explore = v["Explore"].as_u64().unwrap_or(0) as u8;
                            self.pilot.progress_soldier = v["Soldier"].as_u64().unwrap_or(0) as u8;
                            self.pilot.progress_exobiologist = v["Exobiologist"].as_u64().unwrap_or(0) as u8;
                            self.pilot.progress_empire = v["Empire"].as_u64().unwrap_or(0) as u8;
                            self.pilot.progress_federation = v["Federation"].as_u64().unwrap_or(0) as u8;
                            self.pilot.progress_cqc = v["CQC"].as_u64().unwrap_or(0) as u8;
                        }
                        Some("Reputation") => {
                            self.pilot.reputation_empire = v["Empire"].as_f64().unwrap_or(0.0) as f32;
                            self.pilot.reputation_federation = v["Federation"].as_f64().unwrap_or(0.0) as f32;
                            self.pilot.reputation_alliance = v["Alliance"].as_f64().unwrap_or(0.0) as f32;
                        }
                        Some("Powerplay") => {
                            self.pilot.power = v["Power"].as_str().unwrap_or("").to_string();
                            self.pilot.power_merits = v["Merits"].as_i64().unwrap_or(0);
                            debug!(
                                "Powerplay: {} ({} merits)",
                                self.pilot.power, self.pilot.power_merits
                            );
                        }
                        Some("PowerplayMerits") => {
                            // Incremental merit award between full `Powerplay` snapshots — keep
                            // the running total current and note the gain.
                            if let Some(power) = v["Power"].as_str().filter(|s| !s.is_empty()) {
                                self.pilot.power = power.to_string();
                            }
                            let total = v["TotalMerits"].as_i64().unwrap_or(self.pilot.power_merits);
                            self.pilot.power_merits = total;
                            debug!(
                                "PowerplayMerits: +{} merits ({} total) for {}",
                                v["MeritsGained"].as_i64().unwrap_or(0),
                                total,
                                self.pilot.power
                            );
                        }
                        Some("Undocked") => {
                            // Left the station: drop the dock-scoped state so a later
                            // CargoTransfer isn't mis-attributed to the old carrier and a
                            // stale market snapshot doesn't resurface for other stations.
                            self.last_docked = None;
                            self.local_market = None;
                        }
                        Some("CargoTransfer") => {
                            // Track cargo moved to/from the carrier we're currently docked at.
                            if let Some((market_id, _, _, _)) = self.last_docked {
                                let is_carrier = self.visited_carriers.iter().any(|c| c.market_id == market_id);
                                if is_carrier {
                                    // Skip events already captured in the snapshot to avoid
                                    // double-counting when EDCAS restarts mid-session.
                                    let skip = self.carrier_cargo_skip_before.as_deref()
                                        .map(|skip_ts| {
                                            self.carrier_cargo_seeded.contains(&market_id)
                                                && v["timestamp"].as_str()
                                                    .map_or(false, |ts| ts <= skip_ts)
                                        })
                                        .unwrap_or(false);
                                    if !skip {
                                        if let Some(transfers) = v["Transfers"].as_array() {
                                            let cargo = self.carrier_cargo.entry(market_id).or_default();
                                            for t in transfers {
                                                let name = t["Type"].as_str().unwrap_or("").to_lowercase();
                                                if name.is_empty() { continue; }
                                                if let Some(loc) = t["Type_Localised"].as_str().filter(|s| !s.is_empty()) {
                                                    self.commodity_names.entry(name.clone()).or_insert_with(|| loc.to_string());
                                                }
                                                let count = t["Count"].as_i64().unwrap_or(0) as i32;
                                                match t["Direction"].as_str().unwrap_or("") {
                                                    "tocarrier" => *cargo.entry(name).or_insert(0) += count,
                                                    "toship" => {
                                                        let e = cargo.entry(name).or_insert(0);
                                                        *e = (*e - count).max(0);
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Some("ColonisationSystemClaim") => {
                            if let (Some(addr), Some(name)) = (
                                v["SystemAddress"].as_i64(),
                                v["StarSystem"].as_str(),
                            ) {
                                self.claimed_systems.insert(addr, name.to_string());
                                debug!("ColonisationSystemClaim: {}", name);
                            }
                        }
                        Some("SuitLoadout") => {
                            let raw_name = v["SuitName"].as_str().unwrap_or("");
                            let (suit_type, grade) = parse_suit_name(raw_name);
                            let mods = v["SuitMods"].as_array()
                                .map(|arr| arr.iter()
                                    .filter_map(|m| m.as_str())
                                    .map(format_suit_mod)
                                    .collect())
                                .unwrap_or_default();
                            let weapons = v["Modules"].as_array()
                                .map(|arr| arr.iter().map(|m| SuitWeapon {
                                    slot: m["SlotName"].as_str().unwrap_or("").to_string(),
                                    name: m["ModuleName_Localised"].as_str()
                                        .or_else(|| m["ModuleName"].as_str())
                                        .unwrap_or("").to_string(),
                                    class: m["Class"].as_u64().unwrap_or(0) as u8,
                                    mods: m["WeaponMods"].as_array()
                                        .map(|wm| wm.iter()
                                            .filter_map(|w| w.as_str())
                                            .map(format_suit_mod)
                                            .collect())
                                        .unwrap_or_default(),
                                }).collect())
                                .unwrap_or_default();
                            debug!(
                                "SuitLoadout: {} (grade {}), loadout '{}'",
                                suit_type,
                                grade,
                                v["LoadoutName"].as_str().unwrap_or("")
                            );
                            self.pilot.suit = Some(SuitData {
                                suit_type,
                                grade,
                                loadout_name: v["LoadoutName"].as_str().unwrap_or("").to_string(),
                                mods,
                                weapons,
                            });
                        }
                        Some("ApproachBody") => {
                            if let Some(id) = v["BodyID"].as_i64() {
                                self.focus_body(id as i32);
                            }
                        }
                        Some("SAAScanComplete") => {
                            // Detailed Surface Scan (mapping) of a body completed.
                            self.session.bodies_mapped += 1;
                            mark_mapped(&mut self.bodies, &v);
                        }
                        Some("Disembark") => mark_footfall(&mut self.bodies, &v),
                        Some("CarrierJumpRequest") => {
                            // Schedule the arrival time so an alert can fire when the jump completes.
                            self.carrier_jump_departure = v["DepartureTime"].as_str()
                                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                                .map(|d| d.with_timezone(&chrono::Utc));
                        }
                        Some("CarrierJumpCancelled") => {
                            self.carrier_jump_departure = None;
                        }
                        Some("SellExplorationData") | Some("MultiSellExplorationData") => {
                            let earned = v["BaseValue"].as_i64().unwrap_or(0)
                                + v["Bonus"].as_i64().unwrap_or(0);
                            // TotalEarnings (when present) already includes the bonus.
                            let earned = v["TotalEarnings"].as_i64().unwrap_or(earned);
                            self.session.exploration_earned += earned;
                        }
                        Some("SellOrganicData") => {
                            // Sum the per-species payouts (Value + Bonus) from the sold list.
                            let total: i64 = v["BioData"].as_array().map(|arr| {
                                arr.iter().map(|d| {
                                    d["Value"].as_i64().unwrap_or(0) + d["Bonus"].as_i64().unwrap_or(0)
                                }).sum()
                            }).unwrap_or(0);
                            self.session.exobio_earned += total;
                        }
                        _ => {}
                    }
                }
            }
            Some(JournalEvent::SupercruiseExit(e)) => {
                // Track the body approached; used as host_body_id for the next Docked event.
                if e.body_type != "Station" && e.body_id != 0 {
                    self.pending_host_body_id = Some(e.body_id);
                } else {
                    self.pending_host_body_id = None;
                }
                if e.body_type != "Station" {
                    self.focus_body(e.body_id);
                }
            }
            Some(JournalEvent::Docked(e)) => {
                debug!("Docked at {} (market_id={})", e.station_name, e.market_id);
                self.session.dockings += 1;
                self.last_docked = Some((
                    e.market_id,
                    e.station_name.clone(),
                    e.star_system.clone(),
                    e.system_address,
                ));
                let secondary_economies = e.station_economies.as_ref()
                    .map(|v| v.iter().skip(1)
                        .map(|se| (localised_or_clean("", &se.name), se.proportion))
                        .collect())
                    .unwrap_or_default();
                let host_body_id = self.pending_host_body_id.take();
                let station = StationData {
                    name: e.station_name.clone(),
                    station_type: e.station_type.clone(),
                    system_name: e.star_system.clone(),
                    dist_from_star_ls: e.dist_from_star_ls.unwrap_or(0.0),
                    services: e.station_services.clone().unwrap_or_default(),
                    economy: localised_or_clean(&e.station_economy_localised, &e.station_economy),
                    secondary_economies,
                    faction: e.station_faction.as_ref().map(|f| f.name.clone()).unwrap_or_default(),
                    government: localised_or_clean(&e.station_government_localised, &e.station_government),
                    allegiance: e.station_allegiance.clone(),
                    landing_pads: e.landing_pads.as_ref().map(|lp| (lp.small, lp.medium, lp.large)),
                    market_id: e.market_id,
                    host_body_id,
                    commodities: Vec::new(),
                };
                if !self.stations.iter().any(|s| s.market_id == station.market_id) {
                    self.stations.push(station.clone());
                }
                if e.station_type == "FleetCarrier" {
                    self.visited_carriers.retain(|s| s.market_id != station.market_id);
                    self.visited_carriers.insert(0, station);
                } else {
                    // Preserve commodities from a prior visit so they survive re-dock
                    // until Market.json is re-parsed (which may take up to 500 ms).
                    let prior_commodities = self.visited_stations.iter()
                        .find(|s| s.market_id == station.market_id)
                        .map(|s| s.commodities.clone())
                        .unwrap_or_default();
                    self.visited_stations.retain(|s| s.market_id != station.market_id);
                    let mut station = station;
                    if station.commodities.is_empty() {
                        station.commodities = prior_commodities;
                    }
                    self.visited_stations.insert(0, station);
                    self.visited_stations.truncate(MAX_VISITED_HISTORY);
                }
            }
            Some(JournalEvent::ColonisationConstructionDepot(e)) => {
                debug!("ColonisationConstructionDepot for market_id={}", e.market_id);
                let (station_name, system_address, system_name) = self
                    .last_docked
                    .as_ref()
                    .filter(|(mid, _, _, _)| *mid == e.market_id)
                    .map(|(_, name, sys, addr)| (name.clone(), *addr, sys.clone()))
                    .unwrap_or_else(|| (format!("Depot {}", e.market_id), e.system_address, String::new()));
                let submission = ConstructionDepotSubmission {
                    market_id: e.market_id,
                    system_address,
                    station_name,
                    progress: e.construction_progress,
                    construction_complete: e.construction_complete,
                    construction_failed: e.construction_failed,
                    resources: e.resources.iter().map(|r| ConstructionResourceSubmission {
                        name: r.name.clone(),
                        display_name: r.display_name().to_string(),
                        required_amount: r.required_amount,
                        provided_amount: r.provided_amount,
                        payment: r.payment,
                    }).collect(),
                };
                self.construction_depots.insert(e.market_id, ConstructionDepotData { submission, system_name });
            }
            _ => {}
        }
    }

    fn clear_scan_data(&mut self) {
        self.bodies.clear();
        self.fss_signals.clear();
        self.saa_data.clear();
        self.stations.clear();
        self.discovered_signals.clear();
    }

    pub fn clear(&mut self) {
        // The current system and its scans stay: a game restart in the same system must
        // not lose them (2026-10-26, Hegoea CX-B d13-3). The new journal's Location
        // clears them itself when it is in another system.
        self.carrier_cargo.clear();
        self.commodity_names.clear();
        self.carrier_cargo_seeded.clear();
        self.carrier_cargo_skip_before = None;
        // Dock-scoped state doesn't carry across a new game session.
        self.last_docked = None;
        self.local_market = None;
        // A new journal file means a fresh game session — reset the session counters.
        self.session = SessionStats::default();
        // carrier_fc_materials is file-based, not event-based — cleared by the watcher when FCMaterials.json changes
    }
}

/// Map the internal `Ship` field from the journal Loadout event to the minimum
/// landing pad size the ship requires: 'L', 'M', or 'S'.
fn ship_pad_size(internal_name: &str) -> char {
    match internal_name.to_lowercase().as_str() {
        // Large-pad-only ships
        "anaconda" | "corvette" | "cutter" | "belugaliner" | "orca"
        | "type7" | "type7_multipurpose" | "type9" | "type9_military"
        | "type10" | "panthermkii" => 'L',
        // Small-pad ships
        "sidewinder" | "hauler" | "eagle" | "eagle_mkii" | "adder"
        | "viper" | "viper_mkiii" | "viper_mkiv"
        | "imperialeargle" | "imperial_eagle" => 'S',
        // Everything else defaults to medium (M or L pad accepted)
        _ => 'M',
    }
}

fn faction_info_from_journal(
    f: &edcas_common::journal::types::Faction,
    conflicts: Option<&Vec<Conflict>>,
) -> FactionInfo {
    let conflict = conflicts.and_then(|cs| {
        cs.iter()
            .find(|c| {
                c.status.to_lowercase() != "completed"
                    && c.faction1.won_days < 4
                    && c.faction2.won_days < 4
                    && (c.faction1.name == f.name || c.faction2.name == f.name)
            })
            .map(|c| {
                let (ours, theirs) = if c.faction1.name == f.name {
                    (&c.faction1, &c.faction2)
                } else {
                    (&c.faction2, &c.faction1)
                };
                ConflictData {
                    war_type: c.war_type.clone(),
                    status: c.status.clone(),
                    opponent: theirs.name.clone(),
                    our_won_days: ours.won_days,
                    opponent_won_days: theirs.won_days,
                }
            })
    });
    FactionInfo {
        name: f.name.clone(),
        influence: f.influence,
        active_states: f
            .active_states
            .as_ref()
            .map(|s| s.iter().map(|x| x.state.clone()).collect())
            .unwrap_or_default(),
        pending_states: f
            .pending_states
            .as_ref()
            .map(|s| s.iter().map(|x| x.state.clone()).collect())
            .unwrap_or_default(),
        recovering_states: f
            .recovering_states
            .as_ref()
            .map(|s| s.iter().map(|x| x.state.clone()).collect())
            .unwrap_or_default(),
        conflict,
    }
}

fn star_pos(v: &[f32]) -> Option<[f32; 3]> {
    match v {
        [x, y, z] => Some([*x, *y, *z]),
        _ => None,
    }
}

fn system_from_fsdjump(e: &FsdJump) -> SystemData {
    SystemData {
        name: e.star_system.clone(),
        system_address: e.system_address,
        economy: e.system_economy.clone(),
        second_economy: e.system_second_economy.clone(),
        government: e.system_government.clone(),
        allegiance: e.system_allegiance.clone(),
        security: e.system_security.clone(),
        population: e.population,
        factions: e
            .factions
            .as_ref()
            .map(|f| f.iter().map(|faction| faction_info_from_journal(faction, e.conflicts.as_ref())).collect())
            .unwrap_or_default(),
        system_faction: e
            .system_faction
            .as_ref()
            .map(|f| f.name.clone())
            .unwrap_or_default(),
        controlling_power: e.controlling_power.clone(),
        powers: e.powers.clone().unwrap_or_default(),
        star_pos: star_pos(&e.star_pos),
    }
}

fn system_from_location(e: &Location) -> SystemData {
    SystemData {
        name: e.star_system.clone(),
        system_address: e.system_address,
        economy: e.system_economy.clone(),
        second_economy: e.system_second_economy.clone(),
        government: e.system_government.clone(),
        allegiance: e.system_allegiance.clone(),
        security: e.system_security.clone(),
        population: e.population,
        factions: e
            .factions
            .as_ref()
            .map(|f| f.iter().map(|faction| faction_info_from_journal(faction, e.conflicts.as_ref())).collect())
            .unwrap_or_default(),
        system_faction: e
            .system_faction
            .as_ref()
            .map(|f| f.name.clone())
            .unwrap_or_default(),
        controlling_power: e.controlling_power.clone(),
        powers: e.powers.clone().unwrap_or_default(),
        star_pos: star_pos(&e.star_pos),
    }
}

fn system_from_carrier_jump(e: &CarrierJump) -> SystemData {
    SystemData {
        name: e.star_system.clone(),
        system_address: e.system_address,
        economy: e.system_economy.clone(),
        second_economy: e.system_second_economy.clone(),
        government: e.system_government.clone(),
        allegiance: e.system_allegiance.clone(),
        security: e.system_security.clone(),
        population: e.population,
        factions: e
            .factions
            .as_ref()
            .map(|f| f.iter().map(|faction| faction_info_from_journal(faction, e.conflicts.as_ref())).collect())
            .unwrap_or_default(),
        system_faction: e
            .system_faction
            .as_ref()
            .map(|f| f.name.clone())
            .unwrap_or_default(),
        controlling_power: e.controlling_power.clone(),
        powers: e.powers.clone().unwrap_or_default(),
        star_pos: star_pos(&e.star_pos),
    }
}

/// Adds a scanned body, or replaces an earlier scan of it: a body is often scanned twice
/// (FSS, then again on finishing the surface map), and the newer scan is the fuller one.
/// A rescan keeps the surface map and footfall made before it, and once the commander has
/// set foot on the body, the footfall the galaxy knew before (a rescan may count theirs).
fn upsert_body(bodies: &mut Vec<BodyScan>, mut body: BodyScan) {
    match bodies.iter_mut().find(|b| b.body_id == body.body_id) {
        Some(old) => {
            body.mapped = body.mapped.or(old.mapped);
            if old.footfall {
                body.footfall = true;
                if let (Some(new), Some(was)) = (body.discovery.as_mut(), old.discovery) {
                    new.footfalled = was.footfalled.or(new.footfalled);
                }
            }
            *old = body;
        }
        None => bodies.push(body),
    }
}

/// Records a `SAAScanComplete` (the commander's surface map) on its body.
fn mark_mapped(bodies: &mut [BodyScan], v: &serde_json::Value) {
    let efficient = v["ProbesUsed"].as_i64().unwrap_or(i64::MAX) <= v["EfficiencyTarget"].as_i64().unwrap_or(0);
    if let Some(body) = bodies.iter_mut().find(|b| Some(b.body_id as i64) == v["BodyID"].as_i64()) {
        body.mapped = Some(efficient);
    }
}

/// Records a `Disembark` on a planet (the commander on foot there) on its body.
fn mark_footfall(bodies: &mut [BodyScan], v: &serde_json::Value) {
    if v["OnPlanet"].as_bool() != Some(true) {
        return;
    }
    if let Some(body) = bodies.iter_mut().find(|b| Some(b.body_id as i64) == v["BodyID"].as_i64()) {
        body.footfall = true;
    }
}

fn body_from_scan(e: &Scan, odyssey: bool) -> BodyScan {
    let parents = e
        .parents
        .as_ref()
        .map(|pv| {
            pv.iter()
                .filter_map(|p| {
                    p.parent_id().map(|pid| BodyParent {
                        body_id: pid,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let rings = e
        .rings
        .as_ref()
        .map(|rv| {
            rv.iter()
                .map(|r| BodyRing {
                    name: r.name.clone(),
                    ring_class: r.ring_class.clone(),
                })
                .collect()
        })
        .unwrap_or_default();

    let materials = e
        .materials
        .as_ref()
        .map(|mv| {
            mv.iter()
                .map(|m| BodyMaterial {
                    name: m.name.clone(),
                    percent: m.percent,
                })
                .collect()
        })
        .unwrap_or_default();

    BodyScan {
        body_id: e.body_id,
        body_name: e.body_name.clone(),
        orbit: e.stellar_mass.map(|stellar_mass| {
            OrbitScan::of(stellar_mass, e.semi_major_axis, e.eccentricity, e.orbital_inclination, e.ascending_node, e.periapsis, e.mean_anomaly, e.orbital_period, &e.timestamp)
        }),
        planet_class: e.planet_class.clone().unwrap_or_default(),
        landable: e.landable,
        scan_type: e.scan_type.clone().unwrap_or_default(),
        distance_from_arrival_ls: e.distance_from_arrival_ls.unwrap_or(0.0),
        distance_unknown: false,
        radius: e.radius.unwrap_or(0.0),
        mass_em: e.mass_em.unwrap_or(0.0),
        surface_temperature: e.surface_temperature.unwrap_or(0.0),
        surface_gravity: e.surface_gravity.unwrap_or(0.0),
        tidal_lock: e.tidal_lock,
        rotation_period: e.rotation_period.unwrap_or(0.0),
        volcanism: e.volcanism.clone().unwrap_or_default(),
        atmosphere: e.atmosphere.clone().unwrap_or_default(),
        terraform_state: e.terraform_state.clone().unwrap_or_default(),
        star_type: e.star_type.clone().unwrap_or_default(),
        parents,
        rings,
        materials,
        value: Some(ScanValue::of(e, odyssey)),
        mapped: None,
        footfall: false,
        composition: e.composition.as_ref().map(|c| BodyComposition {
            ice: c.ice,
            rock: c.rock,
            metal: c.metal,
        }),
        discovery: e.was_discovered.map(|discovered| Discovery {
            discovered,
            mapped: e.was_mapped,
            footfalled: e.was_footfalled,
            reported: false,
        }),        exo: Some(ExoScan {
            atmosphere_type: e.atmosphere_type.clone().unwrap_or_default(),
            so2_percent: e.atmosphere_composition.iter().flatten().find(|g| g.name == "SulphurDioxide").map_or(0.0, |g| g.percent),
            surface_pressure: e.surface_pressure.unwrap_or(0.0),
            composition: e
                .atmosphere_composition
                .iter()
                .flatten()
                .map(|g| AtmosphereGas { name: g.name.clone(), percent: g.percent })
                .collect(),
        }),
    }
}
