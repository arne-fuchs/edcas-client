use super::*;

/// The defaults, not what the developer's own settings file holds.
fn test_settings() -> Settings {
    Settings { game_graphics: Default::default(), ..Settings::default() }
}

/// The tint for the body the commander is at, given the settings.
fn wanted(settings: &Settings, journal: &JournalData) -> Tint {
    tint_at(&settings.game_graphics, GroundTint::body_here(journal))
}

/// A game folder with the mod installed.
fn game_folder(name: &str) -> PathBuf {
    let game = std::env::temp_dir().join(format!("edcas-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    std::fs::create_dir_all(game.join("ShaderFixes")).unwrap();
    std::fs::write(game.join(INSTALLED_MARK), "").unwrap();
    game
}

/// The writer's tick in calm weather: what a test sees must not hang on the day it runs.
fn tick(feed: &Feed, updater: &mut Updater) {
    super::tick(feed, updater, |_| Weather::CALM);
}

/// A journal's worth of place for the writer thread's feed.
fn put_place(feed: &Feed, journal: &JournalData) {
    *feed.place().lock().unwrap() = Place::of(journal);
}

fn cold_n2() -> BodyScan {
    use crate::journal_reader::{AtmosphereGas, ExoScan};
    BodyScan {
        body_name: "Cold N2".to_string(),
        planet_class: "Icy body".to_string(),
        surface_temperature: 70.0,
        exo: Some(ExoScan {
            atmosphere_type: "Nitrogen".to_string(),
            surface_pressure: 3000.0,
            composition: vec![AtmosphereGas { name: "Nitrogen".to_string(), percent: 100.0 }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// What the file holds for a value, e.g. `value(&text, "x503")` = 0.173.
/// Hegoea XL-K c22-8 6 e: pure CO2, 804.6 Pa, 156.03 K, radius 564697 m; the world the
/// clouds and the fog were tuned on.
fn six_e() -> BodyScan {
    use crate::journal_reader::{AtmosphereGas, ExoScan};
    BodyScan {
        body_name: "6 e".to_string(),
        surface_temperature: 156.03,
        surface_gravity: 0.643_268,
        radius: 564_697.0,
        exo: Some(ExoScan {
            atmosphere_type: "CarbonDioxideRich".to_string(),
            surface_pressure: 804.6,
            composition: vec![AtmosphereGas { name: "CarbonDioxide".to_string(), percent: 100.0 }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn value(text: &str, name: &str) -> f32 {
    let prefix = format!("{name} = ");
    text.lines().find_map(|l| l.strip_prefix(&prefix)).unwrap_or_else(|| panic!("no {name} in {text}")).trim().parse().unwrap()
}

#[test]
fn the_black_holes_switch_leaves_elites_own() {
    let hole = BodyScan { body_id: 1, body_name: "Sagittarius A*".into(), star_type: "SupermassiveBlackHole".into(), ..Default::default() };
    let bodies = vec![hole.clone()];
    let lists: [&[BodyScan]; 1] = [&bodies];
    let on = look_at(&GameGraphicsSettings::default(), Some(&hole), Some(&hole), &lists, None, &Weather::CALM).disc;
    assert!(on.hole && on.kind == black_hole::Kind::Supermassive, "{on:?}");
    let off = GameGraphicsSettings { black_holes: false, ..GameGraphicsSettings::default() };
    assert_eq!(look_at(&off, Some(&hole), Some(&hole), &lists, None, &Weather::CALM).disc, black_hole::Disc::NONE);
}

#[test]
fn the_star_light_follows_the_body_the_game_says_is_near_not_the_target() {
    let star = |id: i32, name: &str, t: &str, k: f32, r: f32, d: f32| BodyScan {
        body_id: id,
        body_name: name.into(),
        star_type: t.into(),
        surface_temperature: k,
        radius: r * 695_700_000.0,
        distance_from_arrival_ls: d,
        ..Default::default()
    };
    let white = star(1, "X A", "A", 8500.0, 1.8, 0.0);
    let red = star(2, "X B", "M", 3000.0, 0.3, 4000.0);
    let bodies = vec![white, red.clone()];
    let lists: [&[BodyScan]; 1] = [&bodies];
    let g = GameGraphicsSettings::default();
    // The red star marked from beside the white one: the light stays the white's.
    let targeted = look_at(&g, Some(&red), None, &lists, None, &Weather::CALM).star;
    assert!(targeted.colour[2] > 1.0 && targeted.colour[0] < 1.0, "{targeted:?}");
    // Close to the red star (the game names it), its light.
    let near = look_at(&g, Some(&red), Some(&red), &lists, None, &Weather::CALM).star;
    assert!(near.colour[0] > 1.4 && near.colour[2] < 0.5, "{near:?}");
    // In witch space the colour of the star jumped to with the rainbow on it, unless that is off;
    // switched off altogether: nothing.
    let jumping = look_at(&g, Some(&red), Some(&red), &lists, Some("A"), &Weather::CALM).star;
    assert!(jumping.rainbow && jumping.colour[2] > 1.0 && jumping.colour[0] < 1.0, "{jumping:?}");
    let plain = GameGraphicsSettings { star_light_rainbow: false, ..GameGraphicsSettings::default() };
    assert_eq!(look_at(&plain, Some(&red), Some(&red), &lists, Some("A"), &Weather::CALM).star, StarLight { rainbow: false, ..jumping });
    let off = GameGraphicsSettings { star_light: false, ..GameGraphicsSettings::default() };
    assert_eq!(look_at(&off, Some(&red), Some(&red), &lists, None, &Weather::CALM).star, StarLight::NONE);
    assert_eq!(look_at(&off, Some(&red), Some(&red), &lists, Some("A"), &Weather::CALM).star, StarLight::NONE);
}

#[test]
fn the_dust_dials_scale_the_layer_and_its_steady_part() {
    let body = six_e();
    let mut g = GameGraphicsSettings::default();
    let usual = dust_at(&g, Some(&body), &Weather::CALM);
    assert!(usual.strength > 0.0 && usual.layer_m > 2.0 && usual.steady > 0.0, "{usual:?}");
    (g.planet_dust_height, g.planet_dust_steady) = (200, 50);
    let set = dust_at(&g, Some(&body), &Weather::CALM);
    assert!((set.layer_m - 2.0 * usual.layer_m).abs() < 1e-3 && (set.steady - 0.5 * usual.steady).abs() < 1e-6, "{set:?}");
    // Nothing else moves, and a height of 0 % is still a height the shader takes as written.
    assert_eq!(Dust { layer_m: usual.layer_m, steady: usual.steady, ..set }, usual);
    g.planet_dust_height = 0;
    assert_eq!(dust_at(&g, Some(&body), &Weather::CALM).layer_m, planet_dust::LOWEST_LAYER_M);
}

#[test]
fn the_dust_reach_setting_is_x19_in_metres_within_its_range() {
    let mut g = GameGraphicsSettings::default();
    assert_eq!(dust_at(&g, None, &Weather::CALM).reach_m, 15_000.0);
    g.planet_dust_reach_km = 5;
    assert_eq!(dust_at(&g, None, &Weather::CALM).reach_m, 5_000.0);
    g.planet_dust_reach_km = 99;
    assert_eq!(dust_at(&g, None, &Weather::CALM).reach_m, 30_000.0);
}

#[test]
fn ice_and_metal_tint_and_rock_keeps_the_game_colours() {
    let rock = tint(Makeup { ice: 0.0, rock: 1.0, metal: 0.0 }, 0.7);
    assert_eq!(rock, Tint::NONE);

    let ice = tint(Makeup { ice: 1.0, rock: 0.0, metal: 0.0 }, 0.7);
    assert_eq!(ice, Tint { strength: 0.7, colour: ICE });

    // Hegoea RG-Y b42-1 1: 42 % ice, 39 % rock, 19 % metal.
    let mixed = tint(Makeup { ice: 0.422761, rock: 0.38636, metal: 0.190878 }, 1.0);
    assert!((mixed.strength - 0.613639).abs() < 1e-5);
    assert!(mixed.colour[2] > mixed.colour[0], "leans icy blue: {:?}", mixed.colour);
}

#[test]
fn unscanned_bodies_fall_back_on_their_class() {
    let body = |class: &str| BodyScan { planet_class: class.to_string(), ..Default::default() };
    assert_eq!(makeup(&body("Icy body")).map(|m| m.ice), Some(0.85));
    assert_eq!(makeup(&body("Metal rich body")).map(|m| m.metal), Some(0.70));
    assert_eq!(makeup(&body("Sudarsky class I gas giant")), None);
}

#[test]
fn the_params_file_names_strength_then_colour() {
    let t = Tint { strength: 0.5, colour: [1.1, 1.3, 1.6] };
    let text = params_text("", &Look { tint: t, ..Look::NONE });
    assert!(text.contains("x500 = 0.500\ny500 = 1.100\nz500 = 1.300\nw500 = 1.600\nx503 = 0.000\n"), "{text}");
    // No tint: strength 0 only, the colour is left for 3DMigoto's fade to strength to hide.
    assert_eq!(Tint::NONE.assignments(), vec![("x500", "0.000".to_string())]);
}

#[test]
fn the_file_keeps_the_lines_that_are_not_written_now() {
    let cloudy = planet_clouds::forecast(&planet_clouds::Air::new(&[("Nitrogen", 100.0)], 3000.0, 70.0), 1.0).clouds;
    let existing = "; old\nx500 = 0.7\ny500 = 1\nx503 = 0.5\ny503 = 9\nx505 = 0.35\nx507 = 0.3\n\nX1 = 1\n";

    // With clouds and a tint all eighteen are written (and the dust's x515) and x505 stays; stale x, x503, y503 don't double up.
    let tinted = Tint { strength: 0.5, colour: [1.1, 1.3, 1.6] };
    let star = StarLight { colour: [1.9, 0.8, 0.2], strength: 1.0, rainbow: false };
    let text = params_text(existing, &Look { tint: tinted, clouds: cloudy, dust: Dust::NONE, aurora: crate::aurora::Aurora::NONE, detail: Detail::NONE, star, keep_air: true, load_stars: crate::shader_mods::LoadStars::NONE, hud: HudLook { gauges: [[1.0, 0.0, 0.0, 0.0], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]], ..HudLook::NONE }, disc: black_hole::Disc::NONE, post: PostLook::NONE, panel: PanelLook::NONE, cuppy: crate::cuppy::CuppyLook::NONE });
    let names: Vec<_> = text.lines().filter_map(|l| l.split_once(" = ")).map(|(n, _)| n).collect();
    assert_eq!(names, ["x500", "y500", "z500", "w500", "x503", "y503", "z503", "w503", "x504", "y504", "w504", "z505", "x501", "y501", "z501", "w501", "x502", "y502", "z502", "x550", "y550", "z550", "w550", "x507", "w507", "y507", "x508", "z508", "x509", "w509", "x521", "y521", "z521", "w521", "x529", "y529", "z529", "w529", "x530", "y530", "z530", "w530", "x618", "y618", "z618", "w618", "x619", "y619", "z619", "w619", "x522", "x515", "x531", "w625", "x614", "x511", "z511", "x520", "w520", "x526", "y526", "z526", "w526", "x527", "y527", "x533", "y533", "z533", "w533", "x535", "y535", "z535", "w535", "x536", "y536", "z536", "w536", "x537", "y537", "z537", "w537", "x538", "y538", "z538", "w538", "x539", "y539", "z539", "w539", "x534", "y534", "x542", "y542", "x543", "y543", "y540", "z540", "w540", "y541", "z541", "w541", "x540", "y544", "z544", "w544", "y545", "z545", "w545", "y546", "z546", "w546", "x547", "y547", "z547", "w547", "x548", "y548", "z548", "w548", "x549", "y549", "z549", "w549", "x554", "y554", "z554", "w554", "y592", "z592", "w592", "x555", "y555", "z555", "w555", "y593", "z593", "w593", "x556", "y556", "z556", "w556", "y594", "z594", "w594", "x557", "y557", "z557", "w557", "y595", "z595", "w595", "x558", "y558", "z558", "w558", "y596", "z596", "w596", "x559", "y559", "z559", "w559", "y597", "z597", "w597", "x598", "y598", "z598", "w598", "y599", "z599", "w599", "y613", "z613", "w613", "x551", "x553", "$\\ShaderFixes\\edcas.ini\\post_w602", "$\\ShaderFixes\\edcas.ini\\post_x602", "$\\ShaderFixes\\edcas.ini\\post_y602", "$\\ShaderFixes\\edcas.ini\\post_z602", "$\\ShaderFixes\\edcas.ini\\post_z611", "$\\ShaderFixes\\edcas.ini\\post_w600", "$\\ShaderFixes\\edcas.ini\\post_y603", "$\\ShaderFixes\\edcas.ini\\post_z603", "$\\ShaderFixes\\edcas.ini\\post_y600", "$\\ShaderFixes\\edcas.ini\\post_w603", "$\\ShaderFixes\\edcas.ini\\post_z600", "$\\ShaderFixes\\edcas.ini\\post_x601", "$\\ShaderFixes\\edcas.ini\\post_z601", "$\\ShaderFixes\\edcas.ini\\post_x600", "$\\ShaderFixes\\edcas.ini\\post_x603", "$\\ShaderFixes\\edcas.ini\\post_y601", "$\\ShaderFixes\\edcas.ini\\post_x607", "$\\ShaderFixes\\edcas.ini\\post_z609", "$\\ShaderFixes\\edcas.ini\\post_x610", "$\\ShaderFixes\\edcas.ini\\post_y610", "$\\ShaderFixes\\edcas.ini\\post_z610", "$\\ShaderFixes\\edcas.ini\\post_x609", "$\\ShaderFixes\\edcas.ini\\post_y609", "$\\ShaderFixes\\edcas.ini\\post_x611", "$\\ShaderFixes\\edcas.ini\\post_y611", "$\\ShaderFixes\\edcas.ini\\post_x604", "$\\ShaderFixes\\edcas.ini\\post_y604", "$\\ShaderFixes\\edcas.ini\\post_z604", "$\\ShaderFixes\\edcas.ini\\post_x605", "$\\ShaderFixes\\edcas.ini\\post_y605", "$\\ShaderFixes\\edcas.ini\\post_z605", "$\\ShaderFixes\\edcas.ini\\post_x606", "$\\ShaderFixes\\edcas.ini\\post_y606", "$\\ShaderFixes\\edcas.ini\\post_z606", "$\\ShaderFixes\\edcas.ini\\post_w609", "$\\ShaderFixes\\edcas.ini\\daltonize_type", "$\\ShaderFixes\\edcas.ini\\post_x608", "$\\ShaderFixes\\edcas.ini\\taa", "$\\ShaderFixes\\edcas.ini\\place", "$\\ShaderFixes\\edcas.ini\\taa_gui", "$\\ShaderFixes\\edcas.ini\\info_panel", "$\\ShaderFixes\\edcas.ini\\cuppy", "x505", "X1"], "{text}");
    assert!(text.contains("y527 = 0.7\n") && params_text("", &Look::NONE).contains("y527 = 0\n"), "{text}");
    assert!(text.contains("x533 = 1.000\n"), "the fuel bar in the spectrum: {text}");
    assert!(text.contains("x505 = 0.35\n") && text.contains("y503 = 8.000\n"), "{text}");

    // Without clouds the switches and the body's rows are ours: the old look of the clouds (y503) is kept, the fog goes.
    let text = params_text(existing, &Look::NONE);
    assert!(text.contains("x503 = 0.000\n") && !text.contains("x503 = 0.5"), "{text}");
    assert!(text.contains("x507 = 0.000\n") && !text.contains("x507 = 0.3") && text.contains("w507 = 0\n") && !text.contains("y507 =") && !text.contains("x508 =") && !text.contains("x509 ="), "{text}");
    assert!(text.contains("y503 = 9\n") && text.contains("x505 = 0.35\n"), "{text}");
    assert_eq!((text.matches("x503 =").count(), text.matches("x507 =").count()), (1, 1));
    // The same for the tint: x = 0 is ours, the colour (y) stays as the file had it.
    assert!(text.contains("x500 = 0.000\n") && text.contains("y500 = 1\n"), "{text}");
}

#[test]
fn the_old_row_numbers_in_an_existing_file_are_moved_up_by_500() {
    // A file from before 0.43.81: the tint on row 0, the hand-tuned glow x5, a foreign line.
    let existing = "x = 0.7\ny = 1.1\nx3 = 0.5\nx5 = 0.35\n$\\ShaderFixes\\edcas.ini\\ground_type = 3\nX1 = 1\n";
    let text = params_text(existing, &Look::NONE);
    assert!(text.contains("x505 = 0.35\n") && !text.contains("x5 ="), "{text}");
    assert!(text.contains("y500 = 1.1\n") && !text.contains("\ny = "), "{text}");
    assert_eq!(text.matches("x500 =").count(), 1, "{text}");
    assert_eq!(text.matches("x503 =").count(), 1, "{text}");
    assert!(text.contains("$\\ShaderFixes\\edcas.ini\\ground_type = 3\n") && text.contains("X1 = 1\n"), "{text}");
    assert_eq!(moved_row("w"), "w500");
    assert_eq!(moved_row("z25"), "z525");
    assert_eq!(moved_row("x505"), "x505");
}

/// A body as the journal's scan describes it: class, surface pressure (Pa) and volcanism.
fn ground_of(class: &str, pressure: f32, volcanism: &str) -> BodyScan {
    use crate::journal_reader::ExoScan;
    BodyScan {
        planet_class: class.to_string(),
        volcanism: volcanism.to_string(),
        exo: Some(ExoScan { surface_pressure: pressure, ..Default::default() }),
        ..Default::default()
    }
}

#[test]
fn the_ground_follows_class_air_and_volcanism() {
    use GroundType::*;
    let cases = [
        // 7 c in Pro Thaa RR-W d1-67: CO2, 4.7 kPa.
        ("Rocky body", 4700.0, "", Some(Sand)),
        ("High metal content body", 846.0, "", Some(Sand)),
        ("High metal content body", 5.0, "", Some(Regolith)),
        ("Rocky body", 0.0, "", Some(Regolith)),
        ("Metal rich body", 0.0, "", Some(Regolith)),
        ("Rocky body", 99.9, "", Some(Regolith)),
        ("Rocky body", 100.0, "", Some(Sand)),
        ("Rocky body", 0.0, "minor rocky magma volcanism", Some(Lava)),
        ("High metal content body", 2000.0, "major silicate vapour geysers volcanism", Some(Lava)),
        ("Metal rich body", 0.0, "metallic magma volcanism", Some(Lava)),
        // Cryovolcanism leaves the ground as it is.
        ("Rocky body", 0.0, "minor water magma volcanism", Some(Regolith)),
        ("Icy body", 0.0, "", Some(Ice)),
        ("Icy body", 0.0, "major water geysers volcanism", Some(Ice)),
        ("Icy body", 1354.0, "", Some(Frost)),
        ("Rocky ice body", 0.0, "", Some(RockyIce)),
        ("Rocky ice body", 1149.0, "", Some(RockyIce)),
        ("Sudarsky class I gas giant", 0.0, "", None),
        ("", 0.0, "", None),
    ];
    for (class, pressure, volcanism, want) in cases {
        assert_eq!(ground_type(&ground_of(class, pressure, volcanism)), want, "{class} {pressure} Pa '{volcanism}'");
    }
    // Without the scan's details (a body from the server) the atmosphere's name tells.
    let server = |atmosphere: &str| BodyScan { planet_class: "Rocky body".into(), atmosphere: atmosphere.into(), ..Default::default() };
    assert_eq!(ground_type(&server("")), Some(Regolith));
    assert_eq!(ground_type(&server("thin carbon dioxide atmosphere")), Some(Sand));
    // The slices are the textures': names and numbers in ground_detail_tex.py's order.
    let names: Vec<_> = [Sand, Regolith, Ice, Frost, RockyIce, Lava].iter().map(|t| (t.index(), t.name())).collect();
    assert_eq!(names, [(0, "sand"), (1, "regolith"), (2, "ice"), (3, "frost"), (4, "rocky_ice"), (5, "lava")]);
}

#[test]
fn the_detail_is_a_strength_and_a_type_that_does_not_fade() {
    let lava = Detail { ground: Some(GroundType::Lava), strength: 1.0 };
    let on: Vec<_> = lava.assignments().into_iter().map(|(n, v)| format!("{n} = {v}")).collect();
    assert_eq!(on, ["x511 = 1.000", "z511 = 1.000", "$\\ShaderFixes\\edcas.ini\\ground_type = 5", "x520 = 0", "w520 = 0"]);
    // Off (the setting, no ground or no strength): too small to see, 0 would be the shader's 1; the type stays.
    for off in [Detail::NONE, Detail { ground: Some(GroundType::Ice), strength: 0.0 }, Detail { ground: None, strength: 1.0 }] {
        // The ice look (gloss, sparkle, colours: 0 reads as on) goes off with it.
        assert_eq!(off.assignments(), vec![("x511", "0.0001".to_string()), ("z511", "0.0001".to_string()), ("x520", "-1".to_string()), ("w520", "-1".to_string())]);
    }
    // The file keeps the type's line when the detail goes off, and ours replace the file's.
    let text = params_text("x511 = 0.5\n$\\ShaderFixes\\edcas.ini\\ground_type = 2\n", &Look { detail: lava, ..Look::NONE });
    assert!(text.contains("x511 = 1.000\n") && !text.contains("x511 = 0.5") && text.contains("ground_type = 5\n") && !text.contains("ground_type = 2"), "{text}");
    let text = params_text(&text, &Look::NONE);
    assert!(text.contains("x511 = 0.0001\n") && text.contains("x520 = -1\n") && text.contains("w520 = -1\n") && text.contains("ground_type = 5\n"), "{text}");
    // Back on: a -1 from before is cleared; a hand-set y520 stays.
    let text = params_text(&format!("{text}y520 = 0.3\n"), &Look { detail: lava, ..Look::NONE });
    assert!(text.contains("x520 = 0\n") && text.contains("w520 = 0\n") && !text.contains("= -1") && text.contains("y520 = 0.3\n"), "{text}");
}

#[test]
fn the_settings_switch_the_detail_and_scale_it() {
    let mut g = GameGraphicsSettings::default();
    assert!(g.ground_detail, "on by default");
    let rock = ground_of("Rocky body", 0.0, "");
    assert_eq!(detail_at(&g, Some(&rock)), Detail { ground: Some(GroundType::Regolith), strength: 1.0 });
    g.ground_detail_strength = 150;
    assert_eq!(detail_at(&g, Some(&rock)).strength, 1.5);
    g.ground_detail_strength = 0;
    assert_eq!(detail_at(&g, Some(&rock)).assignments()[0], ("x511", "0.0001".to_string()));
    g.ground_detail_strength = 100;
    // Unknown body, or one without ground: off.
    assert_eq!(detail_at(&g, None), Detail::NONE);
    assert_eq!(detail_at(&g, Some(&ground_of("Sudarsky class II gas giant", 0.0, ""))), Detail::NONE);
    g.ground_detail = false;
    assert_eq!(detail_at(&g, Some(&rock)), Detail::NONE);
}

#[test]
fn the_clouds_follow_the_body_in_status_and_the_settings() {
    use crate::journal_reader::{AtmosphereGas, ExoScan};
    let mut journal = JournalData::new();
    journal.bodies.push(BodyScan {
        body_name: "Mars B 1".to_string(),
        surface_temperature: 210.0,
        exo: Some(ExoScan {
            atmosphere_type: "CarbonDioxideRich".to_string(),
            surface_pressure: 600.0,
            composition: vec![AtmosphereGas { name: "CarbonDioxide".to_string(), percent: 95.0 }],
            ..Default::default()
        }),
        ..Default::default()
    });
    let mut settings = test_settings();
    assert_eq!(GroundTint::cloud_status(&settings, &journal), "", "off");
    settings.game_graphics.planet_clouds = true;
    assert_eq!(GroundTint::cloud_status(&settings, &journal), "", "not at a body");
    assert_eq!(GroundTint::wanted_clouds(&settings, &journal).clouds, Clouds::NONE);
    journal.status.body_name = "Mars B 1".to_string();
    let f = GroundTint::wanted_clouds(&settings, &journal);
    assert!(f.clouds.coverage > 0.0);
    // CO2 64 K above its frost point: the main gas's high clouds, at most the regime's optical depth 0.30
    // (no gravity in this scan: the partial pressure's opacity, held under it).
    assert!((f.clouds.slab_opacity - (1.0 - (-0.3f32).exp())).abs() < 0.002, "{:?}", f.clouds);
    assert!(f.clouds.volumetric, "volumetric is the default");
    settings.game_graphics.planet_clouds_volumetric = false;
    assert!(!GroundTint::wanted_clouds(&settings, &journal).clouds.volumetric);
    settings.game_graphics.planet_clouds_volumetric = true;
    assert_eq!(GroundTint::cloud_status(&settings, &journal), "Clouds: carbon dioxide ice, noctilucent-type high clouds, faint · no ground fog here");
    settings.game_graphics.planet_clouds = false;
    // No clouds, but the shade pass's switch stays the player's: a dust storm dims the ground through it.
    assert_eq!(GroundTint::wanted_clouds(&settings, &journal).clouds, Clouds { shadows: true, volumetric: true, ..Clouds::NONE });
}

#[test]
fn the_tint_follows_the_body_in_status_and_the_settings() {
    use crate::journal_reader::BodyComposition;
    let mut journal = JournalData::new();
    journal.bodies.push(BodyScan {
        body_name: "Hegoea RG-Y b42-1 1".to_string(),
        composition: Some(BodyComposition { ice: 0.422761, rock: 0.38636, metal: 0.190878 }),
        ..Default::default()
    });
    let mut settings = test_settings();
    settings.game_graphics.ground_tint = true;

    assert_eq!(wanted(&settings, &journal), Tint::NONE, "not at a body");
    journal.status.body_name = "Hegoea RG-Y b42-1 1".to_string();
    let at = wanted(&settings, &journal);
    assert!((at.strength - 0.7 * 0.613639).abs() < 1e-5, "{at:?}");
    settings.game_graphics.ground_tint = false;
    assert_eq!(wanted(&settings, &journal), Tint::NONE, "switched off");
}

#[test]
fn the_file_follows_the_tint_and_is_reset_when_edcas_closes() {
    let game = game_folder("ground-tint-file");
    let mut settings = test_settings();
    settings.game_graphics.ground_tint = true;
    settings.game_graphics.game_folder = game.display().to_string();
    let mut journal = JournalData::new();
    journal.bodies.push(BodyScan { body_name: "Ice ball".to_string(), planet_class: "Icy body".to_string(), ..Default::default() });
    journal.status.body_name = "Ice ball".to_string();
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();

    let feed = Feed::new(&settings);
    put_place(&feed, &journal);
    let mut updater = Updater::default();
    tick(&feed, &mut updater);
    assert!(read().contains("x500 = 0.630\ny500 = 1.094"), "{}", read());
    drop(updater);
    assert!(read().contains("x500 = 0.000"), "{}", read());
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_star_light_and_the_rainbow_are_reset_when_edcas_closes_in_open_space() {
    let game = game_folder("ground-tint-star-reset");
    let mut settings = test_settings();
    settings.game_graphics.game_folder = game.display().to_string();
    let mut journal = JournalData::new();
    journal.bodies.push(BodyScan { body_id: 0, body_name: "Red".to_string(), star_type: "M".to_string(), surface_temperature: 3000.0, ..Default::default() });
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();

    // At no body (no tint, clouds, dust or detail), the star's light alone, in a jump with the rainbow.
    let feed = Feed::new(&settings);
    let mut place = Place::of(&journal);
    place.jump = Some("K".to_string());
    *feed.place().lock().unwrap() = place;
    let mut updater = Updater::default();
    tick(&feed, &mut updater);
    assert!(value(&read(), "w526") > 0.0 && value(&read(), "x527") == 1.0, "{}", read());
    drop(updater);
    assert!(value(&read(), "w526") == 0.0 && value(&read(), "x527") == 0.0, "the next system's light is not EDCAS's to know: {}", read());
    std::fs::remove_dir_all(&game).unwrap();
}

/// The owner's arrival at GRS 1915+105 (2026-12-17): the disc came seconds late. With the next system's bodies asked
/// for at the countdown it is written in witch space and stays through the arrival.
#[test]
fn the_next_systems_disc_is_there_before_the_arrival() {
    use crate::journal_reader::{BodyParent, OrbitScan};
    let star = |id: i32, class: &str, mass: f32, radius: f32, a: f32| BodyScan {
        body_id: id,
        star_type: class.to_string(),
        scan_type: "API".to_string(),
        radius,
        parents: vec![BodyParent { body_id: 0 }],
        orbit: Some(OrbitScan { stellar_mass: mass, semi_major_axis: a, eccentricity: 0.453_639, ..OrbitScan::default() }),
        ..BodyScan::default()
    };
    let next = [star(2, "H", 14.0, 41_000.0, 7.078e9), star(1, "K_OrangeGiant", 0.695_313, 1.7e10, 1.425_195e11)];
    // A game folder of the test's own with the star shader's copy in it: the status waits for that copy, and
    // without a folder set the client looks for the player's game next to the journals (none on the CI machine).
    let game = game_folder("next-disc");
    std::fs::write(game.join("ShaderFixes").join(format!("{}-vs.txt", crate::shader_mods::STAR_VS[0])), crate::shader_mods::STAR_LENS_MARK).unwrap();
    let mut settings = test_settings();
    settings.game_graphics.game_folder = game.display().to_string();
    let feed = Feed::new(&settings);
    let disc = |place: Place| {
        *feed.place().lock().unwrap() = place;
        tick(&feed, &mut Updater::default());
        let said = locked(&feed.black_hole_status).clone();
        let (place, next) = (locked(&feed.place).clone(), locked(&feed.next_bodies).clone());
        (next_disc(&place, &next).unwrap_or_else(|| black_hole::at(None, &known_bodies(&place, &[], &next))), said)
    };
    let here = Place { system_address: 1, ..Place::default() };
    feed.set_next_bodies(7, &next);
    assert_eq!(disc(here.clone()).0.kind, black_hole::Kind::None, "not while still in the old system");
    let jump = Place { jump: Some("H".to_string()), jump_system: Some(7), ..here.clone() };
    assert_eq!(disc(jump.clone()).0.kind, black_hole::Kind::Companion);
    assert_eq!(disc(Place { jump_system: Some(8), ..jump }).0.kind, black_hole::Kind::None, "another system's");
    let (arrived, said) = disc(Place { system_address: 7, ..Place::default() });
    assert_eq!(arrived.kind, black_hole::Kind::Companion);
    assert!(said.contains("fed by its companion star") && said.contains("larger than it is"), "{said}");
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_huds_accents_are_elites_unless_the_player_picks_or_folds_them() {
    let mut settings = test_settings();
    let g = &mut settings.game_graphics;
    // HUD Colour off: every accent row 0, whatever the accent settings say.
    g.hud_active_colour = "#ff0000".to_string();
    assert_eq!(HudLook::of(g).accents, [0.0; 10]);
    // On: accents kept (way 0); a picked colour as light, its largest part 1; the others Elite's.
    g.hud_colour = true;
    assert_eq!(HudLook::of(g).accents, [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    g.hud_active_colour = String::new();
    g.hud_warning_colour = "yellow".to_string();
    g.hud_marked_colour = "#0000ff".to_string();
    let accents = HudLook::of(g).accents;
    assert!(accents[..4] == [0.0; 4] && accents[4] == 1.0 && accents[5] > 0.5 && accents[6] == 0.0 && accents[7..] == [0.0, 0.0, 1.0], "{accents:?}");
    // Off: everything takes the parts' looks, as before, and no accent colour.
    g.hud_keep_accents = false;
    assert_eq!(HudLook::of(g).accents, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let rows = HudLook::of(g).assignments();
    for (name, value) in ACCENT_ROWS.iter().zip(["1.000", "0.000", "0.000", "0.000", "0.000", "0.000", "0.000", "0.000", "0.000", "0.000"]) {
        assert!(rows.contains(&(name, value.to_string())), "{name}: {rows:?}");
    }
    // A new settings file keeps the accents.
    assert!(crate::settings::game_graphics::GameGraphicsSettings::default().hud_keep_accents);
}

#[test]
fn the_huds_colours_follow_their_settings_and_stay_when_edcas_closes() {
    use crate::settings::game_graphics::GaugeLook;
    let game = game_folder("ground-tint-hud");
    let mut settings = test_settings();
    settings.game_graphics.game_folder = game.display().to_string();
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();

    // Off by default: every row of the HUD is 0, Elite's colours. The ship's kit alone is on.
    let feed = Feed::new(&settings);
    let mut updater = Updater::default();
    tick(&feed, &mut updater);
    for name in HUD_COLOUR_ROWS.iter().flatten().chain(GAUGE_ROWS.iter().flatten()).chain(HOLOGRAM_ROWS.iter().flatten()).chain(HUD_OWN_ROWS.iter().flatten()).chain(HUD_FADE_ROWS.iter().flatten()).chain(GAUGE_FADE_ROWS.iter().flatten()).chain(GAUGE_FADE_END_ROWS.iter().flatten()) {
        assert_eq!(value(&read(), name), 0.0, "{name}: {}", read());
    }
    assert_eq!(value(&read(), SHIP_KIT_ROW), 1.0, "{}", read());
    let before: GameGraphicsSettings = serde_json::from_str("{}").unwrap();
    assert!(before.hud_ship_kit, "a settings file from before the switch has it on too");
    // On with the settings, wherever the ship is: the fuel bar's spectrum, the hue's turn in
    // degrees and the brightness over Elite's, a gauge to the spectrum, a gauge to a colour
    // (as light, its largest part 1).
    let g = &mut settings.game_graphics;
    (g.hud_gauges.fuel.look, g.hud_colour, g.hud_hue_shift, g.hud_brightness) = (GaugeLook::Spectrum, true, 180, 150);
    g.hud_gauges.speed.look = GaugeLook::Spectrum;
    g.hud_gauges.heat = crate::settings::game_graphics::GaugeSetting::of(GaugeLook::Colour, "#ff8000");
    (g.hud_hologram, g.hud_hologram_colour) = (true, "#0080ff".to_string());
    (g.hud_target_hologram, g.hud_target_hologram_colour) = (true, "#ff0000".to_string());
    g.hud_ship_kit = false;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    let now = |name: &str| value(&read(), name);
    assert_eq!((now("x533"), now("x534"), now("y534")), (1.0, 180.0, 0.5), "{}", read());
    assert_eq!((now("x542"), now("y542"), now("x543"), now("y543")), (180.0, 0.5, 180.0, 0.5), "every part takes the colour by default: {}", read());
    // A part of the HUD switched off keeps Elite's colours, the others stay turned.
    settings.game_graphics.hud_parts.panels.look = PartLook::Elite;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x534"), now("y534"), now("x542"), now("x543")), (0.0, 0.0, 180.0, 180.0), "the panels left Elite's: {}", read());
    // A part in one colour of its own: not turned, as bright as the setting says, and its
    // colour as light in its own row; the other parts' own rows stay 0.
    settings.game_graphics.hud_parts.panels.look = PartLook::Turned;
    settings.game_graphics.hud_parts.radar = crate::settings::game_graphics::PartSetting { look: PartLook::Colour, colour: "#00ff00".to_string(), ..Default::default() };
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x534"), now("x542"), now("x543"), now("y543")), (180.0, 180.0, 0.0, 0.5), "the radar is not turned: {}", read());
    assert_eq!((now("y546"), now("z546"), now("w546"), now("z544"), now("z545")), (0.0, 1.0, 0.0, 0.0, 0.0), "the radar's own colour: {}", read());
    assert_eq!((now("x549"), now("z549"), now("x547")), (0.0, 0.0, 0.0), "one colour alone does not fade: {}", read());
    // A second colour: the radar's fades into it across the picture, or up it; the other
    // parts' fades stay 0, and so does the radar's once its look is another.
    settings.game_graphics.hud_parts.radar.fade_to = "#0000ff".to_string();
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x549"), now("y549"), now("z549"), now("w549"), now("x547"), now("x548")), (1.0, 0.0, 0.0, 1.0, 0.0, 0.0), "the radar fades to blue: {}", read());
    assert_eq!((now("y546"), now("z546"), now("w546")), (0.0, 1.0, 0.0), "from its own colour: {}", read());
    settings.game_graphics.hud_parts.radar.fade_way = FadeWay::Up;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!(now("x549"), 2.0, "up the picture: {}", read());
    settings.game_graphics.hud_parts.radar.look = PartLook::Turned;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x549"), now("w549"), now("z546")), (0.0, 0.0, 0.0), "a turned part does not fade: {}", read());
    assert_eq!((now("x536"), now("y536"), now("z536"), now("w536")), (1.0, 0.0, 0.0, 0.0), "the speed: {}", read());
    assert_eq!((now("x535"), now("y535"), now("w535")), (0.0, 1.0, 0.0), "the heat: {}", read());
    assert!((now("z535") - (128.0f32 / 255.0).powf(2.2)).abs() < 0.001, "the heat's green as light: {}", read());
    assert_eq!(now("x537"), 0.0, "the shields stay Elite's: {}", read());
    // The fuel bar is a gauge like the others: a colour of its own in place of the spectrum.
    assert_eq!((now("y533"), now("z533"), now("w533")), (0.0, 0.0, 0.0), "the fuel bar in the spectrum has no colour: {}", read());
    settings.game_graphics.hud_gauges.fuel = crate::settings::game_graphics::GaugeSetting::of(GaugeLook::Colour, "#00ff00");
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x533"), now("y533"), now("z533"), now("w533")), (0.0, 0.0, 1.0, 0.0), "the fuel bar's own colour: {}", read());
    assert_eq!((now("x554"), now("w592")), (0.0, 0.0), "one colour alone does not fade: {}", read());
    // A second colour: the gauge fades into it along itself, through the mix of the two half
    // way (green and red as light: yellow), or through a third colour.
    settings.game_graphics.hud_gauges.fuel.fade_to = "#ff0000".to_string();
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x554"), now("y554"), now("z554"), now("w554")), (1.0, 1.0, 1.0, 0.0), "the fuel bar's fade, half way: {}", read());
    assert_eq!((now("y592"), now("z592"), now("w592"), now("z533"), now("x555")), (1.0, 0.0, 0.0, 1.0, 0.0), "the fuel bar's fade, its end: {}", read());
    settings.game_graphics.hud_gauges.fuel.fade_mid = "#0000ff".to_string();
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x554"), now("y554"), now("z554"), now("w554"), now("y592")), (1.0, 0.0, 0.0, 1.0, 1.0), "the fuel bar's fade through blue: {}", read());
    settings.game_graphics.hud_gauges.fuel.look = GaugeLook::Spectrum;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x554"), now("w554"), now("y592")), (0.0, 0.0, 0.0), "the spectrum does not fade: {}", read());
    assert_eq!((now("y540"), now("w540")), (0.0, 1.0), "the hologram: {}", read());
    assert!((now("z540") - (128.0f32 / 255.0).powf(2.2)).abs() < 0.001, "the hologram's green as light: {}", read());
    assert_eq!((now("y541"), now("z541"), now("w541")), (1.0, 0.0, 0.0), "the target's hologram: {}", read());
    assert_eq!(now("x540"), 0.0, "the ship's kit switched off: {}", read());
    // The hue and the brightness count only with the HUD's colour switched on.
    settings.game_graphics.hud_colour = false;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((now("x534"), now("y534"), now("x542"), now("x543"), now("z546")), (0.0, 0.0, 0.0, 0.0, 0.0), "{}", read());
    // They are the player's choice, not a place's look: they stay with EDCAS closed.
    drop(updater);
    assert_eq!((now("x533"), now("x536"), now("y535"), now("w540")), (1.0, 1.0, 1.0, 1.0), "{}", read());
    // A hologram's switch off: Elite's again, and the other one keeps its colour.
    settings.game_graphics.hud_hologram = false;
    assert_eq!(HudLook::of(&settings.game_graphics).holograms, [[0.0; 3], [1.0, 0.0, 0.0]]);
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_gauges_rows_are_the_shaders() {
    let rows: Vec<String> = crate::shader_mods::GAUGES.iter().map(|g| format!("{} x{}", g.name, g.row)).collect();
    let ours: Vec<String> = GameGraphicsSettings::default().hud_gauges.list().iter().zip(GAUGE_ROWS).map(|((name, _), row)| format!("{name} {}", row[0])).collect();
    assert_eq!(rows, ours);
    assert_eq!(crate::shader_mods::HUD_ROW, 534);
    for (names, hologram) in HOLOGRAM_ROWS.iter().zip(&crate::shader_mods::HOLOGRAMS) {
        assert_eq!(names.map(str::to_string), ["y", "z", "w"].map(|part| format!("{part}{}", hologram.row)), "{}", hologram.name);
    }
}

#[test]
fn tint_and_clouds_share_the_file_and_the_clouds_reset_on_close() {
    let game = game_folder("ground-tint-clouds");
    std::fs::write(game.join(PARAMS_FILE), "x500 = 0.7\nx503 = 0.5\nx505 = 0.35\n").unwrap();
    let mut settings = test_settings();
    settings.game_graphics.ground_tint = true;
    settings.game_graphics.planet_clouds = true;
    settings.game_graphics.game_folder = game.display().to_string();
    let mut journal = JournalData::new();
    journal.bodies.push(cold_n2());
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();

    let feed = Feed::new(&settings);
    put_place(&feed, &journal);
    let mut updater = Updater::default();
    tick(&feed, &mut updater);
    assert!(read().contains("x503 = 0.000") && read().contains("x505 = 0.35"), "not at a body: {}", read());

    // Arriving at the body writes the full values at once (3DMigoto does the fading).
    journal.status.body_name = "Cold N2".to_string();
    put_place(&feed, &journal);
    tick(&feed, &mut updater);
    let text = read();
    assert!(text.contains("x500 = 0.630") && text.contains("x503 = 0.173") && text.contains("y503 = 8.000"), "{text}");
    assert!(text.contains("z505 = 0.100"), "{text}");
    assert!(text.contains("x505 = 0.35") && text.matches("x503 =").count() == 1, "{text}");

    // A hand edit of x505 survives the next write.
    std::fs::write(game.join(PARAMS_FILE), format!("{}x505 = 0.5\n", text.replace("x505 = 0.35\n", ""))).unwrap();
    settings.game_graphics.planet_clouds_strength = 100;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert!(read().contains("x505 = 0.5\n") && read().contains("x504 = 0.480"), "{}", read());

    drop(updater);
    let text = read();
    assert!(text.contains("x500 = 0.000") && text.contains("x503 = 0.000") && text.contains("x505 = 0.5\n"), "{text}");
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_fog_follows_the_body_the_setting_and_the_lack_of_air() {
    let game = game_folder("ground-tint-fog");
    let mut settings = test_settings();
    settings.game_graphics.planet_clouds = true;
    settings.game_graphics.game_folder = game.display().to_string();
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();
    // 6 e: pure CO2, 804.6 Pa, 156.03 K, radius 564697 m, here at a strength of 72 %.
    let six_e = six_e();
    settings.game_graphics.planet_clouds_strength = 72;
    let feed = Feed::new(&settings);
    let mut updater = Updater::default();
    *feed.place().lock().unwrap() = Place { body_name: "6 e".to_string(), bodies: vec![six_e, BodyScan { body_name: "Rock".to_string(), ..Default::default() }], ..Default::default() };
    tick(&feed, &mut updater);
    let text = read();
    assert_eq!((value(&text, "x507"), value(&text, "w507")), (0.094, 564_697.0), "{text}");
    assert!(text.contains("x503 = 0.") && value(&text, "x503") > 0.0, "{text}");

    // The setting off: no density, the radius stays.
    settings.game_graphics.planet_fog = false;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!((value(&read(), "x507"), value(&read(), "w507")), (0.0, 564_697.0), "{}", read());
    settings.game_graphics.planet_fog = true;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!(value(&read(), "x507"), 0.094);

    // An airless body: x503 and x507 go to 0, so the fog doesn't stay on it, and the radius and
    // air are its own (its scan has no radius here: 0), not 6 e's.
    feed.place().lock().unwrap().body_name = "Rock".to_string();
    tick(&feed, &mut updater);
    let text = read();
    assert_eq!((value(&text, "x503"), value(&text, "x507"), value(&text, "w507")), (0.0, 0.0, 0.0), "{text}");
    assert_eq!((value(&text, "z550"), value(&text, "y502")), (0.0, 0.0), "{text}");

    drop(updater);
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_look_settings_start_at_what_the_shader_looked_right_with_on_6_e() {
    let mut g = GameGraphicsSettings { planet_clouds: true, planet_clouds_strength: 72, ..Default::default() };
    let get = |g: &GameGraphicsSettings, name: &str| {
        clouds_at(g, Some(&six_e())).clouds.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1
    };
    let all = |g: &GameGraphicsSettings, names: [&str; 4]| names.map(|n| get(g, n));
    assert_eq!(all(&g, ["x507", "z505", "y507", "x508"]), ["0.094", "0.100", "800", "0.500"]);
    assert_eq!(get(&g, "x509"), "1.000");

    g.planet_fog_density = 200;
    assert_eq!(get(&g, "x507"), "0.188");
    g.planet_fog_density = 0;
    assert_eq!(get(&g, "x507"), "0.000");
    g.planet_fog_density = 100;

    g.planet_fog_depth = 1500;
    assert_eq!(get(&g, "y507"), "1500");
    // Out of range values from an edited settings file are held to the range.
    g.planet_fog_depth = 5;
    assert_eq!(get(&g, "y507"), "100");
    g.planet_fog_depth = 9999;
    assert_eq!(get(&g, "y507"), "3000");
    // The depth is written with the fog off too: only the density goes.
    g.planet_fog = false;
    assert_eq!((get(&g, "x507"), get(&g, "y507")), ("0.000".to_string(), "3000".to_string()));
    g.planet_fog = true;
    g.planet_fog_depth = 800;

    g.planet_cloud_thickness = 300;
    assert_eq!(get(&g, "z505"), "0.300");
    g.planet_cloud_thickness = 0;
    assert_eq!(get(&g, "z505"), "0.000");
    g.planet_cloud_thickness = 100;

    g.planet_cloud_softness = 200;
    assert_eq!(get(&g, "x508"), "1.000");
    // 0 would be the shader's own 0.5, so 0 % writes the least instead.
    g.planet_cloud_softness = 0;
    assert_eq!(get(&g, "x508"), "0.010");
    g.planet_cloud_softness = 9999;
    assert_eq!(get(&g, "x508"), "1.500", "held to 300 %");

    g.planet_canopy_frost_strength = 50;
    assert_eq!(get(&g, "x509"), "0.500");
    g.planet_canopy_frost_strength = 300;
    assert_eq!(get(&g, "x509"), "3.000");
    g.planet_canopy_frost_strength = 9999;
    assert_eq!(get(&g, "x509"), "3.000", "held to 300 %");
    // The shader reads 0 as its default 1, so 0 % and the toggle off write the least instead.
    g.planet_canopy_frost_strength = 0;
    assert_eq!(get(&g, "x509"), "0.001");
    g.planet_canopy_frost_strength = 100;
    g.planet_canopy_frost = false;
    assert_eq!(get(&g, "x509"), "0.001");
    g.planet_canopy_frost = true;
    assert_eq!(get(&g, "x509"), "1.000");

    // Without a body nothing of it is written but the switches and the body's rows at 0.
    let none = clouds_at(&g, None).clouds.assignments();
    assert_eq!(none.iter().map(|(n, _)| *n).collect::<Vec<_>>(), ["x503", "x507", "x521", "y502", "x550", "y550", "z550", "w550", "w507", "z502", "x618", "y618", "z618", "w618", "x619", "y619", "z619", "w619", "x522"]);
}

#[test]
fn changing_a_look_setting_rewrites_the_file() {
    let game = game_folder("ground-tint-look");
    let mut settings = test_settings();
    settings.game_graphics.planet_clouds = true;
    settings.game_graphics.planet_clouds_strength = 72;
    settings.game_graphics.game_folder = game.display().to_string();
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();
    let feed = Feed::new(&settings);
    let mut updater = Updater::default();
    *feed.place().lock().unwrap() = Place { body_name: "6 e".to_string(), bodies: vec![six_e()], ..Default::default() };
    tick(&feed, &mut updater);
    let text = read();
    assert_eq!((value(&text, "x507"), value(&text, "z505"), value(&text, "y507"), value(&text, "x508")), (0.094, 0.1, 800.0, 0.5), "{text}");
    assert_eq!(value(&text, "x509"), 1.0, "{text}");

    for (change, name, wanted) in [
        (&|g: &mut GameGraphicsSettings| g.planet_fog_density = 200, "x507", 0.188),
        (&|g: &mut GameGraphicsSettings| g.planet_fog_depth = 1500, "y507", 1500.0),
        (&|g: &mut GameGraphicsSettings| g.planet_cloud_thickness = 200, "z505", 0.2),
        (&|g: &mut GameGraphicsSettings| g.planet_cloud_softness = 0, "x508", 0.01),
        (&|g: &mut GameGraphicsSettings| g.planet_canopy_frost_strength = 50, "x509", 0.5),
        (&|g: &mut GameGraphicsSettings| g.planet_canopy_frost = false, "x509", 0.001),
        (&|g: &mut GameGraphicsSettings| {
            g.planet_canopy_frost = true;
            g.planet_canopy_frost_strength = 0;
        }, "x509", 0.001),
        (&|g: &mut GameGraphicsSettings| g.planet_canopy_frost_strength = 200, "x509", 2.0),
    ] as [(&dyn Fn(&mut GameGraphicsSettings), &str, f32); 8]
    {
        change(&mut settings.game_graphics);
        feed.set_settings(&settings);
        tick(&feed, &mut updater);
        assert_eq!(value(&read(), name), wanted, "{name}: {}", read());
    }
    // The earlier changes stay in the later writes.
    let text = read();
    assert_eq!((value(&text, "x507"), value(&text, "y507"), value(&text, "z505"), value(&text, "x508")), (0.188, 1500.0, 0.2, 0.01), "{text}");
    assert_eq!(value(&text, "x509"), 2.0, "{text}");

    drop(updater);
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn a_fixed_colour_keeps_the_ground_light_and_stays_after_closing() {
    let ice = fixed((0xa8, 0xc8, 0xff), 0.7);
    let brightness = 0.299 * ice.colour[0] + 0.587 * ice.colour[1] + 0.114 * ice.colour[2];
    assert!((brightness - 1.0).abs() < 1e-5, "{ice:?}");
    assert!(ice.colour[2] > ice.colour[0]);
    assert_eq!(fixed((0, 0, 0), 0.7), Tint::NONE);

    let game = game_folder("ground-tint-fixed");
    let mut settings = test_settings();
    settings.game_graphics.ground_tint = true;
    settings.game_graphics.ground_tint_mode = TintMode::Fixed;
    settings.game_graphics.game_folder = game.display().to_string();
    let feed = Feed::new(&settings); // at no body: a fixed colour doesn't care
    let mut updater = Updater::default();
    tick(&feed, &mut updater);
    drop(updater);
    let text = std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();
    assert!(text.contains("x500 = 0.700"), "{text}");
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_game_folder_is_found_from_a_proton_journal_folder() {
    let tmp = std::env::temp_dir().join(format!("edcas-ground-tint-{}", std::process::id()));
    let steamapps = tmp.join("steamapps");
    let journal = steamapps.join("compatdata/359320/pfx/drive_c/users/steamuser/Saved Games/Frontier Developments/Elite Dangerous");
    let game = steamapps.join("common/Elite Dangerous/Products/elite-dangerous-odyssey-64");
    std::fs::create_dir_all(&journal).unwrap();
    std::fs::create_dir_all(&game).unwrap();
    let mut settings = test_settings();
    settings.journal_reader.journal_directory = journal.display().to_string();
    assert_eq!(game_dir(&settings), Some(game.clone()));
    settings.game_graphics.game_folder = "/elsewhere".to_string();
    assert_eq!(game_dir(&settings), Some(PathBuf::from("/elsewhere")));
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn the_writer_writes_the_wanted_values_when_they_change_without_any_gui() {
    let game = game_folder("ground-tint-writes");
    let mut settings = test_settings();
    settings.game_graphics.planet_clouds = true;
    settings.game_graphics.game_folder = game.display().to_string();
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap();

    // Only the feed: no App, no GUI frame anywhere.
    let feed = Feed::new(&settings);
    let mut updater = Updater::default();
    tick(&feed, &mut updater);
    assert_eq!(value(&read(), "x503"), 0.0, "written as soon as the writer runs");

    // The journal reader publishes the arrival at the planet: the values are there at
    // once, in full, for 3DMigoto to fade to.
    *feed.place().lock().unwrap() = Place { body_name: "Cold N2".to_string(), bodies: vec![cold_n2()], ..Default::default() };
    tick(&feed, &mut updater);
    let text = read();
    assert_eq!(value(&text, "x503"), 0.173, "{text}");
    assert_eq!(value(&text, "y503"), 8.0, "{text}");
    assert_eq!(value(&text, "x504"), 0.336, "the slab: {text}");
    assert_eq!(value(&text, "z505"), 0.1, "{text}");

    // Leaving writes x503 = 0 and leaves the clouds' look as it was: only the coverage fades out.
    *feed.place().lock().unwrap() = Place::default();
    tick(&feed, &mut updater);
    let text = read();
    assert_eq!(value(&text, "x503"), 0.0, "{text}");
    assert_eq!(value(&text, "y503"), 8.0, "{text}");
    assert_eq!(value(&text, "x504"), 0.336, "{text}");

    // A settings change is written too.
    *feed.place().lock().unwrap() = Place { body_name: "Cold N2".to_string(), bodies: vec![cold_n2()], ..Default::default() };
    settings.game_graphics.planet_clouds_strength = 100;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!(value(&read(), "x504"), 0.48, "full strength: {}", read());

    // Switching the slab off writes the thin shell: z505 = 0 and the thin opacity.
    settings.game_graphics.planet_clouds_volumetric = false;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!(value(&read(), "z505"), 0.0, "thin shell: {}", read());
    assert_eq!(value(&read(), "x504"), 0.144, "thin shell: {}", read());
    settings.game_graphics.planet_clouds_volumetric = true;
    feed.set_settings(&settings);
    tick(&feed, &mut updater);
    assert_eq!(value(&read(), "z505"), 0.1, "slab again: {}", read());

    // The file isn't rewritten while nothing changed (3DMigoto would re-read it for nothing).
    let before = std::fs::metadata(game.join(PARAMS_FILE)).unwrap().modified().unwrap();
    thread::sleep(Duration::from_millis(30));
    tick(&feed, &mut updater);
    assert_eq!(std::fs::metadata(game.join(PARAMS_FILE)).unwrap().modified().unwrap(), before);

    drop(updater);
    assert_eq!(value(&read(), "x503"), 0.0);
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_writer_thread_follows_the_journal_reader_and_the_settings_by_itself() {
    let game = game_folder("ground-tint-thread");
    let mut settings = test_settings();
    settings.game_graphics.ground_tint = true;
    settings.game_graphics.ground_tint_mode = TintMode::Fixed;
    settings.game_graphics.game_folder = game.display().to_string();
    let read = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap_or_default();
    let wait_for = |what: &str, ok: &dyn Fn(&str) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ok(&read()) {
            assert!(Instant::now() < deadline, "{what}: {}", read());
            thread::sleep(Duration::from_millis(20));
        }
    };

    // Nothing here draws a frame or drains a channel: the thread alone gets the values
    // from the place the reader fills and from the settings handed over.
    let tint = GroundTint::start(&settings);
    wait_for("first write", &|t| t.contains("x500 = 0.700"));
    settings.game_graphics.ground_tint = false;
    tint.sync(&settings);
    wait_for("settings change", &|t| value_below(t, "x500", 0.7));
    settings.game_graphics.ground_tint = true;
    settings.game_graphics.ground_tint_mode = TintMode::PerPlanet;
    tint.sync(&settings);
    *tint.place().lock().unwrap() = Place {
        body_name: "Ice ball".to_string(),
        bodies: vec![BodyScan { body_name: "Ice ball".to_string(), planet_class: "Icy body".to_string(), ..Default::default() }],
        ..Default::default()
    };
    wait_for("arrival", &|t| t.contains("y500 = 1.094"));

    drop(tint);
    assert!(read().contains("x500 = 0.000"), "reset when the thread ends: {}", read());
    std::fs::remove_dir_all(&game).unwrap();
}

fn value_below(text: &str, name: &str, limit: f32) -> bool {
    text.lines().any(|l| l.strip_prefix(&format!("{name} = ")).and_then(|v| v.trim().parse::<f32>().ok()).is_some_and(|v| v < limit))
}

// Issue 14: the explorer tells a body without clouds from one without the numbers for them.
#[test]
fn the_explorer_tells_no_clouds_from_no_data() {
    let mut settings = test_settings();
    settings.game_graphics.planet_clouds = true;
    let g = &settings.game_graphics;
    let landable = |b: BodyScan| BodyScan { landable: true, ..b };
    let mars = landable(BodyScan { planet_class: "Rocky body".to_string(), ..six_e() });

    match cloud_outlook(g, &mars) {
        Some(CloudOutlook::Clouds { forecast, fog }) => {
            assert!(forecast.starts_with("carbon dioxide ice"), "{forecast}");
            assert!(fog.is_some(), "6 e fogs up at night");
        }
        other => panic!("{other:?}"),
    }
    // The server's copy: the atmosphere's name, no pressure, no gases.
    let server = BodyScan { exo: None, atmosphere: "Thin Carbon dioxide atmosphere".to_string(), ..mars.clone() };
    assert_eq!(cloud_outlook(g, &server), Some(CloudOutlook::NoData { server: true }));
    assert_eq!(cloud_outlook(g, &BodyScan { atmosphere: "No atmosphere".to_string(), ..server.clone() }), None);
    assert_eq!(cloud_outlook(g, &BodyScan { atmosphere: String::new(), ..server.clone() }), None);
    // A scan with the type but no pressure.
    let mut thin = mars.clone();
    thin.exo.as_mut().unwrap().surface_pressure = 0.0;
    assert_eq!(cloud_outlook(g, &thin), Some(CloudOutlook::NoData { server: false }));
    // Nitrogen 70 K above nothing freezing: clear.
    let warm = landable(BodyScan { planet_class: "Icy body".to_string(), surface_temperature: 300.0, ..cold_n2() });
    assert!(matches!(cloud_outlook(g, &warm), Some(CloudOutlook::Clear(_))), "{:?}", cloud_outlook(g, &warm));
    // Not landable: EDCAS draws none there.
    assert_eq!(cloud_outlook(g, &BodyScan { landable: false, ..mars.clone() }), None);
    // Switched off: what they would be.
    settings.game_graphics.planet_clouds = false;
    assert!(matches!(cloud_outlook(&settings.game_graphics, &mars), Some(CloudOutlook::Off(f)) if f.starts_with("carbon dioxide ice")));
}

/// Stage 5 of Cuppy's plan from end to end: a made-up journal and `Status.json` in a scratch
/// folder, read by the real reader, and what reaches the game folder's files.
#[test]
fn cuppy_warns_once_of_low_fuel_and_greets_only_what_is_new() {
    use crate::cuppy::{BUBBLE_FILE, MOOD, SAY, SWITCH};
    use crate::journal_reader::{JournalReader, Sinks};
    use crate::settings::game_graphics::CuppyTalk;
    let game = game_folder("cuppy");
    let live: Vec<u8> = b"MZ params_file=%S".iter().copied().chain("live_file".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    std::fs::write(game.join("d3d11.dll"), live).unwrap();
    let journals = game.join("journals");
    std::fs::create_dir_all(&journals).unwrap();
    let journal = journals.join("Journal.2026-12-20T120000.01.log");
    let line = |event: &str, fields: &str| format!("{{ \"timestamp\":\"2026-12-20T12:00:00Z\", \"event\":\"{event}\", {fields} }}\n");
    let landing = line("Touchdown", r#""PlayerControlled":true, "OnStation":false, "OnPlanet":true"#);
    // A commander who has landed before, at a white dwarf, with a tank of 32 t.
    let past = [
        line("LoadGame", r#""Commander":"Test", "Credits":5000"#),
        line("Location", r#""StarSystem":"X", "SystemAddress":7, "StarPos":[1.0,2.0,3.0], "Population":0"#),
        line("Scan", r#""ScanType":"AutoScan", "BodyName":"X", "BodyID":0, "StarSystem":"X", "SystemAddress":7, "DistanceFromArrivalLS":0.0, "StarType":"DA", "WasDiscovered":true, "WasMapped":false"#),
        line("Loadout", r#""Ship":"python", "ShipID":1, "ShipName":"", "ShipIdent":"", "HullHealth":1.0, "FuelCapacity":{ "Main":32.0, "Reserve":0.8 }, "Rebuy":0, "Modules":[]"#),
        landing.clone(),
    ];
    std::fs::write(&journal, past.concat()).unwrap();
    let status = |fuel: f32| {
        // The reader goes by the file's time: never the same twice.
        thread::sleep(Duration::from_millis(20));
        std::fs::write(journals.join("Status.json"), format!(r#"{{ "timestamp":"2026-12-20T12:00:00Z", "event":"Status", "Flags":16777216, "Flags2":0, "GuiFocus":0, "Fuel":{{ "FuelMain":{fuel}, "FuelReservoir":0.5 }}, "Balance":5000 }}"#)).unwrap();
    };
    status(30.0);

    let mut settings = test_settings();
    settings.game_graphics.game_folder = game.display().to_string();
    settings.journal_reader.journal_directory = journals.display().to_string();
    let feed = Feed::new(&settings);
    let mut reader = JournalReader::start_with_sinks(journals.clone(), None, None, Sinks { place: Some(feed.place()), alerts: None });
    let mut updater = Updater::default();
    let file = || std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap_or_default();
    let number = |name: &str| {
        let text = file();
        text.lines().find_map(|l| l.strip_prefix(&format!("{name} = "))).map(|v| v.trim().parse::<f32>().unwrap() as i32)
    };
    let bubble = || std::fs::read(game.join(BUBBLE_FILE)).ok();
    // Ticks as the thread does until `done`, or for a while with nothing to wait for.
    let mut run = |what: &str, limit: f32, done: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs_f32(limit);
        while Instant::now() < end {
            tick(&feed, &mut updater);
            if done() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(what.is_empty(), "{what}: {}", file());
    };

    // Off: the switch says so, nothing else of Cuppy's is written, nothing is painted.
    run("the first write", 5.0, &|| number(SWITCH) == Some(0));
    assert_eq!((number(MOOD), number(SAY), bubble()), (None, None, None));

    // On: it starts with nothing said, and with the history read it is idle.
    settings.game_graphics.cuppy.enabled = true;
    settings.game_graphics.cuppy.talk = CuppyTalk::Often;
    feed.set_settings(&settings);
    run("switched on", 5.0, &|| number(SWITCH) == Some(1));
    assert_eq!(number(SAY), Some(0));
    run("the history read", 10.0, &|| number(MOOD) == Some(0));
    assert_eq!((number(SAY), bubble()), (Some(0), None));

    // Fuel under a quarter at a star that gives none.
    status(7.0);
    run("the warning", 10.0, &|| number(SAY) == Some(1));
    assert_eq!(number(MOOD), Some(2), "alert");
    let painted = bubble().expect("the line's picture");
    assert_eq!(painted[painted.len() - 4], 1, "carries the number the values file names");

    // Still low a second later, and the landing is not the first: nothing new.
    status(6.9);
    std::fs::OpenOptions::new().append(true).open(&journal).and_then(|mut f| std::io::Write::write_all(&mut f, landing.as_bytes())).unwrap();
    run("", 3.0, &|| false);
    assert_eq!((number(SAY), bubble().as_ref() == Some(&painted)), (Some(1), true));

    // Off and on again, so the alarm's 20 s and the gap are over; then a first neutron star.
    settings.game_graphics.cuppy.enabled = false;
    feed.set_settings(&settings);
    run("switched off", 5.0, &|| number(SWITCH) == Some(0));
    status(30.0);
    run("refuelled", 5.0, &|| locked(&feed.place).status.fuel_main == 30.0);
    settings.game_graphics.cuppy.enabled = true;
    feed.set_settings(&settings);
    run("on again, with nothing said", 10.0, &|| number(SWITCH) == Some(1) && number(SAY) == Some(0) && number(MOOD) == Some(0));
    std::fs::OpenOptions::new().append(true).open(&journal).and_then(|mut f| std::io::Write::write_all(&mut f, past[2].replace("\"DA\"", "\"N\"").as_bytes())).unwrap();
    run("the first neutron star", 10.0, &|| number(SAY) == Some(2));
    assert_eq!(number(MOOD), Some(1), "happy");
    let second = bubble().unwrap();
    assert_eq!(second[second.len() - 4], 2, "the next number, also after a pause");

    // EDCAS closes: Cuppy goes.
    drop(updater);
    assert_eq!(number(SWITCH), Some(0));
    reader.stop();
    std::fs::remove_dir_all(&game).unwrap();
}

/// The rows of the weather the writer holds or moves, from the file.
#[test]
fn a_storm_comes_up_over_a_planet_without_moving_its_wind() {
    let game = game_folder("ground-tint-weather");
    let mut settings = test_settings();
    settings.game_graphics.planet_clouds = true;
    settings.game_graphics.planet_dust = true;
    settings.game_graphics.game_folder = game.display().to_string();
    let read = |name: &str| value(&std::fs::read_to_string(game.join(PARAMS_FILE)).unwrap(), name);
    let feed = Feed::new(&settings);
    let mut updater = Updater::default();
    let place = |name: &str| Place { body_name: name.to_string(), bodies: vec![six_e(), BodyScan { body_name: "6 f".to_string(), ..six_e() }], ..Default::default() };
    *feed.place().lock().unwrap() = place("6 e");
    let storm_from = |body: &str| crate::weather::tests::storm_start(&BodyScan { body_name: body.to_string(), ..six_e() });
    let start = storm_from("6 e");

    super::tick(&feed, &mut updater, |b| weather::at(b, start - 3600.0));
    let before = ["x515", "z519", "x531", "x503", "y515", "z501"].map(read);
    assert_eq!(read("w625"), 0.0, "no storm yet");
    super::tick(&feed, &mut updater, |b| weather::at(b, start + 3600.0));
    let after = ["x515", "z519", "x531", "x503", "y515", "z501"].map(read);
    // The body's own rows are the weather outside the storm; the patch says where it is and what it does there.
    assert_eq!(after, before, "outside the storm nothing changes");
    let patch = ["x625", "y625", "z625", "w625", "x626", "y626", "z626", "w626"].map(|n| read(n));
    assert!((patch[0] * patch[0] + patch[1] * patch[1] + patch[2] * patch[2] - 1.0).abs() < 1e-3 && (0.2..=0.5).contains(&patch[3]), "{patch:?}");
    assert!(patch[4] > 1.0 && patch[5] > 4.0 && patch[6] > before[1] && (patch[7] - 0.3).abs() < 0.01, "{patch:?}");
    // Inside it the lifted dust stands many times as high and hangs steadier (rows 628 and 629).
    assert!(read("x629") > 4.0 * read("x628") && read("y629") > 2.0 * read("y628"), "{} {} {} {}", read("x628"), read("x629"), read("y628"), read("y629"));

    // Off to another body and back, arrived with the storm there: the wind is still the one outside it.
    feed.place().lock().unwrap().body_name = "6 f".to_string();
    tick(&feed, &mut updater);
    feed.place().lock().unwrap().body_name = "6 e".to_string();
    super::tick(&feed, &mut updater, |b| weather::at(b, start + 3600.0));
    assert_eq!((read("y515"), read("z501")), (before[4], before[5]));

    // With the dust switched off the storm is still there for the clouds, at the same place, and does nothing to dust.
    let with_dust = ["x625", "y625", "z625", "w625", "w626"].map(|n| read(n));
    let mut off = settings.clone();
    off.game_graphics.planet_dust = false;
    feed.set_settings(&off);
    super::tick(&feed, &mut updater, |b| weather::at(b, start + 3600.0));
    assert_eq!(["x625", "y625", "z625", "w625", "w626"].map(|n| read(n)), with_dust);
    assert_eq!((read("x515"), read("x626"), read("y626"), read("x629")), (0.0, 1.0, 1.0, 0.0));
    // And with the clouds off instead, the storm stands where it stood.
    off.game_graphics.planet_dust = true;
    off.game_graphics.planet_clouds = false;
    feed.set_settings(&off);
    super::tick(&feed, &mut updater, |b| weather::at(b, start + 3600.0));
    assert_eq!(["x625", "y625", "z625", "w625"].map(|n| read(n)), [with_dust[0], with_dust[1], with_dust[2], with_dust[3]]);

    drop(updater);
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn the_settings_say_the_weather_at_the_body() {
    let mut journal = JournalData::new();
    journal.bodies.push(six_e());
    journal.bodies.push(BodyScan { exo: None, body_name: "Rock".to_string(), ..six_e() });
    let mut settings = test_settings();
    (settings.game_graphics.planet_clouds, settings.game_graphics.planet_dust) = (true, true);
    let storm = crate::weather::tests::storm_start(&six_e()) + 3600.0;
    let line = |settings: &Settings, journal: &JournalData| GroundTint::weather_status(settings, journal, storm);
    assert_eq!(line(&settings, &journal), "", "not at a body");
    journal.status.body_name = "6 e".to_string();
    // Far from the ground the line says where the storm is; standing there it is the weather.
    let away = line(&settings, &journal);
    let (calm, place) = away.split_once(", a dust storm at ").expect(&away);
    assert!(calm == "Weather now: calm" || calm == "Weather now: windy", "{away}");
    let (lat, lon) = place.trim_end_matches('°').split_once("° / ").expect(&away);
    (journal.status.latitude, journal.status.longitude) = (lat.parse().ok(), lon.parse().ok());
    assert_eq!(line(&settings, &journal), "Weather now: dust storm");
    settings.game_graphics.planet_clouds = false;
    assert_eq!(line(&settings, &journal), "Weather now: dust storm", "the dust alone");
    settings.game_graphics.planet_dust = false;
    assert_eq!(line(&settings, &journal), "", "both off");
    settings.game_graphics.planet_dust = true;
    journal.status.body_name = "Rock".to_string();
    assert_eq!(line(&settings, &journal), "", "no air");
}

/// A developer's tool, not a check: with `EDCAS_EFFECTS_JOURNAL` set to a journal file, lists the bodies of the
/// system that file ends in with what the planet effects would draw there now (clouds, deep haze, dust,
/// weather, aurora), one line a body with air, so a place to test them can be picked while exploring.
#[test]
fn what_a_journals_last_system_would_show() {
    let Ok(path) = std::env::var("EDCAS_EFFECTS_JOURNAL") else { return };
    let mut journal = JournalData::new();
    for line in std::fs::read_to_string(&path).expect("the journal").lines() {
        journal.process_line(line);
    }
    let lists: [&[BodyScan]; 1] = [&journal.bodies];
    println!("SYSTEM {}", journal.current_system.as_ref().map(|s| s.name.as_str()).unwrap_or("?"));
    for body in journal.bodies.iter().filter(|b| weather::has_air(b)) {
        let forecast = planet_clouds::for_body(body, 1.0);
        let dust = planet_dust::for_body(body, 1.0);
        let weather = weather::at(body, weather::now());
        let aurora = aurora::for_body(body, &lists, forecast.clouds.scale_height_m, 1.0);
        println!(
            "BODY {} | {:.0} ls | {:.2} g | {} | clouds {:.2} | deep haze {:.2} | dust {:.2} haze {:.3} | {} | aurora {:.2}",
            body.body_name,
            body.distance_from_arrival_ls,
            body.surface_gravity / 9.81,
            if body.landable { "landable" } else { "no landing" },
            forecast.clouds.coverage,
            forecast.clouds.haze.depth,
            dust.strength,
            dust.haze,
            weather.status(None, storm_turn(Some(body), &weather)),
            aurora.strength,
        );
    }
}
