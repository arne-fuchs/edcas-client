//! The commander's own scans of the current system from visits before this one, however long ago.
//!
//! [`backfill_current_system`] walks back only to this visit's arrival (and at most
//! [`BACKFILL_MAX_FILES`] journals), and a live `FSDJump` starts the system empty. A system
//! scanned months ago then had the server's bodies alone, which carry no surface pressure
//! and no gas mix (`app::body_from_api`): no clouds, haze or dust were drawn on a methane
//! moon with 0.07 atm (edcas-client issue 14, 2026-12-13). The game writes no new `Scan` for
//! a body the commander scanned before, so the old journals are the only place the data is.
//!
//! [`ScanIndex`] knows which journals hold scans of which system. The watcher has it built
//! once on a thread of its own (a commander's journals run to gigabytes) and then reads on
//! only where a journal grew; every arrival reads just the few journals that matter.

use super::*;

/// The events [`load_previous_scans_for_system`] takes from a journal. Each names its own
/// system: a session's second part (`Journal.<time>.02.log`) goes on without a jump.
const SCAN_EVENTS: [&str; 8] = [
    "Scan",
    "ScanBaryCentre",
    "FSSDiscoveryScan",
    "FSSAllBodiesFound",
    "FSSBodySignals",
    "SAASignalsFound",
    "SAAScanComplete",
    "Disembark",
];

/// Which journals hold scans of which system.
#[derive(Default)]
pub struct ScanIndex {
    /// How far each journal has been read, to the end of its last whole line. Journals only
    /// grow; one that shrank is read again from the start.
    read: HashMap<PathBuf, u64>,
    /// System address → the journals with its scans.
    by_system: HashMap<i64, Vec<PathBuf>>,
}

impl ScanIndex {
    /// Reads the journals of `files` (newest first) that are new or grew since the last call,
    /// and forgets those that are gone.
    pub fn refresh(&mut self, files: &[PathBuf]) {
        let started = std::time::Instant::now();
        let present: std::collections::HashSet<&PathBuf> = files.iter().collect();
        if self.read.keys().any(|f| !present.contains(f)) {
            self.read.retain(|f, _| present.contains(f));
            self.by_system.retain(|_, list| {
                list.retain(|f| present.contains(f));
                !list.is_empty()
            });
        }
        let (mut journals, mut bytes) = (0usize, 0u64);
        for (i, file) in files.iter().enumerate() {
            let Ok(len) = file.metadata().map(|m| m.len()) else { continue };
            let from = match self.read.get(file) {
                Some(&at) if at == len => continue,
                Some(&at) if at < len => at,
                _ => 0,
            };
            let Some((upto, systems)) = systems_scanned_in(file, from, i == 0) else { continue };
            journals += 1;
            bytes += upto - from;
            self.read.insert(file.clone(), upto);
            for system in systems {
                let list = self.by_system.entry(system).or_default();
                if !list.contains(file) {
                    list.push(file.clone());
                }
            }
        }
        if journals > 0 {
            info!(
                "Scan index: read {journals} journals ({} MB) in {} ms, {} systems with scans",
                bytes / 1_000_000,
                started.elapsed().as_millis(),
                self.by_system.len()
            );
        }
    }

    /// The journals with scans of `system_address`.
    pub fn files_for(&self, system_address: i64) -> &[PathBuf] {
        self.by_system.get(&system_address).map_or(&[], Vec::as_slice)
    }
}

/// The systems a journal's [`SCAN_EVENTS`] name from byte `from` on, and how far that read.
/// In the newest journal (`growing`) the read ends with its last whole line. `None` when the
/// journal can't be read.
fn systems_scanned_in(path: &Path, from: u64, growing: bool) -> Option<(u64, Vec<i64>)> {
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    // The game may be writing the newest journal's last line: it waits for the next call.
    let whole = if growing { bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1) } else { bytes.len() };
    let text = String::from_utf8_lossy(&bytes[..whole]);
    let mut found: Vec<i64> = Vec::new();
    for line in text.lines() {
        let Some(system) = event_name(line).filter(|e| SCAN_EVENTS.contains(e)).and_then(|_| system_address_in(line)) else {
            continue;
        };
        if !found.contains(&system) {
            found.push(system);
        }
    }
    Some((from + whole as u64, found))
}

/// The `"event"` of a journal line, which the game writes right after the timestamp.
fn event_name(line: &str) -> Option<&str> {
    const KEY: &str = "\"event\":\"";
    let mut head = line.len().min(120);
    while !line.is_char_boundary(head) {
        head -= 1;
    }
    let at = line[..head].find(KEY)? + KEY.len();
    let len = line[at..].find('"')?;
    Some(&line[at..at + len])
}

/// The number after `"SystemAddress":` in a journal line.
fn system_address_in(line: &str) -> Option<i64> {
    const KEY: &str = "\"SystemAddress\":";
    let rest = line[line.find(KEY)? + KEY.len()..].trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '-')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Adds the commander's scans of the current system from earlier visits, through `index`:
/// bodies this visit doesn't hold, and their signals and surface maps. What is held wins,
/// as in [`backfill_current_system`]. Clears [`JournalData::needs_history`]; whether
/// anything came in.
///
/// Such a body's discovery stands as it was then: one that nobody had discovered has most
/// likely been sold since, and an "undiscovered" alert, a first-discovery mark or its value
/// with the first-discovery bonus would tell the commander something false. So it counts as
/// discovered, and its value (which hangs on that) is left out.
pub(super) fn backfill_earlier_visits(dir: &Path, data: &mut JournalData, index: &mut ScanIndex) -> bool {
    data.needs_history = false;
    let Some(system_address) = data.current_system.as_ref().map(|s| s.system_address) else {
        return false;
    };
    let files = find_all_journal_files(dir);
    index.refresh(&files);
    let wanted = index.files_for(system_address);
    if wanted.is_empty() {
        return false;
    }
    let started = std::time::Instant::now();
    let mut earlier = JournalData::new();
    // Oldest first, so a later visit's scans win among the older ones.
    let read: Vec<&PathBuf> = files.iter().rev().filter(|f| wanted.contains(f)).collect();
    for file in &read {
        load_previous_scans_for_system(file, system_address, &mut earlier, None);
    }
    for body in earlier.bodies.iter_mut().filter(|b| !data.bodies.iter().any(|held| held.body_id == b.body_id)) {
        if let Some(d) = body.discovery.as_mut() {
            d.discovered = true;
        }
        body.value = None;
    }
    let before = (data.bodies.len(), data.fss_signals.len(), data.saa_data.len());
    merge_earlier_scans(data, earlier);
    let added = data.bodies.len() - before.0;
    let changed = (data.bodies.len(), data.fss_signals.len(), data.saa_data.len()) != before;
    if changed {
        info!(
            "Added {added} bodies of the current system from the commander's scans on earlier visits ({} journals, {} ms)",
            read.len(),
            started.elapsed().as_millis()
        );
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_event_and_system_are_read_from_a_line() {
        let line = r#"{ "timestamp":"2025-07-28T18:43:40Z", "event":"FSSBodySignals", "BodyName":"X 1", "BodyID":3, "SystemAddress":51121247437961, "Signals":[] }"#;
        assert_eq!(event_name(line), Some("FSSBodySignals"));
        assert_eq!(system_address_in(line), Some(51121247437961));
        assert_eq!(event_name(r#"{ "timestamp":"2025-07-28T18:43:40Z", "event":"ScanBaryCentre" }"#), Some("ScanBaryCentre"));
        assert_eq!(system_address_in(r#"{ "event":"Music" }"#), None);
    }

    // A commander's or ship's name can put a letter of several bytes across the cut.
    #[test]
    fn a_multi_byte_letter_at_the_cut_is_no_panic() {
        let start = r#"{ "timestamp":"2026-01-01T00:00:00Z", "event":"Friends", "Name":""#;
        let line = format!("{start}{}Ä\" }}", "x".repeat(119 - start.len()));
        assert!(!line.is_char_boundary(120));
        assert_eq!(event_name(&line), Some("Friends"));
    }

    // The journal being written: a half line is left for the next look, and only the grown
    // part is read then.
    #[test]
    fn a_growing_journal_is_read_on_where_it_was_left() {
        let dir = std::env::temp_dir().join(format!("edcas-scan-index-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Journal.2026-01-01T000000.01.log");
        let scan = |addr: i64| format!(r#"{{ "timestamp":"2026-01-01T00:00:00Z", "event":"Scan", "BodyName":"A", "BodyID":1, "SystemAddress":{addr} }}"#);
        std::fs::write(&path, format!("{}\n{}", scan(1), &scan(2)[..40])).unwrap();
        let mut index = ScanIndex::default();
        index.refresh(std::slice::from_ref(&path));
        assert_eq!(index.files_for(1), std::slice::from_ref(&path));
        assert!(index.files_for(2).is_empty(), "half a line");

        std::fs::write(&path, format!("{}\n{}\n", scan(1), scan(2))).unwrap();
        index.refresh(std::slice::from_ref(&path));
        assert_eq!(index.files_for(2), std::slice::from_ref(&path));

        // Gone: forgotten.
        index.refresh(&[]);
        std::fs::remove_dir_all(&dir).ok();
        assert!(index.files_for(1).is_empty());
    }
}
