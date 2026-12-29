use super::*;
use crate::journal_reader::{AtmosphereGas, ExoScan};

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn ice(name: &str) -> &'static Ice {
    ICES.iter().find(|i| i.name == name).unwrap()
}

/// The forecast with the gravity unknown (today's opacity).
fn sky(gases: &[(&str, f32)], pressure: f32, kelvin: f32, strength: f32) -> Forecast {
    forecast(&Air::new(gases, pressure, kelvin), strength)
}

/// The forecast at a gravity in g.
fn sky_g(gases: &[(&str, f32)], pressure: f32, kelvin: f32, gravity_g: f32, strength: f32) -> Forecast {
    forecast(&Air::new(gases, pressure, kelvin).with_gravity(gravity_g * 9.81), strength)
}

/// The vertical optical depth through a dense patch a slab alpha stands for, at the default strength.
fn depth_70(slab: f32, strength: f32) -> f64 {
    -(1.0 - f64::from(slab) * 0.7 / f64::from(strength)).ln()
}

/// Hegoea XL-K c22-8 6 e from its scan: pure CO2, 804.6 Pa, 156.03 K, 0.643 m/s².
const SIX_E: (f32, f32, f32) = (804.617_98, 156.032_67, 0.643_268);

#[test]
fn frost_points_follow_clausius_clapeyron() {
    // CO2 at 570 Pa: 1/Tf = 1/216.58 - (8.314/25200) ln(570/518000)
    //   = 4.6172e-3 + 3.2992e-4 * 6.8118 = 6.8647e-3 -> 145.7 K.
    assert!(near(ice("CarbonDioxide").frost_point(570.0).unwrap(), 145.67, 0.05));
    // At its triple point pressure a gas freezes at its triple point.
    assert!(near(ice("Water").frost_point(611.66).unwrap(), 273.16, 1e-9));
    // Water at 0.18 Pa: 1/Tf = 1/273.16 + (8.314/51000) * 8.1307 = 4.9862e-3 -> 200.6 K.
    assert!(near(ice("Water").frost_point(0.18).unwrap(), 200.55, 0.05));
    // The vapour pressure is the same curve read the other way.
    let co2 = ice("CarbonDioxide");
    assert!(near(co2.vapour_pressure(co2.frost_point(570.0).unwrap()), 570.0, 1e-6));
}

/// What a worked example must come to.
#[derive(Debug)]
enum Expect {
    Clear(NoClouds),
    /// The regime, whether it fogs up, whether a second (high) layer is decided.
    Clouds(Regime, bool, bool),
}

/// One worked example: its number, its air (gases, Pa, K, gravity in g) and what it must come to.
type Example = (u8, &'static [(&'static str, f32)], f32, f32, f32, Expect);

/// CLOUDS-GRADE.md's twenty worked examples (gravity in g; 6 e from its scan: the grade's 0.13 g
/// was not its own; 11, 12, 13, 16, 19 from the grade's scale heights; 17 and 18 0.3 g), and
/// two veils from the journals (21, 22).
fn worked_examples() -> [Example; 22] {
    use Expect::{Clear, Clouds};
    use NoClouds::{NothingFreezes, TooWarm};
    use Regime::{Buffered, High, Veil};
    let six_g = SIX_E.2 / 9.81;
    [
        (1, &[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, Clouds(High, false, false)),
        (2, &[("CarbonDioxide", 99.97), ("Water", 0.03)], 608.0, 210.0, 0.38, Clouds(Buffered, true, true)),
        (3, &[("CarbonDioxide", 100.0)], SIX_E.0, SIX_E.1, six_g, Clouds(Buffered, true, false)),
        (4, &[("CarbonDioxide", 100.0)], 5000.0, 500.0, 0.5, Clear(TooWarm)),
        (5, &[("SulphurDioxide", 100.0)], 101.0, 150.0, 0.18, Clouds(Buffered, true, false)),
        (6, &[("SulphurDioxide", 100.0)], 1000.0, 250.0, 0.3, Clouds(High, false, false)),
        (7, &[("Nitrogen", 100.0)], 1000.0, 50.0, 0.1, Clouds(Buffered, true, false)),
        // Methane freezes at 59.4 K, under the cold side's 63 K: no veil (its haze is phase 7's).
        (8, &[("Nitrogen", 98.0), ("Methane", 2.0)], 1000.0, 90.0, 0.1, Clear(TooWarm)),
        (9, &[("Methane", 100.0)], 1000.0, 90.0, 0.15, Clouds(Buffered, true, false)),
        (10, &[("Ammonia", 100.0)], 1000.0, 180.0, 0.3, Clouds(Buffered, true, false)),
        (11, &[("Helium", 100.0)], 5000.0, 150.0, 0.3, Clear(NothingFreezes)),
        (12, &[("Neon", 100.0)], 5000.0, 40.0, 0.1, Clear(TooWarm)),
        (13, &[("Neon", 100.0)], 5000.0, 25.0, 0.1, Clouds(Buffered, true, false)),
        (14, &[("Water", 100.0)], 1000.0, 280.0, 0.5, Clouds(Buffered, true, false)),
        (15, &[("Water", 100.0)], 5000.0, 400.0, 0.5, Clear(TooWarm)),
        (16, &[("Argon", 85.0), ("Nitrogen", 10.0), ("Methane", 5.0)], 2000.0, 200.0, 0.3, Clear(TooWarm)),
        (17, &[("CarbonDioxide", 100.0)], 10_132.5, 280.0, 0.3, Clear(TooWarm)),
        (18, &[("SulphurDioxide", 100.0)], 10_132.5, 320.0, 0.3, Clear(TooWarm)),
        (19, &[("Oxygen", 100.0)], 1000.0, 120.0, 0.2, Clear(TooWarm)),
        (20, &[("CarbonDioxide", 100.0)], 10_000.0, 250.0, 2.0, Clouds(High, false, false)),
        // Kongga 2: sulphur dioxide over carbon dioxide; Blae Drye LC-S d5-13 AB 1 g: a trace of CO2 in argon.
        (21, &[("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)], 605.0, 209.4, 4.18 / 9.81, Clouds(Veil, true, true)),
        (22, &[("Argon", 99.42), ("CarbonDioxide", 0.58)], 223.0, 151.8, 3.31 / 9.81, Clouds(Veil, true, false)),
    ]
}

#[test]
fn the_worked_examples_of_the_grade_come_out_as_the_report_has_them() {
    use Expect::{Clear, Clouds};
    use Regime::{Buffered, High, Veil};
    for (n, gases, pressure, kelvin, g, expect) in worked_examples() {
        let f = sky_g(gases, pressure, kelvin, g, 0.7);
        let c = f.clouds;
        match expect {
            Clear(reason) => assert_eq!((f.source, c.coverage, c.fog), (Err(reason), 0.0, 0.0), "example {n}: {f:?}"),
            Clouds(regime, fog, high) => {
                assert_eq!((f.regime, c.fog > 0.0, f.high.is_some()), (Some(regime), fog, high), "example {n}: {f:?}");
                let ((least, most), _) = regime.drawn_depth();
                let tau = depth_70(c.slab_opacity, 0.7);
                assert!(tau >= f64::from(least) - 1e-3 && tau <= f64::from(most) + 1e-3, "example {n}: tau {tau}, {f:?}");
                let cover = f64::from(c.coverage);
                let (low, high_cover) = match regime {
                    Buffered => (0.02, 0.28),
                    Veil => (0.10, 0.28),
                    High => HIGH_COVER,
                };
                assert!(cover >= low - 1e-6 && cover <= high_cover + 1e-6, "example {n}: cover {cover}, {f:?}");
                if let Some(h) = f.high {
                    assert!(f64::from(h.coverage) >= HIGH_COVER.0 - 1e-6 && f64::from(h.coverage) <= HIGH_COVER.1 + 1e-6 && depth_70(h.opacity, 0.7) <= 0.30 + 1e-3, "example {n}: {h:?}");
                }
            }
        }
    }
}

#[test]
fn six_e_keeps_what_was_tuned_in_game() {
    // Before (client 0.43.121) at strength 72 %: x503 0.252, thin x504 0.0941, slab 0.3138,
    // z503 0.239, z505 0.1, x507 0.0998. Within 10 % now, with its gravity and without.
    let (p, t, g) = SIX_E;
    for f in [forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72), sky(&[("CarbonDioxide", 100.0)], p, t, 0.72)] {
        let c = f.clouds;
        assert_eq!(f.regime, Some(Regime::Buffered));
        for (now, before) in [(c.coverage, 0.252), (c.opacity, 0.0941), (c.slab_opacity, 0.3138), (c.height, 0.239), (c.thickness, 0.1), (c.fog, 0.0998)] {
            assert!(near(f64::from(now), before, 0.1 * before), "{now} against {before}: {c:?}");
        }
        assert!(near(f.source.unwrap().1, 0.127, 0.001));
        assert_eq!(f.summary(), "Clouds: carbon dioxide ice, low stratocumulus-like deck, widespread, with ground fog");
    }
    // Without its gravity the opacity is exactly today's: log10(804.6) / 4 * 0.72 * 0.18.
    let c = sky(&[("CarbonDioxide", 100.0)], p, t, 0.72).clouds;
    assert!(near(c.opacity.into(), 0.7264 * 0.72 * 0.18, 1e-4), "{c:?}");
}

#[test]
fn the_main_gas_high_clouds_are_seen_by_day() {
    // Slege ZL-I b43-1 2: argon, 1097.7 Pa, 85.27 K, 2.19 m/s²; argon freezes at 60.8 K there, 24.5 K
    // under the surface. The level the owner chose on this body (2026-11-12): cover 10.6 %, a slab alpha
    // of 0.21 at 70 %; before it 5.8 % and 0.074, of which nothing was seen by day.
    let c = sky_g(&[("Argon", 100.0)], 1097.7366, 85.266, 2.190548 / 9.81, 0.7).clouds;
    assert!(near(c.coverage.into(), 0.106, 0.002) && near(c.slab_opacity.into(), 0.207, 0.004), "{c:?}");
    // Long smooth filaments, finer than the other layers' clouds (the owner's choice "C1", 2026-11-13).
    assert_eq!((c.size, c.waves), (12.0, [0.0; 2]));
}

#[test]
fn the_same_air_holds_less_cloud_under_more_gravity() {
    // Example 20: CO2 10 kPa at 250 K, 81 K above its frost point: the main gas's high clouds. The
    // column p / g is twenty times smaller at 2 g than at 0.1 g.
    let heavy = sky_g(&[("CarbonDioxide", 100.0)], 10_000.0, 250.0, 2.0, 0.7).clouds;
    let light = sky_g(&[("CarbonDioxide", 100.0)], 10_000.0, 250.0, 0.1, 0.7).clouds;
    assert!(heavy.slab_opacity < light.slab_opacity, "{heavy:?} {light:?}");
    assert!(depth_70(light.slab_opacity, 0.7) <= 0.3 + 1e-6);
    // A buffered world too: 6 e's air at Mars's gravity is thinner than at its own.
    let (p, t, g) = SIX_E;
    let own = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.7).clouds;
    let mars = sky_g(&[("CarbonDioxide", 100.0)], p, t, 0.38, 0.7).clouds;
    assert!(mars.slab_opacity < own.slab_opacity, "{mars:?} {own:?}");
}

#[test]
fn hot_worlds_are_clear_and_the_gate_is_ninety_kelvin() {
    // Example 15: water 5 kPa at 400 K, 98 K above its frost point (m 0.61 < 1 let it through before).
    assert_eq!(sky(&[("Water", 100.0)], 5000.0, 400.0, 1.0).source, Err(NoClouds::TooWarm));
    // Water 2000 Pa freezes at 288.4 K (droplets: above its triple point). At 370 K that is 81.6 K
    // under the ground: high water clouds; at 380 K, 91.6 K: clear.
    let f = sky(&[("Water", 100.0)], 2000.0, 370.0, 1.0);
    assert_eq!((f.source.unwrap().0, f.regime), ("water clouds", Some(Regime::High)));
    assert_eq!(f.summary(), "Clouds: water clouds, thin high clouds, faint", "droplets get no ice name");
    assert_eq!(sky(&[("Water", 100.0)], 2000.0, 380.0, 1.0).source, Err(NoClouds::TooWarm));
    assert_eq!(sky(&[("Water", 100.0)], 2000.0, 380.0, 1.0).summary(), "No clouds: too warm for any gas to freeze");
}

#[test]
fn a_mars_like_sky_has_high_faint_carbon_dioxide_clouds() {
    // CO2 95 % of 600 Pa = 570 Pa -> Tf 145.67 K; surface 210 K, top 126 K:
    // m = (210 - 145.67) / 84 = 0.766, 64.3 K above: the main gas's high clouds.
    let f = sky_g(&[("CarbonDioxide", 95.0), ("Nitrogen", 5.0)], 600.0, 210.0, 0.38, 1.0);
    let (label, m) = f.source.unwrap();
    assert_eq!((label, f.regime), ("carbon dioxide ice", Some(Regime::High)));
    assert!(near(m, 0.766, 0.002), "{m}");
    let c = f.clouds;
    // Cover 0.055 + 0.055 * (90 - 64.3) / 70 = 0.075; height 0.15 + 0.7 * 0.766 = 0.686.
    assert!(near(c.coverage.into(), 0.075, 0.001), "{c:?}");
    assert!(near(c.height.into(), 0.686, 0.002), "{c:?}");
    assert!(near(c.streaks.into(), 0.906, 0.002), "{c:?}");
    assert!(depth_70(c.slab_opacity, 1.0) >= 0.12 - 1e-6 && depth_70(c.slab_opacity, 1.0) <= 0.30 + 1e-6, "{c:?}");
    assert_eq!((c.size, c.brightness, c.glow, c.iridescence, c.fog), (12.0, 0.8, 1.0, 0.5, 0.0));
    assert_eq!(f.summary(), "Clouds: carbon dioxide ice, noctilucent-type high clouds, faint");
    // Without its gravity the opacity is that of the partial pressure (0.345), held under the regime's 0.30.
    let c = sky(&[("CarbonDioxide", 95.0), ("Nitrogen", 5.0)], 600.0, 210.0, 1.0).clouds;
    assert!(near(depth_70(c.slab_opacity, 1.0), 0.30, 1e-4), "{c:?}");
}

#[test]
fn a_trace_of_water_makes_the_low_clouds_and_the_carbon_dioxide_the_high_ones() {
    // Water 0.03 % of 600 Pa = 0.18 Pa -> Tf 200.55 K: 9.45 K above, buffered, m = 9.45 / 84 = 0.1125.
    let f = sky(&[("CarbonDioxide", 95.0), ("Water", 0.03), ("Nitrogen", 4.97)], 600.0, 210.0, 1.0);
    let (label, m) = f.source.unwrap();
    assert_eq!((label, f.regime), ("water ice", Some(Regime::Buffered)));
    assert!(near(m, 0.1125, 0.002), "{m}");
    let c = f.clouds;
    // coverage 0.15 + 0.55 * 0.8875 = 0.638, times the trace factor
    // sqrt(0.0003) + 0.3 = 0.317 -> 0.202, times 0.40 = 0.081; height 0.15 + 0.7 * 0.1125 = 0.229
    assert!(near(c.coverage.into(), 0.202 * 0.40, 0.002), "{c:?}");
    assert!(near(c.height.into(), 0.229, 0.002), "{c:?}");
    assert_eq!((c.glow, c.iridescence), (0.3, 0.0), "low and not carbon dioxide");
    // Gravity unknown: today's opacity, log10(0.18) / 4 floored at 0.15, times 0.18 = 0.027.
    assert!(near(c.opacity.into(), 0.15 * 0.18, 1e-6), "{c:?}");
    // The carbon dioxide, 64.3 K above its frost point, is the second layer.
    let high = f.high.unwrap();
    assert_eq!(high.label, "carbon dioxide ice");
    assert!(near(high.margin_k, 64.33, 0.05) && near(high.coverage.into(), 0.075, 0.001), "{high:?}");
    assert_eq!(
        f.summary(),
        "Clouds: water ice, low stratocumulus-like deck, sparse, with ground fog; above: carbon dioxide ice, noctilucent-type high clouds, faint"
    );
}

#[test]
fn a_trace_gas_that_freezes_at_the_cold_side_makes_a_thin_veil() {
    // Kongga 2: SO2 41.65 % of 605 Pa freezes at 180.3 K, 29.1 K under a 209.4 K ground and over the
    // cold side's 146.6 K: a veil. Saturated over (180.3 - 146.6) / (189.4 - 146.6) = 0.79 of the
    // range: cover 0.10 + 0.18 * 0.79 = 0.242.
    let gases = [("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)];
    let f = sky_g(&gases, 605.0, 209.4, 4.18 / 9.81, 0.7);
    assert_eq!((f.source.unwrap().0, f.regime), ("sulphur dioxide ice", Some(Regime::Veil)));
    assert!(near(f.clouds.coverage.into(), 0.242, 0.003), "{:?}", f.clouds);
    assert_eq!(
        f.summary(),
        "Clouds: sulphur dioxide ice, cirrus-like veil, widespread, with ground fog; above: carbon dioxide ice, noctilucent-type high clouds, faint"
    );
    // Warmer, the SO2 freezes under the cold side (T_f 180.3 < 0.7 * 260 = 182): no veil, and the
    // CO2 is 96 K above its own frost point: clear.
    assert_eq!(sky_g(&gases, 605.0, 260.0, 0.43, 0.7).source, Err(NoClouds::TooWarm));
    // A trace barely saturated at the cold side covers least: Blae Drye LC-S d5-13 AB 1 g.
    let f = sky_g(&[("Argon", 99.42), ("CarbonDioxide", 0.58)], 223.0, 151.8, 3.31 / 9.81, 0.7);
    assert_eq!(f.regime, Some(Regime::Veil));
    assert!(f.clouds.coverage < 0.15, "{:?}", f.clouds);
    // A veil holds more cloud the more vapour it has.
    let thin = sky_g(&[("Argon", 99.42), ("CarbonDioxide", 0.58)], 223.0, 151.8, 3.31 / 9.81, 0.7);
    let thick = sky_g(&[("Argon", 97.0), ("CarbonDioxide", 3.0)], 223.0, 151.8, 3.31 / 9.81, 0.7);
    assert_eq!((thin.regime, thick.regime), (Some(Regime::Veil), Some(Regime::Veil)));
    assert!(thin.clouds.slab_opacity < thick.clouds.slab_opacity, "{thin:?} {thick:?}");
}

#[test]
fn neon_this_cold_and_thin_is_too_warm_to_freeze() {
    // Neon 2000 Pa: 1/Tf = 1/24.56 - (8.314/2050) ln(2000/43370)
    //   = 0.040717 + 4.0556e-3 * 3.0768 = 0.053195 -> 18.8 K. Surface 40 K, top 24 K:
    // m = (40 - 18.8) / 16 = 1.33 >= 1: the air never gets cold enough.
    assert!(near(ice("Neon").frost_point(2000.0).unwrap(), 18.80, 0.05));
    let f = sky(&[("Neon", 100.0)], 2000.0, 40.0, 1.0);
    assert_eq!(f.source, Err(NoClouds::TooWarm));
    assert_eq!(f.clouds.coverage, 0.0);
    // Colder (25 K, top 15 K): m = (25 - 18.8) / 10 = 0.62 -> clouds.
    let f = sky(&[("Neon", 100.0)], 2000.0, 25.0, 1.0);
    let (label, m) = f.source.unwrap();
    assert_eq!(label, "neon ice");
    assert!(near(m, 0.62, 0.005), "{m}");
}

#[test]
fn gases_that_never_freeze_and_hot_air_make_no_clouds() {
    let f = sky(&[("Helium", 100.0)], 5000.0, 100.0, 1.0);
    assert_eq!(f.source, Err(NoClouds::NothingFreezes));
    assert_eq!(sky(&[("Hydrogen", 50.0), ("Iron", 50.0)], 5000.0, 100.0, 1.0).source, Err(NoClouds::NothingFreezes));
    // SO2 1000 Pa -> Tf 192.7 K; surface 400 K, top 240 K: m = 1.3.
    let f = sky(&[("SulphurDioxide", 100.0)], 1000.0, 400.0, 1.0);
    assert_eq!(f.source, Err(NoClouds::TooWarm));
    assert_eq!(f.summary(), "No clouds: too warm for any gas to freeze");
    // A share under 0.01 % isn't a cloud maker, and zero pressure is airless.
    assert_eq!(sky(&[("Water", 0.005)], 600.0, 210.0, 1.0).source, Err(NoClouds::NothingFreezes));
    assert_eq!(sky(&[("Water", 100.0)], 0.0, 210.0, 1.0).source, Err(NoClouds::Airless));
}

#[test]
fn a_cold_nitrogen_sky_is_buffered() {
    // N2 3000 Pa: Tf 56.43 K; surface 70 K, top 42 K: m = 13.57 / 28 = 0.485, 13.6 K above: buffered.
    let f = sky(&[("Nitrogen", 100.0)], 3000.0, 70.0, 1.0);
    let (label, m) = f.source.unwrap();
    assert_eq!((label, f.regime), ("nitrogen ice", Some(Regime::Buffered)));
    assert!(near(ice("Nitrogen").frost_point(3000.0).unwrap(), 56.43, 0.05));
    assert!(near(m, 0.485, 0.002), "{m}");
    assert_eq!(f.clouds.iridescence, 0.0);
    assert_eq!(f.clouds.glow, 0.3, "height 0.49 is not above 0.5");
    // opacity (gravity unknown): log10(3000) / 4 = 0.8693 -> capped at 0.8, times the 50 % strength and 0.18 = 0.072.
    let half = sky(&[("Nitrogen", 100.0)], 3000.0, 70.0, 0.5);
    assert!(near(half.clouds.opacity.into(), 0.4 * 0.18, 1e-6), "{:?}", half.clouds);
}

#[test]
fn gases_freezing_at_the_surface_give_a_low_fog() {
    // Water 100 % of 600 Pa -> Tf 273.2 K; surface 200 K: m < 0.
    let f = sky(&[("Water", 100.0)], 600.0, 200.0, 1.0);
    let (label, m) = f.source.unwrap();
    assert_eq!(label, "water ice");
    assert!(m < 0.0);
    let c = f.clouds;
    assert_eq!((c.coverage, c.height, c.streaks, c.glow, c.iridescence), (0.5 * 0.40, 0.1, 0.3, 0.3, 0.0));
    assert_eq!(f.summary(), "Clouds: water ice, low stratocumulus-like deck, widespread, with ground fog");
    // With the fog off (the setting, ground_tint) the words leave it out.
    let mut off = f;
    off.clouds.fog = 0.0;
    assert_eq!(off.summary(), "Clouds: water ice, low stratocumulus-like deck, widespread");
}

#[test]
fn no_summary_names_a_cloud_the_physics_forbids() {
    // CLOUD-TYPES-THIN-ATMOSPHERES.md §8: towers, rain decks and their features need dense, moist
    // air. Whole words, so the stratocumulus-like deck passes and a cumulus would not.
    const FORBIDDEN: [&str; 7] = ["cumulus", "cumulonimbus", "nimbostratus", "anvil", "rain", "drizzle", "pyrocumulus"];
    let mut summaries: Vec<String> =
        worked_examples().into_iter().map(|(_, gases, p, t, g, _)| sky_g(gases, p, t, g, 0.7).summary()).collect();
    // And the forms the examples lack: droplets low and high, a smooth veil, a veil of droplets' gas as ice.
    summaries.push(sky(&[("Water", 100.0)], 2000.0, 300.0, 1.0).summary());
    summaries.push(sky(&[("Water", 100.0)], 2000.0, 370.0, 1.0).summary());
    summaries.push(sky_g(&[("Nitrogen", 98.5), ("Water", 1.5)], 2000.0, 280.0, 0.5, 0.7).summary());
    summaries.push(sky_g(&[("Nitrogen", 99.5), ("Water", 0.5)], 2000.0, 280.0, 0.5, 0.7).summary());
    for summary in &summaries {
        let lower = summary.to_lowercase();
        let words: Vec<&str> = lower.split(|c: char| !c.is_alphabetic()).collect();
        for name in FORBIDDEN {
            assert!(!words.contains(&name), "{summary:?} names {name}");
        }
    }
    // Every layer is named by the catalogue: a deck, a veil or high clouds.
    for summary in summaries.iter().filter(|s| s.starts_with("Clouds:")) {
        assert!(["deck", "veil", "high clouds"].iter().any(|w| summary.contains(w)), "{summary}");
    }
}

#[test]
fn a_broad_slow_veil_of_water_ice_is_the_smooth_one() {
    // Water 1.5 % of 2 kPa (30 Pa) freezes at 240.8 K, 39.2 K under a 280 K ground and over the cold
    // side's 196 K: a veil, saturated over (240.8 - 196) / (260 - 196) = 0.70 of the range (cover
    // 0.226), its wind 20 + 20 * 19.2 / 70 = 25.5 m/s, in the lower third (up to 26.7).
    let f = sky_g(&[("Nitrogen", 98.5), ("Water", 1.5)], 2000.0, 280.0, 0.5, 0.7);
    assert_eq!((f.regime, f.droplets, f.smooth_veil), (Some(Regime::Veil), false, true), "{f:?}");
    assert!(near(f.clouds.coverage.into(), 0.226, 0.003) && near(f.clouds.wind_ms.into(), 25.5, 0.1), "{:?}", f.clouds);
    assert!(f.summary().starts_with("Clouds: water ice, cirrostratus-like veil, "), "{}", f.summary());
    // Drawn as a sheet with the 22 degree halo.
    assert_eq!((f.clouds.smooth, f.clouds.halo), (1.0, 1.0));
    // A third of that water (10 Pa, 230.9 K): faster and sparser, the streaky one.
    let f = sky_g(&[("Nitrogen", 99.5), ("Water", 0.5)], 2000.0, 280.0, 0.5, 0.7);
    assert_eq!((f.regime, f.smooth_veil), (Some(Regime::Veil), false), "{f:?}");
    assert!(f.summary().starts_with("Clouds: water ice, cirrus-like veil, "), "{}", f.summary());
    assert_eq!((f.clouds.smooth, f.clouds.halo), (0.0, 0.0));
    // Carbon dioxide ice makes no smooth veil (its halo angles are not known): Kongga 2's SO2 neither.
    let f = sky_g(&[("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)], 605.0, 209.4, 4.18 / 9.81, 0.7);
    assert!(!f.smooth_veil);
}

/// The settings line of each worked example (`cargo test -p edcas-client --lib summaries -- --nocapture`).
#[test]
fn summaries_of_the_worked_examples() {
    for (n, gases, p, t, g, _) in worked_examples() {
        println!("{n:>2}: {}", sky_g(gases, p, t, g, 0.7).summary());
    }
}

#[test]
fn a_warm_thin_water_world_has_droplets_not_ice() {
    // Water 2000 Pa: 1/Tf = 1/273.16 - (8.314/51000) ln(2000/611.66) = 3.4677e-3 -> 288.4 K,
    // above the triple point 273.16 K. Surface 300 K, top 180 K: m = 11.6 / 120 = 0.097, buffered.
    let f = sky(&[("Water", 100.0)], 2000.0, 300.0, 1.0);
    let (label, m) = f.source.unwrap();
    assert_eq!(label, "water clouds");
    assert!(near(m, 0.097, 0.005), "{m}");
    // Below the triple point (100 Pa -> 252.8 K) it is ice.
    assert_eq!(sky(&[("Water", 100.0)], 100.0, 260.0, 1.0).source.unwrap().0, "water ice");
}

#[test]
fn a_trace_gas_covers_less_of_the_sky_down_to_the_fog() {
    // Water 1 % of 60000 Pa = 600 Pa -> Tf 273.2 K; surface 200 K: fog, 0.5 * (0.1 + 0.3) = 0.2, times 0.40 = 0.08.
    let f = sky(&[("Water", 1.0), ("Helium", 99.0)], 60_000.0, 200.0, 1.0);
    assert!(f.source.unwrap().1 < 0.0);
    assert!(near(f.clouds.coverage.into(), 0.2 * 0.40, 0.001), "{:?}", f.clouds);
    // From about half the air (sqrt(0.7) + 0.3 > 1) the cover is the full 0.5 * 0.40 = 0.2.
    let f = sky(&[("Water", 70.0), ("Helium", 30.0)], 1500.0, 200.0, 1.0);
    assert!(near(f.clouds.coverage.into(), 0.5 * 0.40, 0.001), "{:?}", f.clouds);
}

#[test]
fn no_clouds_write_their_switches_and_the_bodys_rows() {
    // x507 too, so the fog of the last planet doesn't stay on an airless one; and the body's
    // radius and air (0 where unknown), so the last planet's don't stay either.
    let none = vec![("x503", "0.000".to_string()), ("x507", "0.000".to_string()), ("x521", "0.000".to_string()), ("y502", "0".to_string()), ("x550", "0.0000".to_string()), ("y550", "0.0000".to_string()), ("z550", "0.0000".to_string()), ("w550", "0.0000".to_string()), ("w507", "0".to_string()), ("z502", "0".to_string()), ("x618", "1.000".to_string()), ("y618", "0.000".to_string()), ("z618", "0.000".to_string()), ("w618", "0.000".to_string()), ("x619", "0.000".to_string()), ("y619", "0.000".to_string()), ("z619", "0.000".to_string()), ("w619", "1".to_string()), ("x522", "0.000".to_string())];
    assert_eq!(Clouds::NONE.assignments(), none);
    let names: Vec<_> = sky(&[("Nitrogen", 100.0)], 3000.0, 70.0, 1.0).clouds.assignments().iter().map(|(n, _)| *n).collect();
    assert_eq!(names, ["x503", "y503", "z503", "w503", "x504", "y504", "w504", "z505", "x501", "y501", "z501", "w501", "x502", "y502", "z502", "x550", "y550", "z550", "w550", "x507", "w507", "y507", "x508", "z508", "x509", "w509", "x521", "y521", "z521", "w521", "x529", "y529", "z529", "w529", "x530", "y530", "z530", "w530", "x618", "y618", "z618", "w618", "x619", "y619", "z619", "w619", "x522"]);
}

#[test]
fn the_fog_comes_from_the_cold_side() {
    // Water 100 % of 600 Pa on a 200 K ground: it freezes at the surface, share 1: 0.24 * strength.
    let f = sky(&[("Water", 100.0)], 600.0, 200.0, 1.0);
    assert!(f.source.unwrap().1 < 0.0);
    assert!(near(f.clouds.fog.into(), 0.24, 1e-6), "{:?}", f.clouds);
    let half = sky(&[("Water", 100.0)], 600.0, 200.0, 0.5).clouds;
    assert!(near(half.fog.into(), 0.12, 1e-6), "{half:?}");
    // The Mars-like sky's CO2 is 64 K above its frost point, past the main gas's 30: no fog.
    assert_eq!(sky(&[("CarbonDioxide", 95.0), ("Nitrogen", 5.0)], 600.0, 210.0, 1.0).clouds.fog, 0.0);
    // Example 9, methane at 90 K, 14.6 K above: fog now (m 0.41 was past the old 0.3).
    // (1 - 14.6 / 30)² = 0.263, times 0.24 * 0.7 = 0.044.
    let ch4 = sky(&[("Methane", 100.0)], 1000.0, 90.0, 0.7).clouds;
    assert!(near(ch4.fog.into(), 0.044, 0.001), "{ch4:?}");
    // The cold nitrogen sky, 13.6 K above: (1 - 13.6 / 30)² * 0.24 = 0.072.
    assert!(near(sky(&[("Nitrogen", 100.0)], 3000.0, 70.0, 1.0).clouds.fog.into(), 0.072, 0.001));
}

#[test]
fn the_fog_of_6_e_is_within_a_tenth_of_the_x7_that_looked_right() {
    // Hegoea XL-K c22-8 6 e: pure CO2, 804.6 Pa, 156.03 K. Tf 148.1 K, 7.93 K above:
    // (1 - 7.93 / 30)² = 0.541, times 0.72 times 0.24 = 0.0935 (0.10 tuned).
    let (p, t, _) = SIX_E;
    let f = sky(&[("CarbonDioxide", 100.0)], p, t, 0.72);
    assert!(near(f.source.unwrap().1, 0.127, 0.001));
    assert!(near(f.clouds.fog.into(), 0.0935, 0.001), "{:?}", f.clouds);
    // On a 180 K ground the same air is 31.9 K above: no fog.
    let warm = sky(&[("CarbonDioxide", 100.0)], p, 180.0, 0.72);
    assert!(warm.clouds.coverage > 0.0 && warm.clouds.fog == 0.0, "{:?}", warm.clouds);
}

#[test]
fn a_trace_gas_makes_less_fog_and_a_locked_body_more() {
    // The trace of water over carbon dioxide: 9.45 K above, of the cold side's 63 K:
    // (1 - 9.45 / 63)² = 0.7225, abundance 0.317, times 0.24.
    let f = sky(&[("CarbonDioxide", 95.0), ("Water", 0.03), ("Nitrogen", 4.97)], 600.0, 210.0, 1.0);
    assert!(near(f.clouds.fog.into(), 0.7225 * 0.317 * 0.24, 0.001), "{:?}", f.clouds);
    // The same gas as the whole air freezes at the ground: 0.24.
    let full = sky(&[("Water", 100.0)], 600.0, 210.0, 1.0).clouds.fog;
    assert!(full > 3.0 * f.clouds.fog, "{full}");
    // Tidally locked: 1.5 times, at most the full 0.24 * strength.
    let (p, t, g) = SIX_E;
    let turning = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds.fog;
    let locked = forecast(&Air { tidal_lock: true, ..Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g) }, 0.72).clouds.fog;
    assert!(near(locked.into(), 1.5 * f64::from(turning), 1e-6), "{locked} {turning}");
    let water = forecast(&Air { tidal_lock: true, ..Air::new(&[("Water", 100.0)], 600.0, 200.0) }, 1.0).clouds.fog;
    assert!(near(water.into(), 0.24, 1e-6), "{water}");
}

#[test]
fn the_fog_and_the_radius_are_written_after_the_clouds() {
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    let mut c = sky(&[("CarbonDioxide", 100.0)], 804.6, 156.03, 0.72).clouds;
    c.radius_m = 564_697.0;
    assert_eq!((get(&c, "x507").as_str(), get(&c, "w507").as_str()), ("0.094", "564697"), "{c:?}");
    // The fog setting (see ground_tint) zeroes the density, the radius stays.
    c.fog = 0.0;
    assert_eq!((get(&c, "x507").as_str(), get(&c, "w507").as_str()), ("0.000", "564697"), "{c:?}");
}

#[test]
fn the_fog_depth_the_edge_softness_and_the_frost_start_at_the_shaders_defaults() {
    let mut c = sky(&[("CarbonDioxide", 100.0)], 804.6, 156.03, 0.72).clouds;
    c.radius_m = 564_697.0;
    let get = |name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!((get("y507").as_str(), get("x508").as_str(), get("x509").as_str()), ("800", "0.500", "1.000"), "{c:?}");
    assert_eq!((get("x507").as_str(), get("z505").as_str()), ("0.094", "0.100"), "{c:?}");
}

#[test]
fn the_slab_is_thinner_up_high_and_thicker_in_fog() {
    // Mid height: N2 at m 0.485. High: the Mars-like sky (m 0.766). Fog: water on a 200 K ground.
    assert_eq!(sky(&[("Nitrogen", 100.0)], 3000.0, 70.0, 1.0).clouds.thickness, 0.1);
    let high = sky(&[("CarbonDioxide", 95.0), ("Nitrogen", 5.0)], 600.0, 210.0, 1.0);
    assert_eq!(high.clouds.thickness, 0.06);
    assert_eq!(sky(&[("Water", 100.0)], 600.0, 200.0, 1.0).clouds.thickness, 0.2);
}

#[test]
fn the_slab_opacity_is_the_thin_one_scaled() {
    // A buffered CO2 world of unknown gravity: pure CO2 at 600 Pa, 160 K. log10(600) / 4 = 0.6945,
    // times 0.18 = 0.125 thin, times 0.3 / 0.09 = 0.417.
    let f = sky(&[("CarbonDioxide", 100.0)], 600.0, 160.0, 1.0).clouds;
    assert!(near(f.opacity.into(), 0.6945 * 0.18, 0.001), "{f:?}");
    assert!(near(f.slab_opacity.into(), 0.6945 * 0.18 * 0.3 / 0.09, 0.003), "{f:?}");
    // Where the thin opacity is the 0.09 of 6 e, the slab one is 0.3.
    let half = sky(&[("CarbonDioxide", 100.0)], 600.0, 160.0, 0.72).clouds;
    assert!(near(half.opacity.into(), 0.09, 0.002) && near(half.slab_opacity.into(), 0.3, 0.006), "{half:?}");
    // The densest air: 0.8 * 0.18 = 0.144 thin, 0.48 in the slab.
    let dense = sky(&[("Nitrogen", 100.0)], 100_000.0, 70.0, 1.0).clouds;
    assert!(near(dense.opacity.into(), 0.144, 1e-6) && near(dense.slab_opacity.into(), 0.48, 1e-5), "{dense:?}");
    // With the gravity known the strength still scales it linearly.
    let (p, t, g) = SIX_E;
    let at = |s| forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), s).clouds.slab_opacity;
    assert!(near(f64::from(at(0.35)) * 2.0, at(0.7).into(), 1e-6));
}

#[test]
fn the_thin_shell_writes_z5_zero_and_its_own_opacity() {
    let mut c = sky(&[("CarbonDioxide", 100.0)], 600.0, 160.0, 0.72).clouds;
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!((get(&c, "z505").as_str(), get(&c, "x504").as_str()), ("0.100", "0.300"), "{c:?}");
    c.volumetric = false;
    assert_eq!((get(&c, "z505").as_str(), get(&c, "x504").as_str()), ("0.000", "0.090"), "{c:?}");
    // A slab of no thickness is the thin shell too, with the shell's opacity.
    c.volumetric = true;
    c.thickness = 0.0;
    assert_eq!((get(&c, "z505").as_str(), get(&c, "x504").as_str()), ("0.000", "0.090"), "{c:?}");
    // Without clouds the same rows in either mode.
    assert_eq!(Clouds { volumetric: true, ..Clouds::NONE }.assignments(), Clouds::NONE.assignments());
}

#[test]
fn a_scan_without_composition_assumes_the_base_gas_of_its_type() {
    let body = |atmosphere_type: &str, composition: Vec<AtmosphereGas>| BodyScan {
        surface_temperature: 210.0,
        exo: Some(ExoScan { atmosphere_type: atmosphere_type.to_string(), surface_pressure: 600.0, composition, so2_percent: 0.0 }),
        ..Default::default()
    };
    // "CarbonDioxideRich" -> 100 % carbon dioxide at 600 Pa: Tf 146.0 K -> high clouds.
    let f = for_body(&body("CarbonDioxideRich", vec![]), 1.0);
    assert_eq!(f.source.map(|(l, _)| l), Ok("carbon dioxide ice"));
    assert_eq!(f.clouds.radius_m, 0.0, "the scan has no radius here");
    // The radius of the body goes to w507.
    let f = for_body(&BodyScan { radius: 564_697.0, ..body("CarbonDioxideRich", vec![]) }, 1.0);
    assert_eq!(f.clouds.radius_m, 564_697.0);
    // The composition wins when there is one.
    let gas = |name: &str, percent| AtmosphereGas { name: name.to_string(), percent };
    let f = for_body(&body("CarbonDioxideRich", vec![gas("Helium", 100.0)]), 1.0);
    assert_eq!(f.source, Err(NoClouds::NothingFreezes));
    // Airless, unknown types and unscanned bodies.
    assert_eq!(for_body(&body("None", vec![]), 1.0), Forecast::AIRLESS);
    assert_eq!(for_body(&body("", vec![]), 1.0), Forecast::AIRLESS);
    assert_eq!(for_body(&BodyScan::default(), 1.0), Forecast::AIRLESS);
}

// 2026-11-23: from a cloudy 7,392.5 km planet to a 425.6 km moon without clouds, the moon kept
// the planet's radius and air (ed_frame133319). A body without clouds writes its own.
#[test]
fn a_body_without_clouds_writes_its_own_radius_and_air() {
    let gas = |name: &str, percent| AtmosphereGas { name: name.to_string(), percent };
    let moon = BodyScan {
        surface_temperature: 150.0,
        surface_gravity: 0.3,
        radius: 425_600.0,
        exo: Some(ExoScan { atmosphere_type: "Helium".to_string(), surface_pressure: 200.0, composition: vec![gas("Helium", 100.0)], so2_percent: 0.0 }),
        ..Default::default()
    };
    let f = for_body(&moon, 1.0);
    assert_eq!(f.source, Err(NoClouds::NothingFreezes));
    let rows = f.clouds.assignments();
    let get = |n: &str| rows.iter().find(|(k, _)| *k == n).map(|(_, v)| v.parse::<f32>().unwrap());
    assert_eq!((get("x503"), get("w507")), (Some(0.0), Some(425_600.0)), "{rows:?}");
    assert!(get("z550").unwrap() > 0.0 && get("y502").unwrap() > 0.0, "{rows:?}");
    // With the clouds switched off the same body rows, and nothing else of the clouds.
    let off = f.body_only();
    assert_eq!((off.clouds.radius_m, off.clouds.air_depth, off.clouds.haze), (425_600.0, f.clouds.air_depth, Haze::NONE));
}

#[test]
fn a_scan_gives_its_gravity_and_tidal_lock() {
    let (p, t, g) = SIX_E;
    let six_e = BodyScan {
        surface_temperature: t,
        surface_gravity: g,
        tidal_lock: true,
        radius: 564_697.0,
        exo: Some(ExoScan { atmosphere_type: "CarbonDioxide".to_string(), surface_pressure: p, composition: vec![], so2_percent: 0.0 }),
        ..Default::default()
    };
    let air = Air { tidal_lock: true, ..Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g) };
    let mut want = forecast(&air, 0.72);
    want.clouds.radius_m = 564_697.0;
    assert_eq!(for_body(&six_e, 0.72), want);
}

#[test]
fn the_layers_sit_in_scale_heights_over_the_ground() {
    // 6 e: H = 8.314 * 156.03 / (0.044 * 0.643) = 45.84 km. Its deck: base (0.05 + 0.016 * 7.93) H
    // = 8.11 km; 11.2 km thick (0.244 H), of which the share beyond Mars's 11.1 km scale height is a deep haze:
    // 1 - 11.1 / 45.84 = 0.758.
    let (p, t, g) = SIX_E;
    let c = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds;
    assert!(near(c.base_m.into(), 8110.0, 30.0) && near(c.thickness_m.into(), 11198.0, 20.0) && near(c.deep.into(), 0.758, 0.002), "{c:?}");
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!((get(&c, "x501").as_str(), get(&c, "y501").as_str()), ("8089", "11198"), "{c:?}");
    assert_eq!(get(&c, "z508"), "0.758");
    // Twice the gravity, half the scale height: the base and the thickness come down by half.
    let heavy = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(2.0 * g), 0.72).clouds;
    assert!(near(heavy.base_m.into(), f64::from(c.base_m) / 2.0, 1.0) && near(heavy.thickness_m.into(), f64::from(c.thickness_m) / 2.0, 1.0));
    // A gas freezing at the ground: 0.05 H, the fog-type deck twice as thick.
    let w = sky_g(&[("Water", 100.0)], 600.0, 200.0, 0.3, 1.0).clouds;
    let h = 8.314 * 200.0 / (0.018 * 0.3 * 9.81);
    assert!(near(w.base_m.into(), 0.05 * h, 1.0) && near(w.thickness_m.into(), 0.2 * 112.0 / 45.84 * h, 2.0), "{w:?}");
    // A veil 29.1 K above its frost point (Kongga 2): 1 + 3 * 9.1 / 70 = 1.39 H up.
    let gases = [("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)];
    let v = sky_g(&gases, 605.0, 209.4, 4.18 / 9.81, 0.7).clouds;
    let h = 8.314 * 209.4 / (mean_molar_mass(&gases) * 4.18);
    assert!(near(v.base_m.into(), 1.39 * h, 0.01 * h), "{v:?} {h}");
    // The main gas's high clouds: 5 H (the shader holds them under the atmosphere's top).
    let mars = sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds;
    assert!(near(mars.base_m.into(), 5.0 * 8.314 * 210.0 / (0.044 * 0.38 * 9.81), 5.0), "{mars:?}");
    // Without the gravity nothing is written but 0: the shader places the layer as before.
    let unknown = sky(&[("CarbonDioxide", 100.0)], p, t, 0.72).clouds;
    assert_eq!((get(&unknown, "x501").as_str(), get(&unknown, "y501").as_str()), ("0", "0"));
}

#[test]
fn the_clouds_drift_slower_the_lower_they_are() {
    // 6 e's buffered deck, 7.9 K above: 5 + 5 * 7.9 / 20 = 7.0 m/s.
    let (p, t, g) = SIX_E;
    let c = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds;
    assert!(near(c.wind_ms.into(), 6.98, 0.01), "{c:?}");
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!(get(&c, "z501"), "7.0");
    // A veil 29.1 K above (Kongga 2): 20 + 20 * 9.1 / 70 = 22.6; Mars's CO2 63.9 K above: 40 + 40 * 43.9 / 70 = 65.1.
    let v = sky_g(&[("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)], 605.0, 209.4, 4.18 / 9.81, 0.7).clouds;
    let mars = sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds;
    assert!(near(v.wind_ms.into(), 22.6, 0.1) && near(mars.wind_ms.into(), 65.1, 0.1), "{v:?} {mars:?}");
    // A gas freezing at the ground: 5 m/s, the slowest.
    assert_eq!(sky(&[("Water", 100.0)], 600.0, 200.0, 1.0).clouds.wind_ms, 5.0);
}

#[test]
fn the_cover_follows_the_local_time_and_high_clouds_more() {
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    let (p, t, g) = SIX_E;
    let deck = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds;
    assert_eq!(get(&deck, "w501"), "1.00");
    let mars = sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds;
    assert_eq!(get(&mars, "w501"), "1.50");
}

#[test]
fn the_airs_rayleigh_depth_is_earths_on_earth_and_marss_on_mars() {
    // Earth: 78.08 % nitrogen, 20.95 % oxygen, 0.93 % argon at 101 325 Pa: Bodhaine's table to 1 %.
    let earth = rayleigh_depth(&[("Nitrogen", 78.08), ("Oxygen", 20.95), ("Argon", 0.93)], 101_325.0, 9.806_65);
    for (got, want) in earth.iter().zip([0.06366, 0.09707, 0.1934]) {
        assert!((got / want - 1.0).abs() < 0.01, "{earth:?}");
    }
    // Mars: 610 Pa of carbon dioxide at 3.71 m/s²: 0.0026 in green, a 37th of Earth's.
    let mars = rayleigh_depth(&[("CarbonDioxide", 100.0)], 610.0, 3.71);
    assert!((mars[1] - 0.0026).abs() < 0.0001, "{mars:?}");
    // Sulphur dioxide scatters 5.2 times as strongly as air a molecule, and a molecule weighs 2.2 times as
    // much: 2.4 times nitrogen's depth at the same pressure and gravity. Helium: next to nothing.
    let (so2, n2, he) = (rayleigh_depth(&[("SulphurDioxide", 100.0)], 1000.0, 1.0)[1], rayleigh_depth(&[("Nitrogen", 100.0)], 1000.0, 1.0)[1], rayleigh_depth(&[("Helium", 100.0)], 1000.0, 1.0)[1]);
    assert!((so2 / n2 - 2.23).abs() < 0.02 && he / n2 < 0.1, "{so2} {n2} {he}");
    // Unknown gravity: zeroes, the shader's reddening of before.
    assert_eq!(rayleigh_depth(&[("Nitrogen", 100.0)], 1000.0, 0.0), [0.0; 3]);
    // Methane: Titan's air mixed evenly, 5.1 km-amagat; none without methane or gravity.
    let titan = methane_column(&[("Nitrogen", 94.3), ("Methane", 5.7)], 146_700.0, 1.352);
    assert!((titan - 5.07).abs() < 0.05, "{titan}");
    assert_eq!(methane_column(&[("Nitrogen", 100.0)], 146_700.0, 1.352), 0.0);
    assert_eq!(methane_column(&[("Methane", 100.0)], 146_700.0, 0.0), 0.0);
    // And the row is written.
    let c = forecast(&Air::new(&[("CarbonDioxide", 100.0)], 610.0, 210.0).with_gravity(3.71), 0.7).clouds;
    let get = |name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!((get("x550").as_str(), get("y550").as_str(), get("z550").as_str()), ("0.0017", "0.0026", "0.0052"), "{c:?}");
}

#[test]
fn thin_air_reddens_a_low_sun_little_and_the_scale_height_is_written() {
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    // 6 e: 804.6 Pa over 0.643 m/s² = 1 251 kg/m², an eighth of Earth's column.
    let (p, t, g) = SIX_E;
    let c = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds;
    assert_eq!((get(&c, "x502").as_str(), get(&c, "y502").as_str()), ("0.125", "45833"), "{c:?}");
    // Mars: 608 Pa over 3.73 m/s² = 163 kg/m²; a dense 10 kPa at 0.1 g is past Earth's: 1.
    assert_eq!(get(&sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds, "x502"), "0.016");
    assert_eq!(get(&sky_g(&[("Nitrogen", 100.0)], 10_000.0, 60.0, 0.1, 0.7).clouds, "x502"), "1.000");
    // Unknown gravity: 0, the shader's full reddening of before.
    assert_eq!((get(&sky(&[("CarbonDioxide", 100.0)], p, t, 0.72).clouds, "x502").as_str(), get(&sky(&[("CarbonDioxide", 100.0)], p, t, 0.72).clouds, "y502").as_str()), ("0.000", "0"));
    // Iridescence only for the main gas's high clouds, of any gas.
    assert_eq!(sky_g(&[("SulphurDioxide", 100.0)], 1000.0, 250.0, 0.3, 0.7).clouds.iridescence, 0.5);
    assert_eq!(c.iridescence, 0.0);
}

#[test]
fn the_main_gas_high_clouds_over_a_trace_gas_layer_are_written_as_the_second_layer() {
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    // Mars with a trace of water: the water's low deck, the CO2's high clouds 5 H up.
    let f = sky_g(&[("CarbonDioxide", 99.97), ("Water", 0.03)], 608.0, 210.0, 0.38, 0.7);
    let h = 8.314 * 210.0 / (mean_molar_mass(&[("CarbonDioxide", 99.97), ("Water", 0.03)]) * 0.38 * 9.81);
    let [cover, height, opacity, wind] = f.clouds.high;
    assert!(near(cover.into(), 0.075, 0.001) && near(height.into(), 5.0 * h, 5.0) && depth_70(opacity, 0.7) <= 0.3 + 1e-4 && near(wind.into(), 65.1, 0.2), "{:?}", f.clouds);
    assert_eq!(get(&f.clouds, "x521"), "0.076");
    // The main gas's own high clouds have no second layer; nor has a layer whose gravity is unknown.
    assert_eq!(sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds.high, [0.0; 4]);
    assert_eq!(sky(&[("CarbonDioxide", 99.97), ("Water", 0.03)], 608.0, 210.0, 0.7).clouds.high, [0.0; 4]);
}

#[test]
fn the_veil_carries_waves_that_grow_with_its_height_and_the_high_clouds_none() {
    // The main gas's high clouds sit 5 H up, where the amplitude is 0.2 + 0.4 * 3 / 4 = 0.5: they have
    // none of it (HIGH_WAVES), long filaments. Example 1, Mars-like.
    let f = sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7);
    assert_eq!(f.clouds.waves, [0.0; 2]);
    // Example 2: the water's deck has none, nor the CO2 above it as the second layer.
    let f = sky_g(&[("CarbonDioxide", 99.97), ("Water", 0.03)], 608.0, 210.0, 0.38, 0.7);
    assert_eq!(f.clouds.waves, [0.0; 2]);
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!((get(&f.clouds, "x529"), get(&f.clouds, "y529")), ("0.000".to_string(), "0.000".to_string()));
    // A veil, half the high layers' at its height: Kongga 2's SO2 29.1 K above its frost point sits
    // 1 + 3 * 9.1 / 70 = 1.39 H up, under 2 H: 0.5 * 0.2.
    let f = sky_g(&[("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)], 605.0, 209.4, 4.18 / 9.81, 0.7);
    assert!(near(f.clouds.waves[0].into(), 0.1, 1e-6) && f.clouds.waves[1] == 0.0, "{:?}", f.clouds.waves);
    // 6 e's deck has none; nor has anything whose gravity (so its height in scale heights) is unknown.
    let (p, t, g) = SIX_E;
    assert_eq!(forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds.waves, [0.0; 2]);
    assert_eq!(sky(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.7).clouds.waves, [0.0; 2]);
    assert_eq!((wave_amplitude(Regime::Veil, 1.0), wave_amplitude(Regime::Veil, 9.0)), (0.1, 0.3));
    assert_eq!((wave_amplitude(Regime::High, 1.0), wave_amplitude(Regime::High, 9.0)), (0.0, 0.0));
}

#[test]
fn ice_veils_trail_fall_streaks_longer_in_thinner_air() {
    // Kongga 2: 605 Pa, sqrt(1000 / 605) = 1.29; 29.1 K above, 1 - 0.7 * 9.1 / 70 = 0.909: 1.17,
    // written times the default strength (0: over the GPU budget).
    assert!(near(virga_length(Regime::Veil, false, 605.0, 29.1), 1.172, 0.005));
    let f = sky_g(&[("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)], 605.0, 209.4, 4.18 / 9.81, 0.7);
    assert!(near(f.clouds.virga.into(), 1.172 * VIRGA_STRENGTH, 0.005), "{:?}", f.clouds.virga);
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!(get(&f.clouds, "x530"), format!("{:.3}", f.clouds.virga));
    // Thinner air, longer tails, at most 1.5 times; further above the frost point, shorter.
    assert!(virga_length(Regime::Veil, false, 223.0, 30.0) > virga_length(Regime::Veil, false, 605.0, 30.0));
    assert_eq!(virga_length(Regime::Veil, false, 10.0, 20.0), 1.5);
    assert!(near(virga_length(Regime::Veil, false, 1000.0, 90.0), 0.3, 1e-9));
    // Droplets do not fall out in streaks; decks and high clouds have none.
    assert_eq!(virga_length(Regime::Veil, true, 605.0, 30.0), 0.0);
    assert_eq!(sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds.virga, 0.0);
    let (p, t, g) = SIX_E;
    assert_eq!(forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds.virga, 0.0);
}

#[test]
fn droplet_layers_have_no_ice_optics_and_softer_edges() {
    // Example 14: water 1 kPa on a 280 K ground condenses above its triple point: droplets. No
    // iridescence, fall streaks or halo, softer edges.
    let f = sky_g(&[("Water", 100.0)], 1000.0, 280.0, 0.5, 0.7);
    let c = f.clouds;
    assert!(f.droplets && f.source.unwrap().0 == "water clouds", "{f:?}");
    assert_eq!((c.iridescence, c.virga, c.smooth, c.halo, c.droplet_edges), (0.0, 0.0, 0.0, 0.0, 1.0));
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!((get(&c, "w504"), get(&c, "w530")), ("0.000".to_string(), "1.000".to_string()));
    // High water droplets (2 kPa at 370 K): the high regime, but no iridescence.
    let f = sky(&[("Water", 100.0)], 2000.0, 370.0, 1.0);
    assert_eq!((f.regime, f.droplets, f.clouds.iridescence), (Some(Regime::High), true, 0.0));
    // Ice keeps its iridescence and its edges: Mars-like CO2.
    let c = sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds;
    assert_eq!((c.iridescence, c.droplet_edges), (0.5, 0.0));
    // Six e's CO2 ice: as before.
    let (p, t, g) = SIX_E;
    assert_eq!(forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72).clouds.droplet_edges, 0.0);
}

#[test]
fn the_buffered_deck_has_cells_by_night_and_rows_in_a_steady_wind() {
    // 6 e: 7.9 K above its frost point, wind 5 + 5 * 7.9 / 20 = 7.0 m/s: cells and rows.
    let (p, t, g) = SIX_E;
    let f = forecast(&Air::new(&[("CarbonDioxide", 100.0)], p, t).with_gravity(g), 0.72);
    assert_eq!(f.clouds.deck, [0.5, 0.5]);
    // Example 5, SO2 freezing at the ground (margin under 0): 5 m/s, too light for rows.
    let f = sky_g(&[("SulphurDioxide", 100.0)], 101.0, 150.0, 0.18, 0.7);
    assert!(f.clouds.wind_ms < 6.0 && f.clouds.deck == [0.5, 0.0], "{:?}", f.clouds);
    let get = |c: &Clouds, name: &str| c.assignments().into_iter().find(|(n, _)| *n == name).unwrap().1;
    assert_eq!((get(&f.clouds, "z529"), get(&f.clouds, "w529")), ("0.500".to_string(), "0.000".to_string()));
    // The high layers and the veil have none.
    assert_eq!(sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds.deck, [0.0; 2]);
    assert_eq!(sky_g(&[("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)], 605.0, 209.4, 4.18 / 9.81, 0.7).clouds.deck, [0.0; 2]);
}

#[test]
fn methane_ammonia_and_sulphur_with_water_make_a_haze_even_under_a_clear_sky() {
    // Example 8, N2 with 2 % methane, clear of condensate: tholins, 0.01 + 0.09 * sqrt(0.02 * 1.02) = 0.023.
    let f = sky_g(&[("Nitrogen", 98.0), ("Methane", 2.0)], 1000.0, 90.0, 0.1, 0.7);
    assert_eq!((f.source, f.clouds.haze.kind), (Err(NoClouds::TooWarm), Some(HazeKind::Tholin)));
    assert!(near(f.clouds.haze.depth.into(), 0.0229, 0.0005), "{:?}", f.clouds.haze);
    assert_eq!(f.summary(), "No clouds: too warm for any gas to freeze; orange haze");
    // Its rows go out without clouds too, once the radius is in.
    let mut c = f.clouds;
    c.haze.radius_m = 1_000_000.0;
    let names: Vec<_> = c.assignments().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["x503", "x507", "x521", "y502", "x550", "y550", "z550", "w550", "w507", "z502", "x618", "y618", "z618", "w618", "x619", "y619", "z619", "w619", "x522", "y522", "z522", "w522", "x528", "y528", "z528"]);
    // The air's column and scale height are the body's, clouds or not.
    assert!(c.air_depth[2] > 0.0 && c.scale_height_m > 0.0, "{c:?}");
    // Example 9, pure methane: hydrocarbons, half the tholins' depth: (0.01 + 0.09 * 0.82) * 0.5.
    let ch4 = sky_g(&[("Methane", 100.0)], 1000.0, 90.0, 0.15, 0.7).clouds.haze;
    assert!(ch4.kind == Some(HazeKind::Hydrocarbon) && near(ch4.depth.into(), 0.0418, 0.0005), "{ch4:?}");
    // Ammonia, and sulphur dioxide only with water.
    assert_eq!(sky_g(&[("Ammonia", 100.0)], 1000.0, 180.0, 0.3, 0.7).clouds.haze.kind, Some(HazeKind::Hydrazine));
    assert_eq!(sky_g(&[("SulphurDioxide", 100.0)], 1000.0, 250.0, 0.3, 0.7).clouds.haze.kind, None);
    assert_eq!(sky_g(&[("SulphurDioxide", 99.0), ("Water", 1.0)], 1000.0, 250.0, 0.3, 0.7).clouds.haze.kind, Some(HazeKind::Sulphur));
    // Never more than 0.1 at the default strength; nothing on CO2, without gravity or at strength 0.
    assert!(sky_g(&[("Methane", 50.0), ("Nitrogen", 50.0)], 10_000.0, 150.0, 0.05, 0.7).clouds.haze.depth <= 0.1 + 1e-6);
    assert_eq!(sky_g(&[("CarbonDioxide", 100.0)], 608.0, 210.0, 0.38, 0.7).clouds.haze, Haze::NONE);
    assert_eq!(sky(&[("Methane", 100.0)], 1000.0, 90.0, 0.7).clouds.haze, Haze::NONE);
    assert_eq!(sky_g(&[("Methane", 100.0)], 1000.0, 90.0, 0.15, 0.0).clouds.haze, Haze::NONE);
}

#[test]
fn the_wind_falls_into_belts_by_the_spin() {
    // Earth: three cells a hemisphere. Mars: two. A slow turner (Titan, 15.9 days): one wind round the planet.
    assert_eq!(belts(86_164.0, 6.371e6, 30.0).n, 6);
    assert_eq!(belts(88_643.0, 3.39e6, 30.0).n, 4);
    assert_eq!(belts(1_377_648.0, 2.575e6, 30.0), Belts::ONE);
    // The spin's sign, a body with no period or no wind: nothing changes.
    assert_eq!(belts(-86_164.0, 6.371e6, 30.0), belts(86_164.0, 6.371e6, 30.0));
    assert_eq!(belts(0.0, 6.371e6, 30.0), Belts::ONE);
    assert_eq!(belts(86_164.0, 6.371e6, 0.0), Belts::ONE);
    // A fast giant keeps to what the shader takes.
    assert_eq!(usize::from(belts(35_730.0, 7.0e7, 50.0).n), MAX_BELTS);
}

#[test]
fn the_belts_blow_west_at_the_equator_then_east_and_mirror_each_other() {
    let earth = belts(86_164.0, 6.371e6, 30.0);
    let speeds: Vec<f64> = (0..6).map(|b| earth.speed(b)).collect();
    // Trades at half the wind to the west, westerlies at nearly the full wind to the east, weak polar easterlies.
    assert!((speeds[2] + 0.5).abs() < 1e-6 && (speeds[3] + 0.5).abs() < 1e-6, "{speeds:?}");
    assert!(speeds[1] > 0.8 && speeds[1] <= 1.0 && speeds[4] > 0.8, "{speeds:?}");
    assert!(speeds[0] < -0.4 && speeds[0] > -0.6 && speeds[5] < 0.0, "{speeds:?}");
    for b in 0..3 {
        assert!((speeds[b] - speeds[5 - b]).abs() < 1e-6, "{speeds:?}");
    }
    // An odd count lays one belt across the equator.
    let five = belts(86_164.0, 4.4e6, 30.0);
    assert_eq!(five.n, 5);
    assert!((five.speed(2) + 0.5).abs() < 1e-6 && five.speed(1) > 0.0 && five.speed(0) < 0.0);
    // Unused places stay 0 and the rows carry the count.
    assert!(five.turn[5..].iter().all(|t| *t == 0.0));
    let rows = five.assignments();
    assert!(rows.contains(&("w619", "5".to_string())) && rows.contains(&("x618", format!("{:.3}", five.turn[0]))));
}
