//! The journal reader's tests, one module per concern.

use super::*;

#[cfg(test)]
mod upload_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    /// Spawns a minimal HTTP server on a random port.
    ///
    /// `status_fn` is called with the 0-based request index and returns the
    /// HTTP status code to send back.  Returns `(port, request_count)`.
    fn spawn_mock_server(
        status_fn: impl Fn(usize) -> u16 + Send + 'static,
    ) -> (u16, Arc<Mutex<usize>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(Mutex::new(0usize));
        let count_clone = count.clone();

        std::thread::spawn(move || {
            let mut idx = 0;
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let status = status_fn(idx);
                serve_request(stream, status);
                *count_clone.lock().unwrap() += 1;
                idx += 1;
            }
        });

        (port, count)
    }

    fn serve_request(stream: TcpStream, status: u16) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut content_length = 0usize;

        // Read HTTP headers
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).is_err() {
                return;
            }
            if line == "\r\n" || line.is_empty() {
                break;
            }
            let lower = line.to_lowercase();
            if lower.starts_with("content-length:") {
                content_length = line[16..].trim().parse().unwrap_or(0);
            }
        }
        // Drain the request body so the client doesn't get a broken-pipe error
        let mut body = vec![0u8; content_length];
        let _ = reader.read_exact(&mut body);

        let status_text = match status {
            200 => "OK",
            202 => "Accepted",
            204 => "No Content",
            504 => "Gateway Timeout",
            _ => "Internal Server Error",
        };
        let mut stream = reader.into_inner();
        let _ = write!(
            stream,
            "HTTP/1.1 {} {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            status, status_text
        );
    }

    /// Creates a temp directory containing a single journal file with the given lines.
    fn make_journal_dir(lines: &[&str]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "edcas_upload_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let content = lines.join("\n");
        std::fs::write(dir.join("Journal.2022-01-01T000000.01.log"), content).unwrap();
        dir
    }

    fn sample_fsd_jump() -> &'static str {
        r#"{ "timestamp":"2022-06-28T15:16:44Z", "event":"FSDJump", "Taxi":false, "Multicrew":false, "StarSystem":"Test", "SystemAddress":1, "StarPos":[0.0,0.0,0.0], "SystemAllegiance":"", "SystemEconomy":"$economy_None;", "SystemSecondEconomy":"$economy_None;", "SystemGovernment":"$government_None;", "SystemSecurity":"$GAlAXY_MAP_INFO_state_anarchy;", "Population":0, "Body":"Test", "BodyID":0, "BodyType":"Star" }"#
    }

    #[test]
    fn upload_succeeds_and_reports_correct_counts() {
        // 55 valid events → BATCH_SIZE=50 means 2 batches (50+5)
        let events: Vec<&str> = std::iter::repeat(sample_fsd_jump()).take(55).collect();
        let dir = make_journal_dir(&events);

        let (port, req_count) = spawn_mock_server(|_| 202);
        let rx = start_bulk_upload(dir.clone(), format!("http://127.0.0.1:{}", port));

        let last = rx.into_iter().last().unwrap();
        assert!(last.done, "upload should be marked done");
        assert_eq!(last.lines_done, 55, "all 55 events should be counted");
        assert!(last.error.is_none(), "no errors expected: {:?}", last.error);
        assert_eq!(*req_count.lock().unwrap(), 2, "expected 2 batch requests");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_counts_504_as_send_error() {
        let events: Vec<&str> = std::iter::repeat(sample_fsd_jump()).take(5).collect();
        let dir = make_journal_dir(&events);

        let (port, _) = spawn_mock_server(|_| 504);
        let rx = start_bulk_upload(dir.clone(), format!("http://127.0.0.1:{}", port));

        let last = rx.into_iter().last().unwrap();
        assert!(last.done);
        assert!(
            last.error.is_some(),
            "504 response should be recorded as a send error"
        );
        assert!(
            last.error.as_deref().unwrap_or("").contains("send error"),
            "error message should mention 'send error', got: {:?}",
            last.error
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_skips_empty_and_malformed_lines() {
        let lines = [
            sample_fsd_jump(),
            "",
            "   ",
            "not json",
            sample_fsd_jump(),
        ];
        let dir = make_journal_dir(&lines);

        let (port, req_count) = spawn_mock_server(|_| 202);
        let rx = start_bulk_upload(dir.clone(), format!("http://127.0.0.1:{}", port));

        let last = rx.into_iter().last().unwrap();
        assert!(last.done);
        assert_eq!(last.lines_done, 2, "only valid JSON lines count");
        assert!(last.error.is_none());
        // 2 valid events fit in a single batch
        assert_eq!(*req_count.lock().unwrap(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_empty_directory_reports_no_files_error() {
        let dir = std::env::temp_dir().join(format!(
            "edcas_upload_test_empty_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        // No server needed — upload fails immediately
        let rx = start_bulk_upload(dir.clone(), "http://127.0.0.1:1".into());

        let last = rx.into_iter().last().unwrap();
        assert!(last.done);
        assert!(last.error.is_some(), "empty dir should report an error");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upload_mixed_success_and_error_accumulates_count() {
        // 55 events → 2 batches (50+5).  First batch (idx=0) succeeds; all
        // subsequent requests (retries of batch 1) return 503 so that batch
        // exhausts its retries and counts as exactly 1 send error.
        let events: Vec<&str> = std::iter::repeat(sample_fsd_jump()).take(55).collect();
        let dir = make_journal_dir(&events);

        let (port, _) = spawn_mock_server(|idx| if idx == 0 { 202 } else { 503 });
        let rx = start_bulk_upload(dir.clone(), format!("http://127.0.0.1:{}", port));

        let last = rx.into_iter().last().unwrap();
        assert!(last.done);
        assert_eq!(last.lines_done, 55);
        assert!(last.error.as_deref().unwrap_or("").contains("1 send error"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod material_tracking_tests {
    use super::*;

    // ShipLocker.json/Backpack.json list one entry per pickup, not per material — a mission
    // rewarding the same material multiple times produces several `Count:1` entries sharing
    // one `Name`, e.g. the real ShipLocker.json line:
    //   { "Name":"largecapacitypowerregulator", "MissionID":1039025033, "Count":1 },
    //   { "Name":"largecapacitypowerregulator", "MissionID":1044487368, "Count":1 }, ...
    // parse_inventory_array must merge these or on-foot have-counts undercount badly.
    #[test]
    fn engineers_and_storage_come_from_older_journals_when_the_session_lacks_them() {
        let dir = std::env::temp_dir().join(format!("edcas-eng-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, lines: &[&str]| std::fs::write(dir.join(name), lines.join("\n")).unwrap();
        let full = |rank: u8| format!(r#"{{"event":"EngineerProgress","Engineers":[{{"Engineer":"Hera Tani","Progress":"Unlocked","Rank":{rank}}},{{"Engineer":"Ram Tah","Progress":"Known"}}]}}"#);
        write("Journal.2026-12-01T100000.01.log", &[r#"{"event":"StoredModules","Items":[{"Name":"$int_powerplant_size8_class5_name;","StarSystem":"Sol","EngineerModifications":"PowerPlant_Boosted","Level":5,"Quality":1.0}]}"#]);
        write("Journal.2026-12-02T100000.01.log", &[&full(3), r#"{"event":"EngineerProgress","Engineer":"Hera Tani","Progress":"Unlocked","Rank":4}"#]);
        write("Journal.2026-12-03T100000.01.log", &[r#"{"event":"LoadGame","Commander":"Test"}"#]);
        let mut data = JournalData::new();
        load_existing_files(&dir, &mut data);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(data.engineers["Hera Tani"], EngineerStanding { progress: "Unlocked".into(), rank: 4 });
        assert_eq!(data.engineers["Ram Tah"].progress, "Known");
        let stored = data.stored_modules.unwrap();
        assert_eq!((stored[0].item.as_str(), stored[0].system.as_str()), ("int_powerplant_size8_class5", "Sol"));
        assert_eq!(stored[0].engineering, Some(("PowerPlant_Boosted".into(), 5, 1.0)));
    }

    #[test]
    fn parse_inventory_array_merges_duplicate_mission_tied_entries() {
        let v: serde_json::Value = serde_json::from_str(r#"[
            { "Name":"largecapacitypowerregulator", "Name_Localised":"Energieregulator", "OwnerID":0, "MissionID":1, "Count":1 },
            { "Name":"largecapacitypowerregulator", "Name_Localised":"Energieregulator", "OwnerID":0, "MissionID":2, "Count":1 },
            { "Name":"largecapacitypowerregulator", "Name_Localised":"Energieregulator", "OwnerID":0, "MissionID":3, "Count":1 },
            { "Name":"ionisedgas", "Name_Localised":"Ionisiertes Gas", "Count":2 }
        ]"#).unwrap();
        let items = parse_inventory_array(&v);
        assert_eq!(items.len(), 2);
        let regulator = items.iter().find(|i| i.name == "largecapacitypowerregulator").unwrap();
        assert_eq!(regulator.count, 3);
        assert_eq!(regulator.localised, "Energieregulator");
        let gas = items.iter().find(|i| i.name == "ionisedgas").unwrap();
        assert_eq!(gas.count, 2);
    }

    fn raw_count(journal: &JournalData, name: &str) -> i32 {
        journal.materials_raw.iter().find(|i| i.name == name).map(|i| i.count).unwrap_or(0)
    }
    fn manufactured_count(journal: &JournalData, name: &str) -> i32 {
        journal.materials_manufactured.iter().find(|i| i.name == name).map(|i| i.count).unwrap_or(0)
    }
    fn encoded_count(journal: &JournalData, name: &str) -> i32 {
        journal.materials_encoded.iter().find(|i| i.name == name).map(|i| i.count).unwrap_or(0)
    }

    // The initial `Materials` snapshot only reflects counts at session start; without handling
    // the incremental events below, everything collected/spent afterward is invisible to the
    // Todo/Engineers tabs' "have" counts.
    #[test]
    fn witch_space_runs_from_the_music_stopping_after_a_hyperspace_countdown_to_the_arrival() {
        let mut j = JournalData::new();
        j.process_line(r#"{ "timestamp":"2026-11-09T12:24:22Z", "event":"StartJump", "JumpType":"Hyperspace", "StarSystem":"Slege MS-L b55-5", "SystemAddress":1, "StarClass":"M" }"#);
        assert!(!j.witch_space, "the countdown is not witch space");
        assert_eq!(j.jump_system(), Some(1), "known from the countdown on");
        j.process_line(r#"{ "timestamp":"2026-11-09T12:24:27Z", "event":"Music", "MusicTrack":"NoTrack" }"#);
        assert!(j.witch_space);
        assert_eq!(Place::of(&j).jump.as_deref(), Some("M"));
        j.process_line(r#"{ "timestamp":"2026-11-09T12:24:28Z", "event":"FSDTarget", "Name":"Slege OY-J b56-1", "SystemAddress":2, "StarClass":"M" }"#);
        assert!(j.witch_space, "targeting the next jump changes nothing");
        j.process_line(r#"{ "timestamp":"2026-11-09T12:24:41Z", "event":"FSDJump", "StarSystem":"Slege MS-L b55-5", "SystemAddress":1, "StarPos":[0,0,0], "JumpDist":10.0, "FuelUsed":1.0, "FuelLevel":10.0 }"#);
        assert!(!j.witch_space);
        // A supercruise jump's music stop is not witch space; the music stopping with no countdown neither.
        j.process_line(r#"{ "timestamp":"2026-11-09T12:25:00Z", "event":"StartJump", "JumpType":"Supercruise" }"#);
        j.process_line(r#"{ "timestamp":"2026-11-09T12:25:05Z", "event":"Music", "MusicTrack":"NoTrack" }"#);
        assert!(!j.witch_space);
        assert_eq!(Place::of(&j).jump, None);
        assert_eq!(j.jump_system(), None);
    }

    #[test]
    fn material_collected_after_snapshot_increments_count() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{ "event":"Materials", "Raw":[ { "Name":"carbon", "Count":10 } ], "Manufactured":[], "Encoded":[] }"#);
        assert_eq!(raw_count(&journal, "carbon"), 10);

        journal.process_line(r#"{ "event":"MaterialCollected", "Category":"Raw", "Name":"carbon", "Name_Localised":"Kohlenstoff", "Count":5 }"#);
        assert_eq!(raw_count(&journal, "carbon"), 15);

        // Collecting a material with no prior snapshot entry adds it fresh.
        journal.process_line(r#"{ "event":"MaterialCollected", "Category":"Encoded", "Name":"decodedemissiondata", "Name_Localised":"Entschlüsselte Emissionsdaten", "Count":3 }"#);
        assert_eq!(encoded_count(&journal, "decodedemissiondata"), 3);
    }

    #[test]
    fn material_discarded_decrements_and_removes_at_zero() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{ "event":"Materials", "Raw":[ { "Name":"carbon", "Count":10 } ], "Manufactured":[], "Encoded":[] }"#);

        journal.process_line(r#"{ "event":"MaterialDiscarded", "Category":"Raw", "Name":"carbon", "Count":4 }"#);
        assert_eq!(raw_count(&journal, "carbon"), 6);

        journal.process_line(r#"{ "event":"MaterialDiscarded", "Category":"Raw", "Name":"carbon", "Count":6 }"#);
        assert_eq!(raw_count(&journal, "carbon"), 0);
        assert!(!journal.materials_raw.iter().any(|i| i.name == "carbon"));
    }

    #[test]
    fn material_trade_moves_quantity_between_materials() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{ "event":"Materials", "Raw":[], "Manufactured":[], "Encoded":[ { "Name":"decodedemissiondata", "Count":10 }, { "Name":"industrialfirmware", "Count":0 } ] }"#);

        journal.process_line(r#"{ "event":"MaterialTrade", "Paid":{ "Material":"decodedemissiondata", "Category":"Encoded", "Quantity":6 }, "Received":{ "Material":"industrialfirmware", "Category":"Encoded", "Quantity":3 } }"#);
        assert_eq!(encoded_count(&journal, "decodedemissiondata"), 4);
        assert_eq!(encoded_count(&journal, "industrialfirmware"), 3);
    }

    #[test]
    fn engineer_craft_consumes_ingredients_without_stated_category() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{ "event":"Materials", "Raw":[ { "Name":"arsenic", "Count":10 } ], "Manufactured":[ { "Name":"chemicalstorageunits", "Count":8 } ], "Encoded":[] }"#);

        journal.process_line(r#"{ "event":"EngineerCraft", "Ingredients":[ { "Name":"chemicalstorageunits", "Count":5 }, { "Name":"arsenic", "Count":3 } ] }"#);
        assert_eq!(manufactured_count(&journal, "chemicalstorageunits"), 3);
        assert_eq!(raw_count(&journal, "arsenic"), 7);
    }

    #[test]
    fn synthesis_consumes_materials() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{ "event":"Materials", "Raw":[], "Manufactured":[ { "Name":"basicconductors", "Count":10 }, { "Name":"heatconductionwiring", "Count":10 } ], "Encoded":[] }"#);

        journal.process_line(r#"{ "event":"Synthesis", "Name":"Heat Sink Basic", "Materials":[ { "Name":"basicconductors", "Count":2 }, { "Name":"heatconductionwiring", "Count":2 } ] }"#);
        assert_eq!(manufactured_count(&journal, "basicconductors"), 8);
        assert_eq!(manufactured_count(&journal, "heatconductionwiring"), 8);
    }

    #[test]
    fn engineer_contribution_of_materials_consumes_but_commodities_are_ignored() {
        let mut journal = JournalData::new();
        journal.process_line(r#"{ "event":"Materials", "Raw":[], "Manufactured":[], "Encoded":[ { "Name":"scandatabanks", "Count":60 } ] }"#);

        journal.process_line(r#"{ "event":"EngineerContribution", "Type":"Materials", "Material":"scandatabanks", "Quantity":50, "TotalQuantity":50 }"#);
        assert_eq!(encoded_count(&journal, "scandatabanks"), 10);

        // Commodity contributions must not be mistaken for materials.
        journal.process_line(r#"{ "event":"EngineerContribution", "Type":"Commodity", "Commodity":"xihecompanions", "Quantity":25, "TotalQuantity":25 }"#);
        assert_eq!(encoded_count(&journal, "scandatabanks"), 10);
    }
}

#[cfg(test)]
mod body_scan_tests {
    use super::*;

    // A body is scanned again when its surface map completes; the tree showed it twice.
    #[test]
    fn a_rescanned_body_is_listed_once_with_the_newer_scan() {
        let mut journal = JournalData::new();
        let scan = |scan_type: &str, value: i64| {
            format!(
                r#"{{ "timestamp":"2024-08-19T19:40:00Z", "event":"Scan", "ScanType":"{scan_type}", "BodyName":"Hypoae Aihm WT-O b36-0 B 4", "BodyID":26,
                     "Parents":[ {{"Star":3}}, {{"Null":1}}, {{"Null":0}} ], "StarSystem":"Hypoae Aihm WT-O b36-0",
                     "SystemAddress":2008131806497, "DistanceFromArrivalLS":817.97, "PlanetClass":"High metal content body",
                     "Landable":true, "WasDiscovered":false, "WasMapped":false, "EstimatedValue":{value} }}"#
            )
        };
        journal.process_line(&scan("AutoScan", 100));
        journal.process_line(&scan("Detailed", 200));
        assert_eq!(journal.bodies.len(), 1);
        assert_eq!(journal.bodies[0].scan_type, "Detailed");
        assert_eq!(journal.session.bodies_scanned, 1);
    }

    // The order the game writes a surface map in: SAAScanComplete, SAASignalsFound, then a
    // fresh Detailed scan of the body (Oochont BC-Z b19-0 A 2, 2026-10-13).
    #[test]
    fn a_surface_map_marks_the_body_and_survives_the_rescan() {
        let mut journal = JournalData::new();
        let scan = r#"{ "timestamp":"2026-10-13T06:07:42Z", "event":"Scan", "ScanType":"Detailed", "BodyName":"Oochont BC-Z b19-0 A 2", "BodyID":5, "Parents":[ {"Star":1} ], "StarSystem":"Oochont BC-Z b19-0", "SystemAddress":1, "DistanceFromArrivalLS":300.0, "PlanetClass":"Icy body", "MassEM":0.5, "Landable":true, "WasDiscovered":false, "WasMapped":false, "WasFootfalled":false }"#;
        journal.process_line(scan);
        journal.process_line(r#"{ "timestamp":"2026-10-13T06:10:01Z", "event":"SAAScanComplete", "BodyName":"Oochont BC-Z b19-0 A 2", "SystemAddress":1, "BodyID":5, "ProbesUsed":2, "EfficiencyTarget":2 }"#);
        journal.process_line(r#"{ "timestamp":"2026-10-13T06:10:01Z", "event":"SAASignalsFound", "BodyName":"Oochont BC-Z b19-0 A 2", "SystemAddress":1, "BodyID":5, "Signals":[], "Genuses":[] }"#);
        assert_eq!(journal.bodies[0].mapped, Some(true));
        journal.process_line(&scan.replace("06:07:42", "06:10:01"));
        assert_eq!(journal.bodies[0].mapped, Some(true));
        assert!(journal.bodies[0].credits() > journal.bodies[0].value.unwrap().credits(None).into());
    }

    // Pro Thaa RR-W d1-67 7 c, 2026-10-28: scanned untrodden, then the commander got out on it.
    #[test]
    fn a_disembark_on_the_planet_is_the_commanders_footfall() {
        let mut journal = JournalData::new();
        let scan = r#"{ "timestamp":"2026-10-28T12:36:51Z", "event":"Scan", "ScanType":"Detailed", "BodyName":"Pro Thaa RR-W d1-67 7 c", "BodyID":44, "StarSystem":"Pro Thaa RR-W d1-67", "SystemAddress":2310885361811, "DistanceFromArrivalLS":900.0, "PlanetClass":"Rocky body", "MassEM":0.01, "Landable":true, "WasDiscovered":false, "WasMapped":false, "WasFootfalled":false }"#;
        journal.process_line(scan);
        let disembark = r#"{ "timestamp":"2026-10-28T13:04:58Z", "event":"Disembark", "SRV":false, "Taxi":false, "Multicrew":false, "ID":153, "StarSystem":"Pro Thaa RR-W d1-67", "SystemAddress":2310885361811, "Body":"Pro Thaa RR-W d1-67 7 c", "BodyID":44, "OnStation":false, "OnPlanet":true }"#;
        // Getting out at a station is no footfall.
        journal.process_line(&disembark.replace(r#""OnStation":false, "OnPlanet":true"#, r#""OnStation":true, "OnPlanet":false"#));
        assert!(!journal.bodies[0].footfall);
        journal.process_line(disembark);
        assert!(journal.bodies[0].footfall);
        // A later scan that counts the commander's own footfall keeps it theirs, and first.
        journal.process_line(&scan.replace(r#""WasFootfalled":false"#, r#""WasFootfalled":true"#));
        assert!(journal.bodies[0].footfall);
        assert_eq!(journal.bodies[0].discovery.and_then(|d| d.footfalled), Some(false));
    }
}

#[cfg(test)]
mod shipyard_upload_tests {
    use super::*;

    fn dir_with(name: &str, journal: &str, shipyard: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("edcas-shipyard-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Journal.2026-10-14T100000.01.log"), journal).unwrap();
        std::fs::write(dir.join("Shipyard.json"), shipyard).unwrap();
        dir
    }

    // Fuxport, 2026-10-14: the file named the Type-9 flown, the shipyard sold 36 types.
    #[test]
    fn the_commanders_own_ships_are_not_uploaded() {
        let journal = r#"{ "timestamp":"2026-10-14T10:00:00Z", "event":"Loadout", "Ship":"type9", "ShipID":3 }
{ "timestamp":"2026-10-14T11:02:36Z", "event":"StoredShips", "MarketID":4210375683, "ShipsHere":[  ], "ShipsRemote":[  ] }
"#;
        let shipyard = r#"{ "timestamp":"2026-10-14T11:02:36Z", "event":"Shipyard", "MarketID":4210375683, "PriceList":[ { "id":0, "ShipType":"type9", "ShipPrice":169483352 } ] }"#;
        let dir = dir_with("own", journal, shipyard);
        assert_eq!(judge_shipyard(&dir, &dir.join("Shipyard.json")), ShipyardFile::OwnFleet);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_stock_list_is_uploaded_and_one_without_stored_ships_waits() {
        let shipyard = r#"{ "timestamp":"2026-10-14T11:02:36Z", "event":"Shipyard", "MarketID":1, "PriceList":[ { "id":1, "ShipType":"sidewinder", "ShipPrice":31200 }, { "id":2, "ShipType":"eagle", "ShipPrice":43680 } ] }"#;
        let stored = r#"{ "timestamp":"2026-10-14T10:00:00Z", "event":"Loadout", "Ship":"type9", "ShipID":3 }
{ "timestamp":"2026-10-14T11:02:36Z", "event":"StoredShips", "MarketID":1, "ShipsHere":[  ], "ShipsRemote":[  ] }
"#;
        let dir = dir_with("stock", stored, shipyard);
        assert_eq!(judge_shipyard(&dir, &dir.join("Shipyard.json")), ShipyardFile::Stock);
        std::fs::remove_dir_all(&dir).ok();
        let dir = dir_with("unsure", "", shipyard);
        assert_eq!(judge_shipyard(&dir, &dir.join("Shipyard.json")), ShipyardFile::Unsure);
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod restart_backfill_tests {
    use super::*;

    // A game restart while landed (Hegoea EN-F b39-0 B 6, 2026-10-14): the new journal
    // starts with Location and that body's signals alone; the system's other surface
    // scans are in the journal before it.
    #[test]
    fn a_restart_keeps_the_systems_earlier_scans() {
        let dir = std::env::temp_dir().join(format!("edcas-restart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let saa = |id: i32, ts: &str, count: u32| {
            format!(r#"{{ "timestamp":"{ts}", "event":"SAASignalsFound", "BodyName":"Hegoea EN-F b39-0 B {id}", "SystemAddress":576197239121, "BodyID":{id}, "Signals":[ {{ "Type":"$SAA_SignalType_Biological;", "Type_Localised":"Biological", "Count":{count} }} ], "Genuses":[] }}"#)
        };
        let earlier = [
            r#"{ "timestamp":"2026-10-14T11:27:45Z", "event":"FSDJump", "StarSystem":"Hegoea EN-F b39-0", "SystemAddress":576197239121, "StarPos":[-7046.25,139.78125,-2778.5] }"#.to_string(),
            saa(7, "2026-10-14T11:40:00Z", 2),
            saa(8, "2026-10-14T11:45:00Z", 3),
            saa(9, "2026-10-14T11:50:00Z", 4),
        ]
        .join("\n");
        std::fs::write(dir.join("Journal.2026-10-14T074711.01.log"), earlier).unwrap();
        let now = [
            r#"{ "timestamp":"2026-10-14T12:24:38Z", "event":"Location", "Docked":false, "StarSystem":"Hegoea EN-F b39-0", "SystemAddress":576197239121, "StarPos":[-7046.25,139.78125,-2778.5], "Body":"Hegoea EN-F b39-0 B 6", "BodyID":9, "BodyType":"Planet" }"#.to_string(),
            saa(9, "2026-10-14T12:24:38Z", 5),
        ]
        .join("\n");
        std::fs::write(dir.join("Journal.2026-10-14T132358.01.log"), now).unwrap();

        let mut data = JournalData::new();
        load_existing_files(&dir, &mut data);
        std::fs::remove_dir_all(&dir).ok();
        let mut ids: Vec<i32> = data.saa_data.keys().copied().collect();
        ids.sort();
        assert_eq!(ids, [7, 8, 9]);
        // This session's scan of the landed body wins over the older one.
        assert_eq!(data.saa_data[&9].signals[0].count, 5);
    }

    // 2026-10-26: Hegoea CX-B d13-3 4 a was scanned, then the game restarted 10 times
    // without leaving the system; the scan was 11 journals back.
    #[test]
    fn the_walk_reaches_the_arrival_through_many_restarts() {
        let dir = std::env::temp_dir().join(format!("edcas-restart-many-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let jump = |ts: &str, addr: i64| {
            format!(r#"{{ "timestamp":"{ts}", "event":"FSDJump", "StarSystem":"S{addr}", "SystemAddress":{addr}, "StarPos":[0.0,0.0,0.0] }}"#)
        };
        let location = |ts: &str| {
            format!(r#"{{ "timestamp":"{ts}", "event":"Location", "Docked":false, "StarSystem":"Hegoea CX-B d13-3", "SystemAddress":42, "StarPos":[0.0,0.0,0.0], "Body":"Hegoea CX-B d13-3 4 a", "BodyID":5, "BodyType":"Planet" }}"#)
        };
        let scan = r#"{ "timestamp":"2026-10-26T08:01:00Z", "event":"Scan", "ScanType":"Detailed", "BodyName":"Hegoea CX-B d13-3 4 a", "BodyID":5, "StarSystem":"Hegoea CX-B d13-3", "SystemAddress":42, "DistanceFromArrivalLS":100.0, "Landable":true, "PlanetClass":"Rocky body" }"#;
        // A previous visit's scan, before the arrival: the walk must not need it.
        let old_scan = scan.replace("\"BodyID\":5", "\"BodyID\":6").replace("4 a", "4 b");
        std::fs::write(
            dir.join("Journal.2026-10-25T100000.01.log"),
            [jump("2026-10-25T10:00:00Z", 42), old_scan].join("\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("Journal.2026-10-26T080000.01.log"),
            [jump("2026-10-26T08:00:00Z", 42), scan.to_string()].join("\n"),
        )
        .unwrap();
        for i in 0..10 {
            std::fs::write(
                dir.join(format!("Journal.2026-10-26T09{i:02}00.01.log")),
                [location(&format!("2026-10-26T09:{i:02}:00Z"))].join("\n"),
            )
            .unwrap();
        }
        std::fs::write(
            dir.join("Journal.2026-10-26T110000.01.log"),
            location("2026-10-26T11:00:00Z"),
        )
        .unwrap();

        let mut data = JournalData::new();
        load_existing_files(&dir, &mut data);
        std::fs::remove_dir_all(&dir).ok();
        let names: Vec<&str> = data.bodies.iter().map(|b| b.body_name.as_str()).collect();
        assert_eq!(names, ["Hegoea CX-B d13-3 4 a"]);
    }
    fn jump_to(ts: &str, addr: i64) -> String {
        format!(r#"{{ "timestamp":"{ts}", "event":"FSDJump", "StarSystem":"S{addr}", "SystemAddress":{addr}, "StarPos":[0.0,0.0,0.0] }}"#)
    }
    fn location_in(ts: &str, addr: i64) -> String {
        format!(r#"{{ "timestamp":"{ts}", "event":"Location", "Docked":false, "StarSystem":"S{addr}", "SystemAddress":{addr}, "StarPos":[0.0,0.0,0.0], "Body":"S{addr} 1", "BodyID":1, "BodyType":"Planet" }}"#)
    }
    const LOAD_GAME: &str = r#"{ "timestamp":"2026-10-26T12:00:00Z", "event":"LoadGame", "Commander":"Test", "Ship":"sidewinder", "Credits":1 }"#;
    fn scan_in(addr: i64, id: i32) -> String {
        format!(r#"{{ "timestamp":"2026-10-26T08:01:00Z", "event":"Scan", "ScanType":"Detailed", "BodyName":"S{addr} {id}", "BodyID":{id}, "StarSystem":"S{addr}", "SystemAddress":{addr}, "DistanceFromArrivalLS":100.0, "Landable":true, "PlanetClass":"Rocky body" }}"#)
    }

    // 2026-10-26: the game restarted while EDCAS kept running; the new journal starts
    // with LoadGame and a Location in the system it was in, and that dropped the scans.
    #[test]
    fn a_new_journal_in_the_same_system_keeps_the_bodies() {
        let mut data = JournalData::new();
        for line in [jump_to("2026-10-26T08:00:00Z", 42), scan_in(42, 5)] {
            data.process_line(&line);
        }
        assert_eq!(data.bodies.len(), 1);

        // What the watcher does for a new journal file, then the file's events.
        data.clear();
        for line in [LOAD_GAME.to_string(), location_in("2026-10-26T12:00:01Z", 42)] {
            data.process_line(&line);
        }
        assert_eq!(data.bodies.len(), 1);
        assert_eq!(data.bodies[0].body_name, "S42 5");
        assert!(!data.needs_backfill);
    }

    #[test]
    fn a_new_journal_in_another_system_clears_the_bodies() {
        let mut data = JournalData::new();
        for line in [jump_to("2026-10-26T08:00:00Z", 42), scan_in(42, 5)] {
            data.process_line(&line);
        }
        data.clear();
        for line in [LOAD_GAME.to_string(), location_in("2026-10-26T12:00:01Z", 43)] {
            data.process_line(&line);
        }
        assert!(data.bodies.is_empty());
        assert_eq!(data.current_system.as_ref().map(|s| s.system_address), Some(43));
        assert!(data.needs_backfill);
    }

    // The watcher: the game creates the new journal first and writes LoadGame and
    // Location a moment later, so they reach it as an appended tail, not in the read of
    // the new file. A Location in a system without held scans pulls them from the
    // earlier journals.
    #[test]
    fn the_watcher_fills_a_new_journals_system_from_earlier_journals() {
        let dir = std::env::temp_dir().join(format!("edcas-watch-restart-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        // The scans of system 42 are in the first journal; the commander is in system 43.
        std::fs::write(
            dir.join("Journal.2026-10-26T080000.01.log"),
            [jump_to("2026-10-26T08:00:00Z", 42), scan_in(42, 5)].join("\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("Journal.2026-10-26T090000.01.log"),
            jump_to("2026-10-26T09:00:00Z", 43),
        )
        .unwrap();
        let mut data = JournalData::new();
        load_existing_files(&dir, &mut data);
        assert!(data.bodies.is_empty());

        let stop = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        let new_journal = dir.join("Journal.2026-10-26T120000.01.log");
        let mut last = None;
        thread::scope(|scope| {
            scope.spawn(|| watch_latest_file(&dir, &mut data, &tx, &Sinks::default(), &stop, &None, &None));
            thread::sleep(Duration::from_millis(700));
            std::fs::write(&new_journal, "{ \"timestamp\":\"2026-10-26T12:00:00Z\", \"event\":\"Fileheader\" }\n").unwrap();
            thread::sleep(Duration::from_millis(1200));
            let mut f = OpenOptions::new().append(true).open(&new_journal).unwrap();
            use std::io::Write;
            writeln!(f, "{LOAD_GAME}").unwrap();
            writeln!(f, "{}", location_in("2026-10-26T12:00:01Z", 42)).unwrap();
            drop(f);
            thread::sleep(Duration::from_millis(1500));
            stop.store(true, Ordering::SeqCst);
            while let Ok(d) = rx.try_recv() {
                last = Some(d);
            }
        });
        std::fs::remove_dir_all(&dir).ok();
        let last = last.expect("watcher sent data");
        let names: Vec<&str> = last.bodies.iter().map(|b| b.body_name.as_str()).collect();
        assert_eq!(names, ["S42 5"]);
    }

    fn journal_folder(name: &str, journals: &[(&str, Vec<String>)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("edcas-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        for (file, lines) in journals {
            std::fs::write(dir.join(file), lines.join("\n")).unwrap();
        }
        dir
    }
    const FILEHEADER: &str = r#"{ "timestamp":"2026-10-27T08:00:00Z", "event":"Fileheader", "part":1 }"#;
    const SHUTDOWN: &str = r#"{ "timestamp":"2026-10-27T08:00:30Z", "event":"Shutdown" }"#;

    // Starting the game and quitting at the main menu writes a journal without the
    // commander, ship or place: the session before it is what the client shows.
    #[test]
    fn a_menu_only_journal_keeps_the_last_session() {
        let dir = journal_folder(
            "menu-only",
            &[
                ("Journal.2026-10-26T120000.01.log", vec![LOAD_GAME.into(), location_in("2026-10-26T12:00:01Z", 42), SHUTDOWN.into()]),
                ("Journal.2026-10-27T080000.01.log", vec![FILEHEADER.into(), SHUTDOWN.into()]),
            ],
        );
        let mut data = JournalData::new();
        load_existing_files(&dir, &mut data);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(data.pilot.name, "Test");
        assert_eq!(data.pilot.credits, 1);
        assert_eq!(data.current_system.as_ref().map(|s| s.system_address), Some(42));
        assert_eq!(data.latest_event, "Shutdown");
    }

    // A long session goes on in a second part, which has no LoadGame or Location.
    #[test]
    fn a_sessions_second_part_is_read_after_its_first() {
        let dir = journal_folder(
            "parts",
            &[
                ("Journal.2026-10-26T080000.01.log", vec![jump_to("2026-10-26T08:00:00Z", 41)]),
                ("Journal.2026-10-26T120000.01.log", vec![LOAD_GAME.into(), location_in("2026-10-26T12:00:01Z", 42)]),
                ("Journal.2026-10-26T120000.02.log", vec![jump_to("2026-10-26T15:00:00Z", 43)]),
            ],
        );
        let files = find_all_journal_files(&dir);
        let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Journal.2026-10-26T120000.02.log", "Journal.2026-10-26T120000.01.log", "Journal.2026-10-26T080000.01.log"]);
        assert_eq!(last_session_len(&files), 2);
        let mut data = JournalData::new();
        load_existing_files(&dir, &mut data);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(data.pilot.name, "Test");
        assert_eq!(data.current_system.as_ref().map(|s| s.system_address), Some(43));
    }

    #[test]
    fn without_a_load_game_the_newest_journal_alone_is_read() {
        let dir = journal_folder(
            "no-load-game",
            &[
                ("Journal.2026-10-26T080000.01.log", vec![jump_to("2026-10-26T08:00:00Z", 41)]),
                ("Journal.2026-10-26T120000.01.log", vec![jump_to("2026-10-26T12:00:00Z", 42)]),
            ],
        );
        let files = find_all_journal_files(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(last_session_len(&files), 1);
    }

    #[test]
    fn journal_part_numbers() {
        assert_eq!(journal_part("Journal.2026-10-26T120000.02.log"), 2);
        assert_eq!(journal_part("Journal.2026-10-26T120000.01.log"), 1);
        assert_eq!(journal_part("Journal.2026-10-26T120000.log"), 0);
    }
}

#[cfg(test)]
mod fuel_tests {
    use super::*;

    fn feed(data: &mut JournalData, lines: &[&str]) {
        for line in lines {
            data.process_line(line);
        }
    }
    const LOAD_CORSAIR: &str = r#"{ "timestamp":"2026-11-23T08:20:49Z", "event":"LoadGame", "Commander":"Test", "Ship":"Corsair", "ShipID":153, "FuelLevel":96.0, "FuelCapacity":96.0, "Credits":1 }"#;
    const LOADOUT_MANDALAY: &str = r#"{ "timestamp":"2026-11-23T08:40:00Z", "event":"Loadout", "Ship":"mandalay", "ShipID":150, "FuelCapacity":{ "Main":32.0, "Reserve":0.5 }, "Modules":[] }"#;

    // 2026-11-23: a swap from the Corsair (96 t) to the Mandalay (32 t) showed 96 of 32 t.
    #[test]
    fn a_ship_swap_forgets_the_old_ships_fuel() {
        let mut data = JournalData::new();
        feed(&mut data, &[
            LOAD_CORSAIR,
            r#"{ "timestamp":"2026-11-23T08:39:00Z", "event":"ShipyardSwap", "ShipType":"mandalay", "ShipID":150, "StoreOldShip":"Corsair", "StoreShipID":153 }"#,
            LOADOUT_MANDALAY,
        ]);
        assert_eq!(data.pilot.fuel_capacity, 32.0);
        assert_eq!(data.pilot.fuel_level, None);
        data.take_status(StatusData { valid: true, fuel_main: 24.7, fuel_known: true, ..Default::default() });
        assert_eq!(data.pilot.fuel_level, Some(24.7));
    }

    #[test]
    fn jumps_scooping_and_refuels_move_the_fuel() {
        let mut data = JournalData::new();
        feed(&mut data, &[LOAD_CORSAIR, LOADOUT_MANDALAY.replace("08:40", "08:21").as_str()]);
        assert_eq!(data.pilot.fuel_level, Some(96.0));
        feed(&mut data, &[r#"{ "timestamp":"2026-11-23T09:00:00Z", "event":"FSDJump", "StarSystem":"A", "SystemAddress":1, "StarPos":[0.0,0.0,0.0], "FuelUsed":4.0, "FuelLevel":20.5 }"#]);
        assert_eq!(data.pilot.fuel_level, Some(20.5));
        feed(&mut data, &[r#"{ "timestamp":"2026-11-23T09:01:00Z", "event":"FuelScoop", "Scooped":5.0, "Total":25.5 }"#]);
        assert_eq!(data.pilot.fuel_level, Some(25.5));
        feed(&mut data, &[r#"{ "timestamp":"2026-11-23T09:02:00Z", "event":"RefuelPartial", "Cost":100, "Amount":10.0 }"#]);
        assert_eq!(data.pilot.fuel_level, Some(32.0));
        feed(&mut data, &[r#"{ "timestamp":"2026-11-23T09:03:00Z", "event":"FSDJump", "StarSystem":"B", "SystemAddress":2, "StarPos":[0.0,0.0,0.0], "FuelUsed":4.0, "FuelLevel":28.0 }"#,
            r#"{ "timestamp":"2026-11-23T09:04:00Z", "event":"RefuelAll", "Cost":100, "Amount":4.0 }"#]);
        assert_eq!(data.pilot.fuel_level, Some(32.0));
    }

    // In the SRV Status.json's fuel is the SRV's.
    #[test]
    fn status_fuel_counts_only_in_the_ship() {
        let mut data = JournalData::new();
        feed(&mut data, &[LOAD_CORSAIR]);
        data.take_status(StatusData { valid: true, flags: 1 << 26, fuel_main: 0.4, fuel_known: true, ..Default::default() });
        assert_eq!(data.pilot.fuel_level, Some(96.0));
        data.take_status(StatusData { valid: true, flags2: 1, ..Default::default() });
        assert_eq!(data.pilot.fuel_level, Some(96.0));
    }
}

#[cfg(test)]
mod body_here_tests {
    use super::*;

    const SYSTEM: i64 = 576197239121;

    fn system() -> SystemData {
        SystemData {
            name: "Hegoea".to_string(),
            system_address: SYSTEM,
            economy: String::new(),
            second_economy: String::new(),
            government: String::new(),
            allegiance: String::new(),
            security: String::new(),
            population: 0,
            factions: vec![],
            system_faction: String::new(),
            controlling_power: None,
            powers: vec![],
            star_pos: None,
        }
    }

    /// A journal in `SYSTEM` with two scanned bodies: "Hegoea 1" (ID 4), "Hegoea 2" (ID 5).
    fn journal() -> JournalData {
        let mut j = JournalData::new();
        j.current_system = Some(system());
        for (id, name) in [(4, "Hegoea 1"), (5, "Hegoea 2")] {
            j.bodies.push(BodyScan { body_id: id, body_name: name.to_string(), ..Default::default() });
        }
        j
    }

    fn target(j: &mut JournalData, system: i64, body: i32, name: &str) {
        j.status.destination_system = system;
        j.status.destination_body = body;
        j.status.destination = name.to_string();
    }

    #[test]
    fn the_status_body_wins() {
        let mut j = journal();
        target(&mut j, SYSTEM, 5, "Hegoea 2");
        j.status.body_name = "Hegoea 1".to_string();
        assert_eq!(j.body_name_here(), "Hegoea 1");
        assert_eq!(Place::of(&j).body_name, "Hegoea 1");
    }

    #[test]
    fn without_a_status_body_the_targeted_scanned_body_of_the_system_counts() {
        let mut j = journal();
        assert_eq!(j.body_name_here(), "", "no target");
        target(&mut j, SYSTEM, 5, "Hegoea 2");
        assert_eq!(j.body_name_here(), "Hegoea 2");
        assert_eq!(Place::of(&j).body_name, "Hegoea 2");
    }

    #[test]
    fn in_normal_space_the_journals_planet_counts_before_the_target() {
        let mut j = journal();
        j.process_line(r#"{ "timestamp":"2026-12-02T09:09:35Z", "event":"Location", "Docked":false, "StarSystem":"Hegoea", "SystemAddress":1, "StarPos":[0.0,0.0,0.0], "Body":"Hegoea 1", "BodyID":4, "BodyType":"Planet" }"#);
        assert_eq!(j.planet_here, "Hegoea 1");
        j.bodies.push(BodyScan { body_id: 5, body_name: "Hegoea 2".to_string(), ..Default::default() });
        j.current_system = Some(system());
        target(&mut j, SYSTEM, 5, "Hegoea 2");
        assert_eq!(j.body_name_here(), "Hegoea 1", "the planet beside the ship, not the one targeted");
        j.status.body_name = "Hegoea 2".to_string();
        assert_eq!(j.body_name_here(), "Hegoea 2", "Status.json's body first");
        j.status.body_name.clear();
        j.process_line(r#"{ "timestamp":"2026-12-02T09:11:06Z", "event":"SupercruiseEntry", "StarSystem":"Hegoea", "SystemAddress":1 }"#);
        assert_eq!(j.body_name_here(), "Hegoea 2", "in supercruise the target");
        j.process_line(r#"{ "timestamp":"2026-12-02T09:13:01Z", "event":"SupercruiseExit", "StarSystem":"Hegoea", "SystemAddress":1, "Body":"Hegoea 1", "BodyID":4, "BodyType":"Planet" }"#);
        assert_eq!(j.body_name_here(), "Hegoea 1");
        j.process_line(r#"{ "timestamp":"2026-12-02T09:14:01Z", "event":"SupercruiseEntry", "StarSystem":"Hegoea", "SystemAddress":1 }"#);
        j.process_line(r#"{ "timestamp":"2026-12-02T09:15:01Z", "event":"SupercruiseExit", "StarSystem":"Hegoea", "SystemAddress":1, "Body":"Hegoea A", "BodyID":1, "BodyType":"Star" }"#);
        assert_eq!(j.planet_here, "", "beside a star");
    }

    #[test]
    fn other_targets_name_no_body() {
        let mut j = journal();
        target(&mut j, SYSTEM + 1, 5, "Hegoea 2");
        assert_eq!(j.body_name_here(), "", "another system");
        target(&mut j, SYSTEM, 0, "Orbis Station");
        assert_eq!(j.body_name_here(), "", "a station");
        target(&mut j, SYSTEM, 0, "Hegoea");
        assert_eq!(j.body_name_here(), "", "an unscanned star");
        target(&mut j, SYSTEM, 6, "Hegoea 3");
        assert_eq!(j.body_name_here(), "", "an unscanned planet");
        target(&mut j, SYSTEM, 4, "Hegoea 2");
        assert_eq!(j.body_name_here(), "", "ID and name disagree");
    }
}

#[cfg(test)]
mod earlier_visit_tests {
    use super::*;

    // Issue 14 (edcas-client, 2026-12-13): a landable body with air, scanned on a visit long
    // before, came back with the server's copy alone (no pressure, no gases), so no clouds.
    // The game writes no new `Scan` for a body the commander has scanned before.
    const SYSTEM: i64 = 7_000_001;
    const BODY: i32 = 50;

    fn jump(ts: &str, addr: i64) -> String {
        format!(r#"{{ "timestamp":"{ts}", "event":"FSDJump", "StarSystem":"S{addr}", "SystemAddress":{addr}, "StarPos":[0.0,0.0,0.0] }}"#)
    }
    /// A detailed scan of a thin-methane icy moon, undiscovered when scanned.
    fn air_scan(ts: &str) -> String {
        format!(
            r#"{{ "timestamp":"{ts}", "event":"Scan", "ScanType":"Detailed", "BodyName":"S{SYSTEM} B 4 d", "BodyID":{BODY}, "StarSystem":"S{SYSTEM}", "SystemAddress":{SYSTEM}, "DistanceFromArrivalLS":14194.75, "TidalLock":true, "PlanetClass":"Icy body", "TerraformState":"", "Atmosphere":"thin methane atmosphere", "AtmosphereType":"Methane", "AtmosphereComposition":[ {{ "Name":"Methane", "Percent":100.0 }} ], "Radius":662026.0, "MassEM":0.0024, "SurfaceGravity":0.39, "SurfaceTemperature":100.0, "SurfacePressure":7334.0, "Landable":true, "WasDiscovered":false, "WasMapped":false, "WasFootfalled":false }}"#
        )
    }
    fn signals(ts: &str) -> String {
        format!(r#"{{ "timestamp":"{ts}", "event":"FSSBodySignals", "BodyName":"S{SYSTEM} B 4 d", "BodyID":{BODY}, "SystemAddress":{SYSTEM}, "Signals":[] }}"#)
    }
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("edcas-earlier-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    /// `n` journals of jumps elsewhere, a day each from 2026-01-01.
    fn elsewhere(dir: &Path, n: usize) {
        for i in 0..n {
            let (month, day) = (1 + i / 28, 1 + i % 28);
            std::fs::write(
                dir.join(format!("Journal.2026-{month:02}-{day:02}T120000.01.log")),
                jump(&format!("2026-{month:02}-{day:02}T12:00:00Z"), 100 + i as i64),
            )
            .unwrap();
        }
    }
    /// Loads `dir` as the reader does at start, runs the watcher while `meanwhile` writes,
    /// and returns the last snapshot it sent (what it holds when it sent none).
    fn watch(dir: &Path, meanwhile: impl FnOnce()) -> JournalData {
        let mut data = JournalData::new();
        load_existing_files(dir, &mut data);
        let stop = AtomicBool::new(false);
        let (tx, rx) = mpsc::channel();
        let mut last = None;
        thread::scope(|scope| {
            scope.spawn(|| watch_latest_file(dir, &mut data, &tx, &Sinks::default(), &stop, &None, &None));
            thread::sleep(Duration::from_millis(700));
            meanwhile();
            thread::sleep(Duration::from_millis(1500));
            stop.store(true, Ordering::SeqCst);
            while let Ok(d) = rx.try_recv() {
                last = Some(d);
            }
        });
        last.unwrap_or(data)
    }
    fn pressure(data: &JournalData) -> Option<f32> {
        data.bodies.iter().find(|b| b.body_id == BODY)?.exo.as_ref().map(|e| e.surface_pressure)
    }

    // Back in the system while EDCAS runs: the jump arrives in the live journal.
    #[test]
    fn a_jump_back_brings_the_earlier_visits_scan() {
        let dir = folder("jump");
        std::fs::write(dir.join("Journal.2025-07-28T184832.01.log"), [jump("2025-07-28T18:50:00Z", SYSTEM), air_scan("2025-07-28T19:00:00Z")].join("\n")).unwrap();
        elsewhere(&dir, 3);
        let live = dir.join("Journal.2026-12-13T222802.01.log");
        std::fs::write(&live, jump("2026-12-13T22:30:00Z", 999) + "\n").unwrap();
        let mut start = JournalData::new();
        load_existing_files(&dir, &mut start);
        assert_eq!(pressure(&start), None);
        let last = watch(&dir, || {
            let mut f = OpenOptions::new().append(true).open(&live).unwrap();
            use std::io::Write;
            writeln!(f, "{}", jump("2026-12-13T22:40:00Z", SYSTEM)).unwrap();
            writeln!(f, "{}", signals("2026-12-13T22:45:00Z")).unwrap();
        });
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(pressure(&last), Some(7334.0), "the earlier visit's scan, with its air");
    }

    // EDCAS started in the system, the earlier visit more than BACKFILL_MAX_FILES journals back.
    #[test]
    fn a_start_long_after_the_earlier_visit_brings_its_scan() {
        let dir = folder("start");
        std::fs::write(dir.join("Journal.2025-07-28T184832.01.log"), [jump("2025-07-28T18:50:00Z", SYSTEM), air_scan("2025-07-28T19:00:00Z")].join("\n")).unwrap();
        elsewhere(&dir, BACKFILL_MAX_FILES + 20);
        std::fs::write(dir.join("Journal.2026-12-13T222802.01.log"), [jump("2026-12-13T22:40:00Z", SYSTEM), signals("2026-12-13T22:45:00Z")].join("\n")).unwrap();
        let data = watch(&dir, || {});
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(pressure(&data), Some(7334.0));
    }

    // A long session goes on in a second part without a jump: its scans name their system.
    #[test]
    fn a_scan_in_a_sessions_second_part_counts() {
        let dir = folder("part");
        std::fs::write(dir.join("Journal.2025-07-28T184832.01.log"), jump("2025-07-28T18:50:00Z", SYSTEM)).unwrap();
        std::fs::write(dir.join("Journal.2025-07-28T184832.02.log"), air_scan("2025-07-28T21:00:00Z")).unwrap();
        elsewhere(&dir, 3);
        std::fs::write(dir.join("Journal.2026-12-13T222802.01.log"), [jump("2026-12-13T22:40:00Z", SYSTEM), signals("2026-12-13T22:45:00Z")].join("\n")).unwrap();
        let mut data = JournalData::new();
        load_existing_files(&dir, &mut data);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(pressure(&data), Some(7334.0));
    }

    // The scan's discovery is as of then: undiscovered then is most likely sold since. No
    // "undiscovered" alert, first-discovery mark or bonus value may come of it.
    #[test]
    fn an_earlier_visits_body_counts_as_discovered_without_its_old_value() {
        let dir = folder("discovery");
        std::fs::write(dir.join("Journal.2025-07-28T184832.01.log"), [jump("2025-07-28T18:50:00Z", SYSTEM), air_scan("2025-07-28T19:00:00Z")].join("\n")).unwrap();
        std::fs::write(dir.join("Journal.2026-12-13T222802.01.log"), jump("2026-12-13T22:40:00Z", SYSTEM)).unwrap();
        // Far enough back that the walk to the arrival doesn't reach it.
        elsewhere(&dir, BACKFILL_MAX_FILES + 1);
        std::fs::rename(dir.join("Journal.2026-12-13T222802.01.log"), dir.join("Journal.2026-12-14T000000.01.log")).unwrap();
        let data = watch(&dir, || {});
        std::fs::remove_dir_all(&dir).ok();
        let body = data.bodies.iter().find(|b| b.body_id == BODY).expect("the earlier visit's body");
        assert!(body.discovery.is_some_and(|d| d.discovered && !d.reported));
        assert!(body.value.is_none());
    }

    // What this visit scanned wins, with its own discovery and value.
    #[test]
    fn this_visits_scan_wins_over_the_earlier_one() {
        let dir = folder("held");
        std::fs::write(dir.join("Journal.2025-07-28T184832.01.log"), [jump("2025-07-28T18:50:00Z", SYSTEM), air_scan("2025-07-28T19:00:00Z").replace("7334.0", "1.0")].join("\n")).unwrap();
        elsewhere(&dir, 2);
        std::fs::write(dir.join("Journal.2026-12-14T000000.01.log"), [jump("2026-12-13T22:40:00Z", SYSTEM), air_scan("2026-12-13T22:41:00Z")].join("\n")).unwrap();
        let data = watch(&dir, || {});
        std::fs::remove_dir_all(&dir).ok();
        let body = data.bodies.iter().find(|b| b.body_id == BODY).unwrap();
        assert_eq!(pressure(&data), Some(7334.0));
        assert!(body.discovery.is_some_and(|d| !d.discovered), "today's scan says undiscovered");
        assert!(body.value.is_some());
    }

    // Away and back within one session: the earlier visit is in the live journal itself.
    #[test]
    fn a_jump_back_in_the_same_journal_brings_the_scan() {
        let dir = folder("same");
        let live = dir.join("Journal.2026-12-13T222802.01.log");
        std::fs::write(&live, [jump("2026-12-13T22:30:00Z", SYSTEM), air_scan("2026-12-13T22:31:00Z"), jump("2026-12-13T22:35:00Z", 999)].join("\n") + "\n").unwrap();
        let last = watch(&dir, || {
            let mut f = OpenOptions::new().append(true).open(&live).unwrap();
            use std::io::Write;
            writeln!(f, "{}", jump("2026-12-13T22:40:00Z", SYSTEM)).unwrap();
        });
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(pressure(&last), Some(7334.0));
    }
}
