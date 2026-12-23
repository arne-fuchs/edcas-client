//! The ship as a link to EDSY (edsy.org), the ship planner: it reads a build from the part of the
//! address after `#`, which a browser keeps to itself and does not send to the site.
//!
//! Only the kind of ship, its modules and their engineering go in: no ship's name or number, no
//! engineer, no credits.

use std::io::Write;

use base64::Engine;
use serde_json::{json, Map, Value};

/// The keys kept of a module and of its engineering; the rest stays here.
const MODULE: [&str; 4] = ["Slot", "Item", "On", "Priority"];
const ENGINEERING: [&str; 5] = ["BlueprintName", "Level", "Quality", "ExperimentalEffect", "Modifiers"];

fn only(v: &Value, keys: &[&str]) -> Map<String, Value> {
    keys.iter().filter_map(|k| Some((k.to_string(), v.get(k)?.clone()))).collect()
}

/// What EDSY needs of a `Loadout` event.
pub fn build(loadout: &Value) -> Value {
    let modules = loadout["Modules"].as_array().map(Vec::as_slice).unwrap_or_default();
    let modules: Vec<Value> = modules
        .iter()
        .map(|m| {
            let mut kept = only(m, &MODULE);
            if m["Engineering"].is_object() {
                kept.insert("Engineering".into(), Value::Object(only(&m["Engineering"], &ENGINEERING)));
            }
            Value::Object(kept)
        })
        .collect();
    json!({ "event": "Loadout", "Ship": loadout["Ship"], "Modules": modules })
}

/// Puts the outcome of a roll (`EngineerCraft`) on the build's module.
pub fn roll(build: &mut Value, craft: &Value) {
    let modules = build["Modules"].as_array_mut().into_iter().flatten();
    for m in modules.filter(|m| m["Slot"] == craft["Slot"]) {
        m["Engineering"] = Value::Object(only(craft, &ENGINEERING));
    }
}

/// The address that opens the build.
pub fn link(build: &Value) -> std::io::Result<String> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(build.to_string().as_bytes())?;
    let data = base64::engine::general_purpose::URL_SAFE.encode(gz.finish()?);
    Ok(format!("https://edsy.org/#/I={}", data.replace('=', "%3D")))
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    #[test]
    fn a_link_holds_the_build_and_nothing_of_the_commander() {
        let loadout = json!({
            "timestamp": "2026-12-01T10:00:00Z", "event": "Loadout", "Ship": "python", "ShipID": 7, "ShipName": "Secret", "ShipIdent": "SE-01", "Rebuy": 5,
            "Modules": [{"Slot": "FrameShiftDrive", "Item": "int_hyperdrive_size5_class5", "On": true, "Priority": 0, "Value": 12345, "Health": 0.9,
                "Engineering": {"Engineer": "Felicity Farseer", "EngineerID": 300100, "BlueprintName": "FSD_LongRange", "Level": 4, "Quality": 1.0}}]
        });
        let mut b = build(&loadout);
        roll(&mut b, &json!({"event": "EngineerCraft", "Slot": "FrameShiftDrive", "Engineer": "Felicity Farseer", "BlueprintName": "FSD_LongRange", "Level": 5, "Quality": 0.4, "Ingredients": []}));
        let link = link(&b).unwrap();
        let data = link.strip_prefix("https://edsy.org/#/I=").unwrap().replace("%3D", "=");
        let bytes = base64::engine::general_purpose::URL_SAFE.decode(data).unwrap();
        let mut text = String::new();
        flate2::read::GzDecoder::new(bytes.as_slice()).read_to_string(&mut text).unwrap();
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back, b);
        assert_eq!((&back["Modules"][0]["Engineering"]["Level"], &back["Ship"]), (&json!(5), &json!("python")));
        for word in ["Secret", "SE-01", "Farseer", "12345", "ShipID", "Rebuy"] {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }
}
