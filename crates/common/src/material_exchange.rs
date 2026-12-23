//! What a material trader gives for what: the trader's rows, its rates, and the trades that fill
//! a list of missing materials.
//!
//! The rows and rates were derived on 2026-12-22 from the 18,847 `MaterialTrade` events commanders
//! shared: every one of them fits this table. A material of one grade gives three of the next lower
//! grade in its row; the next higher grade costs six; another row costs six times as much.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::material_trader::TraderType;

/// A trader's rows: the kind of trader, then the materials from grade 1 up.
const ROWS: &[(&str, &[&str])] = &[
    ("raw", &["carbon", "vanadium", "niobium", "yttrium"]),
    ("raw", &["phosphorus", "chromium", "molybdenum", "technetium"]),
    ("raw", &["sulphur", "manganese", "cadmium", "ruthenium"]),
    ("raw", &["iron", "zinc", "tin", "selenium"]),
    ("raw", &["nickel", "germanium", "tungsten", "tellurium"]),
    ("raw", &["rhenium", "arsenic", "mercury", "polonium"]),
    ("raw", &["lead", "zirconium", "boron", "antimony"]),
    ("encoded", &["scrambledemissiondata", "archivedemissiondata", "emissiondata", "decodedemissiondata", "compactemissionsdata"]),
    ("encoded", &["disruptedwakeechoes", "fsdtelemetry", "wakesolutions", "hyperspacetrajectories", "dataminedwake"]),
    ("encoded", &["shieldcyclerecordings", "shieldsoakanalysis", "shielddensityreports", "shieldpatternanalysis", "shieldfrequencydata"]),
    ("encoded", &["encryptedfiles", "encryptioncodes", "symmetrickeys", "encryptionarchives", "adaptiveencryptors"]),
    ("encoded", &["bulkscandata", "scanarchives", "scandatabanks", "encodedscandata", "classifiedscandata"]),
    ("encoded", &["legacyfirmware", "consumerfirmware", "industrialfirmware", "securityfirmware", "embeddedfirmware"]),
    ("manufactured", &["chemicalstorageunits", "chemicalprocessors", "chemicaldistillery", "chemicalmanipulators", "pharmaceuticalisolators"]),
    ("manufactured", &["temperedalloys", "heatresistantceramics", "precipitatedalloys", "thermicalloys", "militarygradealloys"]),
    ("manufactured", &["heatconductionwiring", "heatdispersionplate", "heatexchangers", "heatvanes", "protoheatradiators"]),
    ("manufactured", &["basicconductors", "conductivecomponents", "conductiveceramics", "conductivepolymers", "biotechconductors"]),
    ("manufactured", &["mechanicalscrap", "mechanicalequipment", "mechanicalcomponents", "configurablecomponents", "improvisedcomponents"]),
    ("manufactured", &["gridresistors", "hybridcapacitors", "electrochemicalarrays", "polymercapacitors", "militarysupercapacitors"]),
    ("manufactured", &["wornshieldemitters", "shieldemitters", "shieldingsensors", "compoundshielding", "imperialshielding"]),
    ("manufactured", &["compactcomposites", "filamentcomposites", "highdensitycomposites", "fedproprietarycomposites", "fedcorecomposites"]),
    ("manufactured", &["crystalshards", "uncutfocuscrystals", "focuscrystals", "refinedfocuscrystals", "exquisitefocuscrystals"]),
    ("manufactured", &["salvagedalloys", "galvanisingalloys", "phasealloys", "protolightalloys", "protoradiolicalloys"]),
];

/// Where a material stands at the trader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    trader: &'static str,
    row: usize,
    grade: u32,
}

fn place(material: &str) -> Option<Place> {
    static PLACES: OnceLock<HashMap<&'static str, Place>> = OnceLock::new();
    let places = PLACES.get_or_init(|| {
        let of_row = |(row, (trader, materials)): (usize, &(&'static str, &'static [&'static str]))| {
            materials.iter().enumerate().map(move |(i, m)| (*m, Place { trader, row, grade: i as u32 + 1 })).collect::<Vec<_>>()
        };
        ROWS.iter().enumerate().flat_map(of_row).collect()
    });
    places.get(material).or_else(|| places.get(material.to_lowercase().as_str())).copied()
}

/// The trader that deals in a material; `None` for one no trader takes (Guardian, Thargoid).
pub fn trader_of(material: &str) -> Option<TraderType> {
    place(material).map(|p| TraderType::parse(p.trader))
}

/// The smallest trade of `give` for `get`: (given, received). `None` when no trader does it.
pub fn rate(give: &str, get: &str) -> Option<(u32, u32)> {
    let (a, b) = (place(give)?, place(get)?);
    if a.trader != b.trader || give.eq_ignore_ascii_case(get) {
        return None;
    }
    let (mut given, mut received) = if a.grade >= b.grade { (1, 3u32.pow(a.grade - b.grade)) } else { (6u32.pow(b.grade - a.grade), 1) };
    if a.row != b.row {
        given *= 6;
    }
    while given % 3 == 0 && received % 3 == 0 {
        (given, received) = (given / 3, received / 3);
    }
    Some((given, received))
}

/// One trade: so many of one material for so many of another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trade {
    pub trader: TraderType,
    pub give: String,
    pub given: u32,
    pub get: String,
    pub received: u32,
}

/// A plan: the trades to make, and what stays missing after them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub trades: Vec<Trade>,
    pub missing: Vec<(String, u32)>,
}

impl Plan {
    /// Whether the trades fill every gap.
    pub fn complete(&self) -> bool {
        self.missing.is_empty()
    }

    /// The kinds of trader the trades need, each once.
    pub fn traders(&self) -> Vec<TraderType> {
        let mut list: Vec<TraderType> = Vec::new();
        for t in &self.trades {
            if !list.contains(&t.trader) {
                list.push(t.trader.clone());
            }
        }
        list
    }
}

/// The trades that fill what `need` asks for and `have` lacks, never touching what `need` itself
/// uses. The materials that lose the least by the trade go first, of those the fullest store. No
/// trade that leaves a gap open is hidden: what it cannot fill is in [`Plan::missing`].
pub fn plan(need: &[(String, u32)], have: &dyn Fn(&str) -> u32) -> Plan {
    let mut spare: Vec<(&'static str, u32)> = ROWS
        .iter()
        .flat_map(|(_, m)| m.iter())
        .map(|m| {
            let used: u32 = need.iter().filter(|(n, _)| n.eq_ignore_ascii_case(m)).map(|(_, c)| *c).sum();
            (*m, have(m).saturating_sub(used))
        })
        .collect();
    let mut gaps: Vec<(String, u32)> =
        need.iter().filter_map(|(n, c)| Some((n.clone(), c.checked_sub(have(n)).filter(|g| *g > 0)?))).collect();
    // The rarest first: the fewest materials can stand in for them.
    gaps.sort_by_key(|(n, _)| std::cmp::Reverse(place(n).map_or(0, |p| p.grade)));

    let mut plan = Plan::default();
    for (get, mut gap) in gaps {
        let mut offers: Vec<(usize, u32, u32)> =
            spare.iter().enumerate().filter_map(|(i, (give, _))| rate(give, &get).map(|(g, r)| (i, g, r))).collect();
        // What a trade wastes: the worth given for the worth received, a grade being worth three of
        // the one below. Compared as a whole number, scaled up.
        let worth = |m: &str| 3u64.pow(place(m).map_or(0, |p| p.grade));
        offers.sort_by_key(|(i, given, received)| {
            let (give, left) = spare[*i];
            (1000 * u64::from(*given) * worth(give) / (u64::from(*received) * worth(&get)), std::cmp::Reverse(left))
        });
        for (i, given, received) in offers {
            let times = gap.div_ceil(received).min(spare[i].1 / given);
            if times == 0 {
                continue;
            }
            spare[i].1 -= times * given;
            gap = gap.saturating_sub(times * received);
            plan.trades.push(Trade {
                trader: trader_of(&get).expect("only a trader's material has offers"),
                give: spare[i].0.to_string(),
                given: times * given,
                get: get.clone(),
                received: times * received,
            });
            if gap == 0 {
                break;
            }
        }
        if gap > 0 {
            plan.missing.push((get, gap));
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rates_are_those_commanders_paid() {
        assert_eq!(rate("dataminedwake", "hyperspacetrajectories"), Some((1, 3)));
        assert_eq!(rate("dataminedwake", "disruptedwakeechoes"), Some((1, 81)));
        assert_eq!(rate("hyperspacetrajectories", "dataminedwake"), Some((6, 1)));
        assert_eq!(rate("wakesolutions", "dataminedwake"), Some((36, 1)));
        // Across rows: 0.5, 1.5 and 4.5 for one, 6 for one at the same grade.
        assert_eq!(rate("dataminedwake", "securityfirmware"), Some((2, 1)));
        assert_eq!(rate("dataminedwake", "industrialfirmware"), Some((2, 3)));
        assert_eq!(rate("dataminedwake", "consumerfirmware"), Some((2, 9)));
        assert_eq!(rate("dataminedwake", "embeddedfirmware"), Some((6, 1)));
        assert_eq!(rate("carbon", "dataminedwake"), None, "another trader");
        assert_eq!(rate("tg_abrasion03", "carbon"), None);
    }

    #[test]
    fn every_material_stands_once() {
        let mut all: Vec<&str> = ROWS.iter().flat_map(|(_, m)| m.iter().copied()).collect();
        assert_eq!(all.len(), 7 * 4 + 16 * 5);
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 7 * 4 + 16 * 5);
    }

    fn need(list: &[(&str, u32)]) -> Vec<(String, u32)> {
        list.iter().map(|(n, c)| (n.to_string(), *c)).collect()
    }

    #[test]
    fn the_cheapest_store_fills_a_gap() {
        let have = |m: &str| match m {
            "hyperspacetrajectories" => 100,
            "embeddedfirmware" => 100,
            "dataminedwake" => 2,
            _ => 0,
        };
        let p = plan(&need(&[("dataminedwake", 5)]), &have);
        assert_eq!(p.missing, []);
        assert_eq!(p.trades.len(), 1);
        // Both are 6 for 1, but six of the grade below are worth a third of six of the same grade.
        assert_eq!((p.trades[0].give.as_str(), p.trades[0].given, p.trades[0].received), ("hyperspacetrajectories", 18, 3));
    }

    #[test]
    fn what_the_job_needs_itself_is_not_traded_away() {
        let have = |m: &str| if m == "hyperspacetrajectories" { 20 } else { 0 };
        let p = plan(&need(&[("hyperspacetrajectories", 10), ("dataminedwake", 3)]), &have);
        assert_eq!((p.trades[0].given, p.trades[0].received), (6, 1));
        assert_eq!(p.missing, need(&[("dataminedwake", 2)]));
    }

    #[test]
    fn a_store_is_not_spent_twice() {
        let have = |m: &str| if m == "dataminedwake" { 1 } else { 0 };
        let p = plan(&need(&[("hyperspacetrajectories", 3), ("wakesolutions", 3)]), &have);
        assert_eq!(p.trades.len(), 1);
        assert_eq!(p.missing, need(&[("wakesolutions", 3)]));
    }
}
