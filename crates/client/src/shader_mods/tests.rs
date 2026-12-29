use super::*;

/// A small made-up pixel shader in 3DMigoto's asm shape: one colour output `o1`, and the
/// normal's encoding (`dp3 r2.y, r0.xyzx, cb1[276].xyzx`) that the detail goes in front of.
const GROUND: &str = include_str!("../../testdata/ground_fake_ps.txt");

const TINTED: &str = "ps_5_0\n\
dcl_globalFlags refactoringAllowed\n\
dcl_constantbuffer CB0[12], immediateIndexed\n\
dcl_constantbuffer CB1[293], immediateIndexed\n\
dcl_constantbuffer CB2[59], immediateIndexed\n\
dcl_sampler s0, mode_default\n\
dcl_resource_texture2d (float,float,float,float) t0\n\
dcl_resource_texture2d (float,float,float,float) t1\n\
dcl_resource_texture1d (float,float,float,float) t120\n\
dcl_input_ps linear v0.xy\n\
dcl_input_ps linear v3.xyzw\n\
dcl_output o0.xyzw\n\
dcl_output o1.xyzw\n\
dcl_output o2.xyzw\n\
dcl_output o3.xyzw\n\
dcl_temps 6\n\
sample_indexable(texture2d)(float,float,float,float) r0.xyzw, v0.xyxx, t0.xyzw, s0\n\
mul r1.xyz, r0.xyzx, l(0.500000, 0.500000, 0.500000, 0.000000)\n\
mov r1.w, l(1.000000)\n\
if_nz r0.x\n\
\x20 mad r3.xy, r0.wwww, r1.xyxx, l(0.040000, 0.040000, 0.000000, 0.000000)\n\
else\n\
\x20 mov r3.xy, l(0.040000,0.040000,0,0)\n\
endif\n\
max o0.x, r1.w, l(0.001000)\n\
// EDCAS planet ground tint: x500 = strength, y500 z500 w500 = tint colour\n\
ld_indexable(texture1d)(float,float,float,float) r4.xyzw, l(500, 0, 0, 0), t120.xyzw\n\
dp3 r5.w, r1.xyzx, l(0.299000, 0.587000, 0.114000, 0.000000)\n\
mul r5.xyz, r5.wwww, r4.yzwy\n\
min r5.xyz, r5.xyzx, l(1.000000, 1.000000, 1.000000, 0.000000)\n\
add r5.xyz, r5.xyzx, -r1.xyzx\n\
mad r1.xyz, r4.xxxx, r5.xyzx, r1.xyzx\n\
dp3 r2.y, r0.xyzx, cb1[276].xyzx\n\
mov o0.xyzw, r0.xyzw\n\
mov o2.xyzw, r3.xywz\n\
mov o1.xyzw, r1.xyzw\n\
ret\n";

#[test]
fn tint_adds_the_ini_params_blend_before_the_colour_output() {
    assert_eq!(tint(GROUND).unwrap(), TINTED);
}

#[test]
fn tint_refuses_what_it_does_not_know() {
    let no_colour = GROUND.replace("mov o1.xyzw, r1.xyzw\n", "");
    assert!(tint(&no_colour).unwrap_err().contains("doesn't look like the ground shader"));
    let twice = GROUND.replace("ret\n", "mov o1.xyzw, r0.xyzw\nret\n");
    assert!(tint(&twice).unwrap_err().contains("doesn't look like the ground shader"));
    let no_temps = GROUND.replace("dcl_temps 4\n", "");
    assert!(tint(&no_temps).unwrap_err().contains("doesn't look like the ground shader"));
    let already = GROUND.replace("ret\n", "ld_indexable(texture1d)(float,float,float,float) r2.xyzw, l(500, 0, 0, 0), t120.xyzw\nret\n");
    assert!(tint(&already).unwrap_err().contains("already reads t120"));
    let no_resource = GROUND.replace("dcl_resource_texture2d (float,float,float,float) t0\n", "").replace("dcl_resource_texture2d (float,float,float,float) t1\n", "");
    assert!(tint(&no_resource).unwrap_err().contains("dcl_resource_"));
}

#[test]
fn tint_reads_windows_line_ends() {
    assert_eq!(tint(&GROUND.replace('\n', "\r\n")).unwrap(), TINTED);
}

// ---- the ground detail

/// The script's result for the made-up shader (`python3 ground_tint.py
/// crates/client/testdata/ground_fake_ps.txt crates/client/testdata/ground_fake_patched.txt`).
const PATCHED: &str = include_str!("../../testdata/ground_fake_patched.txt");

#[test]
fn detail_makes_what_the_script_makes() {
    assert_eq!(patch(GROUND).unwrap(), PATCHED, "ground_tint.py's output for the made-up shader differs: regenerate testdata/ground_fake_patched.txt");
}

#[test]
fn gloss_blends_the_roughness_and_f0_of_ice_before_the_normal_is_encoded() {
    let detailed = detail(&tint(GROUND).unwrap()).unwrap();
    let out = gloss(&detailed).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    let at = |needle: &str| lines.iter().position(|l| *l == needle).unwrap_or_else(|| panic!("{needle} missing"));
    // Ten more scratch registers after the detail's (r33 to r42 here; the detail's are r6 to r32, r29 its surface), counted in dcl_temps.
    assert!(out.contains("dcl_temps 43\n"));
    // Row 20 (the gloss) and row 14 (the ground type: 2 and 3 only).
    assert!(out.contains("ld_indexable(texture1d)(float,float,float,float) r33.xyzw, l(520, 0, 0, 0), t120.xyzw\n"));
    assert!(out.contains("ld_indexable(texture1d)(float,float,float,float) r34.xyzw, l(514, 0, 0, 0), t120.xyzw\nge r33.z, r34.x, l(1.500000)\nlt r33.w, r34.x, l(3.500000)\n"));
    // Roughness: the game's (r1.w) towards y520, written over o0.x. F0: the game's own (r3.xy, which
    // the shader copies to o2) towards ice's, in place; at strength 0 both are what the game wrote.
    let blend = at("mad r34.x, r34.z, r34.x, r1.w");
    assert_eq!(lines[blend - 1], "add r34.x, r33.y, -r1.w");
    // The sparkle (r36 to r41): the facet's normal and the glint roughness go into the normal (r0 here) and r34.x.
    let end = lines[blend..].iter().position(|l| *l == "endif").map(|i| blend + i).expect("the sparkle's endif");
    // The roughness map's factor (the detail's surface, r29.y) on the roughness so far, before the sparkle and the anti-aliasing,
    // which also runs where that factor is under 1 (r29.z, below).
    assert_eq!(lines[blend + 1], "mul r34.x, r34.x, r29.y");
    assert_eq!(lines[blend + 2], "// EDCAS sparkle: z520 (0 = off, the default; above 0 = on: 1 the cone of facets that glint as built, more widens it)");
    // Off unless z520 is above 0: the flag r40.w zeroes the glints' weight, and the cells are skipped.
    assert_eq!(lines[blend + 4], "ge r40.w, l(0.000000), r40.z");
    assert_eq!(lines[blend + 3], "ld_indexable(texture1d)(float,float,float,float) r40.xyzw, l(520, 0, 0, 0), t120.xyzw");
    assert!(out.contains("deriv_rtx_fine r36.xyz, v3.xyzx\nderiv_rty_fine r37.xyz, v3.xyzx\n"));
    // The glints fade with the pixel's size on the ground (r38, SPARKLE_FADE_START); the footprint (r40.x) is the level's, from which the cells' size follows, two levels' worth.
    assert!(out.contains("max r36.w, r36.w, r37.w\nsqrt r40.x, r36.w\nmovc r36.w, r40.w, l(0.000000), r33.x\nmul r38.xyz, r36.yzxy, r37.zxyz\nmad r38.xyz, -r36.zxyz, r37.yzxy, r38.xyzx\ndp3 r38.x, r38.xyzx, r38.xyzx\nsqrt r38.x, r38.x\nlog r38.x, r38.x\nmad_sat r38.x, r38.x, l(-0.163458), l(-0.653831)\nmul r36.w, r36.w, r38.x\nmov r36.y, l(0.000000)\nlt r37.x, l(0.000000), r36.w\nif_nz r37.x\n"));
    assert!(out.contains("  mul r37.x, r40.x, l(50.000000)\n  max r37.x, r37.x, l(1.000000)\n  log r37.x, r37.x\n  min r37.x, r37.x, l(20.000000)\n  round_ni r36.x, r37.x\n  add r40.y, r37.x, -r36.x\n  exp r36.z, -r36.x\n  mul r36.z, r36.z, l(50.000000)\n  mul r37.xy, v1.xyxx, cb2[0].xxxx\n  mul r37.xy, r37.xyxx, r36.zzzz\n"));
    assert!(out.contains("  ftoi r37.zw, cb2[1].xxxy\n  imul null, r37.xyzw, r37.xyzw, l(0x9e3779b1, 0x85ebca6b, 0xc2b2ae35, 0x27d4eb2f)\n"));
    // The level goes into the hash; the second pass is the level above.
    assert_eq!(out.matches("  ftoi r39.w, r36.x\n  imul null, r39.w, r39.w, l(0x165667b1)\n  xor r37.x, r37.x, r39.w\n").count(), 2);
    assert!(out.contains("  add r36.x, r36.x, l(1.000000)\n  exp r36.z, -r36.x\n"));
    // The dot: the pixel's place in its cell against the larger of 1.5 footprints and 0.15 cell.
    assert!(out.contains("  round_ni r38.xy, r37.xyxx\n  add r37.xy, r37.xyxx, -r38.xyxx\n  add r37.xy, r37.xyxx, l(-0.500000, -0.500000, 0.000000, 0.000000)\n  dp2 r41.w, r37.xyxx, r37.xyxx\n  mul r39.w, r40.x, r36.z\n  mul r39.w, r39.w, l(3.000000)\n  max r39.w, r39.w, l(0.300000)\n  mul r39.w, r39.w, r39.w\n  div r41.w, r41.w, r39.w\n  add r41.w, -r41.w, l(1.000000)\n  max r41.w, r41.w, l(0.000000)\n  mul r41.w, r41.w, r41.w\n  ftoi r37.xy, r38.xyxx\n"));
    // Each level's weight: the finer one's 1 - the fraction (r40.y), the coarser one's the fraction; summed in r36.y.
    assert!(out.contains("  and r37.x, r37.x, r36.w\n  mul r37.x, r37.x, r41.w\n  add r37.y, -r40.y, l(1.000000)\n  mul r37.x, r37.x, r37.y\n  add r36.y, r36.y, r37.x\n"));
    assert!(out.contains("  mul r37.x, r37.x, r41.w\n  mov r37.y, r40.y\n  mul r37.x, r37.x, r37.y\n  add r36.y, r36.y, r37.x\n"));
    assert!(out.contains("  add r41.xyz, r41.xyzx, -cb1[4].xyzx\n"));
    assert!(out.contains("  add r38.xyz, r41.xyzx, -r39.xyzx\n  mad r38.xyz, r38.xyzx, r37.xxxx, r39.xyzx\n"));
    assert!(out.contains("  mul r0.xyz, r38.xyzx, r37.yyyy\n  add r37.y, -r34.x, l(0.450000)\n  mad r34.x, r37.x, r37.y, r34.x\nendif\n"));
    // The broad gloss' weight (b.z = r34.z, times 1 - mask) goes back into a.x after the sparkle, whose glints used a.x before it.
    assert_eq!(lines[end + 1], "mov r33.x, r34.z");
    // Specular anti-aliasing (client 0.43.207): the roughness (r34.x) widened by the spread of the world normal (r0) over the pixel, at most
    // 0.18 of alpha squared, on the ice types (2, 3), then written.
    assert_eq!(lines[end + 2..end + 9].join("\n"), "deriv_rtx_fine r37.xyz, r0.xyzx\nderiv_rty_fine r38.xyz, r0.xyzx\ndp3 r37.x, r37.xyzx, r37.xyzx\ndp3 r37.y, r38.xyzx, r38.xyzx\nadd r37.x, r37.x, r37.y\nmul r37.x, r37.x, l(0.500000)\nmin r37.x, r37.x, l(0.180000)");
    assert_eq!(lines[end + 9..end + 15].join("\n"), "ld_indexable(texture1d)(float,float,float,float) r38.xyzw, l(514, 0, 0, 0), t120.xyzw\nge r38.y, r38.x, l(1.500000)\nlt r38.z, r38.x, l(3.500000)\nand r38.y, r38.y, r38.z\nor r38.y, r38.y, r29.z\nand r37.x, r37.x, r38.y");
    assert_eq!(lines[end + 15..end + 21].join("\n"), "mul r37.y, r34.x, r34.x\nmul r37.y, r37.y, r37.y\nadd_sat r37.y, r37.y, r37.x\nsqrt r37.y, r37.y\nsqrt r37.y, r37.y\nmax r34.x, r34.x, r37.y");
    assert_eq!(lines[end + 21], "max o0.x, r34.x, l(0.001000)");
    // The glints' F0 (0.02) replaces the game's where a glint is (r36.y, the sum of the weights), before the broad blend.
    assert_eq!(lines[end + 22], "mad_sat r37.x, r36.y, l(1.000000), l(0.000000)");
    assert_eq!(lines[end + 23], "add r37.y, l(0.020000), -r3.x");
    assert_eq!(lines[end + 24], "mad r3.xy, r37.xxxx, r37.yyyy, r3.xyxx");
    assert_eq!(lines[end + 25], "add r34.yz, l(0.000000, 0.018000, 0.018000, 0.000000), -r3.xxyx");
    assert_eq!(lines[end + 26], "mad r3.xy, r33.xxxx, r34.yzyy, r3.xyxx");
    // The game's own branch stays as it is.
    assert_eq!(lines[at("if_nz r0.x") + 1], "  mad r3.xy, r0.wwww, r1.xyxx, l(0.040000, 0.040000, 0.000000, 0.000000)");
    // The snow crust (the detail's r18) is matte: the broad gloss' strength (r34.z) is times one minus the mask, before the blend; the sparkle's (r33.x) is not.
    assert!(out.contains("movc r33.x, r33.z, r33.x, l(0.000000)\nadd r34.y, -r18.x, l(1.000000)\nmul r34.z, r33.x, r34.y\neq r34.y, r33.y, l(0.000000)\n"));
    assert!(out.contains("add r34.x, r33.y, -r1.w\nmad r34.x, r34.z, r34.x, r1.w\n"), "{out}");
    // After the detail, before the encoding.
    let detail_at = lines.iter().position(|l| l.starts_with("// EDCAS ground detail")).expect("the detail's comment");
    assert!(detail_at < at("// EDCAS ground gloss: x520 strength (0 = 1, under 0 = off), y520 roughness of polished ice (0 = 0.5); ground types 2, 3 only"));
    // The debug views (y511 = 7 and 8) paint the ground colour the tint blends (r1), before the encoding.
    assert_eq!(lines[end + 27], "ld_indexable(texture1d)(float,float,float,float) r37.xyzw, l(511, 0, 0, 0), t120.xyzw");
    assert_eq!(lines[end + 31], "movc r1.xyz, r38.xxxx, l(1.000000, 1.000000, 1.000000, 0.000000), r1.xyzx");
    assert_eq!(lines[end + 33], "movc r1.xyz, r38.xxxx, r36.wwww, r1.xyzx");
    assert_eq!(lines[end + 34], "dp3 r2.y, r0.xyzx, cb1[276].xyzx");
    // The shader that writes o2.xy itself (8d4f6f85ad025132): both writes go to a spare register,
    // the block blends from it into o2.xy.
    // The occlusion (the surface's r29.x) goes onto the component the whole move takes for o2.w.
    assert!(out.contains("mul r3.z, r3.z, r29.x\nmov o2.xyzw, r3.xywz\n"), "{out}");
    // That shader writes o2.w itself too, long before the detail: the product is kept (r42.x) and the block writes it with the factor.
    let own = detailed
        .replace("// EDCAS ground detail", "mul o2.w, r0.w, r1.w\n// EDCAS ground detail")
        .replace("mov o2.xyzw, r3.xywz\n", "")
        .replace("  mad r3.xy, r0.wwww", "  mad o2.xy, r0.wwww")
        .replace("  mov r3.xy, l(0.04", "  mov o2.xy, l(0.04");
    let out = gloss(&own).unwrap();
    assert!(out.contains("if_nz r0.x\n  mad r35.xy, r0.wwww, r1.xyxx, l(0.040000, 0.040000, 0.000000, 0.000000)\nelse\n  mov r35.xy, l(0.04"), "{out}");
    assert!(!out.contains("o2.xy, r0.wwww") && !out.contains("mov o2.xy, l("));
    assert!(out.contains("add r34.yz, l(0.000000, 0.018000, 0.018000, 0.000000), -r35.xxyx\nmad o2.xy, r33.xxxx, r34.yzyy, r35.xyxx\nmul o2.w, r42.x, r29.x\n"));
    assert!(out.contains("mul r42.x, r0.w, r1.w\n// EDCAS ground detail") && !out.contains("mul o2.w, r0.w"));
    // Neither write of the occlusion: refused.
    assert!(gloss(&own.replace("mul o2.w, r0.w, r1.w\n", "")).unwrap_err().contains("no write of the occlusion"));
    assert!(out.contains("dcl_temps 43\n"));
    // No write of o2.xy to redirect and no copy: refused.
    assert!(gloss(&own.replace("  mad o2.xy, r0.wwww", "  mad r3.xy, r0.wwww").replace("  mov o2.xy, l(0.04", "  mov r3.xy, l(0.04")).unwrap_err().contains("no write of o2.xy"));
}

#[test]
fn gloss_refuses_what_it_does_not_know() {
    let detailed = detail(&tint(GROUND).unwrap()).unwrap();
    assert!(gloss(&tint(GROUND).unwrap()).is_ok(), "it needs only the tint");
    assert!(gloss(GROUND).unwrap_err().contains("gloss goes on"), "untinted");
    assert!(gloss(&detailed.replace("max o0.x, r1.w, l(0.001000)\n", "")).unwrap_err().contains("gloss goes on"), "no roughness");
    assert!(gloss(&detailed.replace("dp3 r2.y, r0.xyzx, cb1[276].xyzx\n", "")).unwrap_err().contains("gloss goes on"), "no encoding");
}

#[test]
fn the_reliefs_shadows_take_the_suns_direction_from_the_sun_pass() {
    let out = detail(&tint(GROUND).unwrap()).unwrap();
    // The sun pass's cb2 of the frame before, declared after the shader's own buffers.
    assert!(out.contains("dcl_constantbuffer CB2[59], immediateIndexed\ndcl_constantbuffer CB11[43], immediateIndexed\n"), "{out}");
    // Its row 42 where there is a copy (a unit vector), the frame's cb1[4] only in the branch without one: Elite's ground
    // shaders never read cb1[4], and in some frames of the ground pass it is not the sun's (2026-11-19).
    let lines: Vec<&str> = out.lines().collect();
    let stray: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.contains("cb1[4]")).map(|(i, _)| i).collect();
    assert!(!stray.is_empty() && stray.len() % 3 == 0, "{stray:?}");
    for group in stray.chunks(3) {
        assert_eq!(lines[group[0] - 1], "else", "cb1[4] outside the branch without a copy");
        assert_eq!(lines[group[2] + 1], "endif");
        assert!(lines[group[0] - 4].starts_with("  dp3 ") && lines[group[0] - 4].contains("cb11[42].xyzx"), "{}", lines[group[0] - 4]);
        assert!(lines[group[0] - 5].starts_with("if_nz ") && lines[group[0] - 6].starts_with("lt ") && lines[group[0] - 7].contains("cb11[42].xyzx, cb11[42].xyzx"));
    }
    assert!(detail(&tint(&GROUND.replace("dcl_constantbuffer CB2[59], immediateIndexed\n", "dcl_constantbuffer CB2[59], immediateIndexed\ndcl_constantbuffer CB11[43], immediateIndexed\n")).unwrap()).unwrap_err().contains("cb11 of its own"));
}

#[test]
fn the_mask_writes_the_grounds_distance_to_o4_after_the_colour() {
    let out = mask(&detail(&tint(GROUND).unwrap()).unwrap()).unwrap();
    let at = |needle: &str| out.find(needle).unwrap_or_else(|| panic!("{needle} missing"));
    assert!(at("dcl_output o3.xyzw\ndcl_output o4.x\n") < at("dcl_temps 34\n"));
    assert!(at("mov o1.xyzw, r1.xyzw\n// EDCAS terrain mask") < at("dp3 r33.x, v3.xyzx, v3.xyzx\nsqrt r33.x, r33.x\nmin o4.x, r33.x, l(60000.000000)\n"));
    // The distance alone: the sunset is the sun pass's (sunset_block), and this shader reads neither the light's direction
    // for it nor writes a second channel (2026-11-19: cb1[4] is not the sun's in every frame of the ground pass).
    assert!(!out.contains("o4.y") && !out[at("// EDCAS terrain mask")..].contains("cb1[4]"), "{out}");
}

#[test]
fn the_mask_refuses_what_it_does_not_know() {
    let detailed = detail(&tint(GROUND).unwrap()).unwrap();
    assert!(mask(&tint(GROUND).unwrap()).is_ok(), "the tint alone is enough");
    assert!(mask(GROUND).unwrap_err().contains("terrain mask"), "untinted");
    assert!(mask(&detailed.replace("dcl_input_ps linear v3.xyzw\n", "")).unwrap_err().contains("terrain mask"), "no position");
    assert!(mask(&detailed.replace("dcl_output o3.xyzw\n", "")).unwrap_err().contains("terrain mask"), "three outputs");
    assert!(mask(&mask(&detailed).unwrap()).unwrap_err().contains("terrain mask"), "twice");
}

#[test]
fn detail_goes_before_the_normal_is_encoded_with_its_textures_and_registers() {
    let out = detail(&tint(GROUND).unwrap()).unwrap();
    let at = |needle: &str| out.find(needle).unwrap_or_else(|| panic!("{needle} missing"));
    assert!(at("// EDCAS ground detail") < at("dp3 r2.y, r0.xyzx, cb1[276].xyzx"));
    assert!(at("// EDCAS planet ground tint") < at("// EDCAS ground detail") && at("// EDCAS ground detail") < at("dp3 r2.y, r0.xyzx, cb1[276].xyzx"));
    // Scratch registers from r6 (the tint took r4, r5; r18 holds the crust's mask; r19 to r27 are the hex-tiling's, r28 the parallax's, r29 the surface's, r30 and r31 the relief shadows', r32 the snow's wind ridges'), counted in dcl_temps; no placeholder left.
    assert!(out.contains("dcl_temps 33\n"));
    assert!(!out.contains('{') && !out.contains('}'));
    for t in ["t110", "t111", "t112", "t113", "t114", "t115"] {
        let declaration = format!("dcl_resource_texture2darray (float,float,float,float) {t}\n");
        assert!(at(&declaration) < at("dcl_resource_texture1d (float,float,float,float) t120"), "{t}");
    }
    // The ground type is IniParams row 14, read into the slice register.
    assert!(out.contains("l(514, 0, 0, 0), t120.xyzw\nmov r17.z, r15.x\n"), "{out}");
    // The snow crust's mask register `{m}` (r18 here), found by `gloss` by the comment line, with the ice colours' strength in its .y; the
    // stones' mask t116 is not read any more (the drifts are noise, ground_tint.py `CRUST_DRIFTS`).
    assert!(out.contains("// EDCAS crust mask: r18.x\nmov r18.x, l(0.000000)\n"));
    assert!(!out.contains("t116.xxxx"));
    // Hex-tiling (ground_tint.py `hex_setup`): y514 in m.w, each rotating group's three sines and cosines
    // (the 8, 2 and 0.5 m layers and two stones' layers, the snow map's, the parallax's and the crust shadows'), three reads of every stone texture, the
    // y511 = 9 view of the cells.
    assert!(out.contains("mov r18.w, r15.y\n"));
    assert!(out.contains("lt r27.x, r18.w, l(0.000000)\nmovc r23.xyz, r27.xxxx,"));
    assert_eq!(out.matches("sincos r24.x, r23.x, r13.x\n").count(), 8);
    assert_eq!(out.matches("t115.xyzw, s0").count(), 6);
    // The stones' slopes: six reads for the relief, and four in each of the two layers along the sun's ray for the relief's shadows
    // (ground_tint.py `relief_shadow_layer`: reads with a named mip, inside a branch on the pixel's own weight); the same four in the 2 m and the 8 m layer.
    assert_eq!(out.matches("t112.xyxx, s0").count(), 14);
    assert_eq!(out.matches("sample_l_indexable(texture2darray)(float,float,float,float) r12.xy, r17.xyzx, t112.xyxx, s0, r11.w\n").count(), 8);
    assert_eq!(out.matches("sample_l_indexable(texture2darray)(float,float,float,float) r12.xy, r17.xyzx, t111.xyzw, s0, r11.w\n").count(), 4);
    assert_eq!(out.matches("sample_l_indexable(texture2darray)(float,float,float,float) r12.xy, r17.xyzx, t114.xyzw, s0, r11.w\n").count(), 4);
    // Their weight (r30.w) is 0 on the ice types and without the sun pass's direction, and the shadow joins the ice's in r28.z.
    assert!(out.contains("// EDCAS relief shadows: z627 (0 = on, under 0 = off, else a factor)\n"));
    // It comes in over the sun's first degrees (a ramp on the sun's sine, r30.z), not at a cut.
    assert!(out.contains("and r30.w, r30.w, r13.x\nmad_sat r13.y, r30.z, l(50.000000), l(-1.500000)\nmul r30.w, r30.w, r13.y\nmov r31.xyzw, l(0.000000, 0.000000, 0.000000, 0.000000)\n"), "{out}");
    assert!(out.contains("mul r12.x, r12.x, r30.w\nmad r28.z, r12.x, l(1.555556), r28.z\n"), "{out}");
    assert!(out.contains("eq r15.w, r8.y, l(9.000000)\nmovc r1.xyz, r15.wwww, r18.zzzz, r1.xyzx\n"));
    assert!(out.contains("movc r18.y, r7.x, r15.w, l(0.000000)\n"));
    // The crust's fields are value noise of the point on the planet (three octaves, two of drifts and the snow relief's mounds; the pillows are off, ground_tint.py
    // `SNOW_PILLOWS` is empty; `crust_octave`), no tiled sample of the colour layer: the key constants once an octave, no
    // t110 read but the 32 m layer's, the 8 and 2 m and 0.5 m ones' (three each, hex-tiled) and the three planes'.
    // Two more since client 0.43.535: the two slow noises of the snow's wind ridges (ground_tint.py `RIDGE_FIELDS`: one moves a ridge's line, one gates its height).
    // Two more since client 0.43.206: the two slower noises that bend the mounds' lattice (ground_tint.py `SNOW_MOUND_WARP`; the mounds stood in rows
    // and columns). The drifts are bent by the field before them (`CRUST_DRIFT_WARP`: their edges were ruler-straight along the wind).
    assert_eq!(out.matches("imul null, r23.xyzw, r23.xyzw, l(0x8da6b343,").count(), 10);
    assert_eq!(out.matches("l(1.600000, -1.200000, 0.250000, 0.000000)").count(), 2, "{out}");
    assert_eq!(out.matches("t110.xyzw, s0").count(), 1 + 3 + 3);
    // The far look (ground_tint.py `CRUST_FAR_K`, client 0.43.180): no blend into the plain cover by the distance any more (it was 1 / (700 - 150) per
    // metre from 150 m). Each octave of the score is left out as a pixel stops resolving it (its fade by the ground footprint, here for the 650 m
    // one: 1 up to 162.5 m of ground a pixel, 0 from 325), and past the lace the mask is the far cut: the smoothstep of a ramp of the score over
    // the share's normal quantile, its slope 0.25 over the deviation of the octaves left out, at most 5, a pixel wide at least.
    assert!(!out.contains("l(0.001818182), l(-0.272727)"), "{out}");
    assert!(out.contains("mov r7.w, l(0.765700)\nmad_sat r7.z, r26.z, l(-0.006153846), l(2.000000)\nmul r7.z, r7.z, r7.z\nmad r7.w, r7.z, l(-0.049240), r7.w\n"), "{out}");
    assert!(out.contains("mad_sat r19.x, r18.y, l(-1.600000000), l(2.000000)\nmul r19.x, r19.x, l(2.800000)\nmad r18.x, r15.y, r19.x, r18.x\n"), "{out}");
    assert!(out.contains("max r7.w, r7.w, l(0.000001)\nrsq r7.w, r7.w\nmul r7.w, r7.w, l(0.250000)\nmin r7.w, r7.w, l(5.000000)\n"), "{out}");
    assert!(out.contains("mad r15.z, r15.z, l(-0.002131013), l(0.427713124)\nmul r15.y, r15.z, r15.y\nmad r15.y, r15.y, l(0.875043), r18.x\nadd r15.y, r15.y, l(-0.500000)\nderiv_rtx_fine r15.z, r15.y\nderiv_rty_fine r15.w, r15.y\n"), "{out}");
    assert!(out.contains("mad_sat r15.y, r15.y, r7.w, l(0.500000)\nmad r15.z, r15.y, l(-2.000000), l(3.000000)\nmul r15.y, r15.y, r15.y\nmul r15.y, r15.y, r15.z\nadd r15.y, r15.y, -r7.x\nmad r7.x, r15.y, r7.y, r7.x\n"), "{out}");
    // The snow is a density and a lace (ground_tint.py `crust_snow`, no threshold of the score): saturate((w + d - T) K) in b.x
    // (r7), the lace giving way to the far cut by the ground footprint, and none where the cover (j.x = r15.x) is under 0.
    assert!(out.contains("rcp r7.y, r7.y\nmin r7.y, r7.y, l(20.000000)\nadd r7.x, r7.x, l(-0.925000)\nmad_sat r7.x, r7.x, r7.y, l(0.500000)\n"), "{out}");
    assert!(out.contains("lt r7.w, r15.x, l(0.000000)\nmovc r18.x, r7.w, l(0.000000), r7.x\n"), "{out}");
    // The dusting (ground_tint.py `CRUST_DUST`): the ramp of w + d over 0.2 under the lace's threshold 0.9, squared, times 0.35 by the switch z532 (one
    // component of row 532 read into b.y); the mask is the stronger of the fragments and it.
    assert!(out.contains("mad_sat r7.x, r7.x, r7.y, l(0.500000)\nadd r7.w, r6.z, r6.y\nmad_sat r7.w, r7.w, l(5.000000), l(-3.500000)\nmul r7.w, r7.w, r7.w\nld_indexable(texture1d)(float,float,float,float) r7.y, l(532, 0, 0, 0), t120.xzxx\neq r7.z, r7.y, l(0.000000)\nmovc r7.y, r7.z, l(1.000000), r7.y\nmax r7.y, r7.y, l(0.000000)\nmul r7.y, r7.y, l(0.350000)\nmul r7.w, r7.w, r7.y\nmax r7.x, r7.x, r7.w\n"), "{out}");
    // The wind ridges' height (ground_tint.py `snow_ridges`, r32.x) joins the snow's by its screen derivatives only.
    // The snow's own relief (ground_tint.py `snow_relief`): the scales' fades in b (r7), the height's screen derivatives
    // (b.x = r7.x) join the relief's i (r14), the ice's scaled by v.y (r26.y) first; off the ice (m.y = r18.y = 0) exactly nothing.
    assert!(out.contains("mul r6.y, r18.x, r18.y\nmin r6.y, r6.y, l(1.000000)\n"), "{out}");
    assert!(out.contains("deriv_rtx_fine r7.y, r15.x\nderiv_rty_fine r7.z, r15.x\nadd r7.y, r7.y, r14.z\nadd r7.z, r7.z, r14.w\nderiv_rtx_fine r32.y, r32.x\nderiv_rty_fine r32.z, r32.x\nadd r7.y, r7.y, r32.y\nadd r7.z, r7.z, r32.z\nmul r7.yz, r7.xyzx, r15.wwww\nmul r14.xy, r14.xyxx, r26.yyyy\nadd r14.xy, r14.xyxx, r7.yzyy\n"), "{out}");
    // The lace from the snow height map (ground_tint.py `snow_lace`: k.y = r16.y smoothstepped between the levels into a.z = r6.z, the strongest of that and the
    // cracks in j.y = r15.y; no noise and no flakes), and the map's relief scaled by it (floors smooth, fragments rough) and by 1 - 0.7 thick (thick = r7.w, from the density in r6.y on entry to `snow_relief`: softer bend, no pillows, softer bend, blue hollows in v.w = r26.w).
    assert!(out.contains("mad_sat r6.z, r16.y, l(32.786885), l(0.377049)\nmad r15.z, r6.z, l(-2.000000), l(3.000000)\nmul r6.z, r6.z, r6.z\nmul r6.z, r6.z, r15.z\nmax r6.z, r6.z, r15.y\n"), "{out}");
    assert!(out.contains("mad r7.x, r6.z, l(0.700000), l(0.300000)\nmad r7.y, r7.w, l(-0.700000), l(1.000000)\nmul r7.x, r7.x, r7.y\nmul r16.y, r16.y, r7.x\nmul r14.zw, r14.xyzw, r7.xxxx\n"), "{out}");
    // The snow's height map, hex-tiled (ground_tint.py `snow_texture`): three vertices' reads of the slopes (t116) and the height (t117), slice 0 (q.z = r17.z
    // is 0 while they are taken and the ground type again after).
    // 3 taps of the slopes and of the height (the 3 hex vertices; the height's x the fractal, y the churn; until client 0.43.172 2 more of the churn a vertex for its
    // own slopes, differences of an 8 bit height that stood as dimples on the snow), the parallax march's 36 + 8 steps of 3 taps each of the BC5 height (explicit mip: sample_l; 72 + 8 until client 0.43.161)
    // and, on the other side of the parallax's switch, the crust shadows' 1 + 8 (the point's own height and the taps toward the sun, ground_tint.py `SHADOW_STEPS`).
    assert_eq!((out.matches("t116.xyxx, s0").count(), out.matches("t117.xxxy, s0").count(), out.matches("t117.xxyx, s0").count(), out.matches("t117.xyzw, s0").count()), (3, 3, 0, 132 + 27));
    // The crust's cast shadows (ground_tint.py `pom`, SHADOW_*): with the parallax off (z514) the switch x532 gates them (under 0 = off), the heights at 0.4 of the
    // map's; nothing is shifted (z.xy = r28.xy = 0), the strongest tap is the shadow, and a far tap reads a coarser mip.
    assert!(out.contains("else\nld_indexable(texture1d)(float,float,float,float) r15.xyzw, l(532, 0, 0, 0), t120.xyzw\nge r13.y, r15.x, l(0.000000)\nand r10.w, r13.x, r13.y\nmov r12.z, l(0.400000)\nif_nz r10.w\n"), "{out}");
    assert!(out.contains("mov r16.y, r25.x\nmov r28.xy, l(0.000000, 0.000000, 0.000000, 0.000000)\n"), "{out}");
    assert_eq!(out.matches("max r15.z, r15.z, r25.x\n").count(), 8);
    assert_eq!(out.matches("max r27.y, r27.y, r10.z\n").count(), 8);
    // The height is read over a round footprint as long as the pixel's longer side times 2 (ground_tint.py `CRUST_LACE_ROUND`, client 0.43.203: the snow's
    // edges shimmered; read over the pixel's own long, thin footprint a piece 10 pixels wide and half a pixel high came through), and the mask's two ramps
    // are 2 pixels wide at least (`CRUST_RAMP_PX`).
    assert_eq!(out.matches("dp2 r12.x, r11.xyxx, r11.xyxx\ndp2 r12.y, r11.zwzz, r11.zwzz\nmax r12.x, r12.x, r12.y\nsqrt r12.x, r12.x\nmul r12.x, r12.x, l(2.000000)\nmov r12.y, l(0.000000)\nsample_d_indexable(texture2darray)(float,float,float,float) r12.zw, r17.xyzx, t117.xxxy, s0, r12.xyxx, r12.yxyy\n").count(), 3, "{out}");
    assert!(out.contains("add r7.y, |r7.y|, |r7.z|\nmul r7.y, r7.y, l(2.000000)\nmax r7.y, r7.y, l(0.000100)\nrcp r7.y, r7.y\n") && out.contains("add r15.z, |r15.z|, |r15.w|\nmul r15.z, r15.z, l(2.000000)\nmax r15.z, r15.z, l(0.000100)\n"), "{out}");
    // The fine layer (ground_tint.py `SNOW_FINE`): the slopes a second time at 12 times each vertex's coordinate and derivatives, three reads; its gain 0.3 by the
    // switch y532, added to the map's screen derivatives.
    assert_eq!(out.matches("mul r13.xy, r13.zwzz, l(12.000000, 12.000000, 0.000000, 0.000000)\nfrc r13.xy, r13.xyxx\nmov r13.z, r17.z\nmul r12.xyzw, r11.xyzw, l(12.000000, 12.000000, 12.000000, 12.000000)\nsample_d_indexable(texture2darray)(float,float,float,float) r27.zw, r13.xyzx, t116.xxxy, s0, r12.xyxx, r12.zwzz\n").count(), 3, "{out}");
    assert!(out.contains("l(532, 0, 0, 0), t120.xyzw\neq r13.x, r13.y, l(0.000000)\nmovc r13.y, r13.x, l(1.000000), r13.y\nmax r13.y, r13.y, l(0.000000)\nmul r13.y, r13.y, l(0.300000)\nmul r27.zw, r27.zzzw, r13.yyyy\n"), "{out}");
    assert!(out.contains("add r14.zw, r14.zzzw, r27.zzzw\n"), "{out}");
    // The slopes are the map's at every density (no differences of the churn's height, no blend by the density: client 0.43.173); under the density 0.7
    // (POM_FRACTAL_D) the hollows still lose the fractal's height (`snow_relief`).
    assert!(!out.contains("div r12.x, r25.x, r7.z\n") && !out.contains("mad r14.zw, -r13.xxxy, r12.wwww, r14.xxzw\n"), "{out}");
    assert!(out.contains("mad_sat r7.x, r6.y, l(-3.333333), l(3.333333)\nmad r16.y, -r16.y, r7.x, r16.y\n"), "{out}");
    // The pebbles' relief strength (k.z = r16.z) cut by the snow density on the ice types only (ground_tint.py `PEBBLE_MIXED`; the mask in f.z = r11.z).
    assert!(out.contains("and r15.w, r15.w, r11.z\nmad r16.z, -r16.z, r15.w, r16.z\n"), "{out}");
    // The mixed zones' ice colour (ground_tint.py `ICE_MIXED`): the polished colour (e = r10) times 1 + the density's ramp (k.w = r16.w, from `snow_relief`) times (tint - 1).
    assert!(out.contains("mov r16.w, r6.y\n"), "{out}");
    assert!(out.contains("\nmul r10.xyz, r10.xyzx, r7.xyzx\nadd r9.xyz, r9.xyzx, -r10.xyzx\n"), "{out}");
    assert_eq!(out.matches("sample_l_indexable(texture2darray)(float,float,float,float) r13.").count(), 132 + 27);
    // The parallax (ground_tint.py `pom`): the switch z514 (0 = off, the default; above 0 = on, a factor on the depth) and the ice types gate it; the shift is z.xy = r28.xy, which every layer's coordinate takes (after
    // the derivatives of the unshifted one).
    assert!(out.contains("ld_indexable(texture1d)(float,float,float,float) r15.xyzw, l(514, 0, 0, 0), t120.xyzw\nmov r12.z, r15.z\n"), "{out}");
    assert!(out.contains("lt r13.y, l(0.000000), r15.z\nand r10.w, r13.x, r13.y\n"), "{out}");
    // The relief's depth: a quarter of the heights (ground_tint.py `POM_DEPTH`), z514 above 0 a factor on it.
    assert!(out.contains("max r12.z, r12.z, l(0.000000)\nmul r12.z, r12.z, l(0.250000)\n"), "{out}");
    assert!(out.contains("movc r28.xy, r13.xxxx, r28.xyxx, l(0.000000, 0.000000, 0.000000, 0.000000)\n"), "{out}");
    assert!(out.contains("mad r6.zw, r28.xxxy, r7.xxxx, r6.xyzw\n"), "{out}");
    // The march's height (`pom_tap`): (wF F + m (C + the sheet, e.y)) times the weight (e.x), wF the fractal's weight by the density: the mask m the lace's height ramp of F plus the density (g.w), smoothstepped; the lace, the hollows and the relief read slice 0 alone.
    assert!(out.contains("mad r25.xy, r25.xyxx, l(0.160000, 0.160000, 0.000000, 0.000000), l(-0.080000, -0.080000, 0.000000, 0.000000)\nmad_sat r25.z, r25.x, l(32.786885), l(0.377049)\n"), "{out}");
    assert!(out.contains("add r25.z, r25.z, r12.w\nmad_sat r25.z, r25.z, l(6.000000), l(-5.400000)\n"), "{out}");
    assert!(out.contains("mad_sat r25.w, r12.w, l(3.333333), l(-2.333333)\nmul r25.x, r25.x, r25.w\nadd r25.y, r25.y, r10.y\nmad r25.x, r25.z, r25.y, r25.x\nmul r25.x, r25.x, r10.x\n"), "{out}");
    // The density d (g.w = r12.w) gates the weight (0 at 0.05, 1 at 0.15: pure ice has no relief) and weighs the fractal in the height (0 under 0.7, 1 at 1): the ice is flat where snow and ice interleave.
    assert!(out.contains("mad_sat r27.z, r12.w, l(10.000000), l(-0.500000)\nmul r27.y, r27.y, r27.z\nmov r10.x, r27.y\n"), "{out}");
    // The self-shadow darkens the albedo off z.z (0 off the ice), y511 = 10 paints the march's depth.
    assert!(out.contains("mad r9.xyz, r7.wwww, l(0.090000, 0.210000, 0.370000, 0.000000), l(-0.450000, -0.450000, -0.450000, 0.000000)\nmad r9.xyz, r9.xyzx, r28.zzzz, l(1.000000, 1.000000, 1.000000, 0.000000)\nmul r1.xyz, r1.xyzx, r9.xyzx\n"), "{out}");
    assert!(out.contains("eq r15.w, r8.y, l(10.000000)\nmovc r1.xyz, r15.wwww, r28.zzzz, r1.xyzx\n"), "{out}");
    assert!(out.contains("mov r17.z, l(0.000000)\nmov r15.xyz, l(0.000000, 0.000000, 0.000000, 0.000000)\n"), "{out}");
    // Nothing of the ice's cracks shows through full snow: the 2 m and 8 m colour layers and the stones' shade scale by v.y.
    assert!(out.contains("mul r10.yz, r10.xyzx, r26.yyyy\n") && out.contains("mul r16.x, r16.x, r26.y\nmad r6.x, r16.x, l(0.900000), r6.x\nadd r6.x, r6.x, r26.x\n"), "{out}");
    // The ground footprint (ground_tint.py `ground_footprint`) in v.z (r26.z): the screen steps of v3, w511 (r8.w) applied; the
    // fades of the lace and of the snow relief's scales go by it, not by the view distance.
    assert!(out.contains("deriv_rtx_fine r7.xyz, r1.xyzx") || out.contains("deriv_rtx_fine r7.xyz, v3.xyzx\nderiv_rty_fine r9.xyz, v3.xyzx\n"), "{out}");
    assert!(out.contains("div r26.z, r7.w, r9.w\n"), "{out}");
    // The snow's soft white cap, by the mask on the ice types.
    assert!(out.contains("min r9.xyz, r1.xyzx, l(0.920000, 0.920000, 0.920000, 0.000000)\n"), "{out}");
    // The colour register is the tinted shader's: the detail multiplies it.
    assert!(out.contains("mul r1.xyz, r1.xyzx, r6.xxxx\n"));
}

#[test]
fn detail_refuses_what_it_does_not_know() {
    let tinted = tint(GROUND).unwrap();
    let untinted = detail(GROUND).unwrap_err();
    assert!(untinted.contains("tinted"), "{untinted}");
    let no_encode = tinted.replace("dp3 r2.y, r0.xyzx, cb1[276].xyzx\n", "");
    assert!(detail(&no_encode).unwrap_err().contains("tinted"));
    let colour_changes = tinted.replace("mov o0.xyzw, r0.xyzw\n", "mov o0.xyzw, r0.xyzw\nmul r1.xyz, r1.xyzx, r0.xxxx\n");
    assert!(detail(&colour_changes).unwrap_err().contains("changes after the normal is encoded"));
    // A change of the alpha is no matter.
    assert!(detail(&tinted.replace("mov o0.xyzw, r0.xyzw\n", "mov o0.xyzw, r0.xyzw\nmul r1.w, r1.w, r0.x\n")).is_ok());
}

#[test]
fn check_operands_catches_a_name_that_was_not_filled_in() {
    assert!(check_operands(&["mad r1.xyz, -r2.xyzx, |r3.x|, l(1.000000, 2, 3, 4)", "// a comment {x}", "ld_indexable(texture1d)(float,float,float,float) r1.xyzw, l(511, 0, 0, 0), t120.xyzw", "div r1.z, cb2[0].x, r3.y"]).is_ok());
    assert!(check_operands(&["mul {a}.xy, r1.xyxx, r2.xxxx"]).unwrap_err().contains("{a}"));
    assert!(check_operands(&["mul r1.xy, r1.xyxx, 0.500000"]).is_err());
    assert!(check_operands(&["mul r1.xy, r1.xyxxx, r2.x"]).is_err());
}

#[test]
fn the_detail_template_is_the_scripts() {
    let Some(dir) = scripts_dir() else { return };
    assert_eq!(GROUND_DETAIL, fs::read_to_string(dir.join("edcas_ground_detail.asm")).unwrap(), "cp scripts/ed-shader/edcas_ground_detail.asm crates/client/shader_mods/");
    // And the script still makes it (where python3 is).
    if let Ok(out) = std::process::Command::new("python3").arg(dir.join("ground_tint.py")).arg("--template").output() {
        if out.status.success() {
            assert_eq!(GROUND_DETAIL, String::from_utf8_lossy(&out.stdout), "ground_tint.py --template makes something else: run it into scripts/ed-shader/edcas_ground_detail.asm and crates/client/shader_mods/");
        }
    }
}

// ---- the embedded files follow scripts/ed-shader

fn scripts_dir() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/ed-shader");
    dir.is_dir().then_some(dir)
}

#[test]
fn the_embedded_shaders_are_the_ones_install_py_installs() {
    let Some(dir) = scripts_dir() else { return };
    let py = fs::read_to_string(dir.join("install.py")).unwrap();
    let tuple = py.split("SKY_SHADERS = (").nth(1).and_then(|s| s.split(')').next()).expect("SKY_SHADERS in install.py");
    let listed: Vec<&str> = tuple.split('\'').skip(1).step_by(2).collect();
    let embedded: Vec<&str> = SKY_SHADERS.iter().map(|(n, _)| *n).collect();
    assert_eq!(embedded, listed, "SKY_SHADERS in shader_mods.rs and install.py differ");

    let tint_py = fs::read_to_string(dir.join("ground_tint.py")).unwrap();
    let hashes: Vec<&str> = tint_py.split("GROUND_SHADERS = (").nth(1).and_then(|s| s.split(')').next()).unwrap().split('\'').skip(1).step_by(2).collect();
    assert_eq!(GROUND_SHADERS.to_vec(), hashes, "GROUND_SHADERS in shader_mods.rs and ground_tint.py differ");

    let star_py = fs::read_to_string(dir.join("star_light.py")).unwrap();
    let tuple = |name: &str| -> Vec<String> {
        star_py.split(&format!("{name} = (")).nth(1).and_then(|s| s.split(')').next()).unwrap().split('\'').skip(1).step_by(2).map(str::to_string).collect()
    };
    assert_eq!(SUN_SHADERS.to_vec(), tuple("SUN_SHADERS"), "SUN_SHADERS in shader_mods.rs and star_light.py differ");
    assert_eq!(ATMOSPHERE_SHADERS.to_vec(), tuple("ATMOSPHERE_SHADERS"), "ATMOSPHERE_SHADERS in shader_mods.rs and star_light.py differ");
    assert_eq!(FORWARD_SHADERS.to_vec(), tuple("FORWARD_SHADERS"), "FORWARD_SHADERS in shader_mods.rs and star_light.py differ");
    assert_eq!(LIGHT_LIST_SHADERS.to_vec(), tuple("LIGHT_LIST_SHADERS"), "LIGHT_LIST_SHADERS in shader_mods.rs and star_light.py differ");
}

#[test]
fn the_embedded_files_equal_scripts_ed_shader() {
    let Some(dir) = scripts_dir() else { return };
    for (name, text) in SKY_SHADERS.iter().chain([&(INI_FILE, EDCAS_INI)]) {
        let original = fs::read_to_string(dir.join(name)).unwrap();
        assert_eq!(
            *text, original,
            "crates/client/shader_mods/{name} differs from scripts/ed-shader/{name}: cp scripts/ed-shader/{name} crates/client/shader_mods/"
        );
    }
}

/// Each compiled shader is of the embedded text: its key is the one 3DMigoto works out in the game folder.
/// A changed shader (or a file it includes) fails here until `scripts/ed-shader/shadercache.py` ran.
#[test]
fn the_embedded_caches_are_of_the_embedded_shaders() {
    let ran: Vec<&str> = EDCAS_INI
        .lines()
        .filter_map(|l| l.trim().strip_prefix("ps =").or_else(|| l.trim().strip_prefix("vs =")))
        .map(|v| v.split(';').next().unwrap().trim())
        .filter(|v| v.ends_with(".hlsl"))
        .collect();
    assert!(ran.len() > 30);
    for shader in &ran {
        let stem = shader.trim_end_matches(".hlsl");
        let model = if stem.ends_with("_vs") { "vs_5_0" } else { "ps_5_0" };
        let name = format!("{stem}.{model}.8000.cache");
        let cache = SHADER_CACHES.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no {name}: run scripts/ed-shader/shadercache.py")).1;
        assert_eq!(&cache[..8], b"EDCASSC1");
        let key = u64::from_le_bytes(cache[8..16].try_into().unwrap());
        assert_eq!(Some(key), cache_key(shader, model, 0x8000, &SKY_SHADERS), "{name} is of another text: run scripts/ed-shader/shadercache.py");
        assert_eq!(u32::from_le_bytes(cache[16..20].try_into().unwrap()) as usize, cache.len() - 20);
        assert_eq!(&cache[20..24], b"DXBC");
        assert_eq!(cached_shader(&name).as_deref(), Some(*shader));
    }
    for (name, _) in SHADER_CACHES {
        assert!(ran.iter().any(|s| cached_shader(name).as_deref() == Some(*s)), "{name} is of no shader the ini runs");
    }
}

// ---- the star lens

/// A stand-in for Elite's star vertex shader: its temporaries, the anchor and the lines round it.
const STAR_VS_SAMPLE: &str = "vs_5_0\ndcl_constantbuffer CB1[279], immediateIndexed\ndcl_temps 4\nadd r1.w, r1.w, v2.w\nmov r1.xy, l(0,1.000000,0,0)\ndp3 r2.x, cb1[64].xyzx, r0.xyzx\nmul o1.xyz, v3.xyzx, cb1[72].wwww\nret\n";

#[test]
fn star_lens_goes_in_before_the_anchor_with_registers_of_its_own() {
    let text = star_lens(STAR_VS_SAMPLE).unwrap();
    let k: u32 = STAR_LENS.lines().next().unwrap().split("temps ").nth(1).unwrap().split(';').next().unwrap().trim().parse().unwrap();
    assert!(text.contains(&format!("dcl_temps {}", 4 + k + 2)), "{text}");
    let mark = text.find(STAR_LENS_MARK).unwrap();
    let anchor = text.find(STAR_FORMS[0].anchor).unwrap();
    assert!(mark < anchor);
    assert!(!text.contains('{'), "a placeholder is left");
    // Elite's own registers are not the block's scratch: it writes none of r0 to r3 (it reads r1.w, the star's
    // magnitude), but for the lines after it.
    let block: Vec<&str> = text[mark..anchor].lines().collect();
    let tail = &block[block.len() - 9..];
    assert_eq!(tail[2], format!("movc r0.xyz, r{0}.wwww, r{0}.xyzx, r4.xyzx", 4 + k));
    assert_eq!(tail[7], "mad r1.w, r4.w, l(-0.752575), r1.w");
    assert_eq!(tail[8], "endif");
    // the whole of it only while x553 says a black hole
    assert_eq!(block[1], "ld_indexable(texture1d)(float,float,float,float) r4.x, l(553, 0, 0, 0), t120.xyzw");
    assert_eq!(block[3], "if_nz r4.x");
    assert!(text.contains(&format!("immediateIndexed\n{STAR_LENS_T120}\n")), "{text}");
    for line in &block[4..block.len() - 9] {
        let dest = line.split_whitespace().nth(1).unwrap_or("");
        assert!(!["r0.", "r1.", "r2.", "r3."].iter().any(|r| dest.starts_with(r)), "{line}");
    }
    assert!(block.iter().any(|l| l.contains("r1.w")), "the star's magnitude is read");
    assert!(star_lens(&text).is_err(), "patched twice");
    assert!(star_lens("vs_5_0\ndcl_temps 4\nret\n").is_err());
}

/// A stand-in for the star vertex shader's form for three lensing bodies (the reporter's 2800a1f8462cc4ed): the
/// magnitude in r1.x, the mirror image's fade in r0.w, the drawn flag in r2.y, the lens strengths in r3.x, r5.x
/// and r7.x, read after the anchor.
const STAR_VS3_SAMPLE: &str = "vs_5_0\ndcl_constantbuffer CB1[279], immediateIndexed\ndcl_temps 8\nadd r1.x, r1.x, v2.w\nmov r0.w, l(0)\nmov r2.y, l(1.000000)\ndp3 r4.x, cb1[64].xyzx, r0.xyzx\nadd r1.x, r3.x, r5.x\nadd r1.x, r7.x, r1.x\nmul o1.w, r0.w, r2.y\nret\n";

#[test]
fn star_lens_goes_into_the_form_for_three_lenses_with_its_registers() {
    // The reporter's game made the star shader for three lensing bodies at a black hole (README.md "Black holes",
    // 2026-12-07): its registers differ, and the lens must set those, not the one-lens form's.
    let text = star_lens(STAR_VS3_SAMPLE).unwrap();
    let k: u32 = STAR_LENS.lines().next().unwrap().split("temps ").nth(1).unwrap().split(';').next().unwrap().trim().parse().unwrap();
    assert!(text.contains(&format!("dcl_temps {}", 8 + k + 4)), "{text}");
    // The hole may be in any of the three slots (the owner's in the third, ed_frame34983): the strongest is taken,
    // and the block reads no slot's rows itself.
    let (p, s) = (format!("r{}", 8 + k + 2), format!("r{}", 8 + k + 3));
    assert!(text.contains(&format!("lt r8.x, {s}.x, cb1[79].x\nmovc {p}.xyzw, r8.xxxx, cb1[76].xyzw, {p}.xyzw\nmovc {s}.xyzw, r8.xxxx, cb1[79].xyzw, {s}.xyzw")), "{text}");
    let mark = text.find(STAR_LENS_MARK).unwrap();
    let anchor = text.find(STAR_FORMS[1].anchor).unwrap();
    let picked = text.find("cb1[79].xyzw").unwrap();
    assert!(!text[picked + 12..anchor].contains("cb1[74]") && !text[picked + 12..anchor].contains("cb1[77]"), "{text}");
    assert!(mark < anchor);
    let block: Vec<&str> = text[mark..anchor].lines().collect();
    let tail = &block[block.len() - 11..];
    assert_eq!(tail[2], format!("movc r0.xyz, r{0}.wwww, r{0}.xyzx, r8.xyzx", 8 + k));
    assert_eq!(tail[3], format!("mov r2.y, r{}.w", 8 + k), "the drawn flag");
    assert_eq!(&tail[4..8], ["mov r0.w, l(0)", "mov r3.x, l(0)", "mov r5.x, l(0)", "mov r7.x, l(0)"], "fade and lens strengths");
    assert_eq!(tail[9], "mad r1.x, r8.w, l(-0.752575), r1.x", "the magnitude");
    assert_eq!(block[3], "if_nz r8.x");
    // Elite's registers are not the block's scratch, and the one-lens form's magnitude is not touched.
    for line in &block[4..block.len() - 11] {
        let dest = line.split_whitespace().nth(1).unwrap_or("");
        assert!(!(0..8).any(|r| dest.starts_with(&format!("r{r}."))), "{line}");
    }
    assert!(block.iter().any(|l| l.contains("r1.x")) && !block.iter().any(|l| l.contains("r1.w")), "reads the magnitude in r1.x");
    // A shader with both anchors is neither.
    assert!(star_lens(&STAR_VS3_SAMPLE.replace("ret\n", "dp3 r2.x, cb1[64].xyzx, r0.xyzx\nret\n")).is_err());
}

#[test]
fn star_lens_is_what_star_lens_py_makes() {
    let Some(dir) = scripts_dir() else { return };
    let tmp = std::env::temp_dir().join(format!("edcas-star-lens-{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    for sample in [STAR_VS_SAMPLE, STAR_VS3_SAMPLE] {
        fs::write(tmp.join("in.txt"), sample).unwrap();
        let Ok(out) = std::process::Command::new("python3").arg(dir.join("star_lens.py")).arg("--patch").arg(tmp.join("in.txt")).arg(tmp.join("out.txt")).output() else { return };
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(star_lens(sample).unwrap(), fs::read_to_string(tmp.join("out.txt")).unwrap());
    }
    assert_eq!(STAR_LENS, fs::read_to_string(dir.join("edcas_star_lens.asm")).unwrap(), "cp scripts/ed-shader/edcas_star_lens.asm crates/client/shader_mods/");
    let _ = fs::remove_dir_all(&tmp);
}

/// The lines of Elite's star pixel shader the star veil goes by.
const STAR_PS_SAMPLE: &str = "ps_5_0\ndcl_constantbuffer CB1[91], immediateIndexed\ndcl_resource_texture2d (float,float,float,float) t0\ndcl_resource_texture2d (float,float,float,float) t3\ndcl_input_ps linear v0.xyz\ndcl_input_ps linear v5.xy\ndcl_output o0.xyzw\ndcl_temps 6\nmax r0.xyz, r3.xywx, l(0.000000, 0.000000, 0.000000, 0.000000)\nmul o0.xyz, r0.xyzx, cb1[90].yyyy\nret\n";
#[test]
fn star_veil_dims_the_star_by_the_cloud_pictures_opacity_at_its_pixel() {
    let text = star_veil(STAR_PS_SAMPLE).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let at = |l: &str| lines.iter().position(|x| *x == l).unwrap_or_else(|| panic!("{l} is missing in\n{text}"));
    // the pixel's place after the last input, the picture after the last resource, one more temporary
    assert_eq!(at("dcl_input_ps_siv linear noperspective v6.xy, position"), at("dcl_input_ps linear v5.xy") + 1);
    assert_eq!(at("dcl_resource_texture2d (float,float,float,float) t110"), at("dcl_resource_texture2d (float,float,float,float) t3") + 1);
    assert!(text.contains("dcl_temps 7\n") && !text.contains("dcl_temps 6\n"));
    // the opacity (the picture's alpha) of the half-size texel under the pixel, and the light times what is left
    let mark = lines.iter().position(|l| l.starts_with(STAR_VEIL_MARK)).unwrap();
    assert_eq!(lines[mark + 1], "mul r6.xy, v6.xyxx, l(0.500000, 0.500000, 0.000000, 0.000000)");
    assert_eq!(lines[mark + 4], "ld_indexable(texture2d)(float,float,float,float) r6.x, r6.xyzw, t110.wxyz");
    assert_eq!(lines[mark + 5], "add_sat r6.x, -r6.x, l(1.000000)");
    assert_eq!(lines[mark + 6], "mul r0.xyz, r0.xyzx, r6.xxxx");
    assert_eq!(lines[mark + 7], "mul o0.xyz, r0.xyzx, cb1[90].yyyy");
    assert!(star_veil(&text).is_err(), "patched twice");
    assert!(star_veil("ps_5_0\ndcl_temps 4\nret\n").is_err());
    assert!(star_veil(&STAR_PS_SAMPLE.replace("dcl_input_ps linear v5.xy", "dcl_input_ps_siv linear noperspective v5.xy, position")).is_err());
}

#[test]
fn star_veil_is_what_star_veil_py_makes() {
    let Some(dir) = scripts_dir() else { return };
    let tmp = std::env::temp_dir().join(format!("edcas-star-veil-{}", std::process::id()));
    fs::create_dir_all(&tmp).unwrap();
    fs::write(tmp.join("in.txt"), STAR_PS_SAMPLE).unwrap();
    let Ok(out) = std::process::Command::new("python3").arg(dir.join("star_veil.py")).arg("--patch").arg(tmp.join("in.txt")).arg(tmp.join("out.txt")).output() else { return };
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(star_veil(STAR_PS_SAMPLE).unwrap(), fs::read_to_string(tmp.join("out.txt")).unwrap());
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn the_star_veils_copy_is_made_from_the_export_and_leaves_another_mods_file() {
    let dir = std::env::temp_dir().join(format!("edcas-star-veil-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(FIXES)).unwrap();
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    let copy = dir.join(FIXES).join(format!("{SKY_STARS_PS}-ps.txt"));
    assert!(!make_star_veil(&dir), "no export yet");
    fs::write(exported_path(&dir, SKY_STARS_PS), STAR_PS_SAMPLE).unwrap();
    assert!(make_star_veil(&dir));
    assert_eq!(fs::read_to_string(&copy).unwrap(), star_veil(STAR_PS_SAMPLE).unwrap());
    assert!(star_veil_installed(&dir));
    fs::write(&copy, "another mod's").unwrap();
    assert!(make_star_veil(&dir));
    assert_eq!(fs::read_to_string(&copy).unwrap(), "another mod's");
    assert!(!star_veil_installed(&dir));
    let _ = fs::remove_dir_all(&dir);
}

// ---- d3dx.ini

#[test]
fn set_option_replaces_adds_and_uncomments() {
    let ini = "[System]\nfoo = 1\n; params_file = old\n\n[Hunting]\n; hunting = 1\n\n[Rendering]\nexport_shaders=1\n";
    // A commented-out line is the key's home when there is no active one.
    let out = set_option(ini, "System", "params_file", "ShaderFixes\\p.txt");
    assert!(out.starts_with("[System]\nfoo = 1\nparams_file = ShaderFixes\\p.txt\n\n[Hunting]"), "{out}");
    let out = set_option(&out, "System", "params_file", "new");
    assert_eq!(out.matches("params_file").count(), 1, "{out}");
    // An active line wins over a commented one before it.
    let out = set_option("[A]\n; k = 1\nk = 2\n", "A", "k", "3");
    assert_eq!(out, "[A]\n; k = 1\nk = 3\n");
    // No line at all: added under the header.
    let out = set_option("[A]\nz500 = 1\n", "A", "k", "3");
    assert_eq!(out, "[A]\nk = 3\nz500 = 1\n");
    let out = set_option(ini, "Hunting", "hunting", "0");
    assert!(out.contains("[Hunting]\nhunting = 0\n\n[Rendering]"), "{out}");
    let out = set_option(ini, "Rendering", "export_shaders", "0");
    assert!(out.ends_with("[Rendering]\nexport_shaders = 0\n"), "{out}");
    let out = set_option(ini, "Missing", "a", "b");
    assert!(out.ends_with("export_shaders=1\n\n[Missing]\na = b\n"), "{out}");
    // Only inside the section, and keys that merely start the same stay.
    let out = set_option("[A]\nhunting_x = 1\n[B]\nhunting = 5\n", "A", "hunting", "0");
    assert_eq!(out, "[A]\nhunting = 0\nhunting_x = 1\n[B]\nhunting = 5\n");
    // Section and key names ignore case.
    assert_eq!(set_option("[hunting]\nHUNTING=2\n", "Hunting", "hunting", "0"), "[hunting]\nhunting = 0\n");
}

#[test]
fn get_option_reads_active_lines_of_the_section_only() {
    let ini = "[A]\nx500 = 1\n[B]\n;x = 2\ny500 = 3\n";
    assert_eq!(get_option(ini, "A", "x500").as_deref(), Some("1"));
    assert_eq!(get_option(ini, "B", "x500"), None);
    assert_eq!(get_option(ini, "B", "y500").as_deref(), Some("3"));
    assert_eq!(get_option(ini, "C", "y500"), None);
}

#[test]
fn include_is_added_once_and_removed() {
    let ini = "[Include]\n; nothing\n\n[Other]\na = 1\n";
    let once = add_include(ini);
    assert_eq!(once, "[Include]\ninclude = ShaderFixes\\edcas.ini\n; nothing\n\n[Other]\na = 1\n");
    assert_eq!(add_include(&once), once);
    assert_eq!(remove_include(&once), ini);
    let without = add_include("[Other]\na = 1\n");
    assert!(without.ends_with("[Include]\ninclude = ShaderFixes\\edcas.ini\n"), "{without}");
    // Another include and a commented one are not ours.
    let ini = "[Include]\ninclude = ShaderFixes\\other.ini\n;include = ShaderFixes\\edcas.ini\ninclude_recursive = x\n";
    assert_eq!(add_include(ini).matches("edcas.ini").count(), 2);
    assert_eq!(remove_include("[Include]\nInclude=shaderfixes\\EDCAS.ini\n"), "[Include]\n");
}

#[test]
fn comment_out_only_touches_active_lines_of_that_key() {
    let out = comment_out("analyse_frame = 1\n;analyse_frame = 2\nanalyse_frame_x = 3\n", "analyse_frame");
    assert_eq!(out, ";analyse_frame = 1\n;analyse_frame = 2\nanalyse_frame_x = 3\n");
    // a reload key without a modifier goes, one with a modifier (the owner's Ctrl+F12) stays
    let out = unbind_plain("reload_config = no_modifiers VK_F10\nreload_config=F10\nreload_config = ctrl VK_F12\nreload_config = no_ctrl SHIFT F10\nreload_config_x = F10\n", "reload_config");
    assert_eq!(out, ";reload_config = no_modifiers VK_F10\n;reload_config=F10\nreload_config = ctrl VK_F12\nreload_config = no_ctrl SHIFT F10\nreload_config_x = F10\n");
}

#[test]
fn edit_ini_keeps_line_ends_and_foreign_bytes() {
    let tmp = temp("edit-ini");
    let path = tmp.join("d3dx.ini");
    fs::write(&path, b"[Hunting]\r\n; caf\xe9 \xff\r\nhunting = 1\r\n").unwrap();
    edit_ini(&path, |i| set_option(&i, "Hunting", "hunting", "0")).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"[Hunting]\r\n; caf\xe9 \xff\r\nhunting = 0\r\n");
    edit_ini(&path, |i| i).unwrap();
    fs::write(&path, b"[A]\nx500 = 1\n").unwrap();
    edit_ini(&path, |i| set_option(&i, "A", "x500", "2")).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"[A]\nx500 = 2\n");
}

// ---- checksum

#[test]
fn the_3dmigoto_list_must_carry_edcas_signature() {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let key_hex: String = key.verifying_key().as_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let zip = b"the real zip";
    let hash: String = Sha256::digest(zip).iter().map(|b| format!("{b:02x}")).collect();
    let sums = format!("{hash}  {ZIP_NAME}\n");
    let sig = key.sign(sums.as_bytes()).to_bytes();

    let checked = signed_sums(sums.as_bytes(), &sig, &key_hex).unwrap();
    verify_checksum(zip, &checked, ZIP_NAME).unwrap();

    // Someone who swapped the zip and its line on the server cannot sign the new list.
    let evil = b"a planted d3d11.dll";
    let evil_hash: String = Sha256::digest(evil).iter().map(|b| format!("{b:02x}")).collect();
    let swapped = format!("{evil_hash}  {ZIP_NAME}\n");
    assert!(signed_sums(swapped.as_bytes(), &sig, &key_hex).is_err());
    // Nor sign it with a key of their own.
    let other = SigningKey::from_bytes(&[9u8; 32]);
    assert!(signed_sums(swapped.as_bytes(), &other.sign(swapped.as_bytes()).to_bytes(), &key_hex).is_err());
    assert!(signed_sums(sums.as_bytes(), b"", &key_hex).is_err());
}

#[test]
fn checksum_is_checked_against_the_list() {
    let data = b"hello";
    // sha256("hello")
    let hash = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    let sums = format!("{}  other.zip\n{hash}  edcas.zip\n", "0".repeat(64));
    verify_checksum(data, &sums, "edcas.zip").unwrap();
    verify_checksum(data, &format!("{}  edcas.zip\n", hash.to_uppercase()), "edcas.zip").unwrap();
    verify_checksum(data, &format!("{hash} *edcas.zip\n"), "edcas.zip").unwrap();
    assert!(verify_checksum(b"HELLO", &sums, "edcas.zip").unwrap_err().contains("damaged"));
    assert!(verify_checksum(data, &sums, "missing.zip").unwrap_err().contains("doesn't list"));
    assert!(verify_checksum(data, "", "edcas.zip").unwrap_err().contains("doesn't list"));
}

// ---- install and remove on a made-up game folder

/// A folder under the system temp dir, deleted when the test drops it (also on a failed
/// assertion: a panic unwinds through the drop).
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for Temp {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Temp {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

fn temp(name: &str) -> Temp {
    let dir = std::env::temp_dir().join(format!("edcas-shader-mods-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}

const EDCAS_DLL: &[u8] = b"MZ patched 3dmigoto  params_file=%S  ";
const STOCK_DLL: &[u8] = b"MZ stock 3dmigoto";
/// edloader's d3d11.dll: its list file's name as a wide string.
const EDLOADER_DLL: &[u8] = b"MZ loader \\\0e\0d\0l\0o\0a\0d\0e\0r\0.\0t\0x\0t\0\0\0";
const D3DX: &str = "; the release's d3dx.ini\r\n[Logging]\r\n[System]\r\n[Hunting]\r\nhunting = 1\r\nreload_fixes = no_modifiers VK_F10\r\nreload_config = no_modifiers VK_F10\r\nwipe_user_config = ctrl alt no_shift VK_F10\r\n[Rendering]\r\n;export_shaders = 1\r\n[Include]\r\n; none\r\n[KeyAnalyse]\r\nanalyse_frame = 1\r\n";

/// The zip CI builds: the release's files with EDCAS's d3d11.dll, at the root.
fn bundle(dll: &[u8]) -> Bundle {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in [
        ("d3d11.dll", dll),
        ("d3dcompiler_47.dll", b"compiler v2".as_slice()),
        ("d3dx.ini", D3DX.as_bytes()),
        ("ShaderFixes/", b"".as_slice()),
        ("ShaderFixes/mouse.hlsl", b"// release shader".as_slice()),
        ("EDCAS-README.txt", b"readme".as_slice()),
        ("source/params-file.patch", b"patch".as_slice()),
    ] {
        if name.ends_with('/') {
            zip.add_directory(name, opts).unwrap();
        } else {
            zip.start_file(name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
    }
    Bundle { zip: zip.finish().unwrap().into_inner() }
}

fn game(name: &str) -> Temp {
    let dir = temp(name);
    fs::write(dir.join(GAME_EXE), b"exe").unwrap();
    dir
}

fn read(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(rel)).unwrap()
}

#[test]
fn edloaders_dll_is_never_replaced() {
    let dir = game("edloader");
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    // the compiled shaders lie beside the texts, so the game's next start compiles none
    for (name, bytes) in SHADER_CACHES {
        assert_eq!(fs::read(dir.join(FIXES).join(name)).unwrap(), bytes, "{name}");
    }
    // The player puts edloader in, as its manual says.
    fs::write(dir.join("d3d11.dll"), EDLOADER_DLL).unwrap();
    assert!(!damage(&dir).iter().any(|d| d.contains("d3d11.dll")), "{:?}", damage(&dir));
    let _ = repair(&dir);
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDLOADER_DLL, "repair leaves edloader in place");
    let err = install(&dir, &bundle(EDCAS_DLL), "1.0.1", Wanted::ALL, |_| {}).unwrap_err();
    assert!(err.contains("edloader"), "{err}");
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDLOADER_DLL, "an update leaves edloader in place");
    assert!(dll_report(&dir).contains("edloader's"), "{}", dll_report(&dir));
    remove(&dir).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDLOADER_DLL, "remove leaves edloader in place");
}

/// ED-UP's d3d11.dll: its version info's CompanyName, a wide string.
fn edup_dll() -> Vec<u8> {
    let mut dll = b"MZ ed-up proxy CompanyName\0".to_vec();
    dll.extend("ED-UP (unofficial)".encode_utf16().flat_map(u16::to_le_bytes));
    dll
}

/// ED-UP 0.23.0 keeps its settings in `AppData\Local\EDUP\<install>` of the user folder the journals are in,
/// no longer in the game folder: the chain is read from there (a player's log, 2026-12-02).
#[test]
fn ed_ups_chain_is_read_from_its_own_settings_folder() {
    let dir = game("ed-up-023");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    fs::rename(dir.join("d3d11.dll"), dir.join("d3d11_other.dll")).unwrap();
    fs::write(dir.join("d3d11.dll"), edup_dll()).unwrap();
    // no chain anywhere: no 3DMigoto runs, and ED-UP keeps its slot
    assert_eq!(migoto_dll(&dir), None);
    let user = dir.join("prefix/users/steamuser");
    let journals = user.join("Saved Games/Frontier Developments/Elite Dangerous");
    fs::create_dir_all(&journals).unwrap();
    set_journal_dir(&journals);
    let edup = user.join("AppData/Local/EDUP");
    // another install's folder names a dll that is not in this game folder: not ours
    fs::create_dir_all(edup.join("A1B2")).unwrap();
    fs::write(edup.join("A1B2/edup.ini"), "[advanced]\r\nreal_dll = d3d11_edhm.dll\r\n").unwrap();
    assert_eq!(migoto_dll(&dir), None);
    // the messages name the file ED-UP 0.23 reads, in its own folder, not the old edvr.ini
    let told = damage(&dir).join("; ");
    assert!(told.contains("edup.ini (in ") && told.contains("A1B2") && !told.contains("edvr.ini"), "{told}");
    assert!(edup_refusal(&dir).contains("real_dll = d3d11_edcas.dll under [advanced] in edup.ini (in "));
    fs::create_dir_all(edup.join("C3D4")).unwrap();
    fs::write(edup.join("C3D4/edup.ini"), "[fix]\r\ntemporal_aa = fsr\r\n[advanced]\r\nreal_dll = d3d11_other.dll\r\n").unwrap();
    assert_eq!(migoto_dll(&dir).as_deref(), Some("d3d11_other.dll"));
    assert!(damage(&dir).is_empty(), "{:?}", damage(&dir));
    assert!(dll_report(&dir).contains("d3d11_other.dll is EDCAS's build"), "{}", dll_report(&dir));
    // the one-line form, and it counts before the game folder's old file
    fs::write(edup.join("C3D4/edup.ini"), "advanced.real_dll = d3d11_other.dll ; chained\r\n").unwrap();
    fs::write(dir.join("edvr.ini"), "[advanced]\r\nreal_dll = d3d11_gone.dll\r\n").unwrap();
    assert_eq!(migoto_dll(&dir).as_deref(), Some("d3d11_other.dll"));
    let newer = b"MZ patched 3dmigoto v2  params_file=%S  ";
    install(&dir, &bundle(newer), "1.0.1", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(fs::read(dir.join("d3d11_other.dll")).unwrap(), newer);
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), edup_dll());
}

#[test]
fn edcas_chained_behind_ed_up_is_healthy_and_ed_up_keeps_its_slot() {
    // GitHub issue 13: ED-UP (VR) in the d3d11.dll slot, EDCAS's 3DMigoto renamed and
    // chained by edvr.ini, as ED-UP's manual says. Each repair moved ED-UP aside.
    let dir = game("ed-up");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    fs::rename(dir.join("d3d11.dll"), dir.join("d3d11_edcas.dll")).unwrap();
    fs::write(dir.join("d3d11.dll"), edup_dll()).unwrap();
    let edvr = "[general]\r\nmode = vr\r\n[advanced]\r\nreal_dll = d3d11_edcas.dll\r\n";
    fs::write(dir.join("edvr.ini"), edvr).unwrap();

    assert!(damage(&dir).is_empty(), "{:?}", damage(&dir));
    assert_eq!(repair(&dir).unwrap(), None);
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), edup_dll(), "ED-UP keeps its slot");
    let report = dll_report(&dir);
    assert!(report.contains("ED-UP's") && report.contains("d3d11_edcas.dll is EDCAS's build"), "{report}");

    // An update writes EDCAS's dll where ED-UP chains to, nothing else.
    let newer = b"MZ patched 3dmigoto v2  params_file=%S  ";
    install(&dir, &bundle(newer), "1.0.1", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), edup_dll());
    assert_eq!(fs::read(dir.join("d3d11_edcas.dll")).unwrap(), newer);
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);
    assert!(!dir.join("d3d11_edcas.dll.official").exists());
    assert!(damage(&dir).is_empty());

    // Remove leaves ED-UP and the dll its ini names in place.
    let msg = remove(&dir).unwrap();
    assert!(msg.contains("ED-UP"), "{msg}");
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), edup_dll());
    assert_eq!(fs::read(dir.join("d3d11_edcas.dll")).unwrap(), newer);
    install(&dir, &bundle(newer), "1.0.1", Wanted::ALL, |_| {}).unwrap();

    // EDHM's 3DMigoto under the chained name is another installer's change: repaired
    // there (EDHM's kept beside it), ED-UP still in the slot.
    let edhm = b"MZ edhm 3dmigoto 1.3.16";
    fs::write(dir.join("d3d11_edcas.dll"), edhm).unwrap();
    assert!(damage(&dir)[0].contains("another 3DMigoto"), "{:?}", damage(&dir));
    repair(&dir).unwrap().unwrap();
    assert_eq!(fs::read(dir.join("d3d11_edcas.dll")).unwrap(), newer);
    assert_eq!(fs::read(dir.join("d3d11_edcas.dll.official")).unwrap(), edhm);
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), edup_dll());

    // ED-UP chaining to nothing: no 3DMigoto runs, but EDCAS never moves ED-UP aside.
    fs::write(dir.join("edvr.ini"), "[advanced]\r\n;real_dll = d3d11_edcas.dll\r\n").unwrap();
    assert!(damage(&dir)[0].contains("ED-UP"), "{:?}", damage(&dir));
    assert!(repair(&dir).unwrap_err().contains("ED-UP"));
    assert!(install(&dir, &bundle(newer), "1.0.2", Wanted::ALL, |_| {}).unwrap_err().contains("ED-UP"));
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), edup_dll());

    // With an original kept for the chained name, Remove puts it back there.
    fs::write(dir.join("edvr.ini"), edvr).unwrap();
    remove(&dir).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), edup_dll());
    assert_eq!(fs::read(dir.join("d3d11_edcas.dll")).unwrap(), edhm);
    assert!(!dir.join("d3d11_edcas.dll.official").exists());
}

#[test]
fn another_installers_changes_are_found_and_repaired_when_the_mods_are_installed() {
    let dir = game("edhm");
    // Nothing installed: a foreign dll is none of EDCAS's business.
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    assert!(damage(&dir).is_empty());
    assert_eq!(repair(&dir).unwrap(), None);

    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDCAS_DLL);
    assert_eq!(fs::read(dir.join(EDCAS_DLL_COPY)).unwrap(), EDCAS_DLL, "the install keeps a copy to restore from");
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);
    assert!(damage(&dir).is_empty());
    assert_eq!(repair(&dir).unwrap(), None, "the folder is as we left it: nothing to do");

    // EDHM's installer runs: its own dll over ours, its own d3dx.ini without our lines.
    fs::write(dir.join("d3d11.dll"), b"MZ edhm 3dmigoto 1.3.16").unwrap();
    fs::write(dir.join("d3dx.ini"), "; EDHM's d3dx.ini\r\n[System]\r\n[Include]\r\ninclude = ShaderFixes\\EDHM.ini\r\n").unwrap();
    fs::write(dir.join("ShaderFixes/EDHM.ini"), "; EDHM").unwrap();
    let found = damage(&dir);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].contains("d3d11.dll") && found[1].contains("includes") && found[2].contains("params_file"), "{found:?}");
    assert!(repair(&dir).unwrap().unwrap().contains("Repaired"));
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDCAS_DLL);
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL, "the first kept original stays the one to restore on Remove");
    let ini = read(&dir, "d3dx.ini");
    assert!(ini.contains("include = ShaderFixes\\EDHM.ini\r\n") && ini.contains("include = ShaderFixes\\edcas.ini\r\n"), "{ini}");
    assert_eq!(get_option(&ini.replace("\r\n", "\n"), "System", "params_file").as_deref(), Some("ShaderFixes\\edcas_params.txt"));
    assert!(damage(&dir).is_empty());
    assert_eq!(repair(&dir).unwrap(), None);

    // Only the dll replaced, and the copy to restore from gone (an install before 0.43.82).
    fs::write(dir.join("d3d11.dll"), b"MZ edhm 3dmigoto 1.3.16").unwrap();
    fs::remove_file(dir.join(EDCAS_DLL_COPY)).unwrap();
    assert_eq!(damage(&dir).len(), 1);
    assert!(repair(&dir).unwrap_err().contains("press Update"));
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert!(damage(&dir).is_empty());

    // Remove takes the copy away with the rest; EDHM is still there, so its dll goes back.
    remove(&dir).unwrap();
    assert!(!dir.join(EDCAS_DLL_COPY).exists());
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), STOCK_DLL);
}

#[test]
fn remove_leaves_a_dll_edhm_left_behind_switched_off() {
    // A Windows player, 2026-11-14: EDHM uninstalled, its d3d11.dll still in the folder.
    // Each Remove put it back, and the next Install's warning blamed EDHM again.
    let dir = game("edhm-gone");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);

    let msg = remove(&dir).unwrap();
    assert!(msg.contains("not put back"), "{msg}");
    assert!(!dir.join("d3d11.dll").exists(), "nothing uses the other 3DMigoto: no dll is left active");
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL, "kept, switched off");

    // Installing again keeps the same original and nothing warns.
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert!(damage(&dir).is_empty());
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);

    // An include of a file that is gone uses nothing; one that exists does.
    edit_ini(&dir.join("d3dx.ini"), |ini| ini.replace("[Include]\n", "[Include]\ninclude = EDHM-ini\\edhm.ini\n").replace("[Include]\r\n", "[Include]\r\ninclude = EDHM-ini\\edhm.ini\r\n")).unwrap();
    assert!(!other_mod_in_use(&dir));
    fs::create_dir_all(dir.join("EDHM-ini")).unwrap();
    fs::write(dir.join("EDHM-ini/edhm.ini"), "; EDHM").unwrap();
    assert!(other_mod_in_use(&dir));
    remove(&dir).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), STOCK_DLL);
    assert!(!dir.join("d3d11.dll.official").exists());
}

#[test]
fn an_older_clients_install_is_brought_to_this_version_without_a_download() {
    let dir = game("older");
    export_ground_shaders(&dir);
    install(&dir, &bundle(EDCAS_DLL), "0.9.0", Wanted::ALL, |_| {}).unwrap();
    // The old client's shaders: one file with other text, one that the new version retired.
    fs::write(dir.join(FIXES).join("edcas_clouds.hlsl"), "// old clouds").unwrap();
    fs::write(dir.join(FIXES).join("edcas_ship_probe.hlsl"), "// retired").unwrap();
    assert_eq!(status(&dir, "1.0.0"), Status::UpdateAvailable { installed: Some("0.9.0".to_string()) });

    let mut steps = Vec::new();
    let report = update_shaders(&dir, "1.0.0", Wanted::ALL, &mut |s| steps.push(s.to_string())).unwrap();
    assert_eq!(report.ground_tint, GroundTint::Done);
    assert_eq!(status(&dir, "1.0.0"), Status::Installed { ground_tint: true, star_light: 0 });
    assert_eq!(read(&dir, "ShaderFixes/edcas_clouds.hlsl"), SKY_SHADERS.iter().find(|(n, _)| *n == "edcas_clouds.hlsl").unwrap().1);
    assert!(!dir.join(FIXES).join("edcas_ship_probe.hlsl").exists(), "retired shaders go");
    assert_eq!(read(&dir, "ShaderFixes/edcas.ini"), EDCAS_INI);
    for h in GROUND_SHADERS {
        assert_eq!(read(&dir, &format!("ShaderFixes/{h}-ps.txt")), PATCHED);
    }
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDCAS_DLL, "3DMigoto's files are not the update's business");
    assert!(steps.iter().any(|s| s == "Writing the EDCAS shaders") && !steps.iter().any(|s| s.contains("ownload")), "{steps:?}");
}

#[test]
fn the_unattended_update_is_due_only_for_a_recorded_older_version() {
    let dir = game("due");
    assert!(!update_due(&dir), "nothing installed");
    install(&dir, &bundle(EDCAS_DLL), VERSION, Wanted::ALL, |_| {}).unwrap();
    assert!(!update_due(&dir), "this version");
    fs::write(dir.join(FIXES).join(VERSION_FILE), "0.9.0\n").unwrap();
    assert!(update_due(&dir), "an older client's");
    fs::remove_file(dir.join(FIXES).join(VERSION_FILE)).unwrap();
    assert!(!update_due(&dir), "set up by hand: left alone");
}

/// Exports like the game's, for all three ground shaders.
fn export_ground_shaders(dir: &Path) {
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    for h in GROUND_SHADERS {
        fs::write(exported_path(dir, h), GROUND).unwrap();
    }
    // The sky's stars are drawn long before a landing: the star veil's export is there with the ground's.
    fs::write(exported_path(dir, SKY_STARS_PS), STAR_PS_SAMPLE).unwrap();
}

/// A small made-up lighting shader in the shape of the sun pass: the sun's colour read twice.
const SUN: &str = "ps_5_0\n\
dcl_globalFlags refactoringAllowed\n\
dcl_constantbuffer CB2[47], immediateIndexed\n\
dcl_resource_texture2d (float,float,float,float) t0\n\
dcl_resource_texture2d (float,float,float,float) t1\n\
dcl_input_ps linear v0.xy\n\
dcl_input_ps linear v1.xyz\n\
dcl_output o0.xyz\n\
dcl_temps 3\n\
sample_indexable(texture2d)(float,float,float,float) r0.xyzw, v0.xyxx, t0.xyzw, s0\n\
dp3 r1.w, v1.xyzx, -cb2[42].xyzx\n\
mul r1.xyz, r0.xyzx, cb2[40].xyzx\n\
if_nz r0.w\n\
  mad r2.xyz, r1.wwww, cb2[40].xxyz, r1.xyzx\n\
endif\n\
mul o0.xyz, r2.xyzx, cb2[0].xxxx\n\
ret\n";

/// The sun fixture patched: the declarations, the tint block, the tinted reads.
fn sun_patched() -> String {
    format!(
        "ps_5_0\n\
dcl_globalFlags refactoringAllowed\n\
dcl_constantbuffer CB2[47], immediateIndexed\n\
dcl_constantbuffer CB12[13], immediateIndexed\n\
dcl_resource_texture2d (float,float,float,float) t0\n\
dcl_resource_texture2d (float,float,float,float) t1\n\
dcl_resource_texture1d (float,float,float,float) t120\n\
dcl_resource_texture2d (float,float,float,float) t118\n\
dcl_resource_texture2d (float,float,float,float) t114\n\
dcl_input_ps linear v0.xy\n\
dcl_input_ps linear v1.xyz\n\
dcl_output o0.xyz\n\
dcl_temps 5\n\
{}\n\
mul r3.xyz, r3.xyzx, cb2[40].xyzx\n\
{}\n\
sample_indexable(texture2d)(float,float,float,float) r0.xyzw, v0.xyxx, t0.xyzw, s0\n\
dp3 r1.w, v1.xyzx, -cb2[42].xyzx\n\
mul r1.xyz, r0.xyzx, r3.xyzx\n\
if_nz r0.w\n\
  mad r2.xyz, r1.wwww, r3.xxyz, r1.xyzx\n\
endif\n\
mul o0.xyz, r2.xyzx, cb2[0].xxxx\n\
ret\n",
        tint_block("r3", "r4", Some("v0")).join("\n"),
        sunset_block("r3", "r4").into_iter().chain(cloud_block("r3", "r4")).collect::<Vec<_>>().join("\n")
    )
}

/// Exports for every star light shader: the fake sun pass, with the sky pass's register
/// for the atmosphere's.
fn export_star_light_shaders(dir: &Path) {
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    for (h, source) in star_light_shaders() {
        let text = match source {
            SunSource::Row(row) => SUN.replace("cb2[40]", row),
            SunSource::List(_) => GLASS.to_string(),
        };
        fs::write(exported_path(dir, h), text).unwrap();
    }
}

/// A small made-up glass shader: the sun's record read outside a loop, every record's inside one.
const GLASS: &str = "ps_5_0\n\
dcl_globalFlags refactoringAllowed\n\
dcl_constantbuffer CB1[245], immediateIndexed\n\
dcl_resource_raw t1\n\
dcl_resource_texture2d (float,float,float,float) t3\n\
dcl_input_ps linear v0.xy\n\
dcl_output o0.xyz\n\
dcl_temps 6\n\
ld_raw_indexable(raw_buffer)(mixed,mixed,mixed,mixed) r0.xyz, l(0), t1.xyzx\n\
ld_raw_indexable(raw_buffer)(mixed,mixed,mixed,mixed) r1.xyz, l(16), t1.xyzx\n\
mov r2.xyz, r0.xyzx\n\
mov r3.w, l(1)\n\
loop\n\
  uge r4.w, r3.w, cb1[244].y\n\
  breakc_nz r4.w\n\
  imul null, r4.w, r3.w, l(48)\n\
  ld_raw_indexable(raw_buffer)(mixed,mixed,mixed,mixed) r4.xyz, r4.w, t1.xyzx\n\
  imad r4.w, l(48), r3.w, l(16)\n\
  ld_raw_indexable(raw_buffer)(mixed,mixed,mixed,mixed) r5.xyz, r4.w, t1.xyzx\n\
  mad r2.xyz, r4.xyzx, r5.xyzx, r2.xyzx\n\
  iadd r3.w, r3.w, l(1)\n\
endloop\n\
mov o0.xyz, r2.xyzx\n\
ret\n";

#[test]
fn star_light_list_tints_the_colour_load_of_every_record_and_leaves_the_directions() {
    let out = star_light_list(GLASS, "t1").unwrap();
    let at = |needle: &str| out.find(needle).unwrap_or_else(|| panic!("{needle} missing in {out}"));
    assert!(at("dcl_resource_raw t1\ndcl_resource_texture2d (float,float,float,float) t3\ndcl_resource_texture1d (float,float,float,float) t120\n") < at("dcl_temps 8\n"));
    assert!(at("dcl_temps 8\n// EDCAS star light") < at("ld_indexable(texture1d)(float,float,float,float) r6.xyzw, l(526, 0, 0, 0), t120.xyzw\nld_indexable(texture1d)(float,float,float,float) r7.xyzw, l(515, 0, 0, 0), t120.xyzw\n"));
    assert!(out.contains("r0.xyz, l(0), t1.xyzx\nmul r0.xyz, r0.xyzx, r6.xyzx\nld_raw_indexable(raw_buffer)(mixed,mixed,mixed,mixed) r1.xyz, l(16), t1.xyzx\nmov r2.xyz"), "{out}");
    // (The fixture's loop body lost its indentation in the string literal; the real shader's is kept.)
    assert!(out.contains("r4.xyz, r4.w, t1.xyzx\nmul r4.xyz, r4.xyzx, r6.xyzx\nimad r4.w"), "{out}");
    assert_eq!(out.matches(", r6.xyzx\n").count(), 3, "two colour loads tinted (and the blend's own line): {out}");
    assert!(!out.contains("mul r1.") && !out.contains("mul r5."), "the directions stay: {out}");
    assert!(star_light_list(&out, "t1").unwrap_err().contains("already reads t120"));
    assert!(star_light_list(SUN, "t1").unwrap_err().contains("no paired loads"));
}

#[test]
fn star_light_tints_both_reads_of_the_suns_colour_once_after_the_declarations() {
    let patched = sun_patched();
    assert_eq!(star_light(SUN, "cb2[40]").unwrap(), patched);
    let sky = star_light(&SUN.replace("cb2[40]", "cb1[8]"), "cb1[8]").unwrap();
    assert!(sky.contains("mul r3.xyz, r3.xyzx, cb1[8].xyzx\n") && !sky.contains("cb1[8].xxyz"), "{sky}");
    // The generated lines pass the operand check the ground detail's do.
    let ours: Vec<&str> = patched.lines().filter(|l| l.contains("r3.") || l.contains("r4.")).filter(|l| !l.starts_with("sincos")).collect();
    check_operands(&ours).unwrap();
    // With the screen position declared (the sun pass has it) the hue runs in bands out from the centre.
    assert!(patched.contains("frc r4.x, r4.x\nadd r4.yz, v0.xxyx, l(0.000000, -0.500000, -0.500000, 0.000000)\ndiv r4.w, cb2[1].x, cb2[1].y\nmul r4.y, r4.y, r4.w\ndp2 r4.w, r4.yzyy, r4.yzyy\nsqrt r4.w, r4.w\nmad r4.x, r4.w, l(-1.000000), r4.x\nmul r4.x, r4.x, l(6.283185)\n"), "{patched}");
    let no_uv = SUN.replace("dcl_input_ps linear v0.xy\n", "dcl_input_ps linear v0.xyz\n");
    assert!(star_light(&no_uv, "cb2[40]").unwrap().contains("frc r4.x, r4.x\nmul r4.x, r4.x, l(6.283185)\n"), "no screen position, no bands");
    assert!(!sky.contains("dp2 r4.w"), "the bands are the sun pass's alone");
    // The rainbow: the clock row, three phases a third of a turn apart, the blend by x527.
    assert!(patched.contains("l(515, 0, 0, 0), t120.xyzw\nmul r4.x, r4.z, l(0.300000)\nfrc r4.x, r4.x\n") && patched.contains("sincos null, r4.xyz, r4.xyzx\n") && patched.contains("ld_indexable(texture1d)(float,float,float,float) r4.w, l(527, 0, 0, 0), t120.xxxx\nmov_sat r4.w, r4.w\n"), "{patched}");
}

/// A made-up sky pass with Elite's strength of the air's light in its end.
fn with_air(sky: &str) -> String {
    sky.replace("mul o0.xyz,", "mul r0.w, r0.w, cb1[24].x\nmul o0.xyz,")
}

#[test]
fn the_sky_pass_keeps_its_air_in_analysis_mode() {
    let sky = with_air(&SUN.replace("cb2[40]", "cb1[8]"));
    let out = star_light(&sky, "cb1[8]").unwrap();
    assert!(out.contains("t120.yxxx\nmax r3.w, r4.x, cb1[24].x\n") && out.contains("mul r0.w, r0.w, r3.w\n"), "{out}");
    assert_eq!(out.matches("cb1[24].x").count(), 1, "read once, in our line: {out}");
    // Only the sky pass: cb1[24] is something else in the others.
    assert!(!star_light(&with_air(SUN), "cb2[40]").unwrap().contains("y527"));
}

/// `star_light.<function>(asm, arg)` of `scripts/ed-shader/star_light.py`, where python3 is.
fn star_light_py(function: &str, asm: &str, arg: &str) -> Option<String> {
    let dir = scripts_dir()?;
    let script = "import sys; sys.path.insert(0, sys.argv[1]); import star_light; sys.stdout.write(getattr(star_light, sys.argv[2])(sys.stdin.read(), sys.argv[3]))";
    let mut child = std::process::Command::new("python3")
        .args(["-c", script, dir.to_str()?, function, arg])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(asm.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn star_light_py_patches_as_the_port_does() {
    let sky = SUN.replace("cb2[40]", "cb1[8]");
    let air = with_air(&sky);
    for (asm, source) in [(SUN, "cb2[40]"), (sky.as_str(), "cb1[8]"), (air.as_str(), "cb1[8]")] {
        let Some(py) = star_light_py("star_light", asm, source) else { return };
        assert_eq!(star_light(asm, source).unwrap(), py, "star_light.py and shader_mods::star_light differ on the made-up shader ({source})");
    }
    if let Some(py) = star_light_py("star_light_list", GLASS, "t1") {
        assert_eq!(star_light_list(GLASS, "t1").unwrap(), py, "star_light.py and shader_mods::star_light_list differ on the made-up glass shader");
    }
}

/// A made-up HUD panel shader: the panel texture at `v4.xy`, the colour matrix, the test for an
/// empty pixel, the output times the HUD's brightness.
const HUD: &str = "ps_5_0\n\
dcl_globalFlags refactoringAllowed\n\
dcl_constantbuffer CB1[326], dynamicIndexed\n\
dcl_constantbuffer CB2[13], immediateIndexed\n\
dcl_sampler s0, mode_default\n\
dcl_sampler s1, mode_default\n\
dcl_resource_texture2d (float,float,float,float) t1\n\
dcl_resource_texture2d (float,float,float,float) t2\n\
dcl_input_ps linear v0.xyzw\n\
dcl_input_ps linear v4.xy\n\
dcl_output o0.xyzw\n\
dcl_temps 3\n\
sample_indexable(texture2d)(float,float,float,float) r0.xyzw, v4.xyxx, t2.xyzw, s1\n\
mul r1.xyz, r0.yyyy, cb1[86].xyzx\n\
mad r0.xyz, r0.xxxx, cb1[85].xyzx, r1.xyzx\n\
lt r1.xyzw, r0.xyzw, l(0.0196078438, 0.0196078438, 0.0196078438, 0.0196078438)\n\
and r1.x, r1.y, r1.x\n\
if_nz r1.x\n\
  discard_nz l(-1)\n\
endif\n\
mul o0.xyz, r0.xyzx, cb1[90].yyyy\n\
mov o0.w, r0.w\n\
ret\n";

/// A made-up HUD shader without a panel texture (the radar's disc has this shape): the colour
/// matrix into three parts of a register that are not x y z, the output times the HUD's
/// brightness.
const HUD_LINES: &str = "ps_5_0\n\
dcl_globalFlags refactoringAllowed\n\
dcl_constantbuffer CB1[91], immediateIndexed\n\
dcl_sampler s0, mode_default\n\
dcl_resource_texture2d (float,float,float,float) t0\n\
dcl_input_ps linear v1.xy\n\
dcl_output o0.xyzw\n\
dcl_temps 2\n\
sample_indexable(texture2d)(float,float,float,float) r0.xyzw, v1.xyxx, t0.xyzw, s0\n\
mul r1.xyz, r0.zzzz, cb1[86].xyzx\n\
mad r1.xyz, r0.xxxx, cb1[85].xyzx, r1.xyzx\n\
mad r0.xzw, r0.wwww, cb1[87].xxyz, r1.xxyz\n\
mul o0.xyz, r0.xzwx, cb1[90].yyyy\n\
mov o0.w, r0.y\n\
ret\n";

/// The HUD shaders' exports in a game folder: the panel shader's, the three others' and the
/// two holograms'.
fn export_hud_shader(dir: &Path) {
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    for hash in HUD_PANEL_SHADERS {
        fs::write(exported_path(dir, hash), HUD).unwrap();
    }
    for hash in HUD_COLOUR_SHADERS.iter().chain(HOLOGRAMS.iter().map(|h| &h.shader)) {
        fs::write(exported_path(dir, hash), HUD_LINES).unwrap();
    }
}

#[test]
fn the_huds_blocks_go_in_before_the_output_and_read_their_rows() {
    let patched = hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap();
    let lines: Vec<&str> = patched.split('\n').collect();
    let at = |needle: &str| lines.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("no '{needle}' in\n{patched}"));
    assert!(lines.contains(&"dcl_temps 13") && lines.contains(&T120_DECL), "{patched}");
    // After the empty-pixel test: the colour copied out of the output's register (and kept as
    // Elite's), the HUD's colour, the accents, the gauges, the output from the copy.
    let (copy, colour, gauges, out) = (at("mov r3.xyz, r0.xyzx"), at(&format!("{HUD_MARKER} colour")), at(&format!("{HUD_MARKER} gauges")), at("mul o0.xyz, r3.xyzx, cb1[90].yyyy"));
    let accents = at(&format!("{HUD_MARKER} accents"));
    assert!(at("discard_nz") < copy && lines[copy + 1] == "mov r9.xyz, r3.xyzx" && copy + 2 == colour && colour < accents && accents < gauges && gauges < out, "{patched}");
    for (row, reg) in ACCENT_ROWS.iter().zip([4, 5, 12]) {
        assert!(lines.contains(&format!("ld_indexable(texture1d)(float,float,float,float) r{reg}.xyzw, l({row}, 0, 0, 0), t120.xyzw").as_str()), "{patched}");
    }
    assert!(lines.contains(&"ld_indexable(texture1d)(float,float,float,float) r4.xyzw, l(534, 0, 0, 0), t120.xyzw"), "{patched}");
    for gauge in &GAUGES {
        let load = format!("    ld_indexable(texture1d)(float,float,float,float) r4.xyzw, l({}, 0, 0, 0), t120.xyzw", gauge.row);
        assert_eq!(lines.iter().filter(|l| **l == load).count(), 1, "{}: {patched}", gauge.name);
    }
    assert_eq!(patched.matches("if_nz").count(), patched.matches("endif").count());
    // The second colour is made pale in the fuel bar and the speed alone.
    assert_eq!(patched.matches("sample_l_indexable").count(), GAUGES.iter().filter(|g| g.pale).count());
    // Everything else is the game's.
    let mut rest = lines.clone();
    rest.splice(copy..=out, ["mul o0.xyz, r0.xyzx, cb1[90].yyyy"]);
    rest.retain(|l| *l != T120_DECL);
    assert_eq!(rest.join("\n"), HUD.replace("dcl_temps 3", "dcl_temps 13"));

    // A HUD shader without the panel texture takes the HUD's colour alone, from whichever
    // parts of the register the output reads.
    let patched = hud(HUD_LINES, HUD_ROW, HUD_OWN_ROW, false).unwrap();
    let lines: Vec<&str> = patched.split('\n').collect();
    assert!(lines.contains(&"dcl_temps 9") && lines.contains(&T120_DECL) && lines.contains(&"mov r2.xyz, r0.xzwx") && lines.contains(&"mul o0.xyz, r2.xyzx, cb1[90].yyyy"), "{patched}");
    assert!(patched.contains(&format!("{HUD_MARKER} colour")) && !patched.contains(&format!("{HUD_MARKER} gauges")) && !patched.contains("mul o0.xyz, r0."), "{patched}");
    // Patched once; another shader is refused.
    assert!(hud(&patched, HUD_ROW, HUD_OWN_ROW, false).unwrap_err().contains("already"));
    assert!(hud(SUN, HUD_ROW, HUD_OWN_ROW, false).unwrap_err().contains("HUD shader"));

    // A hologram takes a colour of its own from its row and nothing of the HUD's colour;
    // everything else is the game's.
    const HOLOGRAM_ROW: u32 = 541;
    let patched = hologram(HUD_LINES, HOLOGRAM_ROW).unwrap();
    let lines: Vec<&str> = patched.split('\n').collect();
    let at = |needle: &str| lines.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("no '{needle}' in\n{patched}"));
    let (copy, block, out) = (at("mov r2.xyz, r0.xzwx"), at(&format!("{HUD_MARKER} hologram")), at("mul o0.xyz, r2.xyzx, cb1[90].yyyy"));
    assert!(copy + 1 == block && block < out && lines.contains(&"dcl_temps 5") && lines.contains(&T120_DECL), "{patched}");
    assert_eq!(patched.matches("t120.xyzw").count(), 1, "{patched}");
    assert!(lines.contains(&format!("ld_indexable(texture1d)(float,float,float,float) r3.xyzw, l({HOLOGRAM_ROW}, 0, 0, 0), t120.xyzw").as_str()), "{patched}");
    assert!(!patched.contains(&format!("{HUD_MARKER} colour")) && !patched.contains("sincos") && is_hud_copy(&patched), "{patched}");
    let mut rest = lines.clone();
    rest.splice(copy..=out, ["mul o0.xyz, r0.xzwx, cb1[90].yyyy"]);
    rest.retain(|l| *l != T120_DECL);
    assert_eq!(rest.join("\n"), HUD_LINES.replace("dcl_temps 2", "dcl_temps 5"));
    assert!(hologram(&patched, HOLOGRAM_ROW).unwrap_err().contains("already"));
}

#[test]
fn the_gauges_keep_clear_of_each_other() {
    // Two gauges that both took a pixel would colour it twice.
    let holds = |g: &Gauge, x: f64, y: f64| {
        let within = |r: &[f64; 4]| r[0] <= x && x < r[2] && r[1] <= y && y < r[3];
        g.inside.iter().any(within) && !g.outside.iter().any(within)
    };
    for y in 0..PANEL.1 as u32 {
        for x in 0..PANEL.0 as u32 {
            let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let taken: Vec<&str> = GAUGES.iter().filter(|g| holds(g, x, y)).map(|g| g.name).collect();
            assert!(taken.len() <= 1, "({x}, {y}) is in {taken:?}");
        }
    }
    // The rows are apart from each other and from the HUD's colour row.
    let mut rows: Vec<u32> = GAUGES.iter().map(|g| g.row).chain([HUD_ROW, HUD_OWN_ROW]).chain(HUD_COLOUR_ROWS).chain(HUD_OWN_ROWS).chain([HUD_OWN_ROW + HUD_FADE_AFTER]).chain(HUD_OWN_ROWS.map(|r| r + HUD_FADE_AFTER)).chain(HOLOGRAMS.iter().map(|h| h.row)).chain(GAUGE_FADE_ROWS).chain(GAUGE_FADE_ROWS.map(|r| r + GAUGE_FADE_END_AFTER)).collect();
    rows.sort_unstable();
    rows.dedup();
    // The radar's disc and its rings share a row: two of the colour's rows besides the panels',
    // and so for the own colours and their fades.
    assert_eq!(rows.len(), 3 * GAUGES.len() + 3 * (1 + 2) + HOLOGRAMS.len());
}

#[test]
fn a_fading_copy_takes_the_pixels_place_and_the_plain_one_does_not() {
    // The plain copy: no new input, cb1 as the game declared it, no row of a fade.
    let plain = hud(HUD_LINES, HUD_COLOUR_ROWS[0], HUD_OWN_ROWS[0], false).unwrap();
    assert!(!plain.contains("position") && plain.contains("dcl_constantbuffer CB1[91], immediateIndexed") && !plain.contains("l(548, 0, 0, 0)"), "{plain}");
    // The fading one: the place in the register after the last input, cb1 up to the
    // picture's size, one register more (and the accents' four), and the fade's row read after the own colour's.
    let fading = hud(HUD_LINES, HUD_COLOUR_ROWS[0], HUD_OWN_ROWS[0], true).unwrap();
    assert!(fading.contains("dcl_input_ps linear v1.xy\ndcl_input_ps_siv linear noperspective v2.xy, position\n"), "{fading}");
    assert!(fading.contains("dcl_constantbuffer CB1[332], immediateIndexed") && fading.contains("dcl_temps 10\n"), "{fading}");
    let (own, fade) = (fading.find("l(545, 0, 0, 0)").unwrap(), fading.find("l(548, 0, 0, 0)").unwrap());
    assert!(own < fade && fading.contains("mul r5.yz, v2.xxyx, cb1[331].zzwz"), "{fading}");
    // A panel shader keeps its six registers, and a larger cb1 its size.
    let panel = hud(HUD, HUD_ROW, HUD_OWN_ROW, true).unwrap();
    assert!(panel.contains("dcl_input_ps_siv linear noperspective v5.xy, position") && panel.contains("dcl_constantbuffer CB1[332], dynamicIndexed") && panel.contains("l(547, 0, 0, 0)"), "{panel}");
    assert_eq!(panel.lines().find(|l| l.starts_with("dcl_temps")), hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap().lines().find(|l| l.starts_with("dcl_temps")));
    // A shader that takes the place already keeps its input.
    let with_place = HUD_LINES.replace("dcl_input_ps linear v1.xy\n", "dcl_input_ps linear v1.xy\ndcl_input_ps_siv linear noperspective v2.xy, position\n");
    let kept = hud(&with_place, HUD_COLOUR_ROWS[1], HUD_OWN_ROWS[1], true).unwrap();
    assert_eq!(kept.matches("position").count(), 1, "{kept}");
    assert!(kept.contains("mul r5.yz, v2.xxyx, cb1[331].zzwz"), "{kept}");
    // The parts' shaders: the panels' are part 0, the lines' 1, the radar's two 2.
    assert_eq!([HUD_PANEL_SHADERS[1], HUD_PANEL_EXTRA[0], HUD_COLOUR_SHADERS[0], HUD_COLOUR_SHADERS[1], HUD_COLOUR_SHADERS[2], HUD_COLOUR_SHADERS[3], HUD_COLOUR_SHADERS[4], HUD_CONTACT_SHADERS[2]].map(hud_part), [0, 0, 1, 2, 2, 2, 2, 2]);
    // Only a part in one colour with a second colour set asks for the fading copy.
    let mut g = crate::settings::game_graphics::GameGraphicsSettings { hud_colour: true, ..Default::default() };
    g.hud_parts.lines.fade_to = "#0000ff".to_string();
    assert_eq!(Wanted::of(&g).hud.fade, [false; 3], "a turned part does not fade");
    g.hud_parts.lines.look = crate::settings::game_graphics::PartLook::Colour;
    assert_eq!(Wanted::of(&g).hud.fade, [false, true, false]);
    g.hud_colour = false;
    assert_eq!(Wanted::of(&g).hud.fade, [false; 3]);
}

#[test]
fn the_ground_textures_are_kept_when_their_recipe_is_the_same() {
    let dir = temp("ground-recipe");
    let fixes = dir.as_ref();
    let mut steps = Vec::new();
    write_ground_textures(fixes, &mut |s| steps.push(s.to_string())).unwrap();
    assert!(steps.iter().any(|s| s.starts_with("Making")), "{steps:?}");
    assert_eq!(fs::read_to_string(fixes.join(GROUND_TEXTURE_MARK)).unwrap().trim(), ground_texture_recipe());
    // The same recipe: kept, not made again (a byte changed by hand stays changed).
    let first = fixes.join(&ground_detail::file_names()[0]);
    let mut bytes = fs::read(&first).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(&first, &bytes).unwrap();
    steps.clear();
    write_ground_textures(fixes, &mut |s| steps.push(s.to_string())).unwrap();
    assert_eq!(steps, ["Keeping the ground textures (unchanged)"]);
    assert_eq!(fs::read(&first).unwrap(), bytes);
    // Another recipe, or a texture gone: made again.
    fs::write(fixes.join(GROUND_TEXTURE_MARK), "0000000000000000\n").unwrap();
    steps.clear();
    write_ground_textures(fixes, &mut |s| steps.push(s.to_string())).unwrap();
    assert!(steps.iter().any(|s| s.starts_with("Making")) && fs::read(&first).unwrap() != bytes, "{steps:?}");
    fs::remove_file(fixes.join(&ground_detail::file_names()[1])).unwrap();
    steps.clear();
    write_ground_textures(fixes, &mut |s| steps.push(s.to_string())).unwrap();
    assert!(steps.iter().any(|s| s.starts_with("Making")), "{steps:?}");
}

/// Which panel shader Elite takes depends on the graphics settings: one without the hook, and Cuppy never
/// shows there (a player's report, 2026-12-29).
#[test]
fn cuppy_finds_its_place_with_every_panel_shader() {
    let Some(dir) = scripts_dir() else { return };
    let ini = fs::read_to_string(dir.join("edcas.ini")).unwrap();
    for hash in HUD_PANEL_SHADERS.iter().chain(&HUD_PANEL_EXTRA) {
        let hook = format!("[ShaderOverrideEdcasCuppyAnchor{}]\nhash = {hash}\nallow_duplicate_hash = overrule\npost run = CommandListEdcasCuppyAnchor\n", &hash[..8]);
        assert!(ini.contains(&hook), "edcas.ini does not look for Cuppy's place at the panel shader {hash}");
    }
}

/// The anti-aliasing's filter runs before the frame's first HUD draw, which is a panel shader's: one that the
/// DLL or the ini does not know is shaken and smeared with the scene.
#[test]
fn the_anti_aliasing_knows_every_hud_shader() {
    let Some(dir) = scripts_dir() else { return };
    let ini = fs::read_to_string(dir.join("edcas.ini")).unwrap();
    let dll = fs::read_to_string(dir.join("3dmigoto/params-file.patch")).unwrap();
    let list = dll.split_once("static const UINT64 HUD[] = {").unwrap().1.split_once("};").unwrap().0;
    for hash in HUD_PANEL_SHADERS.iter().chain(&HUD_PANEL_EXTRA).chain(&HUD_COLOUR_SHADERS) {
        let hook = format!("[ShaderOverrideEdcasTaaHud{}]\nhash = {hash}\nallow_duplicate_hash = overrule\npre run = CommandListEdcasTaaPreHud\n", &hash[..8]);
        assert!(ini.contains(&hook), "edcas.ini does not filter before the HUD shader {hash}");
        assert!(list.contains(&format!("0x{hash}ULL")), "the DLL does not know the HUD shader {hash}");
    }
}

#[test]
fn hud_py_patches_as_the_port_does() {
    let Some(dir) = scripts_dir() else { return };
    let py = fs::read_to_string(dir.join("hud.py")).unwrap();
    assert!(py.contains(&format!("HUD_SHADER = '{HUD_SHADER}'")), "HUD_SHADER in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("HUD_COLOUR_SHADERS = ({}) + HUD_CONTACT_SHADERS", HUD_COLOUR_SHADERS[..5].iter().map(|h| format!("'{h}'")).collect::<Vec<_>>().join(", "))) && HUD_COLOUR_SHADERS[5..] == HUD_CONTACT_SHADERS, "HUD_COLOUR_SHADERS in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("HUD_CONTACT_SHADERS = ({})", HUD_CONTACT_SHADERS.map(|h| format!("'{h}'")).join(", "))) && py.contains(&format!("\nHOSTILE_RED = {HOSTILE_RED}\n")), "the radar's contacts in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("HUD_COLOUR_ROWS = ({})", HUD_COLOUR_ROWS.map(|r| r.to_string()).join(", "))) && py.contains(&format!("\nHUD_ROW = {HUD_ROW}\n")), "the HUD colour's rows in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("HUD_OWN_ROWS = ({})", HUD_OWN_ROWS.map(|r| r.to_string()).join(", "))) && py.contains(&format!("\nHUD_OWN_ROW = {HUD_OWN_ROW}\n")), "the rows of the parts' own colours in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("HUD_PANEL_SHADERS = (HUD_SHADER, '{}')", HUD_PANEL_SHADERS[1])) && HUD_PANEL_SHADERS[0] == HUD_SHADER, "HUD_PANEL_SHADERS in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("HUD_PANEL_EXTRA = ({})", HUD_PANEL_EXTRA.map(|h| format!("'{h}'")).join(", "))), "HUD_PANEL_EXTRA in shader_mods.rs and hud.py differ");
    for h in &HOLOGRAMS {
        assert!(py.contains(&format!("\n    ('{}', '{}', {}),\n", h.name, h.shader, h.row)), "HOLOGRAMS in shader_mods.rs and hud.py differ ({})", h.name);
    }
    assert_eq!(py.matches("', 54").count(), HOLOGRAMS.len(), "HOLOGRAMS in hud.py has another number of holograms");
    assert!(py.contains(&format!("\nACCENT_ROWS = ({}, {}, {})\n", ACCENT_ROWS[0], ACCENT_ROWS[1], ACCENT_ROWS[2])), "the accents' rows in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("\nMARKER = '{HUD_MARKER}'")) && py.contains(&format!("OLD_MARKER = '{OLD_HUD_MARKER}'")), "the markers in shader_mods.rs and hud.py differ");
    // The made-up shaders, and the game's own when their dumps are at hand.
    let dumps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ed-captures/shaders-cache-27235210");
    let mut shaders = vec![(0, HUD_ROW, HUD_OWN_ROW, false, false, HUD.to_string()), (0, HUD_ROW, HUD_OWN_ROW, true, false, HUD.to_string()), (0, HUD_COLOUR_ROWS[0], HUD_OWN_ROWS[0], false, false, HUD_LINES.to_string()), (0, HUD_COLOUR_ROWS[0], HUD_OWN_ROWS[0], true, false, HUD_LINES.to_string()), (0, HUD_COLOUR_ROWS[1], HUD_OWN_ROWS[1], false, true, HUD_LINES.to_string()), (0, HUD_COLOUR_ROWS[1], HUD_OWN_ROWS[1], true, true, HUD_LINES.to_string()), (HOLOGRAMS[0].row, 0, 0, false, false, HUD_LINES.to_string())];
    for fade in [false, true] {
        shaders.extend(HudWanted::COLOUR.every().iter().filter_map(|h| fs::read_to_string(dumps.join(format!("{h}-ps.txt"))).ok().map(|asm| (0, hud_colour_row(h), hud_own_row(h), fade, HUD_CONTACT_SHADERS.contains(h), asm))));
    }
    shaders.extend(HOLOGRAMS.iter().filter_map(|h| fs::read_to_string(dumps.join(format!("{}-ps.txt", h.shader))).ok().map(|asm| (h.row, 0, 0, false, false, asm))));
    assert!(py.contains(&format!("\nHUD_FADE_AFTER = {HUD_FADE_AFTER}\n")) && py.contains(&format!("\nSCREEN = {HUD_SCREEN}\n")), "the fade's row and the picture's size in shader_mods.rs and hud.py differ");
    assert!(py.contains(&format!("\nGAUGE_FADE_ROWS = ({})\n", GAUGE_FADE_ROWS.map(|r| r.to_string()).join(", "))) && py.contains(&format!("\nGAUGE_FADE_END_AFTER = {GAUGE_FADE_END_AFTER}\n")), "the rows of the gauges' fades in shader_mods.rs and hud.py differ");
    // A row says the shader is a hologram's; 0 that it is one of the HUD's, with its colour's row.
    for (row, colour_row, own_row, fade, contact, asm) in shaders {
        let script = "import sys; sys.path.insert(0, sys.argv[1]); import hud; row = int(sys.argv[2]); asm = sys.stdin.read(); sys.stdout.write(hud.hologram(asm, row) if row else hud.hud(asm, None, int(sys.argv[3]), int(sys.argv[4]), sys.argv[5] == 'fade', sys.argv[6] == 'contact'))";
        let Ok(mut child) = std::process::Command::new("python3")
            .args(["-c", script, dir.to_str().unwrap(), &row.to_string(), &colour_row.to_string(), &own_row.to_string(), if fade { "fade" } else { "plain" }, if contact { "contact" } else { "part" }])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
        else {
            return;
        };
        child.stdin.take().unwrap().write_all(asm.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "hud.py failed");
        let ours = if row > 0 { hologram(&asm, row) } else { hud_with(&asm, colour_row, own_row, fade, contact) };
        assert_eq!(ours.unwrap(), String::from_utf8_lossy(&out.stdout), "hud.py and shader_mods differ (row {row}, fade {fade}, {} lines)", asm.lines().count());
    }
}

#[test]
fn the_huds_copies_are_made_only_when_asked_and_never_over_another_mods_file() {
    let export = |dir: &Path| get_option(&read(dir, "d3dx.ini").replace("\r\n", "\n"), "Rendering", "export_shaders");
    let off = Wanted { ground: false, star_light: false, hud: HudWanted::NOTHING };
    let gauges = Wanted { hud: HudWanted::GAUGES, ..off };
    let colour = Wanted { hud: HudWanted::COLOUR, ..off };
    let holo = Wanted { hud: HudWanted::SHIP_HOLOGRAM, ..off };
    let target = Wanted { hud: HudWanted::TARGET_HOLOGRAM, ..off };
    let dir = game("hud");
    let copy_of = |hash: &str| dir.join(FIXES).join(format!("{hash}-ps.txt"));
    let copy = copy_of(HUD_SHADER);
    let unshadowed = copy_of(HUD_PANEL_SHADERS[1]);
    let glitching = copy_of(HUD_PANEL_EXTRA[0]);
    let others = HUD_COLOUR_SHADERS.map(copy_of);
    let holo_copy = copy_of(HOLOGRAMS[0].shader);
    let target_copy = copy_of(HOLOGRAMS[1].shader);

    // Off: the game is not asked for its HUD shaders, and exports at hand are not used.
    let p = install(&dir, &bundle(EDCAS_DLL), "1.0.0", off, |_| {}).unwrap();
    assert_eq!((p.hud.clone(), export(&dir).as_deref()), (Hud::Done, Some("0")));
    assert!(!installed_message(&p, off).contains("HUD"), "no line for switches that are off");
    export_hud_shader(&dir);
    assert_eq!(finish_game_shaders(&dir, off).unwrap().hud, Hud::Done);
    assert!(!copy.exists() && !others.iter().any(|o| o.exists()));
    fs::remove_dir_all(dir.join("ShaderCache")).unwrap();

    // A gauge on: the export is asked for, and the panel shader's copy made once it is there.
    let p = finish_game_shaders(&dir, gauges).unwrap();
    assert_eq!((p.hud.clone(), export(&dir).as_deref()), (Hud::NeedsExport, Some("1")));
    assert!(export_needed(&dir, gauges) && !export_needed(&dir, off) && !hud_pending(&dir, gauges.hud));
    assert!(installed_message(&p, gauges).contains("cockpit once"), "{}", installed_message(&p, gauges));
    // The game has two panel shaders and exports each when it first draws with it: the one
    // at hand is copied, and the export stays on for the other.
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    fs::write(exported_path(&dir, HUD_SHADER), HUD).unwrap();
    assert!(hud_pending(&dir, gauges.hud));
    let p = finish_game_shaders(&dir, gauges).unwrap();
    assert_eq!((p.hud, export(&dir).as_deref()), (Hud::NeedsExport, Some("1")));
    assert!(copy.exists() && !unshadowed.exists() && !hud_pending(&dir, gauges.hud));
    export_hud_shader(&dir);
    assert!(hud_pending(&dir, gauges.hud));
    let p = finish_game_shaders(&dir, gauges).unwrap();
    assert_eq!((p.hud, export(&dir).as_deref()), (Hud::Done, Some("0")));
    assert_eq!(fs::read_to_string(&copy).unwrap(), hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap());
    assert_eq!(fs::read_to_string(&unshadowed).unwrap(), hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap());
    assert!(!others.iter().any(|o| o.exists()), "the gauges need the panel shaders alone");
    // The panel's other versions are copied where the game has exported them, not waited for.
    assert!(!glitching.exists());
    fs::write(exported_path(&dir, HUD_PANEL_EXTRA[0]), HUD).unwrap();
    assert_eq!(finish_game_shaders(&dir, gauges).unwrap().hud, Hud::Done);
    assert_eq!(fs::read_to_string(&glitching).unwrap(), hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap());
    assert!(!export_needed(&dir, gauges) && !hud_pending(&dir, gauges.hud));

    // The HUD's colour on: the three other shaders' copies as well, from the exports at hand.
    assert!(hud_pending(&dir, colour.hud) && export_needed(&dir, colour));
    let p = finish_game_shaders(&dir, colour).unwrap();
    assert_eq!((p.hud, export(&dir).as_deref()), (Hud::Done, Some("0")));
    // (the radar's contacts with the rule that keeps a hostile's red)
    for (((other, row), own), hash) in others.iter().zip(HUD_COLOUR_ROWS).zip(HUD_OWN_ROWS).zip(HUD_COLOUR_SHADERS) {
        assert_eq!(fs::read_to_string(other).unwrap(), hud_with(HUD_LINES, row, own, false, HUD_CONTACT_SHADERS.contains(&hash)).unwrap());
    }
    assert_eq!((hud_own_row(HUD_PANEL_SHADERS[1]), hud_own_row(HUD_COLOUR_SHADERS[0]), hud_own_row(HUD_COLOUR_SHADERS[2])), (544, 545, 546));
    assert_eq!((hud_colour_row(HUD_PANEL_SHADERS[1]), hud_colour_row(HUD_COLOUR_SHADERS[0]), hud_colour_row(HUD_COLOUR_SHADERS[2])), (534, 542, 543));
    // Each part of the HUD is a choice of its own: the head-up lines alone need their shader alone.
    let lines_only = HudWanted { colour: [false, true, false], ..HudWanted::NOTHING };
    let radar_only = HudWanted { colour: [false, false, true], ..HudWanted::NOTHING };
    assert_eq!((lines_only.every(), radar_only.every()), (vec![HUD_COLOUR_SHADERS[0]], HUD_COLOUR_SHADERS[1..].to_vec()));

    // A hologram is a choice of its own: its shader's copy is made for it alone, from the
    // export at hand, with its own row, and it is not the HUD's colour's copy.
    assert!(!holo_copy.exists() && !target_copy.exists(), "nobody asked for a hologram yet");
    assert!(hud_pending(&dir, holo.hud) && export_needed(&dir, holo));
    let p = finish_game_shaders(&dir, holo).unwrap();
    assert_eq!((p.hud, export(&dir).as_deref()), (Hud::Done, Some("0")));
    assert_eq!(fs::read_to_string(&holo_copy).unwrap(), hologram(HUD_LINES, 540).unwrap());
    assert!(!target_copy.exists(), "the ship's hologram alone was asked for");
    assert_eq!(finish_game_shaders(&dir, target).unwrap().hud, Hud::Done);
    assert_eq!(fs::read_to_string(&target_copy).unwrap(), hologram(HUD_LINES, 541).unwrap());
    assert_eq!((HudWanted::SHIP_HOLOGRAM.shaders(), HudWanted::TARGET_HOLOGRAM.shaders()), (vec![HOLOGRAMS[0].shader], vec![HOLOGRAMS[1].shader]));
    assert_eq!((HudWanted::ALL.shaders().len(), HudWanted::ALL.every().len()), (12, 12 + HUD_PANEL_EXTRA.len()));

    // A copy of client 0.43.187 (the fuel bar alone) is EDCAS's own and is made anew.
    fs::write(&copy, format!("{OLD_HUD_MARKER}: x533\nps_5_0\nret\n")).unwrap();
    assert_eq!(hud_state(&dir, gauges.hud), Hud::Done);
    assert_eq!(finish_game_shaders(&dir, gauges).unwrap().hud, Hud::Done);
    assert_eq!(fs::read_to_string(&copy).unwrap(), hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap());

    // An export that is not the panel shader EDCAS knows is not copied.
    fs::write(exported_path(&dir, HUD_SHADER), HUD.replace("v4.xy", "v5.xy")).unwrap();
    assert!(matches!(finish_game_shaders(&dir, gauges).unwrap().hud, Hud::Failed(why) if why.contains("panel shader")));
    assert_eq!(fs::read_to_string(&copy).unwrap(), hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap());
    export_hud_shader(&dir);

    // Switched off again the copies stay (their rows are 0: Elite's colours), and Remove takes them.
    assert_eq!(finish_game_shaders(&dir, off).unwrap().hud, Hud::Done);
    assert!(copy.exists() && unshadowed.exists() && glitching.exists() && others.iter().all(|o| o.exists()) && holo_copy.exists() && target_copy.exists());
    remove(&dir).unwrap();
    assert!(!copy.exists() && !unshadowed.exists() && !glitching.exists() && !others.iter().any(|o| o.exists()) && !holo_copy.exists() && !target_copy.exists());

    // Another mod's HUD shader (EDHM's): never written over, never removed, no export asked
    // for, and EDCAS's own copies of the other HUD shaders go, so the HUD is not half turned.
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", off, |_| {}).unwrap();
    fs::write(&copy, "// EDHM's HUD shader\nps_5_0\nret\n").unwrap();
    fs::write(&others[1], hud(HUD_LINES, HUD_COLOUR_ROWS[1], HUD_OWN_ROWS[1], false).unwrap()).unwrap();
    fs::write(&unshadowed, hud(HUD, HUD_ROW, HUD_OWN_ROW, false).unwrap()).unwrap();
    export_hud_shader(&dir);
    let p = finish_game_shaders(&dir, colour).unwrap();
    assert_eq!((p.hud.clone(), export(&dir).as_deref()), (Hud::OtherMod, Some("0")));
    assert!(!unshadowed.exists(), "EDCAS's copy of the other panel shader goes with the rest");
    assert!(installed_message(&p, colour).contains("EDHM"), "{}", installed_message(&p, colour));
    assert!(!export_needed(&dir, colour) && !hud_pending(&dir, colour.hud));
    assert!(!others.iter().any(|o| o.exists()));
    remove(&dir).unwrap();
    assert_eq!(fs::read_to_string(&copy).unwrap(), "// EDHM's HUD shader\nps_5_0\nret\n");
    // And one in 3DMigoto's other form (an HLSL replacement) counts as well.
    fs::remove_file(&copy).unwrap();
    fs::write(dir.join(FIXES).join(format!("{HUD_SHADER}-ps_replace.txt")), "// hlsl").unwrap();
    assert_eq!(hud_state(&dir, gauges.hud), Hud::OtherMod);
    // The hologram's shader is not that mod's here, so its copy can be made beside it; with
    // that mod's file of the hologram's shader (EDHM has one) it is left alone as well.
    assert_eq!(finish_game_shaders(&dir, holo).unwrap().hud, Hud::Done);
    fs::write(&holo_copy, "// EDHM's hologram\nps_5_0\nret\n").unwrap();
    assert_eq!(finish_game_shaders(&dir, holo).unwrap().hud, Hud::OtherMod);
    assert_eq!(fs::read_to_string(&holo_copy).unwrap(), "// EDHM's hologram\nps_5_0\nret\n");
}

#[test]
fn star_light_takes_any_number_of_reads_and_refuses_a_shader_without_one() {
    let one_read = SUN.replacen("mad r2.xyz, r1.wwww, cb2[40].xxyz, r1.xyzx", "mov r2.xyz, r1.xyzx", 1);
    let out = star_light(&one_read, "cb2[40]").unwrap();
    assert_eq!(out.matches("cb2[40].").count(), 1, "only the tint reads it now: {out}");
    let four = SUN.replacen("endif\n", "  dp3 r2.w, r0.xyzx, cb2[40].xyzx\n  add r2.w, r2.w, cb2[40].x\nendif\n", 1);
    let out = star_light(&four, "cb2[40]").unwrap();
    assert!(out.contains("  dp3 r2.w, r0.xyzx, r3.xyzx\n  add r2.w, r2.w, r3.x\n") && out.matches("cb2[40].").count() == 1, "{out}");
    assert!(star_light(&sun_patched(), "cb2[40]").unwrap_err().contains("already reads t120"));
    assert!(star_light(SUN, "cb1[8]").unwrap_err().contains("no read of cb1[8]"));
}

/// The real shaders, when the game's exports are at hand (`ed-captures/shaders-cache-27235210`, game build 27235210,
/// git-ignored): every one patches, and the copies go to `target/star-light/` for
/// `scripts/ed-shader/renderdoc/dxbc2spv.py` to assemble and the replay to run.
#[test]
fn star_light_patches_the_games_own_shaders_when_their_dumps_are_at_hand() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dumps = [repo.join("ed-captures/shaders-cache-27235210")];
    if !dumps[0].is_dir() {
        eprintln!("skipped: {} is not here", dumps[0].display());
        return;
    }
    let out = repo.join("target/star-light");
    fs::create_dir_all(&out).unwrap();
    for (hash, source) in star_light_shaders() {
        let file = format!("{hash}-ps.txt");
        let asm = dumps.iter().map(|d| d.join(&file)).find(|p| p.is_file()).map(|p| fs::read_to_string(p).unwrap()).unwrap_or_else(|| panic!("{file}: no dump"));
        let patched = source.patch(&asm).unwrap_or_else(|e| panic!("{hash}: {e}"));
        if let SunSource::Row(row) = source {
            assert_eq!(patched.matches(&format!("{row}.")).count(), 1, "{hash}: only the tint reads {row} now");
        }
        fs::write(out.join(format!("{hash}-ps.txt")), patched).unwrap();
    }
}

#[test]
fn install_into_a_fresh_folder_waits_for_a_landing() {
    let dir = game("fresh");
    assert_eq!(status(&dir, "1.0.0"), Status::NotInstalled);
    // Textures from before the ground types are of no use any more.
    fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
    fs::write(dir.join("ShaderFixes/edcas_ground_detail.dds"), "old").unwrap();
    // Nor shaders taken out of SKY_SHADERS.
    fs::write(dir.join("ShaderFixes/edcas_ship_ref.hlsl"), "old").unwrap();
    // The landing dust redraw's shaders (removed 2026-11-03) would still run by their hash.
    for name in STALE_SHADERS {
        fs::write(dir.join("ShaderFixes").join(name), "old").unwrap();
    }
    let mut steps = Vec::new();
    let report = install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |s| steps.push(s.to_string())).unwrap();
    assert_eq!(report.ground_tint, GroundTint::NeedsLanding);
    assert!(steps.len() >= 4, "{steps:?}");

    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDCAS_DLL);
    assert!(!dir.join("d3d11.dll.official").exists(), "there was no other d3d11.dll to keep");
    assert_eq!(read(&dir, "d3dcompiler_47.dll"), "compiler v2");
    assert_eq!(read(&dir, "ShaderFixes/mouse.hlsl"), "// release shader");
    assert_eq!(read(&dir, "EDCAS-README.txt"), "readme");
    assert_eq!(read(&dir, "source/params-file.patch"), "patch");
    assert_eq!(read(&dir, "ShaderFixes/edcas.ini"), EDCAS_INI);
    for name in ground_detail::file_names() {
        assert!(dir.join("ShaderFixes").join(&name).metadata().unwrap().len() > 148, "{name}");
    }
    assert!(!dir.join("ShaderFixes/edcas_ground_detail.dds").exists());
    assert!(!dir.join("ShaderFixes/edcas_ship_ref.hlsl").exists());
    for name in STALE_SHADERS {
        assert!(!dir.join("ShaderFixes").join(name).exists(), "{name}");
    }
    assert!(steps.iter().any(|s| s.contains("lava")), "{steps:?}");
    for (name, text) in SKY_SHADERS {
        assert_eq!(read(&dir, &format!("ShaderFixes/{name}")), text);
    }
    assert_eq!(read(&dir, "ShaderFixes/edcas_version.txt"), "1.0.0\n");
    assert!(read(&dir, "ShaderFixes/edcas_params.txt").contains("x500 = 0"));

    let ini = read(&dir, "d3dx.ini");
    assert!(ini.contains("\r\n"), "the release's CRLF line ends stay");
    let ini = ini.replace("\r\n", "\n");
    assert_eq!(get_option(&ini, "System", "params_file").as_deref(), Some("ShaderFixes\\edcas_params.txt"));
    assert_eq!(get_option(&ini, "System", "params_fade").as_deref(), Some("4"));
    assert_eq!(get_option(&ini, "Hunting", "hunting").as_deref(), Some("0"));
    assert_eq!(get_option(&ini, "Rendering", "export_shaders").as_deref(), Some("1"), "the export is on until the shaders are there");
    assert_eq!(ini.matches("include = ShaderFixes\\edcas.ini").count(), 1);
    assert!(ini.contains(";analyse_frame = 1"));
    assert!(ini.contains(";reload_fixes = no_modifiers VK_F10\n;reload_config = no_modifiers VK_F10\n;wipe_user_config = ctrl alt no_shift VK_F10"), "F10 is Elite's screenshot key: {ini}");

    // Installed, ground tint to come: the exports aren't there.
    assert_eq!(status(&dir, "1.0.0"), Status::Installed { ground_tint: false, star_light: 0 });
    assert_eq!(finish_game_shaders(&dir, Wanted::ALL).unwrap().ground_tint, GroundTint::NeedsLanding);
    assert!(!ground_pending(&dir), "nothing exported yet: nothing for the upkeep to make");

    // The player lands; the exports are there. The game ran in space before: the open-space
    // sun pass is exported too, the atmosphere's shaders not yet.
    export_ground_shaders(&dir);
    assert!(ground_pending(&dir), "the upkeep at the game's close makes the ground shaders by itself (no button since 0.43.319)");
    fs::write(exported_path(&dir, SUN_SHADERS[0]), SUN).unwrap();
    let p = finish_game_shaders(&dir, Wanted::ALL).unwrap();
    assert_eq!(p.ground_tint, GroundTint::Done);
    assert!(!ground_pending(&dir));
    assert_eq!(p.star_light, StarLightShaders { made: 1, failed: vec![] });
    for h in GROUND_SHADERS {
        assert_eq!(read(&dir, &format!("ShaderFixes/{h}-ps.txt")), PATCHED);
    }
    assert_eq!(read(&dir, &format!("ShaderFixes/{}-ps.txt", SUN_SHADERS[0])), sun_patched());
    let ini = read(&dir, "d3dx.ini").replace("\r\n", "\n");
    assert_eq!(get_option(&ini, "Rendering", "export_shaders").as_deref(), Some("1"), "four star light copies are still to come");
    assert_eq!(status(&dir, "1.0.0"), Status::Installed { ground_tint: true, star_light: 1 });
    assert!(star_light_message(&p.star_light, true).contains(&format!("1 of {}", StarLightShaders::TOTAL)));
    // Over a planet with air the rest is exported (the HUD's shader was with the first cockpit
    // frame); EDCAS finishes by itself at its next start.
    export_star_light_shaders(&dir);
    export_hud_shader(&dir);
    assert!(star_light_pending(&dir));
    let p = finish_game_shaders(&dir, Wanted::ALL).unwrap();
    assert!(p.star_light.done(), "{:?}", p.star_light);
    assert!(!star_light_pending(&dir));
    let ini = read(&dir, "d3dx.ini").replace("\r\n", "\n");
    assert_eq!(get_option(&ini, "Rendering", "export_shaders").as_deref(), Some("0"));
    assert_eq!(status(&dir, "1.0.0"), Status::Installed { ground_tint: true, star_light: StarLightShaders::TOTAL });
    // A copy is made anew from its export (an older client's copy would keep the old patch).
    fs::write(dir.join(FIXES).join(format!("{}-ps.txt", SUN_SHADERS[0])), "old copy").unwrap();
    assert!(finish_game_shaders(&dir, Wanted::ALL).unwrap().star_light.done());
    assert_eq!(read(&dir, &format!("ShaderFixes/{}-ps.txt", SUN_SHADERS[0])), sun_patched());
    // The copies stay when the game's cache is cleared and the user updates.
    fs::remove_dir_all(dir.join("ShaderCache")).unwrap();
    assert_eq!(finish_game_shaders(&dir, Wanted::ALL).unwrap().ground_tint, GroundTint::Done);
    // A different client version has an update to offer.
    assert_eq!(status(&dir, "1.1.0"), Status::UpdateAvailable { installed: Some("1.0.0".into()) });
    let report = install(&dir, &bundle(EDCAS_DLL), "1.1.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(report.ground_tint, GroundTint::Done);
    assert_eq!(status(&dir, "1.1.0"), Status::Installed { ground_tint: true, star_light: StarLightShaders::TOTAL });
}

#[test]
fn install_with_the_exports_present_makes_the_tint_at_once() {
    let dir = game("exports");
    export_ground_shaders(&dir);
    let report = install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(report.ground_tint, GroundTint::Done);
    assert_eq!(status(&dir, "1.0.0"), Status::Installed { ground_tint: true, star_light: 0 });
}

#[test]
fn a_changed_ground_shader_is_reported_not_half_installed() {
    let dir = game("changed");
    export_ground_shaders(&dir);
    fs::write(exported_path(&dir, GROUND_SHADERS[2]), "ps_5_0\nret\n").unwrap();
    let report = install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    let GroundTint::Failed(why) = report.ground_tint else { panic!("{:?}", report.ground_tint) };
    assert!(why.contains(GROUND_SHADERS[2]) && why.contains("game may have changed it"), "{why}");
    assert!(!dir.join(FIXES).join(format!("{}-ps.txt", GROUND_SHADERS[0])).exists());
    assert_eq!(status(&dir, "1.0.0"), Status::Installed { ground_tint: false, star_light: 0 });
}

#[test]
fn install_keeps_other_mods_files_and_the_original_dll() {
    let dir = game("existing");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    fs::write(dir.join("d3dx.ini"), "[Hunting]\nhunting = 1\n[Include]\ninclude = EDHM\\edhm.ini\n[Custom]\nmine = 1\n").unwrap();
    fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
    fs::write(dir.join("ShaderFixes/mouse.hlsl"), "// mine").unwrap();
    fs::write(dir.join("d3dcompiler_47.dll"), b"compiler v1").unwrap();

    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), EDCAS_DLL);
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);
    assert_eq!(read(&dir, "ShaderFixes/mouse.hlsl"), "// mine", "an existing file isn't overwritten");
    assert_eq!(read(&dir, "d3dcompiler_47.dll"), "compiler v2");
    let ini = read(&dir, "d3dx.ini");
    assert!(!ini.contains("the release's d3dx.ini"), "the existing d3dx.ini is edited, not replaced");
    assert!(ini.contains("[Custom]\nmine = 1") && ini.contains("include = EDHM\\edhm.ini") && ini.contains("include = ShaderFixes\\edcas.ini"), "{ini}");

    // A second run changes nothing and doesn't mistake EDCAS's DLL for the original.
    let before: Vec<String> = ["d3dx.ini", "ShaderFixes/edcas.ini", "ShaderFixes/edcas_params.txt"].iter().map(|f| read(&dir, f)).collect();
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    let after: Vec<String> = ["d3dx.ini", "ShaderFixes/edcas.ini", "ShaderFixes/edcas_params.txt"].iter().map(|f| read(&dir, f)).collect();
    assert_eq!(before, after);
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);
    assert_eq!(read(&dir, "d3dx.ini").matches("include = ShaderFixes\\edcas.ini").count(), 1);

    // A newer EDCAS DLL replaces ours and the original stays the original.
    let newer = [EDCAS_DLL, b" v2"].concat();
    install(&dir, &bundle(&newer), "1.1.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), newer);
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);
}

#[test]
fn install_keeps_the_original_dll_switched_off_and_the_players_params() {
    let dir = game("off");
    fs::write(dir.join("d3d11.dll.off"), STOCK_DLL).unwrap();
    fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
    fs::write(dir.join("ShaderFixes/edcas_params.txt"), "x505 = 0.5\n").unwrap();
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll.official")).unwrap(), STOCK_DLL);
    assert!(!dir.join("d3d11.dll.off").exists(), "the patched DLL is the active one now");
    assert_eq!(read(&dir, "ShaderFixes/edcas_params.txt"), "x505 = 0.5\n");
}

#[test]
fn install_refuses_what_is_not_elites_folder() {
    let dir = temp("not-elite");
    let err = install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap_err();
    assert!(err.contains(GAME_EXE), "{err}");
    assert!(fs::read_dir(&dir).unwrap().next().is_none(), "nothing was written");
    assert!(install(&dir.join("nope"), &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap_err().contains("doesn't exist"));
    // A zip without the DLL, and something that is no zip.
    let dir = game("bad-zip");
    assert!(install(&dir, &Bundle { zip: b"not a zip".to_vec() }, "1.0.0", Wanted::ALL, |_| {}).unwrap_err().contains("isn't a zip"));
}

#[test]
fn a_zip_path_leading_out_of_the_folder_is_refused() {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("../evil.txt", opts).unwrap();
    zip.write_all(b"x500").unwrap();
    let err = read_zip(&zip.finish().unwrap().into_inner()).unwrap_err();
    assert!(err.contains("unsafe path"), "{err}");
}

#[test]
fn remove_takes_edcas_out_and_puts_the_original_dll_back() {
    let dir = game("remove");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    fs::write(dir.join("d3dx.ini"), "[Include]\ninclude = EDHM\\edhm.ini\n").unwrap();
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    export_ground_shaders(&dir);
    export_star_light_shaders(&dir);
    finish_game_shaders(&dir, Wanted::ALL).unwrap();
    fs::write(dir.join("ShaderFixes/edcas_params.txt"), "x505 = 0.5\n").unwrap();
    fs::write(dir.join("ShaderFixes/other-ps.txt"), "keep").unwrap();
    for name in STALE_SHADERS {
        fs::write(dir.join("ShaderFixes").join(name), "old").unwrap();
    }
    // The bytecode 3DMigoto kept of the custom shaders goes with them.
    fs::write(dir.join("ShaderFixes/edcas_clouds_final.ps_5_0.8000.cache"), "bytecode").unwrap();
    fs::write(dir.join("ShaderFixes/edcas_copy.ps_5_0.8000.cache.tmp"), "half").unwrap();

    remove(&dir).unwrap();
    assert_eq!(status(&dir, "1.0.0"), Status::NotInstalled);
    let mut left: Vec<String> = fs::read_dir(dir.join("ShaderFixes")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["edcas_params.txt", "mouse.hlsl", "other-ps.txt"]);
    let ini = read(&dir, "d3dx.ini");
    assert!(!ini.contains("edcas.ini") && ini.contains("include = EDHM\\edhm.ini"), "{ini}");
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), STOCK_DLL);
    assert!(!dir.join("d3d11.dll.official").exists());
    assert_eq!(read(&dir, "d3dcompiler_47.dll"), "compiler v2", "the rest of 3DMigoto stays");
    // Removing again is harmless.
    remove(&dir).unwrap();
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), STOCK_DLL);
}

#[test]
fn an_edcas_dll_from_before_the_kept_bytecode_is_outdated() {
    let dir = game("runtime-outdated");
    assert!(!runtime_outdated(&dir), "no dll");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    assert!(!runtime_outdated(&dir), "another 3DMigoto is not ours to update");
    fs::write(dir.join("d3d11.dll"), EDCAS_DLL).unwrap();
    assert!(runtime_outdated(&dir));
    let mut cached = EDCAS_DLL.to_vec();
    cached.extend("cache_custom_shaders".encode_utf16().flat_map(u16::to_le_bytes));
    fs::write(dir.join("d3d11.dll"), &cached).unwrap();
    // The build of 2026-11-27 keeps the bytecode, but drops EDHM's "if ... | ..." lines.
    assert!(runtime_outdated(&dir), "a dll without EDHM's operators is outdated");
    let mut operators = cached;
    operators.extend(b"EDCAS expression operators: & | ^ ~ << >> (as XXMI)");
    fs::write(dir.join("d3d11.dll"), &operators).unwrap();
    // The build of 2026-12-07 morning (0.43.340) reads EDHM's lines, but cannot shift the camera.
    assert!(runtime_outdated(&dir), "a dll without the temporal anti-aliasing's shift is outdated");
    let mut new = operators;
    new.extend(TAA_DLL_MARK);
    fs::write(dir.join("d3d11.dll"), &new).unwrap();
    // The build of 0.43.363 shifts the camera, but loses the scene's camera in a fast turn.
    assert!(runtime_outdated(&dir), "a dll without the fast turns' fix is outdated");
    new.extend(FAST_TURN_DLL_MARK);
    fs::write(dir.join("d3d11.dll"), &new).unwrap();
    // The build of 0.43.366 reads the camera from the rows of Elite's build before 27235210.
    assert!(runtime_outdated(&dir), "a dll reading the old camera rows is outdated");
    new.extend(CAMERA_ROWS_DLL_MARK);
    fs::write(dir.join("d3d11.dll"), &new).unwrap();
    // The build of 0.43.558 has a clock of 16 ms steps.
    assert!(runtime_outdated(&dir), "a dll with the coarse clock is outdated");
    new.extend(SMOOTH_CLOCK_DLL_MARK);
    fs::write(dir.join("d3d11.dll"), new).unwrap();
    assert!(!runtime_outdated(&dir));
    // The same text in the dll's source.
    let Some(dir) = scripts_dir() else { return };
    let patch = fs::read_to_string(dir.join("3dmigoto/params-file.patch")).unwrap();
    assert!(patch.contains(std::str::from_utf8(SMOOTH_CLOCK_DLL_MARK).unwrap()));
}

#[test]
fn a_dll_without_the_fast_turns_fix_is_offered_an_update_but_still_runs_the_anti_aliasing() {
    use crate::post_effects::TaaGate;
    let dir = game("taa-fast-turn");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(&taa_dll()), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert!(!runtime_outdated(&dir), "all marks: nothing offered");
    assert_eq!(taa_gate(&dir), TaaGate::Ready);
    // 0.43.363's dll: every mark but the fast turns' one.
    let old: Vec<u8> = {
        let all = taa_dll();
        let at = all.windows(FAST_TURN_DLL_MARK.len()).position(|w| w == FAST_TURN_DLL_MARK).unwrap();
        [&all[..at], &all[at + FAST_TURN_DLL_MARK.len()..]].concat()
    };
    fs::write(dir.join("d3d11.dll"), old).unwrap();
    assert!(runtime_outdated(&dir), "Update offered");
    assert_eq!(taa_gate(&dir), TaaGate::Ready, "the filter still runs");
}

#[test]
fn the_ship_kit_asks_for_the_dll_that_draws_it_and_nobody_else_is_offered_one() {
    let dir = game("ship-kit");
    assert_eq!(ship_kit_problem(&dir), Some(SHIP_KIT_WAITS), "nothing installed");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(&taa_dll()), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert!(lacks_ship_kit(&dir) && ship_kit_problem(&dir).unwrap().contains("Update"), "0.43.435's dll");
    assert!(!runtime_outdated(&dir), "without the switch no download is offered for it");
    let mut new = taa_dll();
    new.extend(SHIP_KIT_DLL_MARK);
    fs::write(dir.join("d3d11.dll"), &new).unwrap();
    assert!(lacks_ship_kit(&dir), "0.43.456's dll, which lost the kit in a jump: Update offered");
    assert_eq!(ship_kit_problem(&dir), None, "but it draws the kit");
    new.extend(SHIP_KIT_JUMP_DLL_MARK);
    fs::write(dir.join("d3d11.dll"), &new).unwrap();
    assert!(lacks_ship_kit(&dir), "0.43.566's dll, which left parts of the Mandalay's kits out: Update offered");
    new.extend(SHIP_KIT_FLAPS_DLL_MARK);
    fs::write(dir.join("d3d11.dll"), new).unwrap();
    assert!(!lacks_ship_kit(&dir));
    assert_eq!(ship_kit_problem(&dir), None);
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    assert!(!lacks_ship_kit(&dir), "another 3DMigoto is not ours to update");
    assert!(ship_kit_problem(&dir).unwrap().contains("Repair"));
    // The text in the dll's source and the row both read. Read at run time, as below.
    let Some(dir) = scripts_dir() else { return };
    let patch = fs::read_to_string(dir.join("3dmigoto/params-file.patch")).unwrap();
    assert!(patch.contains(std::str::from_utf8(SHIP_KIT_DLL_MARK).unwrap()));
    assert!(patch.contains(std::str::from_utf8(SHIP_KIT_JUMP_DLL_MARK).unwrap()));
    assert!(patch.contains(std::str::from_utf8(SHIP_KIT_FLAPS_DLL_MARK).unwrap()));
    assert!(patch.contains("G->iniParams[540].x > 0.5f"));
}

/// EDCAS's dll of this version: the params file, the kept bytecode, EDHM's operators, the camera's shift.
fn taa_dll() -> Vec<u8> {
    let mut dll = EDCAS_DLL.to_vec();
    dll.extend("cache_custom_shaders".encode_utf16().flat_map(u16::to_le_bytes));
    dll.extend(b"EDCAS expression operators: & | ^ ~ << >> (as XXMI)");
    dll.extend(TAA_DLL_MARK);
    dll.extend(FAST_TURN_DLL_MARK);
    dll.extend(CAMERA_ROWS_DLL_MARK);
    dll.extend(SMOOTH_CLOCK_DLL_MARK);
    dll
}

#[test]
fn a_dll_reading_the_camera_rows_of_the_game_build_before_does_not_run_the_anti_aliasing() {
    use crate::post_effects::TaaGate;
    let dir = game("taa-camera-rows");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(&taa_dll()), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(taa_gate(&dir), TaaGate::Ready);
    // 0.43.366's dll: every mark but the camera rows' one; its look back would come from the wrong rows.
    let old: Vec<u8> = {
        let all = taa_dll();
        let at = all.windows(CAMERA_ROWS_DLL_MARK.len()).position(|w| w == CAMERA_ROWS_DLL_MARK).unwrap();
        [&all[..at], &all[at + CAMERA_ROWS_DLL_MARK.len()..]].concat()
    };
    fs::write(dir.join("d3d11.dll"), old).unwrap();
    assert!(runtime_outdated(&dir), "Update offered");
    assert_eq!(taa_gate(&dir), TaaGate::OldDll, "the filter waits for the new dll");
}

#[test]
fn the_temporal_anti_aliasing_runs_only_with_edcas_dll_that_shifts_the_camera() {
    use crate::post_effects::TaaGate;
    let dir = game("taa-gate");
    assert_eq!(taa_gate(&dir), TaaGate::NotInstalled, "no mods in the folder");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(&taa_dll()), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(taa_gate(&dir), TaaGate::Ready);
    // An older EDCAS dll: without the shift a temporal filter only blurs.
    fs::write(dir.join("d3d11.dll"), EDCAS_DLL).unwrap();
    assert_eq!(taa_gate(&dir), TaaGate::OldDll);
    // EDHM's installer put its own 3DMigoto back (no params file: the client's values never arrive).
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    assert_eq!(taa_gate(&dir), TaaGate::OtherDll);
    fs::remove_file(dir.join("d3d11.dll")).unwrap();
    assert_eq!(taa_gate(&dir), TaaGate::OtherDll, "no dll at all: nothing shifts");
}

#[test]
fn ed_ups_own_temporal_anti_aliasing_makes_edcas_stand_back() {
    use crate::post_effects::TaaGate;
    let dir = game("taa-edup");
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    install(&dir, &bundle(&taa_dll()), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    fs::rename(dir.join("d3d11.dll"), dir.join("d3d11_edcas.dll")).unwrap();
    fs::write(dir.join("d3d11.dll"), edup_dll()).unwrap();
    fs::write(dir.join("edvr-flat.ini"), "[fix]\r\ntemporal_aa = off\r\n[advanced]\r\nreal_dll = d3d11_edcas.dll\r\n").unwrap();
    assert_eq!(taa_gate(&dir), TaaGate::Ready, "ED-UP chains to EDCAS's dll, its own filter off");
    for on in ["fsr", "fsr4", "on", "dittosr", "taa"] {
        fs::write(dir.join("edvr-flat.ini"), format!("[fix]\r\ntemporal_aa = {on}\r\n[advanced]\r\nreal_dll = d3d11_edcas.dll\r\n")).unwrap();
        assert_eq!(taa_gate(&dir), TaaGate::EdupTaa, "{on}");
    }
    assert!(edup_temporal_aa_in("fix.temporal_aa = fsr ; from the menu\n"), "the one-line form");
    assert!(!edup_temporal_aa_in("fix.temporal_aa = Off\n"));
    assert!(!edup_temporal_aa_in("[general]\nmode = flat\n"), "no key: ED-UP's own default is off");
    assert!(!edup_temporal_aa_in("[other]\ntemporal_aa = on\n"), "only ED-UP's [fix]");
    // Without ED-UP in the slot its old files say nothing.
    fs::remove_file(dir.join("d3d11.dll")).unwrap();
    fs::rename(dir.join("d3d11_edcas.dll"), dir.join("d3d11.dll")).unwrap();
    assert_eq!(taa_gate(&dir), TaaGate::Ready);
}

#[test]
fn elite_in_vr_is_read_from_its_graphics_options() {
    // Elite's own Options/Graphics/Settings.xml (a player's diagnostics of 2026-12-02, flat).
    let flat = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\r\n<GraphicsOptions>\r\n\t<Version>1</Version>\r\n\t<PresetName>Custom</PresetName>\r\n\t<StereoscopicMode>0</StereoscopicMode>\r\n\t<IPDAmount>0.001000</IPDAmount>\r\n</GraphicsOptions>\r\n";
    assert!(!stereoscopic(flat));
    assert!(stereoscopic(&flat.replace("<StereoscopicMode>0<", "<StereoscopicMode>3<")));
    assert!(!stereoscopic("<GraphicsOptions></GraphicsOptions>"), "no key: flat");
}

#[test]
fn the_dll_patch_shifts_nothing_while_its_switch_is_off() {
    // Read at run time: the client's source release ships no scripts/ (see scripts_dir).
    let Some(dir) = scripts_dir() else { return };
    let patch = fs::read_to_string(dir.join("3dmigoto/params-file.patch")).unwrap();
    let patch = patch.as_str();
    let mark = std::str::from_utf8(TAA_DLL_MARK).unwrap();
    assert!(patch.contains(&format!("+static const char edcas_taa_marker[] = \"{mark} (IniParams x685, 690 to 699)\";")));
    assert!(patch.contains("+\treturn G->iniParams.size() > 699 && G->iniParams[685].x > 0 && !edcasLayoutBad;"), "the switch is x685, and off with a cb1 of another layout");
    // Every way into the shift and the filter's moment asks the switch first.
    for hook in [
        "+\tif (EdcasTaaOn()) {\n+\t\tedcasTaaWasOn = true;",
        "+\tbool on = EdcasTaaOn();\n+\tif (!on && !mJitterApplied)\n+\t\treturn;",
        "+\t if (!EdcasTaaOn()) {\n+\t\t mJitterNumViewports = 0;",
        "+\tbool on = EdcasTaaOn();\n+\tif (!on) {",
    ] {
        assert!(patch.contains(hook), "{hook}");
    }
    assert!(patch.contains("+\tbool want = on && j.x != 0"), "no shift with the switch off");
    // The trial build's test bench stays out of the released dll.
    for bench in ["EdcasRecord", "edcas_rec", "edcasAcc", "EDCAS filter:", "x688", "moment missed"] {
        assert!(!patch.contains(bench), "{bench} is the trial build's");
    }
}

#[test]
fn the_dll_patch_logs_the_text_the_client_looks_for() {
    // Read at run time: the client's source release ships no scripts/ (see scripts_dir).
    let Some(dir) = scripts_dir() else { return };
    let patch = fs::read_to_string(dir.join("3dmigoto/params-file.patch")).unwrap();
    let patch = patch.as_str();
    assert!(patch.contains("+static const char edcas_bitwise_operators[] = \"EDCAS expression operators: & | ^ ~ << >> (as XXMI)\";"));
    assert!(knows_edhm_operators(b"..EDCAS expression operators: & | ^ ~ << >> (as XXMI).."));
}

#[test]
fn every_hash_edhm_hooks_too_allows_the_duplicate() {
    // The [ShaderOverride] hashes of EDHM's d3dx.ini (v22.02 and v22.04) that edcas.ini hooks
    // as well. 3DMigoto runs both sections either way, but a pair without allow_duplicate_hash
    // is logged as a mod conflict at every config load: a beep at the game's start and on
    // EDHM's F11 (a player's report, 2026-12-07).
    // eba3769e6d3f45e3 (the maps' tonemap) and d1acf9cb9a382c30 (a HUD shader) since the temporal
    // anti-aliasing's sections (2026-12-07; EDHM's d3dx.ini of a player's diagnostics of 2026-12-02).
    const EDHM_ALSO: [&str; 6] = ["100375782ec8164b", "20e0f44142f16cb3", "6cb8a82f6d4ba4b8", "c99fe0e26fb7d976", "eba3769e6d3f45e3", "d1acf9cb9a382c30"];
    for hash in EDHM_ALSO {
        let sections: Vec<&str> = EDCAS_INI.split("\n[").filter(|s| s.lines().any(|l| l.trim() == format!("hash = {hash}"))).collect();
        assert!(!sections.is_empty(), "{hash} is no longer hooked: drop it here");
        for section in sections {
            assert!(section.lines().any(|l| l.trim() == "allow_duplicate_hash = overrule"), "[{}] lacks allow_duplicate_hash", section.lines().next().unwrap_or(""));
        }
    }
}

#[test]
fn the_kept_bytecode_is_switched_on_and_only_a_retired_shaders_is_deleted() {
    let dir = game("shader-cache");
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(get_option(&read(&dir, "d3dx.ini").replace("\r\n", "\n"), "Rendering", "cache_custom_shaders").as_deref(), Some("1"));
    // What the game leaves after a start: one cache per custom shader.
    let fixes = dir.join("ShaderFixes");
    fs::write(fixes.join("edcas_clouds_final.ps_5_0.8000.cache"), "kept").unwrap();
    fs::write(fixes.join("edcas_sky_vs.vs_5_0.8000.cache"), "kept").unwrap();
    fs::write(fixes.join("edcas_landing_probe.ps_5_0.8000.cache"), "of a shader EDCAS no longer ships").unwrap();
    fs::write(fixes.join("other_mod.ps_5_0.8000.cache"), "not ours").unwrap();
    // An update: the caches of today's shaders stay (3DMigoto compiles anew by itself when
    // a text changed), so a new client version doesn't cost a 50 s game start.
    install(&dir, &bundle(EDCAS_DLL), "1.0.1", Wanted::ALL, |_| {}).unwrap();
    assert!(fixes.join("edcas_clouds_final.ps_5_0.8000.cache").is_file());
    assert!(fixes.join("edcas_sky_vs.vs_5_0.8000.cache").is_file());
    assert!(!fixes.join("edcas_landing_probe.ps_5_0.8000.cache").exists());
    assert!(fixes.join("other_mod.ps_5_0.8000.cache").is_file());
    assert_eq!(cached_shader("edcas_clouds_final.ps_5_0.8000.cache").as_deref(), Some("edcas_clouds_final.hlsl"));
    assert_eq!(cached_shader("edcas_clouds_final.hlsl"), None);
}

#[test]
fn remove_without_an_original_deletes_edcas_dll_and_switches_the_export_off() {
    let dir = game("remove-fresh");
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    assert_eq!(get_option(&read(&dir, "d3dx.ini").replace("\r\n", "\n"), "Rendering", "export_shaders").as_deref(), Some("1"));
    remove(&dir).unwrap();
    assert!(!dir.join("d3d11.dll").exists());
    assert_eq!(get_option(&read(&dir, "d3dx.ini").replace("\r\n", "\n"), "Rendering", "export_shaders").as_deref(), Some("0"));
    // A d3d11.dll the player put there since isn't ours to delete.
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", Wanted::ALL, |_| {}).unwrap();
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    let msg = remove(&dir).unwrap();
    assert!(msg.contains("stays"), "{msg}");
    assert_eq!(fs::read(dir.join("d3d11.dll")).unwrap(), STOCK_DLL);
}

/// What EDCAS's 3DMigoto writes of the watched shaders (LiveShaders.cpp): `states` for some, the rest not made.
fn write_live_report(dir: &Path, states: &[(&str, &str)]) {
    let mut text = String::from("; EDCAS live shaders: loaded while the game runs (this game start; watched, made, loaded, replaced or failed)\n");
    for hash in STAR_VS.iter().chain(&SKY_LENS_PS) {
        text.push_str(&format!("{hash} = {}\n", states.iter().find(|(h, _)| h == hash).map_or("watched", |(_, s)| s)));
    }
    fs::write(dir.join(FIXES).join(LIVE_REPORT), text).unwrap();
}

/// A DLL of EDCAS's that brings shaders into the running game.
fn live_dll() -> Vec<u8> {
    [EDCAS_DLL, LIVE_SHADERS_DLL_MARK].concat()
}

#[test]
fn a_first_black_hole_gets_its_lens_while_the_game_runs() {
    use crate::black_hole::LensCopy;
    let option = |dir: &Path, key: &str| get_option(&read(dir, "d3dx.ini").replace("\r\n", "\n"), "Rendering", key);
    let nothing = Wanted { ground: false, star_light: false, hud: HudWanted::NOTHING };
    let dir = game("star-lens-live");
    install(&dir, &bundle(&live_dll()), "1.0.0", nothing, |_| {}).unwrap();
    assert_eq!(option(&dir, "live_shaders").unwrap(), "ab7e8fbee0fdb6d1, 2800a1f8462cc4ed, 0f9066188fcc9197, aa79b1b7c92b01ac, 9a46ec18c031f1de");
    // Elsewhere: nothing on, nothing to load.
    write_live_report(&dir, &[]);
    assert_eq!(black_hole_lens(&dir, false), LensSwitch::default());
    // At a black hole, the game has not drawn its stars yet: off, and the export of every shader stays off.
    assert_eq!(black_hole_lens(&dir, true), LensSwitch::default());
    assert_eq!(lens_copy(&dir), LensCopy::Waiting);
    assert_eq!(option(&dir, "export_shaders").as_deref(), Some("0"));
    assert!(!export_needed(&dir, nothing));
    // The game makes the star shader: the copy is made at once and the DLL asked to load it, the lens still off.
    let hash = STAR_VS[2];
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    fs::write(dir.join("ShaderCache").join(format!("{hash}-vs.txt")), STAR_VS3_SAMPLE).unwrap();
    write_live_report(&dir, &[(hash, "made")]);
    assert_eq!(lens_copy(&dir), LensCopy::Loading);
    let now = black_hole_lens(&dir, true);
    assert_eq!((now.on, now.load.assignments()), (false, vec![("load_shaders", hash.to_string())]));
    assert_eq!(read(&dir, &format!("{FIXES}/{hash}-vs.txt")), star_lens(STAR_VS3_SAMPLE).unwrap());
    assert!(!dir.join(FIXES).join(format!("{hash}-vs.txt.tmp")).exists());
    assert_eq!(black_hole_lens(&dir, true), now, "until the DLL says so");
    // Loaded, and the sky shader seen: the lens is on, and the line stays.
    write_live_report(&dir, &[(hash, "loaded"), (SKY_LENS_PS[1], "made")]);
    assert_eq!(black_hole_lens(&dir, true), LensSwitch { on: true, load: now.load });
    assert_eq!(lens_copy(&dir), LensCopy::Ready);
    assert!(read(&dir, &format!("{FIXES}/{SKY_LENS_FILE}")).starts_with("made: 9a46ec18c031f1de"), "kept for later sessions");
    // Away from the hole Elite's own lens; back there nothing is asked for again.
    assert!(!black_hole_lens(&dir, false).on);
    // The next game start: the copy is there before the shader is made.
    write_live_report(&dir, &[]);
    assert_eq!(black_hole_lens(&dir, true), LensSwitch { on: true, load: LoadStars::NONE });
    write_live_report(&dir, &[(hash, "replaced")]);
    assert_eq!(black_hole_lens(&dir, true), LensSwitch { on: true, load: LoadStars::NONE });
    // The game does not take it: off, and said with the reason.
    write_live_report(&dir, &[(hash, "failed: it does not assemble: line 7")]);
    assert!(!black_hole_lens(&dir, true).on);
    assert_eq!(lens_copy(&dir), LensCopy::Failed);
    assert_eq!(star_lens_failure(&dir), format!("{hash}: it does not assemble: line 7"));
    // Removed: the report and the list go.
    remove(&dir).unwrap();
    assert!(!dir.join(FIXES).join(LIVE_REPORT).exists());
    assert_eq!(option(&dir, "live_shaders"), None);
    black_hole_lens(&dir, false);
    assert!(EDCAS_INI.contains(&format!("[ShaderOverrideEdcasBlackHole]\nhash = {}\n", SKY_LENS_PS[0])), "the sky's hash edcas.ini replaces");
    assert!(EDCAS_INI.contains(&format!("[ShaderOverrideEdcasBlackHole3]\nhash = {}\n", SKY_LENS_PS[1])), "and its form for three lenses");
}

#[test]
fn a_star_shader_edcas_does_not_know_is_said_once_and_leaves_the_games_own() {
    let nothing = Wanted { ground: false, star_light: false, hud: HudWanted::NOTHING };
    let dir = game("star-lens-unknown");
    install(&dir, &bundle(&live_dll()), "1.0.0", nothing, |_| {}).unwrap();
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    fs::write(dir.join("ShaderCache").join(format!("{}-vs.txt", STAR_VS[0])), "vs_5_0\ndcl_temps 4\nret\n").unwrap();
    write_live_report(&dir, &[(STAR_VS[0], "made")]);
    for _ in 0..2 {
        assert_eq!(black_hole_lens(&dir, true), LensSwitch::default());
        assert_eq!(lens_copy(&dir), crate::black_hole::LensCopy::Failed);
    }
    assert!(star_lens_failure(&dir).contains("not the star vertex shader"));
    black_hole_lens(&dir, false);
}

#[test]
fn an_older_dll_takes_one_update_for_the_black_holes_and_only_who_needs_it_is_offered_one() {
    use crate::black_hole::LensCopy;
    let nothing = Wanted { ground: false, star_light: false, hud: HudWanted::NOTHING };
    let dir = game("star-lens-old-dll");
    install(&dir, &bundle(EDCAS_DLL), "1.0.0", nothing, |_| {}).unwrap();
    assert!(lacks_live_shaders(&dir) && !brings_in_shaders(&dir));
    assert!(!black_hole_lens(&dir, true).on);
    assert_eq!(lens_copy(&dir), LensCopy::OldDll);
    // Who has the copy and has seen the sky shader keeps the lens as before and is offered nothing.
    fs::create_dir_all(dir.join("ShaderCache")).unwrap();
    fs::write(dir.join("ShaderCache").join(format!("{}-vs.txt", STAR_VS[0])), STAR_VS_SAMPLE).unwrap();
    fs::write(dir.join("ShaderCache").join(format!("{}-ps.txt", SKY_LENS_PS[0])), "ps_5_0\n").unwrap();
    assert!(star_lens_pending(&dir));
    assert_eq!(finish_game_shaders(&dir, nothing).unwrap().star_lens, StarLens::Done);
    assert!(black_hole_lens(&dir, true).on);
    assert_eq!(lens_copy(&dir), LensCopy::Ready);
    assert!(!lacks_live_shaders(&dir));
    black_hole_lens(&dir, false);
    // The new DLL, and another program's, which is not EDCAS's to update.
    fs::remove_file(dir.join(FIXES).join(format!("{}-vs.txt", STAR_VS[0]))).unwrap();
    assert!(lacks_live_shaders(&dir));
    fs::write(dir.join("d3d11.dll"), live_dll()).unwrap();
    assert!(!lacks_live_shaders(&dir) && brings_in_shaders(&dir));
    fs::write(dir.join("d3d11.dll"), STOCK_DLL).unwrap();
    assert!(!lacks_live_shaders(&dir));
    // The mark and the report's name are the DLL's, the list is install.py's. Read at run time, as below.
    let Some(scripts) = scripts_dir() else { return };
    let patch = fs::read_to_string(scripts.join("3dmigoto/params-file.patch")).unwrap();
    assert!(patch.contains(std::str::from_utf8(LIVE_SHADERS_DLL_MARK).unwrap()) && patch.contains(&format!("L\"{LIVE_REPORT}\"")));
    // The same for the DLL's word on whether Cuppy is on the screen, whose file edcas.ini names.
    assert!(patch.contains(std::str::from_utf8(REPORT_FILE_DLL_MARK).unwrap()) && patch.contains("L\"report_file\""));
    assert!(EDCAS_INI.contains(&format!("report_file = {}\n", crate::cuppy::sight::SEEN_FILE.replace('/', "\\"))));
    assert!(fs::read_to_string(scripts.join("install.py")).unwrap().contains(&format!("LIVE_SHADERS = '{}'", live_shaders())));
}

/// 3DMigoto runs a section's lines in their order, and binding a render target drops every pixel bound for writing
/// (OMSetRenderTargets): bound before them, "Cuppy is on the screen" was never written (2026-12-23).
#[test]
fn a_pixel_to_write_is_bound_after_the_render_targets() {
    let mut found = 0;
    for section in EDCAS_INI.split("\n[") {
        let keys: Vec<&str> = section.lines().filter_map(|l| l.split_once('=')).map(|(key, _)| key.trim()).collect();
        let target = |k: &&str| matches!(k.as_bytes(), [b'o', b'0'..=b'9' | b'D']);
        if let Some(first) = keys.iter().position(|k| k.starts_with("ps-u")) {
            found += 1;
            assert!(!keys[first..].iter().any(target), "[{}", section.lines().next().unwrap_or_default());
        }
    }
    assert!(found >= 2, "{found}");
}

#[test]
fn a_game_that_never_makes_the_black_hole_sky_shader_is_found_out() {
    // Report of 2026-12-02: the star copy was there, the game arrived at a black hole with 3DMigoto's log on and
    // created no aa79b1b7c92b01ac, so EDCAS's override never ran and nothing said so.
    let nothing = Wanted { ground: false, star_light: false, hud: HudWanted::NOTHING };
    let dir = game("sky-lens-check");
    install(&dir, &bundle(&live_dll()), "1.0.0", nothing, |_| {}).unwrap();
    fs::write(dir.join(FIXES).join(format!("{}-vs.txt", STAR_VS[0])), star_lens(STAR_VS_SAMPLE).unwrap()).unwrap();
    // At a hole, the copy there, nothing made yet: the lens is on, no word on the sky however long it takes.
    write_live_report(&dir, &[]);
    assert!(black_hole_lens(&dir, true).on);
    judge_sky_lens(&dir, &live_report(&dir), SKY_LENS_PATIENCE);
    assert_eq!(lens_copy(&dir), crate::black_hole::LensCopy::Unconfirmed);
    // The game draws the hole's stars, but makes no sky shader: found out after a while, not at once.
    write_live_report(&dir, &[(STAR_VS[0], "replaced")]);
    black_hole_lens(&dir, true);
    assert_eq!(sky_lens(&dir), SkyLens::Unknown);
    judge_sky_lens(&dir, &live_report(&dir), SKY_LENS_PATIENCE);
    assert_eq!(sky_lens(&dir), SkyLens::NotMade);
    assert_eq!(lens_copy(&dir), crate::black_hole::LensCopy::SkyNotMade);
    // Should the game make it after all (a game update), that overrules the old word.
    write_live_report(&dir, &[(STAR_VS[0], "replaced"), (SKY_LENS_PS[0], "made")]);
    black_hole_lens(&dir, true);
    assert_eq!(sky_lens(&dir), SkyLens::Made);
    assert!(read(&dir, &format!("{FIXES}/{SKY_LENS_FILE}")).starts_with("made: "));
    black_hole_lens(&dir, false);
}

#[test]
fn the_export_is_on_only_while_something_switched_on_needs_a_game_shader() {
    let export = |dir: &Path| get_option(&read(dir, "d3dx.ini").replace("\r\n", "\n"), "Rendering", "export_shaders");
    let nothing = Wanted { ground: false, star_light: false, hud: HudWanted::NOTHING };
    let dir = game("export-wanted");
    // Every effect that needs a game shader is off: the game is never asked to export.
    let p = install(&dir, &bundle(EDCAS_DLL), "1.0.0", nothing, |_| {}).unwrap();
    assert_eq!(p.ground_tint, GroundTint::NeedsLanding);
    assert_eq!(export(&dir).as_deref(), Some("0"), "nothing wanted");
    assert!(installed_message(&p, nothing).contains("not asked"), "{}", installed_message(&p, nothing));
    assert!(!export_needed(&dir, nothing));
    // The star light alone, then the ground alone: on for each while its copies are missing.
    let star = Wanted { ground: false, star_light: true, hud: HudWanted::NOTHING };
    let ground = Wanted { ground: true, star_light: false, hud: HudWanted::NOTHING };
    assert!(export_needed(&dir, star) && export_needed(&dir, ground));
    assert!(set_export(&dir, true).unwrap(), "changed");
    assert!(!set_export(&dir, true).unwrap(), "left alone when it says so already");
    assert_eq!(export(&dir).as_deref(), Some("1"));
    // The ground's exports arrive: the ground needs no more, the star light still does.
    export_ground_shaders(&dir);
    assert_eq!(finish_game_shaders(&dir, ground).unwrap().ground_tint, GroundTint::Done);
    assert_eq!(export(&dir).as_deref(), Some("0"), "the ground is done and the star light is off");
    assert!(!export_needed(&dir, ground) && export_needed(&dir, star));
    assert_eq!(finish_game_shaders(&dir, star).unwrap().star_light.made, 0);
    assert_eq!(export(&dir).as_deref(), Some("1"), "the star light switched on: its copies are missing");
    // All there: off for good, whatever is switched on.
    export_star_light_shaders(&dir);
    export_hud_shader(&dir);
    assert!(finish_game_shaders(&dir, Wanted::ALL).unwrap().star_light.done());
    assert_eq!(export(&dir).as_deref(), Some("0"));
    assert!(!export_needed(&dir, Wanted::ALL));
    // What the settings ask for: the dust needs the ground shaders too (its terrain mask). The
    // defaults themselves, not `Settings::default()`: that loads this machine's settings file,
    // where a HUD switch left on made `nothing` fail (2026-11-18).
    let mut g = crate::settings::game_graphics::GameGraphicsSettings::default();
    (g.ground_tint, g.ground_detail, g.planet_dust, g.star_light, g.analysis_air) = (false, false, false, false, false);
    assert_eq!(Wanted::of(&g), nothing);
    g.planet_dust = true;
    assert_eq!(Wanted::of(&g), ground);
    (g.planet_dust, g.star_light) = (false, true);
    assert_eq!(Wanted::of(&g), star);
    // The air in analysis mode is in the star light's copy of the sky pass.
    (g.star_light, g.analysis_air) = (false, true);
    assert_eq!(Wanted::of(&g), star);
    assert!(star_light_message(&StarLightShaders { made: 3, failed: vec![] }, false).contains("are off"));
}

#[test]
fn an_install_by_install_py_shows_as_an_update() {
    let dir = game("legacy");
    fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
    fs::write(dir.join("ShaderFixes/edcas.ini"), "old").unwrap();
    assert_eq!(status(&dir, "1.0.0"), Status::UpdateAvailable { installed: None });
    fs::write(dir.join("ShaderFixes/edcas_version.txt"), "\n").unwrap();
    assert_eq!(status(&dir, "1.0.0"), Status::UpdateAvailable { installed: None });
}

#[test]
fn the_patched_dll_is_told_from_the_release() {
    assert!(is_edcas_dll(EDCAS_DLL));
    assert!(!is_edloader_dll(EDCAS_DLL));
    assert!(is_edloader_dll(EDLOADER_DLL));
    assert!(!is_edcas_dll(EDLOADER_DLL));
    assert!(!is_edcas_dll(STOCK_DLL));
    assert!(!is_edcas_dll(b""));
}
