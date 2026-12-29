//! Installing, updating and removing the shader mods in the game folder: the runtime's files,
//! EDCAS's own shaders and textures, `d3d11.dll`, and the upkeep after each client update.

use super::*;

/// Installs or updates the shader mods in `dir` from the (verified) `bundle`; `progress`
/// hears each step. The game must not run on Windows, which locks `d3d11.dll`.
///
/// 1. `d3d11.dll` first, so a locked file stops everything before anything else changed. A
///    `d3d11.dll` that isn't EDCAS's is kept once as `d3d11.dll.official`.
/// 2. The zip's other files, without replacing any that exist (EDHM and others use
///    3DMigoto too, and `d3dx.ini` is theirs as much), except `d3dcompiler_47.dll` and
///    EDCAS's own `EDCAS-README.txt` and `source/`.
/// 3. EDCAS's shaders and `edcas.ini` into `ShaderFixes`, `edcas_params.txt` only if
///    missing, and the ground detail's textures ([`ground_detail`]), made here.
/// 4. `d3dx.ini` edited: `params_file`, `params_fade`, the include, `hunting = 0`, no
///    `analyse_frame` (F8, which crashes Elite on Proton), no reload on a plain key (F10, Elite's
///    screenshot key).
/// 5. The copies of the game's shaders ([`finish_game_shaders`]).
/// 6. `edcas_version.txt`, last: an interrupted install shows as an update.
pub fn install(dir: &Path, bundle: &Bundle, version: &str, want: Wanted, mut progress: impl FnMut(&str)) -> Result<Patched, String> {
    // Every step goes to the log as well (2026-11-08): a failed install is diagnosed from
    // the log, and the step it stopped in is the first thing to read there.
    let mut progress = |step: &str| {
        info!("Shader mods install: {step}");
        progress(step);
    };
    check_game(dir)?;
    progress("Unpacking the download");
    let files = read_zip(&bundle.zip)?;
    let dll = files.iter().find(|(p, _)| p == "d3d11.dll").map(|(_, d)| d).ok_or("the download has no d3d11.dll")?;

    if edloader_in_place(dir) {
        return Err(EDLOADER_REFUSAL.into());
    }
    progress("Installing d3d11.dll");
    install_dll(dir, dll)?;

    progress("Installing 3DMigoto");
    for (name, data) in files.iter().filter(|(p, _)| p != "d3d11.dll") {
        let dest = dir.join(name);
        let ours = name == "d3dcompiler_47.dll" || name == "EDCAS-README.txt" || name.starts_with("source/");
        if dest.exists() && !ours {
            continue;
        }
        if name == "d3dcompiler_47.dll" {
            write_locked(&dest, data)?;
        } else {
            write_file(&dest, data)?;
        }
    }

    update_shaders(dir, version, want, &mut progress)
}

/// The part of an install that comes from this client alone, no download: EDCAS's shaders and
/// ini, the ground textures, the `d3dx.ini` options, the tinted ground shaders and the version
/// file. 3DMigoto must be there already (`d3dx.ini`). This is what an update is, so
/// [`maintain`] runs it by itself when the installed version is another one (2026-11-08: every
/// test build had needed "replace the exe, press Update", and a forgotten press ran old shaders
/// under a new client).
pub fn update_shaders(dir: &Path, version: &str, want: Wanted, progress: &mut impl FnMut(&str)) -> Result<Patched, String> {
    progress("Writing the EDCAS shaders");
    let fixes = dir.join(FIXES);
    fs::create_dir_all(&fixes).map_err(|e| io_error("create", &fixes, &e))?;
    remove_retired_shaders(&fixes)?;
    for (name, text) in SKY_SHADERS.iter().chain([&(INI_FILE, EDCAS_INI)]) {
        write_file(&fixes.join(name), text.as_bytes())?;
    }
    for (name, bytes) in SMAA_TEXTURES.iter().chain(&SHADER_CACHES) {
        write_file(&fixes.join(name), bytes)?;
    }
    let params = fixes.join(PARAMS_FILE);
    if !params.exists() {
        write_file(&params, b"; written by EDCAS: planet ground tint\nx500 = 0\n")?;
    }
    write_ground_textures(&fixes, progress)?;

    progress("Setting up d3dx.ini");
    setup_ini(dir)?;

    progress("Setting up the ground tint and the star light");
    let patched = finish_game_shaders(dir, want)?;

    write_file(&fixes.join(VERSION_FILE), format!("{version}\n").as_bytes())?;
    info!("Shader mods {version} installed in {} (ground tint: {:?}, star light: {:?}, HUD: {:?}, star lens: {:?})", dir.display(), patched.ground_tint, patched.star_light, patched.hud, patched.star_lens);
    Ok(patched)
}

/// What EDCAS needs in `d3dx.ini`: the include of its ini, the params file and its fade, no
/// hunting. 3DMigoto must be there already (an install writes the release's `d3dx.ini` first).
pub(super) fn setup_ini(dir: &Path) -> Result<(), String> {
    let ini_path = dir.join("d3dx.ini");
    if !ini_path.is_file() {
        return Err(format!("{} is missing: the download has no d3dx.ini and the game folder none", ini_path.display()));
    }
    edit_ini(&ini_path, |ini| {
        // 3DMigoto fades changed values per frame over params_fade seconds.
        let ini = set_option(&ini, "System", "params_file", &format!("{FIXES}\\{PARAMS_FILE}"));
        let ini = set_option(&ini, "System", "params_fade", PARAMS_FADE);
        let ini = add_include(&ini);
        let ini = set_option(&ini, "Hunting", "hunting", "0");
        let ini = comment_out(&ini, "analyse_frame");
        // EDCAS's 3DMigoto keeps each custom shader's bytecode beside it (`*.cache`, keyed by the
        // shader's text and every file it includes): the cloud pass alone takes 30 to 50 s to
        // compile, which the game paid at every start (2026-11-27). Another 3DMigoto ignores it.
        let ini = set_option(&ini, "Rendering", "cache_custom_shaders", "1");
        // The shaders EDCAS's 3DMigoto hands out and replaces while the game runs (live.rs).
        let ini = set_option(&ini, "Rendering", "live_shaders", &live_shaders());
        // F10 is Elite's screenshot key: no reload of every shader on it.
        // Nor a wipe and reload on Ctrl+Alt+F10: AltGr is Ctrl+Alt, and Alt+F10 is Elite's large screenshot.
        comment_out(&unbind_plain(&unbind_plain(&ini, "reload_fixes"), "reload_config"), "wipe_user_config")
    })
}

/// Whether the mods in `dir` were installed by another client version that recorded itself:
/// what [`maintain`] updates. A folder without a version file (set up by hand, with
/// `install.py`) is left alone.
pub fn update_due(dir: &Path) -> bool {
    matches!(status(dir, VERSION), Status::UpdateAvailable { installed: Some(_) })
}

/// One job at a time in the game folder: the GUI's ([`start`]) and the unattended one
/// ([`maintain`]) never write there together.
pub(super) static JOB_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The step of the update [`maintain`] runs by itself, while it runs: Settings shows it as it shows
/// its own jobs, with no buttons, which would only wait for it (2026-11-19: a Remove pressed
/// during it waited 88 s without a word).
pub(super) static AUTO_STEP: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// What the update [`maintain`] runs by itself is doing, while it runs.
pub fn auto_step() -> Option<String> {
    AUTO_STEP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

pub(super) fn set_auto_step(step: Option<String>) {
    *AUTO_STEP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = step;
}

/// What EDCAS does in the game folder by itself, on a thread, whenever the game is known to be
/// closed (the client's start, a journal Shutdown): undoes what another installer did to the
/// folder ([`repair`]) and brings the shaders to this client's version
/// ([`update_shaders`]) when an older client installed them, unless the player switched that off
/// (Settings > Update; the button in Settings > Shader Mods then does it). Skipped while a job of the GUI
/// runs. Everything goes to the log; Settings shows the version it finds.
pub fn maintain(settings: &crate::settings::Settings) {
    let Some(dir) = crate::ground_tint::game_dir(settings) else { return };
    let want = Wanted::of(&settings.game_graphics);
    let auto_update = settings.updates.shader_mods;
    thread::spawn(move || {
        let Ok(_guard) = JOB_LOCK.try_lock() else {
            info!("Shader mods: a job is running, the check of the game folder waits for the next game shutdown");
            return;
        };
        match repair(&dir) {
            Ok(Some(what)) => {
                warn!("Shader mods: {what}");
                crate::activity::note("Game folder repair", Ok(&what));
            }
            Ok(None) => {}
            Err(e) => {
                warn!("Shader mods: another installer changed the game folder and EDCAS could not repair it yet: {e}");
                crate::activity::note("Game folder repair", Err(&format!("Another installer changed the game folder and EDCAS could not repair it yet: {e}")));
            }
        }
        if !update_due(&dir) {
            if matches!(status(&dir, VERSION), Status::Installed { .. }) {
                if ground_pending(&dir) || star_light_pending(&dir) || hud_pending(&dir, want.hud) || star_lens_pending(&dir) {
                    let activity = crate::activity::begin("Game shader copies");
                    activity.step("Making EDCAS's copies of the shaders the game handed out");
                    match finish_game_shaders(&dir, want) {
                        Ok(p) => {
                            info!(
                                "Shader mods: shader copies made from the game's exports: ground {:?}, star light {} of {}{}, HUD {:?}, star lens {:?}",
                                p.ground_tint,
                                p.star_light.made,
                                StarLightShaders::TOTAL,
                                failures(&p.star_light),
                                p.hud,
                                p.star_lens
                            );
                            activity.done(&copies_message(&p, want));
                        }
                        Err(e) => {
                            warn!("Shader mods: making the copies of the game's shaders failed: {e}");
                            activity.failed(&e);
                        }
                    }
                    crate::wake::wake();
                } else {
                    // An install of before 0.43.117 left the export on until every copy was there.
                    let on = export_needed(&dir, want);
                    match set_export(&dir, on) {
                        Ok(true) => {
                            info!("Shader mods: the game's shader export is {} from its next start ({want:?})", if on { "on" } else { "off" });
                            let text = if on {
                                "d3dx.ini: the game hands out its shaders from its next start, for the copies EDCAS still has to make."
                            } else {
                                "d3dx.ini: the game no longer hands out its shaders; EDCAS has every copy it needs."
                            };
                            crate::activity::note("Game shader export", Ok(text));
                        }
                        Ok(false) => {}
                        Err(e) => {
                            warn!("Shader mods: could not set the game's shader export: {e}");
                            crate::activity::note("Game shader export", Err(&e));
                        }
                    }
                }
            }
            return;
        }
        let installed = fs::read_to_string(dir.join(FIXES).join(VERSION_FILE)).unwrap_or_default().trim().to_string();
        if !auto_update {
            info!("Shader mods: {installed} installed, this client is {VERSION}: not updated by itself (Settings > Update), Settings > Shader Mods offers it");
            return;
        }
        info!("Shader mods: {installed} installed, this client is {VERSION}: updating the shaders by itself");
        set_auto_step(Some("Updating the shaders to this version".to_string()));
        let activity = crate::activity::begin("Shader mods update");
        activity.step(&format!("From {installed} to {VERSION}"));
        crate::wake::wake();
        let result = update_shaders(&dir, VERSION, want, &mut |step| {
            info!("Shader mods update: {step}");
            activity.step(step);
            set_auto_step(Some(format!("Updating the shaders to this version: {step}")));
            crate::wake::wake();
        });
        set_auto_step(None);
        match result {
            Ok(report) => {
                info!("Shader mods: updated to {VERSION} by itself (ground tint: {:?}, star light: {:?}, HUD: {:?})", report.ground_tint, report.star_light, report.hud);
                activity.done(&format!("The shaders in the game folder are now those of EDCAS {VERSION} (before: {installed}). They count from the next game start."));
            }
            Err(e) => {
                warn!("Shader mods: the update to {VERSION} failed, press Update in Settings > Shader Mods: {e}");
                activity.failed(&format!("{e}\nPress Update in Settings > Shader Mods."));
            }
        }
        crate::wake::wake();
    });
}

/// Makes the ground detail textures (46 MB, about 100 s of a CPU) and writes them into
/// `ShaderFixes`, unless the ones there were made from the same recipe ([`GROUND_TEXTURE_MARK`]):
/// every client version brings an update, and the textures change only with `ground_detail`'s
/// code or their sizes (2026-11-19: a Remove pressed after a client's start waited 88 s for its
/// update to remake textures it had made the same before). The single textures from before the
/// ground types (2026-10-29) go.
pub(super) fn write_ground_textures(fixes: &Path, progress: &mut impl FnMut(&str)) -> Result<(), String> {
    let mark = fixes.join(GROUND_TEXTURE_MARK);
    let recipe = ground_texture_recipe();
    let all_there = ground_detail::file_names().iter().all(|n| fixes.join(n).is_file());
    if all_there && fs::read_to_string(&mark).is_ok_and(|kept| kept.trim() == recipe) {
        progress("Keeping the ground textures (unchanged)");
    } else {
        let _ = fs::remove_file(&mark);
        ground_detail::write_all(fixes, TEXTURE_SIZE, TEXTURE_SIZE, SNOW_TEXTURE_SIZE, |s| progress(s))?;
        write_file(&mark, format!("{recipe}\n").as_bytes())?;
    }
    for old in OLD_TEXTURES {
        let _ = fs::remove_file(fixes.join(old));
    }
    Ok(())
}

/// The file in `ShaderFixes` that names the recipe the ground textures there were made from
/// ([`ground_texture_recipe`]).
pub(super) const GROUND_TEXTURE_MARK: &str = "edcas_ground_textures.txt";

/// What the ground textures are made from: `ground_detail`'s source (it uses nothing but the
/// standard library) and the sizes, as a 64-bit FNV-1a hash in hex. The same recipe makes the
/// same textures to the byte.
pub(super) fn ground_texture_recipe() -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let sizes = format!("{TEXTURE_SIZE} {SNOW_TEXTURE_SIZE}");
    for b in include_str!("../ground_detail.rs").bytes().chain(sizes.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The shader a file of `ShaderFixes` is the kept bytecode of, when it is one of EDCAS's
/// (`cache_custom_shaders` in [`setup_ini`]): `edcas_clouds_final.ps_5_0.8000.cache` belongs to
/// `edcas_clouds_final.hlsl`. The `.tmp` such a file is written as counts too. `name` in lower case.
pub(super) fn cached_shader(name: &str) -> Option<String> {
    let cache = name.starts_with("edcas") && (name.ends_with(".cache") || name.ends_with(".cache.tmp"));
    cache.then(|| format!("{}.hlsl", name.split('.').next().unwrap_or_default()))
}

/// Deletes EDCAS's shaders that are no longer in [`SKY_SHADERS`] (the landing dust's ship probe,
/// 2026-10-29), with the bytecode 3DMigoto kept of them ([`cached_shader`]; a kept shader's
/// stays, 3DMigoto itself compiles anew when the text changed), and the [`STALE_SHADERS`]:
/// nothing of ours runs them, but they would stay in `ShaderFixes` for good (the stale ones
/// even run, 3DMigoto loads them by hash).
pub(super) fn remove_retired_shaders(fixes: &Path) -> Result<(), String> {
    let Ok(read) = fs::read_dir(fixes) else { return Ok(()) };
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let shader = cached_shader(&name).unwrap_or_else(|| name.clone());
        let retired = shader.starts_with("edcas") && shader.ends_with(".hlsl") && !SKY_SHADERS.iter().any(|(n, _)| *n == shader);
        if retired || STALE_SHADERS.contains(&name.as_str()) {
            fs::remove_file(entry.path()).map_err(|e| io_error("delete", &entry.path(), &e))?;
        }
    }
    Ok(())
}

pub(super) fn check_game(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("{} doesn't exist: set the Game Folder above", dir.display()));
    }
    if !dir.join(GAME_EXE).is_file() {
        return Err(format!(
            "{} is not Elite's game folder (no {GAME_EXE}): set the Game Folder above to …/Products/elite-dangerous-odyssey-64",
            dir.display()
        ));
    }
    Ok(())
}

/// The zip's files as (path inside, bytes); paths with `/`, none leading out of the folder.
pub(super) fn read_zip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    const LIMIT: u64 = 256 * 1024 * 1024;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("the download isn't a zip file: {e}"))?;
    let (mut files, mut total) = (Vec::new(), 0u64);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("the download's zip is damaged: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.enclosed_name().ok_or_else(|| format!("the download's zip has an unsafe path: {}", entry.name().unwrap_or("(a name that cannot be read)".into())))?;
        let name = name.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        total += entry.size();
        if total > LIMIT {
            return Err("the download's zip is far bigger than expected".into());
        }
        let mut data = Vec::with_capacity(usize::try_from(entry.size()).unwrap_or(0));
        entry.read_to_end(&mut data).map_err(|e| format!("the download's zip is damaged ({name}): {e}"))?;
        files.push((name, data));
    }
    Ok(files)
}

/// EDCAS's `d3d11.dll` kept beside the live one, so [`repair`] can put it back after
/// another installer (EDHM's) has overwritten it, without a download.
pub(crate) const EDCAS_DLL_COPY: &str = "d3d11.dll.edcas";

/// Puts EDCAS's `d3d11.dll` in place: in the slot of the 3DMigoto the game loads
/// ([`migoto_dll`]), which is the dll ED-UP chains to when ED-UP's is `d3d11.dll`. Another
/// 3DMigoto's (the release's, EDHM's) is kept once as `<name>.official`, also when it was
/// switched off as `<name>.off`.
pub(super) fn install_dll(dir: &Path, new: &[u8]) -> Result<(), String> {
    let name = migoto_dll(dir).ok_or_else(|| edup_refusal(dir))?;
    let (current, off, official) = (dir.join(&name), dir.join(format!("{name}.off")), dir.join(format!("{name}.official")));
    if !official.exists() {
        for candidate in [&current, &off] {
            if fs::read(candidate).is_ok_and(|b| !is_edcas_dll(&b)) {
                fs::copy(candidate, &official).map_err(|e| io_error("copy to", &official, &e))?;
                break;
            }
        }
    }
    write_locked(&current, new)?;
    write_file(&dir.join(EDCAS_DLL_COPY), new)?;
    // The patched DLL is the active one now; a switched-off copy of it (or of the kept
    // original) is of no use. Anything else stays.
    if let Ok(b) = fs::read(&off) {
        if is_edcas_dll(&b) || fs::read(&official).is_ok_and(|o| o == b) {
            let _ = fs::remove_file(&off);
        }
    }
    Ok(())
}

/// Writes a DLL the game may have loaded (unless the same bytes are there already). On
/// Windows a running game locks it, which is reported as such.
pub(super) fn write_locked(path: &Path, data: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|b| b == data) {
        return Ok(());
    }
    let tmp = path.with_extension("dll.edcas-new");
    let result = fs::write(&tmp, data).and_then(|()| fs::rename(&tmp, path));
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(locked_or(path, &e));
    }
    Ok(())
}

pub(super) fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error("create", parent, &e))?;
    }
    let mut f = fs::File::create(path).map_err(|e| io_error("write", path, &e))?;
    f.write_all(data).map_err(|e| io_error("write", path, &e))
}

pub(super) fn io_error(what: &str, path: &Path, e: &std::io::Error) -> String {
    format!("can't {what} {}: {e}", path.display())
}

/// The error for a DLL that can't be replaced: on Windows that means the game runs.
pub(super) fn locked_or(path: &Path, e: &std::io::Error) -> String {
    let locked = cfg!(windows) && (e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32));
    if locked {
        "close Elite Dangerous first: Windows keeps d3d11.dll locked while the game runs".into()
    } else {
        io_error("replace", path, e)
    }
}

// ------------------------------------------------------------------ remove

/// Takes EDCAS's shader mods out of `dir`, leaving the rest of 3DMigoto (and its settings)
/// alone:
///
/// - the include of `edcas.ini` goes from `d3dx.ini`, and `export_shaders` is switched off
///   if the ground tint was waiting for a landing;
/// - `ShaderFixes` loses `edcas.ini`, `edcas*.hlsl` with the bytecode 3DMigoto kept of them
///   (`edcas*.cache`), the ground textures (`edcas_ground_*.dds`),
///   `edcas_version.txt` and the tinted ground shaders. `edcas_params.txt` stays: it is the player's file too (the hand-tuned
///   glow scale `x505` lives in it), nothing reads it without the include, and a reinstall
///   finds it again;
/// - `d3d11.dll.official` goes back to `d3d11.dll` while another mod still uses 3DMigoto
///   ([`other_mod_in_use`]); otherwise it stays switched off under that name (uninstalling
///   EDHM leaves its dll behind) and EDCAS's own `d3d11.dll` is deleted, as it is when there
///   was no 3DMigoto before. A `d3d11.dll` that isn't EDCAS's is not touched.
/// - With ED-UP's `d3d11.dll` in the slot the same goes for the dll it chains to
///   ([`migoto_dll`]), except that EDCAS's stays there when there is no original to put
///   back: ED-UP's ini names it.
pub fn remove(dir: &Path) -> Result<String, String> {
    if !dir.is_dir() {
        return Err(format!("{} doesn't exist: set the Game Folder above", dir.display()));
    }
    let ini_path = dir.join("d3dx.ini");
    if ini_path.is_file() {
        edit_ini(&ini_path, |ini| {
            let ini = comment_out(&remove_include(&ini), "live_shaders");
            if get_option(&ini, "Rendering", "export_shaders").as_deref() == Some("1") {
                set_option(&ini, "Rendering", "export_shaders", "0")
            } else {
                ini
            }
        })?;
    }

    // edcas.ini first: it is what marks the mods as installed (and EDCAS's params writer
    // stops with it).
    let fixes = dir.join(FIXES);
    let mut doomed = vec![fixes.join(INI_FILE), fixes.join(VERSION_FILE), fixes.join(LIVE_REPORT), dir.join(crate::cuppy::sight::SEEN_FILE)];
    doomed.extend(GROUND_SHADERS.iter().copied().chain(star_light_shaders().map(|(h, _)| h)).map(|h| fixes.join(format!("{h}-ps.txt"))));
    doomed.extend(STALE_SHADERS.iter().map(|n| fixes.join(n)));
    // EDCAS's copies of the HUD's shaders, not another mod's files of those names (EDHM's).
    doomed.extend(HudWanted::ALL.every().iter().map(|h| fixes.join(format!("{h}-ps.txt"))).filter(|path| fs::read_to_string(path).is_ok_and(|text| is_hud_copy(&text))));
    // EDCAS's copy of the star vertex shader (the star lens), not another mod's.
    doomed.extend(STAR_VS.iter().map(|hash| fixes.join(format!("{hash}-vs.txt"))).filter(|path| fs::read_to_string(path).is_ok_and(|text| text.contains(STAR_LENS_MARK))));
    // EDCAS's copy of the sky's star shader (the star veil), not another mod's.
    if star_veil_installed(dir) {
        doomed.push(fixes.join(format!("{SKY_STARS_PS}-ps.txt")));
    }
    // Every embedded shader by name: the game-shader replacements are not named edcas*.hlsl.
    doomed.extend(SKY_SHADERS.iter().map(|(n, _)| fixes.join(n)));
    doomed.extend(SMAA_TEXTURES.iter().map(|(n, _)| fixes.join(n)));
    doomed.extend(ground_detail::file_names().iter().map(|n| fixes.join(n)));
    doomed.push(fixes.join(GROUND_TEXTURE_MARK));
    doomed.extend(OLD_TEXTURES.iter().map(|n| fixes.join(n)));
    if let Ok(read) = fs::read_dir(&fixes) {
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with("edcas") && (name.ends_with(".hlsl") || cached_shader(&name).is_some()) {
                doomed.push(entry.path());
            }
        }
    }
    let mut removed = 0;
    for path in doomed {
        match fs::remove_file(&path) {
            Ok(()) => removed += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_error("delete", &path, &e)),
        }
    }

    let _ = fs::remove_file(dir.join(EDCAS_DLL_COPY));
    let Some(name) = migoto_dll(dir) else {
        let dll = "d3d11.dll is ED-UP's and stays";
        info!("Shader mods removed from {} ({removed} files; {dll})", dir.display());
        return Ok(format!("Removed {removed} EDCAS file(s); {dll}"));
    };
    let chained = name != "d3d11.dll";
    let (current, official) = (dir.join(&name), dir.join(format!("{name}.official")));
    let ours = fs::read(&current).map_or(true, |b| is_edcas_dll(&b));
    let kept = official.is_file();
    let mut chained_note = None;
    let dll = if !ours {
        "d3d11.dll isn't EDCAS's and stays"
    } else if chained && !kept {
        // ED-UP loads it by name, and its ini is the player's: the chain stays as it was set
        // up. Without the include the dll runs nothing of EDCAS's.
        &*chained_note.insert({
            let file = edup_chain_file(dir);
            format!("EDCAS's 3DMigoto stays where ED-UP's {file} chains to it (it runs none of EDCAS's effects now); take real_dll out of {file} and delete the file to drop it")
        })
    } else if kept && !chained && !other_mod_in_use(dir) {
        // Uninstalling EDHM leaves its 3DMigoto behind; put back, it would only bring the
        // "another installer" warning back at the next install (a Windows player, 2026-11-14).
        if current.is_file() {
            fs::remove_file(&current).map_err(|e| locked_or(&current, &e))?;
        }
        "EDCAS's d3d11.dll is deleted; the other 3DMigoto's d3d11.dll (EDHM's, or one EDHM left behind) is not put back since nothing in the folder uses it, it stays switched off as d3d11.dll.official"
    } else if let Ok(original) = fs::read(&official) {
        write_locked(&current, &original)?;
        let _ = fs::remove_file(&official);
        "the original d3d11.dll is back"
    } else if current.is_file() {
        fs::remove_file(&current).map_err(|e| locked_or(&current, &e))?;
        "EDCAS's d3d11.dll is deleted"
    } else {
        "no d3d11.dll to restore"
    };
    info!("Shader mods removed from {} ({removed} files; {dll})", dir.display());
    Ok(format!("Removed {removed} EDCAS file(s); {dll}"))
}

/// The files a 3DMigoto release puts in `ShaderFixes`: they run nothing unless `d3dx.ini`
/// includes them.
pub(super) const RELEASE_FIXES: &[&str] = &[
    "3dvision2sbs.hlsl",
    "3dvision2sbs.ini",
    "3dvision2sbs_sli_downscale_pass1.hlsl",
    "3dvision2sbs_sli_downscale_pass2.hlsl",
    "mouse.hlsl",
    "mouse.ini",
    "upscale.hlsl",
    "upscale.ini",
];

/// Whether something besides EDCAS still uses 3DMigoto in `dir`, checked once EDCAS's files
/// are out: an active `include`/`include_recursive` in `d3dx.ini`'s `[Include]` whose file or
/// folder exists, or a file in `ShaderFixes` that is neither the release's nor EDCAS's (another
/// mod's shader replacements, EDHM's among them).
pub(super) fn other_mod_in_use(dir: &Path) -> bool {
    let included = read_ini(&dir.join("d3dx.ini")).is_some_and(|ini| {
        let mut in_include = false;
        ini.split('\n').any(|l| {
            if l.trim_start().starts_with('[') {
                in_include = is_header(l.trim(), "Include");
                return false;
            }
            in_include
                && !is_include(l)
                && (is_assignment(l, "include", false) || is_assignment(l, "include_recursive", false))
                && l.split_once('=').is_some_and(|(_, v)| {
                    let v = v.trim();
                    !v.is_empty() && dir.join(v.replace('\\', "/")).exists()
                })
        })
    });
    included
        || fs::read_dir(dir.join(FIXES)).is_ok_and(|read| {
            read.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                !name.starts_with("edcas") && !RELEASE_FIXES.contains(&name.as_str()) && name != "desktop.ini" && name != "thumbs.db"
            })
        })
}
