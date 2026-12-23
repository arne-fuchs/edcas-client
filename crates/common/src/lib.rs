//! What the client, the server and the web site share.
//!
//! - `journal`: the journal events EDCAS reads (`JournalEvent`), their validation, and
//!   `journal::privacy`, which decides what of an entry may leave the player's computer.
//! - `api`: the JSON of the server's REST API (`/api/v1/...`), request and response types.
//! - `names` (+ generated `names_data`): game codes as the names players see.
//! - `codex`: codex entries, regions, Guardian and Thargoid sites, the codex pages' texts and art.
//! - `exobiology`, `exploration`: which species a body can carry; credit values of scans.
//! - `tech_broker`: technology broker types (confirmed or likely per station) and what
//!   brokers sell, from `data/tech_broker.json`.
//! - `engineering`: ship blueprints and experimental effects: cost, engineers, what they change,
//!   from `data/engineering.json`.
//! - `material_trader`: material trader kinds (confirmed or likely per station).
//! - `station_service`: the station services the services search offers, by the game's names.
//! - `system_address`, `tree`, `format`: system-address geometry, body trees, display formatting.

pub mod api;
pub mod codex;
pub mod engineering;
pub mod exobiology;
pub mod exploration;
pub mod format;
pub mod journal;
pub mod material_exchange;
pub mod material_trader;
pub mod names;
mod names_data;
pub mod ship_builds;
pub mod station_service;
pub mod system_address;
pub mod tech_broker;
pub mod tree;
