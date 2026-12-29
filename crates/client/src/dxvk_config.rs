//! One DXVK setting for players whose game runs on DXVK (Linux with Proton or Wine):
//! `d3d11.cachedDynamicResources = c`. DXVK then keeps the game's constant buffers in ordinary
//! memory, not in the write-combined memory of the graphics card's driver, which is slow to read
//! back. Measured in the test game (2026-12-28, `scripts/ed-shader/RENDER-SPEED-PLAN.md`): about
//! a tenth less time per frame on the game's Render thread, no more memory.
//!
//! DXVK reads `dxvk.conf` from the folder the game runs in, which is the game folder
//! ([`crate::ground_tint::game_dir`]), once at the game's start. The file may be the player's own:
//! EDCAS adds its line under a comment line that marks it, changes no other byte, and takes both
//! lines out again when the player switches the choice off (and the file with them when nothing
//! else is in it). A value for the same setting that the player wrote stays as it is.
//!
//! Not covered: a `DXVK_CONFIG_FILE` or `DXVK_CONFIG` variable in the game's launch options, which
//! DXVK takes instead of or over the file. On Windows without DXVK the file is read by nothing.

use std::path::{Path, PathBuf};

use crate::settings::Settings;

/// The file DXVK reads in the game folder.
pub const FILE: &str = "dxvk.conf";
/// The setting and the value EDCAS gives it: `c`, the constant buffers.
pub const KEY: &str = "d3d11.cachedDynamicResources";
pub const VALUE: &str = "c";
/// The comment line above EDCAS's line: by it EDCAS knows the line as its own.
const MARK: &str = "# EDCAS (Settings, Game Graphics, Faster Buffer Reads): the next line is EDCAS's";
/// What to expect of it, under the switch in the settings. From `scripts/ed-shader/RENDER-SPEED-PLAN.md`,
/// 2026-12-28, one machine: Render thread 10.3 to 9.2 ms and 12.4 to 11.2 ms a frame in a hangar (89
/// frames a second for 82), 7.2 to 6.3 ms in space beside the station (116 for 103).
pub const GAIN: &str = "About 5 to 10 % more frames at stations and settlements. No change in the picture.";
/// What the settings and the activity list call it.
pub const LABEL: &str = "Faster Buffer Reads (DXVK)";

/// The value of [`KEY`] in a line of the file; `None` for any other line, a comment too.
fn value_of(line: &str) -> Option<&str> {
    let (key, value) = line.trim().split_once('=')?;
    (key.trim() == KEY).then(|| value.trim())
}

/// The line end the file uses; `\n` for an empty one.
fn line_end(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// What the file holds for the setting.
#[derive(Debug, PartialEq)]
enum Found {
    /// No line for it.
    Nothing,
    /// EDCAS's line (under its mark), with this value.
    Ours(String),
    /// A line the player wrote, with this value.
    Own(String),
}

fn found(text: &str) -> Found {
    let mut before = "";
    let mut ours = None;
    for line in text.lines() {
        if let Some(v) = value_of(line) {
            if before.trim() == MARK {
                ours = Some(v.to_string());
            } else {
                // The player's own line counts, wherever it stands: DXVK takes the last, and
                // EDCAS doesn't set its value against theirs.
                return Found::Own(v.to_string());
            }
        }
        before = line;
    }
    ours.map_or(Found::Nothing, Found::Ours)
}

/// `text` without EDCAS's mark and line; every other byte stays.
fn without_ours(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut drop_next = false;
    for line in text.split_inclusive('\n') {
        let bare = line.trim();
        if drop_next && value_of(line).is_some() {
            drop_next = false;
            continue;
        }
        drop_next = bare == MARK;
        if !drop_next {
            out.push_str(line);
        }
    }
    out
}

/// `text` with EDCAS's mark and line at its end.
fn with_ours(text: &str) -> String {
    let end = line_end(text);
    let mut out = without_ours(text);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(end);
    }
    out.push_str(&format!("{MARK}{end}{KEY} = {VALUE}{end}"));
    out
}

/// Whether `path` is a link (a player may link one shared `dxvk.conf` into the game folder).
fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Writes `text` to `path` whole or not at all: beside it first, then moved over it. A link stays a
/// link: the file it points to gets the text, since a move onto the link would put a plain file in
/// its place and cut the game folder off from the player's shared file.
fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let target = if is_link(path) {
        std::fs::canonicalize(path).map_err(|e| format!("{} is a link to a file that can't be reached ({e}); EDCAS leaves it as it is", path.display()))?
    } else {
        path.to_path_buf()
    };
    let mut tmp = target.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("Couldn't write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Couldn't write {}: {e}", target.display())
    })
}

/// What [`sync`] found and did.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Wrote EDCAS's line into the file (`new`: the file wasn't there before).
    Set { new: bool },
    /// EDCAS's line is there already.
    Holds,
    /// The player's own line for the setting stays, with this value; `on` whether the choice is on.
    Own { value: String, on: bool },
    /// Switched off: EDCAS's line is out (`removed`: the file with it, nothing else was in it).
    Removed { removed: bool },
    /// Switched off, and nothing of EDCAS's in the folder.
    Off,
}

impl Outcome {
    /// Whether EDCAS changed a file.
    pub fn changed(&self) -> bool {
        matches!(self, Outcome::Set { .. } | Outcome::Removed { .. })
    }

    /// The line the settings and the activity list show, and whether it is a warning.
    pub fn message(&self) -> (String, bool) {
        match self {
            Outcome::Set { new: true } => (format!("✓ Made {FILE} in the game folder with {KEY} = {VALUE} — the game uses it from its next start"), false),
            Outcome::Set { new: false } => (format!("✓ Added {KEY} = {VALUE} to {FILE} in the game folder, the rest of the file as it was — the game uses it from its next start"), false),
            Outcome::Holds => (format!("✓ {FILE} in the game folder holds {KEY} = {VALUE}"), false),
            Outcome::Own { value, on: true } => (format!("{FILE} in the game folder already has your own {KEY} = {value}; EDCAS leaves it as it is"), false),
            Outcome::Own { value, on: false } => (format!("Off — {FILE} in the game folder has your own {KEY} = {value}; EDCAS leaves it as it is"), false),
            Outcome::Removed { removed: true } => (format!("✓ Removed {FILE} from the game folder (only EDCAS's line was in it)"), false),
            Outcome::Removed { removed: false } => (format!("✓ Took EDCAS's line out of {FILE} in the game folder, the rest of the file as it was"), false),
            Outcome::Off => ("Off — only for a game that runs on DXVK (Linux with Proton or Wine); it does nothing elsewhere".to_string(), false),
        }
    }
}

/// Brings `dxvk.conf` in the game folder `dir` to the player's choice: `on` EDCAS's line in it,
/// off the line out again. The line goes only into a folder with the game's program in it; taking
/// it out works in any folder (the one a changed Game Folder setting left behind).
pub fn sync(dir: &Path, on: bool) -> Result<Outcome, String> {
    if !dir.is_dir() {
        return Err(format!("{} doesn't exist", dir.display()));
    }
    let path = dir.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Couldn't read {}: {e}", path.display())),
    };
    let state = text.as_deref().map_or(Found::Nothing, found);
    if let Found::Own(value) = state {
        // A line of EDCAS's beside the player's own has no say: out with it.
        if let Some(text) = text.as_deref().filter(|t| t.contains(MARK)) {
            write_file(&path, &without_ours(text))?;
        }
        return Ok(Outcome::Own { value, on });
    }
    if on {
        if state == Found::Ours(VALUE.to_string()) {
            return Ok(Outcome::Holds);
        }
        // Only Elite's own folder gets the file: a Game Folder set to another place by mistake
        // (a home folder, another game's) is left alone.
        if !dir.join(crate::shader_mods::GAME_EXE).is_file() {
            return Err(format!("{} holds no {} — it isn't Elite's folder, so EDCAS writes no {FILE} there", dir.display(), crate::shader_mods::GAME_EXE));
        }
        write_file(&path, &with_ours(text.as_deref().unwrap_or("")))?;
        return Ok(Outcome::Set { new: text.is_none() });
    }
    let Some(text) = text.filter(|_| state != Found::Nothing) else { return Ok(Outcome::Off) };
    let rest = without_ours(&text);
    // A linked file is the player's shared one: it stays, also when nothing else is in it.
    if rest.trim().is_empty() && !is_link(&path) {
        std::fs::remove_file(&path).map_err(|e| format!("Couldn't remove {}: {e}", path.display()))?;
        return Ok(Outcome::Removed { removed: true });
    }
    write_file(&path, &rest)?;
    Ok(Outcome::Removed { removed: false })
}

/// At EDCAS's start: puts the line back when the choice is on and the file lost it (a game
/// folder made anew), and says so in the activity list. A choice that is off writes nothing here:
/// switching it off in the settings took the line out.
pub fn maintain(settings: &Settings) {
    if !settings.game_graphics.dxvk_cached_buffers {
        return;
    }
    let Some(dir) = crate::ground_tint::game_dir(settings) else { return };
    match sync(&dir, true) {
        Ok(o) if o.changed() => {
            let (text, _) = o.message();
            tracing::info!("DXVK setting: {text}");
            crate::activity::note(LABEL, Ok(text.trim_start_matches(['✓', '⚠', ' '])));
        }
        Ok(_) => {}
        Err(e) => {
            tracing::warn!("DXVK setting: {e}");
            crate::activity::note(LABEL, Err(&e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("edcas-dxvk-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(crate::shader_mods::GAME_EXE), b"").unwrap();
        dir
    }

    fn get(dir: &Path) -> Option<String> {
        std::fs::read_to_string(dir.join(FILE)).ok()
    }

    #[test]
    fn on_makes_the_file_and_off_removes_it() {
        let dir = scratch();
        assert_eq!(sync(&dir, false), Ok(Outcome::Off));
        assert_eq!(get(&dir), None, "off writes nothing");
        assert_eq!(sync(&dir, true), Ok(Outcome::Set { new: true }));
        assert_eq!(get(&dir).unwrap(), format!("{MARK}\n{KEY} = {VALUE}\n"));
        assert_eq!(sync(&dir, true), Ok(Outcome::Holds));
        assert_eq!(sync(&dir, false), Ok(Outcome::Removed { removed: true }));
        assert_eq!(get(&dir), None);
    }

    #[test]
    fn the_players_file_keeps_every_other_byte() {
        let dir = scratch();
        let theirs = "# mine\r\ndxgi.maxFrameRate = 120\r\n\r\nd3d11.samplerAnisotropy = 16";
        std::fs::write(dir.join(FILE), theirs).unwrap();
        assert_eq!(sync(&dir, true), Ok(Outcome::Set { new: false }));
        assert_eq!(get(&dir).unwrap(), format!("{theirs}\r\n{MARK}\r\n{KEY} = {VALUE}\r\n"));
        assert_eq!(sync(&dir, false), Ok(Outcome::Removed { removed: false }));
        assert_eq!(get(&dir).unwrap(), format!("{theirs}\r\n"), "all of theirs, with the line end EDCAS closed it with");
    }

    #[test]
    fn the_players_own_value_stays() {
        let dir = scratch();
        let theirs = "d3d11.cachedDynamicResources=a\n";
        std::fs::write(dir.join(FILE), theirs).unwrap();
        assert_eq!(sync(&dir, true), Ok(Outcome::Own { value: "a".to_string(), on: true }));
        assert_eq!(sync(&dir, false), Ok(Outcome::Own { value: "a".to_string(), on: false }));
        assert_eq!(get(&dir).unwrap(), theirs);
        // Their line written under EDCAS's later: EDCAS's goes, theirs stays.
        let both = format!("{MARK}\n{KEY} = {VALUE}\n{theirs}");
        std::fs::write(dir.join(FILE), both).unwrap();
        assert_eq!(sync(&dir, true), Ok(Outcome::Own { value: "a".to_string(), on: true }));
        assert_eq!(get(&dir).unwrap(), theirs);
    }

    #[test]
    fn another_value_under_the_mark_is_set_right() {
        let dir = scratch();
        std::fs::write(dir.join(FILE), format!("x = 1\n{MARK}\n{KEY} = a\n")).unwrap();
        assert_eq!(sync(&dir, true), Ok(Outcome::Set { new: false }));
        assert_eq!(get(&dir).unwrap(), format!("x = 1\n{MARK}\n{KEY} = {VALUE}\n"));
    }

    #[test]
    fn a_comment_or_another_key_is_not_the_setting() {
        assert_eq!(value_of("# d3d11.cachedDynamicResources = a"), None);
        assert_eq!(value_of("d3d11.cachedDynamicResourcesX = a"), None);
        assert_eq!(value_of("  d3d11.cachedDynamicResources =  vi "), Some("vi"));
    }

    #[test]
    fn a_folder_without_the_game_gets_no_file_but_loses_edcas_line() {
        let dir = scratch();
        std::fs::remove_file(dir.join(crate::shader_mods::GAME_EXE)).unwrap();
        assert!(sync(&dir, true).unwrap_err().contains("isn't Elite's folder"));
        assert_eq!(get(&dir), None);
        // The folder a changed Game Folder left behind: EDCAS's line comes out of it all the same.
        std::fs::write(dir.join(FILE), format!("x = 1\n{MARK}\n{KEY} = {VALUE}\n")).unwrap();
        assert_eq!(sync(&dir, false), Ok(Outcome::Removed { removed: false }));
        assert_eq!(get(&dir).unwrap(), "x = 1\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_stays_a_link() {
        let dir = scratch();
        let shared = scratch().join("shared.conf");
        std::fs::write(&shared, "x = 1\n").unwrap();
        std::os::unix::fs::symlink(&shared, dir.join(FILE)).unwrap();
        assert_eq!(sync(&dir, true), Ok(Outcome::Set { new: false }));
        assert!(is_link(&dir.join(FILE)), "the link is not replaced by a plain file");
        assert_eq!(std::fs::read_to_string(&shared).unwrap(), format!("x = 1\n{MARK}\n{KEY} = {VALUE}\n"));
        assert_eq!(sync(&dir, false), Ok(Outcome::Removed { removed: false }));
        assert_eq!(std::fs::read_to_string(&shared).unwrap(), "x = 1\n");
        // Only EDCAS's line in the shared file: the file and the link stay, empty.
        std::fs::write(&shared, "").unwrap();
        assert_eq!(sync(&dir, true), Ok(Outcome::Set { new: false }));
        assert_eq!(sync(&dir, false), Ok(Outcome::Removed { removed: false }));
        assert!(is_link(&dir.join(FILE)) && shared.is_file());
        // A link to nothing is left alone and said.
        std::fs::remove_file(&shared).unwrap();
        assert!(sync(&dir, true).unwrap_err().contains("link"));
        assert!(is_link(&dir.join(FILE)));
    }

    #[test]
    fn a_missing_folder_is_said() {
        assert!(sync(Path::new("/nonexistent/edcas-dxvk"), true).is_err());
    }

    #[test]
    fn every_outcome_has_its_line() {
        for o in [
            Outcome::Set { new: true },
            Outcome::Set { new: false },
            Outcome::Holds,
            Outcome::Own { value: "a".into(), on: true },
            Outcome::Own { value: "a".into(), on: false },
            Outcome::Removed { removed: true },
            Outcome::Removed { removed: false },
            Outcome::Off,
        ] {
            assert!(!o.message().0.is_empty() && !o.message().1);
        }
    }
}
