//! A system's scans for the explorer: the live system's from [`JournalData`], a past one's read
//! back from the journal files, and the body tree they make.

use super::*;

/// What the explorer shows of one system's scans: the current system's comes from the
/// live journal ([`SystemScans::of`]), a past one's from [`load_system_scans`].
#[derive(Clone, Default)]
pub struct SystemScans {
    pub bodies: Vec<BodyScan>,
    pub fss_signals: HashMap<i32, Vec<BodySignal>>,
    pub saa_data: HashMap<i32, SaaBodyData>,
    pub fss_body_count: Option<u32>,
    pub fss_non_body_count: Option<u32>,
    pub fss_all_bodies_found: bool,
    pub nav_beacon_bodies: Option<u32>,
    pub discovered_signals: Vec<DiscoveredSignal>,
}

impl SystemScans {
    /// The current system's, as the live journal has it.
    pub fn of(journal: &JournalData) -> Self {
        Self {
            bodies: journal.bodies.clone(),
            fss_signals: journal.fss_signals.clone(),
            saa_data: journal.saa_data.clone(),
            fss_body_count: journal.fss_body_count,
            fss_non_body_count: journal.fss_non_body_count,
            fss_all_bodies_found: journal.fss_all_bodies_found,
            nav_beacon_bodies: journal.nav_beacon_bodies,
            discovered_signals: journal.discovered_signals.clone(),
        }
    }
}

/// How many of the newest journals [`load_system_scans`] reads: the jump history only
/// reaches back a session or two.
pub(super) const SCANS_LOOKBACK: usize = 20;

/// A past system's scans, read back from the newest journals (oldest first, so a later
/// visit's scans win).
pub fn load_system_scans(dir: &Path, system_address: i64) -> SystemScans {
    let mut data = JournalData::new();
    let files: Vec<PathBuf> = find_all_journal_files(dir).into_iter().take(SCANS_LOOKBACK).collect();
    for file in files.iter().rev() {
        load_previous_scans_for_system(file, system_address, &mut data, None);
    }
    SystemScans {
        bodies: data.bodies,
        fss_signals: data.fss_signals,
        saa_data: data.saa_data,
        fss_body_count: data.fss_body_count,
        fss_non_body_count: data.fss_non_body_count,
        fss_all_bodies_found: data.fss_all_bodies_found,
        ..Default::default()
    }
}

pub(super) fn load_previous_scans_for_system(
    path: &Path,
    system_address: i64,
    data: &mut JournalData,
    upload_tx: Option<&mpsc::Sender<String>>,
) {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            error!("Failed to open previous journal file {}: {}", path.display(), e);
            return;
        }
    };

    let mut current_sys_addr: Option<i64> = None;
    let mut odyssey = data.pilot.odyssey;
    let reader = BufReader::new(file);
    for line in reader.lines().flatten() {
        let trimmed = line.trim().to_owned();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(tx) = upload_tx {
            if trimmed.len() <= 65_536 {
                let _ = tx.send(trimmed.clone());
            }
        }
        let value: serde_json::Value = match serde_json::from_str(&trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };
        match value["event"].as_str() {
            Some("LoadGame") => odyssey = value["Odyssey"].as_bool().unwrap_or(false),
            Some("SAAScanComplete") if value["SystemAddress"].as_i64() == Some(system_address) => {
                mark_mapped(&mut data.bodies, &value);
            }
            Some("Disembark") if value["SystemAddress"].as_i64() == Some(system_address) => {
                mark_footfall(&mut data.bodies, &value);
            }
            _ => {}
        }
        match JournalEvent::from_json(value) {
            Some(JournalEvent::FsdJump(e)) => {
                current_sys_addr = Some(e.system_address);
            }
            Some(JournalEvent::Location(e)) => {
                current_sys_addr = Some(e.system_address);
            }
            Some(JournalEvent::CarrierJump(e)) => {
                current_sys_addr = Some(e.system_address);
            }
            Some(JournalEvent::Scan(e)) if current_sys_addr == Some(system_address) => {
                upsert_body(&mut data.bodies, body_from_scan(&e, odyssey));
            }
            Some(JournalEvent::ScanBaryCentre(e)) if current_sys_addr == Some(system_address) => {
                if !data.bodies.iter().any(|b| b.body_id == e.body_id) {
                    let parents = e.parents.as_ref()
                        .map(|pv| pv.iter()
                            .filter_map(|p| p.parent_id().map(|pid| BodyParent {
                                body_id: pid,
                            }))
                            .collect())
                        .unwrap_or_default();
                    data.bodies.push(BodyScan {
                        body_id: e.body_id,
                        body_name: format!("{} Barycentre", e.star_system),
                        orbit: None,
                        planet_class: String::new(),
                        landable: false,
                        scan_type: "AutoScan".into(),
                        distance_from_arrival_ls: e.distance_from_arrival_ls,
                        radius: 0.0,
                        mass_em: 0.0,
                        surface_temperature: 0.0,
                        surface_gravity: 0.0,
                        tidal_lock: false,
                        volcanism: String::new(),
                        atmosphere: String::new(),
                        terraform_state: String::new(),
                        star_type: String::new(),
                        parents,
                        rings: vec![],
                        materials: vec![],
                        value: None,
                        mapped: None,
                        footfall: false,
                        composition: None,
                        discovery: None,
                        exo: None,
                    });
                }
            }
            Some(JournalEvent::FssDiscoveryScan(e)) if current_sys_addr == Some(system_address) => {
                data.fss_body_count = Some(e.body_count);
                data.fss_non_body_count = Some(e.non_body_count);
            }
            Some(JournalEvent::FssAllBodiesFound(_)) if current_sys_addr == Some(system_address) => {
                data.fss_all_bodies_found = true;
            }
            // Callers read the journals oldest first: a later scan replaces an earlier one.
            Some(JournalEvent::FssBodySignals(e)) if current_sys_addr == Some(system_address) => {
                data.fss_signals.insert(
                    e.body_id,
                    e.signals.iter().map(|s| BodySignal {
                        signal_type: s.signal_type.clone(),
                        signal_type_localised: s.signal_type_localised.clone(),
                        count: s.count,
                    }).collect(),
                );
            }
            Some(JournalEvent::SaaSignalsFound(e)) if current_sys_addr == Some(system_address) => {
                data.saa_data.insert(e.body_id, {
                    let signals = e.signals.iter().map(|s| BodySignal {
                        signal_type: s.signal_type.clone(),
                        signal_type_localised: s.signal_type_localised.clone(),
                        count: s.count,
                    }).collect();
                    let genuses = e.genuses.as_ref()
                        .map(|gv| gv.iter()
                            .map(|g| GenusSignal {
                                symbol: g.genus.clone(),
                                name: g.genus_localised.clone().unwrap_or_else(|| g.genus.trim_end_matches(';').replace('_', " ")),
                            })
                            .collect())
                        .unwrap_or_default();
                    SaaBodyData { signals, genuses }
                });
            }
            _ => {}
        }
    }
}

/// The part number of a journal's name (`Journal.<time>.02.log` is 2), 0 when it has none.
pub(super) fn journal_part(filename: &str) -> u32 {
    let parts: Vec<&str> = filename.split('.').collect();
    match parts.as_slice() {
        [_, _, part, "log"] => part.parse().unwrap_or(0),
        _ => 0,
    }
}

pub(super) fn parse_journal_timestamp(filename: &str) -> Option<u64> {
    // Journal.YYYY-MM-DDTHHMMSS.NN.log
    let parts: Vec<&str> = filename.split('.').collect();
    if parts.len() >= 3 && parts[0] == "Journal" && *parts.last()? == "log" {
        let d = parts[1]; // "YYYY-MM-DDTHHMMSS" (17 chars)
        if d.len() != 17 { return None; }
        let year: u64 = d[0..4].parse().ok()?;
        let month: u64 = d[5..7].parse().ok()?;
        let day: u64 = d[8..10].parse().ok()?;
        let hour: u64 = d[11..13].parse().ok()?;
        let min: u64 = d[13..15].parse().ok()?;
        let sec: u64 = d[15..17].parse().ok()?;
        Some(year * 10_000_000_000 + month * 100_000_000 + day * 1_000_000 + hour * 10_000 + min * 100 + sec)
    } else {
        None
    }
}

/// Builds the explorer's body tree via the shared parent→child builder in
/// `edcas_common::tree` (each body nests under the nearest ancestor present in the
/// set; roots and children sorted by body id), then adapts the generic nodes into
/// the explorer's [`TreeNode`].
pub fn build_body_tree(bodies: &[BodyScan]) -> Vec<TreeNode> {
    edcas_common::tree::build_forest(
        bodies.to_vec(),
        |b| b.body_id,
        |b| b.parents.iter().map(|p| p.body_id).collect(),
    )
    .into_iter()
    .map(convert_tree_node)
    .collect()
}

pub(super) fn convert_tree_node(n: edcas_common::tree::TreeNode<BodyScan>) -> TreeNode {
    TreeNode {
        name: n.item.body_name.clone(),
        body_id: n.item.body_id,
        children: n.children.into_iter().map(convert_tree_node).collect(),
        data: Some(n.item),
    }
}

#[derive(Clone)]
pub struct TreeNode {
    pub name: String,
    pub body_id: i32,
    pub children: Vec<TreeNode>,
    pub data: Option<BodyScan>,
}
