use super::*;

#[test]
fn commodities_starting_with_the_text_come_first() {
    let mut view = SearchView::new();
    view.query = "trit".into();
    assert_eq!(view.commodity_matches(5).first(), Some(&"Tritium"));
    view.query = "metal".into();
    let hits = view.commodity_matches(30);
    assert!(hits.iter().all(|h| h.to_lowercase().contains("metal")));
}

#[test]
fn modules_match_anywhere_in_the_symbol_most_stocked_first() {
    let mut view = SearchView::new();
    view.modules = vec![
        OutfittingModuleInfo { name: "Hpt_railgun_fixed_small".into(), category: None, market_count: 3 },
        OutfittingModuleInfo { name: "Hpt_railgun_fixed_medium".into(), category: None, market_count: 9 },
        OutfittingModuleInfo { name: "Int_cargorack_size2_class1".into(), category: None, market_count: 40 },
    ];
    view.query = "RAILGUN".into();
    let names: Vec<&str> = view.module_matches(5).iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Hpt_railgun_fixed_medium", "Hpt_railgun_fixed_small"]);
    view.query = "railgun medium".into();
    let names: Vec<&str> = view.module_matches(5).iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Hpt_railgun_fixed_medium"]);
}

#[test]
fn star_groups_get_readable_labels() {
    assert_eq!(group_label("scoopable"), "Scoopable (KGBFOAM)");
    assert_eq!(group_label("wolf_rayet"), "Wolf-Rayet");
    assert_eq!(group_label("s_type"), "S-type");
    assert_eq!(group_label("white_dwarf"), "White dwarf");
    // A group the server adds later still reads well.
    assert_eq!(group_label("dark_matter"), "Dark matter");
    assert_eq!(StarChoice::Type("M_RedGiant".into()).label(), "M_RedGiant");
}

#[test]
fn main_star_only_is_on_for_scooping_and_boosting() {
    assert!(StarChoice::Group("scoopable".into()).main_star_default());
    assert!(StarChoice::Group("neutron".into()).main_star_default());
    for t in ["O", "B", "A", "F", "G", "K", "M", "N", "k"] {
        assert!(StarChoice::Type(t.into()).main_star_default(), "{t}");
    }
    assert!(!StarChoice::Group("carbon".into()).main_star_default());
    assert!(!StarChoice::Group("black_hole".into()).main_star_default());
    for t in ["M_RedGiant", "MS", "DA", "CN", "H"] {
        assert!(!StarChoice::Type(t.into()).main_star_default(), "{t}");
    }
}

#[test]
fn current_system_is_offered_where_the_field_takes_a_system() {
    let offered: Vec<SearchTab> = SearchTab::TABS.iter().copied().filter(|t| t.takes_system()).collect();
    assert_eq!(offered, [SearchTab::All, SearchTab::Systems, SearchTab::Stars, SearchTab::Bodies]);
}

#[test]
fn the_picker_lists_groups_then_types_each_in_alphabetical_order() {
    use edcas_common::api::CountEntry;
    let catalog = StarTypeCatalog {
        groups: vec![
            StarTypeGroup { name: "carbon".into(), types: vec!["C".into()] },
            StarTypeGroup { name: "new_kind".into(), types: vec![] },
            StarTypeGroup { name: "neutron".into(), types: vec!["N".into()] },
            StarTypeGroup { name: "scoopable".into(), types: vec!["M".into()] },
        ],
        // As the server sends them: by count.
        types: vec![
            CountEntry { label: "M".into(), count: 3_291_770 },
            CountEntry { label: "N".into(), count: 540_566 },
            CountEntry { label: "AeBe".into(), count: 13_067 },
            CountEntry { label: "DA".into(), count: 8_712 },
            CountEntry { label: "A_BlueWhiteSuperGiant".into(), count: 1_328 },
            CountEntry { label: "D".into(), count: 10 },
            CountEntry { label: "A".into(), count: 309_151 },
        ],
        sizes: vec![],
        computed_at: None,
    };
    let tokens: Vec<(String, Option<i64>)> =
        star_choices(Some(&catalog)).into_iter().map(|(c, n)| (c.token().unwrap_or("(any)").to_string(), n)).collect();
    assert_eq!(
        tokens,
        [
            ("(any)".into(), None),
            // By the label shown: Carbon, Neutron, New kind, Scoopable (KGBFOAM).
            ("carbon".into(), None),
            ("neutron".into(), None),
            ("new_kind".into(), None),
            ("scoopable".into(), None),
            ("A".into(), Some(309_151)),
            ("A_BlueWhiteSuperGiant".into(), Some(1_328)),
            ("AeBe".into(), Some(13_067)),
            ("D".into(), Some(10)),
            ("DA".into(), Some(8_712)),
            ("M".into(), Some(3_291_770)),
            ("N".into(), Some(540_566)),
        ]
    );
    // Without the server's list: the known groups, nothing else.
    let fallback = star_choices(None);
    assert_eq!(fallback.len(), 1 + STAR_GROUP_LABELS.len());
    assert_eq!(fallback[0].0, StarChoice::Any);
    assert_eq!(fallback[1].0, StarChoice::Group("black_hole".into()));
    assert!(fallback[1..].iter().all(|(c, n)| matches!(c, StarChoice::Group(_)) && n.is_none()));
}

#[test]
fn star_query_carries_only_what_is_set() {
    let n = StarChoice::Group("neutron".into());
    let q = star_query(&n, None, " Sol ", true, "", 25).unwrap();
    assert_eq!(
        q,
        [("reference_system", "Sol".into()), ("limit", "25".into()), ("star_type", "neutron".into()), ("main_star", "true".into())]
    );
    let q = star_query(&StarChoice::Type("CN".into()), None, "Sol", false, " 500 ly", 25).unwrap();
    assert_eq!(q.last(), Some(&("max_distance", "500".to_string())));
    assert!(!q.iter().any(|(k, _)| *k == "main_star"));
    assert_eq!(star_query(&n, None, "Sol", false, "12,5", 25).unwrap().last(), Some(&("max_distance", "12.5".to_string())));
    assert!(star_query(&n, None, "Sol", false, "far", 25).unwrap_err().contains("far"));
    assert!(star_query(&n, None, "Sol", false, "1,000", 25).unwrap_err().contains("without separators"));
    assert!(star_query(&n, None, "  ", false, "", 25).unwrap_err().contains("current system"));
}

#[test]
fn any_kind_searches_by_size_only() {
    let q = star_query(&StarChoice::Any, Some("supergiant"), "Sol", false, "", 25).unwrap();
    assert_eq!(q, [("reference_system", "Sol".into()), ("limit", "25".into()), ("size", "supergiant".into())]);
    assert!(star_query(&StarChoice::Any, None, "Sol", false, "", 25).unwrap_err().contains("size"));
    let g = star_query(&StarChoice::Type("G".into()), Some("giant"), "Sol", false, "", 25).unwrap();
    assert!(g.contains(&("star_type", "G".into())) && g.contains(&("size", "giant".into())));
    assert_eq!(star_search_label(&StarChoice::Any, Some("supergiant")), "Supergiant");
    assert_eq!(star_search_label(&StarChoice::Group("scoopable".into()), Some("giant")), "Scoopable (KGBFOAM) giant");
    assert_eq!(star_search_label(&StarChoice::Type("N".into()), None), "N");
    assert!(!StarChoice::Any.main_star_default());
}

#[test]
fn max_distance_takes_one_decimal_separator_and_refuses_ambiguous_ones() {
    assert_eq!(parse_max_distance("1,000").unwrap_err(), "1,000 could be 1 or 1000: write it without separators");
    for (text, v) in [("500", 500.0), ("500 ly", 500.0), ("12,5", 12.5), ("12.5", 12.5), ("0.5", 0.5), ("  ", -1.0)] {
        let want = if v < 0.0 { None } else { Some(v) };
        assert_eq!(parse_max_distance(text), Ok(want), "{text}");
    }
    for text in ["1,000", "1.000", "12,500", "1,000.5"] {
        assert!(parse_max_distance(text).unwrap_err().contains("without separators"), "{text}");
    }
    for text in ["abc", "0", "-5"] {
        assert!(parse_max_distance(text).unwrap_err().contains("isn't a number"), "{text}");
    }
}

#[test]
fn server_refusals_read_as_their_own_text() {
    let e: anyhow::Error = ServerMessage::new(404, "unknown reference system").into();
    assert_eq!(star_error(&e, "Nowhere"), "Unknown reference system: 'Nowhere'");
    let e: anyhow::Error = ServerMessage::new(503, "search took too long: add max_distance or loosen the filters").into();
    assert_eq!(star_error(&e, "Sol"), "The search took too long. Set a max distance and try again.");
    let e: anyhow::Error = ServerMessage::new(503, "").into();
    assert_eq!(star_error(&e, "Sol"), "The search took too long. Set a max distance and try again.");
    let e: anyhow::Error = ServerMessage::new(400, "unknown star type \"Q\"").into();
    assert_eq!(star_error(&e, "Sol"), "Unknown star type \"Q\"");
    let e: anyhow::Error = ServerMessage::new(502, "<html>bad gateway</html>").into();
    assert_eq!(star_error(&e, "Sol"), "The server answered 502");
    assert!(star_error(&anyhow::anyhow!("connection refused"), "Sol").starts_with("Search failed: "));
}

#[test]
fn coverage_reads_in_words() {
    assert_eq!(known_line(1490), "1,490 known stars of this kind");
    assert_eq!(known_line(1), "1 known star of this kind");
    assert!(known_line(0).starts_with("No stars"));
}

#[test]
fn brackets_cycle_the_sub_tabs() {
    let n = SearchTab::TABS.len() as isize;
    assert_eq!(SearchTab::TABS[(SearchTab::All.index() as isize - 1).rem_euclid(n) as usize], SearchTab::Services);
    assert_eq!(SearchTab::TABS[SearchTab::Stars.index() + 1], SearchTab::Bodies);
    assert!(!SearchTab::Stars.live() && !SearchTab::Bodies.live());
    assert!(SearchTab::Bodies.takes_reference() && !SearchTab::Commodities.takes_reference());
    assert!(!SearchTab::Stations.live() && SearchTab::Systems.live());
}

fn body_catalog() -> BodyClassCatalog {
    use edcas_common::api::{BodyClassGroup, CountEntry};
    let group = |name: &str, classes: &[&str]| BodyClassGroup { name: name.into(), classes: classes.iter().map(|c| c.to_string()).collect() };
    BodyClassCatalog {
        groups: vec![
            group("gas_giant", &["Sudarsky class I gas giant"]),
            group("new_group", &[]),
            group("elw", &["Earthlike body"]),
            group("terrestrial", &["Icy body", "Rocky body", "Metal rich body"]),
        ],
        classes: vec![
            CountEntry { label: "Icy body".into(), count: 13_697_041 },
            CountEntry { label: "Rocky body".into(), count: 5_428_688 },
            CountEntry { label: "Earthlike body".into(), count: 32_592 },
        ],
        atmosphere_types: vec![CountEntry { label: "None".into(), count: 15 }],
        computed_at: None,
    }
}

#[test]
fn the_body_picker_lists_any_then_groups_and_classes_in_alphabetical_order() {
    let tokens: Vec<(Option<String>, Option<i64>)> =
        body_choices(Some(&body_catalog())).into_iter().map(|(c, n)| (c.token().map(str::to_string), n)).collect();
    let s = |t: &str| Some(t.to_string());
    assert_eq!(
        tokens,
        [
            (None, Some(19_158_321)),
            // Groups by the label shown: Earthlike world, Gas giant, New group, Terrestrial.
            // They count the classes the data has (Metal rich body has none here).
            (s("elw"), Some(32_592)),
            (s("gas_giant"), Some(0)),
            (s("new_group"), Some(0)),
            (s("terrestrial"), Some(19_125_729)),
            // Classes by name, not by count as the server sends them.
            (s("Earthlike body"), Some(32_592)),
            (s("Icy body"), Some(13_697_041)),
            (s("Rocky body"), Some(5_428_688)),
        ]
    );
    // Without the server's list: Any and the known groups, no counts.
    let fallback = body_choices(None);
    assert_eq!(fallback.len(), 1 + BODY_GROUP_LABELS.len());
    assert_eq!(fallback[0], (BodyChoice::Any, None));
    assert_eq!(fallback[1].0, BodyChoice::Group("aw".into()));
    assert!(fallback[1..].iter().all(|(c, n)| matches!(c, BodyChoice::Group(_)) && n.is_none()));
    // Before the server has counted: groups without numbers, not zeros.
    let mut uncounted = body_catalog();
    uncounted.classes.clear();
    assert!(body_choices(Some(&uncounted)).iter().all(|(_, n)| n.is_none()));
}

#[test]
fn body_choices_read_well() {
    assert_eq!(BodyChoice::Any.label(), "Any planet");
    assert_eq!(BodyChoice::Any.token(), None);
    assert_eq!(BodyChoice::Group("elw".into()).label(), "Earthlike world");
    assert_eq!(BodyChoice::Group("odd_worlds".into()).label(), "Odd worlds");
    assert_eq!(BodyChoice::Class("Icy body".into()).token(), Some("Icy body"));
    assert_eq!(BodyChoice::Any.noun(), "planet");
}

#[test]
fn body_query_carries_only_what_is_set() {
    let terrestrial = BodyChoice::Group("terrestrial".into());
    let q = body_query(&terrestrial, " Sol ", &BodyFilters::default(), 25).unwrap();
    assert_eq!(q, [("planet_class", "terrestrial".into()), ("reference_system", "Sol".into()), ("limit", "25".into())]);
    // Any planet sends no class.
    let q = body_query(&BodyChoice::Any, "Sol", &BodyFilters::default(), 25).unwrap();
    assert!(!q.iter().any(|(k, _)| *k == "planet_class"));

    let f = BodyFilters {
        landable: Tri::Yes,
        terraformable: Tri::No,
        ringed: Tri::Any,
        volcanism: Tri::Yes,
        atmosphere: Some("CarbonDioxide".into()),
        min_bio: 3,
        min_geo: 0,
        max_gravity: " 0,5 g".into(),
        max_distance: "500 ly".into(),
    };
    let q = body_query(&terrestrial, "Plooe Thoi UW-N c6-10", &f, 25).unwrap();
    assert_eq!(
        q,
        [
            ("planet_class", "terrestrial".into()),
            ("reference_system", "Plooe Thoi UW-N c6-10".into()),
            ("limit", "25".into()),
            ("landable", "true".into()),
            ("terraformable", "false".into()),
            ("volcanism", "true".into()),
            ("atmosphere_type", "CarbonDioxide".into()),
            ("min_bio", "3".into()),
            ("max_gravity", "0.5".into()),
            ("max_distance", "500".into()),
        ]
    );
    assert!(f.any_set() && !BodyFilters { max_distance: "50".into(), ..Default::default() }.any_set());

    let bad = |f: BodyFilters| body_query(&terrestrial, "Sol", &f, 25).unwrap_err();
    assert_eq!(bad(BodyFilters { max_distance: "1,000".into(), ..Default::default() }), "1,000 could be 1 or 1000: write it without separators");
    assert!(bad(BodyFilters { max_gravity: "heavy".into(), ..Default::default() }).contains("'heavy'"));
    assert!(body_query(&terrestrial, "  ", &BodyFilters::default(), 25).unwrap_err().contains("current system"));
}

#[test]
fn max_gravity_takes_one_decimal_separator() {
    for (text, v) in [("0.5", 0.5), ("0,5", 0.5), ("2 g", 2.0), ("2g", 2.0), ("0,125", 0.125), ("  ", -1.0)] {
        let want = if v < 0.0 { None } else { Some(v) };
        assert_eq!(parse_max_gravity(text), Ok(want), "{text}");
    }
    assert!(parse_max_gravity("1.0.5").unwrap_err().contains("more than one separator"));
    for text in ["abc", "0", "-1", "inf"] {
        assert!(parse_max_gravity(text).unwrap_err().contains("isn't a number"), "{text}");
    }
}

#[test]
fn body_refusals_read_as_their_own_text() {
    let e: anyhow::Error = ServerMessage::new(404, "unknown reference system").into();
    assert_eq!(body_error(&e, "Nowhere"), "Unknown reference system: 'Nowhere'");
    let e: anyhow::Error = ServerMessage::new(400, "unknown atmosphere type \"Lava\"").into();
    assert_eq!(body_error(&e, "Sol"), "Unknown atmosphere type \"Lava\"");
    let e: anyhow::Error = ServerMessage::new(503, "search took too long: add max_distance, a narrower planet_class or looser filters").into();
    assert_eq!(body_error(&e, "Sol"), "The search took too long. Set a max distance or loosen the filters and try again.");
    let e: anyhow::Error = ServerMessage::new(503, "the body search index is still being built, try again in a few minutes").into();
    assert_eq!(body_error(&e, "Sol"), "The body search index is still being built on the server. Try again in a few minutes.");
    let e: anyhow::Error = ServerMessage::new(503, "").into();
    assert!(body_error(&e, "Sol").starts_with("The search took too long"));
    assert!(body_error(&anyhow::anyhow!("connection refused"), "Sol").starts_with("Search failed: "));
    assert_eq!(known_bodies_line(32_592), "32,592 known planets of this kind");
    assert_eq!(known_bodies_line(1), "1 known planet of this kind");
}

#[test]
fn the_buttons_run_places_then_purchases_then_services() {
    let labels: Vec<&str> = SearchTab::TABS.iter().map(|t| t.label()).collect();
    assert_eq!(labels, ["All", "Systems", "Stars", "Bodies", "Stations", "Factions", "Commodities", "Modules", "Ships", "Brokers", "Services"]);
    // `]` walks the buttons in that order and wraps; every tab is listed once.
    for (i, t) in SearchTab::TABS.iter().enumerate() {
        assert_eq!(t.index(), i);
    }
    assert_eq!(SearchTab::default(), SearchTab::TABS[0]);
}

fn ship_list() -> Vec<ShipInfo> {
    let s = |name: &str, market_count| ShipInfo { name: name.into(), market_count };
    vec![s("python", 400), s("python_nx", 60), s("panthermkii", 30), s("type9", 500), s("type9_military", 90), s("anaconda", 800)]
}

#[test]
fn ships_are_found_by_their_game_names_most_listed_first() {
    let mut view = SearchView::new();
    view.ships = ship_list();
    let codes = |view: &SearchView| view.ship_matches(10).iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    view.query = "python".into();
    assert_eq!(codes(&view), ["python", "python_nx"]);
    view.query = "PANTHER".into();
    assert_eq!(codes(&view), ["panthermkii"]);
    // "type-9" and "type 9" both find the Type-9 Heavy; the military one is the Type-10.
    for q in ["type-9", "type 9", "type9", "Type-9 Heavy"] {
        view.query = q.into();
        assert_eq!(codes(&view), ["type9"], "query {q}");
    }
    view.query = "type-10".into();
    assert_eq!(codes(&view), ["type9_military"]);
    view.query = "  ".into();
    assert!(codes(&view).is_empty());
}

#[test]
fn a_shipyard_row_shows_system_distance_pad_and_age() {
    let now = chrono::Utc::now();
    let row = ShipNearRow {
        market_id: 1,
        system_address: 2,
        system_name: "Sol".into(),
        station_name: "Daedalus".into(),
        station_type: None,
        distance_ly: 12.34,
        has_large_pad: true,
        has_medium_pad: true,
        updated_at: now - chrono::Duration::hours(5),
    };
    assert_eq!(gui::ship_row_line(&row, now), "Sol · 12.3 ly · pad L · seen 5 h ago");
}
