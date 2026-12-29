//! Other mods in the game folder: whose `d3d11.dll` is there (EDCAS's 3DMigoto, EDHM's, ED-UP's
//! VR patch, edloader), what it can do (TAA, live textures), and the damage another installer
//! leaves, for the installer, the diagnostics and Settings.

use super::*;

/// Which 3DMigoto the game folder runs, for the log and the diagnostics: whether `d3d11.dll`
/// is EDCAS's build and the version the last game start's `d3d11_log.txt` reports. EDHM
/// (the HUD mod) ships its own 3DMigoto and its installer puts that `d3d11.dll` back; with it
/// the game runs EDCAS's shaders, but `edcas_params.txt` is never read (the params-file
/// patch is EDCAS's), so the per-body values stay at `edcas.ini`'s defaults (a Windows
/// tester, 2026-11-08: "v 1.3.16" in the log, no `params_file=` line).
pub(crate) fn dll_report(dir: &Path) -> String {
    let slot = fs::read(dir.join("d3d11.dll"));
    let edup = slot.as_ref().is_ok_and(|b| is_edup_dll(b));
    let dll = match (migoto_dll(dir), &slot) {
        (_, Err(_)) => "no d3d11.dll".to_string(),
        (None, Ok(b)) => format!("d3d11.dll is ED-UP's ({} bytes) and its {} chains to no dll in the game folder: no 3DMigoto runs", b.len(), edup_chain_file(dir)),
        (Some(name), Ok(b)) => {
            let what = if edup { format!("d3d11.dll is ED-UP's ({} bytes), chaining to {name}: ", b.len()) } else { String::new() };
            let dll = match fs::read(dir.join(&name)) {
                Err(_) => format!("{name} is missing"),
                Ok(b) if is_edcas_dll(&b) => format!("{name} is EDCAS's build ({} bytes)", b.len()),
                Ok(b) if is_edloader_dll(&b) => format!("{name} is edloader's ({} bytes): EDCAS leaves it alone and can't run its shader mods through it yet", b.len()),
                Ok(b) => format!("{name} is another 3DMigoto's ({} bytes; EDHM's, or one left behind when EDHM was uninstalled): it doesn't read edcas_params.txt", b.len()),
            };
            format!("{what}{dll}")
        }
    };
    let log = fs::read_to_string(dir.join("d3d11_log.txt")).unwrap_or_default();
    let version = log
        .lines()
        .find_map(|l| l.split_once("starting init - v ").map(|(_, v)| v.split(" - ").next().unwrap_or(v).trim().to_string()))
        .map(|v| format!("; the last game start logged 3DMigoto v {v}"))
        .unwrap_or_default();
    format!("{dll}{version}")
}

/// Whether the 3DMigoto the game loads ([`migoto_dll`]) is another one than EDCAS's build
/// (EDHM's installer puts its own back, see [`dll_report`]). edloader's is not: it is no
/// 3DMigoto, and putting EDCAS's over it would break every mod its list loads. Neither is
/// ED-UP's in the `d3d11.dll` slot: what counts is the dll it chains to.
pub(super) fn foreign_dll(dir: &Path) -> bool {
    migoto_dll(dir).is_some_and(|name| fs::read(dir.join(name)).is_ok_and(|b| !is_edcas_dll(&b) && !is_edloader_dll(&b)))
}

/// ED-UP's ini files in the game folder up to its 0.22 (`edvr.ini` for VR, `edvr-flat.ini`), read in this
/// order: the first `[advanced] real_dll` found names the d3d11 mod ED-UP loads behind itself.
pub(super) const EDUP_INIS: [&str; 2] = ["edvr.ini", "edvr-flat.ini"];

/// ED-UP's ini files since its 0.23.0 (2026-11-22): `%LOCALAPPDATA%\EDUP\<install>\edup.ini` and
/// `edup-flat.ini`, one folder a game install; the game folder's old files stay but are no longer read by it
/// ("once your own copy exists, editing them changes nothing", its release notes). A player's log of
/// 2026-12-02: `real dll: d3d11_other.dll (from edup.ini, shared)`.
pub(super) const EDUP_LOCAL_INIS: [&str; 2] = ["edup.ini", "edup-flat.ini"];

/// The journal folder of the settings, for [`edup_local_dirs`]: it lies in the same user folder as ED-UP's
/// settings, also inside a Proton or Wine prefix, which nothing else here knows the place of.
#[cfg(not(test))]
static JOURNAL_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
// One for each test: they run side by side, and one test's folder with ED-UP's settings in it was read by
// another that expected none (2026-12-23).
#[cfg(test)]
thread_local!(static JOURNAL_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) });

/// Tells this module where the journals are (the client's start, a changed setting).
pub fn set_journal_dir(dir: &Path) {
    #[cfg(not(test))]
    JOURNAL_DIR.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).replace(dir.to_path_buf());
    #[cfg(test)]
    JOURNAL_DIR.replace(Some(dir.to_path_buf()));
}

/// The folder [`set_journal_dir`] was told last.
fn journal_dir() -> Option<PathBuf> {
    #[cfg(not(test))]
    return JOURNAL_DIR.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    #[cfg(test)]
    JOURNAL_DIR.with_borrow(Clone::clone)
}

/// The `AppData\Local\EDUP` folders ED-UP's settings of the game in `dir` may lie in: the user folder the
/// journals are in (`<user>\Saved Games\Frontier Developments\Elite Dangerous`, three folders up), Windows'
/// own `%LOCALAPPDATA%`, and for a Steam game on Linux its Proton prefix (`steamapps/compatdata/359320`).
pub(super) fn edup_local_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let journal = journal_dir();
    if let Some(user) = journal.as_deref().and_then(|j| j.ancestors().nth(3)) {
        roots.push(user.join("AppData").join("Local").join("EDUP"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        roots.push(PathBuf::from(local).join("EDUP"));
    }
    if let Some(steamapps) = dir.ancestors().find(|a| a.file_name().is_some_and(|n| n == "steamapps")) {
        roots.push(steamapps.join("compatdata/359320/pfx/drive_c/users/steamuser/AppData/Local/EDUP"));
    }
    roots.dedup();
    roots
}

/// The value of ED-UP's `real_dll` in an ini's text: under `[advanced]`, or as one line `advanced.real_dll = `
/// (its log and menu name every setting that way).
pub(super) fn edup_real_dll(ini: &str) -> Option<String> {
    get_option(ini, "advanced", "real_dll").or_else(|| {
        ini.lines().find_map(|l| {
            let (key, value) = l.split_once('=')?;
            (key.trim().eq_ignore_ascii_case("advanced.real_dll")).then(|| value.split(';').next().unwrap_or_default().trim().to_string())
        })
    })
}

/// Whether `name` is a dll ED-UP can chain to in the game folder: a bare file name, not ED-UP's own slot.
pub(super) fn chainable(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.eq_ignore_ascii_case("d3d11.dll")
}

/// Whether a `d3d11.dll` is ED-UP's (the Elite VR patch, github.com/characterecho-sean/
/// ed-unofficial-patch): its version info's CompanyName, a wide string in the resources (a
/// narrow copy counts too).
pub(super) fn is_edup_dll(bytes: &[u8]) -> bool {
    const COMPANY: &str = "ED-UP (unofficial)";
    let wide: Vec<u8> = COMPANY.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.windows(wide.len()).any(|w| w == wide.as_slice()) || bytes.windows(COMPANY.len()).any(|w| w == COMPANY.as_bytes())
}

/// The file name of the `d3d11.dll` the game runs as its 3DMigoto: `d3d11.dll` itself, or, with
/// ED-UP's in that slot, the dll its ini chains to (`[advanced] real_dll`, the way ED-UP runs
/// beside EDHM or EDCAS): from ED-UP's own settings folder first ([`EDUP_LOCAL_INIS`]; there only a dll that is
/// in this game folder counts, since the folder's name says nothing here of which install it is of), then from
/// the game folder's files of an older ED-UP. Until client 0.43.332 only the game folder's were read: with ED-UP
/// 0.23.0 EDCAS found no chain, warned that no 3DMigoto runs and left its dll behind ED-UP without updates. `None` when ED-UP is in the slot and chains to no dll in the game
/// folder: then no 3DMigoto runs, and EDCAS's must not take ED-UP's place (a VR player,
/// GitHub issue 13: each repair moved ED-UP aside and the next start was flat).
pub(super) fn migoto_dll(dir: &Path) -> Option<String> {
    const SLOT: &str = "d3d11.dll";
    if !fs::read(dir.join(SLOT)).is_ok_and(|b| is_edup_dll(&b)) {
        return Some(SLOT.into());
    }
    let local = edup_local_dirs(dir).into_iter().flat_map(|root| fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>()).find_map(|install| {
        EDUP_LOCAL_INIS.iter().find_map(|ini| {
            let name = edup_real_dll(&read_ini(&install.join(ini))?)?.trim_matches('"').to_string();
            (chainable(&name) && dir.join(&name).is_file()).then_some(name)
        })
    });
    if local.is_some() {
        return local;
    }
    let chained = EDUP_INIS.iter().find_map(|ini| read_ini(&dir.join(ini)).and_then(|ini| edup_real_dll(&ini)))?;
    // A bare file name only: a path would lead out of the game folder, ED-UP itself would loop.
    let chained = chained.trim_matches('"').to_string();
    chainable(&chained).then_some(chained)
}

/// The ini file a player sets ED-UP's chain in (`real_dll` under `[advanced]`), named for the messages by the
/// ED-UP found: since its 0.23.0 `edup.ini` in its own settings folder ([`EDUP_LOCAL_INIS`]; the game folder's
/// `edvr.ini` is no longer read then, and a text that sent players there sent them to a file without effect), the
/// folder itself when this game's is the only one there; up to 0.22 `edvr.ini` in the game folder; with neither
/// found, both.
pub(super) fn edup_chain_file(dir: &Path) -> String {
    let installs: Vec<PathBuf> = edup_local_dirs(dir)
        .into_iter()
        .flat_map(|root| fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>())
        .filter(|install| EDUP_LOCAL_INIS.iter().any(|ini| install.join(ini).is_file()))
        .collect();
    match installs.as_slice() {
        [one] => format!("edup.ini (in {})", one.display()),
        [_, ..] => r"edup.ini (in %LOCALAPPDATA%\EDUP\, the folder of this game install)".to_string(),
        [] if EDUP_INIS.iter().any(|ini| dir.join(ini).is_file()) => "edvr.ini (in the game folder)".to_string(),
        [] => r"edup.ini (in %LOCALAPPDATA%\EDUP\<install>, ED-UP 0.23 and later) or edvr.ini (in the game folder, ED-UP 0.22 and older)".to_string(),
    }
}

/// Why [`install`] and [`repair`] stop when ED-UP's `d3d11.dll` chains to no dll.
pub(super) fn edup_refusal(dir: &Path) -> String {
    let file = edup_chain_file(dir);
    format!(
        "ED-UP's d3d11.dll (the VR patch) is in the game folder and its {file} chains to no other d3d11 mod. \
         EDCAS doesn't move it aside (VR would stop working): set real_dll = d3d11_edcas.dll under [advanced] in {file}, then press Update"
    )
}

/// Whether the game folder's `d3d11.dll` is edloader's.
pub(crate) fn edloader_in_place(dir: &Path) -> bool {
    fs::read(dir.join("d3d11.dll")).is_ok_and(|b| is_edloader_dll(&b))
}

/// Why [`install`] stops when edloader's `d3d11.dll` is in the game folder.
pub(super) const EDLOADER_REFUSAL: &str = "edloader's d3d11.dll is in the game folder. EDCAS doesn't replace it (that would stop every mod edloader loads) and can't install its shader mods through edloader yet";

/// Whether a `d3d11.dll` is edloader's (github.com/arturbac/edloader), a loader that calls
/// several d3d11 mods in turn: its list file's name, a wide string in the dll, or its log line
/// for itself.
pub(super) fn is_edloader_dll(bytes: &[u8]) -> bool {
    let wide: Vec<u8> = "edloader.txt".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let narrow: &[u8] = b"is edloader itself";
    bytes.windows(wide.len()).any(|w| w == wide.as_slice()) || bytes.windows(narrow.len()).any(|w| w == narrow)
}

/// What another installer (EDHM's, a 3DMigoto release's) has undone in a game folder where
/// EDCAS's mods are installed, one line each, for Settings and the log; empty when the folder
/// is as EDCAS left it (or the mods aren't installed). EDHM_UI's install and repair write
/// their own `d3d11.dll` and `d3dx.ini`: with their dll the shaders run but `edcas_params.txt`
/// is never read; without the include nothing of EDCAS's runs at all.
pub fn damage(dir: &Path) -> Vec<String> {
    if status(dir, VERSION) == Status::NotInstalled {
        return Vec::new();
    }
    let mut found = Vec::new();
    if migoto_dll(dir).is_none() {
        let file = edup_chain_file(dir);
        found.push(format!(
            "ED-UP's d3d11.dll (the VR patch) is in place and its {file} chains to no other d3d11 mod, so none of EDCAS's effects run: set real_dll = d3d11_edcas.dll under [advanced] in {file}, then press Update"
        ));
    } else if foreign_dll(dir) {
        found.push("a d3d11.dll from another 3DMigoto is in place (EDHM's, or one left behind when EDHM was uninstalled), so EDCAS's per-planet values don't reach the game".into());
    }
    if let Some(ini) = read_ini(&dir.join("d3dx.ini")) {
        if !ini.split('\n').any(is_include) {
            found.push("d3dx.ini no longer includes ShaderFixes\\edcas.ini, so none of EDCAS's effects run".into());
        }
        if get_option(&ini, "System", "params_file").is_none() {
            found.push("d3dx.ini has no params_file line, so EDCAS's per-planet values don't reach the game".into());
        }
    }
    found
}

/// Undoes what [`damage`] found: EDCAS's `d3d11.dll` goes back in (the other one is kept as
/// `d3d11.dll.official` if none is kept yet) and `d3dx.ini` gets its lines again. `Ok(None)`
/// when there was nothing to do; the message says what was repaired. A foreign dll with no
/// copy to restore from (an install before 0.43.82) and a dll the running game locks are
/// errors: the caller tries again at the next chance, or the player presses Update.
pub fn repair(dir: &Path) -> Result<Option<String>, String> {
    let found = damage(dir);
    if found.is_empty() {
        return Ok(None);
    }
    if migoto_dll(dir).is_none() {
        return Err(edup_refusal(dir));
    }
    if foreign_dll(dir) {
        let ours = fs::read(dir.join(EDCAS_DLL_COPY)).ok().filter(|b| is_edcas_dll(b)).ok_or("no copy of EDCAS's d3d11.dll to put back: press Update")?;
        install_dll(dir, &ours)?;
    }
    setup_ini(dir)?;
    Ok(Some(format!(
        "another 3DMigoto install (EDHM's, or what EDHM left behind) had changed the game folder: {}. Repaired: EDCAS's d3d11.dll and its d3dx.ini lines are back, the other dll is kept as d3d11.dll.official",
        found.join("; ")
    )))
}

/// An ini as text with `\n` line ends, byte for byte (see [`edit_ini`]); `None` when it can't be read.
pub(super) fn read_ini(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(bytes.iter().map(|&b| b as char).collect::<String>().replace("\r\n", "\n"))
}

/// Whether a `d3d11.dll` is EDCAS's build: the params-file patch logs `params_file=`.
pub(super) fn is_edcas_dll(bytes: &[u8]) -> bool {
    const MARK: &[u8] = b"params_file=";
    bytes.windows(MARK.len()).any(|w| w == MARK)
}

/// Whether the 3DMigoto the game loads is an older build of EDCAS's: from before it kept the
/// compiled shaders (`cache_custom_shaders`, 2026-11-27; the game then compiles every custom
/// shader at each start, 30 to 50 s for the cloud pass), or from before it knew the bitwise
/// operators of EDHM's 3DMigoto ([`knows_edhm_operators`], 2026-12-07), or from before it could shift the camera for
/// the temporal anti-aliasing ([`can_shift_camera`], 2026-12-07), or from before it kept the scene's camera through
/// fast turns ([`keeps_camera_in_fast_turns`], 0.43.364), or from before Elite's build 27235210 moved the camera's
/// rows ([`reads_new_camera_rows`], 0.43.367), or from before its clock moved with every frame
/// ([`has_smooth_clock`], 0.43.559). An update the client runs by itself brings no new dll (that
/// is a download), so Settings offers Update while this holds. Only an offer: the temporal anti-aliasing's gate
/// ([`taa_gate`]) asks for the camera's shift and the new camera rows, and runs on a dll without the fast turns' fix.
pub fn runtime_outdated(dir: &Path) -> bool {
    migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()).is_some_and(|b| {
        is_edcas_dll(&b) && !(keeps_bytecode(&b) && knows_edhm_operators(&b) && can_shift_camera(&b) && keeps_camera_in_fast_turns(&b) && reads_new_camera_rows(&b) && has_smooth_clock(&b))
    })
}

/// The text EDCAS's 3DMigoto carries since it keeps the scene's camera through fast turns (0.43.364,
/// `params-file.patch` `EdcasSceneCamera`, `edcas_fast_turn_marker`; it logs it at the start). Before, a turn that
/// moved the view further than the dll's check allows left the temporal anti-aliasing a frame's wrong look back.
pub const FAST_TURN_DLL_MARK: &[u8] = b"EDCAS scene camera: kept through fast turns";

/// Whether a `d3d11.dll` keeps the scene's camera through fast turns ([`FAST_TURN_DLL_MARK`]).
pub(super) fn keeps_camera_in_fast_turns(bytes: &[u8]) -> bool {
    bytes.windows(FAST_TURN_DLL_MARK.len()).any(|w| w == FAST_TURN_DLL_MARK)
}

/// The text EDCAS's 3DMigoto carries since it reads the scene's camera where Elite's build 27235210 (2026-12-09)
/// keeps it: that build removed one row of the frame constants (cb1) below the camera, so the view-projection moved
/// from rows 270 to 273 to rows 269 to 272 and the camera's place from 275 to 274 (0.43.367, `params-file.patch`
/// `edcas_camera_rows_marker`). An older dll reads its look back from the wrong rows.
pub const CAMERA_ROWS_DLL_MARK: &[u8] = b"EDCAS camera rows: cb1 269 to 274 (game build 27235210)";

/// Whether a `d3d11.dll` reads the camera from Elite's rows since build 27235210 ([`CAMERA_ROWS_DLL_MARK`]).
pub(super) fn reads_new_camera_rows(bytes: &[u8]) -> bool {
    bytes.windows(CAMERA_ROWS_DLL_MARK.len()).any(|w| w == CAMERA_ROWS_DLL_MARK)
}

/// The text EDCAS's 3DMigoto carries since its `time` is read once a frame by the performance counter (0.43.559,
/// `params-file.patch` `EdcasFrameTime`). Before, it moved in steps of some 16 ms: at 120 frames a second every other
/// frame showed the wind's dust where it was, which looked like a low frame rate.
pub const SMOOTH_CLOCK_DLL_MARK: &[u8] = b"EDCAS clock: time read once a frame, by the performance counter";

/// Whether a `d3d11.dll`'s clock moves with every frame ([`SMOOTH_CLOCK_DLL_MARK`]).
pub(super) fn has_smooth_clock(bytes: &[u8]) -> bool {
    bytes.windows(SMOOTH_CLOCK_DLL_MARK.len()).any(|w| w == SMOOTH_CLOCK_DLL_MARK)
}

/// The text EDCAS's 3DMigoto carries since it can draw the ship's kit into the ship's hologram (0.43.436,
/// `params-file.patch` HologramKit.cpp, `edcas_kit_marker`).
pub const SHIP_KIT_DLL_MARK: &[u8] = b"EDCAS ship kit: drawn into the ship's hologram";

/// Whether a `d3d11.dll` can draw the ship's kit into the ship's hologram ([`SHIP_KIT_DLL_MARK`]).
pub fn draws_ship_kit(bytes: &[u8]) -> bool {
    bytes.windows(SHIP_KIT_DLL_MARK.len()).any(|w| w == SHIP_KIT_DLL_MARK)
}

/// The text it carries since the kit stays in the hologram through a hyperspace jump (0.43.461,
/// `edcas_kit_jump_marker`). Before, it went for seconds at the start of a jump and at the arrival.
pub const SHIP_KIT_JUMP_DLL_MARK: &[u8] = b"EDCAS ship kit: kept through hyperspace jumps";

/// The text it carries since a kit's moving parts are in the hologram, and wings as large as the hull (0.43.567,
/// `edcas_kit_flaps_marker`). Before, the Mandalay's kits had parts missing.
pub const SHIP_KIT_FLAPS_DLL_MARK: &[u8] = b"EDCAS ship kit: with the parts that move";

/// Whether the 3DMigoto the game loads is EDCAS's, but from before it could draw the ship's kit, lost it in
/// every hyperspace jump ([`SHIP_KIT_JUMP_DLL_MARK`]) or left parts out ([`SHIP_KIT_FLAPS_DLL_MARK`]). Not part of
/// [`runtime_outdated`]: who switched the kit off does not need the download. Reads the dll
/// (megabytes): callers keep the answer a while.
pub fn lacks_ship_kit(dir: &Path) -> bool {
    migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()).is_some_and(|b| {
        let has = |mark: &[u8]| b.windows(mark.len()).any(|w| w == mark);
        is_edcas_dll(&b) && !(draws_ship_kit(&b) && has(SHIP_KIT_JUMP_DLL_MARK) && has(SHIP_KIT_FLAPS_DLL_MARK))
    })
}

/// What Settings says while the shader mods are not installed ([`ship_kit_problem`]).
pub const SHIP_KIT_WAITS: &str = "Waits for EDCAS's shader mods: install them under Shader Mods";

/// Why the ship's kit does not show in the ship's hologram of the game in `dir`, for the line under its switch;
/// `None` when it does.
pub fn ship_kit_problem(dir: &Path) -> Option<&'static str> {
    if !crate::ground_tint::installed(dir) {
        return Some(SHIP_KIT_WAITS);
    }
    match migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()) {
        Some(b) if is_edcas_dll(&b) && draws_ship_kit(&b) => None,
        Some(b) if is_edcas_dll(&b) => Some("⚠ Needs the newer 3DMigoto file. Close the game and press Update under Shader Mods"),
        _ => Some("⚠ The game loads another program's d3d11.dll (often EDHM's installer puts its own back). Close the game and press Repair under Shader Mods"),
    }
}

/// Whether a `d3d11.dll` knows the operators `&`, `|`, `^`, `~`, `<<` and `>>` in its ini
/// expressions, as XXMI does (the 3DMigoto fork EDHM installs since v22.02): EDCAS's build logs
/// this text since 2026-12-07 (`params-file.patch`, CommandList.cpp). EDHM v22.04's `d3dx.ini`
/// writes `if $srvpst6 == 6584 | $srvpst6 == 4310`; an older EDCAS dll dropped that `if`, ran its
/// `Preset = SRVCockpitON` (`x106 = 1`) at every draw of the shader, and EDHM's lighting shader
/// then left a ship's cockpit lamps at Elite's colour and brightness (a player's report).
pub(super) fn knows_edhm_operators(bytes: &[u8]) -> bool {
    const MARK: &[u8] = b"EDCAS expression operators: & | ^ ~ << >>";
    bytes.windows(MARK.len()).any(|w| w == MARK)
}

/// Whether a `d3d11.dll` reads `[Rendering] cache_custom_shaders` (the key's name, as the
/// wide string the dll looks it up by).
pub(super) fn keeps_bytecode(bytes: &[u8]) -> bool {
    let mark: Vec<u8> = "cache_custom_shaders".encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.windows(mark.len()).any(|w| w == mark.as_slice())
}

/// Whether the 3DMigoto the game loads can show the in-game info panel ([`crate::info_panel`]):
/// EDCAS's build with live textures (`live_file`, 2026-11-27). An older one ignores the key
/// and the panel's texture stays empty; an Update from Settings brings the new dll.
pub fn live_textures(dir: &Path) -> bool {
    let mark: Vec<u8> = "live_file".encode_utf16().flat_map(u16::to_le_bytes).collect();
    migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()).is_some_and(|b| is_edcas_dll(&b) && b.windows(mark.len()).any(|w| w == mark.as_slice()))
}

/// The text EDCAS's 3DMigoto carries since it tells EDCAS a pixel of the game (`report_file`, 0.43.500,
/// `params-file.patch`, ReportTexture.cpp `edcas_report_marker`): whether Cuppy is on the screen.
pub const REPORT_FILE_DLL_MARK: &[u8] = b"EDCAS report file: a pixel of the game told while it runs";

/// Whether the 3DMigoto the game loads tells whether Cuppy is on the screen ([`crate::cuppy::sight`]). Reads the dll
/// (megabytes): callers keep the answer a while.
pub fn tells_sight(dir: &Path) -> bool {
    migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()).is_some_and(|b| is_edcas_dll(&b) && b.windows(REPORT_FILE_DLL_MARK.len()).any(|w| w == REPORT_FILE_DLL_MARK))
}

/// Whether it is EDCAS's, but from before that: Settings then offers Update to who has Cuppy on. Without it Cuppy
/// goes by `Status.json` and talks in the camera suite. Not part of [`runtime_outdated`], as [`lacks_ship_kit`].
pub fn lacks_sight(dir: &Path) -> bool {
    !tells_sight(dir) && migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()).is_some_and(|b| is_edcas_dll(&b))
}

/// The text EDCAS's 3DMigoto carries since it can shift the camera for the temporal anti-aliasing (2026-12-07,
/// `params-file.patch`, HackerContext.cpp `edcas_taa_marker`; it logs it at the start).
pub const TAA_DLL_MARK: &[u8] = b"EDCAS temporal anti-aliasing: camera jitter and filter moment";

/// Whether a `d3d11.dll` can shift the camera for the temporal anti-aliasing ([`TAA_DLL_MARK`]).
pub(super) fn can_shift_camera(bytes: &[u8]) -> bool {
    bytes.windows(TAA_DLL_MARK.len()).any(|w| w == TAA_DLL_MARK)
}

/// Whether EDCAS's temporal anti-aliasing may run in the game in `dir` ([`crate::post_effects::TaaGate`]): EDCAS's
/// 3DMigoto that can shift the camera and reads it from the game's current rows, without ED-UP's own temporal anti-aliasing, not in VR. The client writes its
/// switch on only then; besides, the ini's passes wait for a moment only that DLL names (`y699`), so with an older or
/// another DLL nothing would run even with the switch on. Reads the DLL (megabytes): callers keep the answer a while.
pub fn taa_gate(dir: &Path) -> crate::post_effects::TaaGate {
    use crate::post_effects::TaaGate;
    if !crate::ground_tint::installed(dir) {
        return TaaGate::NotInstalled;
    }
    let Some(bytes) = migoto_dll(dir).and_then(|name| fs::read(dir.join(name)).ok()) else {
        return TaaGate::OtherDll;
    };
    if !is_edcas_dll(&bytes) {
        return TaaGate::OtherDll;
    }
    if !can_shift_camera(&bytes) || !reads_new_camera_rows(&bytes) {
        return TaaGate::OldDll;
    }
    if edup_temporal_aa(dir) {
        return TaaGate::EdupTaa;
    }
    let journal = journal_dir();
    let options = journal.map(|j| crate::diagnostics::options_dirs(&j.to_string_lossy())).unwrap_or_default();
    if options.iter().any(|d| read_ini(&d.join("Settings.xml")).is_some_and(|x| stereoscopic(&x))) {
        return TaaGate::Vr;
    }
    TaaGate::Ready
}

/// Whether Elite's graphics options (`Options/Graphics/Settings.xml`) run it in VR: `<StereoscopicMode>` other than 0.
pub(super) fn stereoscopic(settings_xml: &str) -> bool {
    settings_xml
        .split("<StereoscopicMode>")
        .nth(1)
        .and_then(|rest| rest.split('<').next())
        .is_some_and(|v| v.trim().parse::<i64>().map_or(false, |n| n != 0))
}

/// Whether ED-UP (in the `d3d11.dll` slot) has its own temporal anti-aliasing on: `fix.temporal_aa` (its menu names it
/// so and writes it to `edup-flat.ini`, a player's log of 2026-12-02: `menu: fix.temporal_aa off -> on`; values seen:
/// off, on, fsr, fsr4, dittosr), under `[fix]` or as one line `fix.temporal_aa = `, in any of ED-UP's ini files the
/// chain is looked for in ([`migoto_dll`]). Any value but off counts: ED-UP then shifts the camera itself. A file
/// without the key counts as off (ED-UP's log says "fix.temporal_aa is off" for a player who never set it).
pub(super) fn edup_temporal_aa(dir: &Path) -> bool {
    if !fs::read(dir.join("d3d11.dll")).is_ok_and(|b| is_edup_dll(&b)) {
        return false;
    }
    let local = edup_local_dirs(dir).into_iter().flat_map(|root| fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>());
    let files: Vec<PathBuf> = local.flat_map(|install| EDUP_LOCAL_INIS.map(|ini| install.join(ini))).chain(EDUP_INIS.map(|ini| dir.join(ini))).collect();
    files.iter().filter_map(|f| read_ini(f)).any(|ini| edup_temporal_aa_in(&ini))
}

/// ED-UP's `fix.temporal_aa` in one ini's text is on.
pub(super) fn edup_temporal_aa_in(ini: &str) -> bool {
    let value = get_option(ini, "fix", "temporal_aa").or_else(|| {
        ini.lines().find_map(|l| {
            let (key, value) = l.split_once('=')?;
            key.trim().eq_ignore_ascii_case("fix.temporal_aa").then(|| value.split(';').next().unwrap_or_default().trim().to_string())
        })
    });
    value.is_some_and(|v| !matches!(v.trim_matches('"').to_ascii_lowercase().as_str(), "" | "off" | "0" | "false" | "no" | "none"))
}
