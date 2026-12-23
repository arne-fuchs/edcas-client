//! The shaders EDCAS brings into the running game (2026-12-20): Elite's own ones that it makes only near a black hole.
//!
//! EDCAS's 3DMigoto (`params-file.patch`, LiveShaders.cpp) watches the hashes of `d3dx.ini`'s `[Rendering]
//! live_shaders` ([`live_shaders`]). When the game makes one and no `ShaderFixes` file replaces it, the DLL writes its
//! disassembly to `ShaderCache` and says so in [`LIVE_REPORT`]; [`black_hole_lens`] makes EDCAS's copy from it at once
//! and names it in the params file's line `load_shaders`; the DLL loads that file into the running game and says that
//! too. Before, a player's first black hole took two restarts of the game (its shader export on at one start, the
//! copy loaded at the next).

use super::*;

/// The text EDCAS's 3DMigoto carries since it can hand out and load single shaders while the game runs
/// (0.43.466, LiveShaders.cpp `edcas_live_shaders_marker`; it logs it at the start).
pub const LIVE_SHADERS_DLL_MARK: &[u8] = b"EDCAS live shaders: loaded while the game runs";

/// What the DLL says of the shaders it watches, in `ShaderFixes`: written anew at every game start.
pub const LIVE_REPORT: &str = "edcas_live_shaders.txt";

/// `[Rendering] live_shaders`: the star shader's forms, which get a copy, and the sky shader's, of which EDCAS only
/// wants to know whether this game makes it ([`sky_lens`]).
pub(super) fn live_shaders() -> String {
    STAR_VS.iter().chain(&SKY_LENS_PS).copied().collect::<Vec<_>>().join(", ")
}

/// How a watched shader stands in the game session of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Live {
    /// The game has not made it.
    Watched,
    /// Made, the game's own runs, its disassembly is in `ShaderCache`.
    Made,
    /// EDCAS's copy was loaded into the running game.
    Loaded,
    /// The copy was in `ShaderFixes` before the game made the shader.
    Replaced,
    /// The copy did not load (why): the game's own runs.
    Failed(String),
}

/// The report's lines `<hash> = <state>`; empty without a report (a DLL from before, or no game start since).
pub(super) fn live_report(dir: &Path) -> Vec<(String, Live)> {
    let text = fs::read_to_string(dir.join(FIXES).join(LIVE_REPORT)).unwrap_or_default();
    text.lines()
        .filter(|l| !l.starts_with(';'))
        .filter_map(|l| l.split_once('='))
        .filter_map(|(hash, state)| {
            let state = match state.trim() {
                "watched" => Live::Watched,
                "made" => Live::Made,
                "loaded" => Live::Loaded,
                "replaced" => Live::Replaced,
                s => Live::Failed(s.strip_prefix("failed:")?.trim().to_string()),
            };
            Some((hash.trim().to_string(), state))
        })
        .collect()
}

/// The report's word on one shader.
pub(super) fn live_state(report: &[(String, Live)], hash: &str) -> Live {
    report.iter().find(|(h, _)| h == hash).map_or(Live::Watched, |(_, s)| s.clone())
}

/// Whether the 3DMigoto the game loads is EDCAS's and can bring shaders into the running game. The status line asks
/// several times a second: the DLL (megabytes) is read again only when the file changed.
pub fn brings_in_shaders(dir: &Path) -> bool {
    type Seen = (PathBuf, u64, Option<std::time::SystemTime>, bool);
    static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);
    let Some(path) = migoto_dll(dir).map(|name| dir.join(name)) else { return false };
    let Ok(meta) = fs::metadata(&path) else { return false };
    let (len, time) = (meta.len(), meta.modified().ok());
    let mut seen = SEEN.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((p, l, t, yes)) = seen.as_ref() {
        if *p == path && *l == len && *t == time {
            return *yes;
        }
    }
    let yes = fs::read(&path).is_ok_and(|b| is_edcas_dll(&b) && b.windows(LIVE_SHADERS_DLL_MARK.len()).any(|w| w == LIVE_SHADERS_DLL_MARK));
    *seen = Some((path, len, time, yes));
    yes
}

/// Whether Settings offers Update for the black holes: the DLL is EDCAS's, but from before it could bring shaders into
/// the running game, and this player still needs that (who has the star shader's copy and has seen the sky shader does
/// not need the download). Not part of [`runtime_outdated`], as [`lacks_ship_kit`]; callers keep the answer a while.
pub fn lacks_live_shaders(dir: &Path) -> bool {
    (!star_lens_installed(dir) || sky_lens(dir) == SkyLens::Unknown)
        && !brings_in_shaders(dir)
        && migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()).is_some_and(|b| is_edcas_dll(&b))
}
