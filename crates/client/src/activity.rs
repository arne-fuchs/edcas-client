//! What EDCAS downloads and changes by itself, shown to the user.
//!
//! The client fetches files from the edcas server (3DMigoto, its own update) and writes into the
//! game folder (shader mods, the copies of the game's shaders), partly without a button press:
//! at its start and when the game closes. Until 0.43.320 all of that went to the log file only.
//! Every such piece of work now opens an entry here ([`begin`]); the window shows the running
//! one in the status bar, the result as a toast, and the whole list under Settings > Update.
//! The list is kept in `activity.json` beside the settings, so the entry of a client update is
//! still there after the restart it ends with.
//!
//! One global list behind a mutex: the work runs on threads of its own (`shader_mods::maintain`,
//! `shader_mods::start`, `updater::start`) that have no way to the `App`.

use std::sync::Mutex;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

/// How many entries the list keeps; the oldest go first.
const KEPT: usize = 60;
const FILE: &str = "activity.json";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum State {
    Running,
    Done,
    Failed,
}

/// One piece of work: what, when, how it went.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub started: DateTime<Local>,
    /// What it is, as the user reads it: "Shader mods update".
    pub title: String,
    pub state: State,
    /// While it runs: the step it is at. At its end: the result, or the error.
    pub text: String,
    /// Part done, 0 to 1, of a step that can tell (a download).
    #[serde(skip)]
    pub progress: Option<f32>,
}

#[derive(Default)]
struct Log {
    entries: Vec<Entry>,
    /// Ended and not yet shown as a toast.
    ended: Vec<Entry>,
    loaded: bool,
    next_id: u64,
}

static LOG: Mutex<Log> = Mutex::new(Log { entries: Vec::new(), ended: Vec::new(), loaded: false, next_id: 0 });

fn log() -> std::sync::MutexGuard<'static, Log> {
    let mut log = LOG.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !log.loaded {
        log.loaded = true;
        log.entries = read_file();
        // What ran when the last client ended never finished.
        for e in log.entries.iter_mut().filter(|e| e.state == State::Running) {
            e.state = State::Failed;
            e.text = format!("Not finished: the client was closed during \"{}\".", e.text);
        }
        log.next_id = log.entries.iter().map(|e| e.id + 1).max().unwrap_or(0);
    }
    log
}

fn path() -> std::path::PathBuf {
    crate::settings::config_dir().join(FILE)
}

fn read_file() -> Vec<Entry> {
    if cfg!(test) {
        return Vec::new();
    }
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn write_file(entries: &[Entry]) {
    if cfg!(test) {
        return;
    }
    match serde_json::to_string_pretty(entries) {
        Ok(json) => {
            if let Err(e) = std::fs::write(path(), json) {
                tracing::warn!("Activity: can't write {}: {e}", path().display());
            }
        }
        Err(e) => tracing::warn!("Activity: can't write the list: {e}"),
    }
}

/// A running piece of work. Ends with [`Activity::done`] or [`Activity::failed`]; dropped
/// without either (a panic on its thread), it counts as failed.
pub struct Activity {
    id: u64,
    ended: bool,
}

/// Opens an entry for work that starts now.
pub fn begin(title: &str) -> Activity {
    let mut log = log();
    let id = log.next_id;
    log.next_id += 1;
    log.entries.push(Entry { id, started: Local::now(), title: title.to_string(), state: State::Running, text: String::new(), progress: None });
    let extra = log.entries.len().saturating_sub(KEPT);
    log.entries.drain(0..extra);
    write_file(&log.entries);
    drop(log);
    crate::wake::wake();
    Activity { id, ended: false }
}

/// Notes work that is over when it is reported: one call for [`begin`] and its end.
pub fn note(title: &str, result: Result<&str, &str>) {
    let a = begin(title);
    match result {
        Ok(text) => a.done(text),
        Err(text) => a.failed(text),
    }
}

impl Activity {
    fn change(&self, f: impl FnOnce(&mut Entry)) -> Option<Entry> {
        let mut log = log();
        let entry = log.entries.iter_mut().find(|e| e.id == self.id)?;
        f(entry);
        Some(entry.clone())
    }

    /// The step it is at now.
    pub fn step(&self, text: &str) {
        self.change(|e| {
            e.text = text.to_string();
            e.progress = None;
        });
        crate::wake::wake();
    }

    /// The part of the current step that is done, 0 to 1.
    pub fn progress(&self, part: f32) {
        self.change(|e| e.progress = Some(part.clamp(0.0, 1.0)));
        crate::wake::wake();
    }

    fn end(&mut self, state: State, text: &str) {
        self.ended = true;
        let entry = self.change(|e| {
            e.state = state;
            e.text = text.to_string();
            e.progress = None;
        });
        let mut log = log();
        if let Some(entry) = entry {
            log.ended.push(entry);
        }
        write_file(&log.entries);
        drop(log);
        crate::wake::wake();
    }

    pub fn done(mut self, text: &str) {
        self.end(State::Done, text);
    }

    pub fn failed(mut self, text: &str) {
        self.end(State::Failed, text);
    }
}

impl Drop for Activity {
    fn drop(&mut self) {
        if !self.ended {
            self.end(State::Failed, "Stopped before its end; the log file has the cause.");
        }
    }
}

/// The work that runs now, the newest first in time of its start: the status bar's line.
pub fn running() -> Option<Entry> {
    log().entries.iter().rev().find(|e| e.state == State::Running).cloned()
}

/// Every entry, the newest first: the list under Settings > Update.
pub fn entries() -> Vec<Entry> {
    log().entries.iter().rev().cloned().collect()
}

/// The entries that ended since the last call, for the toasts.
pub fn take_ended() -> Vec<Entry> {
    std::mem::take(&mut log().ended)
}

/// The status bar's line for a running entry: "Client update: Downloading 42 %".
pub fn line(e: &Entry) -> String {
    let mut s = e.title.clone();
    if !e.text.is_empty() {
        s.push_str(": ");
        s.push_str(&e.text);
    }
    if let Some(p) = e.progress {
        s.push_str(&format!(" {:.0} %", p * 100.0));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    // One test: the list is global, and tests run side by side.
    #[test]
    fn an_entry_runs_ends_and_is_handed_to_the_toasts_once() {
        let a = begin("Test download");
        let id = a.id;
        let mine = |list: Vec<Entry>| list.into_iter().find(|e| e.id == id);
        a.step("Downloading");
        a.progress(0.416);
        let e = mine(entries()).expect("the entry is listed");
        assert_eq!(e.state, State::Running);
        assert_eq!(line(&e), "Test download: Downloading 42 %");
        assert!(running().is_some());
        // A new step has no part done yet.
        a.step("Checking the file");
        assert_eq!(line(&mine(entries()).unwrap()), "Test download: Checking the file");
        a.done("12 MB, checksum and signature fit.");
        let e = mine(entries()).unwrap();
        assert_eq!((e.state, e.text.as_str()), (State::Done, "12 MB, checksum and signature fit."));
        assert!(mine(take_ended()).is_some(), "an ended entry becomes a toast");
        assert!(mine(take_ended()).is_none(), "and only once");

        // Work that ends without a word (its thread died) is not left as running.
        let b = begin("Test update");
        let id_b = b.id;
        drop(b);
        let e = entries().into_iter().find(|e| e.id == id_b).unwrap();
        assert_eq!(e.state, State::Failed);

        note("Test repair", Err("the file is in use"));
        let e = entries().into_iter().next().unwrap();
        assert_eq!((e.title.as_str(), e.state, e.text.as_str()), ("Test repair", State::Failed, "the file is in use"));
    }
}
