//! The Services sub-tab's logic, apart from drawing: which services the field matches, what
//! a search is for in words, its filters, and how a station's kind of trader or broker is
//! known. A failed search reads as on Brokers ([`super::brokers::station_search_error`]).

use edcas_common::api::ServiceRow;
use edcas_common::station_service::{Kinds, Placement, Service, SERVICES};

use super::brokers::known_words;

/// The max arrival distances offered, in ls; `None` is any.
pub const ARRIVAL_CHOICES: [Option<u32>; 3] = [None, Some(1_000), Some(5_000)];

/// What narrows a service search besides the landing pad (shared with Brokers).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceFilters {
    /// One kind's code (`encoded`, `guardian`) for a service with kinds; `None` for all.
    pub kind: Option<String>,
    pub placement: Placement,
    /// At most this far from the arrival star, in ls; `None` for any.
    pub max_ls: Option<u32>,
}

impl ServiceFilters {
    /// Whether placement or arrival distance narrows the search.
    pub fn narrowed(&self) -> bool {
        self.placement != Placement::Any || self.max_ls.is_some()
    }

    /// The `type` codes the search asks for: none for all kinds.
    pub fn kinds(&self) -> Vec<String> {
        self.kind.iter().cloned().collect()
    }
}

/// An arrival choice as its button reads: "Any", "1,000 ls".
pub fn arrival_label(max: Option<u32>) -> String {
    match max {
        None => "Any".into(),
        Some(ls) => format!("{} ls", edcas_common::format::group_thousands(ls as i64)),
    }
}

/// A placement as its button reads.
pub fn placement_label(p: Placement) -> &'static str {
    match p {
        Placement::Any => "Any",
        Placement::Space => "Space",
        Placement::Surface => "Surface",
    }
}

/// Services whose name or key holds every word of `query`, in the game's order of
/// [`SERVICES`]; every service for an empty query. "factors" finds Interstellar Factors,
/// "material trader" the Material Trader.
pub fn matching_services(query: &str) -> Vec<&'static Service> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    SERVICES
        .iter()
        .filter(|s| {
            let text = format!("{} {}", s.name.to_lowercase(), s.key);
            words.iter().all(|w| text.contains(w.as_str()))
        })
        .collect()
}

/// What a search is for: "Encoded Material Trader", "Interstellar Factors".
pub fn search_what(service: &Service, kind: Option<&str>) -> String {
    match kind {
        Some(k) => format!("{} {}", service.kind_label(k), service.name),
        None => service.name.to_string(),
    }
}

/// The status line when no station matched.
pub fn none_found(what: &str, from: &str, filters: &ServiceFilters, pad: Option<char>) -> String {
    let mut text = format!("No station with {what} is known near {from}");
    if pad.is_some() {
        text.push_str(" with a pad for your ship");
    }
    if filters.narrowed() {
        text.push_str(if pad.is_some() { " and these filters" } else { " with these filters" });
    }
    text
}

/// How a station's kind is known: "Encoded, confirmed 2026-11-27", "likely Encoded (by
/// economy)", "kind unknown"; empty for a service without kinds.
pub fn kind_text(service: &Service, row: &ServiceRow) -> String {
    let rule = match service.kinds {
        None => return String::new(),
        Some(Kinds::MaterialTrader) => "economy",
        Some(Kinds::TechBroker) => "station type",
    };
    let known = row.known.unwrap_or(edcas_common::station_service::TypeSource::Unknown);
    let label = row.kind.as_deref().map(|k| service.kind_label(k));
    known_words(label.as_deref(), known, row.confirmed_at, "", rule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use edcas_common::station_service::{find, TypeSource};

    fn row(kind: Option<&str>, known: Option<TypeSource>) -> ServiceRow {
        ServiceRow {
            market_id: 1,
            system_address: 2,
            system_name: "Sirius".into(),
            station_name: "Patterson Enterprise".into(),
            station_type: Some("Coriolis".into()),
            economy: Some("$economy_HighTech;".into()),
            distance_ly: 8.6,
            dist_from_star_ls: Some(958.0),
            has_large_pad: true,
            has_medium_pad: true,
            kind: kind.map(str::to_string),
            known,
            confirmed_at: None,
            last_seen: chrono::Utc::now(),
        }
    }

    #[test]
    fn the_field_finds_services_by_every_word() {
        assert_eq!(matching_services("").len(), SERVICES.len());
        let f = matching_services("factors");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].key, "interstellar-factors");
        assert_eq!(matching_services("Material trader")[0].key, "material-trader");
        assert_eq!(matching_services("search-and").len(), 1, "keys count too");
        assert!(matching_services("dock").is_empty());
        // The game's order stays.
        assert_eq!(matching_services("")[0].key, "material-trader");
    }

    #[test]
    fn kinds_read_as_the_brokers_do() {
        let mt = find("material-trader").unwrap();
        let mut r = row(Some("encoded"), Some(TypeSource::Confirmed));
        r.confirmed_at = Some("2026-11-27T03:47:22Z".parse().unwrap());
        assert_eq!(kind_text(mt, &r), "Encoded, confirmed 2026-11-27");
        assert_eq!(kind_text(mt, &row(Some("raw"), Some(TypeSource::Likely))), "likely Raw (by economy)");
        assert_eq!(kind_text(mt, &row(None, Some(TypeSource::Unknown))), "kind unknown");
        assert_eq!(kind_text(mt, &row(None, None)), "kind unknown");
        let tb = find("technology-broker").unwrap();
        assert_eq!(kind_text(tb, &row(Some("guardian"), Some(TypeSource::Likely))), "likely Guardian (by station type)");
        assert_eq!(kind_text(find("shipyard").unwrap(), &row(None, None)), "");
    }

    #[test]
    fn what_a_search_is_for_and_what_none_found_says() {
        let mt = find("material-trader").unwrap();
        assert_eq!(search_what(mt, Some("manufactured")), "Manufactured Material Trader");
        assert_eq!(search_what(mt, None), "Material Trader");
        let f = find("interstellar-factors").unwrap();
        assert_eq!(search_what(f, None), "Interstellar Factors");
        let mut filters = ServiceFilters::default();
        assert!(!filters.narrowed());
        assert!(filters.kinds().is_empty());
        assert_eq!(none_found("Interstellar Factors", "Sol", &filters, None), "No station with Interstellar Factors is known near Sol");
        assert_eq!(
            none_found("Interstellar Factors", "Sol", &filters, Some('L')),
            "No station with Interstellar Factors is known near Sol with a pad for your ship"
        );
        filters.max_ls = Some(1_000);
        filters.kind = Some("raw".into());
        assert_eq!(filters.kinds(), ["raw"]);
        assert!(none_found("x", "Sol", &filters, None).ends_with("near Sol with these filters"));
        assert!(none_found("x", "Sol", &filters, Some('M')).ends_with("with a pad for your ship and these filters"));
        assert_eq!(arrival_label(Some(5_000)), "5,000 ls");
        assert_eq!(arrival_label(None), "Any");
        assert_eq!(placement_label(Placement::Surface), "Surface");
    }
}
