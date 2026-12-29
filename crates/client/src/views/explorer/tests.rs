use super::*;

fn node(body_id: i32, name: &str, dist: f32, star: bool, children: Vec<TreeNode>) -> TreeNode {
    let landable = name.ends_with(" a");
    TreeNode {
        name: name.into(),
        body_id,
        children,
        data: Some(BodyScan {
            orbit: None,
            body_id,
            body_name: name.into(),
            planet_class: if star { String::new() } else { "Icy body".into() },
            landable,
            scan_type: String::new(),
            distance_from_arrival_ls: dist,
            distance_unknown: false,
            radius: 0.0,
            mass_em: 0.0,
            surface_temperature: 0.0,
            surface_gravity: 0.0,
            tidal_lock: false,
            rotation_period: 0.0,
            volcanism: String::new(),
            atmosphere: String::new(),
            terraform_state: String::new(),
            star_type: if star { "M".into() } else { String::new() },
            parents: Vec::new(),
            rings: Vec::new(),
            materials: Vec::new(),
            value: None,
            mapped: None,
            footfall: false,
            composition: None,
            discovery: None,
            exo: None,
        }),
    }
}

fn station(market_id: i64, name: &str, station_type: &str, dist: f32) -> StationData {
    station_from_api(&StationSearchResult {
        market_id,
        system_address: 0,
        system_name: String::new(),
        name: name.into(),
        carrier_name: None,
        station_type: Some(station_type.into()),
        dist_from_star_ls: Some(dist),
        updated_at: Default::default(),
    })
}

fn signal(name: &str, signal_type: &str) -> DiscoveredSignal {
    DiscoveredSignal {
        display_name: name.into(),
        signal_type: Some(signal_type.into()),
        uss_type: None,
        spawning_state: None,
        spawning_faction: None,
        threat_level: None,
        time_remaining: None,
        is_station: false,
        body_id: None,
    }
}

fn scan_line(body_id: i32, name: &str, scan_type: &str, parent: Option<i32>) -> String {
    let parents = parent.map_or(String::new(), |p| format!(r#""Parents":[ {{"Star":{p}}} ], "#));
    let kind = if parent.is_some() { r#""PlanetClass":"Icy body", "MassEM":0.1"# } else { r#""StarType":"M", "StellarMass":0.4"# };
    format!(
        r#"{{ "timestamp":"2026-10-13T09:00:00Z", "event":"Scan", "ScanType":"{scan_type}", "BodyName":"{name}", "BodyID":{body_id}, {parents}"StarSystem":"Oochont", "SystemAddress":42, "DistanceFromArrivalLS":{body_id}.0, {kind}, "WasDiscovered":true, "WasMapped":false }}"#
    )
}

#[test]
fn the_selection_follows_the_newest_fss_scan() {
    let mut journal = JournalData::new();
    journal.process_line(r#"{ "timestamp":"2026-10-13T09:00:00Z", "event":"FSDJump", "StarSystem":"Oochont", "SystemAddress":42, "StarPos":[0.0,0.0,0.0], "Population":0 }"#);
    journal.process_line(&scan_line(0, "Oochont A", "AutoScan", None));
    journal.process_line(&scan_line(3, "Oochont 1", "Detailed", Some(0)));
    journal.process_line(&scan_line(5, "Oochont 2", "Detailed", Some(0)));
    let mut view = ExplorerView::new();
    view.update(&journal);
    let selected = |v: &ExplorerView| v.flat_nodes[v.selected_idx].body_id;
    assert_eq!(selected(&view), 5);

    // The commander moves on; an AutoScan doesn't take the selection away…
    view.selected_idx = view.body_row(0).unwrap();
    journal.process_line(&scan_line(4, "Oochont 1 a", "AutoScan", Some(0)));
    view.update(&journal);
    assert_eq!(selected(&view), 0);
    // …the next FSS scan does, even into a folded subtree.
    view.collapsed.insert(0);
    journal.process_line(&scan_line(3, "Oochont 1", "Detailed", Some(0)));
    view.update(&journal);
    assert_eq!(selected(&view), 3);
}

#[test]
fn the_selection_follows_the_body_targeted_or_approached_in_the_game() {
    let mut journal = JournalData::new();
    journal.process_line(r#"{ "timestamp":"2026-10-13T09:00:00Z", "event":"FSDJump", "StarSystem":"Oochont", "SystemAddress":42, "StarPos":[0.0,0.0,0.0], "Population":0 }"#);
    journal.process_line(&scan_line(0, "Oochont A", "AutoScan", None));
    journal.process_line(&scan_line(3, "Oochont 1", "AutoScan", Some(0)));
    journal.process_line(&scan_line(5, "Oochont 2", "AutoScan", Some(0)));
    let mut view = ExplorerView::new();
    view.update(&journal);
    let selected = |v: &ExplorerView| v.flat_nodes[v.selected_idx].body_id;
    let target = |system: i64, body: i32, name: &str| crate::journal_reader::StatusData {
        valid: true,
        destination_system: system,
        destination_body: body,
        destination: name.to_string(),
        ..Default::default()
    };

    // Targeting a body in the game selects it…
    journal.take_status(target(42, 5, "Oochont 2"));
    view.update(&journal);
    assert_eq!(selected(&view), 5);
    // …once: a status poll with the same target leaves the commander's own pick alone.
    view.selected_idx = view.body_row(0).unwrap();
    journal.take_status(target(42, 5, "Oochont 2"));
    view.update(&journal);
    assert_eq!(selected(&view), 0);
    // A station or another system's body is no body here.
    journal.take_status(target(42, 3, "Some Orbital"));
    journal.take_status(target(7, 3, "Oochont 1"));
    view.update(&journal);
    assert_eq!(selected(&view), 0);

    journal.process_line(r#"{ "timestamp":"2026-10-13T09:01:00Z", "event":"ApproachBody", "StarSystem":"Oochont", "SystemAddress":42, "Body":"Oochont 1", "BodyID":3 }"#);
    view.update(&journal);
    assert_eq!(selected(&view), 3);

    journal.process_line(r#"{ "timestamp":"2026-10-13T09:02:00Z", "event":"SupercruiseExit", "StarSystem":"Oochont", "SystemAddress":42, "Body":"Oochont 2", "BodyID":5, "BodyType":"Planet" }"#);
    view.update(&journal);
    assert_eq!(selected(&view), 5);
}

/// Antliae Sector KM-W c1-25 as the server knows it: A 5 and A 6 1.5 Ls apart, A 8 with a
/// moon 0.4 Ls from it.
fn system() -> Vec<TreeNode> {
    vec![node(1, "A", 0.0, true, vec![
        node(5, "A 3", 358.1, false, vec![]),
        node(7, "A 5", 617.0, false, vec![]),
        node(8, "A 6", 618.5, false, vec![]),
        node(10, "A 8", 1935.9, false, vec![node(11, "A 8 a", 1935.5, false, vec![])]),
    ])]
}

#[test]
fn stations_go_to_the_nearest_body() {
    let stations = [
        station(1, "Selous Legacy", "Outpost", 357.8),
        station(2, "Planetary Construction Site: Stebbins Gateway", "PlanetaryConstructionDepot", 1935.6),
        station(3, "Far Away", "Coriolis", 5000.0),
    ];
    let (placed, _) = place_in_tree(&system(), &stations, &[]);
    let host = |id: i64| placed.iter().find(|s| s.market_id == id).unwrap().host_body_id;
    assert_eq!(host(1), Some(5));
    // Within tolerance of both A 8 and A 8 a: the closer one, not the first one walked.
    assert_eq!(host(2), Some(11));
    assert_eq!(host(3), None);
}

#[test]
fn settlements_only_sit_on_landable_bodies() {
    // Nearer to A 8 (an icy giant here) than to its landable moon A 8 a.
    let stations = [station(1, "Gowon Drilling Base", "OnFootSettlement", 1935.8)];
    let (placed, _) = place_in_tree(&system(), &stations, &[]);
    assert_eq!(placed[0].host_body_id, Some(11));
}

#[test]
fn finished_colony_signal_takes_its_construction_site_position() {
    let stations = [station(1, "Orbital Construction Site: Thirsk City", "SpaceConstructionDepot", 618.2)];
    let signals = [signal("Thirsk City", "Installation"), signal("Collins Terminal", "Installation")];
    let (placed, signals) = place_in_tree(&system(), &stations, &signals);
    assert!(placed.is_empty(), "the finished site is no longer listed");
    assert_eq!(signals[0].body_id, Some(8));
    assert_eq!(signals[1].body_id, None, "no station data, stays a system signal");
}

// Hegoea EN-F b39-0 B 6, 2026-10-14: 2 biological signals and 11 mining sites.
#[test]
fn mining_sites_stay_out_of_the_tree() {
    let mut journal = JournalData::new();
    journal.process_line(r#"{ "timestamp":"2026-10-13T09:00:00Z", "event":"FSDJump", "StarSystem":"Oochont", "SystemAddress":42, "StarPos":[0.0,0.0,0.0], "Population":0 }"#);
    journal.process_line(&scan_line(0, "Oochont A", "AutoScan", None));
    journal.process_line(&scan_line(3, "Oochont 1", "Detailed", Some(0)));
    journal.process_line(r#"{ "timestamp":"2026-10-13T09:01:00Z", "event":"SAASignalsFound", "BodyName":"Oochont 1", "SystemAddress":42, "BodyID":3, "Signals":[ { "Type":"$SAA_SignalType_Biological;", "Type_Localised":"Biologisch", "Count":2 }, { "Type":"$PlanetaryMiningLocation_Name;", "Type_Localised":"Planetarer Abbaustandort", "Count":11 } ], "Genuses":[] }"#);
    let mut view = ExplorerView::new();
    view.update(&journal);
    let signals: Vec<&str> = view
        .flat_nodes
        .iter()
        .filter(|n| matches!(n.node_type, NodeType::BodySignal(_)))
        .map(|n| n.short_name.as_str())
        .collect();
    assert_eq!(signals.len(), 1);
    assert!(!signals[0].contains("Abbaustandort"));
    // The body's details still have them.
    assert_eq!(journal.saa_data[&3].signals.len(), 2);
}

#[test]
fn station_signals_are_covered_by_their_station_row() {
    let stations = [station(1, "Selous Legacy", "Outpost", 357.8), station(2, "Q2K-BHB", "FleetCarrier", 0.0)];
    assert!(is_known_station_signal(&signal("Selous Legacy", "Outpost"), &stations));
    assert!(is_known_station_signal(&signal("FUXBAU Q2K-BHB", "FleetCarrier"), &stations));
    assert!(!is_known_station_signal(&signal("Kushida Town", "Installation"), &stations));
}
