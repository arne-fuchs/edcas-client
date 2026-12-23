//! The names a player sees in the game for the codes the journal and EDDN carry:
//! `advancedmedicines` → "Advanced Medicines", `$economy_HighTech;` → "High Tech",
//! `$Faction_HappinessBand2;` → "Happy", `OnFootSettlement` → "Odyssey settlement".
//!
//! Commodities, economies, governments, security levels, happiness, modules and ships
//! come from [`names_data`](crate::names_data), which `scripts/game-names/build.py`
//! builds from English journal sessions (the journal's `*_Localised` fields; uploads
//! strip those, so the database cannot name anything). Station and star types carry no
//! name in the journal; their wording here is ours.
//!
//! Every function answers for any input: a code no table knows comes back as a tidy
//! form of itself (`$economy_Something;` → "Something", `lavianbrandy` → "Lavianbrandy"),
//! and an empty one as "Unknown". Never an empty label, never a `$…;` code.

use crate::names_data as data;

/// What an empty or missing code reads as.
pub const UNKNOWN: &str = "Unknown";

fn lookup(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|(k, _)| (*k).cmp(key)).ok().map(|i| table[i].1)
}

/// A commodity's lookup key: lower case, without the journal's `$…_name;` wrapping.
/// `$AdvancedMedicines_Name;`, `AdvancedMedicines` and `advancedmedicines` share one.
pub fn commodity_key(code: &str) -> String {
    let k = code.trim().to_lowercase();
    let k = k.strip_prefix('$').unwrap_or(&k).trim_end_matches(';');
    k.strip_suffix("_name").unwrap_or(k).to_string()
}

/// A commodity's name: "Advanced Medicines" for `advancedmedicines`.
pub fn commodity(code: &str) -> String {
    let key = commodity_key(code);
    if key.is_empty() {
        return UNKNOWN.into();
    }
    lookup(data::COMMODITY, &key).map_or_else(|| tidy(&key), str::to_string)
}

/// An engineering material's name: "Chemical Processors" for `chemicalprocessors`,
/// "Tellurium" for `tellurium` (raw materials carry no English name in the journal).
pub fn material(code: &str) -> String {
    let key = commodity_key(code);
    if key.is_empty() {
        return UNKNOWN.into();
    }
    lookup(data::MATERIAL, &key).map_or_else(|| tidy(&key), str::to_string)
}

/// A market category's name: "Industrial materials" for `$MARKET_category_industrial_materials;`.
pub fn commodity_category(code: &str) -> String {
    let key = commodity_key(code);
    lookup(data::COMMODITY_CATEGORY, &key)
        .map(str::to_string)
        .unwrap_or_else(|| tidy(key.strip_prefix("market_category_").unwrap_or(&key)))
}

/// A whole journal symbol (`$economy_HighTech;`) looked up case-insensitively, or its tidy form.
fn symbol_in(table: &'static [(&'static str, &'static str)], code: &str) -> String {
    let code = code.trim();
    if code.is_empty() {
        return UNKNOWN.into();
    }
    lookup(table, &code.to_lowercase()).map_or_else(|| tidy(code), str::to_string)
}

/// An economy: "High Tech" for `$economy_HighTech;`, "Agriculture" for `$economy_Agri;`.
pub fn economy(code: &str) -> String {
    symbol_in(data::ECONOMY, code)
}

/// A government: "Corporate" for `$government_Corporate;`.
pub fn government(code: &str) -> String {
    symbol_in(data::GOVERNMENT, code)
}

/// A security level: "Low Security" for `$SYSTEM_SECURITY_low;`, "Anarchy" for
/// `$GAlAXY_MAP_INFO_state_anarchy;`.
pub fn security(code: &str) -> String {
    symbol_in(data::SECURITY, code)
}

/// A faction's happiness: "Happy" for `$Faction_HappinessBand2;`.
pub fn happiness(code: &str) -> String {
    let code = code.trim();
    if let Some(name) = lookup(data::HAPPINESS, &code.to_lowercase()) {
        return name.into();
    }
    // Bands the English journals have not named yet read as their number.
    match code.to_lowercase().trim_end_matches(';').rsplit("happinessband").next() {
        Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => format!("Happiness band {n}"),
        _ => symbol_in(data::HAPPINESS, code),
    }
}

/// A ship: "Type-10 Defender" for `type9_military`.
pub fn ship(code: &str) -> String {
    let key = commodity_key(code);
    if key.is_empty() {
        return UNKNOWN.into();
    }
    if let Some(name) = lookup(data::SHIP, &key) {
        return name.to_string();
    }
    // A second model newer than the name table: "Anaconda Mk II" for `anacondamkii`.
    match key.strip_suffix("mkii").filter(|first| !first.is_empty()) {
        Some(first) => format!("{} Mk II", ship(first)),
        None => tidy(&key),
    }
}

/// A module's type: its symbol without size, class, mount and ship, the key of the
/// module table. `int_hyperdrive_size5_class5` → `int_hyperdrive`,
/// `hpt_beamlaser_gimbal_large` → `hpt_beamlaser`, `anaconda_armour_grade3` →
/// `armour_grade3`. Must match `module_type` in scripts/game-names/build.py.
pub fn module_type(symbol: &str) -> String {
    let symbol = commodity_key(symbol);
    if let Some((_, rest)) = symbol.split_once("_armour") {
        return format!("armour{rest}");
    }
    symbol
        .split('_')
        .filter(|p| size_class(p).is_none() && mount(p).is_none() && hardpoint_size(p).is_none())
        .collect::<Vec<_>>()
        .join("_")
}

/// `size5` → ('s', 5), `class3` → ('c', 3).
fn size_class(part: &str) -> Option<(char, u8)> {
    let (kind, n) = if let Some(n) = part.strip_prefix("size") {
        ('s', n)
    } else {
        ('c', part.strip_prefix("class")?)
    };
    Some((kind, n.parse().ok()?))
}

fn mount(part: &str) -> Option<&'static str> {
    Some(match part {
        "fixed" => "fixed",
        "gimbal" => "gimballed",
        "turret" => "turreted",
        _ => return None,
    })
}

fn hardpoint_size(part: &str) -> Option<&'static str> {
    Some(match part {
        "tiny" => "utility",
        "small" => "small",
        "medium" => "medium",
        "large" => "large",
        "huge" => "huge",
        _ => return None,
    })
}

/// Abbreviations the game's short module names use, and what they stand for. Display
/// names spell them out; search matches either.
const MODULE_ABBREVIATIONS: &[(&str, &str)] = &[
    ("FSD", "Frame Shift Drive"),
    ("ECM", "Electronic Countermeasure"),
    ("AFM", "Auto Field-Maintenance"),
    ("ADV", "Advanced"),
    ("Acc", "Accelerator"),
];

fn expand_abbreviations(name: &str) -> String {
    name.split(' ')
        .map(|w| MODULE_ABBREVIATIONS.iter().find(|(a, _)| *a == w).map_or(w, |(_, long)| long))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The type's name: the game's (abbreviations spelled out), or a tidy form of the type.
fn module_type_name(module_type: &str) -> String {
    // The game names each passenger cabin class on its own ("BC Passenger Cabin").
    if module_type == "int_passengercabin" {
        return "Passenger Cabin".into();
    }
    if let Some(name) = lookup(data::MODULE, module_type) {
        return expand_abbreviations(name);
    }
    if let Some(grade) = module_type.strip_prefix("armour_grade") {
        // `grade1_default` on the newest ships.
        return format!("Grade {} armour", grade.split('_').next().unwrap_or(grade));
    }
    let words = module_type.trim_start_matches("int_").trim_start_matches("hpt_");
    tidy(words)
}

/// A module's name: "Frame Shift Drive 5A" for `int_hyperdrive_size5_class5`, "Beam Laser
/// (gimballed, large)" for `hpt_beamlaser_gimbal_large`, "Shield Booster 0A" for
/// `hpt_shieldbooster_size0_class5`, "Reactive Surface Composite (Anaconda)" for
/// `anaconda_armour_reactive`.
pub fn module(symbol: &str) -> String {
    let key = commodity_key(symbol);
    if key.is_empty() {
        return UNKNOWN.into();
    }
    let kind = module_type(&key);
    let base = module_type_name(&kind);
    if let Some((ship_code, _)) = key.split_once("_armour") {
        return format!("{base} ({})", ship(ship_code));
    }
    let parts: Vec<&str> = key.split('_').collect();
    let size = parts.iter().find_map(|p| size_class(p).filter(|(k, _)| *k == 's').map(|(_, n)| n));
    let class = parts.iter().find_map(|p| size_class(p).filter(|(k, _)| *k == 'c').map(|(_, n)| n));
    let mount = parts.iter().find_map(|p| mount(p));
    let hp_size = parts.iter().find_map(|p| hardpoint_size(p));
    let rating = |c: u8| (1..=5).contains(&c).then(|| ['E', 'D', 'C', 'B', 'A'][usize::from(c) - 1]);
    match (size, class.and_then(rating), mount, hp_size) {
        (Some(s), Some(r), _, _) => format!("{base} {s}{r}"),
        (_, _, Some(m), Some(z)) => format!("{base} ({m}, {z})"),
        (_, _, Some(m), None) => format!("{base} ({m})"),
        (_, _, None, Some(z)) => format!("{base} ({z})"),
        (Some(s), None, _, _) => format!("{base} size {s}"),
        _ => base,
    }
}

/// What a module search matches against, lower case: its name, the game's short name
/// with abbreviations ("fsd"), and its symbol.
pub fn module_search_text(symbol: &str) -> String {
    let kind = module_type(symbol);
    let short = lookup(data::MODULE, &kind).unwrap_or("");
    format!("{} {} {}", module(symbol), short, commodity_key(symbol)).to_lowercase()
}

/// Whether every word of `query` occurs in the module's search text: "frame shift 5a"
/// finds `int_hyperdrive_size5_class5`, "fsd 5" too, and so does the symbol itself. A
/// word with a digit ("5", "5a") must start a word of the name, so "5" does not find
/// `int_hyperdrive_size2_class5` through its symbol.
pub fn module_matches(symbol: &str, query: &str) -> bool {
    let text = module_search_text(symbol);
    let name = module(symbol).to_lowercase();
    let name_words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let symbol_query = commodity_key(query);
    let mut words = query.split_whitespace().peekable();
    if words.peek().is_none() {
        return false;
    }
    // A whole symbol typed or pasted matches itself.
    if symbol_query.contains('_') && commodity_key(symbol) == symbol_query {
        return true;
    }
    words.all(|w| {
        let w = w.to_lowercase();
        if w.chars().any(|c| c.is_ascii_digit()) {
            name_words.iter().any(|n| n.starts_with(&w))
        } else {
            text.contains(&w)
        }
    })
}

/// An allegiance: "Pilots' Federation" for `PilotsFederation`, "None" for an empty one
/// (the journal leaves it empty for unpopulated systems).
pub fn allegiance(code: &str) -> String {
    match code.trim() {
        "" => "None".into(),
        "PilotsFederation" => "Pilots' Federation".into(),
        other => tidy(other),
    }
}

/// A station type: "Odyssey settlement" for `OnFootSettlement`.
pub fn station_type(code: &str) -> String {
    let name = match code.trim() {
        "" => UNKNOWN,
        "Coriolis" => "Coriolis starport",
        "Orbis" => "Orbis starport",
        "Ocellus" => "Ocellus starport",
        "Bernal" => "Bernal starport",
        "Dodec" => "Dodec starport",
        "AsteroidBase" => "Asteroid base",
        "Outpost" => "Outpost",
        "CraterOutpost" => "Planetary outpost",
        "CraterPort" => "Planetary port",
        "SurfaceStation" => "Surface station",
        "DockablePlanetStation" => "Planetary station",
        "OnFootSettlement" => "Odyssey settlement",
        "FleetCarrier" => "Fleet carrier",
        "MegaShip" => "Megaship",
        "PlanetaryConstructionDepot" => "Planetary construction site",
        "SpaceConstructionDepot" => "Orbital construction site",
        "GameplayPOI" => "Point of interest",
        other => return tidy(other),
    };
    name.into()
}

/// The prefix the game puts before the name of a colonisation ship.
const COLONISATION_SHIP: &str = "$EXT_PANEL_ColonisationShip";

/// Whether a station's name marks it as a system colonisation ship
/// (`$EXT_PANEL_ColonisationShip; Solanas Depot`).
pub fn is_colonisation_ship(raw_name: &str) -> bool {
    raw_name.trim_start().starts_with(COLONISATION_SHIP)
}

/// A station's name without the game's internal prefix: "Solanas Depot" for
/// `$EXT_PANEL_ColonisationShip; Solanas Depot`, "Colonisation ship" when nothing follows.
/// Other `$…;` names ("$Operations_Runner_Name:#index=1;") read as their tidy form.
pub fn station_name(raw: &str) -> String {
    let raw = raw.trim();
    if !raw.starts_with('$') {
        return raw.to_string();
    }
    let (code, rest) = match raw.find(';') {
        Some(i) => (&raw[..i], raw[i + 1..].trim()),
        None => (raw, ""),
    };
    if !rest.is_empty() {
        return rest.to_string();
    }
    if code.starts_with(COLONISATION_SHIP) {
        return "Colonisation ship".into();
    }
    tidy(code)
}

/// A station's type as the site shows it: "Colonisation ship" for a station named so,
/// else [`station_type`].
pub fn station_kind(raw_name: &str, station_type_code: &str) -> String {
    if is_colonisation_ship(raw_name) {
        "Colonisation ship".into()
    } else {
        station_type(station_type_code)
    }
}

/// A star type as the journal writes it: "M red dwarf" for `M`, "Neutron star" for `N`,
/// "Red giant (M)" for `M_RedGiant`.
pub fn star_type(code: &str) -> String {
    let code = code.trim();
    let name = match code {
        "" => UNKNOWN,
        "O" => "O (blue-white star)",
        "B" => "B (blue-white star)",
        "A" => "A (blue-white star)",
        "F" => "F (white star)",
        "G" => "G (white-yellow star)",
        "K" => "K (yellow-orange star)",
        "M" => "M (red dwarf)",
        "L" => "L (brown dwarf)",
        "T" => "T (brown dwarf)",
        "Y" => "Y (brown dwarf)",
        "TTS" => "T Tauri star",
        "AeBe" => "Herbig Ae/Be star",
        "N" => "Neutron star",
        "H" => "Black hole",
        "SupermassiveBlackHole" => "Supermassive black hole",
        "X" => "Exotic star",
        "MS" => "MS-type star",
        "S" => "S-type star",
        "W" | "WN" | "WNC" | "WC" | "WO" => return format!("Wolf-Rayet star ({code})"),
        "C" | "CN" | "CJ" | "CH" | "CHd" | "CS" => return format!("Carbon star ({code})"),
        d if d.starts_with('D') => return format!("White dwarf ({d})"),
        other => {
            // `M_RedGiant`, `B_BlueWhiteSuperGiant`: the class, then the kind in words.
            if let Some((class, kind)) = other.split_once('_') {
                let kind = tidy(kind).to_lowercase().replace("blue white", "blue-white").replace("super giant", "supergiant");
                return format!("{} ({class})", capitalise_first(&kind));
            }
            return tidy(other);
        }
    };
    name.into()
}

/// A planet class as the journal writes it ("Sudarsky class I gas giant" stays), or
/// "Unknown" when the scan carried none.
pub fn planet_class(code: &str) -> String {
    let code = code.trim();
    if code.is_empty() {
        UNKNOWN.into()
    } else {
        capitalise_first(code)
    }
}

fn capitalise_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The fallback for a code no table names: the journal wrapping and category prefix
/// dropped, underscores and inner capitals made into spaces, the first letter capital.
/// `$economy_HighTech;` → "High Tech", `$SYSTEM_SECURITY_low;` → "Low",
/// `OnFootSettlement` → "On Foot Settlement", `lavianbrandy` → "Lavianbrandy".
pub fn tidy(code: &str) -> String {
    let code = code.trim();
    if code.is_empty() {
        return UNKNOWN.into();
    }
    let inner = code.trim_start_matches('$').trim_end_matches(';');
    // `:#index=1` and similar suffixes say which copy, not what it is.
    let inner = inner.split(":#").next().unwrap_or(inner);
    // A `$category_Value;` symbol names its value after the last underscore.
    let word = if code.starts_with('$') {
        let w = inner.rsplit('_').next().unwrap_or(inner);
        let w = if w.eq_ignore_ascii_case("name") {
            inner.rsplit('_').nth(1).unwrap_or(inner)
        } else {
            w
        };
        w.to_string()
    } else {
        inner.replace('_', " ")
    };
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for ch in word.chars() {
        // A capital after a small letter starts a new word ("HighTech" → "High Tech").
        if ch.is_uppercase() && prev.is_some_and(|p| p.is_lowercase()) && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(ch);
        prev = Some(ch);
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() {
        UNKNOWN.into()
    } else {
        capitalise_first(&out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_model_reads_as_one_without_the_table() {
        assert_eq!(ship("anacondamkii"), "Anaconda Mk II");
        assert_eq!(module("anacondamkii_armour_grade1_default"), "Grade 1 armour (Anaconda Mk II)");
    }

    #[test]
    fn tables_are_sorted_for_binary_search() {
        for table in [
            data::COMMODITY,
            data::COMMODITY_CATEGORY,
            data::ECONOMY,
            data::GOVERNMENT,
            data::SECURITY,
            data::HAPPINESS,
            data::MODULE,
            data::SHIP,
            data::MATERIAL,
        ] {
            assert!(table.windows(2).all(|w| w[0].0 < w[1].0), "unsorted near {:?}", table.first());
            assert!(table.iter().all(|(k, v)| !k.is_empty() && !v.is_empty() && !v.starts_with('$')));
        }
    }

    #[test]
    fn commodities_read_as_the_game_names_them() {
        assert_eq!(commodity("advancedmedicines"), "Advanced Medicines");
        assert_eq!(commodity("$AdvancedMedicines_Name;"), "Advanced Medicines");
        assert_eq!(commodity("gold"), "Gold");
        assert_eq!(commodity("fruitandvegetables"), "Fruit and Vegetables");
        assert_eq!(commodity("notacommodityatall"), "Notacommodityatall");
        assert_eq!(commodity(""), UNKNOWN);
        assert_eq!(commodity_category("$MARKET_category_metals;"), "Metals");
    }

    #[test]
    fn system_facts_read_as_words() {
        assert_eq!(economy("$economy_HighTech;"), "High Tech");
        assert_eq!(economy("$economy_hightech;"), "High Tech");
        assert_eq!(economy("$economy_Agri;"), "Agriculture");
        assert_eq!(economy("$economy_Unheardof;"), "Unheardof");
        assert_eq!(economy(""), UNKNOWN);
        assert_eq!(government("$government_Corporate;"), "Corporate");
        assert_eq!(government("$government_PrisonColony;"), "Prison colony");
        assert_eq!(security("$SYSTEM_SECURITY_low;"), "Low Security");
        assert_eq!(security("$GAlAXY_MAP_INFO_state_anarchy;"), "Anarchy");
        assert_eq!(security("$GALAXY_MAP_SECURITY_low_criminal;"), "Criminal");
        assert_eq!(happiness("$Faction_HappinessBand2;"), "Happy");
        assert_eq!(happiness("$Faction_HappinessBand5;"), "Happiness band 5");
        assert_eq!(allegiance(""), "None");
        assert_eq!(allegiance("PilotsFederation"), "Pilots' Federation");
    }

    #[test]
    fn stations_lose_internal_prefixes() {
        assert_eq!(station_name("$EXT_PANEL_ColonisationShip; Solanas Depot"), "Solanas Depot");
        assert_eq!(station_name("$EXT_PANEL_ColonisationShip:#index=1;"), "Colonisation ship");
        assert_eq!(station_name("$Operations_Runner_Name:#index=1;"), "Runner");
        assert_eq!(station_name("Abraham Lincoln"), "Abraham Lincoln");
        assert_eq!(station_kind("$EXT_PANEL_ColonisationShip; X", "SurfaceStation"), "Colonisation ship");
        assert_eq!(station_type("OnFootSettlement"), "Odyssey settlement");
        assert_eq!(station_type("SomethingNew"), "Something New");
    }

    #[test]
    fn modules_read_as_names_with_size_and_class() {
        assert_eq!(module_type("int_hyperdrive_size5_class5"), "int_hyperdrive");
        assert_eq!(module_type("Hpt_BeamLaser_Gimbal_Large"), "hpt_beamlaser");
        assert_eq!(module_type("anaconda_armour_grade3"), "armour_grade3");
        assert_eq!(module("int_hyperdrive_size5_class5"), "Frame Shift Drive 5A");
        assert_eq!(module("int_hyperdrive_overcharge_size5_class3"), "Frame Shift Drive (SCO) 5C");
        assert_eq!(module("hpt_beamlaser_gimbal_large"), "Beam Laser (gimballed, large)");
        assert_eq!(module("hpt_shieldbooster_size0_class5"), "Shield Booster 0A");
        assert_eq!(module("anaconda_armour_reactive"), "Reactive Surface Composite (Anaconda)");
        assert_eq!(module("type9_military_armour_grade2"), "Grade 2 armour (Type-10 Defender)");
        assert_eq!(module("int_passengercabin_size6_class3"), "Passenger Cabin 6C");
        assert_eq!(module("int_dronecontrol_fueltransfer_size1_class1"), "Dronecontrol fueltransfer 1E");
        assert_eq!(module(""), UNKNOWN);
    }

    #[test]
    fn module_search_matches_names_and_symbols() {
        assert!(module_matches("int_hyperdrive_size5_class5", "frame shift"));
        assert!(module_matches("int_hyperdrive_size5_class5", "Frame Shift Drive 5A"));
        assert!(module_matches("int_hyperdrive_size5_class5", "fsd 5a"));
        assert!(module_matches("int_hyperdrive_size5_class5", "hyperdrive"));
        assert!(!module_matches("int_hyperdrive_size5_class5", "frame shift 4a"));
        assert!(!module_matches("int_engine_size5_class5", "frame shift"));
        assert!(!module_matches("int_engine_size5_class5", "   "));
        assert!(!module_matches("int_hyperdrive_size2_class5", "frame shift 5"));
        assert!(module_matches("int_hyperdrive_size2_class5", "int_hyperdrive_size2_class5"));
    }

    #[test]
    fn stars_and_planets_read_as_words() {
        assert_eq!(star_type("M"), "M (red dwarf)");
        assert_eq!(star_type("N"), "Neutron star");
        assert_eq!(star_type("DAV"), "White dwarf (DAV)");
        assert_eq!(star_type("M_RedGiant"), "Red giant (M)");
        assert_eq!(star_type("B_BlueWhiteSuperGiant"), "Blue-white supergiant (B)");
        assert_eq!(star_type("WNC"), "Wolf-Rayet star (WNC)");
        assert_eq!(planet_class(""), UNKNOWN);
        assert_eq!(planet_class("Icy body"), "Icy body");
    }

    #[test]
    fn tidy_never_leaves_a_code() {
        for code in ["$economy_None;", "$x_y_name;", "OnFootSettlement", "a_b_c", "$;", ";", "  "] {
            let t = tidy(code);
            assert!(!t.is_empty() && !t.contains('$') && !t.contains(';'), "{code} → {t}");
        }
    }
}
