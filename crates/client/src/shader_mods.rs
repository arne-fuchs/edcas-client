//! The 3DMigoto shader mods (planet ground tint and detail, clouds, ground fog, dust, canopy frost,
//! star light): EDCAS installs, updates and removes them in Elite's game folder, from Settings →
//! Game Graphics, and patches the game's own shaders that 3DMigoto exported. The values the
//! shaders read at run time are [`crate::ground_tint`]'s.
//!
//! What the mods are is in `scripts/ed-shader/README.md`. Twins in `scripts/ed-shader`, kept in
//! step by the tests in `shader_mods/tests.rs`:
//!
//! - `install.py`, the by-hand installer this module follows step by step ([`install`],
//!   [`update_shaders`]); `the_embedded_shaders_are_the_ones_install_py_installs` compares
//!   [`SKY_SHADERS`].
//! - `ground_tint.py`: [`tint`], [`detail`], [`gloss`], [`mask`] (and `sparkle_lines`) are its ports.
//!   `detail_makes_what_the_script_makes` compares [`patch`] with `testdata/ground_fake_patched.txt`
//!   (regenerate: `python3 scripts/ed-shader/ground_tint.py crates/client/testdata/ground_fake_ps.txt
//!   crates/client/testdata/ground_fake_patched.txt`); `the_detail_template_is_the_scripts` runs
//!   `ground_tint.py --template` against [`GROUND_DETAIL`].
//! - `star_light.py`: [`star_light`], [`star_light_list`] and the hash lists;
//!   `star_light_py_patches_as_the_port_does` compares the patches byte for byte.
//!
//! `crates/client/shader_mods/` holds byte-identical copies of `scripts/ed-shader`'s `edcas.ini`,
//! `*.hlsl` and `edcas_ground_detail.asm` (the exported client source has no `scripts/`); edit
//! the scripts' files and copy them over, `the_embedded_files_equal_scripts_ed_shader` fails
//! otherwise. The pieces:
//!
//! - **The runtime** is a download built by CI (`/download/edcas-client-3dmigoto-x64.zip`,
//!   checked against `/download/SHA256SUMS`): 3DMigoto 1.4.9 with EDCAS's patched
//!   `d3d11.dll`, laid out as the game folder is.
//! - **EDCAS's own files** are embedded in this binary ([`EDCAS_INI`], [`SKY_SHADERS`]) and
//!   written into `ShaderFixes`, next to `edcas_version.txt` (the client version that wrote
//!   them: a different one means an update is due). The ground detail's textures are made
//!   on the spot ([`crate::ground_detail`]).
//! - **The ground tint and detail** need the game's own ground shaders, which 3DMigoto exports when the
//!   player lands on a planet with `export_shaders=1`. [`install`] switches that on and says
//!   so; [`finish_game_shaders`] turns the export into the tinted copies (with the detail) once it is there,
//!   and the star light's copies of the sun and sky passes ([`star_light`]) as their exports turn up.
//!
//! Everything here blocks: [`start`] runs a job on a thread of its own and reports to the GUI.
//!
//! Where each part lives:
//!
//! - this file: the embedded files and hash lists, the star lens, [`status`], making the copies
//!   of the game's shaders ([`finish_game_shaders`]), the download and the background job;
//! - `shader_mods/asm_patch.rs`: the patches of the game's exported shaders (ground, star light);
//! - `shader_mods/hud.rs`: the HUD's colours, patches and state;
//! - `shader_mods/ini.rs`: edits of `d3dx.ini`;
//! - `shader_mods/install.rs`: install, update, remove and the upkeep after a client update;
//! - `shader_mods/live.rs`: the black hole's shaders, handed out and loaded while the game runs;
//! - `shader_mods/other_mods.rs`: other mods' `d3d11.dll` (EDHM, ED-UP, edloader);
//! - `shader_mods/tests.rs`: the tests, the comparisons with the twins among them.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use sha2::{Digest, Sha256};
use tracing::{info, warn};

use crate::ground_detail;

mod asm_patch;
mod hud;
mod ini;
mod install;
mod live;
mod other_mods;

pub use asm_patch::*;
pub use hud::*;
pub use ini::*;
pub use install::*;
pub use live::*;
pub use other_mods::*;

/// The client version, written next to the installed files.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The Steam launch option that makes Proton load 3DMigoto's DLLs (Windows needs nothing).
pub const STEAM_LAUNCH_OPTION: &str = r#"WINEDLLOVERRIDES="d3d11,d3dcompiler_47=n,b" %command%"#;

const ZIP_NAME: &str = "edcas-client-3dmigoto-x64.zip";
const SUMS_NAME: &str = "SHA256SUMS";
/// The Ed25519 signature of [`SUMS_NAME`], made by the deploy job with the update key.
const SIG_NAME: &str = "SHA256SUMS.sig";

/// The game folder holds this when it is Elite's.
pub(crate) const GAME_EXE: &str = "EliteDangerous64.exe";
pub(crate) const FIXES: &str = "ShaderFixes";
pub(crate) const VERSION_FILE: &str = "edcas_version.txt";
pub(crate) const PARAMS_FILE: &str = "edcas_params.txt";
pub(crate) const INI_FILE: &str = "edcas.ini";
const PARAMS_FADE: &str = "4";
const INCLUDE: &str = "ShaderFixes\\edcas.ini";

/// The game's ground shaders (game version 2026.09.03), as `scripts/ed-shader/ground_tint.py`.
pub const GROUND_SHADERS: [&str; 3] = ["8d4f6f85ad025132", "d02d950e3f3134c6", "333d2d35355b0a99"];

/// The game's deferred sun pass (game version 2026.11.09) in its two forms: open space and
/// airless ground, and over a planet with an atmosphere. Both take the sun's colour from
/// `cb2[40]` (`scripts/ed-shader/README-ELITE.md`, "The sun's colour"); [`star_light`] tints it.
pub const SUN_SHADERS: [&str; 2] = ["e569985b041c66db", "968737c608cc1c08"];

/// The game's sky pass and its two head-look variants: the sunlight the atmosphere scatters is
/// `cb1[8]` there, a constant whatever the star; [`star_light`] tints it.
pub const ATMOSPHERE_SHADERS: [&str; 3] = ["6d2780a156a2854c", "5ca67dee77091aed", "a8aa850ab55e1479"];

/// The game's forward-lit shaders that take the sun's colour from the frame constant `cb1[292]`
/// (the same value as the sun pass's `cb2[40]`; `cb1[290]` is the light's direction): the
/// planetary rings (`5884b7af`, `0f9b6dd4`, found by pixel history on a ring, 2026-11-09) and
/// the others of the ShaderCache that read it, bar the three ground shaders (they read it once
/// in the G-buffer pass and carry the ground patch; still open). Then the nine exported inside a
/// ring (2026-11-09): the ring's fog pass `bfdd0b84` (the grey haze that covered the asteroids; it
/// reads the row three times: luminance, self-dot, multiply) and the ring's asteroid materials.
/// Every cached pixel shader reading the row is here; [`star_light`] tints each read.
pub const FORWARD_SHADERS: [&str; 21] = [
    "24302478a270dafb",
    "93609b5830fdda38",
    "c24befcffa7d7554",
    "023f4f54de7335ca",
    "360eb4701dbc483e",
    "d896ae3b33b021db",
    "d6b600a2255d240a",
    "dd743c93a49c1c86",
    "38bcbc726a1bf6ee",
    "23dbadda84dbf80f",
    "3e2290ed5f59a580",
    "243105e10a48216a",
    "62d1d969a161916e",
    "bdf563332bb96285",
    "acb8d3b16051ec6d",
    "c09dfdc1f5ce032d",
    "0f0f41960b78cac2",
    "88696337780f3bf4",
    "7d3a569adbf95b56",
    "8c3b279ceff80569",
    "f1ed1ca5839d542f",
];

/// The game's shaders that take the sun from a light list instead of a constant: the cockpit
/// glass (`953f692f`, `README-ELITE.md`: a raw buffer at `t1`, 48-byte records, the colour at byte
/// 0 and the direction at byte 16, record 0 the sun; the colour load of each record is followed by
/// the direction's), and `07660c766bfff349`, a 5984-line forward shader with the same list seen
/// at a parked ship's canopy from outside (`ed_frame511315`, events 3216 and 3218).
/// [`star_light_list`] tints each colour load.
pub const LIGHT_LIST_SHADERS: [&str; 2] = ["9f53cec2b6cf7736", "07660c766bfff349"];

/// Where one of Elite's shaders takes the sun's colour from, for [`star_light_shaders`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SunSource {
    /// A constant register, every read of it tinted ([`star_light`]).
    Row(&'static str),
    /// A light list in a raw buffer slot, each record's colour load tinted ([`star_light_list`]).
    List(&'static str),
}

impl SunSource {
    pub fn patch(self, asm: &str) -> Result<String, String> {
        match self {
            SunSource::Row(source) => star_light(asm, source),
            SunSource::List(slot) => star_light_list(asm, slot),
        }
    }
}

/// Game-shader replacements of EDCAS's from before client 0.43.39 (the landing dust redraw,
/// removed 2026-11-03, `scripts/ed-shader/README.md` "Landing dust"): 3DMigoto loads a file in
/// `ShaderFixes` by the game shader's hash for as long as it exists, so installing and
/// uninstalling delete them.
const STALE_SHADERS: [&str; 2] = ["11fd8229e9918376-ps_replace.txt", "133ffe1001522288-vs.txt"];

/// `ShaderFixes/edcas.ini`, as in `scripts/ed-shader`. The copies in `crates/client/shader_mods`
/// are what gets embedded (the exported client source has no `scripts/`); a test fails
/// when they differ from `scripts/ed-shader`.
pub const EDCAS_INI: &str = include_str!("../shader_mods/edcas.ini");

/// The ground detail's assembly (`scripts/ed-shader/ground_tint.py --template`): the texture
/// declarations, then the block that goes into each ground shader, with the [`DETAIL_TEMPS`]
/// scratch names, `{src}` and `{normal}` for the registers. A copy like the others: a test fails when it differs.
pub const GROUND_DETAIL: &str = include_str!("../shader_mods/edcas_ground_detail.asm");

/// Elite's star vertex shader, which draws every star twice and bends them round a black hole in a way
/// of its own (README-ELITE.md, "Black holes"), in its two forms: for one lensing body (the owner's game and another
/// player's) and for three (`cb1[74]` to `cb1[76]`, a reporter's game at a black hole with one hole and no other
/// lens, README.md "Black holes", 2026-12-07; what makes the game pick one or the other is not known). The game makes
/// them only in a system with a black hole. Elite 4.5.0.0 moved its frame rows by one and so renamed them: the form
/// for three is `0f9066188fcc9197` since (the owner's game at HIP 63835, 2026-12-11; `2800a1f8462cc4ed` before, the
/// same but for the rows), the new name of the form for one is not known yet. [`star_lens`] tells the forms by
/// their anchor, not by the name.
pub const STAR_VS: [&str; 3] = ["ab7e8fbee0fdb6d1", "2800a1f8462cc4ed", "0f9066188fcc9197"];
/// Elite's skybox pixel shader that bends the sky round a black hole, which `[ShaderOverrideEdcasBlackHole]` replaces
/// (README-ELITE.md, "Black holes"), in its two forms like [`STAR_VS`]: one lensing body (`cb2[18]`, `cb2[21]`) and
/// three (`cb2[18]` to `cb2[20]`, `cb2[21]` to `cb2[23]`, the first the same rows; `[ShaderOverrideEdcasBlackHole3]`).
/// Made, like [`STAR_VS`], only in a system with a black hole; [`sky_lens`] says whether the player's game ever made it.
pub const SKY_LENS_PS: [&str; 2] = ["aa79b1b7c92b01ac", "9a46ec18c031f1de"];
/// The star lens spliced into [`STAR_VS`] (`scripts/ed-shader/star_lens.py` from `edcas_star_lens.hlsl`):
/// the first line says how many temporaries it takes, `{r0}` ... are its scratch registers, `{d}` the image's
/// direction and whether it is drawn, `{m}` the magnification, `r1.w` the star's magnitude. A copy like the others.
pub const STAR_LENS: &str = include_str!("../shader_mods/edcas_star_lens.asm");

/// Where the lens goes in one form of [`STAR_VS`] and Elite's registers there (its twin is `star_lens.py`'s
/// `FORMS`): the anchor, where Elite has the star's direction in `r0.xyz` and turns it into the camera's frame; the
/// registers that put the star on Elite's own path for a star no lens bends (its mirror image's fade and its lens
/// strengths, which size the star's sprite, cleared; the flag that this instance is drawn); and the star's magnitude.
struct StarForm {
    anchor: &'static str,
    clear: &'static [&'static str],
    drawn: &'static str,
    magnitude: &'static str,
    /// The form for three lensing bodies: the hole is in any of its three slots (`cb1[74]` to `cb1[76]` the
    /// positions, `cb1[77]` to `cb1[79]` the strengths; the owner's HIP 63835 B in the third, ed_frame34983), and
    /// the lens takes the strongest.
    three: bool,
}

const STAR_FORMS: [StarForm; 2] = [
    StarForm { anchor: "dp3 r2.x, cb1[64].xyzx, r0.xyzx", clear: &["r1.x", "r0.w"], drawn: "r1.y", magnitude: "r1.w", three: false },
    StarForm { anchor: "dp3 r4.x, cb1[64].xyzx, r0.xyzx", clear: &["r0.w", "r3.x", "r5.x", "r7.x"], drawn: "r2.y", magnitude: "r1.x", three: true },
];
/// The IniParams' declaration the lens's switch (`x553`) needs in [`STAR_VS`].
const STAR_LENS_T120: &str = "dcl_resource_texture1d (float,float,float,float) t120";
/// What marks EDCAS's copy of [`STAR_VS`].
pub(crate) const STAR_LENS_MARK: &str = "// EDCAS star lens";

/// Elite's star vertex shader, either form, with the stars' images of a black hole's lens (`star_lens.py --patch`,
/// its twin): the image's direction in place of Elite's (hidden behind the camera when not drawn), Elite's own
/// flags for its mirror image and its lens strengths cleared, and the magnification added to the star's magnitude
/// (-2.5 log10, so that Elite's photometry fades a demagnified image as a fainter star).
pub fn star_lens(asm: &str) -> Result<String, String> {
    if asm.contains(STAR_LENS_MARK) {
        return Err("already has the star lens".into());
    }
    let mut lines: Vec<String> = asm.lines().map(str::to_string).collect();
    let temps: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.trim().starts_with("dcl_temps ")).map(|(i, _)| i).collect();
    let anchors: Vec<(usize, &StarForm)> =
        STAR_FORMS.iter().flat_map(|f| lines.iter().enumerate().filter(move |(_, l)| l.trim() == f.anchor).map(move |(i, _)| (i, f))).collect();
    let ([t], [(a, form)]) = (temps.as_slice(), anchors.as_slice()) else {
        return Err("not the star vertex shader EDCAS knows (dcl_temps or the anchor)".into());
    };
    let n: u32 = lines[*t].trim()["dcl_temps ".len()..].trim().parse().map_err(|_| "bad dcl_temps".to_string())?;
    let mut block = STAR_LENS.lines();
    let head = block.next().unwrap_or_default();
    let k: u32 = head.split("temps ").nth(1).and_then(|s| s.split(';').next()).and_then(|s| s.trim().parse().ok()).ok_or("bad star lens template")?;
    let (d, m, h) = (format!("r{}", n + k), format!("r{}", n + k + 1), format!("r{n}"));
    // Only while the body Elite bends the stars round is a black hole (x553 = 1): round a neutron star Elite's
    // constant is not r_s / r, and Elite's own code stays.
    let mut out = vec![
        head.to_string(),
        format!("ld_indexable(texture1d)(float,float,float,float) {h}.x, l(553, 0, 0, 0), t120.xyzw"),
        format!("ge {h}.x, {h}.x, l(0.500000)"),
        format!("if_nz {h}.x"),
    ];
    // The strongest of the three slots into two registers of its own, which the block then reads for the first's rows.
    let (p, s) = (format!("r{}", n + k + 2), format!("r{}", n + k + 3));
    if form.three {
        out.extend([format!("mov {p}.xyzw, cb1[74].xyzw"), format!("mov {s}.xyzw, cb1[77].xyzw")]);
        for i in 1..3 {
            out.extend([
                format!("lt {h}.x, {s}.x, cb1[{}].x", 77 + i),
                format!("movc {p}.xyzw, {h}.xxxx, cb1[{}].xyzw, {p}.xyzw", 74 + i),
                format!("movc {s}.xyzw, {h}.xxxx, cb1[{}].xyzw, {s}.xyzw", 77 + i),
            ]);
        }
    }
    for line in block {
        // the magnitude first, while the block's own registers are still {r0} ... (r1.w is not in r11.w then)
        let mut l = line.replace("r1.w", form.magnitude).replace("{d}", &d).replace("{m}", &m);
        if form.three {
            l = l.replace("cb1[74]", &p).replace("cb1[77]", &s);
        }
        for i in (0..k).rev() {
            l = l.replace(&format!("{{r{i}}}"), &format!("r{}", n + i));
        }
        out.push(l);
    }
    out.extend([
        "// EDCAS star lens: the image in place of Elite's, hidden behind the camera when not drawn".to_string(),
        format!("mad {h}.xyz, -cb1[278].xyzx, l(10.000000, 10.000000, 10.000000, 0.000000), cb1[274].xyzx"),
        format!("movc r0.xyz, {d}.wwww, {d}.xyzx, {h}.xyzx"),
        format!("mov {}, {d}.w", form.drawn),
    ]);
    out.extend(form.clear.iter().map(|r| format!("mov {r}, l(0)")));
    out.extend([format!("log {h}.w, {m}.x"), format!("mad {0}, {h}.w, l(-0.752575), {0}", form.magnitude), "endif".to_string()]);
    let a = *a;
    lines.splice(a..a, out);
    lines[*t] = format!("dcl_temps {}", n + k + if form.three { 4 } else { 2 });
    if !lines.iter().any(|l| l.trim() == STAR_LENS_T120) {
        if let Some(last) = lines.iter().rposition(|l| l.trim().starts_with("dcl_constantbuffer")) {
            lines.insert(last + 1, STAR_LENS_T120.to_string());
        }
    }
    Ok(lines.join("\n") + "\n")
}

/// Elite's pixel shader of the sky's stars (README-ELITE.md, "Black holes"). On a planet the stars are drawn after
/// EDCAS's clouds and dust are laid over the picture, so those could not dim a star: in a dust storm every star
/// stood as sharp as in space (four raters of four, 2026-12-27). A sun's disc is drawn before them and is dimmed
/// already (`hr_frame27078`: event 3913 before the composite).
pub const SKY_STARS_PS: &str = "8697e3cc4cc6991c";
/// What marks EDCAS's copy of [`SKY_STARS_PS`].
pub(crate) const STAR_VEIL_MARK: &str = "// EDCAS star veil";
/// Where the star's light is written in [`SKY_STARS_PS`]: the veil goes right before it.
const STAR_VEIL_ANCHOR: &str = "mul o0.xyz, r0.xyzx, cb1[90].yyyy";
/// The slot `[ShaderOverrideEdcasSkyStars]` binds the frame's cloud and dust picture to (unbound it reads 0: no veil).
const STAR_VEIL_SLOT: &str = "t110";

/// Elite's star pixel shader with the star veil (`star_veil.py --patch`, its twin): the star's light times what
/// EDCAS's clouds, fog and dust let through at its pixel, 1 less the opacity of the half-size picture they were
/// drawn into this frame (`ResourceEdcasCloudHalf`, the texel under the pixel). The pixel's place is one more
/// input, in the register after the last, where Elite's vertex shaders put `SV_Position`.
pub fn star_veil(asm: &str) -> Result<String, String> {
    if asm.contains(STAR_VEIL_MARK) {
        return Err("already has the star veil".into());
    }
    let mut lines: Vec<String> = asm.lines().map(str::to_string).collect();
    let find = |lines: &[String], f: &dyn Fn(&str) -> bool| -> Vec<usize> { lines.iter().enumerate().filter(|(_, l)| f(l.trim())).map(|(i, _)| i).collect() };
    let temps = find(&lines, &|l| l.starts_with("dcl_temps "));
    let anchors = find(&lines, &|l| l == STAR_VEIL_ANCHOR);
    let inputs = find(&lines, &|l| l.starts_with("dcl_input_ps"));
    let resources = find(&lines, &|l| l.starts_with("dcl_resource_"));
    let ([t], [a], Some(&last_input), Some(&last_resource)) = (temps.as_slice(), anchors.as_slice(), inputs.last(), resources.last()) else {
        return Err("not the star pixel shader EDCAS knows (dcl_temps, the inputs or the anchor)".into());
    };
    if inputs.iter().any(|&i| lines[i].contains(", position")) || lines.iter().any(|l| l.contains(&format!(" {STAR_VEIL_SLOT}"))) {
        return Err("the star pixel shader takes the pixel's place or the veil's slot already".into());
    }
    let n: u32 = lines[*t].trim()["dcl_temps ".len()..].trim().parse().map_err(|_| "bad dcl_temps".to_string())?;
    let registers: Vec<u32> = inputs.iter().filter_map(|&i| lines[i].split(" v").nth(1)?.split('.').next()?.parse().ok()).collect();
    let v = registers.iter().max().ok_or("no input register")? + 1;
    let r = format!("r{n}");
    let block = [
        format!("{STAR_VEIL_MARK}: what EDCAS's clouds and dust let through at the star's pixel"),
        format!("mul {r}.xy, v{v}.xyxx, l(0.500000, 0.500000, 0.000000, 0.000000)"),
        format!("ftoi {r}.xy, {r}.xyxx"),
        format!("mov {r}.zw, l(0,0,0,0)"),
        format!("ld_indexable(texture2d)(float,float,float,float) {r}.x, {r}.xyzw, {STAR_VEIL_SLOT}.wxyz"),
        format!("add_sat {r}.x, -{r}.x, l(1.000000)"),
        format!("mul r0.xyz, r0.xyzx, {r}.xxxx"),
    ];
    // From the bottom up, so the places above stay right.
    lines.splice(*a..*a, block);
    lines[*t] = format!("dcl_temps {}", n + 1);
    lines.insert(last_input + 1, format!("dcl_input_ps_siv linear noperspective v{v}.xy, position"));
    lines.insert(last_resource + 1, format!("dcl_resource_texture2d (float,float,float,float) {STAR_VEIL_SLOT}"));
    Ok(lines.join("\n") + "\n")
}

fn star_veil_path(dir: &Path) -> PathBuf {
    dir.join(FIXES).join(format!("{SKY_STARS_PS}-ps.txt"))
}

/// Whether EDCAS's copy of [`SKY_STARS_PS`], the star veil, is in `ShaderFixes`.
pub fn star_veil_installed(dir: &Path) -> bool {
    fs::read_to_string(star_veil_path(dir)).is_ok_and(|t| t.contains(STAR_VEIL_MARK))
}

/// Writes the star veil's copy of [`SKY_STARS_PS`] from its export, anew whenever the export gives another text.
/// Whether nothing is left to wait for: the copy is there, or it cannot be made (a file of that name that is not
/// EDCAS's, another mod's, is left alone; a text EDCAS does not know stays Elite's).
fn make_star_veil(dir: &Path) -> bool {
    let out = star_veil_path(dir);
    let export = exported_path(dir, SKY_STARS_PS);
    if out.is_file() && !star_veil_installed(dir) {
        warn!("Shader mods: {} is another mod's: the stars stay undimmed behind EDCAS's dust", out.display());
        return true;
    }
    if !export.is_file() {
        return out.is_file();
    }
    let text = match fs::read_to_string(&export).map_err(|e| io_error("read", &export, &e)).and_then(|asm| star_veil(&asm)) {
        Ok(text) => text,
        Err(e) => {
            warn!("Shader mods: the copy of the game's star shader {SKY_STARS_PS} failed: {e}");
            return true;
        }
    };
    if fs::read_to_string(&out).is_ok_and(|now| now == text) {
        return true;
    }
    let tmp = out.with_extension("txt.tmp");
    if let Err(e) = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, &out)) {
        warn!("Shader mods: {}", io_error("write", &out, &e));
    }
    true
}

/// How the copy of [`STAR_VS`] stands after [`finish_game_shaders`]. Its export is never waited for there: the game
/// makes the shader only near a black hole, where [`black_hole_lens`] makes the copy while the game runs.
#[derive(Clone, Debug, PartialEq)]
pub enum StarLens {
    Done,
    /// No export of the shader and no copy yet: Elite's own bending of the stars stays.
    NoExport,
    Failed(String),
}

fn star_copy_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join(FIXES).join(format!("{hash}-vs.txt"))
}

/// Writes the star lens's copy of one form of [`STAR_VS`] from its export: anew whenever the export is there and gives
/// another text. In one step, as the game's 3DMigoto may be about to read it.
fn make_star_copy(dir: &Path, hash: &str) -> StarLens {
    let out = star_copy_path(dir, hash);
    let export = dir.join("ShaderCache").join(format!("{hash}-vs.txt"));
    if !export.is_file() {
        return if out.is_file() { StarLens::Done } else { StarLens::NoExport };
    }
    let text = match fs::read_to_string(&export).map_err(|e| io_error("read", &export, &e)).and_then(|asm| star_lens(&asm)) {
        Ok(text) => text,
        Err(e) => return StarLens::Failed(format!("{hash}-vs.txt: {e}")),
    };
    if fs::read_to_string(&out).is_ok_and(|now| now == text) {
        return StarLens::Done;
    }
    let tmp = out.with_extension("txt.tmp");
    match fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, &out)) {
        Ok(()) => StarLens::Done,
        Err(e) => StarLens::Failed(io_error("write", &out, &e)),
    }
}

/// [`make_star_copy`] for every form. Done when one form has its copy (the game draws a hole with one of them).
fn make_star_lens(dir: &Path) -> StarLens {
    STAR_VS.iter().map(|hash| make_star_copy(dir, hash)).fold(StarLens::NoExport, |result, this| match (result, this) {
        (StarLens::Failed(e), _) | (_, StarLens::Failed(e)) => StarLens::Failed(e),
        (StarLens::Done, _) | (_, StarLens::Done) => StarLens::Done,
        _ => StarLens::NoExport,
    })
}

/// Whether EDCAS's copy of one form of [`STAR_VS`] is in `ShaderFixes`.
fn has_star_copy(dir: &Path, hash: &str) -> bool {
    fs::read_to_string(star_copy_path(dir, hash)).is_ok_and(|t| t.contains(STAR_LENS_MARK))
}

/// Whether EDCAS's copy of a form of [`STAR_VS`], the star lens, is in `ShaderFixes`.
pub fn star_lens_installed(dir: &Path) -> bool {
    STAR_VS.iter().any(|hash| has_star_copy(dir, hash))
}

/// The game folders whose commander is in a system with a black hole (the params writer's last word,
/// [`black_hole_lens`]), with the time the writer first saw the hole: one per folder, so that tests of their own
/// folders do not meet.
static BLACK_HOLE_DIRS: std::sync::Mutex<Vec<(PathBuf, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());

/// The star shader's copy could not be made from the game's export (the folder and why): said once, not tried again
/// four times a second.
static STAR_COPY_FAILED: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

fn star_copy_failed(dir: &Path) -> Option<String> {
    STAR_COPY_FAILED.lock().unwrap_or_else(|p| p.into_inner()).iter().find(|(d, _)| d == dir).map(|(_, why)| why.clone())
}

/// What the game showed of [`SKY_LENS_PS`] (`ShaderFixes/edcas_sky_lens.txt`, kept as the export may be deleted).
pub const SKY_LENS_FILE: &str = "edcas_sky_lens.txt";

/// Whether this game makes the sky shader EDCAS's lens replaces. A report of 2026-12-02 (client 0.43.318) had a
/// game session that arrived at a black hole with 3DMigoto's log on and created neither [`SKY_LENS_PS`] nor
/// [`STAR_VS`] (README.md "Black holes", 2026-12-07): without it `[ShaderOverrideEdcasBlackHole]` never runs, and
/// nothing told the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkyLens {
    /// No game session at a black hole has shown it yet.
    Unknown,
    Made,
    /// A game session made the star shader, which belongs to the same scene, but not this one.
    NotMade,
}

/// The form of [`SKY_LENS_PS`] the game exported, if any.
fn sky_lens_exported(dir: &Path) -> Option<&'static str> {
    SKY_LENS_PS.into_iter().find(|hash| dir.join("ShaderCache").join(format!("{hash}-ps.txt")).is_file())
}

pub fn sky_lens(dir: &Path) -> SkyLens {
    if sky_lens_exported(dir).is_some() {
        return SkyLens::Made;
    }
    match fs::read_to_string(dir.join(FIXES).join(SKY_LENS_FILE)) {
        Ok(t) if t.starts_with("made") => SkyLens::Made,
        Ok(t) if t.starts_with("not made") => SkyLens::NotMade,
        _ => SkyLens::Unknown,
    }
}

/// How long the game may draw a black hole's stars before its sky shader counts as not made.
const SKY_LENS_PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);

/// Judges from the DLL's `report`, at a black hole for the time `here`: the game made [`SKY_LENS_PS`], or it made the
/// star shader and after [`SKY_LENS_PATIENCE`] still not this one. Neither: no word yet. Written to [`SKY_LENS_FILE`].
fn judge_sky_lens(dir: &Path, report: &[(String, Live)], here: std::time::Duration) {
    let path = dir.join(FIXES).join(SKY_LENS_FILE);
    let said = fs::read_to_string(&path).unwrap_or_default();
    if said.starts_with("made:") {
        return;
    }
    let drawn = |hashes: &[&'static str]| hashes.iter().copied().find(|h| live_state(report, h) != Live::Watched);
    let made = sky_lens_exported(dir).or_else(|| drawn(&SKY_LENS_PS));
    let verdict = match made {
        Some(_) => "made",
        None if here >= SKY_LENS_PATIENCE && drawn(&STAR_VS).is_some() => "not made",
        None => return,
    };
    if said.starts_with(&format!("{verdict}:")) {
        return;
    }
    let hashes = made.map_or_else(|| SKY_LENS_PS.join(" or "), str::to_string);
    let text = format!("{verdict}: {hashes}, the game's sky shader at a black hole that edcas.ini replaces ({})\n", chrono::Utc::now().format("%Y-%m-%d %H:%M UTC"));
    match fs::write(&path, text) {
        Ok(()) if verdict == "made" => info!("Shader mods: the game made its black hole sky shader {hashes}: EDCAS's lens can replace it"),
        Ok(()) => warn!("Shader mods: the game made its black hole star shader but not its sky shader {hashes}: EDCAS's lens can not show on this game"),
        Err(e) => warn!("Shader mods: could not write {}: {e}", path.display()),
    }
}

/// What the params writer sends for EDCAS's lens ([`black_hole_lens`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LensSwitch {
    /// The switch of the lens (`x553`).
    pub on: bool,
    /// The forms of [`STAR_VS`] the DLL is to load from `ShaderFixes` into the running game (the line `load_shaders`).
    pub load: LoadStars,
}

/// One flag for each of [`STAR_VS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoadStars([bool; STAR_VS.len()]);

impl LoadStars {
    pub const NONE: LoadStars = LoadStars([false; STAR_VS.len()]);

    /// The params file's line for it; none while there is nothing to load.
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        let hashes: Vec<&str> = STAR_VS.iter().zip(self.0).filter(|(_, load)| *load).map(|(h, _)| *h).collect();
        if hashes.is_empty() { vec![] } else { vec![("load_shaders", hashes.join(" "))] }
    }
}

/// The switch of EDCAS's lens for the params writer, four times a second: `hole` (the body Elite bends the light round
/// is a black hole) and the star lens's copy running in the game. With Elite's own star shader the stars would stand
/// where Elite's small dark disc wants them, inside the larger physical shadow: so the sky's lens waits for it.
///
/// Brings the copy in: when the DLL's report says that the game made the star shader ([`Live::Made`]), the copy is made
/// from the export and the DLL told to load it. With a DLL from before it has no report: the copy then counts as
/// running when it is there, as that DLL loads it only at a game start ([`lens_copy`] tells the player to update).
pub fn black_hole_lens(dir: &Path, hole: bool) -> LensSwitch {
    let here = {
        let mut dirs = BLACK_HOLE_DIRS.lock().unwrap_or_else(|p| p.into_inner());
        if !hole {
            dirs.retain(|(d, _)| d != dir);
            return LensSwitch::default();
        }
        match dirs.iter().find(|(d, _)| d == dir) {
            Some((_, since)) => since.elapsed(),
            None => {
                dirs.push((dir.to_path_buf(), std::time::Instant::now()));
                std::time::Duration::ZERO
            }
        }
    };
    let report = live_report(dir);
    judge_sky_lens(dir, &report, here);
    let mut load = LoadStars::NONE;
    let mut elites_own = false;
    for (i, hash) in STAR_VS.into_iter().enumerate() {
        match live_state(&report, hash) {
            Live::Watched | Live::Replaced => {}
            Live::Loaded => load.0[i] = true,
            Live::Made | Live::Failed(_) => {
                elites_own = true;
                load.0[i] = has_star_copy(dir, hash) || bring_star_copy(dir, hash);
            }
        }
    }
    LensSwitch { on: !elites_own && star_lens_installed(dir), load }
}

/// Makes the copy of one form of [`STAR_VS`] while the game runs. Whether it is there; false too while another job
/// works in the game folder (the next call tries again).
fn bring_star_copy(dir: &Path, hash: &str) -> bool {
    if star_copy_failed(dir).is_some() {
        return false;
    }
    // The tests share the one lock and run side by side: there the call waits for it, so a test does not see
    // "another job works" by chance.
    #[cfg(test)]
    let _guard = JOB_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    #[cfg(not(test))]
    let Ok(_guard) = JOB_LOCK.try_lock() else { return false };
    match make_star_copy(dir, hash) {
        StarLens::Done => {
            info!("Shader mods: the game made its black hole star shader {hash}: EDCAS's copy is made, the running game loads it");
            crate::activity::note("Game shader copies", Ok("EDCAS's copy of the game's black hole star shader is made. The running game loads it, no restart."));
            true
        }
        StarLens::NoExport => false,
        StarLens::Failed(why) => {
            warn!("Shader mods: the copy of the game's black hole star shader failed: {why}");
            crate::activity::note("Game shader copies", Err(&format!("EDCAS could not make its copy of the game's black hole star shader: {why}")));
            STAR_COPY_FAILED.lock().unwrap_or_else(|p| p.into_inner()).push((dir.to_path_buf(), why));
            false
        }
    }
}

/// How the star lens's copy and the sky shader's check stand in `dir` (a game folder with the shader mods), for the
/// black hole status line.
pub fn lens_copy(dir: &Path) -> crate::black_hole::LensCopy {
    use crate::black_hole::LensCopy;
    let installed = star_lens_installed(dir);
    if brings_in_shaders(dir) {
        let report = live_report(dir);
        let states = STAR_VS.map(|hash| live_state(&report, hash));
        if star_copy_failed(dir).is_some() || states.iter().any(|s| matches!(s, Live::Failed(_))) {
            return LensCopy::Failed;
        }
        if states.contains(&Live::Made) {
            return LensCopy::Loading;
        }
        if !installed {
            return LensCopy::Waiting;
        }
    } else if !installed {
        return LensCopy::OldDll;
    }
    match sky_lens(dir) {
        SkyLens::Made => LensCopy::Ready,
        SkyLens::Unknown => LensCopy::Unconfirmed,
        SkyLens::NotMade => LensCopy::SkyNotMade,
    }
}

/// Why the star shader's copy does not run, for the diagnostics; empty when nothing failed.
pub fn star_lens_failure(dir: &Path) -> String {
    let report = live_report(dir);
    let said = STAR_VS.iter().filter_map(|h| match live_state(&report, h) {
        Live::Failed(why) => Some(format!("{h}: {why}")),
        _ => None,
    });
    star_copy_failed(dir).into_iter().chain(said).collect::<Vec<_>>().join("; ")
}

/// Whether an export of a form of [`STAR_VS`] waits to become the star lens's copy.
fn star_lens_pending(dir: &Path) -> bool {
    STAR_VS.iter().any(|hash| !star_copy_path(dir, hash).is_file() && dir.join("ShaderCache").join(format!("{hash}-vs.txt")).is_file())
}

/// Scratch registers the detail block uses, by their names in the template, in register order
/// (`ground_tint.py` `DETAIL_TEMPS`; `{m}` holds the snow's mask, `{n}` to `{z}` are the hex-tiling's and the
/// parallax's, `{x}` the surface's: the occlusion's and the roughness's factors for the gloss, `{y}` and `{l}` the
/// relief shadows').
const DETAIL_NAMES: &str = "abcdefghijkqmnoprstuvwzxylA";
const DETAIL_TEMPS: u32 = DETAIL_NAMES.len() as u32;

/// The size of the ground textures' colour and relief layers and of the stones (pixels):
/// 1024 each makes 46 MB (see `ground_detail`). Tests use small ones: the real ones take
/// minutes to make in a debug build.
const TEXTURE_SIZE: usize = if cfg!(test) { 32 } else { 1024 };
/// The snow's height map (pixels a side: 2048 is 4 m at 2 mm a texel, 17 MB in two files).
const SNOW_TEXTURE_SIZE: usize = if cfg!(test) { 64 } else { ground_detail::SNOW_SIZE };

/// The ground textures before the ground types (one colour, one relief, one stones' texture) and the snow crust's mask (0.43.52: the snow
/// has a height map of its own).
const OLD_TEXTURES: [&str; 4] = ["edcas_ground_detail.dds", "edcas_ground_relief.dds", "edcas_ground_pebbles.dds", "edcas_ground_crust.dds"];

/// Every shader `edcas.ini` runs or they include, as `SKY_SHADERS` in `install.py` (a test
/// checks they are the same list).
pub const SKY_SHADERS: [(&str, &str); 65] = [
    ("edcas_noise.hlsl", include_str!("../shader_mods/edcas_noise.hlsl")),
    ("edcas_clouds.hlsl", include_str!("../shader_mods/edcas_clouds.hlsl")),
    ("edcas_clouds_final.hlsl", include_str!("../shader_mods/edcas_clouds_final.hlsl")),
    ("edcas_clouds_composite.hlsl", include_str!("../shader_mods/edcas_clouds_composite.hlsl")),
    ("edcas_fog.hlsl", include_str!("../shader_mods/edcas_fog.hlsl")),
    ("edcas_dust.hlsl", include_str!("../shader_mods/edcas_dust.hlsl")),
    ("edcas_ground_grid.hlsl", include_str!("../shader_mods/edcas_ground_grid.hlsl")),
    ("edcas_cloud_shade.hlsl", include_str!("../shader_mods/edcas_cloud_shade.hlsl")),
    ("edcas_ground_ref.hlsl", include_str!("../shader_mods/edcas_ground_ref.hlsl")),
    ("edcas_sun_ref.hlsl", include_str!("../shader_mods/edcas_sun_ref.hlsl")),
    ("edcas_memory.hlsl", include_str!("../shader_mods/edcas_memory.hlsl")),
    ("edcas_air_way.hlsl", include_str!("../shader_mods/edcas_air_way.hlsl")),
    ("edcas_canopy_contact.hlsl", include_str!("../shader_mods/edcas_canopy_contact.hlsl")),
    ("edcas_canopy_frost.hlsl", include_str!("../shader_mods/edcas_canopy_frost.hlsl")),
    ("edcas_canopy_ice.hlsl", include_str!("../shader_mods/edcas_canopy_ice.hlsl")),
    ("edcas_lights.hlsl", include_str!("../shader_mods/edcas_lights.hlsl")),
    ("edcas_aurora.hlsl", include_str!("../shader_mods/edcas_aurora.hlsl")),
    ("edcas_lamps.hlsl", include_str!("../shader_mods/edcas_lamps.hlsl")),
    ("edcas_cockpit_light.hlsl", include_str!("../shader_mods/edcas_cockpit_light.hlsl")),
    ("edcas_fullscreen_vs.hlsl", include_str!("../shader_mods/edcas_fullscreen_vs.hlsl")),
    ("edcas_sky_vs.hlsl", include_str!("../shader_mods/edcas_sky_vs.hlsl")),
    ("edcas_black_hole.hlsl", include_str!("../shader_mods/edcas_black_hole.hlsl")),
    ("edcas_lens.hlsl", include_str!("../shader_mods/edcas_lens.hlsl")),
    ("edcas_copy.hlsl", include_str!("../shader_mods/edcas_copy.hlsl")),
    ("edcas_debug_overlay.hlsl", include_str!("../shader_mods/edcas_debug_overlay.hlsl")),
    ("edcas_info_panel.hlsl", include_str!("../shader_mods/edcas_info_panel.hlsl")),
    ("edcas_cuppy.hlsl", include_str!("../shader_mods/edcas_cuppy.hlsl")),
    ("edcas_cuppy_anchor.hlsl", include_str!("../shader_mods/edcas_cuppy_anchor.hlsl")),
    ("edcas_post.hlsl", include_str!("../shader_mods/edcas_post.hlsl")),
    ("edcas_post_colour.hlsl", include_str!("../shader_mods/edcas_post_colour.hlsl")),
    ("edcas_post_blur.hlsl", include_str!("../shader_mods/edcas_post_blur.hlsl")),
    ("edcas_post_blur_v.hlsl", include_str!("../shader_mods/edcas_post_blur_v.hlsl")),
    ("edcas_post_lens.hlsl", include_str!("../shader_mods/edcas_post_lens.hlsl")),
    ("edcas_post_deband.hlsl", include_str!("../shader_mods/edcas_post_deband.hlsl")),
    ("edcas_smaa.hlsl", include_str!("../shader_mods/edcas_smaa.hlsl")),
    ("edcas_smaa_ref.hlsl", include_str!("../shader_mods/edcas_smaa_ref.hlsl")),
    ("edcas_post_smaa_edges.hlsl", include_str!("../shader_mods/edcas_post_smaa_edges.hlsl")),
    ("edcas_post_smaa_weights.hlsl", include_str!("../shader_mods/edcas_post_smaa_weights.hlsl")),
    ("edcas_post_smaa_blend.hlsl", include_str!("../shader_mods/edcas_post_smaa_blend.hlsl")),
    ("edcas_post_sharpen.hlsl", include_str!("../shader_mods/edcas_post_sharpen.hlsl")),
    ("edcas_downscale.hlsl", include_str!("../shader_mods/edcas_downscale.hlsl")),
    ("edcas_post_lenslight.hlsl", include_str!("../shader_mods/edcas_post_lenslight.hlsl")),
    ("edcas_fullscreen_uv_vs.hlsl", include_str!("../shader_mods/edcas_fullscreen_uv_vs.hlsl")),
    ("edcas_post_clarity.hlsl", include_str!("../shader_mods/edcas_post_clarity.hlsl")),
    ("edcas_post_clarity_down.hlsl", include_str!("../shader_mods/edcas_post_clarity_down.hlsl")),
    ("edcas_post_clarity_h.hlsl", include_str!("../shader_mods/edcas_post_clarity_h.hlsl")),
    ("edcas_post_clarity_v.hlsl", include_str!("../shader_mods/edcas_post_clarity_v.hlsl")),
    ("edcas_post_dirtlight.hlsl", include_str!("../shader_mods/edcas_post_dirtlight.hlsl")),
    ("edcas_post_dirtblur_h.hlsl", include_str!("../shader_mods/edcas_post_dirtblur_h.hlsl")),
    ("edcas_post_dirtblur_v.hlsl", include_str!("../shader_mods/edcas_post_dirtblur_v.hlsl")),
    ("edcas_star_mask.hlsl", include_str!("../shader_mods/edcas_star_mask.hlsl")),
    ("edcas_disc_over.hlsl", include_str!("../shader_mods/edcas_disc_over.hlsl")),
    ("edcas_post_starlight.hlsl", include_str!("../shader_mods/edcas_post_starlight.hlsl")),
    ("edcas_post_flaregrid.hlsl", include_str!("../shader_mods/edcas_post_flaregrid.hlsl")),
    ("edcas_post_flaresum.hlsl", include_str!("../shader_mods/edcas_post_flaresum.hlsl")),
    ("edcas_taa.hlsl", include_str!("../shader_mods/edcas_taa.hlsl")),
    ("edcas_taa_move.hlsl", include_str!("../shader_mods/edcas_taa_move.hlsl")),
    ("edcas_taa_sharp.hlsl", include_str!("../shader_mods/edcas_taa_sharp.hlsl")),
    ("edcas_taa_ship_vs.hlsl", include_str!("../shader_mods/edcas_taa_ship_vs.hlsl")),
    ("edcas_taa_ship.hlsl", include_str!("../shader_mods/edcas_taa_ship.hlsl")),
    ("edcas_taa_way.hlsl", include_str!("../shader_mods/edcas_taa_way.hlsl")),
    ("edcas_taa_hull.hlsl", include_str!("../shader_mods/edcas_taa_hull.hlsl")),
    ("edcas_taa_planet.hlsl", include_str!("../shader_mods/edcas_taa_planet.hlsl")),
    ("edcas_taa_cloud.hlsl", include_str!("../shader_mods/edcas_taa_cloud.hlsl")),
    ("edcas_taa_lines.hlsl", include_str!("../shader_mods/edcas_taa_lines.hlsl")),
];

/// SMAA's lookup textures for the post effects' anti-aliasing (`scripts/ed-shader/smaa_textures.py`, from SMAA's
/// repository, MIT), as `SMAA_TEXTURES` in `install.py`; `edcas.ini` loads them.
pub const SMAA_TEXTURES: [(&str, &[u8]); 2] = [
    ("edcas_smaa_area.dds", include_bytes!("../shader_mods/edcas_smaa_area.dds")),
    ("edcas_smaa_search.dds", include_bytes!("../shader_mods/edcas_smaa_search.dds")),
];

/// The compiled form of every shader `edcas.ini` runs, as EDCAS's 3DMigoto keeps it itself (`cache_custom_shaders`
/// in [`setup_ini`]; made by `scripts/ed-shader/shadercache.py`): written beside the shaders, so the game start
/// after an install or update compiles nothing. The cloud pass alone took 87 s there (the owner, 2026-12-02).
/// 3DMigoto loads one only when its key is that of the text beside it ([`cache_key`]), so a wrong one costs a
/// compile and nothing else; a test holds each to the embedded text.
pub const SHADER_CACHES: [(&str, &[u8]); 51] = [
    ("edcas_black_hole.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_black_hole.ps_5_0.8000.cache")),
    ("edcas_canopy_contact.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_canopy_contact.ps_5_0.8000.cache")),
    ("edcas_canopy_frost.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_canopy_frost.ps_5_0.8000.cache")),
    ("edcas_canopy_ice.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_canopy_ice.ps_5_0.8000.cache")),
    ("edcas_cloud_shade.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_cloud_shade.ps_5_0.8000.cache")),
    ("edcas_clouds_composite.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_clouds_composite.ps_5_0.8000.cache")),
    ("edcas_clouds_final.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_clouds_final.ps_5_0.8000.cache")),
    ("edcas_cockpit_light.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_cockpit_light.ps_5_0.8000.cache")),
    ("edcas_copy.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_copy.ps_5_0.8000.cache")),
    ("edcas_debug_overlay.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_debug_overlay.ps_5_0.8000.cache")),
    ("edcas_downscale.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_downscale.ps_5_0.8000.cache")),
    ("edcas_fullscreen_uv_vs.vs_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_fullscreen_uv_vs.vs_5_0.8000.cache")),
    ("edcas_fullscreen_vs.vs_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_fullscreen_vs.vs_5_0.8000.cache")),
    ("edcas_ground_grid.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_ground_grid.ps_5_0.8000.cache")),
    ("edcas_ground_ref.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_ground_ref.ps_5_0.8000.cache")),
    ("edcas_cuppy.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_cuppy.ps_5_0.8000.cache")),
    ("edcas_cuppy_anchor.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_cuppy_anchor.ps_5_0.8000.cache")),
    ("edcas_info_panel.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_info_panel.ps_5_0.8000.cache")),
    ("edcas_post_blur.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_blur.ps_5_0.8000.cache")),
    ("edcas_post_blur_v.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_blur_v.ps_5_0.8000.cache")),
    ("edcas_post_clarity_down.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_clarity_down.ps_5_0.8000.cache")),
    ("edcas_post_clarity_h.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_clarity_h.ps_5_0.8000.cache")),
    ("edcas_post_clarity_v.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_clarity_v.ps_5_0.8000.cache")),
    ("edcas_post_colour.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_colour.ps_5_0.8000.cache")),
    ("edcas_post_deband.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_deband.ps_5_0.8000.cache")),
    ("edcas_post_dirtblur_h.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_dirtblur_h.ps_5_0.8000.cache")),
    ("edcas_post_dirtblur_v.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_dirtblur_v.ps_5_0.8000.cache")),
    ("edcas_post_dirtlight.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_dirtlight.ps_5_0.8000.cache")),
    ("edcas_post_flaregrid.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_flaregrid.ps_5_0.8000.cache")),
    ("edcas_post_flaresum.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_flaresum.ps_5_0.8000.cache")),
    ("edcas_post_lens.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_lens.ps_5_0.8000.cache")),
    ("edcas_post_lenslight.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_lenslight.ps_5_0.8000.cache")),
    ("edcas_post_sharpen.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_sharpen.ps_5_0.8000.cache")),
    ("edcas_post_smaa_blend.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_smaa_blend.ps_5_0.8000.cache")),
    ("edcas_post_smaa_edges.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_smaa_edges.ps_5_0.8000.cache")),
    ("edcas_post_smaa_weights.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_smaa_weights.ps_5_0.8000.cache")),
    ("edcas_post_starlight.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_post_starlight.ps_5_0.8000.cache")),
    ("edcas_sky_vs.vs_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_sky_vs.vs_5_0.8000.cache")),
    ("edcas_star_mask.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_star_mask.ps_5_0.8000.cache")),
    ("edcas_disc_over.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_disc_over.ps_5_0.8000.cache")),
    ("edcas_air_way.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_air_way.ps_5_0.8000.cache")),
    ("edcas_sun_ref.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_sun_ref.ps_5_0.8000.cache")),
    ("edcas_taa.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa.ps_5_0.8000.cache")),
    ("edcas_taa_move.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_move.ps_5_0.8000.cache")),
    ("edcas_taa_sharp.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_sharp.ps_5_0.8000.cache")),
    ("edcas_taa_ship.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_ship.ps_5_0.8000.cache")),
    ("edcas_taa_ship_vs.vs_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_ship_vs.vs_5_0.8000.cache")),
    ("edcas_taa_way.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_way.ps_5_0.8000.cache")),
    ("edcas_taa_hull.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_hull.ps_5_0.8000.cache")),
    ("edcas_taa_planet.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_planet.ps_5_0.8000.cache")),
    ("edcas_taa_lines.ps_5_0.8000.cache", include_bytes!("../shader_mods/cache/edcas_taa_lines.ps_5_0.8000.cache")),
];

/// The key EDCAS's 3DMigoto gives the compile of `name` (`CustomShaderCacheKey` in `ShaderCache.cpp` of
/// `params-file.patch`): FNV-1a over the shader model, the compile flags and, for the shader and every file it
/// includes at any depth, the length, the bytes and the names it includes. `None` when a file is not in `files`.
pub fn cache_key(name: &str, model: &str, flags: u32, files: &[(&str, &str)]) -> Option<u64> {
    fn hash(h: &mut u64, data: &[u8]) {
        for b in data {
            *h = (*h ^ *b as u64).wrapping_mul(0x100000001b3);
        }
    }
    fn source(h: &mut u64, name: &str, files: &[(&str, &str)], seen: &mut Vec<String>) -> Option<()> {
        if seen.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            return Some(());
        }
        seen.push(name.to_string());
        let text = files.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))?.1;
        hash(h, &(text.len() as u64).to_le_bytes());
        hash(h, text.as_bytes());
        for line in text.split('\n') {
            let Some(rest) = line.trim_start_matches([' ', '\t']).strip_prefix('#') else { continue };
            let Some(rest) = rest.trim_start_matches([' ', '\t']).strip_prefix("include") else { continue };
            let rest = rest.trim_start_matches([' ', '\t']);
            let close = match rest.chars().next() {
                Some('"') => '"',
                Some('<') => '>',
                _ => continue,
            };
            let Some(end) = rest[1..].find([close, '\r']) else { continue };
            let included = &rest[1..1 + end];
            if included.is_empty() || !rest[1 + end..].starts_with(close) {
                continue;
            }
            hash(h, included.as_bytes());
            source(h, included, files, seen)?;
        }
        Some(())
    }
    let mut h = 0xcbf29ce484222325u64;
    hash(&mut h, model.as_bytes());
    hash(&mut h, &[0]);
    hash(&mut h, &flags.to_le_bytes());
    source(&mut h, name, files, &mut Vec::new())?;
    Some(h.max(1))
}

// ------------------------------------------------------------------ status

/// What the game folder has of the shader mods.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    NotInstalled,
    /// Installed by this client version; `ground_tint` is false while the tinted ground
    /// shaders are still to be made (the player has to land on a planet once), `star_light`
    /// counts the star light's shader copies made so far (of [`StarLightShaders::TOTAL`]).
    Installed { ground_tint: bool, star_light: usize },
    /// Installed by another client version (`None`: before versions were recorded, by hand).
    UpdateAvailable { installed: Option<String> },
}

/// What is in `dir` (the game folder), for the client at `version`.
pub fn status(dir: &Path, version: &str) -> Status {
    if !dir.join(FIXES).join(INI_FILE).is_file() {
        return Status::NotInstalled;
    }
    let installed = fs::read_to_string(dir.join(FIXES).join(VERSION_FILE)).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if installed.as_deref() != Some(version) {
        return Status::UpdateAvailable { installed };
    }
    Status::Installed { ground_tint: ground_tint_done(dir), star_light: star_light_made(dir) }
}

/// Whether all tinted ground shaders are in `ShaderFixes`.
fn ground_tint_done(dir: &Path) -> bool {
    GROUND_SHADERS.iter().all(|h| dir.join(FIXES).join(format!("{h}-ps.txt")).is_file())
}

/// How many of the star light's shader copies are in `ShaderFixes` (of [`StarLightShaders::TOTAL`]).
fn star_light_made(dir: &Path) -> usize {
    star_light_shaders().filter(|(h, _)| dir.join(FIXES).join(format!("{h}-ps.txt")).is_file()).count()
}

/// The star light's game shaders with where each takes the sun's colour from.
fn star_light_shaders() -> impl Iterator<Item = (&'static str, SunSource)> {
    SUN_SHADERS
        .iter()
        .map(|h| (*h, SunSource::Row("cb2[40]")))
        .chain(ATMOSPHERE_SHADERS.iter().map(|h| (*h, SunSource::Row("cb1[8]"))))
        .chain(FORWARD_SHADERS.iter().map(|h| (*h, SunSource::Row("cb1[292]"))))
        .chain(LIGHT_LIST_SHADERS.iter().map(|h| (*h, SunSource::List("t1"))))
}

// ------------------------------------------------------------------ game shaders

/// Where 3DMigoto writes the shaders it exports.
fn exported_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join("ShaderCache").join(format!("{hash}-ps.txt"))
}

/// How the star light's copies of the game's shaders stand: how many of [`Self::TOTAL`] are in
/// `ShaderFixes`, and what went wrong with the exports that are there.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StarLightShaders {
    pub made: usize,
    pub failed: Vec<String>,
}

impl StarLightShaders {
    pub const TOTAL: usize = SUN_SHADERS.len() + ATMOSPHERE_SHADERS.len() + FORWARD_SHADERS.len() + LIGHT_LIST_SHADERS.len();

    pub fn done(&self) -> bool {
        self.made == Self::TOTAL
    }
}

/// What [`finish_game_shaders`] (and so [`install`] and [`update_shaders`]) made: the ground tint,
/// the star light's copies and the HUD's.
#[derive(Clone, Debug, PartialEq)]
pub struct Patched {
    pub ground_tint: GroundTint,
    pub star_light: StarLightShaders,
    pub hud: Hud,
    pub star_lens: StarLens,
}

/// Which copies of the game's own shaders the settings ask for. 3DMigoto can only get the game's
/// shaders by exporting every shader the game makes (`export_shaders`), at each game start anew
/// and whenever the game makes one while it runs: a disassembly each, so a hitch each. The
/// export is therefore on only while a copy that is asked for is still to be made (2026-11-10:
/// it stayed on until all of the star light's 28 were there, whatever was switched on, and
/// testers with every effect off had drops).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// The tinted ground shaders: the ground tint, the ground detail, and the dust's terrain mask.
    pub ground: bool,
    /// The star light's copies of the sun, sky, ring, forward and glass shaders.
    pub star_light: bool,
    /// The copies of the HUD's shaders.
    pub hud: HudWanted,
}

impl Wanted {
    #[cfg(test)]
    pub const ALL: Wanted = Wanted { ground: true, star_light: true, hud: HudWanted::ALL };

    pub fn of(g: &crate::settings::game_graphics::GameGraphicsSettings) -> Self {
        let colour = if g.hud_colour { g.hud_parts.list().map(|(_, part)| part.look != crate::settings::game_graphics::PartLook::Elite) } else { [false; 3] };
        let fade = if g.hud_colour { g.hud_parts.list().map(|(_, part)| part.fades()) } else { [false; 3] };
        let hud = HudWanted { colour, fade, gauges: g.hud_gauges.any(), holograms: [g.hud_hologram, g.hud_target_hologram] };
        Wanted { ground: g.ground_tint || g.ground_detail || g.planet_dust, star_light: g.star_light || g.analysis_air, hud }
    }
}

/// How the ground tint stands after [`install`] or [`finish_game_shaders`].
#[derive(Clone, Debug, PartialEq)]
pub enum GroundTint {
    /// The tinted ground shaders are in `ShaderFixes`; the game picks them up when it starts.
    Done,
    /// The game's ground shaders aren't exported yet: `export_shaders` is on, and landing on
    /// a planet once writes them.
    NeedsLanding,
    /// The exported shaders aren't the ones EDCAS knows.
    Failed(String),
}

/// Makes EDCAS's copies of the game's shaders from the ones 3DMigoto exported: the tinted ground
/// shaders when their three exports are all there, and each of the star light's
/// [`StarLightShaders::TOTAL`] as its export turns up (the game exports a shader the first time it
/// draws with it: the sun pass of open space at the first run, the atmosphere's over a planet
/// with air, the rings' inside a ring), and the copies of the HUD's shaders that are asked for
/// ([`make_hud`]). Sets `export_shaders` in `d3dx.ini` to match: on while a copy `want` asks
/// for is still to be made, off otherwise. Copies already in `ShaderFixes` stay when the exports are gone.
pub fn finish_game_shaders(dir: &Path, want: Wanted) -> Result<Patched, String> {
    let ini_path = dir.join("d3dx.ini");
    if !ini_path.is_file() {
        return Err(format!("{} is missing; install the shader mods first", ini_path.display()));
    }
    let exports: Vec<PathBuf> = GROUND_SHADERS.iter().map(|h| exported_path(dir, h)).collect();
    let ground_tint = if exports.iter().all(|p| p.is_file()) {
        make_tinted(dir, &exports)
    } else if ground_tint_done(dir) {
        GroundTint::Done
    } else {
        GroundTint::NeedsLanding
    };
    let star_light = make_star_light(dir);
    let hud = make_hud(dir, want.hud);
    let star_lens = make_star_lens(dir);
    // The star veil belongs to the dust and clouds: its export is waited for with the ground's.
    let star_veil = make_star_veil(dir);
    let export = (want.ground && (ground_tint == GroundTint::NeedsLanding || !star_veil)) || (want.star_light && !star_light.done()) || hud == Hud::NeedsExport;
    set_export(dir, export)?;
    Ok(Patched { ground_tint, star_light, hud, star_lens })
}

/// Whether the game has to export its shaders for `want`: a copy asked for is not in `ShaderFixes`.
fn export_needed(dir: &Path, want: Wanted) -> bool {
    (want.ground && (!ground_tint_done(dir) || !star_veil_path(dir).is_file())) || (want.star_light && star_light_made(dir) < StarLightShaders::TOTAL) || hud_state(dir, want.hud) == Hud::NeedsExport
}

/// Writes `export_shaders` in `d3dx.ini`, only when it says something else. Returns whether it changed.
fn set_export(dir: &Path, on: bool) -> Result<bool, String> {
    let ini_path = dir.join("d3dx.ini");
    let value = if on { "1" } else { "0" };
    if read_ini(&ini_path).is_some_and(|ini| get_option(&ini, "Rendering", "export_shaders").as_deref() == Some(value)) {
        return Ok(false);
    }
    edit_ini(&ini_path, |ini| set_option(&ini, "Rendering", "export_shaders", value))?;
    Ok(true)
}

/// The settings whose export [`sync_export`] last looked at, with the game folder.
static EXPORT_SYNCED: std::sync::Mutex<Option<(PathBuf, Wanted)>> = std::sync::Mutex::new(None);

/// Brings `export_shaders` in line with the settings after they changed: off as soon as nothing
/// switched on needs a game shader any more, on again when something does; and makes the fuel
/// bar's copy when that was switched on and its export is at hand. Called at every change
/// of the settings; does nothing unless what is wanted changed. On a thread, as [`maintain`];
/// `d3dx.ini` is read at the game's start, so a change counts from the next one.
pub fn sync_export(settings: &crate::settings::Settings) {
    let Some(dir) = crate::ground_tint::game_dir(settings) else { return };
    let want = Wanted::of(&settings.game_graphics);
    {
        let mut synced = EXPORT_SYNCED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if synced.as_ref() == Some(&(dir.clone(), want)) {
            return;
        }
        *synced = Some((dir.clone(), want));
    }
    thread::spawn(move || {
        let _guard = JOB_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !matches!(status(&dir, VERSION), Status::Installed { .. }) {
            return;
        }
        // A HUD switch went on with the shaders' exports already there (the star light's
        // export wrote it): its copy is made now, no game start in between.
        if hud_pending(&dir, want.hud) {
            info!("Shader mods: the copies of the HUD's shaders from the exports at hand: {:?}", make_hud(&dir, want.hud));
        }
        let on = export_needed(&dir, want);
        match set_export(&dir, on) {
            Ok(true) => info!("Shader mods: the game's shader export is {} from its next start ({want:?})", if on { "on" } else { "off" }),
            Ok(false) => {}
            Err(e) => warn!("Shader mods: could not set the game's shader export: {e}"),
        }
    });
}

/// Whether an export is waiting to become one of the star light's copies: what [`maintain`]
/// finishes by itself when the game is closed.
/// Whether the ground shaders' exports wait to become the tinted copies: all three exported (after a
/// landing) and the copies not made yet. [`maintain`] makes them when the game closes; until client 0.43.319
/// that took a press of a button ("Finish Game Shaders").
fn ground_pending(dir: &Path) -> bool {
    !ground_tint_done(dir) && GROUND_SHADERS.iter().all(|h| exported_path(dir, h).is_file())
}

fn star_light_pending(dir: &Path) -> bool {
    star_light_shaders().any(|(h, _)| !dir.join(FIXES).join(format!("{h}-ps.txt")).is_file() && exported_path(dir, h).is_file())
}

/// Writes the star light's copy of every exported game shader: anew whenever the export is there
/// (the patch changes between client versions; a copy kept as it was would run the old one,
/// 2026-11-09), kept as it is when the export is gone.
fn make_star_light(dir: &Path) -> StarLightShaders {
    let fixes = dir.join(FIXES);
    let mut state = StarLightShaders::default();
    for (hash, source) in star_light_shaders() {
        let out = fixes.join(format!("{hash}-ps.txt"));
        let export = exported_path(dir, hash);
        if !export.is_file() {
            if out.is_file() {
                state.made += 1;
            }
            continue;
        }
        let made = fs::read_to_string(&export).map_err(|e| io_error("read", &export, &e)).and_then(|asm| source.patch(&asm));
        match made.and_then(|text| fs::write(&out, text).map_err(|e| io_error("write", &out, &e))) {
            Ok(()) => state.made += 1,
            Err(e) => state.failed.push(format!("{hash}-ps.txt: {e}")),
        }
    }
    state
}

/// Writes the tinted copy of every export into `ShaderFixes`; nothing is written unless all work.
fn make_tinted(dir: &Path, exports: &[PathBuf]) -> GroundTint {
    let mut out = Vec::new();
    for (hash, path) in GROUND_SHADERS.iter().zip(exports) {
        let asm = match fs::read_to_string(path) {
            Ok(a) => a,
            Err(e) => return GroundTint::Failed(format!("can't read {}: {e}", path.display())),
        };
        match patch(&asm) {
            Ok(t) => out.push((hash, t)),
            Err(e) => return GroundTint::Failed(format!("{hash}-ps.txt: {e}")),
        }
    }
    for (hash, text) in out {
        let path = dir.join(FIXES).join(format!("{hash}-ps.txt"));
        if let Err(e) = fs::write(&path, text) {
            return GroundTint::Failed(io_error("write", &path, &e));
        }
    }
    GroundTint::Done
}

// ------------------------------------------------------------------ download

/// The verified download.
pub struct Bundle {
    zip: Vec<u8>,
}

/// Downloads the 3DMigoto zip, the checksum list and the list's signature from `base_url`
/// (the edcas server), and checks the list against EDCAS's update key and the zip against
/// the list. The zip puts `d3d11.dll` into the game, so it needs the same proof as a
/// client update: whoever can change files on the server cannot sign a list that fits.
pub fn download(base_url: &str, mut progress: impl FnMut(&str)) -> Result<Bundle, String> {
    let client = crate::download::client()?;
    let sums = crate::download::fetch(&client, &crate::download::url(base_url, SUMS_NAME), |_| {})?;
    let sig = crate::download::fetch(&client, &crate::download::url(base_url, SIG_NAME), |_| {})
        .map_err(|e| format!("the server's file list has no signature, so nothing was installed ({e})"))?;
    let sums = signed_sums(&sums, &sig, crate::updater::PUBLIC_KEY_HEX)?;
    let zip = crate::download::fetch(&client, &crate::download::url(base_url, ZIP_NAME), |part| {
        // Every tenth: each step is a line for the window and the activity list.
        let percent = (part * 100.0).round() as u32;
        if percent % 10 == 0 {
            progress(&format!("Downloading the 3DMigoto files {percent} %"));
        }
    })?;
    progress(&format!("Checking the 3DMigoto files ({})", crate::download::size(zip.len())));
    verify_checksum(&zip, &sums, ZIP_NAME)?;
    Ok(Bundle { zip })
}

/// The checksum list as text once its signature checks out against `key_hex`.
fn signed_sums(sums: &[u8], sig: &[u8], key_hex: &str) -> Result<String, String> {
    crate::updater::verify_signature(sums, sig, key_hex)?;
    Ok(String::from_utf8_lossy(sums).into_owned())
}

/// Checks `data` against the line for `name` in a `sha256sum` list (`<hex>  <name>`).
pub fn verify_checksum(data: &[u8], sums: &str, name: &str) -> Result<(), String> {
    let wanted = sums
        .lines()
        .filter_map(|l| l.split_once(char::is_whitespace))
        .find(|(_, file)| file.trim().trim_start_matches('*') == name)
        .map(|(hash, _)| hash.trim().to_ascii_lowercase())
        .ok_or_else(|| format!("{SUMS_NAME} on the server doesn't list {name}"))?;
    let got: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    if got != wanted {
        return Err(format!("the download of {name} is damaged: its SHA-256 is {got}, the server lists {wanted}"));
    }
    Ok(())
}

// ------------------------------------------------------------------ background job

/// What the Shader Mods row can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    /// Install or update: download, unpack, write, edit `d3dx.ini`.
    Install,
    /// Undo another installer's changes to the folder ([`repair`]), no download.
    Repair,
    Remove,
}

/// What a running job tells the GUI.
pub enum Event {
    /// What it is doing now.
    Step(String),
    /// The end, with the message to show (an error is the `Err`).
    Done(Result<String, String>),
}

/// Runs `job` on a thread of its own in the game folder `dir`; the server to download from
/// is `base_url`.
pub fn start(job: Job, dir: PathBuf, base_url: String, want: Wanted) -> mpsc::Receiver<Event> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let say = |e: Event| {
            let _ = tx.send(e);
            crate::wake::wake();
        };
        info!("Shader mods: {job:?} starts in {} (server {base_url})", dir.display());
        let _guard = JOB_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let activity = crate::activity::begin(match job {
            Job::Install => "Shader mods install",
            Job::Repair => "Game folder repair",
            Job::Remove => "Shader mods removal",
        });
        let result = run(job, &dir, &base_url, want, |s| {
            activity.step(s);
            say(Event::Step(s.to_string()))
        });
        match &result {
            Ok(report) => {
                info!("Shader mods ({job:?}) done: {}", report.replace('\n', " "));
                activity.done(report);
            }
            Err(e) => {
                warn!("Shader mods ({job:?}) failed: {e}");
                activity.failed(e);
            }
        }
        say(Event::Done(result));
    });
    rx
}

fn run(job: Job, dir: &Path, base_url: &str, want: Wanted, mut progress: impl FnMut(&str)) -> Result<String, String> {
    match job {
        Job::Install => {
            check_game(dir)?;
            progress("Downloading the 3DMigoto files");
            info!("Shader mods install: downloading the 3DMigoto files from {base_url}");
            let bundle = download(base_url, &mut progress)?;
            Ok(installed_message(&install(dir, &bundle, VERSION, want, progress)?, want))
        }
        Job::Repair => {
            check_game(dir)?;
            repair(dir).map(|r| r.unwrap_or_else(|| "Nothing to repair: the game folder is as EDCAS left it.".to_string()))
        }
        Job::Remove => remove(dir),
    }
}

fn installed_message(patched: &Patched, want: Wanted) -> String {
    let ground = match &patched.ground_tint {
        GroundTint::NeedsLanding if !want.ground => "Installed. Clouds, fog and frost work now.\nThe ground tint, the ground detail and the dust are off, so the game is not asked for its ground shaders; \
                                                     switch one on and land on a planet once: EDCAS makes them when the game closes, and they count from the next game start."
            .into(),
        GroundTint::Done => "Installed. Start the game: clouds, fog, frost and the ground tint and detail are ready.".to_string(),
        GroundTint::NeedsLanding => "Installed. Clouds, fog and frost work now.\nGround tint: start the game and land on a planet once. EDCAS makes its \
                                     ground shaders when the game closes; they count from the next game start."
            .into(),
        GroundTint::Failed(why) => format!("Installed, but the ground tint failed: {why}.\nClouds, fog and frost work."),
    };
    let hud = if want.hud == HudWanted::NOTHING { String::new() } else { format!("\n{}", hud_message(&patched.hud)) };
    format!("{ground}\n{}{hud}", star_light_message(&patched.star_light, want.star_light))
}

/// What [`maintain`] made of the game's exported shaders, for the activity list: one line per
/// kind the player switched on.
fn copies_message(p: &Patched, want: Wanted) -> String {
    let ground = match &p.ground_tint {
        GroundTint::Done => "Ground: ready.".to_string(),
        GroundTint::NeedsLanding => "Ground: the game has not handed out its ground shaders yet; land on a planet once.".to_string(),
        GroundTint::Failed(why) => format!("Ground: failed, {why}."),
    };
    let mut lines = vec![ground, star_light_message(&p.star_light, want.star_light)];
    if want.hud != HudWanted::NOTHING {
        lines.push(hud_message(&p.hud));
    }
    lines.push("They count from the next game start.".to_string());
    lines.join("\n")
}

/// One line on the copies of the HUD's shaders, for a player who switched something of the HUD on.
pub fn hud_message(hud: &Hud) -> String {
    match hud {
        Hud::Done => "HUD colours: ready from the game's next start.".to_string(),
        Hud::NeedsExport => "HUD colours: start the game and sit in a ship's cockpit once, so the game hands out its HUD shaders; \
                             EDCAS copies them when the game closes, and the colours show from the start after that. \
                             The game has two shaders for the panels, with and without the cockpit's shadows, and hands out each the first time it draws with it: \
                             until it has used both, the panels keep Elite's colours where it takes the other."
            .to_string(),
        Hud::OtherMod => "HUD colours: another mod (EDHM) replaces the game's HUD shaders with its own, and a game folder has one file per shader. \
                          EDCAS leaves those files alone, so the HUD keeps that mod's colours."
            .to_string(),
        Hud::Failed(why) => format!("HUD colours: failed, {why}."),
    }
}

/// One line on the star light's shader copies.
pub fn star_light_message(star_light: &StarLightShaders, wanted: bool) -> String {
    let total = StarLightShaders::TOTAL;
    let base = if star_light.done() {
        "Star light: ready, every game shader it needs is copied.".to_string()
    } else if !wanted {
        format!("Star light: {} of {total} game shaders copied. Star Light Colour and Atmosphere in Analysis Mode are off, so the game is not asked for the rest.", star_light.made)
    } else {
        format!(
            "Star light: {} of {total} game shaders copied; the game exports the rest as it runs (space, a planet with an atmosphere, rings, settlements), \
             EDCAS copies them when the game closes and at its own start; they count from the next game start.",
            star_light.made
        )
    };
    format!("{base}{}", failures(star_light))
}

fn failures(star_light: &StarLightShaders) -> String {
    if star_light.failed.is_empty() {
        String::new()
    } else {
        format!(" Failed: {}", star_light.failed.join("; "))
    }
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests;
