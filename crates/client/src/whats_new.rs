//! The "What's new" window's text and when it shows.
//!
//! The text is `crates/client/CHANGES.md`, compiled in: one section per release, newest first,
//! `## <client version> (<date>)` and `- ` lines under it. [`parse`] is strict, and the tests
//! parse the shipped file, so a malformed file fails `cargo test` instead of shipping.
//!
//! The client keeps the version it last ran as in `last_version` beside `settings.json`
//! ([`crate::settings::config_dir`]). [`on_start`] decides from it what the window shows at
//! start; [`seen`] stores the running version once the player closes the window, so a crash
//! before that shows it again.

use std::path::Path;
use std::sync::OnceLock;

/// The text of the window, as it ships.
pub const CHANGES: &str = include_str!("../CHANGES.md");

/// The file in the config folder that holds the version this client last ran as.
const STATE_FILE: &str = "last_version";

/// A client version, compared number by number (0.43.9 < 0.43.10).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(Vec<u64>);

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let parts: Option<Vec<u64>> = s.trim().split('.').map(|p| p.parse().ok()).collect();
        parts.filter(|p| !p.is_empty()).map(Self)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let parts: Vec<String> = self.0.iter().map(u64::to_string).collect();
        f.write_str(&parts.join("."))
    }
}

/// One release: its version, its date as written, and its lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub version: Version,
    pub date: String,
    pub lines: Vec<String>,
}

/// The window while it is open.
pub struct Open {
    /// The sections it shows, newest first.
    pub sections: Vec<&'static Section>,
    /// It opened by itself after an update: closing it stores the running version.
    pub after_update: bool,
}

/// Reads a CHANGES.md. Before the first `## ` heading any text is allowed (the file's own
/// title and notes). After it only headings `## 1.2.3 (YYYY-MM-DD)`, `- ` lines and blank lines;
/// every section needs a line, and the versions must fall from top to bottom.
pub fn parse(text: &str) -> Result<Vec<Section>, String> {
    let mut sections: Vec<Section> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.trim_end();
        if let Some(head) = line.strip_prefix("## ") {
            if let Some(last) = sections.last() {
                if last.lines.is_empty() {
                    return Err(format!("line {n}: the section {} above has no lines", last.version));
                }
            }
            let section = heading(head).ok_or_else(|| format!("line {n}: not a heading `## 1.2.3 (YYYY-MM-DD)`: {line}"))?;
            if let Some(last) = sections.last() {
                if section.version >= last.version {
                    return Err(format!("line {n}: {} is not older than {} above it", section.version, last.version));
                }
            }
            sections.push(section);
        } else if sections.is_empty() {
            if line.starts_with("##") {
                return Err(format!("line {n}: not a heading `## 1.2.3 (YYYY-MM-DD)`: {line}"));
            }
        } else if line.is_empty() {
        } else if let Some(item) = line.strip_prefix("- ").map(str::trim).filter(|s| !s.is_empty()) {
            sections.last_mut().expect("a section is open").lines.push(item.to_string());
        } else {
            return Err(format!("line {n}: only `- ` lines belong in a section: {line}"));
        }
    }
    match sections.last() {
        None => Err("no section".into()),
        Some(last) if last.lines.is_empty() => Err(format!("the section {} has no lines", last.version)),
        Some(_) => Ok(sections),
    }
}

/// `0.43.376 (2026-12-11)` → its version and date.
fn heading(head: &str) -> Option<Section> {
    let (version, rest) = head.split_once(' ')?;
    let date = rest.strip_prefix('(')?.strip_suffix(')')?;
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some(Section { version: Version::parse(version)?, date: date.to_string(), lines: Vec::new() })
}

/// The shipped sections, newest first.
pub fn all() -> &'static [Section] {
    static ALL: OnceLock<Vec<Section>> = OnceLock::new();
    // The tests parse the same text: a file that fails here never passes `cargo test`.
    ALL.get_or_init(|| parse(CHANGES).unwrap_or_default())
}

/// The version this client is: the crate's version, the newest section's heading.
pub fn running() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate version is numbers")
}

/// The sections above `stored` and at most `running`, newest first: what changed for a
/// player who last ran `stored`.
pub fn since<'a>(sections: &'a [Section], stored: &Version, running: &Version) -> Vec<&'a Section> {
    sections.iter().filter(|s| &s.version > stored && &s.version <= running).collect()
}

/// What the window shows at start, from the config folder as it was before this start wrote
/// anything into it. `settings_existed`: `settings.json` was there (it is not on a fresh install).
/// `None`: nothing to show; the running version is then stored at once.
pub fn on_start<'a>(cfg_dir: &Path, settings_existed: bool, sections: &'a [Section], running: &Version) -> Option<Vec<&'a Section>> {
    let stored = std::fs::read_to_string(cfg_dir.join(STATE_FILE)).ok().and_then(|s| Version::parse(&s));
    let show = match stored {
        _ if !settings_existed => Vec::new(),
        // Updated from a client of before this window: the newest release only.
        None => sections.iter().find(|s| &s.version <= running).into_iter().collect(),
        Some(stored) => since(sections, &stored, running),
    };
    if show.is_empty() {
        seen(cfg_dir, running);
        None
    } else {
        Some(show)
    }
}

/// Stores `running` as the version this client last ran as.
pub fn seen(cfg_dir: &Path, running: &Version) {
    let path = cfg_dir.join(STATE_FILE);
    if std::fs::read_to_string(&path).ok().and_then(|s| Version::parse(&s)).as_ref() == Some(running) {
        return;
    }
    let _ = std::fs::create_dir_all(cfg_dir);
    if let Err(e) = std::fs::write(&path, format!("{running}\n")) {
        tracing::warn!("Could not store the version in {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    const THREE: &str = "# What's new\nnotes about the file\n\n\
        ## 0.43.12 (2026-12-20)\n- third\n- third, again\n\n\
        ## 0.43.10 (2026-12-15)\n- second\n\n\
        ## 0.43.9 (2026-12-01)\n- first\n";

    /// The file that ships parses, and no section is ahead of this crate's version. A released
    /// section never changes (a player who had that version would be shown it again), so a commit
    /// without anything a player notices adds nothing; `scripts/whats-new.sh check` (the pre-push
    /// hook) holds the unreleased section's heading to the version being pushed.
    #[test]
    fn the_shipped_file_is_valid_and_not_ahead_of_this_version() {
        let sections = parse(CHANGES).unwrap_or_else(|e| panic!("crates/client/CHANGES.md: {e}"));
        assert!(
            sections[0].version <= running(),
            "crates/client/CHANGES.md: the newest heading is above the version in crates/client/Cargo.toml"
        );
        assert!(sections.windows(2).all(|w| w[0].version > w[1].version), "crates/client/CHANGES.md: newest first, no version twice");
        assert_eq!(all().len(), sections.len());
    }


    /// The style the owner agreed to: short bullet points a player can read at a glance (2026-12-23; the sections
    /// released before had fewer and longer lines, and a released section never changes) and no workshop words (a
    /// shader's hash, a measured figure of one card).
    #[test]
    fn the_shipped_file_is_written_for_players() {
        let hash = |w: &str| w.len() >= 16 && w.chars().all(|c| c.is_ascii_hexdigit());
        for section in parse(CHANGES).unwrap() {
            let v = section.version.to_string();
            let (most, longest) = if section.version > self::v("0.43.454") { (12, 100) } else { (8, 220) };
            assert!(section.lines.len() <= most, "crates/client/CHANGES.md {v}: more than {most} lines; keep what a player notices");
            for line in &section.lines {
                assert!(line.chars().count() <= longest, "crates/client/CHANGES.md {v}: a line over {longest} characters: {line}");
                assert!(line.ends_with('.') || line.ends_with('!') || line.ends_with('?'), "crates/client/CHANGES.md {v}: a line is a sentence: {line}");
                assert!(!line.split(|c: char| !c.is_ascii_alphanumeric()).any(hash), "crates/client/CHANGES.md {v}: a shader's hash is no player's word: {line}");
                assert!(!line.contains(" ms ") && !line.contains("ms."), "crates/client/CHANGES.md {v}: no measured milliseconds, they hold for one card: {line}");
            }
        }
    }

    #[test]
    fn a_good_file_parses() {
        let s = parse(THREE).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].version, v("0.43.12"));
        assert_eq!(s[0].date, "2026-12-20");
        assert_eq!(s[0].lines, ["third", "third, again"]);
        assert_eq!(s[2].lines, ["first"]);
    }

    #[test]
    fn a_bad_file_fails() {
        for (bad, why) in [
            ("## 0.43.1\n- x\n", "no date"),
            ("## 0.43.1 (2026-13-01)\n- x\n", "no such date"),
            ("## v0.43.1 (2026-12-01)\n- x\n", "not a version"),
            ("##0.43.1 (2026-12-01)\n- x\n", "no space after ##"),
            ("## 0.43.2 (2026-12-01)\n\n## 0.43.1 (2026-11-01)\n- x\n", "an empty section"),
            ("## 0.43.1 (2026-12-01)\n", "an empty last section"),
            ("## 0.43.1 (2026-12-01)\n- x\nsome prose\n", "prose in a section"),
            ("## 0.43.1 (2026-12-01)\n- x\n### sub\n", "a sub-head"),
            ("## 0.43.1 (2026-12-01)\n-   \n", "an empty line item"),
            ("## 0.43.1 (2026-12-01)\n- x\n## 0.43.2 (2026-12-02)\n- y\n", "oldest first"),
            ("## 0.43.1 (2026-12-01)\n- x\n## 0.43.1 (2026-12-02)\n- y\n", "a version twice"),
            ("# only a title\n", "no section"),
        ] {
            assert!(parse(bad).is_err(), "{why} parsed: {bad:?}");
        }
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(v("0.43.9") < v("0.43.10"));
        assert!(v("0.43.10") < v("0.44.0"));
        assert!(v("0.9.99") < v("1.0.0"));
        assert_eq!(v(" 0.43.376\n"), v("0.43.376"));
        assert!(Version::parse("0.43.x").is_none());
        assert!(Version::parse("").is_none());
        assert_eq!(v("0.43.376").to_string(), "0.43.376");
    }

    #[test]
    fn since_takes_what_lies_between() {
        let s = parse(THREE).unwrap();
        let versions = |list: Vec<&Section>| list.iter().map(|s| s.version.to_string()).collect::<Vec<_>>();
        assert_eq!(versions(since(&s, &v("0.43.9"), &v("0.43.12"))), ["0.43.12", "0.43.10"]);
        assert_eq!(versions(since(&s, &v("0.43.1"), &v("0.43.12"))), ["0.43.12", "0.43.10", "0.43.9"]);
        // A player between releases (a dev build) still gets what lies above it.
        assert_eq!(versions(since(&s, &v("0.43.11"), &v("0.43.12"))), ["0.43.12"]);
        // Nothing above what runs.
        assert_eq!(versions(since(&s, &v("0.43.9"), &v("0.43.10"))), ["0.43.10"]);
        assert!(since(&s, &v("0.43.12"), &v("0.43.12")).is_empty());
    }

    /// The four starts: fresh install, update, same or older version, update from a client
    /// of before this window.
    #[test]
    fn what_a_start_shows() {
        let s = parse(THREE).unwrap();
        let running = v("0.43.12");
        let dir = std::env::temp_dir().join(format!("edcas-whats-new-{}", std::process::id()));
        let stored = || std::fs::read_to_string(dir.join(STATE_FILE)).ok();
        let set = |text: Option<&str>| {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            if let Some(t) = text {
                std::fs::write(dir.join(STATE_FILE), t).unwrap();
            }
        };

        // Fresh install: nothing, the version stored.
        set(None);
        assert!(on_start(&dir, false, &s, &running).is_none());
        assert_eq!(stored().as_deref(), Some("0.43.12\n"));

        // An update: every release since, newest first; stored only once the window closes.
        set(Some("0.43.9\n"));
        let shown = on_start(&dir, true, &s, &running).unwrap();
        assert_eq!(shown.iter().map(|s| s.version.to_string()).collect::<Vec<_>>(), ["0.43.12", "0.43.10"]);
        assert_eq!(stored().as_deref(), Some("0.43.9\n"));
        seen(&dir, &running);
        assert_eq!(stored().as_deref(), Some("0.43.12\n"));
        assert!(on_start(&dir, true, &s, &running).is_none());

        // The same version, or a downgrade: nothing, the running version stored.
        set(Some("0.43.13"));
        assert!(on_start(&dir, true, &s, &running).is_none());
        assert_eq!(stored().as_deref(), Some("0.43.12\n"));

        // Settings without a stored version (or one that can't be read): the newest release.
        for text in [None, Some("garbage")] {
            set(text);
            let shown = on_start(&dir, true, &s, &running).unwrap();
            assert_eq!(shown.len(), 1);
            assert_eq!(shown[0].version, v("0.43.12"));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
