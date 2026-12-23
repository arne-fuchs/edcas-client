//! The game's companion files beside the journals (`Cargo.json`, `ModulesInfo.json`,
//! `Market.json`, `FCMaterials.json`, `ShipLocker.json`, `NavRoute.json`, `Status.json`), each
//! read whole into [`JournalData`]'s parts.

use super::*;

/// Apply `delta` to the entry named `name` in `list` (adding it if missing and
/// `delta` is positive), dropping the entry if its count reaches zero.
pub(super) fn adjust_material_count(list: &mut Vec<InventoryItem>, name: &str, name_localised: &str, delta: i32) {
    let lower = name.to_lowercase();
    if let Some(idx) = list.iter().position(|i| i.name.to_lowercase() == lower) {
        list[idx].count = (list[idx].count + delta).max(0);
        if list[idx].count == 0 {
            list.remove(idx);
        }
    } else if delta > 0 {
        list.push(InventoryItem {
            name: name.to_string(),
            localised: if name_localised.is_empty() { name.to_string() } else { name_localised.to_string() },
            count: delta,
        });
    }
}

/// On-foot inventory files (Backpack.json/ShipLocker.json) list one entry per
/// pickup rather than per material — mission-reward materials in particular
/// show up as many separate `Count:1` entries sharing the same `Name`. Merge
/// those into one entry per material so counts (and have-counts derived from
/// them) reflect the true total instead of just the first entry found.
pub(super) fn parse_inventory_array(arr: &serde_json::Value) -> Vec<InventoryItem> {
    let mut merged: Vec<InventoryItem> = Vec::new();
    if let Some(items) = arr.as_array() {
        for item in items {
            let Some(name) = item.get("Name").and_then(|v| v.as_str()) else { continue };
            let localised = item.get("Name_Localised")
                .and_then(|v| v.as_str())
                .unwrap_or(name)
                .to_owned();
            let count = item.get("Count").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            if let Some(existing) = merged.iter_mut().find(|i| i.name == name) {
                existing.count += count;
            } else {
                merged.push(InventoryItem { name: name.to_owned(), localised, count });
            }
        }
    }
    merged
}

pub(super) fn load_cargo_file(path: &Path, data: &mut JournalData) {
    let Ok(content) = std::fs::read_to_string(path) else { return };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) else { return };
    data.cargo = v["Inventory"].as_array()
        .map(|items| items.iter().filter_map(|item| {
            let name = item.get("Name")?.as_str()?.to_owned();
            let localised = item.get("Name_Localised")
                .and_then(|v| v.as_str())
                .unwrap_or(&name)
                .to_owned();
            let count = item.get("Count").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let stolen = item.get("Stolen").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            Some(CargoItem { name, localised, count, stolen })
        }).collect())
        .unwrap_or_default();
}

pub(super) fn load_modules_file(path: &Path, data: &mut JournalData) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    let Some(arr) = v["Modules"].as_array() else { return };
    data.modules_info = arr.iter().map(|m| ShipModule {
        slot:     m["Slot"].as_str().unwrap_or("").to_string(),
        item:     m["Item"].as_str().unwrap_or("").to_string(),
        power:    m["Power"].as_f64().unwrap_or(0.0) as f32,
        priority: m["Priority"].as_u64().unwrap_or(0) as u8,
        health: None,
        value: None,
        engineering: None,
    }).collect();
    data.merge_modules();
}

pub(super) fn parse_suit_name(raw: &str) -> (String, u8) {
    let grade = raw.find("_class")
        .and_then(|i| raw[i + 6..].parse::<u8>().ok())
        .unwrap_or(1);
    let base = raw.find("_class").map(|i| &raw[..i]).unwrap_or(raw);
    let suit_type = match base {
        "explorationsuit" => "Artemis Suit",
        "utilitysuit"     => "Maverick Suit",
        "tacticalsuit"    => "Dominator Suit",
        other             => other,
    };
    (suit_type.to_string(), grade)
}

pub(super) fn format_suit_mod(raw: &str) -> String {
    let stripped = raw.strip_prefix("suit_")
        .or_else(|| raw.strip_prefix("wpn_mod_"))
        .unwrap_or(raw);
    stripped.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn parse_engineering(v: &serde_json::Value) -> Option<EngineeringData> {
    if !v.is_object() {
        return None;
    }
    let raw_exp = v["ExperimentalEffect_Localised"].as_str()
        .filter(|s| !s.is_empty() && !s.starts_with('$'))
        .or_else(|| v["ExperimentalEffect"].as_str().filter(|s| !s.is_empty()))
        .unwrap_or("")
        .to_string();
    let experimental = if raw_exp.starts_with("special_") {
        // e.g. "special_weapon_efficient" -> "Weapon Efficient"
        let body = raw_exp.trim_start_matches("special_").trim_end_matches("_name");
        body.split('_')
            .map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        raw_exp
    };

    let modifiers = v["Modifiers"].as_array()
        .map(|arr| arr.iter().map(|m| EngineeringModifier {
            label:          camel_to_words(m["Label"].as_str().unwrap_or("")),
            value:          m["Value"].as_f64().unwrap_or(0.0) as f32,
            original_value: m["OriginalValue"].as_f64().unwrap_or(0.0) as f32,
            less_is_good:   m["LessIsGood"].as_i64().unwrap_or(0) != 0,
        }).collect())
        .unwrap_or_default();

    Some(EngineeringData {
        blueprint:    format_blueprint(v["BlueprintName"].as_str().unwrap_or("")),
        blueprint_code: v["BlueprintName"].as_str().unwrap_or("").to_string(),
        quality:      v["Quality"].as_f64().unwrap_or(1.0) as f32,
        effect_code:  v["ExperimentalEffect"].as_str().unwrap_or("").to_string(),
        level:        v["Level"].as_u64().unwrap_or(0) as u8,
        engineer:     v["Engineer"].as_str().unwrap_or("").to_string(),
        experimental,
        modifiers,
    })
}

/// The engineers an `EngineerProgress` tells of: all of them at the start of a session, later the
/// one whose standing changed.
pub(super) fn engineer_standings(v: &serde_json::Value) -> Vec<(String, EngineerStanding)> {
    v["Engineers"]
        .as_array()
        .map_or(std::slice::from_ref(v), Vec::as_slice)
        .iter()
        .filter_map(|e| {
            let standing = EngineerStanding { progress: e["Progress"].as_str()?.to_string(), rank: e["Rank"].as_u64().unwrap_or(0) as u8 };
            Some((e["Engineer"].as_str()?.to_string(), standing))
        })
        .collect()
}

pub(super) fn parse_stored_modules(v: &serde_json::Value) -> Vec<StoredModule> {
    let items = v["Items"].as_array().map(Vec::as_slice).unwrap_or_default();
    items
        .iter()
        .map(|i| StoredModule {
            item: i["Name"].as_str().unwrap_or("").trim_start_matches('$').trim_end_matches(';').trim_end_matches("_name").to_lowercase(),
            system: i["StarSystem"].as_str().unwrap_or("").to_string(),
            engineering: i["EngineerModifications"]
                .as_str()
                .map(|b| (b.to_string(), i["Level"].as_u64().unwrap_or(0) as u8, i["Quality"].as_f64().unwrap_or(1.0) as f32)),
        })
        .collect()
}

pub(super) fn format_blueprint(raw: &str) -> String {
    let name = raw.find('_').map(|i| &raw[i + 1..]).unwrap_or(raw);
    camel_to_words(name)
}

pub(super) fn camel_to_words(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.char_indices() {
        if i > 0 && ch.is_uppercase() {
            // insert space before a capital that follows a lowercase letter
            let prev = s[..i].chars().last().unwrap_or(' ');
            if prev.is_lowercase() {
                out.push(' ');
            }
        }
        out.push(ch);
    }
    out
}

pub(super) fn load_fc_materials_file(path: &Path) -> Option<(i64, Vec<(String, i32)>)> {
    let content = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&content).ok()?;
    let market_id = v["MarketID"].as_i64()?;
    let items: Vec<(String, i32)> = v["Items"].as_array()?
        .iter()
        .filter_map(|item| {
            let stock = item["Stock"].as_i64().unwrap_or(0) as i32;
            if stock <= 0 { return None; }
            let name = item["Name_Localised"].as_str()
                .or_else(|| item["Name"].as_str())
                .map(|s| s.trim_start_matches('$').trim_end_matches("_name;").trim_end_matches(';').to_string())
                .unwrap_or_default();
            if name.is_empty() { return None; }
            Some((name, stock))
        })
        .collect();
    Some((market_id, items))
}

pub(super) fn load_market_file(path: &Path) -> Option<(i64, Vec<edcas_common::api::CommodityResponse>)> {
    let content = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&content).ok()?;
    let market_id = v["MarketID"].as_i64()?;
    let items = v["Items"].as_array()?;
    let commodities: Vec<edcas_common::api::CommodityResponse> = items.iter().filter_map(|item| {
        let name = item["Name"].as_str()
            .map(|s| s.trim_start_matches('$').trim_end_matches("_name;").to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| item["Name_Localised"].as_str().filter(|s| !s.is_empty()).map(|s| s.to_string()))
            .unwrap_or_default();
        if name.is_empty() { return None; }
        Some(edcas_common::api::CommodityResponse {
            name,
            mean_price: item["MeanPrice"].as_i64().unwrap_or(0) as i32,
            buy_price:  item["BuyPrice"].as_i64().unwrap_or(0) as i32,
            stock:      item["Stock"].as_i64().unwrap_or(0) as i32,
            sell_price: item["SellPrice"].as_i64().unwrap_or(0) as i32,
            demand:     item["Demand"].as_i64().unwrap_or(0) as i32,
        })
    }).collect();
    if commodities.is_empty() { return None; }
    Some((market_id, commodities))
}

pub(super) fn load_onfoot_file(path: &Path) -> OnFootInventory {
    let Ok(content) = std::fs::read_to_string(path) else { return OnFootInventory::default() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) else { return OnFootInventory::default() };
    OnFootInventory {
        items: parse_inventory_array(&v["Items"]),
        components: parse_inventory_array(&v["Components"]),
        consumables: parse_inventory_array(&v["Consumables"]),
        data: parse_inventory_array(&v["Data"]),
    }
}

/// Parses `Status.json` (live ship/on-foot telemetry) into a [`StatusData`] snapshot.
/// Returns `None` if the file is missing or unparseable so the previous snapshot is kept.
/// The samples of one species taken so far (one or two; the third finishes it), with where
/// each was taken, for the distance the next one needs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sampling {
    /// The genus' and the species' codex symbols.
    pub genus: String,
    pub species: String,
    /// The species in the game's language.
    pub name: String,
    pub body_id: Option<i32>,
    /// Latitude and longitude in degrees of each sample whose place was known (none for
    /// samples taken before EDCAS ran).
    pub points: Vec<[f64; 2]>,
}

/// Where on a body the commander stands and the way they face.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    /// Degrees.
    pub latitude: f64,
    pub longitude: f64,
    /// Degrees, 0 north, 90 east.
    pub heading: f32,
    /// The body's radius in metres; 0 when the game gave none.
    pub radius: f64,
}

/// One system of the plotted route.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RouteStop {
    pub name: String,
    pub system_address: i64,
    /// The main star's class as the game names it ("K", "TTS", "N").
    pub star_class: String,
    /// Galactic coordinates in ly.
    pub pos: [f32; 3],
}

/// The route in `NavRoute.json`; empty when there is none (cleared, or no file).
pub(super) fn load_route_file(path: &Path) -> Vec<RouteStop> {
    let Some(v) = std::fs::read_to_string(path).ok().and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok()) else { return Vec::new() };
    let stop = |s: &serde_json::Value| {
        let pos = s["StarPos"].as_array()?;
        Some(RouteStop {
            name: s["StarSystem"].as_str()?.to_string(),
            system_address: s["SystemAddress"].as_i64()?,
            star_class: s["StarClass"].as_str().unwrap_or_default().to_string(),
            pos: std::array::from_fn(|i| pos.get(i).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32),
        })
    };
    v["Route"].as_array().map(|r| r.iter().filter_map(stop).collect()).unwrap_or_default()
}

pub(super) fn load_status_file(path: &Path) -> Option<StatusData> {
    let content = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&content).ok()?;
    let pips = v["Pips"].as_array();
    let pip = |i: usize| pips.and_then(|p| p.get(i)).and_then(|x| x.as_u64()).unwrap_or(0) as u8;
    let opt_f32 = |key: &str| v[key].as_f64().map(|n| n as f32);
    Some(StatusData {
        valid: true,
        flags: v["Flags"].as_u64().unwrap_or(0) as u32,
        flags2: v["Flags2"].as_u64().unwrap_or(0) as u32,
        pips_sys: pip(0),
        pips_eng: pip(1),
        pips_wep: pip(2),
        firegroup: v["FireGroup"].as_u64().unwrap_or(0) as u8,
        gui_focus: v["GuiFocus"].as_u64().unwrap_or(0).min(255) as u8,
        fuel_main: v["Fuel"]["FuelMain"].as_f64().unwrap_or(0.0) as f32,
        fuel_known: v["Fuel"]["FuelMain"].is_number(),
        cargo_tons: v["Cargo"].as_f64().unwrap_or(0.0) as f32,
        legal_state: v["LegalState"].as_str().unwrap_or("").to_string(),
        balance: v["Balance"].as_i64(),
        body_name: v["BodyName"].as_str().unwrap_or("").to_string(),
        altitude: v["Altitude"].as_f64(),
        latitude: v["Latitude"].as_f64(),
        longitude: v["Longitude"].as_f64(),
        heading: opt_f32("Heading"),
        planet_radius: v["PlanetRadius"].as_f64(),
        destination: v["Destination"]["Name"].as_str().unwrap_or("").to_string(),
        destination_system: v["Destination"]["System"].as_i64().unwrap_or(0),
        destination_body: v["Destination"]["Body"].as_i64().unwrap_or(0) as i32,
        health: opt_f32("Health"),
        oxygen: opt_f32("Oxygen"),
        temperature_k: opt_f32("Temperature"),
        gravity: opt_f32("Gravity"),
        // Set by the caller, which tracks the fresh-read counter across polls.
        status_seq: 0,
    })
}
