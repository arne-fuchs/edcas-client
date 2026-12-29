use super::*;
use crate::journal_reader::{AtmosphereGas, BodyScan, ExoScan};
use crate::{planet_clouds, planet_dust};

fn body(name: &str, class: &str, gases: &[(&str, f32)], pressure: f32, kelvin: f32, gravity_ms2: f32) -> BodyScan {
    BodyScan {
        body_name: name.to_string(),
        planet_class: class.to_string(),
        radius: 1_325_241.0,
        surface_temperature: kelvin,
        surface_gravity: gravity_ms2,
        exo: Some(ExoScan {
            atmosphere_type: gases[0].0.to_string(),
            surface_pressure: pressure,
            composition: gases.iter().map(|&(n, percent)| AtmosphereGas { name: n.to_string(), percent }).collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

const CO2: &[(&str, f32)] = &[("CarbonDioxide", 100.0)];

/// The bodies the clouds' and the dust's own tests name, tuned by hand or by test.
fn bodies() -> Vec<BodyScan> {
    vec![
        body("Mars", "Rocky body", CO2, 610.0, 210.0, 3.71),
        body("Mars with water", "Rocky body", &[("CarbonDioxide", 99.97), ("Water", 0.03)], 608.0, 210.0, 3.73),
        body("6 e", "Rocky body", CO2, 804.617_98, 156.032_67, 0.643_268),
        body("7 c", "Rocky body", CO2, 4687.5, 182.1, 1.5457),
        body("Slege ZL-I b43-1 2", "Icy body", &[("Argon", 100.0)], 1097.7366, 85.266, 2.190_548),
        body("Sulphur veil", "Rocky body", &[("CarbonDioxide", 58.35), ("SulphurDioxide", 41.65)], 605.0, 209.4, 4.18),
        body("Argon veil", "Icy body", &[("Argon", 99.42), ("CarbonDioxide", 0.58)], 223.0, 151.8, 3.31),
        body("Smooth veil", "Rocky body", &[("Nitrogen", 98.5), ("Water", 1.5)], 2000.0, 280.0, 4.905),
        body("Cold N2", "Icy body", &[("Nitrogen", 100.0)], 3000.0, 70.0, 0.6),
        body("Water frost", "Rocky body", &[("Water", 100.0)], 600.0, 200.0, 2.943),
        body("Thin 250 Pa", "Rocky body", CO2, 250.0, 210.0, 3.71),
        body("Thin 100 Pa", "Rocky body", CO2, 100.0, 210.0, 3.71),
        body("Dense", "Rocky body", CO2, 50_000.0, 250.0, 3.71),
        body("Titan-like", "Icy body", &[("Nitrogen", 98.0), ("Methane", 2.0)], 1000.0, 90.0, 0.981),
        body("Airless", "Rocky body", CO2, 0.0, 180.0, 1.5),
    ]
}

/// Every line the clouds and the dust write for the bodies, one body a line.
fn written(clouds: impl Fn(&BodyScan) -> planet_clouds::Clouds, dust: impl Fn(&BodyScan) -> planet_dust::Dust) -> String {
    bodies()
        .iter()
        .map(|b| {
            let rows: Vec<_> = clouds(b).assignments().into_iter().chain(dust(b).assignments()).map(|(n, v)| format!("{n}={v}")).collect();
            format!("{}: {}\n", b.body_name, rows.join(" "))
        })
        .collect()
}

#[test]
fn calm_weather_writes_what_client_0_43_504_wrote() {
    let now = written(|b| planet_clouds::for_body(b, 0.7).clouds, |b| planet_dust::for_body(b, 1.0));
    assert_eq!(now, include_str!("calm_values.txt"));
    let calm = written(|b| planet_clouds::for_body(b, 0.7).in_weather(&Weather::CALM), |b| planet_dust::in_weather(b, 1.0, &Weather::CALM));
    assert_eq!(calm, now);
}

const STORM: Weather = Weather { windy: 0.0, storm: 1.0, drift: STORM_GUST, origin: NO_ORIGIN };

/// When a storm after 2026-12-25 on `body` is half there, to 10 minutes, seconds since 1970.
pub(crate) fn storm_start(body: &BodyScan) -> f64 {
    let from = 1_798_156_800.0;
    let there = |n: i64| at(body, from + 600.0 * n as f64).state() == State::Storm;
    // A look every day finds every storm; then back to its start.
    let mut n = (0..20_000).map(|day| 144 * day).find(|&n| there(n) && !there(n - 144 * 7)).expect("a storm within 50 years");
    while there(n - 1) {
        n -= 1;
    }
    from + 600.0 * n as f64
}

/// The heat-engine wind of the report's A4, m/s: `0.75 (sigma T^4 / rho)^(1/3)`, within a factor 2 of the
/// winds of Mars, Titan, Venus, Pluto and Triton.
fn free_wind(pressure: f64, kelvin: f64, molar: f64) -> f64 {
    0.75 * (5.67e-8 * kelvin.powi(4) * 8.314 * kelvin / (pressure * molar)).cbrt()
}

#[test]
fn the_two_winds_fit_one_physical_wind() {
    // The dust's wind (a gust near the ground) and the low deck's (steady) are each within a factor 2 of the
    // wind the body's own air and warmth can drive: Mars 14, 6 e 8.0, 7 c 5.8 m/s.
    for (b, free) in [(&bodies()[1], 14.4), (&bodies()[2], 8.0), (&bodies()[3], 5.8)] {
        let exo = b.exo.as_ref().unwrap();
        let engine = free_wind(f64::from(exo.surface_pressure), f64::from(b.surface_temperature), 0.044);
        assert!((engine - free).abs() < 0.1, "{}: {engine}", b.body_name);
        let near = f64::from(planet_dust::for_body(b, 1.0).wind) / engine;
        assert!((0.5..2.0).contains(&near), "{}: {near}", b.body_name);
        let f = planet_clouds::for_body(b, 0.7);
        if f.regime == Some(Regime::Buffered) {
            let deck = f64::from(f.clouds.wind_ms) / engine;
            assert!((0.5..2.0).contains(&deck), "{}: {deck}", b.body_name);
        }
    }
    // The layers only blow faster the higher they are.
    assert!(in_layer(Regime::Buffered, 1.0) < in_layer(Regime::Veil, 0.0) && in_layer(Regime::Veil, 1.0) <= in_layer(Regime::High, 0.0));
}

#[test]
fn a_storm_on_mars_comes_to_the_measured_one() {
    let mars = &bodies()[1];
    let (calm, storm) = (planet_dust::for_body(mars, 1.0), planet_dust::in_weather(mars, 1.0, &STORM));
    // The haze: the column of 3.0 measured in Mars's regional storms (1 to 5); the wind at the foot of Viking's 25 to 30 m/s.
    assert!((storm.haze - 3.0).abs() < 0.1, "{} {}", calm.haze, storm.haze);
    assert_eq!(storm.wind, 25.0);
    // Thicker, more of it at once, still in fronts and not over full.
    assert!((1.7..1.9).contains(&(storm.strength / calm.strength)) && storm.strength < 1.0, "{storm:?}");
    assert!((0.4..0.5).contains(&storm.activity), "{storm:?}");
    // Nothing else changes.
    assert_eq!(planet_dust::Dust { strength: calm.strength, wind: calm.wind, activity: calm.activity, haze: calm.haze, layer_m: calm.layer_m, steady: calm.steady, ..storm }, calm);
    // The lifted dust stands higher and hangs steadier.
    assert!(storm.layer_m > 10.0 * calm.layer_m && storm.steady > 5.0 * calm.steady, "{storm:?}");
    // The low clouds thin and drift faster; the high layer over them stays.
    let f = planet_clouds::for_body(mars, 0.7);
    let c = f.in_weather(&STORM);
    assert!((c.coverage / f.clouds.coverage - 0.3).abs() < 1e-4 && c.wind_ms > 1.8 * f.clouds.wind_ms);
    assert_eq!(planet_clouds::Clouds { coverage: f.clouds.coverage, wind_ms: f.clouds.wind_ms, ..c }, f.clouds);
    let high = planet_clouds::for_body(&bodies()[0], 0.7);
    assert_eq!((high.regime, high.in_weather(&STORM)), (Some(Regime::High), high.clouds));
}

#[test]
fn the_same_body_and_time_give_the_same_weather() {
    let (mars, seven_c) = (&bodies()[0], &bodies()[3]);
    // Fixed numbers: another hash or clock would move every storm.
    assert_eq!((draw("Mars", "storm", "whether", 517) * 1e6) as i64, 588_734);
    let start = storm_start(mars);
    assert_eq!(at(mars, start), at(&mars.clone(), start));
    assert_eq!(at(mars, start + 7200.0).state(), State::Storm, "long: hours later still");
    assert_ne!(storm_start(seven_c), start, "each body its own");
}

#[test]
fn storms_take_their_share_of_the_time_and_last_days() {
    // A hundred bodies over 10 years, looked at every 3 hours.
    let (mut storm, mut windy, mut starts, mut looks) = (0, 0, 0, 0);
    for n in 0..100 {
        let name = format!("Test AB-C d1-{n} 1");
        let mut last = false;
        for step in 0..(10 * 365 * 8) {
            let t = 1.8e9 + 10_800.0 * f64::from(step);
            let there = spell(&name, "storm", t, &STORMS).0 >= 0.5;
            starts += usize::from(there && !last);
            last = there;
            storm += usize::from(there);
            windy += usize::from(spell(&name, "windy", t, &WINDY).0 >= 0.5);
            looks += 1;
        }
    }
    let (share, windy) = (storm as f64 / looks as f64, windy as f64 / looks as f64);
    assert!((share - STORM_BODY_SHARE).abs() < 0.02, "{share}");
    assert!((windy - WINDY_SHARE).abs() < 0.005, "{windy}");
    let days = storm as f64 / 8.0 / starts as f64;
    assert!((3.7..4.3).contains(&days), "{days} days a storm");
}

#[test]
fn no_storm_without_a_share_nor_where_no_dust_is_lifted() {
    let none = Spells { share: 0.0, ..STORMS };
    let (thin, airless) = (&bodies()[11], &bodies()[14]);
    assert!(!planet_dust::can_lift(thin) && !planet_dust::can_lift(airless));
    for step in 0..5_000 {
        let t = 1.8e9 + 10_800.0 * f64::from(step);
        assert_eq!(spell("Mars", "storm", t, &none).0, 0.0);
        assert_eq!(at(thin, t).storm, 0.0);
        assert_eq!(at(airless, t), Weather::CALM);
    }
}

#[test]
fn the_weather_changes_in_steps_too_small_to_see() {
    // Through a whole rise and fall, a second at a time: no row moves by more than a hundredth of its own
    // change's range, and the names pass calm, storm, calm.
    let mars = &bodies()[1];
    let start = storm_start(mars);
    let full = planet_dust::in_weather(mars, 1.0, &STORM);
    let calm = planet_dust::for_body(mars, 1.0);
    let mut last: Option<(planet_dust::Dust, f32)> = None;
    for second in -3000..3000 {
        let w = at(mars, start + f64::from(second));
        let (dust, cover) = (planet_dust::in_weather(mars, 1.0, &w), planet_clouds::for_body(mars, 0.7).in_weather(&w).coverage);
        if let Some((was, was_cover)) = last {
            assert!((dust.strength - was.strength).abs() <= 0.015 * (full.strength - calm.strength), "{second}");
            assert!((dust.haze - was.haze).abs() <= 0.02 * (full.haze - calm.haze), "{second}");
            assert!((dust.activity - was.activity).abs() <= 0.015 * (full.activity - calm.activity), "{second}");
            assert!((cover - was_cover).abs() <= 0.015 * was_cover.max(0.05), "{second}");
        }
        last = Some((dust, cover));
    }
    assert_eq!(at(mars, start + 3000.0).storm, 1.0);
}

#[test]
fn the_line_names_the_weather() {
    assert_eq!(Weather::CALM.line(), "Weather now: calm");
    assert_eq!(Weather::of(1.0, 0.0).line(), "Weather now: windy");
    assert_eq!(Weather::of(1.0, 1.0).line(), "Weather now: dust storm");
}

#[test]
fn a_storm_has_a_place_and_one_place_has_it_rarely() {
    // A hundred bodies over 10 years, every 3 hours, seen from one place each: under a storm (half there or
    // more) for about the share of the time InSight's wind was over the dust's (0.4 to 1.4 %).
    let (mut under, mut looks) = (0, 0);
    for n in 0..100 {
        let name = format!("Test AB-C d1-{n} 1");
        let (lat, lon) = (f64::from(n) * 1.3 - 65.0, f64::from(n) * 3.6 - 180.0);
        for step in 0..(10 * 365 * 8) {
            let (level, origin) = storm_at(&name, 1.8e9 + 10_800.0 * f64::from(step));
            let weather = Weather { origin, ..Weather::of(0.0, level) };
            under += usize::from(level >= 0.5 && weather.patch(0.0).is_some_and(|p| p.share_at(lat, lon) >= 0.5));
            looks += 1;
        }
    }
    let share = under as f64 / looks as f64;
    assert!((0.004..=STORM_SHARE).contains(&share), "{share}");
}

#[test]
fn a_storm_travels_along_its_latitude_and_keeps_its_size() {
    let mars = &bodies()[1];
    let start = storm_start(mars);
    let (early, late) = (at(mars, start + 3600.0), at(mars, start + 3600.0 + 86_400.0));
    // East at 1e-6 rad/s: 0.0864 rad a day; west the other way; standing without a wind.
    let (a, b) = (early.patch(1e-6).unwrap(), late.patch(1e-6).unwrap());
    assert!((wrap(b.lon - a.lon) - 0.0864).abs() < 1e-6 && a.lat == b.lat && a.radius == b.radius, "{a:?} {b:?}");
    assert!((wrap(late.patch(-1e-6).unwrap().lon - early.patch(-1e-6).unwrap().lon) + 0.0864).abs() < 1e-6);
    assert_eq!(early.patch(0.0).unwrap().lon, late.patch(0.0).unwrap().lon);
    assert!((STORM_RADIUS.0..=STORM_RADIUS.1).contains(&a.radius) && a.lat.sin().abs() <= STORM_MAX_SIN_LAT + 1e-9);
    // In the middle all of it, at the rim none, and the middle is a unit direction with the game's latitude.
    let (lat, lon) = (a.lat.to_degrees(), a.lon.to_degrees());
    assert_eq!(a.share_at(lat, lon), 1.0);
    assert_eq!(a.share_at(lat, lon + 1.05 * a.radius.to_degrees() / a.lat.cos()), 0.0);
    let c = a.centre();
    assert!((c.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-12 && (c[1].asin() - a.lat).abs() < 1e-12);
    // No storm, no patch; outside the storm the weather is the calm one.
    assert_eq!((Weather::CALM.patch(1e-6), early.outside().storm_level()), (None, 0.0));
    assert!(early.gust() >= STORM_GUST && early.outside().gust() <= WINDY_GUST);
    assert_eq!(early.drift, early.outside().gust(), "the wind rows do not take the storm's gust: it is not everywhere");
}

#[test]
fn the_status_says_where_the_storm_is() {
    let mars = &bodies()[1];
    let w = at(mars, storm_start(mars) + 3600.0);
    let p = w.patch(0.0).unwrap();
    let (lat, lon) = (p.lat.to_degrees(), p.lon.to_degrees());
    assert_eq!(w.status(Some((lat, lon)), 0.0), "Weather now: dust storm");
    let far = format!("{}, a dust storm at {lat:.0}° / {lon:.0}°", w.outside().line());
    assert_eq!(w.status(None, 0.0), far);
    assert_eq!(w.status(Some((-lat, lon + 180.0)), 0.0), far);
    assert_eq!(Weather::CALM.status(Some((0.0, 0.0)), 0.0), "Weather now: calm");
}

#[test]
fn the_patch_rows_are_written_only_with_a_storm() {
    assert_eq!(StormPatch::NONE.assignments(), [("w625", "0.000".to_string())]);
    let rows = StormPatch { centre: [0.5, 0.5, -0.7071], radius: 0.3, dust: 1.8, haze: 8.6, activity: 0.45, clouds: 0.3, layer_m: 43.0, steady: 0.6 }.assignments();
    let names: Vec<_> = rows.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, ["x625", "y625", "z625", "w625", "x626", "y626", "z626", "w626", "x629", "y629"]);
    assert_eq!(rows[2].1, "-0.7071");
}
