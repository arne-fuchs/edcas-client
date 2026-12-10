//! Elite's model draw distance, `LODDistanceScale`: how far away the game draws models in full
//! detail, and small ones (plants on the ground) at all. The game keeps it per player in
//! `Options/Graphics/Custom.<major>.<minor>.fxcfg`; its `GraphicsConfiguration.xml` has no such key,
//! so the override file ([`crate::game_graphics`]) can't reach it.
//!
//! Unlike the override file the game writes this one: when a graphics setting changes in its menu,
//! at its exit, and as a new file when an update moves its version (`Custom.4.4` after `Custom.4.3`,
//! 2026-11-30), which starts from the game's own value. So EDCAS checks the file at its start and
//! when the Game Graphics page opens, and sets the value again, only while the game is closed (it
//! would write its own over it at exit), and says so.
//!
//! EDCAS changes that one line and nothing else in the file (CRLF line ends and all), keeps the
//! file as it was before its first write next to it (`.edcas-original`), and when the player
//! switches the choice off puts the original value back.
//!
//! Which file the game reads: the highest version present (the older ones stay behind, unread),
//! and only while `Settings.xml` names the preset `Custom`. With a preset such as `High` the game
//! takes the preset's own values (`OptionDefaults/High.fxcfg` in the game folder, which holds a
//! `LODDistanceScale` of its own); read from the files, not tested in the game.

use std::path::{Path, PathBuf};

use crate::game_graphics::{graphics_dir, DRAW_DISTANCE};
use crate::settings::game_graphics::GameGraphicsSettings;
use crate::settings::Settings;

const OPEN: &str = "<LODDistanceScale>";
const CLOSE: &str = "</LODDistanceScale>";
/// The file beside the Custom ones that names the game's graphics preset.
pub const PRESET_FILE: &str = "Settings.xml";
/// The file as it was before EDCAS first wrote it, beside it.
pub const BACKUP_SUFFIX: &str = crate::game_graphics::BACKUP_SUFFIX;
/// The game's own value at its highest preset (Ultra).
const GAME_VALUE: f32 = 1.0;

/// The `Custom.<major>.<minor>.fxcfg` the game reads: the one with the highest version in `dir`.
pub fn current_file(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            Some((version(&name)?, e.path()))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, path)| path)
}

/// `(4, 4)` for `Custom.4.4.fxcfg`; `None` for anything else (a backup, `Custom.4.4.fxcfg.bak`).
fn version(name: &str) -> Option<(u32, u32)> {
    let (major, minor) = name.strip_prefix("Custom.")?.strip_suffix(".fxcfg")?.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The preset `Settings.xml` names (`Custom`, `High` ...); `None` without the file or the entry.
pub fn preset(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(PRESET_FILE)).ok()?;
    let start = text.find("<PresetName>")? + "<PresetName>".len();
    let end = start + text[start..].find("</PresetName>")?;
    Some(text[start..end].trim().to_string())
}

/// The value in a file's text, as written there; the last one if it is there twice.
fn value_in(text: &str) -> Option<&str> {
    let start = text.rfind(OPEN)? + OPEN.len();
    let end = start + text[start..].find(CLOSE)?;
    Some(text[start..end].trim())
}

/// `text` with `value` in every `LODDistanceScale` line, or, without one, a line of it added before
/// the root's end in the file's own indent and line end. Every other byte stays.
fn with_value(text: &str, value: &str) -> String {
    if text.contains(OPEN) {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(OPEN) {
            let start = at + OPEN.len();
            let Some(len) = rest[start..].find(CLOSE) else { break };
            out.push_str(&rest[..start]);
            out.push_str(value);
            rest = &rest[start + len..];
        }
        out.push_str(rest);
        return out;
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let Some(end) = text.rfind("</") else {
        return text.to_string();
    };
    let line_start = text[..end].rfind('\n').map_or(0, |i| i + 1);
    let mut out = text.to_string();
    if text[line_start..end].trim().is_empty() && line_start > 0 {
        // The indent of the line before, the root's children's.
        let prev_start = text[..line_start - 1].rfind('\n').map_or(0, |i| i + 1);
        let prev = &text[prev_start..line_start];
        let indent: String = prev.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        let indent = if indent.is_empty() { "\t".to_string() } else { indent };
        out.insert_str(line_start, &format!("{indent}{OPEN}{value}{CLOSE}{eol}"));
    } else {
        out.insert_str(end, &format!("{OPEN}{value}{CLOSE}"));
    }
    out
}

/// `text` without its `LODDistanceScale` lines (for a file that had none before EDCAS added it).
fn without_value(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if !line.contains(OPEN) {
            out.push_str(line);
        }
    }
    out
}

/// How the game writes the value: six decimals.
fn file_number(x: f32) -> String {
    format!("{x:.6}")
}

fn same(a: &str, b: f32) -> bool {
    a.parse::<f32>().is_ok_and(|a| (a - b).abs() < 5e-7)
}

fn backup_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(BACKUP_SUFFIX);
    PathBuf::from(name)
}

/// EDCAS's copies of the Custom files as they were before its first write, in `dir`.
fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(BACKUP_SUFFIX)).is_some_and(|n| version(n).is_some()))
        .collect();
    found.sort();
    found
}

fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("Couldn't write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Couldn't write {}: {e}", path.display()))
}

/// What [`sync`] found and did.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// Wrote `to` into `file`, which held `from` (`None`: no such line).
    Set { file: PathBuf, from: Option<String>, to: String },
    /// `file` already holds the value.
    Holds { file: PathBuf, value: String },
    /// Switched off: the original values are back in these files.
    Restored { files: Vec<PathBuf> },
    /// Switched off, and nothing of EDCAS's to undo: the file stays as the player has it.
    Untouched { file: Option<PathBuf>, value: Option<String> },
    /// The file needs a change, but the game runs: `to` is the value to set, `None` the original
    /// to put back.
    Waiting { file: PathBuf, now: Option<String>, to: Option<String> },
    /// The game's preset isn't Custom, so it doesn't read the Custom file.
    NotCustom { preset: String },
    /// No Custom file in the folder yet.
    NoFile,
}

impl Outcome {
    /// Whether EDCAS changed a file.
    pub fn changed(&self) -> bool {
        matches!(self, Outcome::Set { .. } | Outcome::Restored { .. })
    }

    /// The line the settings and the activity list show, and whether it is a warning.
    pub fn message(&self) -> (String, bool) {
        let shown = |v: &Option<String>| v.clone().unwrap_or_else(|| "no value".to_string());
        match self {
            Outcome::Set { file, from, to } => {
                (format!("✓ Model draw distance set to {to} in {} (it held {}) — the game uses it from its next start", name(file), shown(from)), false)
            }
            Outcome::Holds { file, value } => (format!("✓ {} holds {value}", name(file)), false),
            Outcome::Restored { files } => {
                let names: Vec<String> = files.iter().map(|f| name(f)).collect();
                (format!("✓ Put the original model draw distance back in {}", names.join(", ")), false)
            }
            Outcome::Untouched { file: Some(file), value } => {
                (format!("Off — {} holds {} (the game's own is 1); EDCAS leaves it as it is", name(file), shown(value)), false)
            }
            Outcome::Untouched { file: None, .. } => ("Off — no Custom.x.y.fxcfg in the folder; EDCAS leaves it as it is".to_string(), false),
            Outcome::Waiting { file, now, to } => {
                let what = match to {
                    Some(to) => format!("sets {to} in {} (it holds {})", name(file), shown(now)),
                    None => format!("puts the original value back in {} (it holds {})", name(file), shown(now)),
                };
                (format!("⚠ Elite is running: EDCAS {what} once the game is closed, at EDCAS's next start or when this page is opened again"), true)
            }
            Outcome::NotCustom { preset } => (
                format!("⚠ Elite's graphics preset is {preset}: the game takes the preset's values, not the Custom file's. Change any graphics setting in the game's menu (that makes it Custom), close the game and open this page again"),
                true,
            ),
            Outcome::NoFile => ("⚠ No Custom.x.y.fxcfg in the folder yet: the game makes it when a graphics setting is changed in its menu".to_string(), true),
        }
    }
}

/// Brings the draw distance in `dir` to what the player chose: `want` the value to set, `None`
/// (switched off) the original values back. With `running` (the game is open) nothing is written,
/// only found out.
pub fn sync(dir: &Path, want: Option<&str>, running: bool) -> Result<Outcome, String> {
    if !dir.is_dir() {
        return Err(format!("{} doesn't exist", dir.display()));
    }
    let current = current_file(dir);
    let read = |file: &Path| std::fs::read_to_string(file).map_err(|e| format!("Couldn't read {}: {e}", file.display()));
    let Some(want) = want else {
        let now = match &current {
            Some(file) => value_in(&read(file)?).map(str::to_string),
            None => None,
        };
        let pending = backups(dir);
        if pending.is_empty() {
            return Ok(Outcome::Untouched { file: current, value: now });
        }
        if running {
            let file = current.unwrap_or_else(|| PathBuf::from(pending[0].to_string_lossy().trim_end_matches(BACKUP_SUFFIX)));
            return Ok(Outcome::Waiting { file, now, to: None });
        }
        return restore(dir).map(|files| Outcome::Restored { files });
    };
    let x: f32 = want.trim().parse().map_err(|_| format!("{want} isn't a number"))?;
    if let Some(preset) = preset(dir).filter(|p| !p.eq_ignore_ascii_case("Custom")) {
        return Ok(Outcome::NotCustom { preset });
    }
    let Some(file) = current else { return Ok(Outcome::NoFile) };
    let text = read(&file)?;
    let now = value_in(&text).map(str::to_string);
    let to = file_number(x);
    if now.as_deref().is_some_and(|v| same(v, x)) {
        return Ok(Outcome::Holds { file, value: now.unwrap_or_default() });
    }
    if running {
        return Ok(Outcome::Waiting { file, now, to: Some(to) });
    }
    let backup = backup_of(&file);
    if !backup.exists() {
        std::fs::copy(&file, &backup).map_err(|e| format!("Couldn't keep a copy of the original {}: {e}", name(&file)))?;
    }
    write_file(&file, &with_value(&text, &to))?;
    Ok(Outcome::Set { file, from: now, to })
}

/// Puts the original value back into every Custom file EDCAS changed (from its kept copy, only that
/// line: what the game changed since stays) and removes the copies. The files it touched.
pub fn restore(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut done = Vec::new();
    for backup in backups(dir) {
        let file = PathBuf::from(backup.to_string_lossy().trim_end_matches(BACKUP_SUFFIX));
        if file.exists() {
            let original = std::fs::read_to_string(&backup).map_err(|e| format!("Couldn't read {}: {e}", backup.display()))?;
            let text = std::fs::read_to_string(&file).map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
            let back = match value_in(&original) {
                Some(v) => with_value(&text, v),
                None => without_value(&text),
            };
            if back != text {
                write_file(&file, &back)?;
            }
            done.push(file);
        }
        std::fs::remove_file(&backup).map_err(|e| format!("Restored, but couldn't remove {}: {e}", backup.display()))?;
    }
    Ok(done)
}

/// A value above the game's own that the player set in the file by hand (the in-game slider ends at
/// 1), in the settings' form; switching the choice on takes it instead of EDCAS's suggestion.
pub fn hand_set(dir: &Path) -> Option<String> {
    let file = current_file(dir)?;
    let text = std::fs::read_to_string(file).ok()?;
    let v = value_in(&text)?;
    let x: f32 = v.parse().ok()?;
    (x > GAME_VALUE + 1e-6).then(|| DRAW_DISTANCE.kind.normalize(v).ok()).flatten()
}

/// What the player chose: the value to set, `None` when switched off; an error for a value the
/// settings can't take (a settings file changed by hand).
pub fn wanted(g: &GameGraphicsSettings) -> Result<Option<String>, String> {
    match g.options.get(DRAW_DISTANCE.id) {
        Some(c) if c.enabled => DRAW_DISTANCE.kind.normalize(&c.value).map(Some).map_err(|e| format!("Model draw distance {}: {e}", c.value)),
        _ => Ok(None),
    }
}

/// Whether the game runs: a process named `EliteDangerous64.exe` (cut to `EliteDangerous6` by
/// Linux; a Proton game is a Linux process of that name).
pub fn game_running() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_dir("/proc").into_iter().flatten().flatten().any(|e| {
            e.file_name().to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
                && std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| is_game(c.trim_end()))
        })
    }
    #[cfg(windows)]
    {
        windows_game_running()
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        false
    }
}

fn is_game(process: &str) -> bool {
    process.to_ascii_lowercase().starts_with("elitedangerous")
}

#[cfg(windows)]
fn windows_game_running() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    // SAFETY: a process snapshot read entry by entry into a zeroed struct of the size it states,
    // and closed after.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut more = Process32FirstW(snap, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if is_game(&String::from_utf16_lossy(&entry.szExeFile[..len])) {
                found = true;
                break;
            }
            more = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
        found
    }
}

/// At EDCAS's start: sets the draw distance again when the game has put its own back (or the
/// original back when the player switched it off), unless the game runs; whatever it did, or why
/// it waits, goes to the activity list (a toast) — never silently.
pub fn maintain(settings: &Settings) {
    if !settings.game_graphics.options.contains_key(DRAW_DISTANCE.id) {
        return;
    }
    let Some(dir) = graphics_dir(settings) else { return };
    let result = wanted(&settings.game_graphics).and_then(|want| sync(&dir, want.as_deref(), game_running()));
    match result {
        Ok(o) if o.changed() || matches!(o, Outcome::Waiting { .. }) => {
            let (text, _) = o.message();
            tracing::info!("Draw distance: {text}");
            crate::activity::note("Model draw distance", Ok(text.trim_start_matches(['✓', '⚠', ' '])));
        }
        Ok(_) => {}
        Err(e) => {
            tracing::warn!("Draw distance: {e}");
            crate::activity::note("Model draw distance", Err(&e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The user's file as the game writes it (CRLF), with `value`.
    fn custom(major: u32, minor: u32, value: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\r\n<Root PresetName=\"Custom\" MajorVersion=\"{major}\" MinorVersion=\"{minor}\">\r\n\t<BlurEnabled>false</BlurEnabled>\r\n\t<VolumetricsQuality>3</VolumetricsQuality>\r\n\t<LODDistanceScale>{value}</LODDistanceScale>\r\n\t<HMDRenderTargetMultiplier>1.000000</HMDRenderTargetMultiplier>\r\n\t<FFXCASIntensity>0.620000</FFXCASIntensity>\r\n</Root>\r\n"
        )
    }

    const SETTINGS_CUSTOM: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<GraphicsOptions>\n\t<Version>1</Version>\n\t<PresetName>Custom</PresetName>\n</GraphicsOptions>\n";

    fn scratch() -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("edcas-lod-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(PRESET_FILE), SETTINGS_CUSTOM).unwrap();
        dir
    }

    fn put(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap();
    }

    fn get(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap()
    }

    #[test]
    fn the_highest_version_is_the_file_the_game_reads() {
        let dir = scratch();
        for (major, minor) in [(4, 0), (4, 3), (4, 10), (3, 99)] {
            put(&dir, &format!("Custom.{major}.{minor}.fxcfg"), &custom(major, minor, "1.000000"));
        }
        // Backups and a player's own copy are no versions.
        put(&dir, "Custom.4.11.fxcfg.bak-2026-12-09", "x");
        put(&dir, "Custom.4.12.fxcfg.edcas-original", "x");
        assert_eq!(current_file(&dir), Some(dir.join("Custom.4.10.fxcfg")));
        assert_eq!(preset(&dir).as_deref(), Some("Custom"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_the_one_line_changes_and_crlf_stays() {
        let dir = scratch();
        put(&dir, "Custom.4.3.fxcfg", &custom(4, 3, "0.700000"));
        put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, "1.000000"));
        let o = sync(&dir, Some("1.999999"), false).unwrap();
        assert_eq!(o, Outcome::Set { file: dir.join("Custom.4.4.fxcfg"), from: Some("1.000000".into()), to: "1.999999".into() });
        assert_eq!(get(&dir, "Custom.4.4.fxcfg"), custom(4, 4, "1.999999"));
        // The older file is not touched; the original is kept once.
        assert_eq!(get(&dir, "Custom.4.3.fxcfg"), custom(4, 3, "0.700000"));
        assert_eq!(get(&dir, "Custom.4.4.fxcfg.edcas-original"), custom(4, 4, "1.000000"));
        // Again: it holds it, nothing is written.
        assert!(matches!(sync(&dir, Some("1.999999"), false).unwrap(), Outcome::Holds { .. }));
        assert!(!dir.join("Custom.4.4.fxcfg.tmp").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_without_the_line_gets_one_and_loses_it_on_restore() {
        let dir = scratch();
        let without = without_value(&custom(4, 4, "1.000000"));
        assert!(!without.contains("LODDistanceScale"));
        put(&dir, "Custom.4.4.fxcfg", &without);
        let o = sync(&dir, Some("1.5"), false).unwrap();
        assert!(matches!(&o, Outcome::Set { from: None, to, .. } if to == "1.500000"), "{o:?}");
        let text = get(&dir, "Custom.4.4.fxcfg");
        assert!(text.contains("\t<FFXCASIntensity>0.620000</FFXCASIntensity>\r\n\t<LODDistanceScale>1.500000</LODDistanceScale>\r\n</Root>\r\n"), "{text:?}");
        assert_eq!(text.matches("\n").count(), text.matches("\r\n").count());
        // Off: the line goes again, the file is as it was.
        assert!(matches!(sync(&dir, None, false).unwrap(), Outcome::Restored { .. }));
        assert_eq!(get(&dir, "Custom.4.4.fxcfg"), without);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_folder_or_file_is_said_not_made() {
        let dir = scratch();
        let gone = dir.join("nope");
        assert!(sync(&gone, Some("1.5"), false).unwrap_err().contains("doesn't exist"));
        assert_eq!(sync(&dir, Some("1.5"), false).unwrap(), Outcome::NoFile);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing made");
        assert_eq!(sync(&dir, None, false).unwrap(), Outcome::Untouched { file: None, value: None });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_is_written_while_the_game_runs() {
        let dir = scratch();
        put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, "1.000000"));
        let o = sync(&dir, Some("1.999999"), true).unwrap();
        assert_eq!(o, Outcome::Waiting { file: dir.join("Custom.4.4.fxcfg"), now: Some("1.000000".into()), to: Some("1.999999".into()) });
        assert!(o.message().1 && o.message().0.contains("Elite is running"));
        assert_eq!(get(&dir, "Custom.4.4.fxcfg"), custom(4, 4, "1.000000"));
        assert!(!dir.join("Custom.4.4.fxcfg.edcas-original").exists());
        // Holding it already is fine while it runs.
        put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, "1.999999"));
        assert!(matches!(sync(&dir, Some("1.999999"), true).unwrap(), Outcome::Holds { .. }));
        // Off with a value to put back waits too.
        sync(&dir, Some("1.5"), false).unwrap();
        assert!(matches!(sync(&dir, None, true).unwrap(), Outcome::Waiting { to: None, .. }));
        assert_eq!(get(&dir, "Custom.4.4.fxcfg"), custom(4, 4, "1.500000"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_value_is_set_again_after_the_game_put_its_own_back() {
        let dir = scratch();
        put(&dir, "Custom.4.3.fxcfg", &custom(4, 3, "1.000000"));
        sync(&dir, Some("1.999999"), false).unwrap();
        // A menu change: the game writes the file anew, with its own value.
        put(&dir, "Custom.4.3.fxcfg", &custom(4, 3, "1.000000"));
        assert!(matches!(sync(&dir, Some("1.999999"), false).unwrap(), Outcome::Set { .. }));
        assert_eq!(get(&dir, "Custom.4.3.fxcfg"), custom(4, 3, "1.999999"));
        // The kept copy is still the first original.
        assert_eq!(get(&dir, "Custom.4.3.fxcfg.edcas-original"), custom(4, 3, "1.000000"));

        // A game update: a new file of a higher version, starting from the game's value.
        put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, "1.000000"));
        let o = sync(&dir, Some("1.999999"), false).unwrap();
        assert_eq!(o, Outcome::Set { file: dir.join("Custom.4.4.fxcfg"), from: Some("1.000000".into()), to: "1.999999".into() });
        assert_eq!(get(&dir, "Custom.4.4.fxcfg"), custom(4, 4, "1.999999"));
        assert!(dir.join("Custom.4.4.fxcfg.edcas-original").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restore_puts_the_original_value_back_and_keeps_what_the_game_changed() {
        let dir = scratch();
        put(&dir, "Custom.4.3.fxcfg", &custom(4, 3, "0.846775"));
        put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, "1.000000"));
        sync(&dir, Some("1.75"), false).unwrap();
        // The game changed another value since.
        let changed = get(&dir, "Custom.4.4.fxcfg").replace("<BlurEnabled>false", "<BlurEnabled>true");
        put(&dir, "Custom.4.4.fxcfg", &changed);
        assert_eq!(restore(&dir).unwrap(), vec![dir.join("Custom.4.4.fxcfg")]);
        assert_eq!(get(&dir, "Custom.4.4.fxcfg"), custom(4, 4, "1.000000").replace("<BlurEnabled>false", "<BlurEnabled>true"));
        assert!(backups(&dir).is_empty());
        assert_eq!(get(&dir, "Custom.4.3.fxcfg"), custom(4, 3, "0.846775"));
        // Nothing left to restore: off leaves the file alone.
        assert!(matches!(sync(&dir, None, false).unwrap(), Outcome::Untouched { value: Some(v), .. } if v == "1.000000"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_value_set_by_hand_is_adopted_not_replaced() {
        let dir = scratch();
        put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, "1.999999"));
        assert_eq!(hand_set(&dir).as_deref(), Some("1.999999"));
        // Off and never touched: the page shows what the file holds and leaves it.
        let o = sync(&dir, None, false).unwrap();
        assert!(o.message().0.contains("holds 1.999999"), "{o:?}");
        // Switched on with it: nothing to write.
        assert!(matches!(sync(&dir, hand_set(&dir).as_deref(), false).unwrap(), Outcome::Holds { .. }));
        assert!(!dir.join("Custom.4.4.fxcfg.edcas-original").exists());
        // The game's own values, the slider's, are not taken over.
        for v in ["1.000000", "0.700000"] {
            put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, v));
            assert_eq!(hand_set(&dir), None, "{v}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn another_preset_is_said_and_its_file_left_alone() {
        let dir = scratch();
        put(&dir, PRESET_FILE, &SETTINGS_CUSTOM.replace("Custom", "High"));
        put(&dir, "Custom.4.4.fxcfg", &custom(4, 4, "1.000000"));
        assert_eq!(sync(&dir, Some("1.5"), false).unwrap(), Outcome::NotCustom { preset: "High".into() });
        assert_eq!(get(&dir, "Custom.4.4.fxcfg"), custom(4, 4, "1.000000"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_choice_takes_the_games_range() {
        let k = DRAW_DISTANCE.kind;
        assert_eq!(k.normalize("1.999999").as_deref(), Ok("1.999999"));
        assert_eq!(k.normalize("1,5").as_deref(), Ok("1.5"));
        assert_eq!(k.normalize("0.55").as_deref(), Ok("0.55"));
        assert!(k.normalize("2").is_err() && k.normalize("0.5").is_err());
        assert_eq!(k.range(), "0.55–1.999999");
        for c in DRAW_DISTANCE.choices {
            assert!(k.normalize(c).is_ok(), "{c}");
        }
        assert!(DRAW_DISTANCE.choices.contains(&DRAW_DISTANCE.game) && DRAW_DISTANCE.choices.contains(&DRAW_DISTANCE.suggested));
        assert!(crate::game_graphics::option_by_label(DRAW_DISTANCE.label).is_some_and(|o| o.id == DRAW_DISTANCE.id));
        assert!(DRAW_DISTANCE.cost.contains("GPU") && DRAW_DISTANCE.cost.contains("VRAM"));
        assert!(is_game("EliteDangerous6") && is_game("EliteDangerous64.exe") && !is_game("EDLaunch.exe"));
    }

    #[test]
    fn what_the_player_chose() {
        let mut g = GameGraphicsSettings::default();
        assert_eq!(wanted(&g), Ok(None));
        g.options.insert(DRAW_DISTANCE.id.into(), crate::settings::game_graphics::OverrideChoice { enabled: true, value: "1.999999".into() });
        assert_eq!(wanted(&g), Ok(Some("1.999999".into())));
        g.options.get_mut(DRAW_DISTANCE.id).unwrap().value = "9".into();
        assert!(wanted(&g).is_err());
        g.options.get_mut(DRAW_DISTANCE.id).unwrap().enabled = false;
        assert_eq!(wanted(&g), Ok(None));
    }
}
