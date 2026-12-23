//! The reader thread: it loads the journal folder at start (with the backfill of the current
//! system and the carriers' cargo), follows the newest journal and the companion files, applies
//! each event to [`JournalData`], publishes it to the views, and hands lines to the EDDN and
//! edcas uploads. Also the bulk upload of old journals.

use super::*;

#[derive(Clone, Debug)]
pub struct BulkUploadProgress {
    pub current_file: usize,
    pub total_files: usize,
    pub lines_done: u64,
    pub done: bool,
    pub error: Option<String>,
}

/// Where the commander is, as far as the planet tint and clouds care. The reader publishes
/// it with every snapshot, so a consumer on a thread of its own sees it at once, without
/// waiting for the GUI to drain the snapshot channel (which it does only when it draws).
#[derive(Clone, Default)]
pub struct Place {
    /// The body the commander is at: `Status.json`'s body, else the targeted destination
    /// when that is a scanned body of the system (see [`JournalData::body_name_here`]).
    pub body_name: String,
    /// `Status.json`'s body alone: the game names one only while the commander is close to
    /// it (orbital cruise, landed, on foot). Empty in open space, whatever is targeted: the
    /// star light's reference point, which a marked far-off star must not move
    /// (2026-11-09: the cockpit went red for a red star marked from beside a white one).
    pub near_body_name: String,
    /// In witch space, between systems ([`JournalData::witch_space`]; not the countdown): the
    /// class of the star being jumped to, for its light to fade in at arrival.
    pub jump: Option<String>,
    /// The system the pending hyperspace jump goes to, from its countdown on; `None` without one.
    pub jump_system: Option<i64>,
    pub bodies: Vec<BodyScan>,
    /// The current system's name, cut from the bodies' names by the in-game info panel
    /// ([`crate::info_panel`]); empty when unknown.
    pub system_name: String,
    /// The current system's address (0 when unknown) and place in the galaxy (ly): the info
    /// panel looks up the commander's finds and what can grow here with them.
    pub system_address: i64,
    pub position: Option<[f32; 3]>,
    /// The current system is inhabited (`Population` above 0): its bodies' `WasDiscovered: false`
    /// is then pre-charting, not a first find ([`Discovery::standing`]).
    pub populated: bool,
    /// What the scans say of life on the body of [`Self::near_body_name`]; `None` away from
    /// a scanned body.
    pub near_signs: Option<Signs>,
    /// The plotted route's systems after the one the commander is in; empty without a route,
    /// at its end, or away from it.
    pub route_ahead: Vec<RouteStop>,
    /// The species being sampled and where the commander stands, for the info panel's
    /// distance to the last samples.
    pub sampling: Option<Sampling>,
    pub stand: Option<Stand>,
    /// The system's bodies with biological signals, by body id, with how many.
    pub bio_bodies: Vec<(i32, u32)>,
    /// The genera (codex symbols) a surface map named, by body id: what the info panel's
    /// value range of a mapped body is made of. No entry for a body not mapped.
    pub mapped_genera: Vec<(i32, Vec<String>)>,
    /// `Status.json`'s `GuiFocus` ([`StatusData::gui_focus`]): the maps stop the temporal anti-aliasing.
    pub gui_focus: u8,
    /// What Cuppy watches ([`crate::cuppy::brain::Flight`]): the whole `Status.json`, the main
    /// tank's size in tons (0 when unknown) and the commander's name.
    pub status: StatusData,
    pub fuel_capacity: f32,
    pub commander: String,
}

/// The signals of one body, as the system scan (FSS) and the surface map told them.
#[derive(Clone, Default)]
pub struct Signs {
    /// Biological and geological signals; `None` while no scan counted them.
    pub bio: Option<u32>,
    pub geo: Option<u32>,
    /// The genera a surface map named.
    pub genuses: Vec<GenusSignal>,
    /// The system scan found every body: a body without a signal count then has none.
    pub all_found: bool,
}

impl Signs {
    fn of(data: &JournalData, body_id: i32) -> Self {
        let saa = data.saa_data.get(&body_id);
        let signals = saa.map(|s| &s.signals).or_else(|| data.fss_signals.get(&body_id));
        let count = |is: fn(&BodySignal) -> bool| signals.map(|sigs| sigs.iter().filter(|s| is(s)).map(|s| s.count.max(0) as u32).sum());
        Signs {
            bio: count(BodySignal::is_biological),
            geo: count(BodySignal::is_geological),
            genuses: saa.map(|s| s.genuses.clone()).unwrap_or_default(),
            all_found: data.fss_all_bodies_found,
        }
    }
}

impl Place {
    pub fn of(data: &JournalData) -> Self {
        Place {
            body_name: data.body_name_here().to_string(),
            near_body_name: data.status.body_name.clone(),
            jump: data.witch_space.then(|| data.jump_star_class.clone()),
            jump_system: data.jump_system(),
            bodies: data.bodies.clone(),
            system_name: data.current_system.as_ref().map(|s| s.name.clone()).unwrap_or_default(),
            system_address: data.current_system.as_ref().map_or(0, |s| s.system_address),
            position: data.current_system.as_ref().and_then(|s| s.star_pos),
            populated: data.current_system.as_ref().is_some_and(|s| s.population > 0),
            route_ahead: data.current_system.as_ref().and_then(|here| data.route.iter().position(|s| s.system_address == here.system_address)).map(|i| data.route[i + 1..].to_vec()).unwrap_or_default(),
            bio_bodies: data.bodies.iter().filter_map(|b| Signs::of(data, b.body_id).bio.filter(|n| *n > 0).map(|n| (b.body_id, n))).collect(),
            mapped_genera: data.bodies.iter().filter_map(|b| data.saa_data.get(&b.body_id).filter(|s| !s.genuses.is_empty()).map(|s| (b.body_id, s.genuses.iter().map(|g| g.symbol.clone()).collect()))).collect(),
            sampling: data.sampling.clone(),
            stand: data.status.latitude.zip(data.status.longitude).map(|(latitude, longitude)| Stand {
                latitude,
                longitude,
                heading: data.status.heading.unwrap_or(0.0),
                radius: data.status.planet_radius.unwrap_or(0.0),
            }),
            near_signs: data.bodies.iter().find(|b| !b.body_name.is_empty() && b.body_name == data.status.body_name).map(|b| Signs::of(data, b.body_id)),
            gui_focus: data.status.gui_focus,
            status: data.status.clone(),
            fuel_capacity: data.pilot.fuel_capacity,
            commander: data.pilot.name.clone(),
        }
    }
}

/// Where a reader publishes its [`Place`].
pub type PlaceSink = std::sync::Arc<std::sync::Mutex<Place>>;

/// Who else gets each snapshot as the reader thread reads it, before the UI sees it: the UI
/// only runs while its window is shown.
#[derive(Clone, Default)]
pub struct Sinks {
    /// Where the commander is, for the ground tint's writer.
    pub place: Option<PlaceSink>,
    /// The alerts, evaluated and spoken without waiting for the UI.
    pub alerts: Option<crate::alert_service::AlertSink>,
}

pub(super) fn publish(sinks: &Sinks, data: &JournalData) {
    if let Some(sink) = &sinks.place {
        *sink.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Place::of(data);
    }
    if let Some(alerts) = &sinks.alerts {
        alerts.ingest(data);
    }
}

pub struct JournalReader {
    handle: Option<thread::JoinHandle<()>>,
    should_stop: std::sync::Arc<AtomicBool>,
    receiver: mpsc::Receiver<JournalData>,
    sinks: Sinks,
}

impl JournalReader {
    pub fn start(
        journal_dir: PathBuf,
        api_url: Option<String>,
        eddn: Option<crate::eddn::EddnConfig>,
    ) -> Self {
        Self::start_with_sinks(journal_dir, api_url, eddn, Sinks::default())
    }

    /// [`Self::start`], also handing every snapshot to `sinks` on the reader's thread.
    pub fn start_with_sinks(
        journal_dir: PathBuf,
        api_url: Option<String>,
        eddn: Option<crate::eddn::EddnConfig>,
        sinks: Sinks,
    ) -> Self {
        info!("Initializing journal reader for: {}", journal_dir.display());
        let (tx, rx) = mpsc::channel();
        let should_stop = std::sync::Arc::new(AtomicBool::new(false));
        let stop_flag = should_stop.clone();
        let thread_sinks = sinks.clone();

        let eddn_tx_opt = eddn.map(crate::eddn::start_uploader);

        let upload_tx_opt = api_url.filter(|u| !u.is_empty()).map(|url| {
            let (upload_tx, upload_rx) = mpsc::channel::<String>();
            let upload_journal_dir = journal_dir.clone();
            thread::spawn(move || {
                let mut positions = crate::direct_upload::SystemPositions::from_latest_journal(&upload_journal_dir);
                let client = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(5))
                    .build()
                    .unwrap();
                let endpoint = format!("{}/api/v1/journal/event", url);
                for raw_line in upload_rx {
                    if let Ok(mut message) = serde_json::from_str::<serde_json::Value>(&raw_line) {
                        // Chat, other players' names and the commander's identity never leave the computer.
                        if !edcas_common::journal::privacy::scrub(&mut message) {
                            continue;
                        }
                        positions.apply(&mut message);
                        let wrapper = serde_json::json!({
                            "$schemaRef": "edcas-client-upload/v1",
                            "message": message
                        });
                        let _ = client.post(&endpoint).json(&wrapper).send();
                    }
                }
            });
            upload_tx
        });

        let handle = thread::spawn(move || {
            let mut journal_data = JournalData::new();

            info!("Loading existing journal files from: {}", journal_dir.display());
            load_existing_files(&journal_dir, &mut journal_data);
            load_cargo_file(&journal_dir.join("Cargo.json"), &mut journal_data);
            journal_data.backpack = load_onfoot_file(&journal_dir.join("Backpack.json"));
            journal_data.shiplocker = load_onfoot_file(&journal_dir.join("ShipLocker.json"));
            if let Some((mid, items)) = load_fc_materials_file(&journal_dir.join("FCMaterials.json")) {
                journal_data.carrier_fc_materials.insert(mid, items);
            }
            load_modules_file(&journal_dir.join("ModulesInfo.json"), &mut journal_data);
            if let Some(status) = load_status_file(&journal_dir.join("Status.json")) {
                journal_data.take_status(status);
            }
            info!("Loaded {} bodies from existing files", journal_data.bodies.len());

            // Seed EDDN augmentation state (game version, current system, cmdr) from the
            // current session file without re-uploading those historical events.
            if let Some(ref eddn_tx) = eddn_tx_opt {
                seed_eddn_state(&journal_dir, eddn_tx);
            }

            publish(&thread_sinks, &journal_data);
            let _ = tx.send(journal_data.clone());
            crate::wake::wake();

            watch_latest_file(
                &journal_dir,
                &mut journal_data,
                &tx,
                &thread_sinks,
                &stop_flag,
                &upload_tx_opt,
                &eddn_tx_opt,
            );
        });

        Self {
            handle: Some(handle),
            should_stop,
            receiver: rx,
            sinks,
        }
    }

    pub fn try_recv(&self) -> Option<JournalData> {
        self.receiver.try_recv().ok()
    }

    pub fn stop(&mut self) {
        info!("Stopping journal reader");
        self.should_stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }

    pub fn restart(
        &mut self,
        journal_dir: PathBuf,
        api_url: Option<String>,
        eddn: Option<crate::eddn::EddnConfig>,
    ) {
        self.stop();
        *self = Self::start_with_sinks(journal_dir, api_url, eddn, std::mem::take(&mut self.sinks));
    }
}

// Shorter initial delay in tests so retry-path tests don't take seconds.
#[cfg(not(test))]
pub(super) const RETRY_INITIAL_DELAY: Duration = Duration::from_millis(500);
#[cfg(test)]
pub(super) const RETRY_INITIAL_DELAY: Duration = Duration::from_millis(1);

pub(super) fn flush_batch(
    client: &reqwest::blocking::Client,
    endpoint: &str,
    batch: &[serde_json::Value],
    send_errors: &mut u64,
) {
    const MAX_RETRIES: u32 = 10;
    let mut delay = RETRY_INITIAL_DELAY;

    for attempt in 0..=MAX_RETRIES {
        let result = client.post(endpoint).json(batch).send();
        match result {
            Err(e) => {
                if attempt == MAX_RETRIES {
                    error!("Batch send failed ({} events) after {} attempts: {e:#}", batch.len(), attempt + 1);
                    *send_errors += 1;
                    return;
                }
                // Network / connect error — retry after backoff
            }
            Ok(r) => {
                let status = r.status().as_u16();
                match status {
                    200 | 202 | 204 => return, // success
                    503 | 504 | 429 => {
                        if attempt == MAX_RETRIES {
                            error!("Batch send failed ({} events) after {} attempts: HTTP {}", batch.len(), attempt + 1, status);
                            eprintln!("Upload error: HTTP {status} after {} retries ({} events in batch)", attempt + 1, batch.len());
                            *send_errors += 1;
                            return;
                        }
                        // Transient server overload — retry after backoff
                    }
                    other => {
                        error!("Batch send failed ({} events): HTTP {}", batch.len(), other);
                        eprintln!("Upload error: HTTP {other} ({} events in batch)", batch.len());
                        *send_errors += 1;
                        return;
                    }
                }
            }
        }
        thread::sleep(delay);
        delay = (delay * 2).min(Duration::from_secs(30));
    }
}

/// Starts a background thread that uploads all journal files (oldest first) to the server.
/// Returns a receiver that yields progress updates.
pub fn start_bulk_upload(
    journal_dir: PathBuf,
    api_url: String,
) -> mpsc::Receiver<BulkUploadProgress> {
    let (progress_tx, progress_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut files = find_all_journal_files(&journal_dir);
        files.reverse(); // oldest first
        let total = files.len();
        if total == 0 {
            let _ = progress_tx.send(BulkUploadProgress {
                current_file: 0,
                total_files: 0,
                lines_done: 0,
                done: true,
                error: Some("No journal files found".into()),
            });
            crate::wake::wake();
            return;
        }

        let client = match reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = progress_tx.send(BulkUploadProgress {
                    current_file: 0,
                    total_files: total,
                    lines_done: 0,
                    done: true,
                    error: Some(format!("Failed to create HTTP client: {e}")),
                });
                crate::wake::wake();
                return;
            }
        };
        let endpoint = format!("{}/api/v1/journal/events", api_url);
        info!("Starting batched upload to {}", endpoint);
        let mut lines_done: u64 = 0;
        let mut send_errors: u64 = 0;
        const BATCH_SIZE: usize = 50;
        // Oldest file first, so each scan follows the jump into its system.
        let mut positions = crate::direct_upload::SystemPositions::default();

        for (i, file) in files.iter().enumerate() {
            let mut batch: Vec<serde_json::Value> = Vec::with_capacity(BATCH_SIZE);

            if let Ok(content) = std::fs::read_to_string(file) {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.len() > 65_536 {
                        continue;
                    }
                    if let Ok(mut message) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        // Followed for positions, but not uploaded: see privacy::scrub.
                        let keep = edcas_common::journal::privacy::scrub(&mut message);
                        positions.apply(&mut message);
                        if !keep {
                            continue;
                        }
                        batch.push(serde_json::json!({
                            "$schemaRef": "edcas-client-upload/v1",
                            "message": message
                        }));
                        lines_done += 1;
                        if batch.len() >= BATCH_SIZE {
                            flush_batch(&client, &endpoint, &batch, &mut send_errors);
                            batch.clear();
                        }
                    }
                }
            }
            if !batch.is_empty() {
                flush_batch(&client, &endpoint, &batch, &mut send_errors);
            }

            let _ = progress_tx.send(BulkUploadProgress {
                current_file: i + 1,
                total_files: total,
                lines_done,
                done: i + 1 == total,
                error: if send_errors > 0 {
                    Some(format!("{send_errors} send error(s) — check log for details"))
                } else {
                    None
                },
            });
            crate::wake::wake();
        }
    });
    progress_rx
}

impl Drop for JournalReader {
    fn drop(&mut self) {
        self.should_stop.store(true, Ordering::SeqCst);
    }
}

pub(super) fn load_existing_files(
    dir: &Path,
    data: &mut JournalData,
) {
    if !dir.exists() || !dir.is_dir() {
        warn!("Journal directory does not exist: {}", dir.display());
        return;
    }
    let files = find_all_journal_files(dir);
    if files.is_empty() {
        warn!("No journal file found in: {}", dir.display());
        return;
    }

    // Seed carrier cargo from the persisted snapshot; these carriers are skipped
    // during backfill to avoid double-counting events already included in the snapshot.
    let seeded_ids = seed_my_carrier_cargo(data);

    let session = last_session_len(&files);

    // Backfill carrier cargo from previous sessions before processing the current
    // one so that chronological order is preserved for correct running totals.
    let prev_files: Vec<PathBuf> = files.iter().skip(session).take(15).rev().cloned().collect();
    if !prev_files.is_empty() {
        info!("Backfilling carrier cargo from {} previous journal files", prev_files.len());
        backfill_carrier_cargo(&prev_files, data, &seeded_ids);
    }

    for file in files[..session].iter().rev() {
        info!("Loading journal file: {}", file.display());
        read_file_lines(file, data, None, None);
    }
    // After replaying the journal the skip-window is no longer needed; live events must
    // always be applied unconditionally.
    data.carrier_cargo_skip_before = None;

    backfill_current_system(dir, data);
    backfill_engineering(&files, data);
}

/// Fills in the engineers' standing and the stored modules from older journals (`files`, newest
/// first). Not every session tells them: a second login in one evening can lack the engineers
/// (2026-12-22), and the storage is told only when outfitting is opened.
pub(super) fn backfill_engineering(files: &[PathBuf], data: &mut JournalData) {
    let mut all_engineers = false;
    for path in files.iter().take(BACKFILL_MAX_FILES) {
        if all_engineers && data.stored_modules.is_some() {
            return;
        }
        let Ok(file) = File::open(path) else { continue };
        let told: Vec<serde_json::Value> = BufReader::new(file)
            .lines()
            .map_while(Result::ok)
            .filter(|l| l.contains("\"EngineerProgress\"") || l.contains("\"StoredModules\""))
            .filter_map(|l| serde_json::from_str(&l).ok())
            .collect();
        // The newest word on each counts, so also within the file from the end.
        for v in told.iter().rev() {
            match v["event"].as_str() {
                Some("EngineerProgress") if !all_engineers => {
                    for (name, standing) in engineer_standings(v) {
                        data.engineers.entry(name).or_insert(standing);
                    }
                    all_engineers = v["Engineers"].is_array();
                }
                Some("StoredModules") if data.stored_modules.is_none() => data.stored_modules = Some(parse_stored_modules(v)),
                _ => {}
            }
        }
    }
}

/// Most journals [`last_session_len`] walks back for the start of the last session.
pub(super) const SESSION_MAX_FILES: usize = 30;

/// How many of the newest journals (`files`, newest first) make up the last play session:
/// those up to and including the newest one with a `LoadGame`, the game loading into the
/// galaxy. Replaying them gives the commander, ship, cargo, materials and place where the
/// last session left them, with the game closed too.
///
/// The newest journal alone isn't that. Starting the game and quitting at the main menu
/// writes a journal of a `Fileheader`, a few `Friends` and a `Shutdown` (130 of one
/// commander's 1,962 journals had no `LoadGame` on 2026-11-23, 121 of them 6 lines or
/// fewer), and a long session goes on in a second part (`Journal.<time>.02.log`)
/// without the `LoadGame` and `Location` of the first. With no
/// `LoadGame` among the [`SESSION_MAX_FILES`] newest, the newest journal alone.
pub(super) fn last_session_len(files: &[PathBuf]) -> usize {
    files
        .iter()
        .take(SESSION_MAX_FILES)
        .position(|f| journal_loads_game(f))
        .map_or(1, |i| i + 1)
        .min(files.len())
}

/// Whether the journal at `path` holds a `LoadGame`.
pub(super) fn journal_loads_game(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    BufReader::new(file).lines().map_while(Result::ok).any(|line| line.contains("\"event\":\"LoadGame\""))
}

/// Most older journals [`backfill_current_system`] walks back when it can't find the
/// arrival in the current system.
pub(super) const BACKFILL_MAX_FILES: usize = 100;

/// Whether the journal at `path` holds an arrival in the system: an `FSDJump` or
/// `CarrierJump` into it. A `Location` is no arrival, every game start writes one.
pub(super) fn journal_arrives_in(path: &Path, system_address: i64) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    BufReader::new(file).lines().map_while(Result::ok).any(|line| {
        (line.contains("\"FSDJump\"") || line.contains("\"CarrierJump\""))
            && serde_json::from_str::<serde_json::Value>(&line).is_ok_and(|v| {
                matches!(v["event"].as_str(), Some("FSDJump" | "CarrierJump"))
                    && v["SystemAddress"].as_i64() == Some(system_address)
            })
    })
}

/// Adds the current system's scans from older journals to what the newest one has.
///
/// A game session starts with `Location`, so the scans of the system it starts in were
/// written in earlier sessions. After a restart while landed at Hegoea EN-F b39-0 B 6
/// (2026-10-14), the new journal held that body's signals alone and the 16 others were
/// lost. What this session logged wins; older scans only fill in what it hasn't.
///
/// Every restart writes another journal, so how far back the scans are isn't a fixed
/// number of files: on 2026-10-26 the commander scanned Hegoea CX-B d13-3 4 a, restarted
/// the game 10 times in that system, and the scan sat 11 files back. The walk goes back
/// to the journal of the arrival in the system (capped at [`BACKFILL_MAX_FILES`] when
/// there is none).
pub(super) fn backfill_current_system(dir: &Path, data: &mut JournalData) {
    data.needs_backfill = false;
    let Some(system_address) = data.current_system.as_ref().map(|s| s.system_address) else {
        return;
    };
    // Newest first, up to and including the journal of the arrival.
    let mut older: Vec<PathBuf> = Vec::new();
    for file in find_all_journal_files(dir).into_iter().skip(1).take(BACKFILL_MAX_FILES) {
        let arrived = journal_arrives_in(&file, system_address);
        older.push(file);
        if arrived {
            break;
        }
    }
    // Oldest first, so a later visit's scans win among the older ones.
    let mut earlier = JournalData::new();
    for file in older.iter().rev() {
        load_previous_scans_for_system(file, system_address, &mut earlier, None);
    }
    if !earlier.bodies.is_empty() || !earlier.saa_data.is_empty() || !earlier.fss_signals.is_empty() {
        info!(
            "Backfilled {} bodies and {} surface scans of the current system from earlier journals",
            earlier.bodies.len(),
            earlier.saa_data.len()
        );
    }
    merge_earlier_scans(data, earlier);
    // The walk ends at this visit's arrival: the visits before it come through the scan index.
    data.needs_history = true;
}

/// Adds older scans of the current system to `data`: what `data` holds wins, the older
/// journals only fill in what it hasn't.
pub(super) fn merge_earlier_scans(data: &mut JournalData, earlier: JournalData) {
    for body in earlier.bodies {
        match data.bodies.iter_mut().find(|b| b.body_id == body.body_id) {
            Some(current) => {
                current.mapped = current.mapped.or(body.mapped);
                if body.footfall {
                    // As in upsert_body: the footfall the galaxy knew before the commander's.
                    current.footfall = true;
                    if let (Some(now), Some(was)) = (current.discovery.as_mut(), body.discovery) {
                        now.footfalled = was.footfalled.or(now.footfalled);
                    }
                }
            }
            None => data.bodies.push(body),
        }
    }
    for (id, signals) in earlier.fss_signals {
        data.fss_signals.entry(id).or_insert(signals);
    }
    for (id, saa) in earlier.saa_data {
        data.saa_data.entry(id).or_insert(saa);
    }
    data.fss_body_count = data.fss_body_count.or(earlier.fss_body_count);
    data.fss_non_body_count = data.fss_non_body_count.or(earlier.fss_non_body_count);
    data.fss_all_bodies_found |= earlier.fss_all_bodies_found;
}

pub(super) fn seed_my_carrier_cargo(data: &mut JournalData) -> std::collections::HashSet<i64> {
    let mc = crate::my_carriers::MyCarriersData::load();
    let seeded: std::collections::HashSet<i64> = mc.carriers.keys().copied().collect();
    // If the snapshot was saved mid-session, skip CargoTransfer events that are already
    // captured in the snapshot (timestamp ≤ snapshot_timestamp) to prevent double-counting
    // when EDCAS is restarted without closing the game.
    if !mc.snapshot_timestamp.is_empty() {
        data.carrier_cargo_skip_before = Some(mc.snapshot_timestamp);
    }
    data.carrier_cargo_seeded = seeded.clone();
    for (market_id, cargo) in mc.carriers {
        data.carrier_cargo.insert(market_id, cargo);
    }
    seeded
}

pub(super) fn backfill_carrier_cargo(
    files: &[PathBuf],
    data: &mut JournalData,
    skip_ids: &std::collections::HashSet<i64>,
) {
    for path in files {
        let file = match File::open(path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        let reader = BufReader::new(file);
        let mut docked_carrier_market_id: Option<i64> = None;

        for line in reader.lines().flatten() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let v: serde_json::Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(_) => continue,
            };
            match v["event"].as_str().unwrap_or("") {
                "Docked" => {
                    if v["StationType"].as_str() == Some("FleetCarrier") {
                        docked_carrier_market_id = v["MarketID"].as_i64();
                    } else {
                        docked_carrier_market_id = None;
                    }
                }
                "Location" => {
                    if v["Docked"].as_bool() == Some(true)
                        && v["StationType"].as_str() == Some("FleetCarrier")
                    {
                        docked_carrier_market_id = v["MarketID"].as_i64();
                    } else {
                        docked_carrier_market_id = None;
                    }
                }
                "Undocked" => {
                    docked_carrier_market_id = None;
                }
                "CargoTransfer" => {
                    if let Some(market_id) = docked_carrier_market_id {
                        // Skip carriers already seeded from the persisted snapshot
                        if skip_ids.contains(&market_id) {
                            continue;
                        }
                        if let Some(transfers) = v["Transfers"].as_array() {
                            let cargo = data.carrier_cargo.entry(market_id).or_default();
                            for t in transfers {
                                let name = t["Type"].as_str().unwrap_or("").to_lowercase();
                                if name.is_empty() {
                                    continue;
                                }
                                if let Some(loc) =
                                    t["Type_Localised"].as_str().filter(|s| !s.is_empty())
                                {
                                    data.commodity_names
                                        .entry(name.clone())
                                        .or_insert_with(|| loc.to_string());
                                }
                                let count = t["Count"].as_i64().unwrap_or(0) as i32;
                                match t["Direction"].as_str().unwrap_or("") {
                                    "tocarrier" => *cargo.entry(name).or_insert(0) += count,
                                    "toship" => {
                                        let e = cargo.entry(name).or_insert(0);
                                        *e = (*e - count).max(0);
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

pub(super) fn watch_latest_file(
    dir: &Path,
    data: &mut JournalData,
    tx: &mpsc::Sender<JournalData>,
    sinks: &Sinks,
    stop_flag: &AtomicBool,
    upload_tx: &Option<mpsc::Sender<String>>,
    eddn_tx: &Option<mpsc::Sender<crate::eddn::EddnInput>>,
) {
    // Initialise to the file already loaded by load_existing_files so the first loop
    // iteration does an incremental tail rather than a redundant full re-read.
    let mut last_file: Option<PathBuf> = find_latest_journal_file(dir);
    let mut last_position: u64 = last_file.as_ref()
        .and_then(|f| f.metadata().ok())
        .map(|m| m.len())
        .unwrap_or(0);
    // The latest journal file only changes when a new one is created (game restart /
    // log rollover), which bumps the *directory* mtime — appends to the current file
    // don't. So cache the latest file and only re-scan the dir (read_dir + parse +
    // sort of every .log) when the dir mtime changes, instead of every tick.
    let mut latest_file: Option<PathBuf> = last_file.clone();
    let mut last_dir_mtime: Option<SystemTime> = dir.metadata().and_then(|m| m.modified()).ok();
    // Seed the companion-file mtimes to their current on-disk values (mirroring how
    // `last_position` is seeded to end-of-file) so the first loop iteration does not treat
    // pre-existing files as "changed" and re-upload stale data left over from a previous
    // session. Only files the game writes *while we are running* are uploaded.
    let mtime_of = |name: &str| -> Option<SystemTime> {
        dir.join(name).metadata().and_then(|m| m.modified()).ok()
    };
    let mut last_cargo_mtime = mtime_of("Cargo.json");
    let mut last_backpack_mtime = mtime_of("Backpack.json");
    let mut last_shiplocker_mtime = mtime_of("ShipLocker.json");
    let mut last_fc_materials_mtime = mtime_of("FCMaterials.json");
    let mut last_modules_mtime = mtime_of("ModulesInfo.json");
    let mut last_market_mtime = mtime_of("Market.json");
    let mut last_outfitting_mtime = mtime_of("Outfitting.json");
    let mut last_shipyard_mtime = mtime_of("Shipyard.json");
    let mut shipyard_polls = 0;
    let mut last_navroute_mtime = mtime_of("NavRoute.json");
    // The route itself is read at once: a route plotted before EDCAS started still holds.
    data.route = load_route_file(&dir.join("NavRoute.json"));
    publish(sinks, data);
    let mut last_status_mtime = mtime_of("Status.json");
    let mut status_seq: u64 = 0;
    // The scan index's first build reads every journal (1.4 GB, 1,961 journals: 3.1 s from
    // disk, 0.9 s from the cache in a release build, 2026-12-17), so it runs on a thread of
    // its own and the reader goes on meanwhile; earlier visits wait for it.
    let mut scan_index: Option<ScanIndex> = None;
    let (index_tx, index_rx) = mpsc::channel();
    let index_dir = dir.to_path_buf();
    thread::spawn(move || {
        let mut index = ScanIndex::default();
        index.refresh(&find_all_journal_files(&index_dir));
        let _ = index_tx.send(index);
    });

    loop {
        if stop_flag.load(Ordering::SeqCst) {
            return;
        }

        let mut changed = false;

        // ── Journal file ──────────────────────────────────────────
        // Re-scan for a newer file only when the directory mtime changed; otherwise
        // keep tailing the cached latest file (one cheap dir stat vs a full rescan).
        let dir_mtime = dir.metadata().and_then(|m| m.modified()).ok();
        if dir_mtime != last_dir_mtime {
            last_dir_mtime = dir_mtime;
            latest_file = find_latest_journal_file(dir);
        }
        if let Some(active) = latest_file.clone() {
            let file_changed = last_file.as_ref() != Some(&active);
            if file_changed {
                info!("Journal file changed to: {}", active.display());
                last_file = Some(active.clone());
                data.clear();
                // Re-seed persisted carrier cargo so it survives new-session clear.
                // A new journal file always means a fresh game session, so any snapshot
                // timestamp is from before this session — no skip needed.
                seed_my_carrier_cargo(data);
                data.carrier_cargo_skip_before = None;
                read_file_lines(&active, data, upload_tx.as_ref(), eddn_tx.as_ref());
                // A new journal usually holds the Location of a game restart in the system
                // already held, with its scans: nothing to fetch. The walk through the
                // older journals is for a Location in another system or without scans.
                if data.needs_backfill {
                    backfill_current_system(dir, data);
                }
                last_position = active.metadata().map(|m| m.len()).unwrap_or(0);
                changed = true;
            } else if let Ok(metadata) = active.metadata() {
                let file_size = metadata.len();
                if file_size > last_position {
                    if let Ok(mut file) = OpenOptions::new().read(true).open(&active) {
                        let _ = file.seek(SeekFrom::Start(last_position));
                        let reader = BufReader::new(file);
                        for line in reader.lines().flatten() {
                            let trimmed = line.trim().to_owned();
                            if !trimmed.is_empty() {
                                data.process_line(&trimmed);
                                if let Some(ref ed_tx) = eddn_tx {
                                    let _ = ed_tx.send(crate::eddn::EddnInput::Line(trimmed.clone()));
                                }
                                if let Some(ref up_tx) = upload_tx {
                                    let _ = up_tx.send(trimmed);
                                }
                                changed = true;
                            }
                        }
                        last_position = file_size;
                        // The game creates its journal before it writes the Location, so
                        // that line arrives here, not in the read of the new file above.
                        if data.needs_backfill {
                            backfill_current_system(dir, data);
                        }
                    }
                }
            }
        }

        // An arrival: the commander's scans of this system from visits before this one.
        if scan_index.is_none() {
            scan_index = index_rx.try_recv().ok();
        }
        if let Some(index) = scan_index.as_mut().filter(|_| data.needs_history) {
            changed |= backfill_earlier_visits(dir, data, index);
        }

        // ── Inventory JSON files ──────────────────────────────────
        let cargo_path = dir.join("Cargo.json");
        if let Ok(mtime) = cargo_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_cargo_mtime {
                last_cargo_mtime = Some(mtime);
                load_cargo_file(&cargo_path, data);
                changed = true;
            }
        }

        let backpack_path = dir.join("Backpack.json");
        if let Ok(mtime) = backpack_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_backpack_mtime {
                last_backpack_mtime = Some(mtime);
                data.backpack = load_onfoot_file(&backpack_path);
                changed = true;
            }
        }

        let shiplocker_path = dir.join("ShipLocker.json");
        if let Ok(mtime) = shiplocker_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_shiplocker_mtime {
                last_shiplocker_mtime = Some(mtime);
                data.shiplocker = load_onfoot_file(&shiplocker_path);
                changed = true;
            }
        }

        let fc_materials_path = dir.join("FCMaterials.json");
        if let Ok(mtime) = fc_materials_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_fc_materials_mtime {
                last_fc_materials_mtime = Some(mtime);
                if let Some((mid, items)) = load_fc_materials_file(&fc_materials_path) {
                    data.carrier_fc_materials.insert(mid, items);
                }
                changed = true;
            }
        }

        let modules_path = dir.join("ModulesInfo.json");
        if let Ok(mtime) = modules_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_modules_mtime {
                last_modules_mtime = Some(mtime);
                load_modules_file(&modules_path, data);
                changed = true;
            }
        }

        // ── Station companion files (uploaded to server when an API URL is set) ──
        let market_path = dir.join("Market.json");
        if let Ok(mtime) = market_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_market_mtime {
                last_market_mtime = Some(mtime);
                if let Some(ref up_tx) = upload_tx {
                    upload_companion_file(&market_path, up_tx);
                }
                if let Some(ref ed_tx) = eddn_tx {
                    send_companion_to_eddn(&market_path, crate::eddn::CompanionKind::Market, ed_tx);
                }
                if let Some((mid, commodities)) = load_market_file(&market_path) {
                    if let Some(station) = data.visited_stations.iter_mut().find(|s| s.market_id == mid) {
                        station.commodities = commodities.clone();
                    }
                    data.local_market = Some((mid, commodities));
                    changed = true;
                }
            }
        }

        let outfitting_path = dir.join("Outfitting.json");
        if let Ok(mtime) = outfitting_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_outfitting_mtime {
                last_outfitting_mtime = Some(mtime);
                if let Some(ref up_tx) = upload_tx {
                    upload_companion_file(&outfitting_path, up_tx);
                }
                if let Some(ref ed_tx) = eddn_tx {
                    send_companion_to_eddn(
                        &outfitting_path,
                        crate::eddn::CompanionKind::Outfitting,
                        ed_tx,
                    );
                }
            }
        }

        let shipyard_path = dir.join("Shipyard.json");
        if let Ok(mtime) = shipyard_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_shipyard_mtime {
                let judged = judge_shipyard(dir, &shipyard_path);
                // The `StoredShips` line written with the file may not be in the
                // journal yet: look again on the next polls before giving up.
                if judged == ShipyardFile::Unsure && shipyard_polls < SHIPYARD_POLLS {
                    shipyard_polls += 1;
                } else {
                    last_shipyard_mtime = Some(mtime);
                    shipyard_polls = 0;
                    match judged {
                        ShipyardFile::Stock => {
                            if let Some(ref up_tx) = upload_tx {
                                upload_companion_file(&shipyard_path, up_tx);
                            }
                            if let Some(ref ed_tx) = eddn_tx {
                                send_companion_to_eddn(
                                    &shipyard_path,
                                    crate::eddn::CompanionKind::Shipyard,
                                    ed_tx,
                                );
                            }
                        }
                        ShipyardFile::OwnFleet => {
                            info!("Shipyard.json lists the commander's own ships, not the station's stock — not uploading it")
                        }
                        ShipyardFile::Unsure => {
                            warn!("Shipyard.json came without a StoredShips event to check it against — not uploading it")
                        }
                    }
                }
            }
        }

        // NavRoute.json holds the plotted route; the journal only carries a bare `NavRoute`
        // marker, so the route waypoints can only be shared from this file. EDDN-only — the
        // server already receives the marker event via the journal line stream.
        let navroute_path = dir.join("NavRoute.json");
        if let Ok(mtime) = navroute_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_navroute_mtime {
                last_navroute_mtime = Some(mtime);
                data.route = load_route_file(&navroute_path);
                changed = true;
                if let Some(ref ed_tx) = eddn_tx {
                    send_companion_to_eddn(
                        &navroute_path,
                        crate::eddn::CompanionKind::NavRoute,
                        ed_tx,
                    );
                }
            }
        }

        // ── Status.json (live telemetry: fuel, hull, pips, flags) ──
        let status_path = dir.join("Status.json");
        if let Ok(mtime) = status_path.metadata().and_then(|m| m.modified()) {
            if Some(mtime) != last_status_mtime {
                last_status_mtime = Some(mtime);
                if let Some(mut status) = load_status_file(&status_path) {
                    status_seq += 1;
                    status.status_seq = status_seq;
                    data.take_status(status);
                    changed = true;
                }
            }
        }

        if changed {
            publish(sinks, data);
            let _ = tx.send(data.clone());
            crate::wake::wake();
        }

        thread::sleep(Duration::from_millis(500));
    }
}

pub(super) fn upload_companion_file(path: &Path, tx: &std::sync::mpsc::Sender<String>) {
    match std::fs::read_to_string(path) {
        Ok(content) => {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&content) {
                if let Ok(compact) = serde_json::to_string(&value) {
                    let _ = tx.send(compact);
                }
            }
        }
        Err(e) => error!("Failed to read companion file {}: {}", path.display(), e),
    }
}

/// Polls (half a second each) a changed `Shipyard.json` waits for its `StoredShips` line.
pub(super) const SHIPYARD_POLLS: u32 = 10;

/// What a `Shipyard.json` holds, judged against the journal lines written with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShipyardFile {
    /// What the station sells.
    Stock,
    /// The commander's own ships at the station (see
    /// [`edcas_common::journal::station::shipyard_is_own_fleet`]).
    OwnFleet,
    /// No `StoredShips` event for it (yet).
    Unsure,
}

pub(super) fn judge_shipyard(dir: &Path, path: &Path) -> ShipyardFile {
    let Some(shipyard) = std::fs::read_to_string(path)
        .ok()
        .and_then(|c| serde_json::from_str::<serde_json::Value>(&c).ok())
    else {
        return ShipyardFile::Unsure;
    };
    let Some(text) = find_latest_journal_file(dir).and_then(|f| std::fs::read_to_string(f).ok()) else {
        return ShipyardFile::Unsure;
    };
    let (mut stored, mut ship) = (None, None);
    for line in text.lines().filter(|l| l.contains("\"StoredShips\"") || l.contains("\"Loadout\"")) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        match v["event"].as_str() {
            Some("Loadout") => ship = v["Ship"].as_str().map(str::to_string),
            Some("StoredShips") if v["MarketID"] == shipyard["MarketID"] && v["timestamp"] == shipyard["timestamp"] => {
                stored = Some(v)
            }
            _ => {}
        }
    }
    match stored {
        None => ShipyardFile::Unsure,
        Some(s) if edcas_common::journal::station::shipyard_is_own_fleet(&shipyard, &s, ship.as_deref()) => {
            ShipyardFile::OwnFleet
        }
        Some(_) => ShipyardFile::Stock,
    }
}

/// Reads a companion file (Market/Outfitting/Shipyard.json) and forwards it to the EDDN
/// uploader, which converts it into the appropriate EDDN schema.
pub(super) fn send_companion_to_eddn(
    path: &Path,
    kind: crate::eddn::CompanionKind,
    tx: &mpsc::Sender<crate::eddn::EddnInput>,
) {
    match std::fs::read_to_string(path) {
        Ok(content) => {
            let _ = tx.send(crate::eddn::EddnInput::Companion { kind, content });
        }
        Err(e) => error!("Failed to read companion file {}: {}", path.display(), e),
    }
}

/// Feeds the current session file to the EDDN uploader as state-only input so that
/// augmentation data (game version, current system, commander) is available before any
/// live event is uploaded, without re-sending the historical events themselves.
pub(super) fn seed_eddn_state(dir: &Path, tx: &mpsc::Sender<crate::eddn::EddnInput>) {
    let Some(path) = find_latest_journal_file(dir) else {
        return;
    };
    if let Ok(content) = std::fs::read_to_string(&path) {
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                let _ = tx.send(crate::eddn::EddnInput::Seed(trimmed.to_owned()));
            }
        }
    }
}

pub(super) fn read_file_lines(
    path: &Path,
    data: &mut JournalData,
    upload_tx: Option<&mpsc::Sender<String>>,
    eddn_tx: Option<&mpsc::Sender<crate::eddn::EddnInput>>,
) {
    match File::open(path) {
        Ok(file) => {
            let reader = BufReader::new(file);
            for line in reader.lines().flatten() {
                let trimmed = line.trim().to_owned();
                if trimmed.is_empty() {
                    continue;
                }
                data.process_line(&trimmed);
                if let Some(tx) = eddn_tx {
                    if trimmed.len() <= 65_536 {
                        let _ = tx.send(crate::eddn::EddnInput::Line(trimmed.clone()));
                    }
                }
                if let Some(tx) = upload_tx {
                    // Skip large lines (NavRoute, ShipLocker snapshots) that have no server handler.
                    if trimmed.len() <= 65_536 {
                        let _ = tx.send(trimmed);
                    }
                }
            }
        }
        Err(e) => error!("Failed to open journal file {}: {}", path.display(), e),
    }
}

pub fn find_all_journal_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = read_dir
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext == "log")
                .unwrap_or(false)
        })
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            parse_journal_timestamp(&name).map(|ts| (e.path(), (ts, journal_part(&name))))
        })
        .collect();
    // A session's parts share its start time: `.02` comes after `.01`.
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.into_iter().map(|(path, _)| path).collect()
}

pub fn find_latest_journal_file(dir: &Path) -> Option<PathBuf> {
    find_all_journal_files(dir).into_iter().next()
}
