//! Cuppy's memory of the time together: since when it is on, and how many jumps, landings,
//! scans and hours it was there for. The journals cannot tell this (they don't know when Cuppy
//! was on), so unlike the [`super::chronicle`] it has a file: [`file`], beside the settings.
//!
//! - It stays on this computer: nothing sends it anywhere, and Save Diagnostics leaves it out.
//! - Only what happens while Cuppy runs is counted; nothing is taken from older journals.
//! - The file is what counts. Deleted (by [`forget`] or by hand), also while Cuppy runs: it
//!   begins anew. Damaged: the same, without a word.
//! - A round number is told of once ([`Keeper::due`]). Nothing here knows how long the player
//!   was away, and no line may say it: a month that went by unseen is passed over in silence.
//! - What Cuppy told of the galaxy ([`super::lore`]) stands here too, by the facts' names: each is told once.
//! - And which lines it said last, by their names and without what filled them ([`super::lines::Turns::remember`]).
//! - The lists of round numbers grew once ([`MARKS`]): a memory from before that takes the new
//!   marks it has already passed as told, so they don't come all at once on its next start.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chrono::{DateTime, Months, Utc};
use edcas_common::format::group_thousands;
use serde::{Deserialize, Serialize};
use tracing::warn;

use super::chronicle::Counts;
use super::lines::Topic;

const FILE: &str = "cuppy_memory.json";
/// Changed counts are written at most this often; a crash costs no more than that.
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// The longest step that counts as flown: after the computer slept, the gap does not.
const LONGEST_STEP: Duration = Duration::from_secs(5);
/// A month or a year together is told of within so many days, else not at all.
const DATE_IS_NEWS: i64 = 7;

/// The numbers worth a word. The first ones come within the first evening.
const JUMPS: &[u64] = &[10, 25, 50, 100, 500, 1_000, 2_500, 5_000, 10_000, 25_000, 50_000, 100_000];
const LANDINGS: &[u64] = &[25, 100, 250, 500, 1_000, 2_500, 5_000];
const SCANS: &[u64] = &[1_000, 5_000, 10_000, 25_000, 50_000, 100_000, 250_000];
const HOURS: &[u64] = &[1, 10, 50, 100, 250, 500, 1_000, 2_500, 5_000];
/// Which lists of marks a memory knows: 1 since the early marks (10, 25, 50 jumps, an hour) came.
const MARKS: u32 = 1;

/// What Cuppy remembers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    /// When Cuppy was first switched on.
    pub since: DateTime<Utc>,
    #[serde(default)]
    pub counts: Counts,
    /// Flown together, in seconds.
    #[serde(default)]
    pub seconds: u64,
    #[serde(default)]
    told: Told,
    /// The lists of marks it was last saved with ([`MARKS`]); 0 before the early marks.
    #[serde(default)]
    marks: u32,
    /// The facts about the galaxy that were told, by their names ([`super::lore::Fact::id`]).
    #[serde(default)]
    pub lore: BTreeSet<String>,
    /// The names of the lines said, the newest last: each stands once.
    #[serde(default)]
    said: Vec<String>,
}

/// The highest mark of each kind that was told of, or passed over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Told {
    jumps: u64,
    landings: u64,
    scans: u64,
    hours: u64,
    months: u32,
}

/// A round number reached together.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub topic: Topic,
    /// As its lines name it: "1,000", "a month".
    pub fact: String,
    value: u64,
}

#[cfg(test)]
impl Mark {
    pub fn of(topic: Topic, fact: &str) -> Mark {
        Mark { topic, fact: fact.to_string(), value: 0 }
    }
}

impl Memory {
    fn new(now: DateTime<Utc>) -> Memory {
        Memory { since: now, marks: MARKS, ..Memory::default() }
    }

    /// A memory from older lists of marks: the marks it has passed and the old lists did not
    /// have are taken as told. None of them is said late.
    fn learn_new_marks(&mut self) {
        if self.marks >= MARKS {
            return;
        }
        let passed = |marks: &[u64], count: u64| marks.iter().rev().find(|m| **m <= count).copied().unwrap_or(0);
        let t = &mut self.told;
        t.jumps = t.jumps.max(passed(JUMPS, self.counts.jumps));
        t.landings = t.landings.max(passed(LANDINGS, self.counts.landings));
        t.scans = t.scans.max(passed(SCANS, self.counts.scans));
        t.hours = t.hours.max(passed(HOURS, self.seconds / 3600));
        self.marks = MARKS;
    }

    /// What the settings say of it.
    pub fn in_words(&self) -> String {
        let n = |n: u64, one: &str, many: &str| format!("{} {}", group_thousands(n as i64), if n == 1 { one } else { many });
        format!(
            "Together since {}: {}, {}, {}, {} of flying. Counted only while Cuppy is on, and kept only on this computer",
            self.since.with_timezone(&chrono::Local).format("%-d %B %Y"),
            n(self.counts.jumps, "jump", "jumps"),
            n(self.counts.landings, "landing", "landings"),
            n(self.counts.scans, "scan", "scans"),
            n(self.seconds / 3600, "hour", "hours"),
        )
    }

    /// Takes the dates that went by too long ago to be news as told.
    fn pass_old_dates(&mut self, now: DateTime<Utc>) {
        if let Some((months, at)) = self.last_date(now) {
            if months > self.told.months && (now - at).num_days() >= DATE_IS_NEWS {
                self.told.months = months;
            }
        }
    }

    /// The last round date that has passed, in months since the beginning: one, six, each year.
    fn last_date(&self, now: DateTime<Utc>) -> Option<(u32, DateTime<Utc>)> {
        let years = u32::try_from((now - self.since).num_days() / 365).unwrap_or(0);
        let dates = [1, 6, years.saturating_sub(1) * 12, years * 12];
        dates.into_iter().filter(|m| *m > 0).filter_map(|m| Some((m, self.since.checked_add_months(Months::new(m))?))).filter(|(_, at)| *at <= now).max()
    }

    /// A mark passed and not told of yet.
    fn due(&self, now: DateTime<Utc>) -> Option<Mark> {
        let date = self.last_date(now).filter(|(m, at)| *m > self.told.months && (now - *at).num_days() < DATE_IS_NEWS).map(|(m, _)| Mark {
            topic: Topic::TimeTogether,
            fact: match m {
                1 => "a month".to_string(),
                6 => "half a year".to_string(),
                12 => "a year".to_string(),
                m => format!("{} years", m / 12),
            },
            value: u64::from(m),
        });
        let numbers = [
            (Topic::JumpsTogether, JUMPS, self.counts.jumps, self.told.jumps),
            (Topic::LandingsTogether, LANDINGS, self.counts.landings, self.told.landings),
            (Topic::HoursTogether, HOURS, self.seconds / 3600, self.told.hours),
            (Topic::ScansTogether, SCANS, self.counts.scans, self.told.scans),
        ];
        date.or_else(|| {
            numbers.into_iter().find_map(|(topic, marks, count, told)| {
                let value = *marks.iter().rev().find(|m| **m <= count)?;
                let number = group_thousands(value as i64);
                let fact = match topic {
                    // A line that begins with it makes the capital.
                    Topic::HoursTogether if value == 1 => "one hour".to_string(),
                    Topic::HoursTogether => format!("{number} hours"),
                    _ => number,
                };
                (value > told).then_some(Mark { topic, fact, value })
            })
        })
    }

    fn told(&mut self, mark: &Mark) {
        let told = &mut self.told;
        match mark.topic {
            Topic::JumpsTogether => told.jumps = mark.value,
            Topic::LandingsTogether => told.landings = mark.value,
            Topic::HoursTogether => told.hours = mark.value,
            Topic::ScansTogether => told.scans = mark.value,
            _ => told.months = mark.value as u32,
        }
    }
}

/// One at a time looks at the file and changes it: else a save could bring back what the
/// window's Forget deleted a moment before.
static FILE_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    FILE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Where the memory is kept. Tests have none unless they name one (`tests::Scratch`).
pub fn file() -> Option<PathBuf> {
    #[cfg(test)]
    return tests::FILE_OF_TEST.with_borrow(Clone::clone);
    #[cfg(not(test))]
    Some(crate::settings::config_dir().join(FILE))
}

/// The memory in `path`; `None` when there is none, or none that can be read.
pub fn read(path: &Path) -> Option<Memory> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Deletes the memory. A Cuppy at work sees that and begins anew.
pub fn forget(path: &Path) -> std::io::Result<()> {
    let _one = lock();
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Keeps the memory while Cuppy is on, and saves it when dropped.
pub struct Keeper {
    path: PathBuf,
    memory: Memory,
    /// The chronicle's counts and the time at the last step.
    last: (Counts, Option<Instant>),
    /// Flown, and not a whole second yet.
    rest: Duration,
    /// The file was there after the last look: gone now means forgotten.
    on_disk: bool,
    changed: bool,
    /// When it was last written by the clock.
    saved: Option<Instant>,
    complained: bool,
}

impl Keeper {
    pub fn open(path: PathBuf, now: DateTime<Utc>) -> Keeper {
        let found = read(&path);
        let on_disk = found.is_some();
        let mut memory = found.unwrap_or_else(|| Memory::new(now));
        let old = memory.marks < MARKS;
        memory.learn_new_marks();
        Keeper {
            memory,
            on_disk,
            changed: !on_disk || old,
            path,
            last: (Counts::default(), None),
            rest: Duration::ZERO,
            saved: None,
            complained: false,
        }
    }

    /// Adds what happened since the last step. `counts`: the chronicle's, from 0 at its start;
    /// `flying`: the commander is in the game and the game runs.
    pub fn step(&mut self, now: Instant, date: DateTime<Utc>, counts: Counts, flying: bool) {
        if self.on_disk && !self.path.exists() {
            self.begin_anew(date);
        }
        let (before, then) = std::mem::replace(&mut self.last, (counts, Some(now)));
        let new = counts.since(before);
        if new != Counts::default() {
            self.memory.counts.add(new);
            self.changed = true;
        }
        if let Some(then) = then.filter(|_| flying) {
            self.rest += now.duration_since(then).min(LONGEST_STEP);
            if self.rest.as_secs() > 0 {
                self.memory.seconds += self.rest.as_secs();
                self.rest = Duration::from_nanos(u64::from(self.rest.subsec_nanos()));
                self.changed = true;
            }
        }
        self.memory.pass_old_dates(date);
        if self.changed && self.saved.is_none_or(|t| now.duration_since(t) >= SAVE_EVERY) {
            self.saved = Some(now);
            self.save(Some(date));
        }
    }

    /// The mark to tell of now, if there is one. It comes back until [`Self::told`].
    pub fn due(&self, date: DateTime<Utc>) -> Option<Mark> {
        self.memory.due(date)
    }

    /// `mark` had its turn. Written at once, so a crash doesn't bring it back.
    pub fn told(&mut self, mark: &Mark, date: DateTime<Utc>) {
        self.memory.told(mark);
        self.changed = true;
        self.save(Some(date));
    }

    /// The facts about the galaxy that were told.
    pub fn lore(&self) -> &BTreeSet<String> {
        &self.memory.lore
    }

    /// The fact of this name was told. Written at once, as in [`Self::told`].
    pub fn told_of(&mut self, fact: &str, date: DateTime<Utc>) {
        self.memory.lore.insert(fact.to_string());
        self.changed = true;
        self.save(Some(date));
    }

    /// The lines said, the newest last.
    pub fn said(&self) -> &[String] {
        &self.memory.said
    }

    /// The line of this name was said. Written with the next counts: a crash costs a repeated line at most.
    pub fn heard(&mut self, line: &str) {
        self.memory.said.retain(|l| l != line);
        self.memory.said.push(line.to_string());
        self.changed = true;
    }

    fn begin_anew(&mut self, date: DateTime<Utc>) {
        self.memory = Memory::new(date);
        self.rest = Duration::ZERO;
        self.on_disk = false;
        self.changed = true;
        self.saved = None;
    }

    /// Writes the file. When it was deleted since the last look: with `date` a new memory
    /// begins, without one it stays deleted.
    fn save(&mut self, date: Option<DateTime<Utc>>) {
        let _one = lock();
        if self.on_disk && !self.path.exists() {
            match date {
                Some(date) => self.begin_anew(date),
                None => return,
            }
        }
        match write(&self.path, &self.memory) {
            Ok(()) => {
                self.on_disk = true;
                self.changed = false;
            }
            Err(e) if !self.complained => {
                self.complained = true;
                warn!("Cuppy's memory can't be written to {}: {e}", self.path.display());
            }
            Err(_) => {}
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        if self.changed {
            self.save(None);
        }
    }
}

/// Replaces the file in one step, so it is never there half-written.
fn write(path: &Path, memory: &Memory) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(memory).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    thread_local! {
        pub static FILE_OF_TEST: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    }

    /// A folder of the test's own; its file is [`file`] on the test's thread.
    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("edcas-cuppy-memory-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            FILE_OF_TEST.set(Some(dir.join(FILE)));
            Scratch(dir.join(FILE))
        }

        pub fn read(&self) -> Option<Memory> {
            read(&self.0)
        }

        pub fn put(&self, jumps: u64, since: DateTime<Utc>) {
            write(&self.0, &Memory { counts: Counts { jumps, ..Counts::default() }, ..Memory::new(since) }).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            FILE_OF_TEST.set(None);
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    fn day(text: &str) -> DateTime<Utc> {
        format!("{text}T12:00:00Z").parse().unwrap()
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn jumps(jumps: u64) -> Counts {
        Counts { jumps, ..Counts::default() }
    }

    /// Every mark due, told one after another.
    fn all_due(k: &mut Keeper, date: DateTime<Utc>) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(m) = k.due(date) {
            k.told(&m, date);
            out.push(format!("{:?} {}", m.topic, m.fact));
        }
        out
    }

    #[test]
    fn it_counts_from_the_day_it_begins_and_goes_on_after_a_restart() {
        let s = Scratch::new("restart");
        let (t, first, later) = (Instant::now(), day("2026-12-20"), day("2026-12-24"));
        let mut k = Keeper::open(s.0.clone(), first);
        k.step(t, first, Counts::default(), true);
        assert_eq!(s.read(), Some(Memory::new(first)), "there from the first step, empty");
        k.step(t + secs(1), first, Counts { jumps: 3, landings: 1, scans: 20 }, true);
        assert_eq!(s.read().unwrap().counts.jumps, 0, "not every change is written");
        drop(k);
        // The chronicle of the next start counts from 0 again.
        let mut k = Keeper::open(s.0.clone(), later);
        k.step(t, later, Counts::default(), false);
        k.step(t + secs(1), later, jumps(2), false);
        drop(k);
        let m = s.read().unwrap();
        assert_eq!((m.since, m.counts, m.seconds), (first, Counts { jumps: 5, landings: 1, scans: 20 }, 1));
        assert!(!s.0.with_extension("json.tmp").exists());
    }

    #[test]
    fn what_was_told_of_the_galaxy_is_kept_until_forgotten() {
        let s = Scratch::new("lore");
        let (t, date) = (Instant::now(), day("2026-12-22"));
        // A memory from before there was any lore.
        std::fs::write(&s.0, r#"{ "since": "2026-12-20T12:00:00Z", "seconds": 7200 }"#).unwrap();
        let mut k = Keeper::open(s.0.clone(), date);
        assert!(k.lore().is_empty());
        k.told_of("sol-1", date);
        assert_eq!(s.read().unwrap().lore.iter().collect::<Vec<_>>(), ["sol-1"], "written at once");
        drop(k);
        let mut k = Keeper::open(s.0.clone(), date);
        assert!(k.lore().contains("sol-1") && k.memory.seconds == 7200);
        k.step(t, date, Counts::default(), true);
        forget(&s.0).unwrap();
        k.step(t + secs(1), date, Counts::default(), true);
        assert!(k.lore().is_empty(), "forgotten with the rest");
    }

    #[test]
    fn hours_are_only_the_ones_flown() {
        let s = Scratch::new("hours");
        let (t, date) = (Instant::now(), day("2026-12-20"));
        let mut k = Keeper::open(s.0.clone(), date);
        for quarter in 0..=40 {
            k.step(t + Duration::from_millis(250 * quarter), date, Counts::default(), true);
        }
        assert_eq!(k.memory.seconds, 10);
        k.step(t + secs(14), date, Counts::default(), false);
        assert_eq!(k.memory.seconds, 10, "the game is closed or paused");
        k.step(t + secs(8 * 3600), date, Counts::default(), true);
        assert_eq!(k.memory.seconds, 15, "the computer slept");
    }

    #[test]
    fn each_mark_is_told_once_also_after_a_restart() {
        let s = Scratch::new("marks");
        let (t, date) = (Instant::now(), day("2026-12-20"));
        let mut k = Keeper::open(s.0.clone(), date);
        k.step(t, date, Counts { jumps: 9, landings: 24, scans: 999 }, false);
        assert_eq!(all_due(&mut k, date), Vec::<String>::new());
        k.step(t, date, Counts { jumps: 10, landings: 24, scans: 999 }, false);
        assert_eq!(all_due(&mut k, date), ["JumpsTogether 10"]);
        k.step(t, date, Counts { jumps: 100, landings: 25, scans: 1_000 }, false);
        assert_eq!(k.due(date), k.due(date), "it waits for its turn");
        assert_eq!(all_due(&mut k, date), ["JumpsTogether 100", "LandingsTogether 25", "ScansTogether 1,000"]);
        drop(k);
        let mut k = Keeper::open(s.0.clone(), date);
        assert_eq!(all_due(&mut k, date), Vec::<String>::new());
        k.step(t, date, jumps(1_000), false);
        assert_eq!(all_due(&mut k, date), ["JumpsTogether 1,000"], "the highest one passed, not each on the way");
        k.memory.seconds = 3600;
        assert_eq!(all_due(&mut k, date), ["HoursTogether one hour"]);
        k.memory.seconds = 10 * 3600;
        assert_eq!(all_due(&mut k, date), ["HoursTogether 10 hours"]);
    }

    #[test]
    fn a_memory_from_before_the_early_marks_says_none_of_them_late() {
        // The owner's memory of 2026-12-21: past 10, 25 and 50 jumps and the first hour, none of
        // which the old lists had.
        let s = Scratch::new("early-marks");
        let (t, date) = (Instant::now(), day("2026-12-22"));
        let old = r#"{"since":"2026-12-20T10:39:00Z","counts":{"jumps":51,"landings":20,"scans":501},"seconds":7810,"told":{"jumps":0,"landings":0,"scans":0,"hours":0,"months":0}}"#;
        std::fs::write(&s.0, old).unwrap();
        let mut k = Keeper::open(s.0.clone(), date);
        k.step(t, date, Counts::default(), false);
        assert_eq!(all_due(&mut k, date), Vec::<String>::new(), "nothing late");
        drop(k);
        assert_eq!(s.read().unwrap().marks, MARKS, "and the file knows it");
        // The next ones come as they are reached.
        let mut k = Keeper::open(s.0.clone(), date);
        k.step(t, date, Counts::default(), false);
        k.step(t, date, Counts { jumps: 49, landings: 5, scans: 499 }, false);
        assert_eq!(all_due(&mut k, date), ["JumpsTogether 100", "LandingsTogether 25", "ScansTogether 1,000"]);
        k.memory.seconds = 10 * 3600;
        assert_eq!(all_due(&mut k, date), ["HoursTogether 10 hours"]);
        // A new memory has all the marks before it.
        let fresh = Scratch::new("early-marks-fresh");
        let mut k = Keeper::open(fresh.0.clone(), date);
        k.step(t, date, Counts::default(), false);
        k.step(t, date, Counts { jumps: 10, ..Counts::default() }, false);
        assert_eq!(all_due(&mut k, date), ["JumpsTogether 10"]);
    }

    #[test]
    fn a_date_is_told_in_its_week_and_one_missed_is_never_mentioned() {
        let s = Scratch::new("dates");
        let told = |visits: &[&str]| -> Vec<Vec<String>> {
            let _ = forget(&s.0);
            s.put(0, day("2026-12-20"));
            visits
                .iter()
                .map(|d| {
                    let mut k = Keeper::open(s.0.clone(), day(d));
                    k.step(Instant::now(), day(d), Counts::default(), false);
                    all_due(&mut k, day(d))
                })
                .collect()
        };
        assert_eq!(told(&["2027-01-19", "2027-01-20", "2027-01-21"]), [vec![], vec!["TimeTogether a month".to_string()], vec![]]);
        assert_eq!(told(&["2027-03-01", "2027-06-22", "2027-12-26"]), [vec![], vec!["TimeTogether half a year".to_string()], vec!["TimeTogether a year".to_string()]]);
        assert_eq!(told(&["2027-12-27", "2029-12-20"]), [vec![], vec!["TimeTogether 3 years".to_string()]]);
        assert_eq!(told(&["2026-12-01", "1970-01-01"]), [Vec::<String>::new(), vec![]], "the computer's clock is wrong");
    }

    #[test]
    fn a_damaged_file_begins_anew() {
        let s = Scratch::new("damaged");
        let (t, date) = (Instant::now(), day("2026-12-20"));
        for damaged in ["", "{", "[]", r#"{"counts":{"jumps":7}}"#, r#"{"since":"yesterday"}"#, r#"{"since":"2026-12-01T12:00:00Z","counts":{"jumps":-7}}"#] {
            std::fs::write(&s.0, damaged).unwrap();
            Keeper::open(s.0.clone(), date).step(t, date, Counts::default(), false);
            assert_eq!(s.read(), Some(Memory::new(date)), "{damaged}");
        }
        // A part that is missing is empty, the rest holds.
        std::fs::write(&s.0, r#"{"since":"2026-12-01T12:00:00Z","counts":{"jumps":7},"of a later version":1}"#).unwrap();
        assert_eq!(s.read().unwrap().counts, jumps(7));
    }

    #[test]
    fn forgotten_while_at_work_it_begins_anew_and_keeps_nothing() {
        let s = Scratch::new("forget");
        let (t, first, later) = (Instant::now(), day("2026-12-20"), day("2026-12-24"));
        s.put(999, first);
        let mut k = Keeper::open(s.0.clone(), later);
        k.step(t, later, jumps(0), false);
        forget(&s.0).unwrap();
        k.step(t + secs(1), later, jumps(1), false);
        assert_eq!(k.due(later), None, "999 and 1 are not 1,000 any more");
        let m = s.read().unwrap();
        assert_eq!((m.since, m.counts), (later, jumps(1)));
        // Forgotten, and switched off before the next look: nothing comes back.
        k.step(t + secs(2), later, jumps(2), false);
        forget(&s.0).unwrap();
        drop(k);
        assert_eq!(s.read(), None);
        forget(&s.0).unwrap();
    }

    #[test]
    fn a_folder_that_takes_no_file_is_no_trouble() {
        let s = Scratch::new("unwritable");
        // A file where the folder should be.
        let blocked = s.0.parent().unwrap().join("no-folder");
        std::fs::write(&blocked, "").unwrap();
        let mut k = Keeper::open(blocked.join(FILE), day("2026-12-20"));
        k.step(Instant::now(), day("2026-12-20"), jumps(100), false);
        assert_eq!(k.due(day("2026-12-20")).unwrap().fact, "100");
    }

    #[test]
    fn the_settings_read_it_out() {
        let m = Memory { counts: Counts { jumps: 1_204, landings: 1, scans: 0 }, seconds: 7_300, ..Memory::new(day("2026-12-20")) };
        assert_eq!(m.in_words(), "Together since 20 December 2026: 1,204 jumps, 1 landing, 0 scans, 2 hours of flying. Counted only while Cuppy is on, and kept only on this computer");
    }
}
