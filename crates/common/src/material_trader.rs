//! Material traders: which of the three kinds a station has.
//!
//! A station's services only say *that* it has a material trader (`materialtrader`). The
//! `MaterialTrade` journal event names the kind for certain ([`TraderType`]); without one,
//! [`likely_trader_type`] tells it from the station's economies, by a rule derived from the
//! stations commanders traded at (`scripts/material-trader/`).

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::tech_broker::economy_key;

/// A trader's kind as the journal's `TraderType` names it. Each trades the materials of one
/// category: the `Category` of a material (`Raw`, `Manufactured`, `Encoded`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TraderType {
    Raw,
    Manufactured,
    Encoded,
    /// A kind this code does not know, kept as it came (lower case).
    Other(String),
}

impl TraderType {
    /// Any spelling: `Raw`, `raw` and ` RAW ` are one kind. Also reads a material's
    /// `Category`, so a material leads to the trader that exchanges it.
    pub fn parse(s: &str) -> TraderType {
        let s = s.trim().to_lowercase();
        match s.as_str() {
            "raw" => TraderType::Raw,
            "manufactured" => TraderType::Manufactured,
            "encoded" => TraderType::Encoded,
            _ => TraderType::Other(s),
        }
    }

    /// The journal's code, lower case.
    pub fn code(&self) -> &str {
        match self {
            TraderType::Raw => "raw",
            TraderType::Manufactured => "manufactured",
            TraderType::Encoded => "encoded",
            TraderType::Other(s) => s,
        }
    }

    /// The name a player reads: "Raw", "Manufactured", "Encoded".
    pub fn label(&self) -> String {
        crate::names::tidy(self.code())
    }

    /// The three kinds, as a picker lists them.
    pub fn all() -> [TraderType; 3] {
        [TraderType::Raw, TraderType::Manufactured, TraderType::Encoded]
    }
}

impl fmt::Display for TraderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl Serialize for TraderType {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for TraderType {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(TraderType::parse(&String::deserialize(d)?))
    }
}

/// One rule of [`likely_trader_type`]: a station whose main economy is `main` (and, with
/// `also`, that lists that economy too) likely has this trader (`None`: no guess).
#[derive(Debug, Clone, Copy)]
pub struct TraderRule {
    pub main: &'static str,
    pub also: Option<&'static str>,
    pub trader: Option<&'static str>,
}

/// The rules, first match wins, from the 500 stations whose trader a `MaterialTrade` event
/// confirmed (2026-12-17, `scripts/material-trader/analyse.py`). By main economy:
/// Extraction raw 60 of 62, Refinery raw 52 of 52, High Tech encoded 143 of 144, Industrial
/// manufactured 213 of 239. The Industrial misses are nearly all Industrial stations that
/// list Refinery too (80/20): manufactured 82, raw 22, so those stay unknown. Over the
/// confirmed stations the rules guess 392 and are right on 386 (98.5 %); 108 stay unknown.
/// No Military or other station was confirmed: unknown too.
///
/// The server turns these same rules into SQL, so the client and the server never disagree.
pub const TRADER_RULES: &[TraderRule] = &[
    TraderRule { main: "Industrial", also: Some("Refinery"), trader: None },
    TraderRule { main: "Industrial", also: None, trader: Some("manufactured") },
    TraderRule { main: "Extraction", also: None, trader: Some("raw") },
    TraderRule { main: "Refinery", also: None, trader: Some("raw") },
    TraderRule { main: "HighTech", also: None, trader: Some("encoded") },
];

/// The trader a station likely has, from its main economy (`$economy_Industrial;` or
/// `Industrial`) and every economy it lists, by [`TRADER_RULES`]. `None` when it cannot be
/// told reliably.
pub fn likely_trader_type(main_economy: &str, economies: &[&str]) -> Option<TraderType> {
    let main = economy_key(main_economy);
    let listed: Vec<String> = economies.iter().map(|e| economy_key(e)).collect();
    TRADER_RULES
        .iter()
        .find(|r| r.main.eq_ignore_ascii_case(&main) && r.also.is_none_or(|a| listed.iter().any(|e| a.eq_ignore_ascii_case(e))))
        .and_then(|r| r.trader.map(TraderType::parse))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_parse_in_any_spelling_and_from_categories() {
        assert_eq!(TraderType::parse(" Raw "), TraderType::Raw);
        assert_eq!(TraderType::parse("Manufactured"), TraderType::Manufactured);
        assert_eq!(TraderType::parse("encoded").label(), "Encoded");
        assert_eq!(TraderType::parse("weird"), TraderType::Other("weird".into()));
        let json = serde_json::to_string(&TraderType::Encoded).unwrap();
        assert_eq!(json, "\"encoded\"");
        assert_eq!(serde_json::from_str::<TraderType>("\"Raw\"").unwrap(), TraderType::Raw);
    }

    #[test]
    fn the_rule_follows_the_confirmed_stations() {
        let l = |main, all: &[&str]| likely_trader_type(main, all).map(|t| t.code().to_string());
        assert_eq!(l("$economy_Extraction;", &["$economy_Extraction;"]).as_deref(), Some("raw"));
        assert_eq!(l("$economy_Refinery;", &["$economy_Refinery;", "$economy_Industrial;"]).as_deref(), Some("raw"));
        assert_eq!(l("$economy_HighTech;", &["$economy_HighTech;", "$economy_Refinery;"]).as_deref(), Some("encoded"));
        assert_eq!(l("Industrial", &["Industrial"]).as_deref(), Some("manufactured"));
        assert_eq!(l("$economy_Industrial;", &["$economy_Industrial;", "$economy_Extraction;"]).as_deref(), Some("manufactured"));
        // Industrial stations that list Refinery too went either way: unknown.
        assert_eq!(l("$economy_Industrial;", &["$economy_Industrial;", "$economy_Refinery;"]), None);
        assert_eq!(l("$economy_Military;", &[]), None);
        assert_eq!(l("", &[]), None);
    }
}
