use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// GET /api/v1/client-version — the latest available client build number, so a
/// running client can tell whether it's outdated. Matches the pipeline that built
/// the server (and the client artifacts published alongside it).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ClientVersionResponse {
    pub build: String,
}

/// GET /api/v1/systems?name= — slim row for name search / autocomplete.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SystemSearchResult {
    pub system_address: i64,
    pub name: String,
    pub allegiance: Option<String>,
    pub population: Option<i64>,
}

/// GET /api/v1/systems/:address
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SystemResponse {
    pub system_address: i64,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub allegiance: Option<String>,
    pub economy: Option<String>,
    pub second_economy: Option<String>,
    pub government: Option<String>,
    pub security: Option<String>,
    pub population: Option<i64>,
    pub controlling_power: Option<String>,
    /// When this system's core data was last updated (its newest journal event).
    pub updated_at: Option<DateTime<Utc>>,
    pub factions: Vec<SystemFactionInfo>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SystemFactionInfo {
    pub name: String,
    pub influence: f32,
    pub government: Option<String>,
    pub allegiance: Option<String>,
    pub happiness: Option<String>,
    pub active_states: Vec<String>,
    pub pending_states: Vec<String>,
    pub recovering_states: Vec<String>,
}

/// GET /api/v1/systems/:address/bodies
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct BodyResponse {
    pub id: i32,
    pub system_address: i64,
    pub name: String,
    pub is_star: bool,
    /// star_type or planet_class
    pub body_class: Option<String>,
    pub distance_from_arrival_ls: Option<f32>,
    pub radius: Option<f32>,
    pub mass_em: Option<f32>,
    pub surface_temperature: Option<f32>,
    pub surface_gravity: Option<f32>,
    pub landable: bool,
    pub atmosphere: Option<String>,
    pub volcanism: Option<String>,
    pub terraform_state: Option<String>,
    pub tidal_lock: bool,
    /// `WasDiscovered` / `WasMapped` / `WasFootfalled` of the newest reported scan.
    pub was_discovered: bool,
    pub was_mapped: bool,
    #[serde(default)]
    pub was_footfalled: Option<bool>,
    pub estimated_value: Option<i64>,
    /// Biological / geological signals reported for the body (FSS or surface
    /// scan, whichever counted more); `None` when none were reported.
    #[serde(default)]
    pub bio_signals: Option<i32>,
    #[serde(default)]
    pub geo_signals: Option<i32>,
    pub rings: Vec<RingResponse>,
    pub materials: Vec<MaterialResponse>,
    pub parents: Vec<ParentResponse>,
    /// A star's mass and orbit (servers before 0.9.35 send none): the client's black hole disc needs them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orbit: Option<StarOrbit>,
}

/// A star's mass and its orbit round its first parent, as its newest reported scan gives them.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StarOrbit {
    /// Solar masses.
    pub stellar_mass: f32,
    /// Metres.
    pub semi_major_axis: Option<f32>,
    pub eccentricity: Option<f32>,
    /// This and the next three in degrees; the mean anomaly at `scanned_at`.
    pub orbital_inclination: Option<f32>,
    pub ascending_node: Option<f32>,
    pub periapsis: Option<f32>,
    pub mean_anomaly: Option<f32>,
    /// Seconds.
    pub orbital_period: Option<f32>,
    /// The scan's journal timestamp (RFC 3339).
    pub scanned_at: String,
    /// The body ids it orbits, the nearest first, the system's root last: `BodyResponse::parents` has none for stars.
    pub parents: Vec<i32>,
}

impl StarOrbit {
    /// `None` for a planet's scan.
    pub fn of(scan: &crate::journal::Scan) -> Option<Self> {
        Some(StarOrbit {
            stellar_mass: scan.stellar_mass?,
            semi_major_axis: scan.semi_major_axis,
            eccentricity: scan.eccentricity,
            orbital_inclination: scan.orbital_inclination,
            ascending_node: scan.ascending_node,
            periapsis: scan.periapsis,
            mean_anomaly: scan.mean_anomaly,
            orbital_period: scan.orbital_period,
            scanned_at: scan.timestamp.clone(),
            parents: scan.parents.iter().flatten().filter_map(|p| p.parent_id()).collect(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct RingResponse {
    pub name: String,
    pub ring_class: String,
    pub mass_mt: f64,
    pub inner_rad: f64,
    pub outer_rad: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct MaterialResponse {
    pub name: String,
    pub percent: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ParentResponse {
    pub parent_type: String,
    pub parent_id: i32,
}

/// GET /api/v1/stations — query params: name, system_name, market_id
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StationResponse {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub name: String,
    pub station_type: Option<String>,
    pub faction_name: Option<String>,
    pub government: Option<String>,
    pub economy: Option<String>,
    pub economies: Vec<StationEconomyResponse>,
    pub services: Vec<String>,
    pub landing_pads: Option<LandingPadsResponse>,
    pub dist_from_star_ls: Option<f32>,
    pub carrier_name: Option<String>,
    pub updated_at: Option<DateTime<Utc>>,
    pub market_updated_at: Option<DateTime<Utc>>,
    pub commodities: Vec<CommodityResponse>,
    pub modules: Vec<ModuleResponse>,
    pub ships: Vec<ShipResponse>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CommodityResponse {
    pub name: String,
    pub mean_price: i32,
    pub buy_price: i32,
    pub stock: i32,
    pub sell_price: i32,
    pub demand: i32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ModuleResponse {
    pub id: String,
    pub name: Option<String>,
    pub category: Option<String>,
    pub cost: i64,
    pub ship: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ShipResponse {
    pub id: String,
    pub name: Option<String>,
    pub basevalue: i64,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StationEconomyResponse {
    pub name: String,
    pub proportion: f32,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct LandingPadsResponse {
    pub small: i32,
    pub medium: i32,
    pub large: i32,
}

/// GET /api/v1/carriers — query params: name, callsign
/// Fleet carriers are stored in the stations table (type = "FleetCarrier").
pub type CarrierResponse = StationResponse;

/// Query parameters for station/carrier search
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct StationQuery {
    pub name: Option<String>,
    pub system_name: Option<String>,
    pub market_id: Option<i64>,
    pub limit: Option<i64>,
}

/// Query parameters for carrier search
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct CarrierQuery {
    pub name: Option<String>,
    pub callsign: Option<String>,
    pub system_name: Option<String>,
    pub market_id: Option<i64>,
    pub limit: Option<i64>,
}

/// One entry per unique faction; presences lists every system the faction inhabits.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FactionResponse {
    pub name: String,
    pub government: Option<String>,
    pub allegiance: Option<String>,
    pub presences: Vec<FactionPresence>,
}

/// The faction's presence in one specific system.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FactionPresence {
    pub system_address: i64,
    pub system_name: String,
    pub influence: f32,
    pub happiness: Option<String>,
    pub active_states: Vec<String>,
    pub pending_states: Vec<String>,
    pub recovering_states: Vec<String>,
    pub conflict: Option<ConflictInfo>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// Conflict data for war-like states (War, CivilWar, Election).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ConflictInfo {
    pub war_type: String,
    pub status: String,
    pub opponent_name: String,
    pub our_won_days: i32,
    pub opponent_won_days: i32,
    pub our_stake: Option<String>,
    pub opponent_stake: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct FactionQuery {
    pub name: Option<String>,
    pub limit: Option<i64>,
}

/// GET /api/v1/construction-depots — query params: name, system_name, market_id, limit
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ConstructionDepotResponse {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub progress: f32,
    pub construction_complete: bool,
    pub construction_failed: bool,
    /// `None` for a depot whose timestamp is unknown (e.g. a locally-synthesised
    /// entry); otherwise the last update time, like the other API timestamps.
    pub last_updated: Option<DateTime<Utc>>,
    pub resources: Vec<ConstructionResourceResponse>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ConstructionResourceResponse {
    pub name: String,
    pub display_name: String,
    pub required_amount: i32,
    pub provided_amount: i32,
    pub payment: i64,
}

/// Query parameters for construction depot search
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct ConstructionQuery {
    pub name: Option<String>,
    pub system_name: Option<String>,
    pub market_id: Option<i64>,
    pub limit: Option<i64>,
}

/// GET /api/v1/trade-routes, and the routes of GET /api/v1/trade-search
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct TradeRouteResponse {
    pub from_market_id: i64,
    pub to_market_id: i64,
    pub commodity: String,
    pub buy_price: i32,
    pub sell_price: i32,
    pub profit: i32,
    pub supply: i32,
    pub demand: i32,
    pub distance_ly: f32,
    pub from_station_name: String,
    pub to_station_name: String,
    pub from_system_name: String,
    pub to_system_name: String,
    pub from_max_pad: Option<String>,
    pub to_max_pad: Option<String>,
    pub from_allegiance: Option<String>,
    pub to_allegiance: Option<String>,
    pub cached_at: Option<DateTime<Utc>>,
    // Filled by /api/v1/trade-search only; absent from older servers.
    #[serde(default)]
    pub from_station_type: Option<String>,
    #[serde(default)]
    pub to_station_type: Option<String>,
    /// Distance from the arrival star, in light seconds.
    #[serde(default)]
    pub from_arrival_ls: Option<f32>,
    #[serde(default)]
    pub to_arrival_ls: Option<f32>,
    /// When the buy / sell price was last reported.
    #[serde(default)]
    pub from_updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub to_updated_at: Option<DateTime<Utc>>,
}

/// GET /api/v1/trade-loops, and the loops of GET /api/v1/trade-search
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct TradeLoopResponse {
    pub market_id_a: i64,
    pub market_id_b: i64,
    pub commodity_out: String,
    pub buy_price_out: i32,
    pub sell_price_out: i32,
    pub profit_out: i32,
    pub commodity_back: String,
    pub buy_price_back: i32,
    pub sell_price_back: i32,
    pub profit_back: i32,
    pub total_profit: i32,
    pub distance_ly: f32,
    pub station_name_a: String,
    pub station_name_b: String,
    pub system_name_a: String,
    pub system_name_b: String,
    pub max_pad: Option<String>,
    pub allegiance_a: Option<String>,
    pub allegiance_b: Option<String>,
    pub supply_out: i32,
    pub supply_back: i32,
    pub demand_out: i32,
    pub demand_back: i32,
    pub cached_at: Option<DateTime<Utc>>,
    // Filled by /api/v1/trade-search only; absent from older servers.
    #[serde(default)]
    pub station_type_a: Option<String>,
    #[serde(default)]
    pub station_type_b: Option<String>,
    #[serde(default)]
    pub arrival_ls_a: Option<f32>,
    #[serde(default)]
    pub arrival_ls_b: Option<f32>,
    /// The oldest of the loop's four prices.
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
}

/// GET /api/v1/trade-search: the best routes and loops near one system.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct TradeSearchQuery {
    /// The system to search around.
    pub system: String,
    /// Its coordinates, used when the server does not know the system yet.
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub z: Option<f32>,
    /// Search radius in Ly (server clamps it; default 50).
    pub radius: Option<f32>,
    /// Smallest pad the ship needs: "S", "M" or "L" (default "L").
    pub pad: Option<String>,
    /// Include fleet carriers (default false).
    pub carriers: Option<bool>,
    /// Include Odyssey settlements (default true).
    pub settlements: Option<bool>,
    /// Include planetary ports and outposts (default true).
    pub planetary: Option<bool>,
    /// Skip stations farther than this from their arrival star, in Ls.
    pub max_arrival_ls: Option<f32>,
    /// Skip prices older than this many days (default 30; carriers at most 7).
    pub max_age_days: Option<i32>,
    /// Minimum stock at the buy station (default 1,000 t).
    pub min_supply: Option<i32>,
    /// Minimum demand at the sell station (default 0).
    pub min_demand: Option<i32>,
}

impl TradeSearchQuery {
    /// The query as URL parameters, leaving out unset ones.
    pub fn to_params(&self) -> Vec<(&'static str, String)> {
        let mut p = vec![("system", self.system.clone())];
        let mut opt = |k: &'static str, v: Option<String>| {
            if let Some(v) = v {
                p.push((k, v));
            }
        };
        opt("x", self.x.map(|v| v.to_string()));
        opt("y", self.y.map(|v| v.to_string()));
        opt("z", self.z.map(|v| v.to_string()));
        opt("radius", self.radius.map(|v| v.to_string()));
        opt("pad", self.pad.clone());
        opt("carriers", self.carriers.map(|v| v.to_string()));
        opt("settlements", self.settlements.map(|v| v.to_string()));
        opt("planetary", self.planetary.map(|v| v.to_string()));
        opt("max_arrival_ls", self.max_arrival_ls.map(|v| v.to_string()));
        opt("max_age_days", self.max_age_days.map(|v| v.to_string()));
        opt("min_supply", self.min_supply.map(|v| v.to_string()));
        opt("min_demand", self.min_demand.map(|v| v.to_string()));
        p
    }
}

/// GET /api/v1/trade-search response.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct TradeSearchResponse {
    /// The system searched around, as the server knows it.
    pub center_system: String,
    /// The radius actually covered: smaller than asked when the nearest
    /// stations already reached the server's station cap.
    pub radius_ly: f32,
    /// Stations searched.
    pub stations: i64,
    /// True when the station cap cut the radius short.
    pub capped: bool,
    pub routes: Vec<TradeRouteResponse>,
    pub loops: Vec<TradeLoopResponse>,
    pub computed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct TradeRouteQuery {
    pub pad_size: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct TradeLoopQuery {
    pub pad_size: Option<String>,
}

/// POST /api/v1/construction-depots — client submits depot data from journal
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ConstructionDepotSubmission {
    pub market_id: i64,
    pub system_address: i64,
    pub station_name: String,
    pub progress: f32,
    pub construction_complete: bool,
    pub construction_failed: bool,
    pub resources: Vec<ConstructionResourceSubmission>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ConstructionResourceSubmission {
    pub name: String,
    pub display_name: String,
    pub required_amount: i32,
    pub provided_amount: i32,
    pub payment: i64,
}

impl ConstructionDepotSubmission {
    /// Upper bound on resources in one depot. A real construction site lists a
    /// fixed, small set of commodities (a few dozen at most); this cap only exists
    /// to stop a crafted submission from spawning an unbounded serial INSERT loop.
    pub const MAX_RESOURCES: usize = 256;
    /// Bound on free-text field lengths, matching the journal validator's `MAX_STR`.
    const MAX_STR: usize = 255;

    /// Rejects out-of-range or oversized submissions before they reach the depot
    /// upsert. Mirrors the journal ingest path's `JournalEvent::validate`: a public
    /// write endpoint must not trust client-supplied sizes or numeric ranges.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.market_id <= 0 {
            return Err("market_id must be positive");
        }
        if self.system_address <= 0 {
            return Err("system_address must be positive");
        }
        if !self.progress.is_finite() || !(0.0..=1.0).contains(&self.progress) {
            return Err("progress out of range");
        }
        if self.station_name.len() > Self::MAX_STR {
            return Err("station_name too long");
        }
        if self.resources.len() > Self::MAX_RESOURCES {
            return Err("too many resources");
        }
        for res in &self.resources {
            if res.name.len() > Self::MAX_STR || res.display_name.len() > Self::MAX_STR {
                return Err("resource name too long");
            }
            if res.required_amount < 0 || res.provided_amount < 0 || res.payment < 0 {
                return Err("resource amounts must be non-negative");
            }
        }
        Ok(())
    }
}

/// One time-series point for GET /api/v1/system-population-history
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PopulationPoint {
    pub population: i64,
    pub timestamp: DateTime<Utc>,
}

/// One time-series point for GET /api/v1/faction-influence-history
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct InfluencePoint {
    pub influence: f32,
    pub timestamp: DateTime<Utc>,
}

/// One influence sample tagged with its faction, for a whole system's history
/// (GET /api/v1/systems/<addr>/faction-influence-history) — every faction's
/// series in one response so the web page can plot them on one chart.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FactionInfluencePoint {
    pub faction_name: String,
    pub influence: f32,
    pub timestamp: DateTime<Utc>,
}

/// GET /api/v1/systems/<addr>/influence-series — one faction's influence over time
/// as `[unix seconds, share 0..1]` pairs. Only the points where the value changes
/// (the first and last of each run) are sent: lossless for a step chart, and about
/// 40 times smaller than every report (Sol, 90 days: 119,592 reports, 2,993 points).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct InfluenceSeries {
    pub faction_name: String,
    pub points: Vec<(i64, f32)>,
}

/// One time-series point for GET /api/v1/commodity-price-history
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CommodityPricePoint {
    pub buy_price: i32,
    pub sell_price: i32,
    pub stock: i32,
    pub demand: i32,
    pub timestamp: DateTime<Utc>,
}

/// One label/count pair in a distribution (e.g. star type → number of stars).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CountEntry {
    pub label: String,
    pub count: i64,
}

/// GET /api/v1/stats — EDDB-style aggregate statistics about the whole dataset.
/// Computed in the background and served from an in-memory cache, so the values
/// are a recent snapshot rather than live. Counts for the largest append-only
/// tables (journal_events, body, star) are fast row-estimate approximations.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct DatabaseStatsResponse {
    // ── Totals ──────────────────────────────────────────────
    pub systems: i64,
    pub populated_systems: i64,
    pub total_population: i64,
    pub bodies: i64,
    pub stars: i64,
    pub landable_bodies: i64,
    /// Stations excluding fleet carriers.
    pub stations: i64,
    pub fleet_carriers: i64,
    pub factions: i64,
    /// Stations with at least one market commodity listing.
    pub markets: i64,
    pub journal_events: i64,
    /// Timestamp of the most recently ingested journal event, if any.
    pub newest_event: Option<DateTime<Utc>>,
    // ── Distributions (each ordered by count desc) ──────────
    pub star_types: Vec<CountEntry>,
    pub planet_classes: Vec<CountEntry>,
    pub allegiances: Vec<CountEntry>,
    pub economies: Vec<CountEntry>,
    pub governments: Vec<CountEntry>,
    pub security_levels: Vec<CountEntry>,
    pub station_types: Vec<CountEntry>,
}

/// One detected tick for a system. GET /api/v1/systems/:address/ticks returns these
/// newest-first — the most recent is this system's "last BGS update", and the full list
/// is the system's tick history (for charting its rhythm).
///
/// The galaxy tick is a single time; these are *this system's* updates, which the
/// staggered BGS rollout places at consistent but system-specific times. An empty list
/// means the system has too little recent traffic to bracket any tick (the UI shows
/// "Insufficient traffic data"). A wider `bracket_seconds` is lower confidence.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SystemTickResponse {
    pub system_address: i64,
    /// Last reading carrying the pre-tick influence values.
    pub tick_lower: DateTime<Utc>,
    /// First reading carrying the post-tick influence values. The tick fell in
    /// `(tick_lower, tick_upper]`.
    pub tick_upper: DateTime<Utc>,
    /// Bracket width in seconds — detection precision (smaller is tighter/better).
    pub bracket_seconds: i32,
    /// When the detector last computed this.
    pub detected_at: DateTime<Utc>,
}

/// GET /api/v1/systems/:address/tick-prediction — this system's predicted next tick.
///
/// Each system ticks at its own consistent time(s) of day (the staggered BGS rollout is
/// per-system, not one galaxy-wide instant). From the system's detected tick history we
/// derive a recurring time-of-day window and project the next occurrence: `next_tick` is
/// the middle of that window and `window_minutes` is the ± half-width. For systems that
/// tick twice a day this is the *next upcoming* window. `null` when there's too little
/// history to predict.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SystemTickPrediction {
    pub system_address: i64,
    /// Most recent actually-detected tick (first post-tick reading), if any.
    pub last_tick: Option<DateTime<Utc>>,
    /// Predicted centre of the next tick window (UTC).
    pub next_tick: DateTime<Utc>,
    /// ± half-width of the window, in minutes (the tick is expected in
    /// `[next_tick - window_minutes, next_tick + window_minutes]`).
    pub window_minutes: i32,
    /// Detected ticks supporting the predicted window (higher = more confident).
    pub samples: i32,
    /// Distinct daily tick slots detected for this system (1, or 2 for double-tickers).
    pub slots_per_day: i32,
}

/// POST /api/v1/nearest-multi-commodity
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct MultiCommodityQuery {
    pub commodities: Vec<String>,
    pub reference_system: String,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct MultiCommodityResult {
    pub market_id: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    pub distance_ly: f32,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
    pub matched_commodities: Vec<String>,
    pub matched_count: i64,
}

/// GET /api/v1/nearest-commodity?commodity=X&reference_system=Y&limit=N
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct NearestCommodityQuery {
    pub commodity: String,
    pub reference_system: String,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearestCommodityResult {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    pub distance_ly: f32,
    pub commodity_name: String,
    pub buy_price: i32,
    pub stock: i32,
    pub sell_price: i32,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
}

// ── Lightweight per-category search results (web tabs) ──────────────────────
// Single-representative-table rows, deliberately without the heavy per-result
// enrichment of the full station/faction endpoints (markets, presences, …).

/// GET /api/v1/systems/<addr>/stations — one station of a system: the fields of a
/// [`StationSearchResult`] plus its landing pads. (A separate type, so code that
/// builds `StationSearchResult` values keeps compiling; readers of the old shape
/// ignore the extra fields.)
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SystemStation {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub name: String,
    pub carrier_name: Option<String>,
    pub station_type: Option<String>,
    #[serde(default)]
    pub dist_from_star_ls: Option<f32>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub has_large_pad: bool,
    #[serde(default)]
    pub has_medium_pad: bool,
}

/// GET /api/v1/stations/search?name= — slim station row (includes fleet carriers).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StationSearchResult {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub name: String,
    pub carrier_name: Option<String>,
    pub station_type: Option<String>,
    /// Light seconds from the arrival star, as last reported on docking.
    #[serde(default)]
    pub dist_from_star_ls: Option<f32>,
    pub updated_at: DateTime<Utc>,
}

/// GET /api/v1/factions/search?name= — slim faction row with its system count.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FactionSearchResult {
    pub name: String,
    pub allegiance: Option<String>,
    pub government: Option<String>,
    pub system_count: i64,
}

/// GET /api/v1/systems/suggest?q= — typeahead prefix match (minimal payload).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SystemSuggestion {
    pub system_address: i64,
    pub name: String,
}

/// GET /api/v1/stations/suggest?q= — typeahead prefix match (minimal payload).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StationSuggestion {
    pub market_id: i64,
    pub name: String,
    pub system_name: String,
}

// ── Cached "popular" / "top" lists (per-category default views) ─────────────

/// GET /api/v1/systems/popular — most-visited systems in the last 24h.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PopularSystem {
    pub system_address: i64,
    pub name: String,
    pub hits: i64,
}

/// GET /api/v1/stations/popular — most-updated stations in the last 24h.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct PopularStation {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub name: String,
    pub station_type: Option<String>,
    pub hits: i64,
}

/// GET /api/v1/factions/top — factions present in the most systems.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct FactionRank {
    pub name: String,
    pub allegiance: Option<String>,
    pub system_count: i64,
}

/// GET /api/v1/outfitting/modules — distinct outfitting modules available across
/// markets (the picker list for the Outfitting tab). `name` is the game symbol.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct OutfittingModuleInfo {
    pub name: String,
    pub category: Option<String>,
    pub market_count: i64,
}

/// GET /api/v1/nearest-outfitting — a station selling a given module, with its
/// distance from the reference system. Ordered nearest-first by the endpoint.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearestModuleResult {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    pub distance_ly: f32,
    pub module_name: String,
    pub category: Option<String>,
    pub cost: i64,
    /// Set when the module is ship-specific (otherwise applies to any ship).
    pub ship: Option<String>,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
}

/// GET /api/v1/ingest-stats — cumulative ingestion counters since server start,
/// for quickly checking feed health (received vs dispatched/skipped/rejected/errors).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct IngestStats {
    pub eddn_received: u64,
    pub eddn_dispatched: u64,
    /// EDDN messages skipped before processing (schema not handled / unhandled event type).
    pub eddn_skipped: u64,
    /// Handled EDDN events dropped by validation.
    pub eddn_rejected: u64,
    pub eddn_errors: u64,
    pub client_received: u64,
    pub client_dispatched: u64,
    pub client_skipped: u64,
    pub client_rejected: u64,
    /// Client uploads refused by the per-IP rate limiter.
    pub client_rate_limited: u64,
    pub client_errors: u64,
}

/// GET /api/v1/request-stats — one aggregate row per (method, route, hashed IP).
/// `ip_hash` is a salted HMAC pseudonym (same as journal_events.uploader_ip_hash),
/// never a raw IP. Operational telemetry; keep internal.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ApiRequestStat {
    pub method: String,
    pub endpoint: String,
    pub ip_hash: String,
    pub hits: i64,
    pub first_seen: Option<DateTime<Utc>>,
    pub last_seen: Option<DateTime<Utc>>,
}

/// GET /api/v1/commodities — one row per commodity, aggregated galaxy-wide from
/// `commodity_listening` (refreshed in the 15-min category-stats cache). The set
/// is small (~350 commodities), so it's returned whole and filtered client-side.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CommodityStat {
    pub name: String,
    /// Number of markets currently listing the commodity (the "most traded" rank).
    pub market_count: i64,
    pub total_stock: i64,
    pub total_demand: i64,
    /// Galactic reference (mean) price — representative; averaged across markets.
    pub mean_price: i32,
    /// Cheapest buy price across markets that have it in stock (0 if none).
    /// Fleet carriers and zero-bracket listings are excluded — their prices are
    /// player-set or not really tradeable, and would otherwise dominate the
    /// galaxy-wide extreme. Comes from the same row as `best_buy_*`.
    pub min_buy_price: i32,
    /// Highest sell price across markets that demand it (0 if none), filtered the
    /// same way as `min_buy_price` and taken from the same row as `best_sell_*`.
    pub max_sell_price: i32,
    /// The market offering `min_buy_price`: its station/system, and the supply there.
    pub best_buy_market_id: Option<i64>,
    pub best_buy_station: Option<String>,
    pub best_buy_system: Option<String>,
    pub best_buy_stock: i32,
    /// The market offering `max_sell_price`: its station/system, and the demand there.
    pub best_sell_market_id: Option<i64>,
    pub best_sell_station: Option<String>,
    pub best_sell_system: Option<String>,
    pub best_sell_demand: i32,
}

/// One market's listing for a single commodity (GET /api/v1/commodities/listings).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CommodityMarketListing {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    pub buy_price: i32,
    pub sell_price: i32,
    pub stock: i32,
    pub demand: i32,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
    pub updated_at: Option<DateTime<Utc>>,
}

/// GET /api/v1/commodities/listings?name= — the best places to buy (cheapest) and
/// sell (dearest) one commodity, galaxy-wide.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CommodityListingsResponse {
    pub buys: Vec<CommodityMarketListing>,
    pub sells: Vec<CommodityMarketListing>,
}

/// GET /api/v1/commodity-near — where to buy or sell one commodity near a system,
/// within a radius, with pad, data-age and carrier filters.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CommodityNearResponse {
    /// False when the reference system is not in the database: the page says so
    /// instead of showing an empty list as if nothing were near.
    pub reference_found: bool,
    pub rows: Vec<CommodityNearRow>,
}

/// One market in a [`CommodityNearResponse`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CommodityNearRow {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    pub distance_ly: f32,
    pub buy_price: i32,
    pub sell_price: i32,
    pub stock: i32,
    pub demand: i32,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
    pub updated_at: DateTime<Utc>,
}

/// GET /api/v1/ships — one ship type the shipyards list, for the ship picker.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ShipInfo {
    /// The ship's code in lower case (`anaconda`, `type9_military`).
    pub name: String,
    /// Shipyards that listed it in the last 30 days.
    pub market_count: i64,
}

/// GET /api/v1/ship-near — shipyards selling one ship near a system.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ShipNearResponse {
    /// False when the reference system is not in the database.
    pub reference_found: bool,
    pub rows: Vec<ShipNearRow>,
}

/// One shipyard in a [`ShipNearResponse`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ShipNearRow {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    pub distance_ly: f32,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
    /// When the shipyard list was last seen.
    pub updated_at: DateTime<Utc>,
}

// ── Technology brokers ───────────────────────────────────────────────────────

/// GET /api/v1/nearest-tech-brokers — stations with a technology broker near a system,
/// nearest first.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct TechBrokerNearResponse {
    /// False when the reference system is not in the database.
    pub reference_found: bool,
    pub rows: Vec<TechBrokerRow>,
}

/// One station in a [`TechBrokerNearResponse`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct TechBrokerRow {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    /// The station's main economy code (`$economy_HighTech;`).
    pub economy: Option<String>,
    pub distance_ly: f32,
    /// How far the station is from the system's arrival star.
    pub dist_from_star_ls: Option<f32>,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
    /// The broker's type: confirmed by an event, or likely by the station's type and
    /// economy (see `known`); `None` when unknown.
    pub broker_type: Option<crate::tech_broker::BrokerType>,
    pub known: crate::tech_broker::BrokerTypeSource,
    /// When a commander's purchase there confirmed the type.
    pub confirmed_at: Option<DateTime<Utc>>,
    /// When the station was last seen (docked at, or its market or services reported).
    pub last_seen: DateTime<Utc>,
}

/// GET /api/v1/nearest-services — stations with one service (`station_service::SERVICES`)
/// near a system, nearest first.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ServiceNearResponse {
    /// False when the reference system is not in the database.
    pub reference_found: bool,
    pub rows: Vec<ServiceRow>,
}

/// One station in a [`ServiceNearResponse`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ServiceRow {
    pub market_id: i64,
    pub system_address: i64,
    pub system_name: String,
    pub station_name: String,
    pub station_type: Option<String>,
    /// The station's main economy code (`$economy_Industrial;`).
    pub economy: Option<String>,
    pub distance_ly: f32,
    /// How far the station is from the system's arrival star.
    pub dist_from_star_ls: Option<f32>,
    pub has_large_pad: bool,
    pub has_medium_pad: bool,
    /// For a service with kinds (material trader, technology broker): the station's kind
    /// (`encoded`, `guardian`), confirmed or likely (see `known`); `None` when unknown or
    /// when the service has no kinds.
    #[serde(default)]
    pub kind: Option<String>,
    /// How `kind` is known; `None` for a service without kinds.
    #[serde(default)]
    pub known: Option<crate::station_service::TypeSource>,
    /// When a commander's event there confirmed the kind.
    #[serde(default)]
    pub confirmed_at: Option<DateTime<Utc>>,
    /// When the station was last seen (docked at, or its market or services reported).
    pub last_seen: DateTime<Utc>,
}

// ── Galaxy map ───────────────────────────────────────────────────────────────

/// GET /api/v1/galaxy/density — every known system counted into cubic cells of
/// `cell_ly` light years, for drawing the shape of the charted galaxy without
/// shipping millions of points. Only non-empty cells are listed.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct GalaxyDensity {
    /// Edge length of one cell in light years.
    pub cell_ly: f32,
    /// `[ix, iy, iz, systems]`: the cell spans `ix * cell_ly .. (ix + 1) * cell_ly` on x
    /// (likewise y and z) and holds `systems` known systems. Arrays rather than objects
    /// keep the ~80k cells to about a megabyte of JSON.
    pub cells: Vec<[i32; 4]>,
    /// Number of known systems over all cells.
    pub total_systems: i64,
}

/// GET /api/v1/galaxy/systems?x=&y=&z=&radius=&limit= — known systems within
/// `radius` ly of a point, nearest first.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GalaxySystem {
    pub system_address: i64,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// 0 when unpopulated or unknown.
    pub population: i64,
}

/// GET /api/v1/galaxy/sample?x=&y=&z=&radius=&limit= — an even sample of the known
/// systems within `radius` ly of a point, for the middle zoom range where there are too
/// many systems to send them all. The same systems are picked on every call (by a hash of
/// the address), so the sample doesn't flicker as the region moves.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct GalaxySample {
    /// Known systems in the sphere; each point stands for `total / points.len()` of them.
    pub total: i64,
    /// `[x, y, z, populated]`, populated being 1 or 0.
    pub points: Vec<[f32; 4]>,
}

/// GET /api/v1/nearest/stars?star_type=&reference_system=|system_address=|x=&y=&z= — the
/// known stars of the given types nearest to a point, nearest first.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearestStars {
    /// The point searched from.
    pub reference: NearestReference,
    /// The star types searched (groups resolved), as the journal and the database name them.
    pub star_types: Vec<String>,
    /// Stars of these types EDCAS knows at all, before the other filters. Coverage is
    /// sparse (only scanned stars are known): this tells how thin the search was. 0 for a
    /// short while after a server start, until the type counts are first computed.
    pub known_total: i64,
    pub results: Vec<NearestStar>,
}

/// The point a nearest-stars search measured from.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearestReference {
    /// Set when the reference was a system (by name or address).
    pub system_address: Option<i64>,
    pub name: Option<String>,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// One star found by a nearest-stars search.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearestStar {
    pub system_address: i64,
    pub system_name: String,
    /// The star's body id in its system.
    pub star_id: i32,
    pub star_name: String,
    /// As the journal names it: `M`, `N`, `CN`, `M_RedGiant`, ...
    pub star_type: String,
    /// Luminosity class (`V`, `Va`, `III`, ...): the star's size, see [`STAR_SIZES`].
    pub luminosity: Option<String>,
    /// Solar masses.
    pub stellar_mass: Option<f32>,
    /// Metres, as the journal gives it. Absent from servers before 0.9.16.
    #[serde(default)]
    pub radius: Option<f32>,
    /// Kelvin.
    pub surface_temperature: Option<f32>,
    /// Million years.
    pub age_my: Option<i32>,
    /// The system's arrival star, judged by name (`<system>` or `<system> A`). Measured
    /// against 231,884 raw scans: finds 99.76 % of arrival stars, wrong for 0.14 %.
    pub main_star: bool,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub distance_ly: f32,
    /// When the scan this row was last written from was made.
    pub scanned_at: DateTime<Utc>,
}

/// GET /api/v1/nearest/stars/types — what `star_type` accepts, for pickers.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct StarTypeCatalog {
    /// Group names and the star types each stands for.
    pub groups: Vec<StarTypeGroup>,
    /// Every star type present in the data with its count, most first. Empty for a short
    /// while after a server start, until the counts are first computed.
    pub types: Vec<CountEntry>,
    /// Stars of each size ([`STAR_SIZES`], by key) in the data, in that table's order. Empty
    /// until the counts are first computed, and from servers before 0.9.16.
    #[serde(default)]
    pub sizes: Vec<CountEntry>,
    pub computed_at: Option<DateTime<Utc>>,
}

/// A star's size, by the Morgan–Keenan luminosity classes the journal gives every star
/// (`Luminosity` in a star's Scan): the `size` filter of `GET /api/v1/nearest/stars`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarSize {
    /// The `size` token.
    pub key: &'static str,
    /// What the pickers show.
    pub label: &'static str,
    /// The luminosity classes it stands for, as the journal writes them.
    pub classes: &'static [&'static str],
}

/// The sizes, largest first: an ordinal scale, so the pickers keep this order. The class
/// is Elite's own label and does not always follow the radius: of 9.4 M stars in the
/// database (2026-11-23) the median radius was 389 – 497 R☉ for Ia0, 41 – 53 R☉ for the
/// other supergiant classes of the `*SuperGiant` types, 10 – 52 R☉ for giants (III), 1 – 3
/// R☉ for subgiants and 0.25 – 2 R☉ on the main sequence; but Elite gives every
/// Wolf-Rayet star class I (6.5 R☉) and 11,471 `M_RedGiant` stars class IVb (0.5 R☉).
/// Class VII is every stellar remnant: white dwarfs, neutron stars and black holes.
pub const STAR_SIZES: &[StarSize] = &[
    StarSize { key: "hypergiant", label: "Hypergiant", classes: &["Ia0"] },
    StarSize { key: "supergiant", label: "Supergiant", classes: &["I", "Ia", "Iab", "Ib"] },
    StarSize { key: "bright_giant", label: "Bright giant", classes: &["II", "IIa", "IIab", "IIb"] },
    StarSize { key: "giant", label: "Giant", classes: &["III", "IIIa", "IIIab", "IIIb"] },
    StarSize { key: "subgiant", label: "Subgiant", classes: &["IV", "IVa", "IVab", "IVb"] },
    StarSize { key: "main_sequence", label: "Main sequence", classes: &["V", "Va", "Vab", "Vb", "Vz"] },
    StarSize { key: "subdwarf", label: "Subdwarf", classes: &["VI"] },
    StarSize { key: "remnant", label: "Stellar remnant", classes: &["VII"] },
];

/// The size a `size` token names (case-insensitive).
pub fn star_size(key: &str) -> Option<&'static StarSize> {
    STAR_SIZES.iter().find(|s| s.key.eq_ignore_ascii_case(key.trim()))
}

/// The size a luminosity class belongs to.
pub fn size_of_class(class: &str) -> Option<&'static StarSize> {
    STAR_SIZES.iter().find(|s| s.classes.contains(&class))
}

/// A named group of star types (`scoopable`, `white_dwarf`, ...).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StarTypeGroup {
    pub name: String,
    pub types: Vec<String>,
}

/// GET /api/v1/nearest/bodies?planet_class=&reference_system=|system_address=|x=&y=&z= —
/// the known planets (optionally of given classes and matching filters) nearest to a
/// point, nearest first.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearestBodies {
    /// The point searched from.
    pub reference: NearestReference,
    /// The planet classes searched (groups resolved), as the journal names them; empty
    /// when the search took any planet.
    pub planet_classes: Vec<String>,
    /// Planets of these classes (of any class when `planet_classes` is empty) EDCAS knows
    /// at all, before the other filters. 0 for a short while after a server start, until
    /// the class counts are first computed.
    pub known_total: i64,
    pub results: Vec<NearestBody>,
}

/// One planet found by a nearest-bodies search.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct NearestBody {
    pub system_address: i64,
    pub system_name: String,
    /// The body's id in its system.
    pub body_id: i32,
    pub body_name: String,
    /// As the journal names it: `Earthlike body`, `High metal content body`, ...
    pub planet_class: String,
    pub landable: bool,
    /// `Terraformable`, `Terraforming`, `Terraformed`; `None` when not terraformable.
    pub terraform_state: Option<String>,
    /// The journal's description, e.g. `thin sulphur dioxide atmosphere`.
    pub atmosphere: Option<String>,
    /// `None`, `CarbonDioxide`, `Ammonia`, ...
    pub atmosphere_type: Option<String>,
    pub volcanism: Option<String>,
    /// Surface gravity in g.
    pub gravity_g: Option<f32>,
    /// Surface pressure in atmospheres.
    pub pressure_atm: Option<f32>,
    /// Kelvin.
    pub surface_temperature: Option<f32>,
    /// Light seconds from the system's arrival star.
    pub distance_from_arrival_ls: Option<f32>,
    /// Earth masses.
    pub mass_em: Option<f32>,
    /// The classes of the body's rings (`icy`, `rocky`, `metal_rich`, `metallic`),
    /// distinct and sorted; empty without rings.
    pub ring_classes: Vec<String>,
    /// Biological / geological signals reported for the body (the larger of the FSS and
    /// the surface-scan count), 0 when none were reported.
    pub bio_signals: i32,
    pub geo_signals: i32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub distance_ly: f32,
    /// When the scan this row was last written from was made.
    pub scanned_at: DateTime<Utc>,
}

/// GET /api/v1/nearest/bodies/classes — what `planet_class` and `atmosphere_type`
/// accept, for pickers.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct BodyClassCatalog {
    /// Group and short names and the planet classes each stands for.
    pub groups: Vec<BodyClassGroup>,
    /// Every planet class present in the data with its count, most first. Empty for a
    /// short while after a server start, until the counts are first computed.
    pub classes: Vec<CountEntry>,
    /// Every atmosphere type of the planets with its count, most first.
    pub atmosphere_types: Vec<CountEntry>,
    pub computed_at: Option<DateTime<Utc>>,
}

/// A named group of planet classes (`terrestrial`, `gas_giant`, `elw`, ...).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct BodyClassGroup {
    pub name: String,
    pub classes: Vec<String>,
}

/// GET /api/v1/codex — every codex entry commanders logged, with how often and where.
/// Served from a cache refreshed every few hours.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct CodexResponse {
    pub entries: Vec<CodexEntryStat>,
    pub cached_at: Option<DateTime<Utc>>,
}

/// GET /api/v1/codex/entry/<key> — every system where commanders logged one codex
/// entry. Served from the codex cache.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct CodexEntryResponse {
    /// The entry's statistics, `None` when no one logged it.
    pub entry: Option<CodexEntryStat>,
    pub systems: Vec<CodexEntrySystem>,
    pub cached_at: Option<DateTime<Utc>>,
}

/// A system where a codex entry was logged.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CodexEntrySystem {
    pub system_address: i64,
    pub name: String,
    /// Galactic coordinates (ly), when a find carried them.
    pub coords: Option<[f32; 3]>,
    /// The bodies it was logged on or near (none for finds away from any body).
    pub bodies: Vec<CodexEntryBody>,
    pub finds: i64,
    pub first_seen: Option<DateTime<Utc>>,
    pub last_seen: Option<DateTime<Utc>>,
}

/// A body a codex entry was logged on or near.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CodexEntryBody {
    pub body_id: Option<i32>,
    /// Its name, or "Body 7" when no scan of it named it.
    pub name: String,
    /// Logged on its surface; otherwise in space near it.
    pub surface: bool,
    /// Where on the surface the first find was logged.
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// GET /api/v1/codex/guardian — every system with a Guardian site, beacon or surface
/// signal commanders reported. Served from a cache refreshed every few hours.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct GuardianResponse {
    pub systems: Vec<GuardianSystem>,
    pub cached_at: Option<DateTime<Utc>>,
}

/// A system with something of the Guardians in it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GuardianSystem {
    pub system_address: i64,
    pub name: String,
    /// Galactic coordinates (ly), when the system's position is known.
    pub coords: Option<[f32; 3]>,
    pub bodies: Vec<SiteBody>,
    /// A Guardian Beacon was found in the system.
    pub beacon: bool,
    /// Guardian codex entries logged here (`$Codex_Ent_Guardian_Terminal_Name;` …), with finds.
    pub codex: Vec<CountEntry>,
    /// The newest report of any of it.
    pub last_seen: Option<DateTime<Utc>>,
}

/// A body with Guardian or Thargoid signals or sites.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SiteBody {
    pub body_id: Option<i32>,
    pub name: String,
    /// Signals of the kind the list is about that the detailed surface scan counted on it.
    pub signals: Option<i32>,
    /// The sites commanders flew to on it.
    pub sites: Vec<SurfaceSite>,
}

/// One site on a body.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SurfaceSite {
    /// The settlement's symbol without its index: `$Ancient` (Guardian ruins),
    /// `$Ancient_Small_005` (a Guardian structure — see [`crate::codex::guardian`]) or
    /// `$Settlement_Unflattened_TGMegaBarnacle` (see [`crate::codex::thargoid`]).
    pub kind: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// GET /api/v1/codex/thargoid — every system with Thargoids in it: a war state, surface
/// signals, barnacle or crash sites, Thargoid conflict zones, non-human signal sources
/// or Thargoid codex finds. Served from a cache refreshed every few hours.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct ThargoidResponse {
    pub systems: Vec<ThargoidSystem>,
    pub cached_at: Option<DateTime<Utc>>,
}

/// A system with something of the Thargoids in it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ThargoidSystem {
    pub system_address: i64,
    pub name: String,
    pub coords: Option<[f32; 3]>,
    /// The system's war, as the newest jump that reported one saw it (`None` when none did).
    pub war: Option<ThargoidWar>,
    pub bodies: Vec<SiteBody>,
    /// Thargoid conflict zones found, by intensity (`Low`, `Med`, `High`, `VeryHigh`).
    pub conflict_zones: Vec<CountEntry>,
    /// Non-human signal sources reported.
    pub nonhuman_signals: i64,
    /// Thargoid codex entries logged here, with finds.
    pub codex: Vec<CountEntry>,
    pub last_seen: Option<DateTime<Utc>>,
}

/// The Thargoid war in a system, from the journal's `ThargoidWar` block.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ThargoidWar {
    /// `Thargoid_Controlled`, `Thargoid_Stronghold`, `Thargoid_Harvest`, `Thargoid_Probing`
    /// or `Thargoid_Recovery`.
    pub state: String,
    /// Share of the way to the next state (0..1).
    pub progress: f64,
    pub next_success: Option<String>,
    pub next_failure: Option<String>,
    pub remaining_ports: Option<i64>,
    pub success_reached: bool,
    pub reported_at: Option<DateTime<Utc>>,
    /// Newer reports of the system carry no war: this one is history.
    #[serde(default)]
    pub over: bool,
}

/// One codex entry (a species' colour variant, a geological feature, a Thargoid or
/// Guardian site…), as the journal names it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct CodexEntryStat {
    /// Codex symbol, e.g. `$Codex_Ent_Stratum_07_K_Name;`.
    pub name: String,
    /// e.g. `$Codex_Category_Biology;`.
    pub category: String,
    /// e.g. `$Codex_SubCategory_Organic_Structures;`.
    pub subcategory: String,
    /// Codex entries logged (each commander logs a find once per region).
    pub finds: i64,
    pub systems: i64,
    pub first_seen: Option<DateTime<Utc>>,
    pub last_seen: Option<DateTime<Utc>>,
    /// Finds per galactic region (`$Codex_RegionName_18;`), most first.
    pub regions: Vec<CountEntry>,
}

#[cfg(test)]
mod star_size_tests {
    use super::*;

    /// Every luminosity class in the database (2026-11-23) has exactly one size; the
    /// stray `O` (8 stars, a type, not a class) has none.
    #[test]
    fn every_class_seen_has_one_size() {
        let seen = [
            "Va", "V", "Vab", "VI", "VII", "Vb", "Vz", "IVb", "I", "IIIb", "III", "IVa", "IVab", "IV", "IIIab", "IIab",
            "Iab", "Ib", "IIIa", "Ia0", "II", "IIa", "Ia", "IIb",
        ];
        for class in seen {
            let n = STAR_SIZES.iter().filter(|s| s.classes.contains(&class)).count();
            assert_eq!(n, 1, "{class}");
        }
        assert!(size_of_class("O").is_none());
        assert_eq!(size_of_class("IIIab").unwrap().key, "giant");
    }

    #[test]
    fn sizes_are_found_by_key_in_any_case() {
        assert_eq!(star_size(" Bright_Giant").unwrap().label, "Bright giant");
        assert!(star_size("dwarf").is_none());
    }
}
