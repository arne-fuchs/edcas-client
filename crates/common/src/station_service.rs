//! The station services a player searches for ("where is the nearest Interstellar
//! Factors?"), by the names the game shows, and how the search tells their kinds apart.
//!
//! The journal's `StationServices` lists codes (`facilitator`, `materialtrader`, …); most
//! arrive in lower case, a few hundred stations reported them capitalised
//! (`SearchAndRescue`), so each service names every spelling it was seen in.
//!
//! Left out on purpose, as nobody searches for them: what every station has (`dock`,
//! `autodock`, `flightcontroller`, `stationoperations`, `stationMenu`, `contacts`,
//! `missions`, `missionsgenerated`, `commodities`, `engineer`, `socialspace`, `livery`,
//! `shop`), what only fleet carriers or colonisation use (`carriermanagement`,
//! `carrierfuel`, `carriervendor`, `registeringcolonisation`, `colonisationcontribution`),
//! `powerplay` (a player's own power shows its stations) and the codes whose menu entry
//! could not be named for certain (`tuning`, `refinery`, `squadronBank`, `modulepacks`,
//! `UnderworldContact`, `ondockmission`).

use serde::{Deserialize, Serialize};

/// A service whose stations differ in kind: which kind a station has comes from an event
/// there (confirmed) or from a rule (likely).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kinds {
    /// Raw, manufactured or encoded ([`crate::material_trader`]).
    MaterialTrader,
    /// Human, Guardian, … ([`crate::tech_broker`]).
    TechBroker,
}

/// One searchable service.
#[derive(Debug, Clone, Copy)]
pub struct Service {
    /// The search's key, also in web addresses: `material-trader`.
    pub key: &'static str,
    /// The name the game shows.
    pub name: &'static str,
    /// Every spelling of its `StationServices` code seen in the database.
    pub codes: &'static [&'static str],
    pub kinds: Option<Kinds>,
}

impl Service {
    /// The kinds a picker offers, `(code, label)`; empty for a service without kinds.
    pub fn kind_choices(&self) -> Vec<(String, String)> {
        match self.kinds {
            Some(Kinds::MaterialTrader) => crate::material_trader::TraderType::all()
                .iter()
                .map(|t| (t.code().to_string(), t.label()))
                .collect(),
            Some(Kinds::TechBroker) => ["human", "guardian"]
                .iter()
                .map(|c| (c.to_string(), crate::tech_broker::BrokerType::parse(c).label()))
                .collect(),
            None => Vec::new(),
        }
    }

    /// A kind's code as a player reads it: "Encoded", "Guardian".
    pub fn kind_label(&self, code: &str) -> String {
        match self.kinds {
            Some(Kinds::TechBroker) => crate::tech_broker::BrokerType::parse(code).label(),
            _ => crate::material_trader::TraderType::parse(code).label(),
        }
    }
}

/// The services the search offers, in the order a picker lists them: the ones engineering
/// and exploration need first.
pub const SERVICES: &[Service] = &[
    Service { key: "material-trader", name: "Material Trader", codes: &["materialtrader", "MaterialTrader"], kinds: Some(Kinds::MaterialTrader) },
    Service { key: "technology-broker", name: "Technology Broker", codes: &["techBroker", "TechBroker", "techbroker"], kinds: Some(Kinds::TechBroker) },
    Service { key: "interstellar-factors", name: "Interstellar Factors", codes: &["facilitator", "Facilitator"], kinds: None },
    Service { key: "black-market", name: "Black Market", codes: &["blackmarket", "BlackMarket"], kinds: None },
    Service { key: "universal-cartographics", name: "Universal Cartographics", codes: &["exploration", "Exploration"], kinds: None },
    Service { key: "vista-genomics", name: "Vista Genomics", codes: &["vistagenomics", "VistaGenomics"], kinds: None },
    Service { key: "search-and-rescue", name: "Search and Rescue", codes: &["searchrescue", "SearchAndRescue"], kinds: None },
    Service { key: "shipyard", name: "Shipyard", codes: &["shipyard", "Shipyard"], kinds: None },
    Service { key: "outfitting", name: "Outfitting", codes: &["outfitting", "Outfitting"], kinds: None },
    Service { key: "refuel", name: "Refuel", codes: &["refuel", "Refuel"], kinds: None },
    Service { key: "repair", name: "Repair", codes: &["repair", "Repair"], kinds: None },
    Service { key: "restock", name: "Restock", codes: &["rearm", "Rearm"], kinds: None },
    Service { key: "crew-lounge", name: "Crew Lounge", codes: &["crewlounge", "CrewLounge"], kinds: None },
    Service { key: "redemption-office", name: "Redemption Office", codes: &["voucherredemption", "VoucherRedemption"], kinds: None },
    Service { key: "pioneer-supplies", name: "Pioneer Supplies", codes: &["pioneersupplies", "PioneerSupplies"], kinds: None },
    Service { key: "apex-interstellar", name: "Apex Interstellar", codes: &["apexinterstellar", "ApexInterstellar"], kinds: None },
    Service { key: "frontline-solutions", name: "Frontline Solutions", codes: &["frontlinesolutions", "FrontlineSolutions"], kinds: None },
    Service { key: "bartender", name: "Bartender", codes: &["bartender", "Bartender"], kinds: None },
];

/// The service with this key (`material-trader`), its name or one of its codes, in any case.
pub fn find(s: &str) -> Option<&'static Service> {
    let s = s.trim();
    SERVICES.iter().find(|v| {
        v.key.eq_ignore_ascii_case(s) || v.name.eq_ignore_ascii_case(s) || v.codes.iter().any(|c| c.eq_ignore_ascii_case(s))
    })
}

/// How a station's kind of trader or broker is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TypeSource {
    /// A commander's event at this station named it (`MaterialTrade`, `TechnologyBroker`).
    Confirmed,
    /// A rule guesses it from the station's type and economy.
    Likely,
    /// Neither: nobody can tell yet.
    Unknown,
}

/// Station types on a planet's surface; every other type is in space. Fleet carriers are
/// never searched.
pub const SURFACE_STATION_TYPES: &[&str] = &[
    "CraterOutpost",
    "CraterPort",
    "SurfaceStation",
    "OnFootSettlement",
    "PlanetaryConstructionDepot",
    "DockablePlanetStation",
];

/// Whether a station of this type stands on a planet: `None` when the type is unknown.
pub fn on_surface(station_type: &str) -> Option<bool> {
    let t = station_type.trim();
    if t.is_empty() {
        return None;
    }
    Some(SURFACE_STATION_TYPES.iter().any(|s| s.eq_ignore_ascii_case(t)))
}

/// Where the station may stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Placement {
    #[default]
    Any,
    Space,
    Surface,
}

impl Placement {
    /// `space` / `surface`, anything else any.
    pub fn parse(s: &str) -> Placement {
        match s.trim().to_ascii_lowercase().as_str() {
            "space" | "orbital" => Placement::Space,
            "surface" | "planet" | "planetary" => Placement::Surface,
            _ => Placement::Any,
        }
    }

    /// The query value; empty for any.
    pub fn code(&self) -> &'static str {
        match self {
            Placement::Any => "",
            Placement::Space => "space",
            Placement::Surface => "surface",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn services_are_found_by_key_name_or_code() {
        assert_eq!(find("material-trader").unwrap().name, "Material Trader");
        assert_eq!(find("Interstellar Factors").unwrap().key, "interstellar-factors");
        assert_eq!(find("SearchAndRescue").unwrap().key, "search-and-rescue");
        assert_eq!(find("rearm").unwrap().name, "Restock");
        assert!(find("dock").is_none(), "left out on purpose");
        let mut keys: Vec<&str> = SERVICES.iter().map(|s| s.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), SERVICES.len(), "keys are unique");
    }

    #[test]
    fn kinds_and_placement() {
        let mt = find("materialtrader").unwrap();
        assert_eq!(mt.kind_choices().iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(), ["raw", "manufactured", "encoded"]);
        assert_eq!(mt.kind_label("encoded"), "Encoded");
        let tb = find("techbroker").unwrap();
        assert_eq!(tb.kind_label("guardian"), "Guardian");
        assert!(find("shipyard").unwrap().kind_choices().is_empty());
        assert_eq!(on_surface("CraterOutpost"), Some(true));
        assert_eq!(on_surface("Coriolis"), Some(false));
        assert_eq!(on_surface(""), None);
        assert_eq!(Placement::parse("Surface"), Placement::Surface);
        assert_eq!(Placement::parse(""), Placement::Any);
        assert_eq!(Placement::Space.code(), "space");
        assert_eq!(serde_json::to_string(&TypeSource::Likely).unwrap(), "\"likely\"");
    }
}
