//! Technology brokers: which kind of broker a station has, and what brokers sell.
//!
//! A station's services only say *that* it has a technology broker (`techBroker`), not which
//! one. The `TechnologyBroker` journal event says it for certain ([`BrokerType`]); without one,
//! [`likely_broker_type`] guesses from the station's type and economy, after the stations
//! whose broker commanders' events confirmed (2026-12-17: 94 stations).
//!
//! What brokers sell comes from `data/tech_broker.json`, which `scripts/tech-broker/build.py`
//! derives from the purchases commanders shared: only items someone bought, only prices
//! someone paid ([`catalogue`]).

use std::fmt;
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::names;

/// A broker's type as the journal's `BrokerType` names it, in lower case. `human` and
/// `guardian` are the common ones; types this code does not know (`salvation`, `sirius`,
/// `rescue`, `torvalmining`, …) are kept as they came.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BrokerType {
    Human,
    Guardian,
    Other(String),
}

impl BrokerType {
    /// Any spelling: `Human`, `human` and ` HUMAN ` are one type.
    pub fn parse(s: &str) -> BrokerType {
        let s = s.trim().to_lowercase();
        match s.as_str() {
            "human" => BrokerType::Human,
            "guardian" => BrokerType::Guardian,
            _ => BrokerType::Other(s),
        }
    }

    /// The journal's code, lower case.
    pub fn code(&self) -> &str {
        match self {
            BrokerType::Human => "human",
            BrokerType::Guardian => "guardian",
            BrokerType::Other(s) => s,
        }
    }

    /// The name a player reads: "Human", "Guardian", "Sirius", "Torval Mining".
    pub fn label(&self) -> String {
        match self.code() {
            "torvalmining" => "Torval Mining".into(),
            code => names::tidy(code),
        }
    }
}

impl fmt::Display for BrokerType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl Serialize for BrokerType {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for BrokerType {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(BrokerType::parse(&String::deserialize(d)?))
    }
}

/// How a station's broker type is known: the services search's [`TypeSource`].
///
/// [`TypeSource`]: crate::station_service::TypeSource
pub use crate::station_service::TypeSource as BrokerTypeSource;

/// One rule of [`likely_broker_type`]: stations of these types with one of these economies
/// (any economy for `None`) likely have this broker (`None`: no guess).
#[derive(Debug, Clone, Copy)]
pub struct LikelyRule {
    pub station_types: &'static [&'static str],
    pub economies: Option<&'static [&'static str]>,
    pub broker: Option<&'static str>,
}

/// The rules, first match wins. From the brokers confirmed by events (distinct stations,
/// 2026-12-17): Guardian brokers sat at High Tech Coriolis (30) and Orbis (1) stations; human
/// ones at Industrial and Refinery Coriolis, Ocellus and Orbis stations (28), Bernal (3) and
/// Dodec stations of any economy but High Tech (14). No event came from a High Tech Dodec, a
/// surface station or anything else: those stay unknown. Special brokers (Salvation, Sirius,
/// rescue and mining megaships) only ever come from an event.
///
/// The server turns these same rules into SQL, so the client and the server never disagree.
pub const LIKELY_RULES: &[LikelyRule] = &[
    LikelyRule { station_types: &["Coriolis", "Orbis", "Ocellus"], economies: Some(&["HighTech"]), broker: Some("guardian") },
    LikelyRule { station_types: &["Coriolis", "Orbis", "Ocellus"], economies: Some(&["Industrial", "Refinery"]), broker: Some("human") },
    LikelyRule { station_types: &["Dodec"], economies: Some(&["HighTech"]), broker: None },
    LikelyRule { station_types: &["Bernal", "Dodec"], economies: None, broker: Some("human") },
];

/// An economy code without the journal's wrapping, lower case: `$economy_HighTech;` and
/// `HighTech` both read `hightech`.
pub fn economy_key(economy: &str) -> String {
    let e = economy.trim().to_lowercase();
    let e = e.strip_prefix('$').unwrap_or(&e).trim_end_matches(';');
    e.strip_prefix("economy_").unwrap_or(e).to_string()
}

/// The broker a station likely has, from its type (`Coriolis`, `Dodec`, …) and its main
/// economy (`$economy_HighTech;` or `HighTech`), by [`LIKELY_RULES`]. `None` when nothing
/// can be told.
pub fn likely_broker_type(station_type: &str, economy: &str) -> Option<BrokerType> {
    let station_type = station_type.trim();
    let economy = economy_key(economy);
    LIKELY_RULES
        .iter()
        .find(|r| {
            r.station_types.iter().any(|t| t.eq_ignore_ascii_case(station_type))
                && r.economies.is_none_or(|es| es.iter().any(|e| e.eq_ignore_ascii_case(&economy)))
        })
        .and_then(|r| r.broker.map(BrokerType::parse))
}

// ── The catalogue ──────────────────────────────────────────────────────────────────────

const DATA: &str = include_str!("../data/tech_broker.json");

#[derive(Debug, Deserialize)]
struct CatalogueFile {
    items: Vec<BrokerItem>,
}

/// Something a broker sells: one module, or a bundle of every size of one (the Guardian
/// reinforcement packages unlock sizes 1 to 5 at once).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BrokerItem {
    /// The module's symbol, or the bundle's module type (`int_guardianfsdbooster`).
    pub key: String,
    /// Every price it was bought for, the newest first.
    pub prices: Vec<BrokerPrice>,
    /// How commanders' Loadouts showed it fitted pre-engineered (an Engineering block that
    /// names no engineer), the most seen first; empty without such evidence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pre_engineered: Vec<PreEngineering>,
}

/// A pre-engineered modification seen on fitted modules.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PreEngineering {
    /// The journal's blueprint (`FSD_LongRange`).
    pub blueprint: String,
    pub level: u32,
    /// How many Loadouts carried it.
    pub loadouts: u32,
}

impl PreEngineering {
    /// "Long Range grade 5" for `FSD_LongRange`, level 5.
    pub fn label(&self) -> String {
        let name = self.blueprint.split_once('_').map_or(self.blueprint.as_str(), |(_, n)| n);
        format!("{} grade {}", names::tidy(name), self.level)
    }
}

/// One price an item was bought for.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BrokerPrice {
    /// What the purchase unlocked (one module, or every module of a bundle).
    pub unlocks: Vec<String>,
    /// The broker types that asked this price.
    pub broker_types: Vec<BrokerType>,
    /// How many purchases paid it.
    pub purchases: u32,
    /// The first and last day it was paid (`2024-12-21`).
    pub first_seen: String,
    pub last_seen: String,
    pub commodities: Vec<BrokerIngredient>,
    pub materials: Vec<BrokerIngredient>,
}

/// A commodity or material of a price, lower case as the journal lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BrokerIngredient {
    pub name: String,
    pub count: u32,
    /// Materials only: `Raw`, `Manufactured` or `Encoded`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

impl BrokerIngredient {
    /// Its name as the game shows it: a commodity's or a material's.
    pub fn display_name(&self) -> String {
        if self.category.is_some() {
            names::material(&self.name)
        } else {
            names::commodity(&self.name)
        }
    }
}

/// Every item commanders bought from a broker, frame shift drives first, then by name.
pub fn catalogue() -> &'static [BrokerItem] {
    static PARSED: OnceLock<Vec<BrokerItem>> = OnceLock::new();
    PARSED.get_or_init(|| {
        let file: CatalogueFile = serde_json::from_str(DATA).expect("data/tech_broker.json is valid");
        let mut items: Vec<BrokerItem> = file.items.into_iter().filter(|i| !i.prices.is_empty()).collect();
        items.sort_by_cached_key(|i| (!i.is_frame_shift_drive(), i.name().to_lowercase()));
        items
    })
}

/// The item with this key (a module symbol or a bundle's type, any case).
pub fn find_item(key: &str) -> Option<&'static BrokerItem> {
    catalogue().iter().find(|i| i.key.eq_ignore_ascii_case(key.trim()))
}

impl BrokerItem {
    /// The newest price paid.
    pub fn price(&self) -> &BrokerPrice {
        &self.prices[0]
    }

    /// Whether it is a frame shift drive (the SCO ones and the older pre-engineered one).
    pub fn is_frame_shift_drive(&self) -> bool {
        names::module_type(&self.key) == "int_hyperdrive_overcharge" || names::module_type(&self.key) == "int_hyperdrive"
    }

    /// Whether one purchase unlocks several modules.
    pub fn is_bundle(&self) -> bool {
        self.price().unlocks.len() > 1
    }

    /// Whether commanders' Loadouts showed it pre-engineered (see [`BrokerItem::pre_engineered`]).
    pub fn is_pre_engineered(&self) -> bool {
        !self.pre_engineered.is_empty()
    }

    /// Its name as a player reads it: "Frame Shift Drive (SCO) 5A, pre-engineered" (the
    /// shop sells a plain one of the same name), "Guardian FSD Booster, sizes 1–6".
    pub fn name(&self) -> String {
        if !self.is_bundle() {
            let name = names::module(&self.key);
            return if self.is_pre_engineered() { format!("{name}, pre-engineered") } else { name };
        }
        let sizes: Vec<u32> = self.price().unlocks.iter().filter_map(|u| size_of(u)).collect();
        let base = names::module(&self.key);
        match (sizes.iter().min(), sizes.iter().max()) {
            (Some(lo), Some(hi)) if lo < hi => format!("{base}, sizes {lo}–{hi}"),
            _ => format!("{base}, {} modules", self.price().unlocks.len()),
        }
    }

    /// The broker types any price came from, sorted.
    pub fn broker_types(&self) -> Vec<BrokerType> {
        let mut t: Vec<BrokerType> = self.prices.iter().flat_map(|p| p.broker_types.iter().cloned()).collect();
        t.sort();
        t.dedup();
        t
    }

    /// The lower-case words a search matches: its name, the module's search text and the key.
    pub fn search_text(&self) -> String {
        format!("{} {}", self.name(), names::module_search_text(&self.key)).to_lowercase()
    }
}

/// `int_guardianfsdbooster_size3` → 3.
fn size_of(symbol: &str) -> Option<u32> {
    symbol.split('_').find_map(|p| p.strip_prefix("size")?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broker_types_keep_what_they_do_not_know() {
        assert_eq!(BrokerType::parse("Human"), BrokerType::Human);
        assert_eq!(BrokerType::parse(" guardian "), BrokerType::Guardian);
        assert_eq!(BrokerType::parse("Sirius"), BrokerType::Other("sirius".into()));
        assert_eq!(BrokerType::parse("torvalmining").label(), "Torval Mining");
        assert_eq!(BrokerType::parse("salvation").label(), "Salvation");
        let json = serde_json::to_string(&vec![BrokerType::Human, BrokerType::parse("rescue")]).unwrap();
        assert_eq!(json, r#"["human","rescue"]"#);
        let back: Vec<BrokerType> = serde_json::from_str(r#"["Guardian","sirius"]"#).unwrap();
        assert_eq!(back, vec![BrokerType::Guardian, BrokerType::Other("sirius".into())]);
    }

    #[test]
    fn the_type_rule_follows_the_confirmed_stations() {
        let g = Some(BrokerType::Guardian);
        let h = Some(BrokerType::Human);
        // High Tech Coriolis, Orbis, Ocellus: Guardian.
        assert_eq!(likely_broker_type("Coriolis", "$economy_HighTech;"), g);
        assert_eq!(likely_broker_type("Orbis", "HighTech"), g);
        assert_eq!(likely_broker_type("Ocellus", "$economy_hightech;"), g);
        // Industrial or Refinery Coriolis, Orbis, Ocellus: human.
        assert_eq!(likely_broker_type("Coriolis", "$economy_Industrial;"), h);
        assert_eq!(likely_broker_type("Coriolis", "$economy_Refinery;"), h);
        assert_eq!(likely_broker_type("Orbis", "Industrial"), h);
        assert_eq!(likely_broker_type("Ocellus", "$economy_Refinery;"), h);
        // Other economies of those three: no guess.
        assert_eq!(likely_broker_type("Coriolis", "$economy_Agri;"), None);
        assert_eq!(likely_broker_type("Orbis", "$economy_Tourism;"), None);
        // Bernal and Dodec: human, but a High Tech Dodec is unknown.
        assert_eq!(likely_broker_type("Bernal", "$economy_Industrial;"), h);
        assert_eq!(likely_broker_type("Dodec", "$economy_Agri;"), h);
        assert_eq!(likely_broker_type("Dodec", "$economy_Extraction;"), h);
        assert_eq!(likely_broker_type("Dodec", "$economy_Military;"), h);
        assert_eq!(likely_broker_type("Dodec", "$economy_HighTech;"), None);
        // Everything else: unknown.
        assert_eq!(likely_broker_type("SurfaceStation", "$economy_HighTech;"), None);
        assert_eq!(likely_broker_type("Outpost", "$economy_Industrial;"), None);
        assert_eq!(likely_broker_type("MegaShip", "$economy_HighTech;"), None);
        assert_eq!(likely_broker_type("", ""), None);
        // Special types never come from the rule.
        for r in LIKELY_RULES {
            assert!(matches!(r.broker, None | Some("human") | Some("guardian")));
        }
    }

    #[test]
    fn economy_keys_drop_the_wrapping() {
        assert_eq!(economy_key("$economy_HighTech;"), "hightech");
        assert_eq!(economy_key("Refinery"), "refinery");
    }

    #[test]
    fn the_catalogue_loads_with_frame_shift_drives_first() {
        let items = catalogue();
        assert!(items.len() > 10);
        assert!(items[0].is_frame_shift_drive());
        let first_other = items.iter().position(|i| !i.is_frame_shift_drive()).unwrap();
        assert!(items[first_other..].iter().all(|i| !i.is_frame_shift_drive()));
        for i in items {
            assert!(!i.prices.is_empty());
            assert!(!i.broker_types().is_empty(), "{} has no broker type", i.key);
        }
    }

    #[test]
    fn the_sco_drive_costs_a_titan_drive_component() {
        let sco = find_item("int_hyperdrive_overcharge_size5_class5").expect("the size 5 SCO drive was bought");
        assert_eq!(sco.broker_types(), vec![BrokerType::Human]);
        let p = sco.price();
        assert_eq!(p.commodities, vec![BrokerIngredient { name: "thargoidtitandrivecomponent".into(), count: 1, category: None }]);
        let tellurium = p.materials.iter().find(|m| m.name == "tellurium").unwrap();
        assert_eq!(tellurium.count, 24);
        assert_eq!(tellurium.category.as_deref(), Some("Raw"));
        assert_eq!(p.commodities[0].display_name(), "Titan Drive Component");
        // Never bought, so not listed: no invented prices.
        assert!(find_item("int_hyperdrive_overcharge_size3_class5").is_none());
    }

    #[test]
    fn broker_drives_read_as_pre_engineered_only_with_evidence() {
        let sco = find_item("int_hyperdrive_overcharge_size5_class5").unwrap();
        assert!(sco.is_pre_engineered());
        assert_eq!(sco.name(), "Frame Shift Drive (SCO) 5A, pre-engineered");
        assert_eq!(sco.pre_engineered[0].label(), "Long Range grade 5");
        assert!(sco.search_text().contains("pre-engineered"));
        for size in [2, 4, 6, 7] {
            assert!(find_item(&format!("int_hyperdrive_overcharge_size{size}_class5")).unwrap().is_pre_engineered());
        }
        // No Loadout showed the older 5A drive pre-engineered: it keeps the plain name.
        let old = find_item("int_hyperdrive_size5_class5").unwrap();
        assert!(!old.is_pre_engineered());
        assert_eq!(old.name(), "Frame Shift Drive 5A");
    }

    #[test]
    fn bundles_name_their_sizes() {
        let b = catalogue().iter().find(|i| i.key == "int_guardianfsdbooster").expect("the FSD booster bundle");
        assert!(b.is_bundle());
        assert!(b.name().contains("sizes 1–"), "{}", b.name());
    }
}
