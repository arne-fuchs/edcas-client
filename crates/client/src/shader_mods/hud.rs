//! The HUD's colours: the copies of Elite's HUD panel, head-up and radar shaders that take the
//! colours EDCAS sets in `IniParams` (gauges, fades, accents, holograms), and how those copies
//! stand in the game folder. Port of `scripts/ed-shader/hud.py`.

use super::*;

/// Elite's HUD panel shader: it pastes sections of a ship's gauge textures onto the cockpit (game
/// 2026.11.09; `scripts/ed-shader/README-ELITE.md`, "The HUD"). [`hud`] makes the copy that
/// takes the HUD's colour and draws the gauges in colours of their own. This one shades the
/// panels by the cockpit's shadow maps; it drew every panel of `ed_frame171605`. `HUD_SHADER`
/// in `hud.py`.
pub const HUD_SHADER: &str = "3e934d97cbcd7307";

/// The panel shaders a HUD needs copies of: [`HUD_SHADER`], and the same paste without the shadow
/// maps, which the game drew the panels with instead in a session of 2026-11-17 (a ship landed
/// in the dark; the shadowed one was not even created). A copy of one alone leaves the panels
/// Elite's whenever the game takes the other. `HUD_PANEL_SHADERS` in `hud.py`.
pub const HUD_PANEL_SHADERS: [&str; 2] = [HUD_SHADER, "5f6c54ac955ba85a"];

/// More versions of the panel shader, copied where the game has exported them and not waited
/// for: the paste with blocks of the panel shifted by `cb2[10].w` and a tint `cb2[10].xyz` by
/// `v1.w` (a panel that glitches; not seen drawing yet), in two versions; and the paste without the
/// shadow maps with a ghost trail of 2 samples instead of 8 (`e32e69ee30c36af6`), which drew every
/// panel of the RX 5700 XT test game on 2026-12-07 (a lower graphics setting). `HUD_PANEL_EXTRA` in
/// `hud.py`.
///
/// Each of the four has a sister for every quality of the trail (2, 4 or 8 samples); the last seven
/// here are those that were missing until 0.43.563, six of them computed, not seen (`hud.py`).
pub const HUD_PANEL_EXTRA: [&str; 10] = [
    "d342807ea4fbaa15", "b658b568d7f0c055", "e32e69ee30c36af6", "f2ce89f2c5d390ce", "ebed67c312fe5192", "f39f4dd04a52b795", "4944713475d87cdb", "d9ebd1a2719aac4a",
    "6295f0aa91b880ab", "2829a590178d5e8e",
];

/// Whether `hash` is one of the panel shaders ([`HUD_PANEL_SHADERS`], [`HUD_PANEL_EXTRA`]).
pub(super) fn is_panel_shader(hash: &str) -> bool {
    HUD_PANEL_SHADERS.contains(&hash) || HUD_PANEL_EXTRA.contains(&hash)
}

/// The other shaders of a ship's HUD that take the HUD's colour ([`hud`]): the head-up lines (the
/// pitch ladder, the reticle), the radar's disc (and the icons drawn with it), the radar's rings.
/// Told apart in a RenderDoc replay with each shader's output painted one colour
/// (`ed_frame171605`, 2026-11-16); the contacts on the radar and the two holograms are other
/// shaders and keep Elite's colours. And two more of the radar, which draw its rings and lines in
/// supercruise after a jump (`ed_frame311038`, 2026-11-18: the radar orange under a white setting,
/// drawn by these two). `HUD_COLOUR_SHADERS` in `hud.py`.
/// The radar's six are game 4.5.0.0's hashes since client 0.43.383 (`hud.py` names the old ones).
pub const HUD_COLOUR_SHADERS: [&str; 8] = ["1a696e8bae6eec02", "d1acf9cb9a382c30", "ea7ceb2349174cb3", "bbe4f816b6316498", "b4453046bcdf14b0", HUD_CONTACT_SHADERS[0], HUD_CONTACT_SHADERS[1], HUD_CONTACT_SHADERS[2]];

/// The radar's contacts (`ed_frame311038`, 2026-11-19, each shader replayed alone with its colours
/// swapped): the own ship's marker, a contact's icon, a body's glyph and its stalk. They take the
/// radar's colour too, except where Elite draws a contact red, its mark of a hostile ship: there the
/// copy keeps Elite's colour ([`HOSTILE_RED`]). `HUD_CONTACT_SHADERS` in `hud.py`.
pub const HUD_CONTACT_SHADERS: [&str; 3] = ["7719080073339c77", "ca600f282e155320", "98538e0a393531a5"];

/// A contact is Elite's hostile red where its green and blue are both under this share of its red.
/// The neutral orange of `ed_frame311038`'s contacts has green at 0.134 of red; a hostile's red is
/// not measured yet. `HOSTILE_RED` in `hud.py`.
pub(super) const HOSTILE_RED: f32 = 0.07;

/// The row each of [`HUD_COLOUR_SHADERS`] reads its colour from (as [`HUD_ROW`] for the panels):
/// the head-up lines one, the radar's disc and rings one, so that each part of the HUD can be
/// turned or left Elite's by itself. `HUD_COLOUR_ROWS` in `hud.py`.
pub const HUD_COLOUR_ROWS: [u32; 8] = [542, 543, 543, 543, 543, 543, 543, 543];

/// The row of the panels' own colour (`y z w` that colour times how far the panels are taken
/// to it, each pixel as bright as Elite drew it; 0 0 0 none). `HUD_OWN_ROW` in `hud.py`.
pub const HUD_OWN_ROW: u32 = 544;

/// The same for each of [`HUD_COLOUR_SHADERS`]: the head-up lines' row, the radar's.
/// `HUD_OWN_ROWS` in `hud.py`.
pub const HUD_OWN_ROWS: [u32; 8] = [545, 546, 546, 546, 546, 546, 546, 546];

/// A part's own colour can fade into a second one across the picture. The fade's row is this
/// many after the part's own colour's (547 the panels, 548 the head-up lines, 549 the radar's
/// disc and rings): `x` the way (0 none, 1 from the picture's left edge to its right one, 2 from
/// its bottom to its top), `y z w` the second colour as the first is given. Only a copy made
/// with `fade` reads it ([`hud`]). `HUD_FADE_AFTER` in `hud.py`.
pub const HUD_FADE_AFTER: u32 = 3;

/// `cb1[331].zw`: one over the picture's width and height in pixels (the radar's disc reads a
/// texture of the picture at the pixel's place times it). `SCREEN` in `hud.py`.
pub(super) const HUD_SCREEN: u32 = 331;

/// Which part of the HUD the shader `hash` draws, in the order of
/// [`crate::settings::game_graphics::HudParts::list`]: the panels, the head-up lines, the radar.
pub fn hud_part(hash: &str) -> usize {
    match HUD_COLOUR_SHADERS.iter().position(|h| *h == hash) {
        Some(0) => 1,
        Some(_) => 2,
        None => 0,
    }
}

/// The row the copy of the HUD shader `hash` reads its part's own colour from. `own_row` in `hud.py`.
pub fn hud_own_row(hash: &str) -> u32 {
    HUD_COLOUR_SHADERS.iter().position(|h| *h == hash).map_or(HUD_OWN_ROW, |i| HUD_OWN_ROWS[i])
}

/// The row the copy of the HUD shader `hash` reads the HUD's colour from. `colour_row` in `hud.py`.
pub fn hud_colour_row(hash: &str) -> u32 {
    HUD_COLOUR_SHADERS.iter().position(|h| *h == hash).map_or(HUD_ROW, |i| HUD_COLOUR_ROWS[i])
}

/// A hologram of the ship's HUD that [`hologram`] gives a colour of its own.
pub struct Hologram {
    pub name: &'static str,
    /// The pixel shader that draws it (the same replay).
    pub shader: &'static str,
    /// Its IniParams row: y z w a colour of its own times how far it is taken to that.
    pub row: u32,
}

/// The holograms, as `HOLOGRAMS` in `hud.py`: the ship's, right of the radar, and the target's,
/// left of it.
pub const HOLOGRAMS: [Hologram; 2] = [Hologram { name: "ship", shader: "c99fe0e26fb7d976", row: 540 }, Hologram { name: "target", shader: "b8091a679addbe1b", row: 541 }];

/// The first words of the blocks [`hud`] and [`hologram`] add: how EDCAS's copy of a HUD shader is
/// told from another mod's file of the same name (EDHM replaces all of them with its own).
pub(super) const HUD_MARKER: &str = "// EDCAS HUD";
/// The same of client 0.43.187 and 0.43.188, whose copy had the fuel bar's spectrum alone.
pub(super) const OLD_HUD_MARKER: &str = "// EDCAS fuel bar spectrum";

/// The lower right panel's texture among the panels the HUD shader pastes: its size at
/// 3440 × 1440, and its width over its height, which is how it is told from the others. EDHM
/// tells it the same way.
pub(super) const PANEL: (f64, f64) = (1466.0, 1200.0);
pub(super) const PANEL_ASPECT: (f64, f64) = (1.2, 1.3);
/// The hue at the violet end, in sixths of the colour circle (0 red, 1 yellow, 2 green, 3 cyan,
/// 4 blue): 4.5 is violet, 270 degrees.
pub(super) const HUE_SPAN: f64 = 4.5;
/// How far what Elite draws in its second colour goes to white.
pub(super) const PALE: f32 = 0.65;
/// The IniParams row of the HUD's colour: x the turn of the hue in degrees, y the brightness
/// over Elite's.
pub const HUD_ROW: u32 = 534;

/// A gauge of the lower right panel that [`hud`] can colour.
pub struct Gauge {
    pub name: &'static str,
    /// Its IniParams row: x how far it is taken to the spectrum, y z w a colour of its own times
    /// how far it is taken to that.
    pub row: u32,
    /// The rectangles that hold it and the ones cut out of those: left, top, right, bottom in
    /// pixels of the panel's texture ([`PANEL`]), measured in `ed_frame171605`.
    pub(super) inside: &'static [[f64; 4]],
    pub(super) outside: &'static [[f64; 4]],
    /// The red end and the violet end of its spectrum, in the same pixels.
    pub(super) red: (f64, f64),
    pub(super) violet: (f64, f64),
    /// Whether what Elite draws in its second colour (blue against the fill's orange) is made pale.
    pub(super) pale: bool,
}

/// A gauge's own colour can fade into a second one along the gauge, straight or through a
/// third half way (the power distributor green at the bottom, orange, red at the top). The
/// rows of the gauges' fades, in the order of [`GAUGES`]: `x` the switch (0 one colour, 1 a
/// fade), `y z w` the colour half way along the gauge. The colour at the gauge's far end (where
/// its spectrum is violet) is `y z w` of the row [`GAUGE_FADE_END_AFTER`] on; the near end's is
/// the gauge's own colour. The client writes the middle of a fade of two colours as their mix.
pub const GAUGE_FADE_ROWS: [u32; 6] = [554, 555, 556, 557, 558, 559];
/// From a gauge's fade row to the row of the fade's last colour (592 to 597).
/// `GAUGE_FADE_END_AFTER` in `hud.py`.
pub const GAUGE_FADE_END_AFTER: u32 = 38;

/// The gauges, as `GAUGES` in `hud.py`: the fuel (the main tank's bar and the reservoir's thin
/// one above it, under the fuel's text since game 4.5.0.0; red at the empty end), the heat (the arc left of the radar, with its number's
/// percent sign; red at the hot end, the top), the speed (the arc right of the radar with its
/// number; red at the slow end, the bottom; the percent sign of the heat and the compass are cut
/// out), the shields (the three rings around the ship's hologram and their number), the hull
/// (the blocks of its health under the hologram; red at the 0 % end, violet at 100 %) and the power
/// distributor (its three columns and their pips; red at the bottom).
pub const GAUGES: [Gauge; 6] = [
    Gauge { name: "fuel", row: 533, inside: &[[480.0, 493.0, 694.0, 511.0]], outside: &[], red: (482.0, 503.0), violet: (692.0, 503.0), pale: true },
    Gauge { name: "heat", row: 535, inside: &[[0.0, 0.0, 232.0, 346.0], [232.0, 0.0, 268.0, 46.0]], outside: &[], red: (12.0, 4.0), violet: (205.0, 337.0), pale: false },
    Gauge {
        name: "speed",
        row: 536,
        inside: &[[232.0, 0.0, 466.0, 346.0]],
        outside: &[[232.0, 0.0, 268.0, 46.0], [240.0, 132.0, 334.0, 232.0]],
        red: (290.0, 338.0),
        violet: (449.0, 5.0),
        pale: true,
    },
    Gauge { name: "shields", row: 537, inside: &[[466.0, 0.0, 764.0, 290.0]], outside: &[], red: (479.0, 143.0), violet: (750.0, 143.0), pale: false },
    // The target's hull arc, (241,470)-(421,708), lies left of this gauge's lower half and keeps the
    // HUD's colour: the lower rectangle starts at x 340 (`ed_frame53734`, 2026-12-11; hud.py).
    Gauge {
        name: "hull",
        row: 538,
        inside: &[[240.0, 347.0, 462.0, 464.0], [340.0, 464.0, 462.0, 594.0]],
        outside: &[],
        red: (440.0, 580.0),
        violet: (262.0, 358.0),
        pale: false,
    },
    Gauge { name: "distributor", row: 539, inside: &[[240.0, 716.0, 446.0, 903.0]], outside: &[], red: (340.0, 899.0), violet: (340.0, 724.0), pale: false },
];

/// The line that reads IniParams `row` into `dest` (a register with its mask).
pub(super) fn hud_load(row: u32, dest: &str) -> String {
    format!("ld_indexable(texture1d)(float,float,float,float) {dest}, l({row}, 0, 0, 0), t120.xyzw")
}

/// The lines that turn the hue of `x`.xyz and scale it by `row`; `a` and `b` are scratch. Port
/// of `hud.colour_block` in `scripts/ed-shader`.
pub(super) fn hud_colour_block(row: u32, x: &str, a: &str, b: &str) -> Vec<String> {
    vec![
        format!("{HUD_MARKER} colour: x{row} the turn of the hue in degrees, y{row} the brightness over Elite's (0 0 = Elite's HUD)"),
        hud_load(row, &format!("{a}.xyzw")),
        format!("add {b}.x, |{a}.x|, |{a}.y|"),
        format!("lt {b}.x, l(0.000000), {b}.x"),
        format!("if_nz {b}.x"),
        // around the grey axis n = (1, 1, 1) / sqrt 3: v cos + (n x v) sin + n (n . v) (1 - cos)
        format!("  mul {a}.x, {a}.x, l({:.6})", std::f64::consts::PI / 180.0),
        format!("  sincos {a}.z, null, {a}.x"),
        format!("  sincos null, {a}.w, {a}.x"),
        format!("  dp3 {b}.w, {x}.xyzx, l(0.333333, 0.333333, 0.333333, 0.000000)"),
        format!("  add {b}.xyz, {x}.zxyz, -{x}.yzxy"),
        format!("  mul {b}.xyz, {b}.xyzx, {a}.zzzz"),
        format!("  mul {b}.xyz, {b}.xyzx, l(0.577350, 0.577350, 0.577350, 0.000000)"),
        format!("  add {a}.x, -{a}.w, l(1.000000)"),
        format!("  mul {a}.x, {a}.x, {b}.w"),
        format!("  mad {b}.xyz, {x}.xyzx, {a}.wwww, {b}.xyzx"),
        format!("  add {b}.xyz, {b}.xyzx, {a}.xxxx"),
        format!("  max {b}.xyz, {b}.xyzx, l(0.000000, 0.000000, 0.000000, 0.000000)"),
        format!("  add {a}.y, {a}.y, l(1.000000)"),
        format!("  max {a}.y, {a}.y, l(0.000000)"),
        format!("  mul {x}.xyz, {b}.xyzx, {a}.yyyy"),
        "endif".to_string(),
    ]
}

/// `t`.x: whether the pixel is inside `rect`; `u` holds (u, v, -u, -v).
pub(super) fn rect_test(rect: &[f64; 4], t: &str, u: &str) -> Vec<String> {
    let (left, top, right, bottom) = (rect[0] / PANEL.0, rect[1] / PANEL.1, rect[2] / PANEL.0, rect[3] / PANEL.1);
    vec![
        format!("lt {t}.xyzw, l({left:.6}, {top:.6}, {:.6}, {:.6}), {u}.xyzw", -right, -bottom),
        format!("and {t}.xy, {t}.xyxx, {t}.zwzz"),
        format!("and {t}.x, {t}.x, {t}.y"),
    ]
}

/// The lines that colour one gauge in `x`.xyz; `a` to `d` are scratch, `u` holds (u, v, -u, -v),
/// `panel` is the panel's texture. Port of `hud.gauge_block` in `scripts/ed-shader`.
#[allow(clippy::too_many_arguments)]
pub(super) fn gauge_block(gauge: &Gauge, fade: u32, x: &str, a: &str, b: &str, c: &str, d: &str, u: &str, panel: &str) -> Vec<String> {
    let end = fade + GAUGE_FADE_END_AFTER;
    let mut lines = vec![format!("// {}: row {}, x how far to the spectrum, y z w its own colour times how far to that; x{fade} 1 fades that colour along the gauge through y{fade} z{fade} w{fade} into y{end} z{end} w{end}", gauge.name, gauge.row)];
    for (i, rect) in gauge.inside.iter().enumerate() {
        lines.extend(rect_test(rect, if i > 0 { d } else { c }, u));
        if i > 0 {
            lines.push(format!("or {c}.x, {c}.x, {d}.x"));
        }
    }
    for rect in gauge.outside {
        lines.extend(rect_test(rect, d, u));
        lines.extend([format!("not {d}.x, {d}.x"), format!("and {c}.x, {c}.x, {d}.x")]);
    }
    // The place along the gauge, 0 at the red end and 1 at the violet one, from the pixel's place.
    let (dx, dy) = (gauge.violet.0 - gauge.red.0, gauge.violet.1 - gauge.red.1);
    let length = dx * dx + dy * dy;
    let axis = (PANEL.0 * dx / length, PANEL.1 * dy / length, -(gauge.red.0 * dx + gauge.red.1 * dy) / length);
    lines.extend([
        format!("if_nz {c}.x"),
        format!("  {}", hud_load(gauge.row, &format!("{a}.xyzw"))),
        format!("  mov_sat {a}.x, {a}.x"),
        format!("  max {b}.x, {a}.y, {a}.z"),
        format!("  max {b}.x, {b}.x, {a}.w"),
        format!("  add {b}.y, {a}.x, {b}.x"),
        format!("  lt {b}.z, l(0.000000), {b}.y"),
        format!("  if_nz {b}.z"),
        // the spectrum: three ramps of the colour circle
        format!("    dp2 {b}.z, v4.xyxx, l({:.6}, {:.6}, 0.000000, 0.000000)", axis.0, axis.1),
        format!("    add_sat {b}.z, {b}.z, l({:.6})", axis.2),
        format!("    mov {b}.w, {b}.z"),
        format!("    mul {b}.z, {b}.z, l({HUE_SPAN:.6})"),
        format!("    add {c}.xyz, {b}.zzzz, l(-3.000000, -2.000000, -4.000000, 0.000000)"),
        format!("    mad_sat {c}.xyz, |{c}.xyzx|, l(1.000000, -1.000000, -1.000000, 0.000000), l(-1.000000, 2.000000, 2.000000, 0.000000)"),
        // the look times how far: the spectrum's share and the own colour's
        format!("    mad {c}.xyz, {c}.xyzx, {a}.xxxx, {a}.yzwy"),
        format!("    min {b}.y, {b}.y, l(1.000000)"),
        // the fade: the own colour to the middle one over the first half, on to the last over the second
        format!("    {}", hud_load(fade, &format!("{d}.xyzw"))),
        format!("    lt {c}.w, l(0.500000), {d}.x"),
        format!("    if_nz {c}.w"),
        format!("      add_sat {c}.w, {b}.w, {b}.w"),
        format!("      add {d}.yzw, {d}.yyzw, -{a}.yyzw"),
        format!("      mad {c}.xyz, {d}.yzwy, {c}.wwww, {a}.yzwy"),
        format!("      {}", hud_load(end, &format!("{d}.xyzw"))),
        format!("      mad_sat {c}.w, {b}.w, l(2.000000), l(-1.000000)"),
        format!("      add {d}.yzw, {d}.yyzw, -{c}.xxyz"),
        format!("      mad {c}.xyz, {d}.yzwy, {c}.wwww, {c}.xyzx"),
        // the mix as bright as its ends: its largest part back at full
        format!("      max {c}.w, {c}.x, {c}.y"),
        format!("      max {c}.w, {c}.w, {c}.z"),
        format!("      max {c}.w, {c}.w, l(0.000100)"),
        format!("      div {c}.xyz, {c}.xyzx, {c}.wwww"),
        "    endif".to_string(),
    ]);
    if gauge.pale {
        lines.extend([
            // Elite's second colour (the panel's own texel bluer than red): the look made pale
            format!("    sample_l_indexable(texture2d)(float,float,float,float) {d}.xyz, v4.xyxx, {panel}.xyzw, s1, l(0.000000)"),
            format!("    lt {d}.x, {d}.x, {d}.z"),
            format!("    and {d}.x, {d}.x, l(0x{:08x})", PALE.to_bits()),
            format!("    add {d}.yzw, -{c}.xxyz, {b}.yyyy"),
            format!("    mad {c}.xyz, {d}.xxxx, {d}.yzwy, {c}.xyzx"),
        ]);
    }
    lines.extend([
        // as bright as Elite drew the pixel, and Elite's own colour for the rest of the way
        format!("    max {d}.x, {x}.y, {x}.x"),
        format!("    max {d}.x, {x}.z, {d}.x"),
        format!("    mul {c}.xyz, {c}.xyzx, {d}.xxxx"),
        format!("    mad {c}.xyz, -{x}.xyzx, {b}.yyyy, {c}.xyzx"),
        format!("    add {x}.xyz, {x}.xyzx, {c}.xyzx"),
        "  endif".to_string(),
        "endif".to_string(),
    ]);
    lines
}

/// The lines that colour the gauges of the lower right panel in `x`.xyz; `panel` is the panel's
/// texture. Port of `hud.gauges_block` in `scripts/ed-shader`.
pub(super) fn gauges_block(x: &str, a: &str, b: &str, c: &str, d: &str, u: &str, panel: &str) -> Vec<String> {
    let mut lines = vec![
        format!("{HUD_MARKER} gauges: the lower right panel is the texture {} to {} times as wide as high", PANEL_ASPECT.0, PANEL_ASPECT.1),
        format!("resinfo_indexable(texture2d)(float,float,float,float)_uint {b}.xy, l(0), {panel}.xyzw"),
        format!("utof {b}.xy, {b}.xyxx"),
        format!("mul {b}.zw, {b}.yyyy, l(0.000000, 0.000000, {:.6}, {:.6})", PANEL_ASPECT.0, PANEL_ASPECT.1),
        format!("lt {b}.z, {b}.z, {b}.x"),
        format!("lt {b}.w, {b}.x, {b}.w"),
        format!("and {b}.x, {b}.z, {b}.w"),
        format!("if_nz {b}.x"),
        format!("  mov {u}.xy, v4.xyxx"),
        format!("  mov {u}.zw, -v4.xxxy"),
    ];
    for (gauge, fade) in GAUGES.iter().zip(GAUGE_FADE_ROWS) {
        lines.extend(gauge_block(gauge, fade, x, a, b, c, d, u, panel).into_iter().map(|line| format!("  {line}")));
    }
    lines.push("endif".to_string());
    lines
}

/// `mul o0.xyz, rN.swiz, cb1[90].yyyy`, a HUD shader's output (the colour times the HUD's
/// brightness, the last thing it does with it): the register and its swizzle.
pub(super) fn hud_output(line: &str) -> Option<(&str, &str)> {
    let (reg, swizzle) = line.strip_prefix("mul o0.xyz, ")?.strip_suffix(", cb1[90].yyyy")?.split_once('.')?;
    let digits = reg.strip_prefix('r')?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && swizzle.len() == 4 && swizzle.bytes().all(|b| b"xyzw".contains(&b))).then_some((reg, swizzle))
}

/// The lines that fade the colour in `a`.yzw into the one of `row` across the picture; `b` and
/// `c` are scratch, `pos` is the input with the pixel's place in the picture, in pixels. Port
/// of `hud.fade_lines` in `scripts/ed-shader`.
pub(super) fn fade_lines(row: u32, a: &str, b: &str, c: &str, pos: &str) -> Vec<String> {
    vec![
        format!("{HUD_MARKER} fade: x{row} 1 fades the colour from the picture's left edge to its right one, 2 from its bottom to its top, into y{row} z{row} w{row} (0 = one colour)"),
        hud_load(row, &format!("{b}.xyzw")),
        format!("lt {c}.x, l(0.500000), {b}.x"),
        format!("if_nz {c}.x"),
        // how far along: the pixel's place across the picture, or up it
        format!("  mul {c}.yz, {pos}.xxyx, cb1[{HUD_SCREEN}].zzwz"),
        format!("  add {c}.z, -{c}.z, l(1.000000)"),
        format!("  lt {c}.x, l(1.500000), {b}.x"),
        format!("  movc {c}.x, {c}.x, {c}.z, {c}.y"),
        format!("  mov_sat {c}.x, {c}.x"),
        // how far each colour is taken, mixed as the colours are
        format!("  max {c}.y, {a}.y, {a}.z"),
        format!("  max {c}.y, {c}.y, {a}.w"),
        format!("  max {c}.z, {b}.y, {b}.z"),
        format!("  max {c}.z, {c}.z, {b}.w"),
        format!("  add {c}.z, {c}.z, -{c}.y"),
        format!("  mad {c}.y, {c}.z, {c}.x, {c}.y"),
        format!("  add {b}.yzw, {b}.yyzw, -{a}.yyzw"),
        format!("  mad {a}.yzw, {b}.yyzw, {c}.xxxx, {a}.yyzw"),
        // the mix as bright as its ends: its largest part back to that
        format!("  max {c}.z, {a}.y, {a}.z"),
        format!("  max {c}.z, {c}.z, {a}.w"),
        format!("  max {c}.z, {c}.z, l(0.000100)"),
        format!("  div {c}.y, {c}.y, {c}.z"),
        format!("  mul {a}.yzw, {a}.yyzw, {c}.yyyy"),
        "endif".to_string(),
    ]
}

/// The lines that give a hologram (or `what`: a part of the HUD) in `x`.xyz the colour of its
/// own in `row`; `a` and `b` are scratch. `fade` (a third scratch register and the input with
/// the pixel's place in the picture) fades that colour into the one of the row
/// [`HUD_FADE_AFTER`] on. Port of `hud.hologram_block` in `scripts/ed-shader`.
pub(super) fn hologram_block(row: u32, x: &str, a: &str, b: &str, what: &str, fade: Option<(&str, &str)>) -> Vec<String> {
    let mut lines = vec![
        format!("{HUD_MARKER} {what}: y{row} z{row} w{row} a colour of its own times how far it is taken to that (0 0 0 = Elite's {what})"),
        hud_load(row, &format!("{a}.xyzw")),
    ];
    if let Some((c, pos)) = fade {
        lines.extend(fade_lines(row + HUD_FADE_AFTER, a, b, c, pos));
    }
    lines.extend([
        format!("max {b}.x, {a}.y, {a}.z"),
        format!("max {b}.x, {b}.x, {a}.w"),
        format!("lt {b}.y, l(0.000000), {b}.x"),
        format!("if_nz {b}.y"),
        format!("  min {b}.x, {b}.x, l(1.000000)"),
        // as bright as Elite drew the pixel, and Elite's own colour for the rest of the way
        format!("  max {b}.y, {x}.y, {x}.x"),
        format!("  max {b}.y, {x}.z, {b}.y"),
        format!("  mul {a}.yzw, {a}.yyzw, {b}.yyyy"),
        format!("  mad {a}.yzw, -{x}.xxyz, {b}.xxxx, {a}.yyzw"),
        format!("  add {x}.xyz, {x}.xyzx, {a}.yzwy"),
        "endif".to_string(),
    ]);
    lines
}

/// Makes the pixel's place in the picture an input of the shader `lines` and `cb1[HUD_SCREEN]`
/// one of its constants; gives the input's name. A shader that takes the place already keeps
/// its input; in another it is the register after its last input, where Elite's vertex shaders
/// put `SV_Position`. Port of `hud.screen_input` in `scripts/ed-shader`.
pub(super) fn screen_input(lines: &mut Vec<String>) -> Result<String, String> {
    let inputs: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.starts_with("dcl_input_ps")).map(|(i, _)| i).collect();
    let sizes: Vec<(usize, u32, String)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let (size, how) = l.strip_prefix("dcl_constantbuffer CB1[")?.split_once("], ")?;
            (how.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then_some((i, size.parse().ok()?, how.to_string()))
        })
        .collect();
    let (Some(last_input), [(cb1, size, how)]) = (inputs.last(), sizes.as_slice()) else {
        return Err("this HUD shader has no inputs or no cb1 to take the pixel's place in the picture by; the game may have changed it".into());
    };
    lines[*cb1] = format!("dcl_constantbuffer CB1[{}], {how}", (*size).max(HUD_SCREEN + 1));
    let have = lines.iter().find_map(|l| {
        let (name, mask) = l.strip_prefix("dcl_input_ps_siv linear noperspective ")?.strip_suffix(", position")?.split_once('.')?;
        (name.starts_with('v') && name[1..].bytes().all(|b| b.is_ascii_digit()) && name.len() > 1 && mask.starts_with("xy") && mask.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then(|| name.to_string())
    });
    if let Some(name) = have {
        return Ok(name);
    }
    if inputs.iter().any(|i| lines[*i].contains(", position")) {
        return Err("this HUD shader takes the pixel's place in a way EDCAS does not know; the game may have changed it".into());
    }
    // The register of an input: the number after ` v`, before its mask.
    let register = |line: &str| line.rsplit_once(" v").and_then(|(_, rest)| rest.split_once('.')).and_then(|(digits, _)| digits.parse::<u32>().ok());
    let Some(last) = inputs.iter().filter_map(|i| register(&lines[*i])).max() else {
        return Err("this HUD shader's inputs are not ones EDCAS knows; the game may have changed it".into());
    };
    let name = format!("v{}", last + 1);
    lines.insert(last_input + 1, format!("dcl_input_ps_siv linear noperspective {name}.xy, position"));
    Ok(name)
}

/// Where a copy's lines go in a HUD shader (`hud.places` in `scripts/ed-shader`).
pub(super) struct HudPlaces {
    lines: Vec<String>,
    /// The line of `dcl_temps` and its number.
    temps_line: usize,
    temps: u32,
    /// The line of the output, and the register and swizzle it takes the colour from.
    out: usize,
    reg: String,
    swizzle: String,
    last_resource: usize,
}

impl HudPlaces {
    fn of(asm: &str) -> Result<Self, String> {
        let lines = unpatched_lines(asm)?;
        let outs: Vec<(usize, String, String)> = lines.iter().enumerate().filter_map(|(i, l)| hud_output(l).map(|(reg, swizzle)| (i, reg.to_string(), swizzle.to_string()))).collect();
        // IniParams' declaration goes after the last resource, or, in a shader without any (the radar's
        // b4453046bcdf14b0), after its constant buffers and samplers, where a resource would stand.
        let last_resource = lines.iter().rposition(|l| l.starts_with("dcl_resource_") || l.starts_with("dcl_sampler") || l.starts_with("dcl_constantbuffer"));
        let (Some((temps_line, temps)), [(out, reg, swizzle)], Some(last_resource)) = (dcl_temps(&lines), outs.as_slice(), last_resource) else {
            return Err("this doesn't look like a HUD shader EDCAS knows (no single colour output times cb1[90].y); the game may have changed it".into());
        };
        let (out, reg, swizzle) = (*out, reg.clone(), swizzle.clone());
        Ok(HudPlaces { lines, temps_line, temps, out, reg, swizzle, last_resource })
    }

    /// The scratch registers a copy may use, from the first one the shader does not.
    fn scratch(&self) -> Vec<String> {
        (0..10).map(|i| format!("r{}", self.temps + i)).collect()
    }

    /// The shader with `block` in place of its output line, `more` registers more and IniParams
    /// declared.
    fn patched(mut self, block: Vec<String>, more: u32) -> String {
        // The later place first, so the earlier ones' indexes stay right (the declarations come first).
        self.lines.splice(self.out..=self.out, block);
        self.lines[self.temps_line] = format!("dcl_temps {}", self.temps + more);
        self.lines.insert(self.last_resource + 1, T120_DECL.to_string());
        self.lines.join("\n")
    }
}

/// The panel's texture in a panel shader, `None` in another: a panel shader takes the pixel's
/// place in the panel at `v4.xy` and reads one texture through `s1`, the panel (`t2` in the
/// shader with the shadow maps, `t1` in the one without). Port of `hud.panel_texture` in
/// `scripts/ed-shader`.
pub(super) fn panel_texture(lines: &[String]) -> Option<String> {
    if !lines.iter().any(|l| l == "dcl_input_ps linear v4.xy") {
        return None;
    }
    let mut read: Vec<&str> = lines
        .iter()
        .filter_map(|l| l.trim().strip_prefix("sample_indexable(texture2d)(float,float,float,float) ")?.strip_suffix(", s1"))
        .filter_map(|l| l.rsplit(", ").next()?.split('.').next())
        .collect();
    read.sort_unstable();
    read.dedup();
    match read.as_slice() {
        [panel] => Some(panel.to_string()),
        _ => None,
    }
}

/// The copy of one of Elite's HUD shaders ([`HUD_PANEL_SHADERS`], [`HUD_PANEL_EXTRA`],
/// [`HUD_COLOUR_SHADERS`]; `asm` as
/// 3DMigoto exported it) that takes the HUD's colour, and in a panel shader draws the gauges
/// in colours of their own. Both are off while their IniParams rows are 0 (an unset row; the
/// client writes them, [`crate::ground_tint::Hud`], and 3DMigoto fades them):
///
/// - **The HUD's colour**: the finished colour is turned around the grey axis by `x` degrees of
///   `row` (orange to blue is 180) and made `1 + y` times as bright. The row is the shader's
///   ([`hud_colour_row`]: the panels', the head-up lines', the radar's), so each part of the
///   HUD is turned or left Elite's by itself. It goes in after the shader's own colour matrix
///   (the player's `GUIColour`), so it adds to that.
/// - **A part's own colour**: after it, `y z w` of `own` ([`hud_own_row`]) is one colour times
///   how far the part is taken to it, each pixel as bright as Elite drew it (what a hologram's
///   copy does, [`hologram`]); 0 0 0 is none. The gauges come after it and keep their looks.
///   With `fade` the copy can fade that colour into a second one across the picture
///   ([`HUD_FADE_AFTER`]): it takes the pixel's place in the picture as one more input
///   ([`screen_input`]), which the plain copy leaves alone, so only a player who asked for a
///   fade gets a shader with it. Proven in the replay under DXVK (2026-11-17,
///   `171605-fade-red-blue-across.png`); not run on Windows' own Direct3D.
/// - **The gauges** (the panel shaders only, told by [`panel_texture`]): Elite
///   draws a ship's gauges into flat panel textures and pastes sections of them onto the cockpit
///   with this shader; each gauge has a fixed place in the lower right panel's texture
///   ([`PANEL_ASPECT`], [`GAUGES`]) and a row: `x` is how far it is taken to the spectrum (red at
///   one end, through yellow, green and blue to violet at the other), `y z w` a colour of its
///   own times how far it is taken to that. Each pixel stays as bright as Elite drew it, so a
///   fill uncovers the colours and the empty part stays dark. What Elite draws in its second
///   colour (the fuel of the plotted jump, the speed's best turning range) is the same colour
///   made pale ([`PALE`]), where the gauge says so.
///
/// Proven in the RenderDoc replay before the game ran it (`ed-captures/hud/`, 2026-11-16: only
/// the HUD and its bloom change; the contacts on the radar and the holograms keep their
/// colours). Port of `hud.hud` in `scripts/ed-shader`.
// The client makes every copy through `hud_with` (a contact or not); the tests call this.
#[cfg_attr(not(test), allow(dead_code))]
pub fn hud(asm: &str, row: u32, own: u32, fade: bool) -> Result<String, String> {
    hud_with(asm, row, own, fade, false)
}

/// [`hud`], and with `keep_red` (a radar contact, [`HUD_CONTACT_SHADERS`]) a pixel Elite draws in its
/// hostile red keeps that ([`keep_red_lines`]). Port of `hud.hud` with `keep_red`.
pub fn hud_with(asm: &str, row: u32, own: u32, fade: bool, keep_red: bool) -> Result<String, String> {
    let mut pos = None;
    let places = if fade {
        let mut lines = unpatched_lines(asm)?;
        pos = Some(screen_input(&mut lines)?);
        HudPlaces::of(&lines.join("\n"))?
    } else {
        HudPlaces::of(asm)?
    };
    let panel = panel_texture(&places.lines);
    let r = places.scratch();
    let (x, a, b, c, d, u) = (&r[0], &r[1], &r[2], &r[3], &r[4], &r[5]);
    let used = if panel.is_some() || keep_red { 6 } else if fade { 4 } else { 3 };
    let (e, g, h, k) = (&r[used], &r[used + 1], &r[used + 2], &r[used + 3]);
    let mut block = vec![format!("mov {x}.xyz, {}.{}", places.reg, places.swizzle), format!("mov {e}.xyz, {x}.xyzx")];
    if keep_red {
        block.push(format!("mov {d}.xyz, {x}.xyzx"));
    }
    block.extend(hud_colour_block(row, x, a, b));
    block.extend(hologram_block(own, x, a, b, "part", pos.as_deref().map(|pos| (c.as_str(), pos))));
    block.extend(accent_block(x, e, a, b, g, h, k));
    if let Some(panel) = &panel {
        block.extend(gauges_block(x, a, b, c, d, u, panel));
    }
    if keep_red {
        block.extend(keep_red_lines(x, d, u));
    }
    block.push(format!("mul o0.xyz, {x}.xyzx, cb1[90].yyyy"));
    Ok(places.patched(block, used as u32 + 4))
}

/// The accent rows (2026-12-07): Elite marks things in other colours than its orange (cyan and blue
/// for what is active, bookmarks, the shield rings and allied, red for hostile and warnings, yellow
/// for a marked row, green, white), and a part's own colour or turn used to fold them all into one.
/// The copies sort each pixel by Elite's colour (its hue in linear light and its saturation); only
/// the orange family takes the part's look, every other colour keeps Elite's or takes one of three
/// accent colours. The first row: `x` the way (0 accents kept, 1 everything takes the part's look as
/// before, 2 the families painted), `y z w` the active's colour (Elite's cyan and blue); the second:
/// `y z w` the warnings' colour (Elite's red); the third: `y z w` the marked's colour (Elite's
/// yellow). 0 0 0 = Elite's. `ACCENT_ROWS` in `hud.py`.
pub const ACCENT_ROWS: [u32; 3] = [598, 599, 613];

/// The families' hue ramps, in sixths of the colour circle: the orange family from 4.5 to 6.5
/// degrees up (Elite's hostile red under it) and from 36 to 48 down (yellow beyond), the highlights
/// from 135 to 160 up and 260 to 285 down, the warnings under the orange's lower ramp and from 320
/// to 335 up, the marked from the orange's upper ramp up and 80 to 100 down; a colourless pixel
/// (saturation ramp 0.15 to 0.35) keeps Elite's. `ACCENT_ORANGE`, `ACCENT_BLUE`, `ACCENT_RED`,
/// `ACCENT_YELLOW`, `ACCENT_GREY` in `hud.py`.
pub(super) const ACCENT_ORANGE: [f64; 4] = [4.5 / 60.0, 6.5 / 60.0, 36.0 / 60.0, 48.0 / 60.0];
pub(super) const ACCENT_BLUE: [f64; 4] = [135.0 / 60.0, 160.0 / 60.0, 260.0 / 60.0, 285.0 / 60.0];
pub(super) const ACCENT_RED: [f64; 2] = [320.0 / 60.0, 335.0 / 60.0];
pub(super) const ACCENT_YELLOW: [f64; 2] = [80.0 / 60.0, 100.0 / 60.0];
pub(super) const ACCENT_GREY: [f64; 2] = [0.15, 0.35];

/// `mad_sat` factors of a ramp from 0 at `lo` to 1 at `hi` (down when `lo` > `hi`). `ramp` in `hud.py`.
pub(super) fn ramp(lo: f64, hi: f64) -> (f64, f64) {
    let k = 1.0 / (hi - lo);
    (k, -lo * k)
}

/// The lines that give the part's look (now in `x`.xyz) to Elite's orange family only and keep
/// Elite's colour (`e`.xyz) in every other one, or the accent colours of [`ACCENT_ROWS`]; `a`, `b`,
/// `g`, `h`, `k` and `e`.w are scratch. Port of `hud.accent_block` in `scripts/ed-shader`.
pub(super) fn accent_block(x: &str, e: &str, a: &str, b: &str, g: &str, h: &str, k: &str) -> Vec<String> {
    let [one, two, three] = ACCENT_ROWS;
    let (o, bl, rd, gr) = (ACCENT_ORANGE, ACCENT_BLUE, ACCENT_RED, ACCENT_GREY);
    let (s_k, s_c) = ramp(gr[0], gr[1]);
    let (m1, m2, m3, b1) = (ramp(o[0], o[1]), ramp(o[3], o[2]), ramp(bl[0], bl[1]), ramp(bl[3], bl[2]));
    let (r1, r2) = (ramp(o[1], o[0]), ramp(rd[0], rd[1]));
    let (y1, y2) = (ramp(o[2], o[3]), ramp(ACCENT_YELLOW[1], ACCENT_YELLOW[0]));
    let mut lines = vec![
        format!("{HUD_MARKER} accents: only Elite's orange takes the part's look, its other colours keep Elite's (x{one} 1 = all take it, 2 = paint the families), y{one} z{one} w{one} the active's colour (Elite's cyan and blue), y{two} z{two} w{two} the warnings' (Elite's red), y{three} z{three} w{three} the marked's (Elite's yellow), 0 0 0 = Elite's"),
        hud_load(one, &format!("{a}.xyzw")),
        hud_load(two, &format!("{b}.xyzw")),
        hud_load(three, &format!("{k}.xyzw")),
        format!("add {g}.xyz, {x}.xyzx, -{e}.xyzx"),
        format!("dp3 {g}.x, |{g}.xyzx|, l(1.000000, 1.000000, 1.000000, 0.000000)"),
        format!("max {g}.y, {a}.y, {a}.z"),
        format!("max {g}.y, {g}.y, {a}.w"),
        format!("max {g}.z, {b}.y, {b}.z"),
        format!("max {g}.z, {g}.z, {b}.w"),
        format!("max {g}.z, {g}.z, {k}.y"),
        format!("max {g}.z, {g}.z, {k}.z"),
        format!("max {g}.z, {g}.z, {k}.w"),
        format!("add {g}.x, {g}.x, {g}.y"),
        format!("add {g}.x, {g}.x, {g}.z"),
        format!("lt {g}.x, l(0.000000), {g}.x"),
        format!("lt {g}.y, {a}.x, l(0.500000)"),
        format!("and {g}.x, {g}.x, {g}.y"),
        format!("lt {g}.y, l(1.500000), {a}.x"),
        format!("or {g}.x, {g}.x, {g}.y"),
        format!("if_nz {g}.x"),
        format!("  max {g}.x, {e}.x, {e}.y"),
        format!("  max {g}.x, {g}.x, {e}.z"),
        format!("  min {g}.y, {e}.x, {e}.y"),
        format!("  min {g}.y, {g}.y, {e}.z"),
        format!("  add {g}.z, {g}.x, -{g}.y"),
        format!("  max {g}.w, {g}.x, l(0.000001)"),
        format!("  div {g}.w, {g}.z, {g}.w"),
        format!("  max {g}.z, {g}.z, l(0.000001)"),
        format!("  add {h}.xyz, {e}.yzxy, -{e}.zxyz"),
        format!("  div {h}.xyz, {h}.xyzx, {g}.zzzz"),
        format!("  add {h}.yz, {h}.xyzx, l(0.000000, 2.000000, 4.000000, 0.000000)"),
        format!("  add {g}.y, {h}.x, l(6.000000)"),
        format!("  lt {g}.z, {h}.x, l(0.000000)"),
        format!("  movc {h}.x, {g}.z, {g}.y, {h}.x"),
        format!("  ge {g}.y, {e}.x, {g}.x"),
        format!("  ge {g}.z, {e}.y, {g}.x"),
        format!("  movc {h}.y, {g}.z, {h}.y, {h}.z"),
        format!("  movc {h}.x, {g}.y, {h}.x, {h}.y"),
        format!("  mad_sat {g}.y, {g}.w, l({s_k:.6}), l({s_c:.6})"),
        format!("  mad_sat {h}.yzw, {h}.xxxx, l(0.000000, {:.6}, {:.6}, {:.6}), l(0.000000, {:.6}, {:.6}, {:.6})", m1.0, m2.0, m3.0, m1.1, m2.1, m3.1),
        format!("  mul {h}.y, {h}.y, {h}.z"),
        format!("  mul {h}.y, {h}.y, {g}.y"),
        format!("  mad_sat {h}.z, {h}.x, l({:.6}), l({:.6})", b1.0, b1.1),
        format!("  mul {h}.z, {h}.z, {h}.w"),
        format!("  mul {h}.z, {h}.z, {g}.y"),
        format!("  mad_sat {h}.w, {h}.x, l({:.6}), l({:.6})", r1.0, r1.1),
        format!("  mad_sat {g}.z, {h}.x, l({:.6}), l({:.6})", r2.0, r2.1),
        format!("  max {h}.w, {h}.w, {g}.z"),
        format!("  mul {h}.w, {h}.w, {g}.y"),
        format!("  mad_sat {e}.w, {h}.x, l({:.6}), l({:.6})", y1.0, y1.1),
        format!("  mad_sat {g}.z, {h}.x, l({:.6}), l({:.6})", y2.0, y2.1),
        format!("  mul {e}.w, {e}.w, {g}.z"),
        format!("  mul {e}.w, {e}.w, {g}.y"),
        format!("  lt {g}.z, l(1.500000), {a}.x"),
        format!("  if_nz {g}.z"),
        format!("    mul {x}.xyz, {h}.yyyy, l(0.000000, 1.000000, 0.000000, 0.000000)"),
        format!("    mad {x}.xyz, {h}.zzzz, l(0.000000, 0.300000, 1.000000, 0.000000), {x}.xyzx"),
        format!("    mad {x}.xyz, {h}.wwww, l(1.000000, 0.000000, 0.000000, 0.000000), {x}.xyzx"),
        format!("    mad {x}.xyz, {e}.wwww, l(1.000000, 1.000000, 0.000000, 0.000000), {x}.xyzx"),
        format!("    add {g}.z, {h}.y, {h}.z"),
        format!("    add {g}.z, {g}.z, {h}.w"),
        format!("    add {g}.z, {g}.z, {e}.w"),
        format!("    add {g}.z, {g}.y, -{g}.z"),
        format!("    max {g}.z, {g}.z, l(0.000000)"),
        format!("    mad {x}.xyz, {g}.zzzz, l(1.000000, 0.000000, 1.000000, 0.000000), {x}.xyzx"),
        format!("    add {g}.z, -{g}.y, l(1.000000)"),
        format!("    mad {x}.xyz, {g}.zzzz, l(0.500000, 0.500000, 0.500000, 0.000000), {x}.xyzx"),
        format!("    mul {x}.xyz, {x}.xyzx, {g}.xxxx"),
        "  else".to_string(),
        format!("    add {g}.yzw, {x}.xxyz, -{e}.xxyz"),
        format!("    mad {x}.xyz, {g}.yzwy, {h}.yyyy, {e}.xyzx"),
    ];
    for (row, share) in [(a, format!("{h}.zzzz")), (b, format!("{h}.wwww")), (k, format!("{e}.wwww"))] {
        lines.extend([
            format!("    max {g}.y, {row}.y, {row}.z"),
            format!("    max {g}.y, {g}.y, {row}.w"),
            format!("    lt {g}.y, l(0.000000), {g}.y"),
            format!("    if_nz {g}.y"),
            format!("      mul {g}.yzw, {row}.yyzw, {g}.xxxx"),
            format!("      add {g}.yzw, {g}.yyzw, -{e}.xxyz"),
            format!("      mad {x}.xyz, {g}.yzwy, {share}, {x}.xyzx"),
            "    endif".to_string(),
        ]);
    }
    lines.extend(["  endif".to_string(), "endif".to_string()]);
    lines
}

/// The lines that put Elite's colour `d.xyz` back into `x.xyz` where it is Elite's hostile red (green
/// and blue both under [`HOSTILE_RED`] of a red above 0); `u` is scratch. Port of `hud.keep_red_lines`.
pub(super) fn keep_red_lines(x: &str, d: &str, u: &str) -> Vec<String> {
    vec![
        format!("{HUD_MARKER} contact: a red one (Elite's mark of a hostile ship) keeps Elite's colour"),
        format!("mul {u}.x, {d}.x, l({HOSTILE_RED:.6})"),
        format!("lt {u}.y, {d}.y, {u}.x"),
        format!("lt {u}.z, {d}.z, {u}.x"),
        format!("and {u}.y, {u}.y, {u}.z"),
        format!("lt {u}.z, l(0.000000), {d}.x"),
        format!("and {u}.y, {u}.y, {u}.z"),
        format!("movc {x}.xyz, {u}.yyyy, {d}.xyzx, {x}.xyzx"),
    ]
}

/// The copy of a hologram's shader ([`HOLOGRAMS`]; `asm` as 3DMigoto exported it) that takes a
/// colour of its own: `y z w` of `row` is that colour times how far the hologram is taken to it,
/// each pixel as bright as Elite drew it, so the hologram's lines and its shading stay; 0 0 0 (an
/// unset row) is Elite's hologram. It goes in after the shader's own colour matrix, as [`hud`]'s
/// blocks do. Proven in the RenderDoc replay before the game ran it (`ed-captures/hud/`,
/// 2026-11-16: only that hologram and its bloom change). Port of `hud.hologram` in
/// `scripts/ed-shader`.
pub fn hologram(asm: &str, row: u32) -> Result<String, String> {
    let places = HudPlaces::of(asm)?;
    let r = places.scratch();
    let (x, a, b) = (&r[0], &r[1], &r[2]);
    let mut block = vec![format!("mov {x}.xyz, {}.{}", places.reg, places.swizzle)];
    block.extend(hologram_block(row, x, a, b, "hologram", None));
    block.push(format!("mul o0.xyz, {x}.xyzx, cb1[90].yyyy"));
    Ok(places.patched(block, 3))
}

/// Which of the HUD's shaders the settings ask for copies of. The HUD's shaders are replaced only
/// for players who asked for it, and only the ones their choice needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudWanted {
    /// The HUD's colour on the panels (the panel shaders), on the head-up lines and on the
    /// radar (its disc and its rings): each a choice of its own.
    pub colour: [bool; 3],
    /// A part's own colour fading into a second one across the picture, the parts as in
    /// `colour`: its shaders' copies are the ones that take the pixel's place in the picture
    /// ([`hud`] with `fade`). Only a part that takes the colour can fade.
    pub fade: [bool; 3],
    /// A gauge in colours of its own (the spectrum fuel bar among them): the panel shaders
    /// ([`HUD_PANEL_SHADERS`]) alone.
    pub gauges: bool,
    /// A hologram in a colour of its own, in the order of [`HOLOGRAMS`]: its shader.
    pub holograms: [bool; 2],
}

impl HudWanted {
    pub const NOTHING: HudWanted = HudWanted { colour: [false; 3], fade: [false; 3], gauges: false, holograms: [false; 2] };
    pub const GAUGES: HudWanted = HudWanted { gauges: true, ..HudWanted::NOTHING };
    pub const COLOUR: HudWanted = HudWanted { colour: [true; 3], ..HudWanted::NOTHING };
    #[cfg(test)]
    pub const SHIP_HOLOGRAM: HudWanted = HudWanted { holograms: [true, false], ..HudWanted::NOTHING };
    #[cfg(test)]
    pub const TARGET_HOLOGRAM: HudWanted = HudWanted { holograms: [false, true], ..HudWanted::NOTHING };
    /// Every shader of the HUD that EDCAS makes a copy of.
    pub const ALL: HudWanted = HudWanted { colour: [true; 3], fade: [false; 3], gauges: true, holograms: [true; 2] };

    /// The shaders it takes copies of where the game has exported them, without waiting for
    /// them: [`HUD_PANEL_EXTRA`].
    pub fn extra(self) -> Vec<&'static str> {
        if self.colour[0] || self.gauges { HUD_PANEL_EXTRA.to_vec() } else { Vec::new() }
    }

    /// Every shader it makes a copy of: [`Self::shaders`] and [`Self::extra`].
    pub fn every(self) -> Vec<&'static str> {
        let mut shaders = self.shaders();
        shaders.extend(self.extra());
        shaders
    }

    /// The shaders it needs copies of.
    pub fn shaders(self) -> Vec<&'static str> {
        let mut shaders = Vec::new();
        if self.colour[0] || self.gauges {
            shaders.extend(HUD_PANEL_SHADERS);
        }
        if self.colour[1] {
            shaders.push(HUD_COLOUR_SHADERS[0]);
        }
        if self.colour[2] {
            shaders.extend(&HUD_COLOUR_SHADERS[1..]);
        }
        shaders.extend(HOLOGRAMS.iter().zip(self.holograms).filter(|(_, wanted)| *wanted).map(|(hologram, _)| hologram.shader));
        shaders
    }
}

/// How EDCAS's copies of the HUD's shaders stand, for what the settings ask ([`HudWanted`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Hud {
    /// The copies are in `ShaderFixes`; the game picks them up when it starts.
    Done,
    /// A copy is missing and there is no export to make it from: `export_shaders` is on and the
    /// game writes the shader the first time it draws a cockpit.
    NeedsExport,
    /// Another mod's replacement of one of the shaders is in `ShaderFixes` (EDHM colours the
    /// whole HUD with its own). A game folder has one file per shader, so it stays as it is and
    /// EDCAS leaves the HUD to that mod.
    OtherMod,
    /// An exported shader isn't the one EDCAS knows.
    Failed(String),
}

/// Whether `text` is one of EDCAS's copies of a HUD shader.
pub(super) fn is_hud_copy(text: &str) -> bool {
    text.contains(HUD_MARKER) || text.contains(OLD_HUD_MARKER)
}

/// Whether a file of the shader `hash` in `ShaderFixes` is another mod's: any of that hash
/// (3DMigoto takes `-ps.txt`, `-ps_replace.txt` and more) bar EDCAS's own `-ps.txt`, which
/// carries [`HUD_MARKER`].
pub(super) fn other_mods_shader(fixes: &Path, hash: &str) -> bool {
    let ours = format!("{hash}-ps.txt");
    fs::read_dir(fixes).is_ok_and(|read| {
        read.flatten().any(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with(hash) && !(name == ours && fs::read_to_string(e.path()).is_ok_and(|text| is_hud_copy(&text)))
        })
    })
}

/// How the HUD's copies stand in `dir` for `want`, without making anything.
pub fn hud_state(dir: &Path, want: HudWanted) -> Hud {
    let fixes = dir.join(FIXES);
    if want.every().iter().any(|h| other_mods_shader(&fixes, h)) {
        Hud::OtherMod
    } else if want.shaders().iter().all(|h| fixes.join(format!("{h}-ps.txt")).is_file()) {
        Hud::Done
    } else {
        Hud::NeedsExport
    }
}

/// Whether an export is waiting to become one of the HUD's copies that `want` asks for.
pub(super) fn hud_pending(dir: &Path, want: HudWanted) -> bool {
    hud_state(dir, want) == Hud::NeedsExport && want.shaders().iter().any(|h| !dir.join(FIXES).join(format!("{h}-ps.txt")).is_file() && exported_path(dir, h).is_file())
}

/// Writes the copies of the HUD's shaders that `want` asks for, each from its export: anew
/// whenever the export is there (as [`make_star_light`]), kept when it is gone. A shader nobody
/// asked for is not copied (a copy already there stays and does nothing, its rows are 0): the
/// HUD's shaders are replaced only for players who asked for it. Another mod's file is never
/// written over; where one is, EDCAS's own copies of the other HUD shaders go, so the HUD is
/// that mod's as a whole and not half turned.
pub(super) fn make_hud(dir: &Path, want: HudWanted) -> Hud {
    let fixes = dir.join(FIXES);
    let state = hud_state(dir, want);
    if state == Hud::OtherMod {
        for hash in HudWanted::ALL.every() {
            let path = fixes.join(format!("{hash}-ps.txt"));
            if fs::read_to_string(&path).is_ok_and(|text| is_hud_copy(&text)) {
                let _ = fs::remove_file(&path);
            }
        }
        return state;
    }
    let mut failed = Vec::new();
    for hash in want.every() {
        let export = exported_path(dir, hash);
        if !export.is_file() {
            continue;
        }
        let out = fixes.join(format!("{hash}-ps.txt"));
        let made = fs::read_to_string(&export).map_err(|e| io_error("read", &export, &e)).and_then(|asm| HOLOGRAMS.iter().find(|h| h.shader == hash).map_or_else(|| hud_with(&asm, hud_colour_row(hash), hud_own_row(hash), want.fade[hud_part(hash)], HUD_CONTACT_SHADERS.contains(&hash)), |h| hologram(&asm, h.row))).and_then(|text| {
            // A panel shader is told by its panel texture: without the gauges it is not one EDCAS knows.
            if is_panel_shader(hash) == text.contains(&format!("{HUD_MARKER} gauges")) {
                Ok(text)
            } else {
                Err("a panel shader is told by its one texture read through s1 at v4.xy, and this one differs; the game may have changed it".to_string())
            }
        });
        if let Err(e) = made.and_then(|text| fs::write(&out, text).map_err(|e| io_error("write", &out, &e))) {
            failed.push(format!("{hash}-ps.txt: {e}"));
        }
    }
    if failed.is_empty() { hud_state(dir, want) } else { Hud::Failed(failed.join("; ")) }
}
