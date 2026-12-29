//! Text patches of the game shaders 3DMigoto exported (their assembly): the ground's tint,
//! detail, gloss and terrain mask, and the star light's sun, sky and forward passes. Ports of
//! `scripts/ed-shader/ground_tint.py` and `star_light.py`, kept equal by the tests.

use super::*;

/// The tinted copy of a ground shader, made from the one 3DMigoto exported (`asm`): the ground
/// colour is blended towards its brightness × a tint colour that EDCAS sets in `IniParams` (`x`
/// strength, `y z w` colour), in place, just before the normal is encoded, where the
/// detail goes too (after it): Elite's colour, the tint, then the detail and the ice colours.
/// `mov o1.xyzw, rN.xyzw` stays as the game has it. Port of `ground_tint.tint` in
/// `scripts/ed-shader`.
pub fn tint(asm: &str) -> Result<String, String> {
    let mut lines = asm_lines(asm);
    let colour: Vec<(usize, &str)> = lines.iter().enumerate().filter_map(|(i, l)| colour_move(l).map(|r| (i, r))).collect();
    let (Some((temps_line, n)), [(colour_line, src)], Some((encode_line, _))) = (dcl_temps(&lines), colour.as_slice(), encode_of(&lines)) else {
        return Err("this doesn't look like the ground shader EDCAS knows (no single 'mov o1.xyzw, rN.xyzw', or no encoding of the normal); the game may have changed it".into());
    };
    if asm.contains("t120") {
        return Err("this shader already reads t120 (IniParams); is it tinted already?".into());
    }
    let (colour_line, src) = (*colour_line, src.to_string());
    // From the encoding to the move into o1 nothing may change the colour's rgb.
    if lines[encode_line..colour_line.max(encode_line)].iter().any(|l| changes_colour(l, &src)) {
        return Err(format!("the ground colour {src} changes after the normal is encoded; the game may have changed the shader"));
    }
    let Some(last_resource) = lines.iter().rposition(|l| l.starts_with("dcl_resource_")) else {
        return Err("this shader has no 'dcl_resource_' declaration to add the IniParams texture after".into());
    };
    let (a, b) = (format!("r{n}"), format!("r{}", n + 1));

    lines[temps_line] = format!("dcl_temps {}", n + 2);
    let block = [
        "// EDCAS planet ground tint: x500 = strength, y500 z500 w500 = tint colour".to_string(),
        format!("ld_indexable(texture1d)(float,float,float,float) {a}.xyzw, l(500, 0, 0, 0), t120.xyzw"),
        format!("dp3 {b}.w, {src}.xyzx, l(0.299000, 0.587000, 0.114000, 0.000000)"),
        format!("mul {b}.xyz, {b}.wwww, {a}.yzwy"),
        format!("min {b}.xyz, {b}.xyzx, l(1.000000, 1.000000, 1.000000, 0.000000)"),
        format!("add {b}.xyz, {b}.xyzx, -{src}.xyzx"),
        format!("mad {src}.xyz, {a}.xxxx, {b}.xyzx, {src}.xyzx"),
    ];
    // The later line first, so the earlier one's index stays right.
    lines.splice(encode_line..encode_line, block);
    lines.insert(last_resource + 1, T120_DECL.to_string());
    Ok(lines.join("\n"))
}

/// A copy of one of Elite's lighting shaders with the sun's colour multiplied by the star's
/// ([`crate::star_light`]: IniParams row 526, `x y z` the colour at luminance 1, `w` the
/// strength; 1 + (colour − 1) × strength, so an unset row changes nothing; `x527` blends it into
/// the witch-space rainbow, see [`tint_block`]). `source` is the
/// register the shader reads the colour from (`cb2[40]` in the sun pass, `cb1[8]` in the sky
/// pass, `cb1[292]` in the forward shaders: rings, glass, effects); every read of it becomes
/// the tinted register, worked out once after the declarations. A constant register is only
/// ever a source operand, so the op does not matter. Proven in the RenderDoc replay before the
/// game ran it (`ed-captures/star-light/`, 2026-11-09).
pub fn star_light(asm: &str, source: &str) -> Result<String, String> {
    let mut lines = unpatched_lines(asm)?;
    let needle = format!("{source}.");
    let reads: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| !l.starts_with("//") && l.contains(&needle)).map(|(i, _)| i).collect();
    let (Some((temps_line, n)), false) = (dcl_temps(&lines), reads.is_empty()) else {
        return Err(format!("this doesn't look like the lighting shader EDCAS knows (no read of {source}, or no dcl_temps); the game may have changed it"));
    };
    let places = TintPlaces::of(&lines)?;
    let (reg, clock) = (format!("r{n}"), format!("r{}", n + 1));
    for &i in &reads {
        lines[i] = lines[i].replace(&needle, &format!("{reg}."));
    }
    // The sun pass has the pixel's screen position in v0 (0 to 1, it scales it by the resolution
    // cb2[1].xy for its texel loads): its rainbow runs in bands out from the screen's centre, with the
    // witch-space clouds that stream past the ship (several colours at once, 2026-11-09: one hue over
    // the whole picture looked flat); the other copies, without it, cycle.
    let screen = source == "cb2[40]" && lines.iter().any(|l| l == "dcl_input_ps linear v0.xy");
    let mut block = tint_block(&reg, &clock, screen.then_some("v0"));
    block.push(format!("mul {reg}.xyz, {reg}.xyzx, {source}.xyzx"));
    // The sky pass keeps its air in analysis mode (air_block).
    if source == "cb1[8]" {
        let read = format!(", {AIR_STRENGTH}");
        let air: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.ends_with(&read)).map(|(i, _)| i).collect();
        for &i in &air {
            lines[i] = lines[i].replace(AIR_STRENGTH, &format!("{reg}.w"));
        }
        if !air.is_empty() {
            block.extend(air_block(&reg, &clock));
        }
    }
    // And the sun pass takes the sun off the ground it has set on (sunset_block).
    // And the clouds' shadow off what lies under them (cloud_block).
    if screen {
        let centre = format!("dcl_constantbuffer {}[", SUNSET_CENTRE.to_uppercase());
        let known = lines.iter().any(|l| l == "dcl_input_ps linear v1.xyz")
            && lines.iter().any(|l| l.contains("cb2[42]."))
            && lines.iter().any(|l| l.starts_with("dcl_constantbuffer "))
            && !lines.iter().any(|l| l.starts_with(&centre));
        if !known {
            return Err(format!("this doesn't look like the sun pass EDCAS knows (no view ray v1, no light direction cb2[42], or it has a {SUNSET_CENTRE} of its own); the game may have changed it"));
        }
        block.extend(sunset_block(&reg, &clock));
        block.extend(cloud_block(&reg, &clock));
    }
    let patched = places.insert(lines, temps_line, n, block, screen.then_some(SUNSET_DECL));
    if !screen {
        return Ok(patched);
    }
    // Last, so the places above stay right: the planet centre's buffer, after the pass's own.
    let mut lines: Vec<&str> = patched.split('\n').collect();
    let decl = format!("dcl_constantbuffer {}[13], immediateIndexed", SUNSET_CENTRE.to_uppercase());
    let last_buffer = lines.iter().rposition(|l| l.starts_with("dcl_constantbuffer ")).expect("checked above");
    lines.insert(last_buffer + 1, &decl);
    Ok(lines.join("\n"))
}

/// The strength of the air's light in the sky pass: Elite multiplies all of it by this, 0.7 in combat mode and 0 in
/// analysis mode, where the air is drawn all the same and black (ed_frame22740, ed_frame25605, 2026-12-29).
pub(super) const AIR_STRENGTH: &str = "cb1[24].x";

/// The strength of the air's light in `reg.w`: Elite's, but at least `y527` ([`crate::ground_tint::AIR_KEPT`] with the
/// player's switch on; 0, the row unset, leaves Elite's). `clock` is scratch, and `reg.w` is free behind the tint.
/// Port of `star_light.air_block`.
pub(super) fn air_block(reg: &str, clock: &str) -> Vec<String> {
    vec![
        "// EDCAS air in analysis mode: y527 the least strength of the air's light (0 = Elite's, which is 0 there)".to_string(),
        format!("ld_indexable(texture1d)(float,float,float,float) {clock}.x, l(527, 0, 0, 0), t120.yxxx"),
        format!("max {reg}.w, {clock}.x, {AIR_STRENGTH}"),
    ]
}

/// The declarations of the two textures of ours the sun pass reads: the terrain mask (t118: `edcas.ini`
/// binds `ResourceEdcasTerrainDist` there, as the dust reads it) and the clouds' shadow (t114:
/// `ResourceEdcasCloudShade`).
pub(super) const SUNSET_DECL: &str = "dcl_resource_texture2d (float,float,float,float) t118\ndcl_resource_texture2d (float,float,float,float) t114";

/// The lines that take from the sun's colour in `reg.xyz` the share the clouds take from what the pixel
/// shows: the clouds' shadow (`edcas_cloud_shade.hlsl`, worked out on the sun pass's draw right before
/// it: 0 no cloud between the point and the sun, towards 1 under a thick one; 0 where it is not bound,
/// so with the player's switch off). The pixel is found as in [`sunset_block`]; `clock` is scratch.
/// Port of `star_light.cloud_block`.
pub(super) fn cloud_block(reg: &str, clock: &str) -> Vec<String> {
    vec![
        "// EDCAS cloud shadows: the sunlight the clouds leave on what the pixel shows".to_string(),
        format!("mul {clock}.xy, v0.xyxx, cb2[1].xyxx"),
        format!("round_ni {clock}.xy, {clock}.xyxx"),
        format!("ftou {clock}.xy, {clock}.xyxx"),
        format!("mov {clock}.zw, l(0,0,0,0)"),
        format!("ld_indexable(texture2d)(float,float,float,float) {clock}.x, {clock}.xyww, t114.xyzw"),
        format!("add_sat {clock}.x, -{clock}.x, l(1.000000)"),
        format!("mul {reg}.xyz, {reg}.xyzx, {clock}.xxxx"),
    ]
}

/// The ground pass's `cb2` in the sun pass (`edcas.ini` binds `ResourceEdcasGroundCb2` there, as the dust
/// reads it): its row 12 is the planet's centre from the camera. Elite's shaders use `cb0` to `cb5`.
pub(super) const SUNSET_CENTRE: &str = "cb12";
/// The sine of the sun's height from which down it counts as set for a point of the ground, and from
/// which up as risen: 0.29 degrees either way, about the sun's disc from the Earth.
pub(super) const SUNSET_SINE: f32 = 0.005;
/// The sunset counts only where the point lies on the held centre's own sphere: the radius (`cb2[12].w`)
/// over the point's distance from the centre within this much of 1. With a centre that is not this
/// ground's (another body's ground drawn first in the frame, or zeros) all ground within [`MASK_FAR_M`]
/// lost its sunlight at once, in daylight (players' reports of 2026-11-21 and 2026-11-28).
/// `star_light.py` `SUNSET_ON_SPHERE`.
pub(super) const SUNSET_ON_SPHERE: f32 = 0.2;

/// The lines that take from the sun's colour in `reg.xyz` the share of the sun that has set for the
/// ground under the pixel. Elite dims the sun by what the camera sees of it; from a few hundred
/// metres up, where the sun's edge still shows, that lit ground the sun had set on, on every slope
/// facing it (`ed_frame112478`, 2026-11-12).
///
/// The sun's height at the point is the dot of its place from the planet's centre with the light's
/// direction. The place, negated: the centre from the camera (the ground pass's `cb2[12]`, at
/// [`SUNSET_CENTRE`]) minus the pixel's view ray (`v1`, the same axes) times the ground's distance (the
/// terrain mask, [`mask`]; 0 where no ground was drawn: ships and rocks keep Elite's light). The
/// light's direction is the pass's own, `cb2[42]`, so the sunset always belongs to the light the pass
/// adds. 0 (up) to 1 (down) over [`SUNSET_SINE`] either side of the horizon; none on ground from
/// [`MASK_FAR_M`] (from orbit Elite draws far terrain over the ground shaders' with one that writes no
/// mask, 2026-11-15, ed_frame136151).
///
/// From client 0.43.151 to 0.43.234 the ground shaders worked this out with the frame's `cb1[4]`, a row
/// Elite's own ground shaders never read: about once a second it held something else for a frame and
/// the whole ground went dark for that frame (2026-11-19).
///
/// `v0` is the pixel's place on the screen (0 to 1), `cb2[1].xy` the resolution, as the pass's own
/// first lines read its G-buffer; `clock` is scratch, and so is `reg.w` (the pass reads the colour's
/// xyz only). Port of `star_light.sunset_block`, whose docstring says more.
pub(super) fn sunset_block(reg: &str, clock: &str) -> Vec<String> {
    vec![
        "// EDCAS sunset: the ground the sun has set on gets none of it (the terrain mask's distance, the ground's cb2[12])".to_string(),
        format!("mul {clock}.xy, v0.xyxx, cb2[1].xyxx"),
        format!("round_ni {clock}.xy, {clock}.xyxx"),
        format!("ftou {clock}.xy, {clock}.xyxx"),
        format!("mov {clock}.zw, l(0,0,0,0)"),
        format!("ld_indexable(texture2d)(float,float,float,float) {clock}.x, {clock}.xyww, t118.xyzw"),
        format!("dp3 {reg}.w, v1.xyzx, v1.xyzx"),
        format!("rsq {reg}.w, {reg}.w"),
        format!("mul {reg}.w, {reg}.w, {clock}.x"),
        format!("mad {clock}.yzw, -v1.xxyz, {reg}.wwww, {SUNSET_CENTRE}[12].xxyz"),
        format!("dp3 {reg}.w, {clock}.yzwy, {clock}.yzwy"),
        format!("rsq {reg}.w, {reg}.w"),
        format!("mul {clock}.yzw, {clock}.yyzw, {reg}.wwww"),
        "// only where the point lies on the sphere of that centre (its radius in .w): else the centre is not this ground's".to_string(),
        format!("mul {reg}.w, {reg}.w, {SUNSET_CENTRE}[12].w"),
        format!("add {reg}.w, {reg}.w, l(-1.000000)"),
        format!("lt {reg}.w, |{reg}.w|, l({SUNSET_ON_SPHERE:.6})"),
        format!("and {clock}.x, {clock}.x, {reg}.w"),
        format!("dp3 {reg}.w, {clock}.yzwy, cb2[42].xyzx"),
        format!("mad_sat {reg}.w, {reg}.w, l({:.6}), l(0.500000)", -0.5 / SUNSET_SINE),
        format!("mad {clock}.y, {reg}.w, l(-2.000000), l(3.000000)"),
        format!("mul {reg}.w, {reg}.w, {reg}.w"),
        format!("mul {reg}.w, {reg}.w, {clock}.y"),
        "// on ground only, and none on far ground".to_string(),
        format!("lt {clock}.y, l(0.000000), {clock}.x"),
        format!("lt {clock}.z, {clock}.x, l({MASK_FAR_M:.6})"),
        format!("and {clock}.y, {clock}.y, {clock}.z"),
        format!("and {clock}.y, {clock}.y, l(0x3f800000)"),
        format!("mul {reg}.w, {reg}.w, {clock}.y"),
        format!("add_sat {reg}.w, -{reg}.w, l(1.000000)"),
        format!("mul {reg}.xyz, {reg}.xyzx, {reg}.wwww"),
    ]
}

/// Where the star light's tint goes into a shader: the block after the last declaration,
/// the IniParams texture's declaration after the last resource's.
pub(super) struct TintPlaces {
    last_decl: usize,
    last_resource: usize,
}

impl TintPlaces {
    fn of(lines: &[String]) -> Result<Self, String> {
        let (Some(last_decl), Some(last_resource)) = (lines.iter().rposition(|l| l.starts_with("dcl_")), lines.iter().rposition(|l| l.starts_with("dcl_resource_"))) else {
            return Err("this shader has no 'dcl_resource_' declaration to add the IniParams texture after".into());
        };
        Ok(TintPlaces { last_decl, last_resource })
    }

    /// `lines` with the tint `block` and t120 in place (and `more`, a second texture's declaration,
    /// after it) and two more temporaries (`r{n}`, `r{n+1}`) declared on `temps_line`.
    fn insert(&self, mut lines: Vec<String>, temps_line: usize, n: u32, block: Vec<String>, more: Option<&str>) -> String {
        lines[temps_line] = format!("dcl_temps {}", n + 2);
        // The later place first, so the earlier one's index stays right.
        lines.splice(self.last_decl + 1..self.last_decl + 1, block);
        lines.insert(self.last_resource + 1, T120_DECL.to_string());
        if let Some(more) = more {
            lines.insert(self.last_resource + 2, more.to_string());
        }
        lines.join("\n")
    }
}

/// The lines that leave the star's tint in `reg.xyz`: 1 + (colour − 1) × strength, blended by `x527`
/// (0 to 1) into the witch-space rainbow (`clock` is scratch; the hue turns with `z515`, the clock the
/// ini sets every frame, [`RAINBOW_HZ`] times a second: three cosines a third of a turn apart, 0.2 to
/// 0.4: witch space is dark grey with faint colour accents, so the light is a third of the star's with
/// a little hue on top, 2026-11-09). The client writes `x527` 1 during a hyperspace jump together with
/// the colour of the star it is jumping to ([`crate::star_light::StarLight::rainbow`]); 3DMigoto's
/// fade takes both there over seconds, so the colour slides from the old star's into the rainbow, and
/// at arrival, `x527` back at 0, straight into the new star's, as the light comes up when the tunnel
/// opens. With `swirl`, a register holding the pixel's screen position (0 to 1; `cb2[1].xy` the
/// resolution, for the aspect), the hue also falls with the distance from the screen's centre (one
/// turn per screen height), so the bands run outwards, towards the player, like the clouds streaming
/// past the ship.
pub(super) fn tint_block(reg: &str, clock: &str, swirl: Option<&str>) -> Vec<String> {
    let mut v = vec![
        "// EDCAS star light: x526 y526 z526 the star's colour at luminance 1, w526 the strength (0 = the game's light), x527 how far into the witch-space rainbow on z515's clock".to_string(),
        format!("ld_indexable(texture1d)(float,float,float,float) {reg}.xyzw, l(526, 0, 0, 0), t120.xyzw"),
        format!("ld_indexable(texture1d)(float,float,float,float) {clock}.xyzw, l(515, 0, 0, 0), t120.xyzw"),
        format!("mul {clock}.x, {clock}.z, l({RAINBOW_HZ:.6})"),
        format!("frc {clock}.x, {clock}.x"),
    ];
    if let Some(uv) = swirl {
        v.extend([
            format!("add {clock}.yz, {uv}.xxyx, l(0.000000, -0.500000, -0.500000, 0.000000)"),
            format!("div {clock}.w, cb2[1].x, cb2[1].y"),
            format!("mul {clock}.y, {clock}.y, {clock}.w"),
            format!("dp2 {clock}.w, {clock}.yzyy, {clock}.yzyy"),
            format!("sqrt {clock}.w, {clock}.w"),
            format!("mad {clock}.x, {clock}.w, l(-1.000000), {clock}.x"),
        ]);
    }
    v.extend([
        format!("mul {clock}.x, {clock}.x, l(6.283185)"),
        format!("add {clock}.xyz, {clock}.xxxx, l(0.000000, 2.094395, 4.188790, 0.000000)"),
        format!("sincos null, {clock}.xyz, {clock}.xyzx"),
        format!("mad {clock}.xyz, {clock}.xyzx, l(0.100000, 0.100000, 0.100000, 0.000000), l(0.300000, 0.300000, 0.300000, 0.000000)"),
        format!("max {clock}.w, {reg}.w, l(0.000000)"),
        format!("add {reg}.xyz, {reg}.xyzx, l(-1.000000, -1.000000, -1.000000, 0.000000)"),
        format!("mad {reg}.xyz, {reg}.xyzx, {clock}.wwww, l(1.000000, 1.000000, 1.000000, 0.000000)"),
        format!("ld_indexable(texture1d)(float,float,float,float) {clock}.w, l(527, 0, 0, 0), t120.xxxx"),
        format!("mov_sat {clock}.w, {clock}.w"),
        format!("add {clock}.xyz, {clock}.xyzx, -{reg}.xyzx"),
        format!("mad {reg}.xyz, {clock}.wwww, {clock}.xyzx, {reg}.xyzx"),
    ]);
    v
}

/// How fast the witch-space rainbow turns, in turns a second (a jump lasts 10 to 15 s).
pub(super) const RAINBOW_HZ: f64 = 0.3;

/// A copy of one of Elite's shaders that takes its directional lights from a raw buffer at `slot`
/// (the cockpit glass: 48-byte records, colour at byte 0, direction at byte 16) with every
/// record's colour multiplied by the star's tint. A record is read as two loads in a row, the
/// colour's first: each `ld_raw` from the slot that another load from it follows within two
/// lines is a colour load, and the tinting multiply goes right after it (inside its loop, where
/// the register is live). The tint itself is worked out once after the declarations.
pub fn star_light_list(asm: &str, slot: &str) -> Result<String, String> {
    let mut lines = unpatched_lines(asm)?;
    let is_load = |l: &str| l.trim_start().starts_with("ld_raw_indexable(raw_buffer)") && l.trim_end().ends_with(&format!(", {slot}.xyzx"));
    let loads: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| is_load(l)).map(|(i, _)| i).collect();
    let colours: Vec<(usize, String)> = loads
        .iter()
        .filter(|&&i| loads.iter().any(|&j| j > i && j <= i + 2))
        .filter_map(|&i| {
            let rest = lines[i].trim_start().strip_prefix("ld_raw_indexable(raw_buffer)(mixed,mixed,mixed,mixed) ")?;
            let dest = rest.split(',').next()?.strip_suffix(".xyz")?;
            is_register(dest).then(|| (i, dest.to_string()))
        })
        .collect();
    let (Some((temps_line, n)), false) = (dcl_temps(&lines), colours.is_empty()) else {
        return Err(format!("this doesn't look like the light-list shader EDCAS knows (no paired loads from {slot}, or no dcl_temps); the game may have changed it"));
    };
    let places = TintPlaces::of(&lines)?;
    let (reg, clock) = (format!("r{n}"), format!("r{}", n + 1));
    // From the last line backwards, so the earlier indexes stay right (the loads all come after
    // the declarations, so the places stay right too).
    for (i, dest) in colours.iter().rev() {
        let indent: String = lines[*i].chars().take_while(|c| *c == ' ').collect();
        lines.insert(i + 1, format!("{indent}mul {dest}.xyz, {dest}.xyzx, {reg}.xyzx"));
    }
    Ok(places.insert(lines, temps_line, n, tint_block(&reg, &clock, None), None))
}

/// The lines of a game shader's assembly (`\r\n` read as `\n`) that EDCAS has not patched yet:
/// one that reads IniParams (`t120`) already is refused.
pub(super) fn unpatched_lines(asm: &str) -> Result<Vec<String>, String> {
    if asm.contains("t120") {
        return Err("this shader already reads t120 (IniParams); is it patched already?".into());
    }
    Ok(asm_lines(asm))
}

/// The assembly as lines, `\r\n` read as `\n`.
pub(super) fn asm_lines(asm: &str) -> Vec<String> {
    asm.replace("\r\n", "\n").split('\n').map(str::to_string).collect()
}

/// `dcl_temps N`: its line and N.
pub(super) fn dcl_temps(lines: &[String]) -> Option<(usize, u32)> {
    lines.iter().enumerate().find_map(|(i, l)| {
        let n = l.strip_prefix("dcl_temps ")?;
        n.bytes().all(|b| b.is_ascii_digit()).then(|| n.parse().ok().map(|n| (i, n)))?
    })
}

/// `mov o1.xyzw, rC.xyzw`, the move of the ground colour into its G-buffer target: `rC`.
pub(super) fn colour_move(line: &str) -> Option<&str> {
    line.strip_prefix("mov o1.xyzw, ")?.strip_suffix(".xyzw").filter(|r| is_register(r))
}

/// The declaration of IniParams, the texture 3DMigoto binds at `t120`.
pub(super) const T120_DECL: &str = "dcl_resource_texture1d (float,float,float,float) t120";

/// `dp3 rX.y, rN.xyzx, cb1[276].xyzx`: the normal's encoding: its line and N, the normal before it
/// is encoded.
pub(super) fn encode_of(lines: &[String]) -> Option<(usize, String)> {
    lines.iter().enumerate().find_map(|(i, l)| {
        let rest = l.strip_prefix("dp3 ")?;
        let parts: Vec<&str> = rest.split(", ").collect();
        let [dest, normal, light] = parts.as_slice() else { return None };
        (dest.strip_suffix(".y").is_some_and(is_register) && *light == "cb1[276].xyzx").then_some(())?;
        normal.strip_suffix(".xyzx").filter(|r| is_register(r)).map(|r| (i, r.to_string()))
    })
}

/// Whether the line writes the rgb of the register `src`.
pub(super) fn changes_colour(l: &str, src: &str) -> bool {
    l.split_once(' ').is_some_and(|(op, rest)| {
        !op.is_empty() && op.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && rest.strip_prefix(src).and_then(|r| r.strip_prefix('.')).is_some_and(|r| r.starts_with(['x', 'y', 'z']))
    })
}

/// The ground shader's `tint` with the ground detail on top: layers of colour and relief from
/// the textures of `ground_detail`, picked by the ground type (`x514`). `asm` is a tinted ground
/// shader ([`tint`]'s result); the block from [`GROUND_DETAIL`] goes in just before the normal
/// is encoded (`dp3 rN.y, rM.xyzx, cb1[276].xyzx`). Port of `ground_tint.detail`, whose
/// docstring says how it works.
pub fn detail(asm: &str) -> Result<String, String> {
    const MARKER: &str = "// EDCAS planet ground tint";
    const NOT_TINTED: &str = "detail goes on a tinted ground shader (run tint first)";
    let mut lines = asm_lines(asm);

    let colour = lines.iter().enumerate().find_map(|(i, l)| colour_move(l).map(|r| (i, r.to_string())));
    let marker = lines.iter().position(|l| l.starts_with(MARKER));
    let (Some((temps_line, n)), Some((colour_line, src)), Some(_), Some((encode_line, normal))) = (dcl_temps(&lines), colour, marker, encode_of(&lines)) else {
        return Err(NOT_TINTED.into());
    };
    // From the encoding to the move into o1 nothing may change the colour's rgb.
    if lines[encode_line..colour_line.max(encode_line)].iter().any(|l| changes_colour(l, &src)) {
        return Err(format!("the ground colour {src} changes after the normal is encoded; the game may have changed the shader"));
    }

    let mut filled = GROUND_DETAIL.to_string();
    for (i, name) in DETAIL_NAMES.chars().enumerate() {
        filled = filled.replace(&format!("{{{name}}}"), &format!("r{}", n + i as u32));
    }
    let filled = filled.replace("{src}", &src).replace("{normal}", &normal);
    let (declarations, block): (Vec<&str>, Vec<&str>) = filled.lines().partition(|l| l.starts_with("dcl_"));
    check_operands(&block)?;

    let Some(t120_line) = lines.iter().position(|l| l == T120_DECL) else { return Err(NOT_TINTED.into()) };
    // The later lines first, so the earlier ones' indexes stay right.
    lines.splice(encode_line..encode_line, block.iter().map(|l| l.to_string()));
    lines[temps_line] = format!("dcl_temps {}", n + DETAIL_TEMPS);
    lines.splice(t120_line..t120_line, declarations.iter().map(|l| l.to_string()));
    // The sun's direction's buffer ([`SUN_COPY_DECLARATION`]), after the shader's own; the earliest place, so last.
    let last_buffer = lines.iter().rposition(|l| l.starts_with("dcl_constantbuffer "));
    let (Some(last_buffer), false) = (last_buffer, lines.iter().any(|l| l == SUN_COPY_DECLARATION)) else {
        return Err("the ground shader has no constant buffer, or a cb11 of its own; the game may have changed it".into());
    };
    lines.insert(last_buffer + 1, SUN_COPY_DECLARATION.to_string());
    Ok(lines.join("\n"))
}

/// The declaration of the sun pass's `cb2` as it was at that pass's last draw (`edcas.ini` copies it into
/// `ResourceEdcasSunCb2` and binds it at `cb11` on the ground shaders; Elite's shaders use `cb0` to
/// `cb5`): its row 42 is the direction the sunlight travels, which the relief's shadows are cast along
/// ([`GROUND_DETAIL`]). The frame's `cb1[4]` is the same direction in most frames, but Elite's ground
/// shaders never read that row, and about once a second it holds something else in the ground pass for
/// a frame (2026-11-19, `README-ELITE.md` "Sunset"); the detail reads it only while there is no copy.
/// `ground_tint.py` `SUN_COPY_DECLARATION`.
pub(super) const SUN_COPY_DECLARATION: &str = "dcl_constantbuffer CB11[43], immediateIndexed";

/// Ice's index of refraction 1.31 gives F0 = ((n - 1) / (n + 1))^2 = 0.018; the game's own F0
/// (0.04 on rock) is blended towards it.
pub(super) const ICE_F0: f32 = 0.018;
/// The roughness of polished ice when `y520` is 0 (Elite's perceptual one, `README-ELITE.md`,
/// "Deferred lighting").
pub(super) const ICE_ROUGHNESS: f32 = 0.5;
/// The sparkle (`ground_tint.py`, `SPARKLE_*`, whose comment says how it works).
pub(super) const SPARKLE_CELL: f64 = 0.02;
pub(super) const SPARKLE_TILT: f64 = 0.7;
pub(super) const SPARKLE_CONE: f64 = 0.054;
pub(super) const SPARKLE_ROUGHNESS: f64 = 0.45;
pub(super) const SPARKLE_F0: f64 = 0.02;
pub(super) const SPARKLE_LEVEL_MAX: f64 = 20.0;
pub(super) const SPARKLE_DOT_FOOTPRINTS: f64 = 3.0;
pub(super) const SPARKLE_DOT_MIN: f64 = 0.3;
pub(super) const SPARKLE_FADE_START: f64 = 0.03;
pub(super) const SPARKLE_FADE_END: f64 = 0.25;
pub(super) const HASH_LEVEL: u32 = 0x1656_67b1;
pub(super) const HASH_MULTIPLIERS: [u32; 4] = [0x9e37_79b1, 0x85eb_ca6b, 0xc2b2_ae35, 0x27d4_eb2f];
pub(super) const HASH_SALTS: [u32; 3] = [0x0000_0000, 0x68e3_1da4, 0xb529_7a4d];
pub(super) const HASH_ROUNDS: [u32; 2] = [0x7feb_352d, 0x846c_a68b];

/// The sparkle's assembly (port of `ground_tint.sparkle_lines`): `a.x` is the sparkle's weight, `b.x` the
/// roughness so far, `normal` the world normal; `d` to `i` are scratch registers, `d.y` leaves the
/// sum of the glint weights (the y511 = 7 view).
pub(super) fn sparkle_lines(a: &str, b: &str, d: &str, e: &str, f: &str, g: &str, h: &str, i: &str, normal: &str) -> Vec<String> {
    let k = HASH_MULTIPLIERS.iter().map(|v| format!("0x{v:08x}")).collect::<Vec<_>>().join(", ");
    let salts = HASH_SALTS.iter().map(|v| format!("0x{v:08x}")).chain(["0x00000000".to_string()]).collect::<Vec<_>>().join(", ");
    let mix: Vec<String> = HASH_ROUNDS.iter().map(|v| format!("0x{v:08x}, 0x{v:08x}, 0x{v:08x}, 0")).collect();
    let scale = format!("{:.9E}", 2.0 / 4_294_967_296.0);
    let tilt = format!("{SPARKLE_TILT:.6}");

    // One level's cells: d.x its level, d.z its cells per metre; its glints go into the normal and
    // the roughness by their weight (1 - h.y for the finer level, h.y for the coarser).
    let cell_pass = |second: bool| -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        if second {
            v.push(format!("  add {d}.x, {d}.x, l(1.000000)"));
        }
        v.extend([
            format!("  exp {d}.z, -{d}.x"),
            format!("  mul {d}.z, {d}.z, l({:.6})", 1.0 / SPARKLE_CELL),
            format!("  mul {e}.xy, v1.xyxx, cb2[0].xxxx"),
            format!("  mul {e}.xy, {e}.xyxx, {d}.zzzz"),
            format!("  round_ni {f}.xy, {e}.xyxx"),
            format!("  add {e}.xy, {e}.xyxx, -{f}.xyxx"),
            format!("  add {e}.xy, {e}.xyxx, l(-0.500000, -0.500000, 0.000000, 0.000000)"),
            format!("  dp2 {i}.w, {e}.xyxx, {e}.xyxx"),
            format!("  mul {g}.w, {h}.x, {d}.z"),
            format!("  mul {g}.w, {g}.w, l({SPARKLE_DOT_FOOTPRINTS:.6})"),
            format!("  max {g}.w, {g}.w, l({SPARKLE_DOT_MIN:.6})"),
            format!("  mul {g}.w, {g}.w, {g}.w"),
            // The dot's weight: a dome (1 - d² / r²)², 1 at the cell's centre, 0 at the disc's edge (a hard
            // inside-or-not made 2 to 3 pixel squares with the anti-aliasing off, 2026-11-09).
            format!("  div {i}.w, {i}.w, {g}.w"),
            format!("  add {i}.w, -{i}.w, l(1.000000)"),
            format!("  max {i}.w, {i}.w, l(0.000000)"),
            format!("  mul {i}.w, {i}.w, {i}.w"),
            format!("  ftoi {e}.xy, {f}.xyxx"),
            format!("  ftoi {e}.zw, cb2[1].xxxy"),
            format!("  imul null, {e}.xyzw, {e}.xyzw, l({k})"),
            format!("  xor {e}.x, {e}.x, {e}.y"),
            format!("  xor {e}.x, {e}.x, {e}.z"),
            format!("  xor {e}.x, {e}.x, {e}.w"),
            format!("  ftoi {g}.w, {d}.x"),
            format!("  imul null, {g}.w, {g}.w, l(0x{HASH_LEVEL:08x})"),
            format!("  xor {e}.x, {e}.x, {g}.w"),
            format!("  iadd {f}.xyz, {e}.xxxx, l({salts})"),
            format!("  ushr {g}.xyz, {f}.xyzx, l(16, 16, 16, 0)"),
            format!("  xor {f}.xyz, {f}.xyzx, {g}.xyzx"),
            format!("  imul null, {f}.xyz, {f}.xyzx, l({})", mix[0]),
            format!("  ushr {g}.xyz, {f}.xyzx, l(15, 15, 15, 0)"),
            format!("  xor {f}.xyz, {f}.xyzx, {g}.xyzx"),
            format!("  imul null, {f}.xyz, {f}.xyzx, l({})", mix[1]),
            format!("  ushr {g}.xyz, {f}.xyzx, l(16, 16, 16, 0)"),
            format!("  xor {f}.xyz, {f}.xyzx, {g}.xyzx"),
            format!("  utof {f}.xyz, {f}.xyzx"),
            format!("  mad {f}.xyz, {f}.xyzx, l({scale}, {scale}, {scale}, 0.000000), l(-1.000000, -1.000000, -1.000000, 0.000000)"),
            format!("  dp3 {e}.x, {normal}.xyzx, {normal}.xyzx"),
            format!("  rsq {e}.x, {e}.x"),
            format!("  mul {g}.xyz, {normal}.xyzx, {e}.xxxx"),
            format!("  mad {f}.xyz, {f}.xyzx, l({tilt}, {tilt}, {tilt}, 0.000000), {g}.xyzx"),
            format!("  dp3 {e}.x, {f}.xyzx, {f}.xyzx"),
            format!("  rsq {e}.x, {e}.x"),
            format!("  mul {f}.xyz, {f}.xyzx, {e}.xxxx"),
            format!("  dp3 {e}.x, v3.xyzx, v3.xyzx"),
            format!("  rsq {e}.x, {e}.x"),
            format!("  mul {i}.xyz, v3.xyzx, -{e}.xxxx"),
            format!("  add {i}.xyz, {i}.xyzx, -cb1[4].xyzx"),
            format!("  dp3 {e}.x, {i}.xyzx, {i}.xyzx"),
            format!("  rsq {e}.x, {e}.x"),
            format!("  mul {i}.xyz, {i}.xyzx, {e}.xxxx"),
            format!("  dp3 {e}.x, {f}.xyzx, {i}.xyzx"),
            format!("  mul {e}.y, {h}.z, {h}.z"),
            format!("  mad {e}.y, {e}.y, l({:.9}), l(1.000000)", -SPARKLE_CONE * SPARKLE_CONE / 2.0),
            format!("  ge {e}.x, {e}.x, {e}.y"),
            format!("  and {e}.x, {e}.x, {d}.w"),
            format!("  mul {e}.x, {e}.x, {i}.w"),
            if second { format!("  mov {e}.y, {h}.y") } else { format!("  add {e}.y, -{h}.y, l(1.000000)") },
            format!("  mul {e}.x, {e}.x, {e}.y"),
            format!("  add {d}.y, {d}.y, {e}.x"),
            format!("  add {f}.xyz, {i}.xyzx, -{g}.xyzx"),
            format!("  mad {f}.xyz, {f}.xyzx, {e}.xxxx, {g}.xyzx"),
            format!("  dp3 {e}.y, {f}.xyzx, {f}.xyzx"),
            format!("  rsq {e}.y, {e}.y"),
            format!("  mul {normal}.xyz, {f}.xyzx, {e}.yyyy"),
            format!("  add {e}.y, -{b}.x, l({SPARKLE_ROUGHNESS:.6})"),
            format!("  mad {b}.x, {e}.x, {e}.y, {b}.x"),
        ]);
        v
    };

    let mut lines = vec![
        "// EDCAS sparkle: z520 (0 = off, the default; above 0 = on: 1 the cone of facets that glint as built, more widens it)".to_string(),
        format!("ld_indexable(texture1d)(float,float,float,float) {h}.xyzw, l(520, 0, 0, 0), t120.xyzw"),
        format!("ge {h}.w, l(0.000000), {h}.z"),
        format!("deriv_rtx_fine {d}.xyz, v3.xyzx"),
        format!("deriv_rty_fine {e}.xyz, v3.xyzx"),
        format!("dp3 {d}.w, {d}.xyzx, {d}.xyzx"),
        format!("dp3 {e}.w, {e}.xyzx, {e}.xyzx"),
        format!("max {d}.w, {d}.w, {e}.w"),
        format!("sqrt {h}.x, {d}.w"),
        format!("movc {d}.w, {h}.w, l(0.000000), {a}.x"),
        format!("mul {f}.xyz, {d}.yzxy, {e}.zxyz"),
        format!("mad {f}.xyz, -{d}.zxyz, {e}.yzxy, {f}.xyzx"),
        format!("dp3 {f}.x, {f}.xyzx, {f}.xyzx"),
        format!("sqrt {f}.x, {f}.x"),
        format!("log {f}.x, {f}.x"),
        format!(
            "mad_sat {f}.x, {f}.x, l({:.6}), l({:.6})",
            -0.5 / (SPARKLE_FADE_END / SPARKLE_FADE_START).log2(),
            SPARKLE_FADE_END.log2() / (SPARKLE_FADE_END / SPARKLE_FADE_START).log2()
        ),
        format!("mul {d}.w, {d}.w, {f}.x"),
        format!("mov {d}.y, l(0.000000)"),
        format!("lt {e}.x, l(0.000000), {d}.w"),
        format!("if_nz {e}.x"),
        format!("  mul {e}.x, {h}.x, l({:.6})", 1.0 / SPARKLE_CELL),
        format!("  max {e}.x, {e}.x, l(1.000000)"),
        format!("  log {e}.x, {e}.x"),
        format!("  min {e}.x, {e}.x, l({SPARKLE_LEVEL_MAX:.6})"),
        format!("  round_ni {d}.x, {e}.x"),
        format!("  add {h}.y, {e}.x, -{d}.x"),
    ];
    lines.extend(cell_pass(false));
    lines.extend(cell_pass(true));
    lines.push("endif".to_string());
    lines
}

/// The ground shader with the ice gloss: on the ground types of ice and frost (2 and 3, `x514`)
/// the G-buffer's roughness `o0.x` and Fresnel F0 `o2.x` are blended from the game's towards a
/// low roughness and ice's F0, so Elite's own deferred lighting draws the sun's and the probes'
/// specular light. IniParams row 20: `x` strength (0 = 1, under 0 = off), `y` the roughness of
/// polished ice (0 = [`ICE_ROUGHNESS`]). `asm` is [`detail`]'s result; the block goes just before
/// the normal is encoded. Port of `ground_tint.gloss`, whose docstring says more.
pub fn gloss(asm: &str) -> Result<String, String> {
    const UNKNOWN: &str = "gloss goes on a ground shader with the tint and the detail (it needs the roughness 'max o0.x, rN.w, l(0.001)' and the normal's encoding); the game may have changed it";
    let mut lines = asm_lines(asm);

    // `max o0.x, rM.w, l(0.001000)`: M holds the game's roughness.
    let rough = lines.iter().find_map(|l| {
        let r = l.strip_prefix("max o0.x, ")?.strip_suffix(".w, l(0.001000)")?;
        is_register(r).then(|| r.to_string())
    });
    // `mov o2.xyzw, rK.xyzw` or `.xywz`: K.xy is the F0 (d02d950e3f3134c6, 333d2d35355b0a99); the
    // other shader writes o2.xy itself.
    let copy = lines.iter().find_map(|l| {
        let r = l.strip_prefix("mov o2.xyzw, ")?;
        let r = r.strip_suffix(".xyzw").or_else(|| r.strip_suffix(".xywz"))?;
        is_register(r).then(|| r.to_string())
    });
    // The normal's encoding (its register is the world normal, which the sparkle changes).
    let (Some((_, n)), Some(rough), Some((_, normal)), true) = (dcl_temps(&lines), rough, encode_of(&lines), asm.contains("t120")) else {
        return Err(UNKNOWN.into());
    };
    // The ground colour (after the tint), which the debug views paint.
    let Some(colour) = lines.iter().find_map(|l| colour_move(l).map(str::to_string)) else {
        return Err("gloss: the move of the ground colour into o1 is missing".into());
    };
    let r = |m: u32| format!("r{}", n + m);
    let (a, b, c, d, e, f, g, h, i, o) = (r(0), r(1), r(2), r(3), r(4), r(5), r(6), r(7), r(8), r(9));
    // The snow crust (the detail's mask, the register its comment line names) is matte: the broad gloss (the sheen lobe)
    // only where the ice is polished, its weight in b.z; the sparkle's glints (a.x: strength and ice types) are not times 1 - mask.
    let crust = lines.iter().find_map(|l| l.strip_prefix("// EDCAS crust mask: ")?.strip_suffix(".x").filter(|r| is_register(r)).map(str::to_string));
    let crust_lines: Vec<String> = crust.map(|r| vec![format!("add {b}.y, -{r}.x, l(1.000000)"), format!("mul {b}.z, {a}.x, {b}.y")]).unwrap_or_else(|| vec![format!("mov {b}.z, {a}.x")]);
    // The detail's surface (its comment line names the register; `ground_tint.py` OCCLUSION, STONE_SMOOTH): the
    // roughness's factor on what the game and the ice gloss made, and the occlusion's on `o2.w`, wherever the
    // shader writes that: the component the whole move takes for it (`z` when the move is `.xywz`), or, in the
    // shader that writes `o2.w` itself long before the detail, the product kept in `o.x` and written by the block.
    let surface = lines.iter().find_map(|l| l.strip_prefix("// EDCAS detail surface: ")?.split_once(".x the occlusion").map(|(r, _)| r).filter(|r| is_register(r)).map(str::to_string));
    let mut own_occlusion = false;
    if let Some(x) = &surface {
        let whole = lines.iter().position(|l| {
            l.strip_prefix("mov o2.xyzw, ").and_then(|r| r.strip_suffix(".xyzw").or_else(|| r.strip_suffix(".xywz"))).is_some_and(is_register)
        });
        let own = lines.iter().position(|l| l.strip_prefix("mul o2.w, ").is_some_and(|rest| rest.split(", ").count() == 2 && rest.split(", ").all(|t| t.split_once('.').is_some_and(|(r, c)| is_register(r) && c.len() == 1))));
        match (whole, own) {
            (Some(at), _) => {
                let reg = lines[at]["mov o2.xyzw, ".len()..].split('.').next().unwrap_or_default().to_string();
                let c = if lines[at].ends_with(".xywz") { 'z' } else { 'w' };
                lines.insert(at, format!("mul {reg}.{c}, {reg}.{c}, {x}.x"));
            }
            (None, Some(at)) => {
                lines[at] = format!("mul {o}.x, {}", &lines[at]["mul o2.w, ".len()..]);
                own_occlusion = true;
            }
            _ => return Err("gloss: no write of the occlusion o2.w that it knows; the game may have changed the shader".into()),
        }
    }
    let (Some((temps_line, _)), Some((encode_line, _))) = (dcl_temps(&lines), encode_of(&lines)) else { return Err(UNKNOWN.into()) };
    let (game, dest) = match copy {
        Some(r) => (r.clone(), format!("{r}.xy")),
        None => {
            // The shader writes o2.xy itself, in the branches of its own gloss path (a `mad` and a
            // `mov`): the game's F0 goes to c instead, and the block blends from it into o2.xy.
            let mut count = 0;
            for l in lines.iter_mut() {
                let body = l.trim_start();
                let indent = l.len() - body.len();
                if let Some(op) = ["mad", "mov"].into_iter().find(|op| body.strip_prefix(*op).is_some_and(|r| r.starts_with(" o2.xy, "))) {
                    *l = format!("{}{op} {c}.xy, {}", &l[..indent], &body[op.len() + " o2.xy, ".len()..]);
                    count += 1;
                }
            }
            if count == 0 {
                return Err("gloss: no write of o2.xy to redirect; the game may have changed the shader".into());
            }
            (c.clone(), "o2.xy".to_string())
        }
    };
    let ice = format!("{ICE_F0:.6}");
    let block = [
        "// EDCAS ground gloss: x520 strength (0 = 1, under 0 = off), y520 roughness of polished ice (0 = 0.5); ground types 2, 3 only".to_string(),
        format!("ld_indexable(texture1d)(float,float,float,float) {a}.xyzw, l(520, 0, 0, 0), t120.xyzw"),
        format!("ld_indexable(texture1d)(float,float,float,float) {b}.xyzw, l(514, 0, 0, 0), t120.xyzw"),
        format!("ge {a}.z, {b}.x, l(1.500000)"),
        format!("lt {a}.w, {b}.x, l(3.500000)"),
        format!("and {a}.z, {a}.z, {a}.w"),
        format!("eq {b}.y, {a}.x, l(0.000000)"),
        format!("movc {a}.x, {b}.y, l(1.000000), {a}.x"),
        format!("max {a}.x, {a}.x, l(0.000000)"),
        format!("movc {a}.x, {a}.z, {a}.x, l(0.000000)"),
        "@crust".to_string(),
        format!("eq {b}.y, {a}.y, l(0.000000)"),
        format!("movc {a}.y, {b}.y, l({ICE_ROUGHNESS:.6}), {a}.y"),
        format!("add {b}.x, {a}.y, -{rough}.w"),
        format!("mad {b}.x, {b}.z, {b}.x, {rough}.w"),
        "@roughness".to_string(),
        "@sparkle".to_string(),
        format!("mov {a}.x, {b}.z"),
        // Specular anti-aliasing (ground_tint.py `specular_aa`, SPEC_AA_*, client 0.43.207): the roughness widened by the spread of the normal
        // over the pixel, on the ice types: the detail's relief made single pixels flash where the low sun mirrors.
        format!("deriv_rtx_fine {e}.xyz, {normal}.xyzx"),
        format!("deriv_rty_fine {f}.xyz, {normal}.xyzx"),
        format!("dp3 {e}.x, {e}.xyzx, {e}.xyzx"),
        format!("dp3 {e}.y, {f}.xyzx, {f}.xyzx"),
        format!("add {e}.x, {e}.x, {e}.y"),
        format!("mul {e}.x, {e}.x, l(0.500000)"),
        format!("min {e}.x, {e}.x, l(0.180000)"),
        format!("ld_indexable(texture1d)(float,float,float,float) {f}.xyzw, l(514, 0, 0, 0), t120.xyzw"),
        format!("ge {f}.y, {f}.x, l(1.500000)"),
        format!("lt {f}.z, {f}.x, l(3.500000)"),
        format!("and {f}.y, {f}.y, {f}.z"),
        "@lowered".to_string(),
        format!("and {e}.x, {e}.x, {f}.y"),
        format!("mul {e}.y, {b}.x, {b}.x"),
        format!("mul {e}.y, {e}.y, {e}.y"),
        format!("add_sat {e}.y, {e}.y, {e}.x"),
        format!("sqrt {e}.y, {e}.y"),
        format!("sqrt {e}.y, {e}.y"),
        format!("max {b}.x, {b}.x, {e}.y"),
        format!("max o0.x, {b}.x, l(0.001000)"),
        // The glints' F0 (SPARKLE_F0) in place of the game's where a glint is (d.y, the sum of their weights).
        format!("mad_sat {e}.x, {d}.y, l(1.000000), l(0.000000)"),
        format!("add {e}.y, l({SPARKLE_F0:.6}), -{game}.x"),
        format!("mad {game}.xy, {e}.xxxx, {e}.yyyy, {game}.xyxx"),
        // F0: the game's own (rock's term included) towards ice's, by the strength; 0 = the game's.
        format!("add {b}.yz, l(0.000000, {ice}, {ice}, 0.000000), -{game}.xxyx"),
        format!("mad {dest}, {a}.xxxx, {b}.yzyy, {game}.xyxx"),
        "@occlusion".to_string(),
        // Debug views (y511 = 7: white where a glint's weight is above 0, y511 = 8: the sparkle's weight as
        // grey), painted into the ground colour.
        format!("ld_indexable(texture1d)(float,float,float,float) {e}.xyzw, l(511, 0, 0, 0), t120.xyzw"),
        format!("eq {f}.x, {e}.y, l(7.000000)"),
        format!("lt {f}.y, l(0.000000), {d}.y"),
        format!("and {f}.x, {f}.x, {f}.y"),
        format!("movc {colour}.xyz, {f}.xxxx, l(1.000000, 1.000000, 1.000000, 0.000000), {colour}.xyzx"),
        format!("eq {f}.x, {e}.y, l(8.000000)"),
        format!("movc {colour}.xyz, {f}.xxxx, {d}.wwww, {colour}.xyzx"),
    ];
    let at = block.iter().position(|l| l == "@crust").expect("the crust marker");
    let mut block = block.to_vec();
    block.splice(at..=at, crust_lines);
    // The surface's three lines, where there is one: the roughness's factor, the anti-aliasing where it is lowered, the kept occlusion.
    for (marker, line) in [
        ("@roughness", surface.as_ref().map(|x| format!("mul {b}.x, {b}.x, {x}.y"))),
        ("@lowered", surface.as_ref().map(|x| format!("or {f}.y, {f}.y, {x}.z"))),
        ("@occlusion", surface.as_ref().filter(|_| own_occlusion).map(|x| format!("mul o2.w, {o}.x, {x}.x"))),
    ] {
        let at = block.iter().position(|l| l == marker).expect("the surface's marker");
        block.splice(at..=at, line);
    }
    let at = block.iter().position(|l| l == "@sparkle").expect("the sparkle marker");
    block.splice(at..=at, sparkle_lines(&a, &b, &d, &e, &f, &g, &h, &i, &normal));
    let refs: Vec<&str> = block.iter().map(String::as_str).collect();
    check_operands(&refs)?;
    lines.splice(encode_line..encode_line, block);
    lines[temps_line] = format!("dcl_temps {}", n + 10);
    Ok(lines.join("\n"))
}

/// The farthest ground the terrain mask holds as ground, metres: the dust's far drift ends at 15 km, and
/// the sun pass's sunset is for ground a few hundred metres off.
pub(super) const MASK_FAR_M: f32 = 60000.0;

/// The ground shader with the terrain mask: it also writes its distance from the camera
/// (metres, the length of the camera-relative position `v3`, at most [`MASK_FAR_M`]) to `o4.x`,
/// which 3DMigoto binds next to Elite's four G-buffer outputs. The dust takes a pixel for ground
/// only where that distance is the depth buffer's, which also holds the ships and the SRV. The sun
/// pass reads it too, for the sunset on the ground ([`sunset_block`]; worked out here, with a second
/// channel, from client 0.43.151 to 0.43.234, which lost the whole ground's sunlight for a frame about
/// once a second). `asm` is [`detail`]'s result. Port of `ground_tint.mask`, whose docstring says more.
pub fn mask(asm: &str) -> Result<String, String> {
    const UNKNOWN: &str = "the terrain mask goes on a tinted ground shader with outputs o0 to o3 and the position v3; the game may have changed it";
    let mut lines = asm_lines(asm);

    let outputs: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.starts_with("dcl_output ")).map(|(i, _)| i).collect();
    let names: Vec<&str> = outputs.iter().filter_map(|&i| lines[i]["dcl_output ".len()..].split('.').next()).collect();
    let position = lines.iter().any(|l| l.starts_with("dcl_input_ps linear v3.xyz"));
    // The move of the ground colour into o1 (after the tint's marker: the tint is in).
    let alpha = lines.iter().position(|l| l.starts_with("// EDCAS planet ground tint")).and_then(|m| {
        lines[m..].iter().position(|l| colour_move(l).is_some()).map(|i| m + i)
    });
    let (Some((temps_line, n)), Some(alpha_line), true, ["o0", "o1", "o2", "o3"]) = (dcl_temps(&lines), alpha, position, names.as_slice()) else {
        return Err(UNKNOWN.into());
    };
    let r = format!("r{n}");

    // The later lines first, so the earlier ones' indexes stay right.
    let write = [
        "// EDCAS terrain mask: this ground's distance from the camera (m), for the dust and the sunset".to_string(),
        format!("dp3 {r}.x, v3.xyzx, v3.xyzx"),
        format!("sqrt {r}.x, {r}.x"),
        format!("min o4.x, {r}.x, l({MASK_FAR_M:.6})"),
    ];
    lines.splice(alpha_line + 1..alpha_line + 1, write);
    lines[temps_line] = format!("dcl_temps {}", n + 1);
    lines.insert(outputs[outputs.len() - 1] + 1, "dcl_output o4.x".to_string());
    Ok(lines.join("\n"))
}

/// The ground shader as EDCAS installs it: tint, detail, gloss, terrain mask. Port of `ground_tint.patch`.
pub fn patch(asm: &str) -> Result<String, String> {
    tint(asm).and_then(|t| detail(&t)).and_then(|d| gloss(&d)).and_then(|g| mask(&g))
}

/// Whether `s` is a temporary register, `r` and digits.
pub(super) fn is_register(s: &str) -> bool {
    s.strip_prefix('r').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

/// Every operand of the generated assembly is a register or a literal: a name that was not
/// filled in (or a value formatted in its place) fails here, not in the game, where 3DMigoto
/// falls back to Elite's shader without a word on screen (2026-10-29). As `check_operands` in
/// `ground_tint.py`.
pub(super) fn check_operands(lines: &[&str]) -> Result<(), String> {
    let operand_ok = |o: &str| {
        let o = o.strip_prefix('-').unwrap_or(o);
        let o = o.strip_prefix('|').unwrap_or(o);
        let o = o.strip_prefix('-').unwrap_or(o);
        let o = o.strip_suffix('|').unwrap_or(o);
        let (reg, swizzle) = match o.split_once('.') {
            Some((r, s)) => (r, Some(s)),
            None => (o, None),
        };
        let digits = |d: &str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit());
        let register = reg == "null" || ['r', 'v', 'o', 't', 's'].iter().any(|p| reg.strip_prefix(*p).is_some_and(digits))
            || reg.strip_prefix("cb").and_then(|r| r.strip_suffix(']')).and_then(|r| r.split_once('[')).is_some_and(|(b, i)| digits(b) && digits(i));
        register && swizzle.is_none_or(|s| (1..=4).contains(&s.len()) && s.bytes().all(|b| matches!(b, b'x' | b'y' | b'z' | b'w')))
    };
    for line in lines.iter().map(|l| l.trim()).filter(|l| !l.starts_with("//") && l.contains(' ')) {
        let (_, operands) = line.split_once(' ').unwrap_or((line, ""));
        // Literals `l(...)` are one operand each.
        let mut flat = String::new();
        let mut rest = operands;
        while let Some(at) = rest.find("l(") {
            let end = rest[at..].find(')').map_or(rest.len(), |e| at + e + 1);
            flat.push_str(&rest[..at]);
            flat.push('l');
            rest = &rest[end..];
        }
        flat.push_str(rest);
        for operand in flat.split(',').map(str::trim) {
            if operand != "l" && !operand_ok(operand) {
                return Err(format!("bad operand {operand:?} in: {line}"));
            }
        }
    }
    Ok(())
}
