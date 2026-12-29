//! The aurora over a planet's night side (`scripts/ed-shader/edcas_aurora.hlsl`): which planets have one, how
//! strong, where its ring lies, how high it stands and in which colours.
//!
//! The shader and the colours and heights here are from Cloudwright, Copyright 2026 SamElTourist, Apache
//! License 2.0, given to EDCAS (`aurora-for-edcas/`). Which planets have one and how strong is EDCAS's own (the
//! owner, 2026-12-24: only planets that would really have one). The science and its sources:
//! `scripts/ed-shader/AURORA-RESEARCH.md`.
//!
//! **Who has one.** An aurora needs air, a magnetic field and a star's wind. The journal gives no field, so it
//! is estimated ([`field`]): a turning, molten metal core makes one, by the old scaling of a dynamo's dipole
//! with the core's size and the spin (Busse 1976, as Grießmeier et al. 2004 use it for exoplanets): Earth 1,
//! Venus (243 days a turn) 0.004, which is none. The wind's pressure ([`wind_pressure`]) is the stars' mass
//! loss by class, thinned by the square of the distance; the classes' values are orders of magnitude. The
//! field holds the wind off at L planet radii, L = 10 · field^(1/3) · pressure^(-1/6) / radius (pressure
//! balance; Earth 10). Under [`MIN_STANDOFF`] or with less than [`MIN_FIELD`] there is no aurora: the faint
//! even glow of a planet without a field (Mars: 93 rayleigh) is below what an eye sees.
//!
//! **Where.** The ring lies where the outermost field lines come down: asin(sqrt(1 / L)) from the magnetic
//! pole, 18 degrees for Earth, wider under a strong wind. The pole leans a little from the spin axis.
//!
//! **How strong.** The wind's power on the field's cross-section, over the ring's area, against Earth's:
//! pressure^(2/3) · field^(2/3) / (radius² · the ring's width). Earth's is 0.6 here, each tenfold a quarter
//! more, and under [`FAINTEST`] it is left out.
//!
//! **Colours.** The light of the gases the air is made of, each by its share: oxygen's green low down and red
//! high up, nitrogen's violet, carbon dioxide's green (Mars, Perseverance 2024), hydrogen's red at the foot and
//! purple above (Saturn, Cassini), sulphur dioxide's blue (Io); neon, argon and helium as in a discharge lamp.
//!
//! Not in it yet: moons inside a giant's field (Io's kind of glow), gas giants (they have no sky pass to draw
//! in), storms that come and go with the star.
//!
//! Rows (IniParams): x614 the brightness (0 = none), y614 z614 the curtains' foot and top over the ground (m),
//! w614 the seed of the pattern; x y z of 615, 616, 617 the colours of the foot, the top and the lower fringe;
//! w615 the ring's middle from the magnetic pole, w616 its half width, w617 the pole's lean from the spin
//! axis (degrees).

use crate::journal_reader::BodyScan;

/// Earth's radius in metres and day in seconds: the estimates are against Earth's.
const EARTH_RADIUS_M: f32 = 6_371_000.0;
const EARTH_DAY_S: f32 = 86_164.0;
/// One astronomical unit in light seconds.
const AU_LS: f32 = 499.005;
/// Less field than this (Earth's = 1) is none: Mercury's 0.0005 and the estimate for Venus are far under it.
const MIN_FIELD: f32 = 0.01;
/// The wind must be held off at least this many planet radii, or it strikes the air directly.
const MIN_STANDOFF: f32 = 1.5;
/// Earth's strength, and the least that is drawn.
const EARTH_STRENGTH: f32 = 0.6;
const FAINTEST: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aurora {
    pub strength: f32,
    pub base_m: f32,
    pub top_m: f32,
    pub seed: f32,
    pub low: [f32; 3],
    pub high: [f32; 3],
    pub fringe: [f32; 3],
    /// The ring's middle from the magnetic pole, its half width, and the pole's lean from the spin axis, degrees.
    pub ring_deg: f32,
    pub half_deg: f32,
    pub lean_deg: f32,
}

impl Aurora {
    pub const NONE: Aurora =
        Aurora { strength: 0.0, base_m: 0.0, top_m: 0.0, seed: 0.0, low: [0.0; 3], high: [0.0; 3], fringe: [0.0; 3], ring_deg: 0.0, half_deg: 0.0, lean_deg: 0.0 };

    /// The rows 3DMigoto reads; with no aurora, only its brightness (0).
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        if self.strength <= 0.0 {
            return vec![("x614", "0".to_string())];
        }
        let row = |n: [&'static str; 4], c: [f32; 3], w: f32| n.into_iter().zip([c[0], c[1], c[2], w]).map(|(n, v)| (n, format!("{v:.3}"))).collect::<Vec<_>>();
        let mut v = vec![
            ("x614", format!("{:.3}", self.strength)),
            ("y614", format!("{:.0}", self.base_m)),
            ("z614", format!("{:.0}", self.top_m)),
            ("w614", format!("{:.3}", self.seed)),
        ];
        v.extend(row(["x615", "y615", "z615", "w615"], self.low, self.ring_deg));
        v.extend(row(["x616", "y616", "z616", "w616"], self.high, self.half_deg));
        v.extend(row(["x617", "y617", "z617", "w617"], self.fringe, self.lean_deg));
        v
    }
}

/// The light of a gas in an aurora: at the curtains' foot, at their top.
fn gas_light(name: &str) -> Option<([f32; 3], [f32; 3])> {
    let lights = match name {
        "Oxygen" => ([0.25, 1.0, 0.35], [1.0, 0.15, 0.2]),
        "Nitrogen" => ([0.45, 0.35, 1.0], [0.6, 0.3, 1.0]),
        "CarbonDioxide" => ([0.3, 1.0, 0.45], [0.55, 0.75, 1.0]),
        "Water" => ([1.0, 0.45, 0.25], [1.0, 0.25, 0.2]),
        // Saturn's: red at the foot, purple at the top (Cassini 2010).
        "Hydrogen" => ([1.0, 0.3, 0.45], [0.7, 0.35, 1.0]),
        "Helium" => ([1.0, 0.85, 0.4], [1.0, 0.6, 0.35]),
        "Neon" => ([1.0, 0.35, 0.1], [1.0, 0.25, 0.1]),
        "Argon" => ([0.55, 0.35, 1.0], [0.7, 0.4, 1.0]),
        "Methane" => ([0.4, 0.45, 1.0], [0.6, 0.35, 0.9]),
        "Ammonia" => ([0.8, 0.4, 0.9], [0.9, 0.3, 0.6]),
        "SulphurDioxide" => ([0.35, 0.5, 1.0], [1.0, 0.2, 0.25]),
        _ => return None,
    };
    Some(lights)
}

/// The colour's brightest part at 1.
fn normalised(c: [f32; 3]) -> [f32; 3] {
    let m = c[0].max(c[1]).max(c[2]);
    if m <= 0.0 { [0.25, 1.0, 0.35] } else { c.map(|x| x / m) }
}

/// FNV-1a of the body's name, as 0 to 1.
fn name_hash(name: &str, salt: u64) -> f32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ salt;
    for b in name.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// How large a share of the body's radius its metal core has, against Earth's: none known for ice, and the
/// giants are left out (the module's text).
fn core(planet_class: &str) -> f32 {
    let class = planet_class.to_ascii_lowercase();
    if class.contains("metal rich") {
        1.5
    } else if class.contains("high metal content") {
        1.2
    } else if class.contains("earthlike") || class.contains("earth-like") {
        1.0
    } else if class.contains("water world") || class.contains("ammonia world") {
        0.8
    } else if class.contains("rocky ice") {
        0.3
    } else if class.contains("rocky") {
        0.7
    } else {
        0.0
    }
}

/// The body's magnetic dipole against Earth's, estimated: core share × radius^3.5 × turns a day (at most 2: a
/// faster spin adds no more). A small body has cooled and its core set, unless volcanism shows it is hot inside
/// (Mars, 0.107 Earth masses: none; Ganymede has one). With no spin known, a day, or 20 days if tidally locked.
fn field(body: &BodyScan) -> f32 {
    let volcanic = !body.volcanism.is_empty() && !body.volcanism.to_ascii_lowercase().starts_with("no ");
    if body.radius <= 0.0 || (body.mass_em < 0.15 && !volcanic) {
        return 0.0;
    }
    let period = body.rotation_period.abs();
    let turns = if period > 0.0 { EARTH_DAY_S / period } else if body.tidal_lock { 0.05 } else { 1.0 };
    core(&body.planet_class) * (body.radius / EARTH_RADIUS_M).powf(3.5) * turns.min(2.0)
}

/// A star's wind against the Sun's (mass loss × speed), by its class, in orders of magnitude: hot and giant
/// stars blow hard, brown dwarfs hardly, the dead not at all but a neutron star.
fn wind(star_type: &str) -> f32 {
    let t = star_type;
    if t.ends_with("SuperGiant") {
        3e4
    } else if t.ends_with("Giant") {
        50.0
    } else if t.starts_with('W') {
        1e7
    } else if t.starts_with('D') || t == "H" || t.contains("BlackHole") {
        0.0
    } else {
        match t {
            "O" => 1e6,
            "B" => 100.0,
            "A" => 0.1,
            "F" | "G" | "K" | "M" => 1.0,
            "TTS" | "AeBe" => 100.0,
            "L" | "T" | "Y" => 0.001,
            "N" => 10.0,
            "C" | "CS" | "CN" | "CJ" | "CH" | "CHd" | "S" | "MS" => 1e3,
            _ => 0.0,
        }
    }
}

/// The wind's pressure at `body` against the Sun's at Earth: every star of `lists` by its class, thinned by the
/// square of its distance (the difference of the distances from the arrival point, as the star's light has it,
/// at least 1 Ls). With no star known, a Sun at the arrival point.
fn wind_pressure(body: &BodyScan, lists: &[&[BodyScan]]) -> f32 {
    let here = body.distance_from_arrival_ls;
    let mut seen: Vec<i32> = Vec::new();
    let mut sum = 0.0;
    for star in lists.iter().flat_map(|l| l.iter()).filter(|b| !b.star_type.is_empty()) {
        if seen.contains(&star.body_id) {
            continue;
        }
        seen.push(star.body_id);
        let d = (star.distance_from_arrival_ls - here).abs().max(1.0);
        sum += wind(&star.star_type) * (AU_LS / d).powi(2);
    }
    if seen.is_empty() { (AU_LS / here.max(1.0)).powi(2) } else { sum }
}

/// The aurora of `body` among the system's bodies `lists` (for its stars), whose air thins by e every
/// `scale_height_m`, at `strength` (1 = as the planet has it): none on an airless body, without a magnetic
/// field or a star's wind, or with strength 0.
pub fn for_body(body: &BodyScan, lists: &[&[BodyScan]], scale_height_m: f32, strength: f32) -> Aurora {
    let Some(exo) = body.exo.as_ref().filter(|e| e.surface_pressure > 0.0) else { return Aurora::NONE };
    if strength <= 0.0 || body.radius <= 0.0 {
        return Aurora::NONE;
    }
    let (field, pressure) = (field(body), wind_pressure(body, lists));
    if field < MIN_FIELD || pressure <= 0.0 {
        return Aurora::NONE;
    }
    let radius = body.radius / EARTH_RADIUS_M;
    let standoff = 10.0 * field.cbrt() * pressure.powf(-1.0 / 6.0) / radius;
    if standoff < MIN_STANDOFF {
        return Aurora::NONE;
    }
    let ring = (1.0 / standoff).sqrt().min(1.0).asin().to_degrees().clamp(8.0, 45.0);
    let earth_ring = (0.1f32).sqrt();
    let flux = (pressure * field).powf(2.0 / 3.0) / (radius * radius * ring.to_radians().sin() / earth_ring);
    let own = (EARTH_STRENGTH + 0.25 * flux.log10()).min(1.0);
    if own < FAINTEST {
        return Aurora::NONE;
    }

    let (mut low, mut high, mut weight) = ([0.0f32; 3], [0.0f32; 3], 0.0f32);
    let mut nitrogen = 0.0;
    for gas in &exo.composition {
        let Some((l, h)) = gas_light(&gas.name) else { continue };
        let w = gas.percent.max(0.0);
        for i in 0..3 {
            low[i] += w * l[i];
            high[i] += w * h[i];
        }
        weight += w;
        if gas.name == "Nitrogen" {
            nitrogen = gas.percent / 100.0;
        }
    }
    let (low, high) = if weight > 0.0 { (normalised(low), normalised(high)) } else { ([0.25, 1.0, 0.35], [1.0, 0.15, 0.2]) };
    // The lower fringe: nitrogen's pink-violet where there is nitrogen, else the foot's own colour.
    let fringe = normalised(std::array::from_fn(|i| low[i] * (1.0 - nitrogen) + [0.9, 0.3, 0.8][i] * nitrogen));
    // Earth's curtains stand from about 100 km (12 scale heights of its air) to 250 km and more; the
    // same scale heights up, within what keeps them in the sky over a small body.
    let h = if scale_height_m > 0.0 { scale_height_m } else { 8000.0 };
    let base_m = (12.0 * h).clamp(30_000.0, 150_000.0).min(0.08 * body.radius).max(8_000.0);
    Aurora {
        strength: strength * own,
        base_m,
        top_m: base_m * 2.5,
        seed: 1000.0 * name_hash(&body.body_name, 2),
        low,
        high,
        fringe,
        ring_deg: ring,
        // A stronger aurora's ring is broader; never so broad that it closes over the pole.
        half_deg: (2.5 + 3.0 * own).min(0.6 * ring),
        // Earth's and Jupiter's poles lean about 10 degrees, Saturn's none.
        lean_deg: 14.0 * name_hash(&body.body_name, 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal_reader::{AtmosphereGas, ExoScan};

    fn star(class: &str) -> BodyScan {
        BodyScan { body_id: 0, body_name: "S".to_string(), star_type: class.to_string(), ..Default::default() }
    }

    /// A planet of Earth's size and mass, turning once in `day_s`, `ls` from the arrival point.
    fn planet(name: &str, class: &str, gases: &[(&str, f32)], day_s: f32, ls: f32) -> BodyScan {
        BodyScan {
            body_id: 1,
            body_name: name.to_string(),
            planet_class: class.to_string(),
            radius: EARTH_RADIUS_M,
            mass_em: 1.0,
            rotation_period: day_s,
            distance_from_arrival_ls: ls,
            exo: Some(ExoScan {
                surface_pressure: 101_325.0,
                composition: gases.iter().map(|(n, p)| AtmosphereGas { name: n.to_string(), percent: *p }).collect(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    const AIR: &[(&str, f32)] = &[("Nitrogen", 78.0), ("Oxygen", 21.0), ("Argon", 1.0)];

    fn at(body: &BodyScan, sun: &str) -> Aurora {
        for_body(body, &[&[star(sun)]], 8500.0, 1.0)
    }

    #[test]
    fn earth_has_its_ring_18_degrees_from_the_pole() {
        let a = at(&planet("Earth", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), "G");
        assert!((a.strength - EARTH_STRENGTH).abs() < 0.01, "{a:?}");
        assert!((a.ring_deg - 18.43).abs() < 0.1 && a.half_deg > 3.0 && a.half_deg < 6.0, "{a:?}");
        assert_eq!(a.base_m, 102_000.0);
        assert!(a.low[2] > a.low[1], "mostly nitrogen: violet at the foot, {a:?}");
        assert!(a.lean_deg >= 0.0 && a.lean_deg <= 14.0);
    }

    #[test]
    fn a_slow_planet_has_no_field_and_no_aurora() {
        // Venus: 243 days a turn, closer to the Sun.
        let venus = planet("Venus", "High metal content body", &[("CarbonDioxide", 96.5), ("Nitrogen", 3.5)], -243.0 * 86_400.0, 0.72 * AU_LS);
        assert!(field(&venus) < MIN_FIELD, "{}", field(&venus));
        assert_eq!(at(&venus, "G"), Aurora::NONE);
    }

    #[test]
    fn a_small_cold_body_has_none_unless_it_is_hot_inside() {
        let mut mars = planet("Mars", "Rocky body", &[("CarbonDioxide", 100.0)], 88_600.0, 1.52 * AU_LS);
        (mars.radius, mars.mass_em) = (3_390_000.0, 0.107);
        assert_eq!(at(&mars, "G"), Aurora::NONE);
        mars.volcanism = "minor silicate vapour geysers volcanism".to_string();
        assert!(field(&mars) > MIN_FIELD);
    }

    #[test]
    fn ice_has_no_core_to_make_a_field() {
        assert_eq!(at(&planet("I 1", "Icy body", AIR, EARTH_DAY_S, AU_LS), "G"), Aurora::NONE);
    }

    #[test]
    fn the_wind_decides_how_strong() {
        let near = at(&planet("P 1", "Earthlike body", AIR, EARTH_DAY_S, 0.3 * AU_LS), "G");
        let home = at(&planet("P 1", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), "G");
        let far = at(&planet("P 1", "Earthlike body", AIR, EARTH_DAY_S, 5.0 * AU_LS), "G");
        assert!(near.strength > home.strength && home.strength > far.strength && far.strength > 0.0, "{near:?} {home:?} {far:?}");
        // A stronger wind presses the field in: the ring lies further from the pole.
        assert!(near.ring_deg > home.ring_deg && home.ring_deg > far.ring_deg);
        assert_eq!(at(&planet("P 1", "Earthlike body", AIR, EARTH_DAY_S, 40.0 * AU_LS), "G"), Aurora::NONE, "too faint out there");
        assert_eq!(at(&planet("P 1", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), "DA"), Aurora::NONE, "a white dwarf has no wind");
        assert_eq!(at(&planet("P 1", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), "Y"), Aurora::NONE, "nor a brown dwarf to speak of");
        assert!(at(&planet("P 1", "Earthlike body", AIR, EARTH_DAY_S, 6.0 * AU_LS), "O").strength > 0.9);
    }

    #[test]
    fn a_far_companion_star_counts_by_its_own_distance() {
        let body = planet("P 2", "Earthlike body", AIR, EARTH_DAY_S, 100_000.0);
        let (a, b) = (star("G"), BodyScan { body_id: 5, distance_from_arrival_ls: 100_000.0 - AU_LS, ..star("G") });
        assert_eq!(for_body(&body, &[&[a.clone()]], 8500.0, 1.0), Aurora::NONE);
        let with = for_body(&body, &[&[a.clone(), b.clone()], &[b]], 8500.0, 1.0);
        assert!((with.strength - EARTH_STRENGTH).abs() < 0.01, "{with:?}");
    }

    #[test]
    fn the_air_gives_the_colour() {
        let green = |a: &Aurora| a.low[1] >= a.low[0] && a.low[1] >= a.low[2];
        assert!(green(&at(&planet("A 3", "Earthlike body", &[("CarbonDioxide", 100.0)], EARTH_DAY_S, AU_LS), "G")));
        let neon = at(&planet("A 2", "Earthlike body", &[("Neon", 100.0)], EARTH_DAY_S, AU_LS), "G");
        assert!(neon.low[0] > neon.low[1] && neon.low[0] > neon.low[2], "{neon:?}");
        let hydrogen = at(&planet("A 4", "Earthlike body", &[("Hydrogen", 100.0)], EARTH_DAY_S, AU_LS), "G");
        assert!(hydrogen.low[0] > hydrogen.low[2] && hydrogen.high[2] > hydrogen.high[0], "red foot, purple top: {hydrogen:?}");
    }

    #[test]
    fn no_air_or_no_strength_is_no_aurora() {
        let mut rock = planet("B 1", "Rocky body", AIR, EARTH_DAY_S, AU_LS);
        rock.exo = None;
        assert_eq!(at(&rock, "G"), Aurora::NONE);
        assert_eq!(for_body(&planet("B 2", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), &[&[star("G")]], 8500.0, 0.0), Aurora::NONE);
        assert_eq!(Aurora::NONE.assignments(), vec![("x614", "0".to_string())]);
    }

    #[test]
    fn each_planet_has_its_own_pattern_and_keeps_it() {
        let a = at(&planet("C 1", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), "G");
        let b = at(&planet("C 2", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), "G");
        assert_ne!(a.seed, b.seed);
        assert_eq!(a, at(&planet("C 1", "Earthlike body", AIR, EARTH_DAY_S, AU_LS), "G"));
        assert!(a.top_m > a.base_m);
        let rows: Vec<&str> = a.assignments().into_iter().map(|(n, _)| n).collect();
        assert_eq!(rows.len(), 16);
        assert!(rows.iter().all(|n| ["614", "615", "616", "617"].contains(&&n[1..])));
    }
}
