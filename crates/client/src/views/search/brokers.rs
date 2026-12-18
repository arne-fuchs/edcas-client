//! The Brokers sub-tab's logic, apart from drawing: what an item costs against what the
//! commander owns, how a broker station reads, and what a failed search says (the last two
//! shared with Services).

use edcas_common::api::TechBrokerRow;
use chrono::{DateTime, Utc};
use edcas_common::station_service::TypeSource;
use edcas_common::tech_broker::{BrokerIngredient, BrokerItem, BrokerPrice};

use crate::api_client::ServerMessage;
use crate::journal_reader::{CargoItem, InventoryItem};

/// How much of one ingredient the commander has, as far as the journal tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Have {
    /// This many (materials, or a commodity found in the ship's cargo).
    Count(i32),
    /// A commodity not in the ship's cargo: `Cargo.json` covers only the ship, so it may
    /// still be on a carrier or in storage.
    NotInShipCargo,
    /// Materials, before the game wrote its materials list this session.
    Unknown,
}

/// One ingredient of a price against what the commander has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub need: u32,
    pub have: Have,
    pub is_material: bool,
    /// Material category (`Raw`, `Manufactured`, `Encoded`), empty for commodities.
    pub category: String,
}

impl Check {
    /// Whether the commander has enough.
    pub fn enough(&self) -> bool {
        matches!(self.have, Have::Count(n) if n >= self.need as i32)
    }

    /// What the "have" column says: "14 / 24", "not in your ship's cargo", "materials not read yet".
    pub fn have_text(&self) -> String {
        match &self.have {
            Have::Count(n) if self.is_material => format!("{n} / {}", self.need),
            Have::Count(n) => format!("{n} / {} in your ship's cargo", self.need),
            Have::NotInShipCargo => "not in your ship's cargo".into(),
            Have::Unknown => "not read yet (log in to the game)".into(),
        }
    }
}

/// Every ingredient of `price` against the materials and the ship's cargo the journal holds,
/// commodities first. `materials` empty means the game has not listed them yet.
pub fn check_price(price: &BrokerPrice, materials: &[&InventoryItem], cargo: &[CargoItem]) -> Vec<Check> {
    let count = |name: &str, items: &mut dyn Iterator<Item = (&str, i32)>| -> i32 {
        items.filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, c)| c).sum()
    };
    let commodity = |i: &BrokerIngredient| {
        let n = count(&i.name, &mut cargo.iter().map(|c| (c.name.as_str(), c.count)));
        Check {
            name: i.display_name(),
            need: i.count,
            have: if n > 0 { Have::Count(n) } else { Have::NotInShipCargo },
            is_material: false,
            category: String::new(),
        }
    };
    let material = |i: &BrokerIngredient| Check {
        name: i.display_name(),
        need: i.count,
        have: if materials.is_empty() {
            Have::Unknown
        } else {
            Have::Count(count(&i.name, &mut materials.iter().map(|m| (m.name.as_str(), m.count))))
        },
        is_material: true,
        category: i.category.clone().unwrap_or_default(),
    };
    price.commodities.iter().map(commodity).chain(price.materials.iter().map(material)).collect()
}

/// Items whose name or symbol holds every word of `query`, in catalogue order (frame shift
/// drives first); every item for an empty query.
pub fn matching_items<'a>(items: &'a [BrokerItem], query: &str) -> Vec<&'a BrokerItem> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    items.iter().filter(|i| { let t = i.search_text(); words.iter().all(|w| t.contains(w.as_str())) }).collect()
}

/// The broker types an item comes from, as a player reads them: "Human", "Guardian or Salvation".
pub fn types_text(item: &BrokerItem) -> String {
    item.broker_types().iter().map(|t| t.label()).collect::<Vec<_>>().join(" or ")
}

/// How a station's broker type is known, in plain words.
pub fn known_text(row: &TechBrokerRow) -> String {
    let label = row.broker_type.as_ref().map(|t| t.label());
    known_words(label.as_deref(), row.known, row.confirmed_at, "broker", "station type")
}

/// How a station's kind of broker or trader is known, in plain words: "Human broker,
/// confirmed 2026-11-03", "likely Encoded (by economy)". `noun` follows the kind's label
/// ("broker"; empty for none), `rule` names what the likely guess goes by. A kind without
/// a label is unknown, whatever `known` says.
pub fn known_words(label: Option<&str>, known: TypeSource, confirmed_at: Option<DateTime<Utc>>, noun: &str, rule: &str) -> String {
    let unknown = || if noun.is_empty() { "kind unknown".to_string() } else { format!("{noun} of unknown type") };
    let Some(label) = label.filter(|l| !l.is_empty()) else {
        return unknown();
    };
    let what = if noun.is_empty() { label.to_string() } else { format!("{label} {noun}") };
    match known {
        TypeSource::Confirmed => match confirmed_at {
            Some(at) => format!("{what}, confirmed {}", at.format("%Y-%m-%d")),
            None => format!("{what}, confirmed"),
        },
        TypeSource::Likely => format!("likely {what} (by {rule})"),
        TypeSource::Unknown => unknown(),
    }
}

/// A failed broker or service search as a status line. A 404 means a server that does not
/// have this search yet (it comes with the server update that ships alongside this client).
pub fn station_search_error(e: &anyhow::Error) -> String {
    match e.downcast_ref::<ServerMessage>() {
        Some(m) if m.status == 404 => "The server does not know this search yet: it comes with its next update".into(),
        // A search past its time limit (filters that match almost nothing) says so in its
        // text; a plain 503 is a busy server.
        Some(m) if m.status == 503 && m.text.contains("loosen") => {
            "Too few stations match these filters nearby: loosen them (pad, where, arrival) and search again".into()
        }
        Some(m) if m.status == 503 => "The server is busy, try again in a minute".into(),
        Some(m) => format!("Search failed: {m}"),
        None => format!("Search failed: {e:#}"),
    }
}

/// The `pad` the search asks for, from the ship's pad size: 'L' and 'M' filter, a small
/// ship docks anywhere.
pub fn pad_param(pad: char) -> Option<char> {
    matches!(pad, 'L' | 'M').then_some(pad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use edcas_common::tech_broker::{find_item, BrokerTypeSource};

    fn mat(name: &str, count: i32) -> InventoryItem {
        InventoryItem { name: name.into(), localised: String::new(), count }
    }

    fn cargo(name: &str, count: i32) -> CargoItem {
        CargoItem { name: name.into(), localised: String::new(), count, stolen: 0 }
    }

    #[test]
    fn have_and_need_for_the_sco_drive() {
        let price = find_item("int_hyperdrive_overcharge_size5_class5").unwrap().price();
        let owned = [mat("tellurium", 30), mat("chemicalprocessors", 3), mat("DataMinedWake", 15)];
        let refs: Vec<&InventoryItem> = owned.iter().collect();
        let checks = check_price(price, &refs, &[cargo("gold", 4)]);
        // Commodities first: the Titan Drive Component is not aboard.
        assert_eq!(checks[0].name, "Titan Drive Component");
        assert_eq!(checks[0].have, Have::NotInShipCargo);
        assert_eq!(checks[0].have_text(), "not in your ship's cargo");
        assert!(!checks[0].enough());
        let by = |n: &str| checks.iter().find(|c| c.name == n).unwrap().clone();
        assert!(by("Tellurium").enough());
        assert_eq!(by("Tellurium").have_text(), "30 / 24");
        assert!(!by("Chemical Processors").enough());
        assert_eq!(by("Chemical Processors").have, Have::Count(3));
        assert!(by("Datamined Wake Exceptions").enough(), "names compare in any case");
        assert_eq!(by("Electrochemical Arrays").have, Have::Count(0));
        assert_eq!(by("Tellurium").category, "Raw");

        // With the component aboard.
        let checks = check_price(price, &refs, &[cargo("thargoidtitandrivecomponent", 1)]);
        assert!(checks[0].enough());
        assert_eq!(checks[0].have_text(), "1 / 1 in your ship's cargo");

        // Before the game listed materials: unknown, not zero.
        let checks = check_price(price, &[], &[]);
        assert!(checks.iter().filter(|c| c.is_material).all(|c| c.have == Have::Unknown && !c.enough()));
    }

    #[test]
    fn a_missing_endpoint_says_so_plainly() {
        let e: anyhow::Error = ServerMessage::new(404, "<html>Not Found</html>").into();
        assert_eq!(station_search_error(&e), "The server does not know this search yet: it comes with its next update");
        let e: anyhow::Error = ServerMessage::new(500, "boom").into();
        assert_eq!(station_search_error(&e), "Search failed: boom");
        let e: anyhow::Error = ServerMessage::new(503, "too few stations match nearby: loosen the filters (pad, placement, max_ls)").into();
        assert!(station_search_error(&e).starts_with("Too few stations match these filters nearby"));
        let e: anyhow::Error = ServerMessage::new(503, "the server is busy, try again in a minute").into();
        assert_eq!(station_search_error(&e), "The server is busy, try again in a minute");
        assert!(station_search_error(&anyhow::anyhow!("connection refused")).contains("connection refused"));
    }

    #[test]
    fn items_filter_by_every_word() {
        let all = edcas_common::tech_broker::catalogue();
        assert_eq!(matching_items(all, "").len(), all.len());
        let sco = matching_items(all, "sco 5a");
        assert_eq!(sco.len(), 1);
        assert_eq!(sco[0].key, "int_hyperdrive_overcharge_size5_class5");
        assert!(matching_items(all, "guardian").iter().all(|i| i.search_text().contains("guardian")));
        // "pre-engineered" finds the broker's drives, never the older plain one.
        let pre = matching_items(all, "pre-engineered frame shift");
        assert_eq!(pre.len(), 5, "{:?}", pre.iter().map(|i| &i.key).collect::<Vec<_>>());
        assert!(pre.iter().all(|i| i.key.starts_with("int_hyperdrive_overcharge_")));
    }

    #[test]
    fn stations_say_how_their_type_is_known() {
        use edcas_common::tech_broker::BrokerType;
        let mut row = TechBrokerRow {
            market_id: 1,
            system_address: 2,
            system_name: "Sol".into(),
            station_name: "Abraham Lincoln".into(),
            station_type: Some("Orbis".into()),
            economy: None,
            distance_ly: 0.0,
            dist_from_star_ls: None,
            has_large_pad: true,
            has_medium_pad: true,
            broker_type: Some(BrokerType::Human),
            known: BrokerTypeSource::Likely,
            confirmed_at: None,
            last_seen: chrono::Utc::now(),
        };
        assert_eq!(known_text(&row), "likely Human broker (by station type)");
        row.known = BrokerTypeSource::Confirmed;
        row.confirmed_at = Some("2026-11-03T20:43:21Z".parse().unwrap());
        assert_eq!(known_text(&row), "Human broker, confirmed 2026-11-03");
        row.known = BrokerTypeSource::Unknown;
        row.broker_type = None;
        assert_eq!(known_text(&row), "broker of unknown type");
        assert_eq!(pad_param('L'), Some('L'));
        assert_eq!(pad_param('S'), None);
    }
}
