//! `Loadout`: what a ship carries. The server keeps the newest of each ship to tell others what
//! commanders fit ([`crate::ship_builds`]); it never gives out one ship's.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Loadout {
    #[serde(rename = "timestamp")]
    pub timestamp: String,
    #[serde(rename = "Ship")]
    pub ship: String,
    #[serde(rename = "ShipID")]
    pub ship_id: i64,
    #[serde(rename = "ShipName", default)]
    pub ship_name: String,
    #[serde(rename = "ShipIdent", default)]
    pub ship_ident: String,
    #[serde(rename = "Modules", default)]
    pub modules: Vec<LoadoutModule>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LoadoutModule {
    #[serde(rename = "Item")]
    pub item: String,
    #[serde(rename = "Engineering", default)]
    pub engineering: Option<LoadoutEngineering>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LoadoutEngineering {
    #[serde(rename = "BlueprintName", default)]
    pub blueprint: String,
    #[serde(rename = "ExperimentalEffect", default)]
    pub effect: String,
}
