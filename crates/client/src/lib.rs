//! The EDCAS desktop client as a library; `main.rs` is the binary (CLI flags, logging, window).
//! Where things are (each module's own `//!` says more):
//!
//! - **Window and tabs:** `gui` (the eframe window, theme, widgets, keyboard), `app` (the tab
//!   bar and the state the tabs share), `views` (one module per tab: `views/<tab>.rs` holds its
//!   state and keys, `views/<tab>/gui.rs` draws it), `text`, `theme`, `event_shim`, `wake`.
//! - **Journals:** `journal_reader` (the commander's state, the reader thread), `journal_follow`,
//!   `body_finds`, `cartography`, `carrier_log`, `my_carriers`, `pins`, `todo`, `engineering_data`,
//!   `ship_upgrades` (what engineering each module could get).
//! - **Server and uploads:** `api_client` (the edcas REST API), `download`, `eddn` (EDDN
//!   uploader), `direct_upload` (the edcas upload); what may leave the machine is decided in
//!   `edcas_common::journal::privacy`.
//! - **Alerts:** `alerts`, `alert_service`, `tts` (voice), `activity` (what EDCAS does by itself).
//! - **Game graphics:** `shader_mods` (installs the 3DMigoto mods), `ground_tint` (writes the
//!   values the shaders read), `ground_detail`, `planet_clouds`, `planet_dust`,
//!   `weather` (wind and storms, for both), `post_effects`,
//!   `star_light`, `black_hole`, `info_panel`, `cuppy`, `game_graphics` (the game's graphics XML),
//!   `draw_distance` (the game's `LODDistanceScale` in its Custom fxcfg), `dxvk_config` (one line in the
//!   game folder's `dxvk.conf`, for games on DXVK), `thread_placement` (the switch for the DLL's
//!   placing of the game's threads), `diagnostics`.
//! - **Settings and updates:** `settings` (the settings file), `updater` (self-update with the
//!   signature check), `build_info`, `whats_new` (the "What's new" window's text, `CHANGES.md`,
//!   and the version the player last ran).

pub mod activity;
pub mod alert_service;
pub mod alerts;
pub mod api_client;
pub mod app;
pub mod body_finds;
pub mod build_info;
pub mod carrier_log;
pub mod cuppy;
pub mod cartography;
pub mod diagnostics;
pub mod direct_upload;
pub mod download;
pub mod draw_distance;
pub mod dxvk_config;
pub mod eddn;
pub mod game_graphics;
pub mod ground_detail;
pub mod ground_tint;
pub mod info_panel;
pub mod edsy;
pub mod engineering_data;
pub mod event_shim;
pub mod gui;
pub mod journal_follow;
pub mod journal_reader;
pub mod my_carriers;
pub mod pins;
pub mod planet_clouds;
pub mod planet_dust;
pub mod aurora;
pub mod post_effects;
pub mod settings;
pub mod shader_mods;
pub mod black_hole;
pub mod star_light;
pub mod text;
pub mod thread_placement;
pub mod theme;
pub mod ship_upgrades;
pub mod todo;
pub mod tts;
pub mod wake;
pub mod weather;
pub mod updater;
pub mod views;
pub mod whats_new;
