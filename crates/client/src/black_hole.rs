//! A black hole's accretion disc, for the shader mods (`scripts/ed-shader/edcas_black_hole.hlsl`, README.md
//! "Black holes", 2026-11-25): whether the hole the commander is at has one, its plane, its size and how hot
//! it is, from the journal's scans, written to IniParams rows 551 and 552, with the blackbody table the shader
//! colours it by in rows 560 to 591.
//!
//! A disc only where it would be: a stellar black hole has one when a companion star of its pair fills its Roche
//! lobe (Eggleton 1983, from the masses and the pair's separation at periapsis); a lone hole stays bare. The disc
//! lies in the pair's orbital plane and reaches out to the largest periodic orbit round the hole that crosses no
//! other (tidal truncation, Paczynski 1977; [`disc_edge`]), an oval. It is a thin Shakura-Sunyaev disc (1973) from the innermost stable orbit, 3 r_s, with
//! sigma T^4 = 3 G M Mdot / (8 pi R^3) (1 - sqrt(3 r_s / R)); the shader adds the gravitational redshift and the
//! Doppler shift of the orbiting gas (Luminet 1979). How much it accretes the journal does not say: 0.1 of the
//! Eddington luminosity (bright persistent X-ray binaries shine at 0.01 to 1 of it). Sagittarius A*
//! (`SupermassiveBlackHole`) accretes at about 3e-9 of Eddington (Genzel et al. 2010): the same formula makes its
//! flow a dim red-orange glow some thousand kelvin warm, out to 1e5 r_s (about its Bondi radius), optically thin: the
//! shader adds its light over the sky behind it (kind 3). The disc's
//! spin and the hole's (the journal has none) are left out: no jets, the Schwarzschild metric.
//!
//! The orientation is measured at one system, HIP 63835 ([`SKY_FROM_ROOT`], [`orbit_frame`]): three orbits there
//! fit to 0.1 degrees. That the rotation from the journal's frame into Elite's sky is the same in every system is
//! an assumption until a second system is measured.
//!
//! A fed disc has the gas stream from the companion ([`Stream`]): its path from the inner Lagrange point to the
//! disc's rim, worked out here, and where the companion stands now.

use crate::journal_reader::{BodyScan, OrbitScan};

/// What the values file carries for the disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    /// The body Elite bends the light round (the black hole or neutron star nearest the commander) is a black hole:
    /// `x553`, the switch of EDCAS's lens. Round a neutron star Elite's constant is not r_s / r (about 4 r_s / r at
    /// Plooe Thoi EP-R d4-9 A, README-ELITE.md "Black holes"), so Elite's own sky and stars stay there.
    pub hole: bool,
    pub kind: Kind,
    /// The temperature scale T_s of `T(R) = T_s (R / r_s)^(-3/4) (1 - sqrt(3 r_s / R))^(1/4)`, kelvin.
    pub t_scale: f32,
    /// The outer edge in Schwarzschild radii.
    pub outer: f32,
    /// The disc's axis in Elite's sky frame (unit), the gas orbiting anticlockwise round it.
    pub normal: [f32; 3],
    /// The hole's Schwarzschild radius in metres (`w560`): the gas's orbital periods, for the turbulence's turning.
    /// 0 with [`Kind::Supermassive`] and without a disc, as the next two.
    pub r_s: f32,
    /// The irradiation's temperature scale T_i, kelvin (`w561`): the inner disc's X-rays heat the outer disc's
    /// surface to `T_i (R / r_s)^(-1/2)` ([`t_irradiation`]).
    pub t_irr: f32,
    /// The disc's pressure scale height over its radius at the outer edge (`w562`, [`rim_aspect`]): the shader
    /// draws the photosphere of a disc that thick, flaring as R^(9/8).
    pub aspect: f32,
    /// The gas stream that feeds the disc (`w563` to `w574`); [`Stream::NONE`] without one.
    pub stream: Stream,
    /// The rim's outline, r over [`Disc::outer`] as a cubic in the cosine of the angle from the companion
    /// (`w576` to `w579`, [`disc_edge`]); [1, 0, 0, 0] round.
    pub outline: [f32; 4],
}

/// The gas stream from the companion's inner Lagrange point to the disc's rim, in the disc's plane: x from the
/// hole to the companion, y ahead of it (the way it moves), lengths in Schwarzschild radii.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stream {
    /// From the hole to the companion now, in Elite's sky frame (unit; `w563` to `w565`).
    pub star: [f32; 3],
    /// The inner Lagrange point's distance from the hole (`w566`); 0: no stream.
    pub l1: f32,
    /// The path's middle (`w567`, `w568`).
    pub mid: [f32; 2],
    /// Where it meets the rim, radians ahead of the companion (`w569`).
    pub impact: f32,
    /// The Gaussian width of its cross-section (`w570`).
    pub sigma: f32,
    /// Its optical depth straight across, at the Lagrange point and at the rim (`w571`, `w572`).
    pub tau: [f32; 2],
    /// The gas's temperature, the companion's surface's, kelvin (`w573`): the stream's light, and the star's that
    /// heats the disc.
    pub temperature: f32,
    /// The companion's radius (`w574`) and how far it is from the hole now (`w575`).
    pub star_radius: f32,
    pub separation: f32,
}

impl Stream {
    pub const NONE: Stream = Stream { star: [0.0; 3], l1: 0.0, mid: [0.0; 2], impact: 0.0, sigma: 0.0, tau: [0.0; 2], temperature: 0.0, star_radius: 0.0, separation: 0.0 };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    None,
    /// Fed by a companion that fills its Roche lobe.
    Companion,
    /// Sagittarius A*'s dim flow.
    Supermassive,
}

impl Disc {
    pub const NONE: Disc = Disc { hole: false, kind: Kind::None, t_scale: 0.0, outer: 0.0, normal: [0.0, 1.0, 0.0], r_s: 0.0, t_irr: 0.0, aspect: 0.0, stream: Stream::NONE, outline: [1.0, 0.0, 0.0, 0.0] };

    /// The values file's lines: `x551` on, `y551` T_s, `z551` the outer edge, `w551` the kind; `x552`..`z552` the
    /// axis; rows 560 to 591 the blackbody table (only while on, it never changes).
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        let hole = ("x553", if self.hole { "1" } else { "0" }.to_string());
        if self.kind == Kind::None {
            return vec![("x551", "0".into()), hole];
        }
        let kind = match self.kind {
            Kind::None => 0,
            Kind::Companion => 1,
            Kind::Supermassive => 3,
        };
        let [nx, ny, nz] = self.normal;
        let mut out = vec![
            ("x551", "1".to_string()),
            ("y551", format!("{:.1}", self.t_scale)),
            ("z551", format!("{:.1}", self.outer)),
            ("w551", kind.to_string()),
            ("x552", format!("{nx:.5}")),
            ("y552", format!("{ny:.5}")),
            ("z552", format!("{nz:.5}")),
            ("w560", format!("{:.1}", self.r_s)),
            ("w561", format!("{:.1}", self.t_irr)),
            ("w562", format!("{:.5}", self.aspect)),
        ];
        let st = &self.stream;
        let values = [st.star[0], st.star[1], st.star[2], st.l1, st.mid[0], st.mid[1], st.impact, st.sigma, st.tau[0], st.tau[1], st.temperature, st.star_radius, st.separation];
        for (name, v) in STREAM_NAMES.iter().zip(values) {
            out.push((name, if v.abs() >= 100.0 { format!("{v:.1}") } else { format!("{v:.5}") }));
        }
        for (name, v) in OUTLINE_NAMES.iter().zip(self.outline) {
            out.push((name, format!("{v:.4}")));
        }
        out.push(hole);
        for (name, v) in TABLE_NAMES.iter().zip(blackbody_table().iter().flatten()) {
            out.push((name.as_str(), format!("{v:.6e}")));
        }
        out
    }
}

/// The stream's IniParams names, in the order of [`Stream`]'s values.
const STREAM_NAMES: [&str; 13] = ["w563", "w564", "w565", "w566", "w567", "w568", "w569", "w570", "w571", "w572", "w573", "w574", "w575"];
/// The rim's outline's IniParams names, the cubic's coefficients from the constant up.
const OUTLINE_NAMES: [&str; 4] = ["w576", "w577", "w578", "w579"];

/// The first row of the blackbody table and its size: linear sRGB radiance at `TABLE_LOG_T0 + i * TABLE_STEP`
/// (log10 kelvin), in units of the Sun's surface luminance (5778 K: luminance 1).
pub const TABLE_ROW: u32 = 560;
pub const TABLE_ROWS: usize = 32;
pub const TABLE_LOG_T0: f64 = 3.0;
pub const TABLE_STEP: f64 = 5.0 / 31.0;
/// The table's IniParams names, `x560`, `y560`, `z560`, `x561` ...
static TABLE_NAMES: std::sync::LazyLock<Vec<String>> =
    std::sync::LazyLock::new(|| (0..TABLE_ROWS as u32).flat_map(|i| ['x', 'y', 'z'].map(move |c| format!("{c}{}", TABLE_ROW + i))).collect());

const G: f64 = 6.674_30e-11;
const C: f64 = 299_792_458.0;
const SIGMA: f64 = 5.670_374e-8;
const SUN_KG: f64 = 1.988_47e30;
/// The Eddington luminosity per solar mass (ionised hydrogen, 4 pi G M m_p c / sigma_T), watts.
const EDDINGTON_PER_SUN: f64 = 1.257e31;
/// The accretion efficiency down to the innermost stable orbit of a Schwarzschild hole, 1 - sqrt(8/9).
const EFFICIENCY: f64 = 0.057_191;
/// How much of the Eddington luminosity a fed stellar hole's disc gives (an assumption, the module's doc).
const FED: f64 = 0.1;
/// Sagittarius A*'s share of it.
const SGR_A: f64 = 3e-9;
/// The outer edge of Sagittarius A*'s flow, r_s.
const SGR_A_OUTER: f64 = 1e5;

/// A black hole's class in the journal.
pub fn is_black_hole(b: &BodyScan) -> bool {
    matches!(b.star_type.as_str(), "H" | "SupermassiveBlackHole")
}

/// A body Elite bends the light round with its lensing skybox: a black hole or a neutron star.
fn bends_light(b: &BodyScan) -> bool {
    is_black_hole(b) || b.star_type == "N"
}

/// Eggleton's (1983) Roche lobe radius over the separation, for the body of mass ratio `q` (its mass over the
/// other's): 0.49 q^(2/3) / (0.6 q^(2/3) + ln(1 + q^(1/3))), within 1 % for every q.
pub fn roche_lobe(q: f64) -> f64 {
    let q3 = q.cbrt();
    0.49 * q3 * q3 / (0.6 * q3 * q3 + (1.0 + q3).ln())
}

/// The edge of the disc round a hole of the mass share `hole` (its mass over the pair's), from
/// `scripts/ed-shader/disc_edge.py` (regenerate, never edit by hand): the largest periodic orbit round the hole that
/// crosses no other in the restricted three-body problem (Paczynski 1977). Rows: the mass share, the orbit's greatest
/// distance over the pair's separation, and its outline r / r_max as a cubic in the cosine of the angle from the
/// companion (the constant first). The 0.9 of the hole's Roche lobe drawn before 0.43.393 holds for a light
/// companion only: at HIP 63835 (the companion 4.8 times the hole) it is 0.229 of the separation, the orbit 0.166.
const DISC_EDGE: [[f64; 6]; 13] = [
    [0.03, 0.0898, 0.9824, 0.0709, -0.0624, -0.0180],
    [0.05, 0.1051, 0.9823, 0.0693, -0.0588, -0.0173],
    [0.08, 0.1261, 0.9769, 0.0818, -0.0602, -0.0212],
    [0.12, 0.1476, 0.9758, 0.0854, -0.0622, -0.0233],
    [0.17, 0.1657, 0.9734, 0.0882, -0.0588, -0.0239],
    [0.25, 0.1978, 0.9689, 0.0999, -0.0627, -0.0293],
    [0.35, 0.2540, 0.9499, 0.1506, -0.0809, -0.0545],
    [0.50, 0.3090, 0.9640, 0.1338, -0.0989, -0.0589],
    [0.65, 0.4041, 0.9807, 0.0954, -0.1620, -0.0679],
    [0.80, 0.4803, 0.9879, 0.0478, -0.1706, -0.0486],
    [0.90, 0.5433, 0.9895, 0.0362, -0.1645, -0.0412],
    [0.95, 0.5851, 0.9911, 0.0288, -0.1525, -0.0334],
    [0.97, 0.5940, 0.9940, 0.0244, -0.1263, -0.0264],
];

/// The disc's edge round a hole of the mass share `hole`: its greatest distance over the pair's separation and the
/// outline's cubic ([`DISC_EDGE`], linear between its rows).
pub fn disc_edge(hole: f64) -> (f64, [f64; 4]) {
    let last = DISC_EDGE.len() - 1;
    let i = DISC_EDGE.iter().position(|r| r[0] > hole).unwrap_or(last + 1).clamp(1, last);
    let (a, b) = (DISC_EDGE[i - 1], DISC_EDGE[i]);
    let t = ((hole - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
    let at = |k: usize| a[k] + t * (b[k] - a[k]);
    (at(1), [at(2), at(3), at(4), at(5)])
}

/// The outline's value at `c`, the cosine of the angle from the companion.
fn outline_at(k: &[f64; 4], c: f64) -> f64 {
    k[0] + c * (k[1] + c * (k[2] + c * k[3]))
}

/// The temperature scale T_s of a thin disc round `solar_masses` accreting at `eddington` of the Eddington
/// luminosity, kelvin: (3 G M Mdot / (8 pi sigma r_s^3))^(1/4).
pub fn t_scale(solar_masses: f64, eddington: f64) -> f64 {
    let m = solar_masses * SUN_KG;
    let r_s = 2.0 * G * m / (C * C);
    let mdot = accretion_rate(solar_masses, eddington);
    (3.0 * G * m * mdot / (8.0 * std::f64::consts::PI * SIGMA * r_s.powi(3))).powf(0.25)
}

/// The accretion rate of `solar_masses` at `eddington` of the Eddington luminosity, kg/s.
fn accretion_rate(solar_masses: f64, eddington: f64) -> f64 {
    eddington * EDDINGTON_PER_SUN * solar_masses / (EFFICIENCY * C * C)
}

/// How much of the accretion's power `Mdot c^2` heats the outer disc's surface as X-rays from the inner disc: the
/// constant C of Dubus et al. 1999 (eqs. 20, 21: `T_irr^4 = C Mdot c^2 / (4 pi sigma R^2)`, C about 5e-4 from the
/// observed outer discs of X-ray binaries; it holds the X-ray albedo and the angle the light meets the flared
/// surface at).
const IRRADIATION: f64 = 5e-4;
/// The viscosity's alpha of a hot, ionised disc (0.1 to 0.4 from the decay of dwarf nova and X-ray transient
/// outbursts, King, Pringle & Livio 2007).
const ALPHA: f64 = 0.1;

/// The irradiation's temperature scale T_i, kelvin: the outer disc's surface is heated to `T_i (R / r_s)^(-1/2)`.
/// Past R = 3 r_s / (4 C), 1500 r_s, it is hotter than the gas's own heating makes it: a fed disc's rim is some
/// 12 000 K, not 4000 K (HIP 63835 B: 11 900 K at 75 900 r_s).
pub fn t_irradiation(solar_masses: f64, eddington: f64) -> f64 {
    let r_s = r_s_metres(solar_masses);
    (IRRADIATION * accretion_rate(solar_masses, eddington) * C * C / (4.0 * std::f64::consts::PI * SIGMA * r_s * r_s)).powf(0.25)
}

/// The pressure scale height over the radius at `radius_m` of a disc round `solar_masses` at `eddington`:
/// Shakura & Sunyaev's outer zone (gas pressure, Kramers' opacity; Frank, King & Raine, eq. 5.49):
/// `H / R = 1.7e-2 alpha^(-1/10) Mdot16^(3/20) m1^(-3/8) R10^(1/8)`, Mdot in 10^16 g/s, R in 10^10 cm. The
/// photosphere, the surface one sees, lies some 4 of these up: 7 degrees over the plane at HIP 63835 B's rim.
/// (0.43.387 to 0.43.389 drew 12 degrees, the angle the discs of X-ray binaries shadow their X-rays to, de Jong et
/// al. 1996: that is where a grazing X-ray is stopped, in gas far too thin to be seen, and it made the disc a
/// tyre.)
pub fn aspect(solar_masses: f64, eddington: f64, radius_m: f64) -> f64 {
    let mdot16 = accretion_rate(solar_masses, eddington) * 1e3 / 1e16;
    1.7e-2 * ALPHA.powf(-0.1) * mdot16.powf(0.15) * solar_masses.powf(-0.375) * (radius_m * 100.0 / 1e10).powf(0.125)
}

/// The disc's temperature at `r` Schwarzschild radii (0 inside the innermost stable orbit): the shader's formula, for
/// the tests.
#[cfg(test)]
pub fn temperature(t_scale: f64, r: f64) -> f64 {
    if r <= 3.0 {
        return 0.0;
    }
    t_scale * r.powf(-0.75) * (1.0 - (3.0 / r).sqrt()).powf(0.25)
}

/// The disc at the black hole the commander is at: `near` when it is one, else the system's black hole or neutron
/// star closest to it by the distance from the arrival point (the journal's only measure of where bodies are), when
/// that is a black hole. [`Disc::NONE`] (and `hole` false)
/// without one.
pub fn at(near: Option<&BodyScan>, lists: &[&[BodyScan]]) -> Disc {
    at_time(near, lists, chrono::Utc::now().timestamp())
}

/// [`at`] at `now` (seconds since 1970, UTC): the companion moves on its orbit, and the stream with it.
pub fn at_time(near: Option<&BodyScan>, lists: &[&[BodyScan]], now: i64) -> Disc {
    let bodies: Vec<&BodyScan> = lists.iter().flat_map(|l| l.iter()).collect();
    match lens_body(near, lists) {
        Some(lens) if is_black_hole(lens) => Disc { hole: true, ..of_hole(lens, &bodies, now) },
        _ => Disc::NONE,
    }
}

/// The body Elite bends the light round: `near` when it is a black hole or neutron star, else the system's one
/// closest to it by the distance from the arrival point, a hole with a disc before a dark one as close. Each body
/// once, the first list's copy (the journal's: its orbit and distance) before the server's; one whose distance the
/// server did not have after every one whose distance is known (HIP 63835, 2026-12-12: the server has none for its
/// four stars, so all stood at 0 ls with the arrival point and D, dark, came before B, fed by its O star). `None`
/// while no such body is known: the journal's auto-scan covers the arrival star (not Sagittarius A*: the game writes
/// no scan of it), the rest come with the FSS or from the server.
pub fn lens_body<'a>(near: Option<&'a BodyScan>, lists: &[&'a [BodyScan]]) -> Option<&'a BodyScan> {
    if let Some(b) = near.filter(|b| bends_light(b)) {
        return Some(b);
    }
    let here = near.map_or(0.0, |b| b.distance_from_arrival_ls);
    let bodies: Vec<&BodyScan> = lists.iter().flat_map(|l| l.iter()).collect();
    let mut lenses: Vec<&BodyScan> = Vec::new();
    for b in bodies.iter().copied().filter(|b| bends_light(b)) {
        if !lenses.iter().any(|l| l.body_id == b.body_id) {
            lenses.push(b);
        }
    }
    let lit = |b: &BodyScan| is_black_hole(b) && of_hole(b, &bodies, 0).kind != Kind::None;
    lenses.into_iter().min_by(|a, b| {
        a.distance_unknown
            .cmp(&b.distance_unknown)
            .then((a.distance_from_arrival_ls - here).abs().total_cmp(&(b.distance_from_arrival_ls - here).abs()))
            .then_with(|| lit(b).cmp(&lit(a)))
    })
}

/// Whether `body` is the server's copy and the pair itself goes round something whose orbit is not known (the server
/// keeps no barycentres): the disc would stand wrong until the journal's scans turn it (80 degrees at HIP 63835), so
/// it waits for them.
fn unplaced(body: &BodyScan, bodies: &[&BodyScan]) -> bool {
    body.scan_type == "API" && !orbit_frame(body, bodies).is_some_and(|f| f.1)
}

/// Whether the scans that say if a star feeds `hole` are there: its own and those of the stars of its pair, the
/// journal's or the server's.
fn pair_scanned(hole: &BodyScan, bodies: &[&BodyScan]) -> bool {
    let pair = hole.parents.first().map(|p| p.body_id);
    let scanned = |id: i32| bodies.iter().any(|b| b.body_id == id && b.orbit.is_some() && !unplaced(b, bodies));
    scanned(hole.body_id)
        && bodies
            .iter()
            .filter(|b| b.body_id != hole.body_id && !b.star_type.is_empty() && pair.is_some() && b.parents.first().map(|p| p.body_id) == pair)
            .all(|b| scanned(b.body_id))
}

/// How EDCAS's copy of Elite's star shader (`shader_mods::STAR_VS`) stands, which the lens and the disc wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensCopy {
    /// No game folder with EDCAS's shader mods in it.
    NotInstalled,
    /// No copy, and the game's 3DMigoto file is from before it could bring one into the running game
    /// (`shader_mods::brings_in_shaders`): Update replaces it, with the game closed.
    OldDll,
    /// No copy yet, and the game has not made the shader in this session: it does so when it draws the hole's sky.
    Waiting,
    /// The game made the shader: EDCAS's copy is being made and loaded, a matter of seconds.
    Loading,
    /// The copy could not be made or the game did not take it (`shader_mods::star_lens_failure`): the game's own runs.
    Failed,
    /// The copy is there; whether this game makes the sky shader EDCAS replaces (`shader_mods::SKY_LENS_PS`) is not
    /// known yet: the game session at a black hole shows it.
    Unconfirmed,
    /// The copy is there, but a game session at a black hole made no `shader_mods::SKY_LENS_PS`:
    /// `edcas.ini`'s override never runs, the game's own black hole stays.
    SkyNotMade,
    Ready,
}

/// What the black hole effects do where the commander is, for the settings window and the diagnostics (a lone
/// hole without a disc, or a lens waiting for the star shader's copy, looks the same as a fault from the game).
/// Empty while they are off or no black hole or neutron star of the system is known.
pub fn status(on: bool, near: Option<&BodyScan>, lists: &[&[BodyScan]], copy: LensCopy) -> String {
    let Some(lens) = lens_body(near, lists).filter(|_| on) else { return String::new() };
    let name = &lens.body_name;
    if !is_black_hole(lens) {
        return format!("{name} is a neutron star: the game's own lens there (EDCAS's lens is for black holes only)");
    }
    match copy {
        LensCopy::NotInstalled => return format!("{name} is a black hole, but EDCAS's shader mods are not installed in the game folder"),
        LensCopy::OldDll => {
            return format!(
                "{name} is a black hole, but the 3DMigoto file in the game folder is too old to bring EDCAS's lens and disc into the running game: close the game, press Update under Shader Mods and start it again (once; later black holes need no restart)"
            )
        }
        LensCopy::Waiting => {
            return format!(
                "{name} is a black hole. EDCAS's lens and disc come on by themselves, without a restart, a few seconds after the game first draws its sky. If they do not come with the hole in view, please send the diagnostics (Settings, Save Diagnostics)"
            )
        }
        LensCopy::Loading => return format!("{name} is a black hole. EDCAS's lens and disc are being brought into the running game: a few seconds, no restart"),
        LensCopy::Failed => {
            return format!(
                "{name} is a black hole, but the game did not take EDCAS's star shader: the game's own black hole stays. Please send the diagnostics (Settings, Save Diagnostics)"
            )
        }
        LensCopy::SkyNotMade => {
            return format!(
                "{name} is a black hole, but this game did not make the sky shader EDCAS replaces ({}) while it drew a black hole's stars: EDCAS's lens and disc cannot show, the game's own black hole stays. Please send the diagnostics (Settings, Save Diagnostics)",
                crate::shader_mods::SKY_LENS_PS.join(" or ")
            )
        }
        LensCopy::Ready | LensCopy::Unconfirmed => {}
    }
    let bodies: Vec<&BodyScan> = lists.iter().flat_map(|l| l.iter()).collect();
    let disc = match of_hole(lens, &bodies, 0).kind {
        Kind::Companion => "an accretion disc fed by its companion star",
        Kind::Supermassive => "its accretion flow, as faint as the real one's (it takes in almost nothing): next to invisible",
        Kind::None if !pair_scanned(lens, &bodies) => {
            "no disc yet: whether a star feeds one needs the scans of the hole and the stars of its pair (the discovery scanner or the FSS)"
        }
        Kind::None => "no disc, as no star of its pair fills its Roche lobe: a lone black hole is dark",
    };
    let check = if copy == LensCopy::Unconfirmed {
        ". Not yet confirmed that this game makes the sky shader EDCAS replaces: if the game's own black hole stays, please send the diagnostics (Settings, Save Diagnostics)"
    } else {
        ""
    };
    let size = match of_hole(lens, &bodies, 0).kind {
        Kind::Companion => "drawn larger than it is, so it can be seen in its disc",
        _ => "to scale (small from afar, it grows as you close in)",
    };
    format!("{name}: EDCAS's lens, {size}; {disc}{check}")
}

/// The disc of `hole`, among the system's `bodies`.
pub fn of_hole(hole: &BodyScan, bodies: &[&BodyScan], now: i64) -> Disc {
    let mass = hole.orbit.map_or(0.0, |o| f64::from(o.stellar_mass));
    if hole.star_type == "SupermassiveBlackHole" {
        let mass = if mass > 0.0 { mass } else { 4.3e6 };
        return Disc { hole: true, kind: Kind::Supermassive, t_scale: t_scale(mass, SGR_A) as f32, outer: SGR_A_OUTER as f32, ..Disc::NONE };
    }
    if mass <= 0.0 {
        return Disc::NONE;
    }
    fed(hole, mass, bodies, now).unwrap_or(Disc::NONE)
}

fn r_s_metres(solar_masses: f64) -> f64 {
    2.0 * G * solar_masses * SUN_KG / (C * C)
}

/// The disc fed by a companion of `hole`'s pair that fills its Roche lobe at periapsis, if there is one.
fn fed(hole: &BodyScan, mass: f64, bodies: &[&BodyScan], now: i64) -> Option<Disc> {
    let pair = hole.parents.first()?.body_id;
    let h = hole.orbit?;
    for star in bodies.iter().filter(|b| b.body_id != hole.body_id && !is_black_hole(b) && !b.star_type.is_empty()) {
        if star.parents.first().map(|p| p.body_id) != Some(pair) || star.radius <= 0.0 || unplaced(star, bodies) {
            continue;
        }
        let Some(o) = star.orbit.filter(|o| o.stellar_mass > 0.0) else { continue };
        let m2 = f64::from(o.stellar_mass);
        // Each orbits the pair's barycentre: the separation is the sum of the two semi-major axes (or one of them
        // scaled by the masses when the other is missing).
        let (a1, a2) = (f64::from(h.semi_major_axis), f64::from(o.semi_major_axis));
        let a = match (a1 > 0.0, a2 > 0.0) {
            (true, true) => a1 + a2,
            (true, false) => a1 * (1.0 + mass / m2),
            (false, true) => a2 * (1.0 + m2 / mass),
            (false, false) => continue,
        };
        let periapsis = a * (1.0 - f64::from(o.eccentricity.max(h.eccentricity)).clamp(0.0, 0.99));
        if f64::from(star.radius) < periapsis * roche_lobe(m2 / mass) {
            continue;
        }
        let (edge, outline) = disc_edge(mass / (mass + m2));
        let outer = edge * periapsis / r_s_metres(mass);
        return Some(Disc {
            hole: true,
            kind: Kind::Companion,
            t_scale: t_scale(mass, FED) as f32,
            outer: outer as f32,
            normal: orbit_axis(star, bodies),
            r_s: r_s_metres(mass) as f32,
            t_irr: t_irradiation(mass, FED) as f32,
            aspect: aspect(mass, FED, outer * r_s_metres(mass)) as f32,
            stream: stream(star, &o, mass, a, outer, &outline, bodies, now).unwrap_or(Stream::NONE),
            outline: outline.map(|v| v as f32),
        });
    }
    None
}

type M3 = [[f64; 3]; 3];

fn mul(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn turn(m: &M3, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| (0..3).map(|k| m[i][k] * v[k]).sum())
}

fn rz(degrees: f64) -> M3 {
    let (s, c) = degrees.to_radians().sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

fn rx(degrees: f64) -> M3 {
    let (s, c) = degrees.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

/// From the frame the journal's orbits of a system's outermost bodies are counted in to Elite's sky frame (the
/// frame of the hole's direction the shader gets). Measured at HIP 63835 (ed_frame66805, 2026-12-11,
/// `ed-captures/blackhole/frame6.py`; scripts/ed-shader/README.md "The orbits' frame"): the companion's place from
/// Elite's depth buffer and three black holes' from the lens constants give three orbits (A-B, C-D, and the two
/// pairs round each other), and with this rotation and [`orbit_frame`] all three bodies lie within 0.1 degrees of
/// where the journal's elements put them. It is **not** the same in every system: at V1487 Aquilae (ed_frame28216,
/// 2026-12-18) the companion stands 48 degrees from this place and 14 degrees off the plane, a turn of 54 degrees about
/// the sky's y axis fits to 2. The shader therefore takes the star's place from Elite's frame constants where it can
/// (edcas_black_hole.hlsl, `cb1Was`) and this prediction is its fallback (the first frame, another star lit).
const SKY_FROM_ROOT: M3 = [
    [-0.636_157_117, 0.505_118_077, 0.583_232_245],
    [0.372_984_611, 0.863_049_835, -0.340_628_042],
    [-0.675_415_874, 0.000_843_699, -0.737_436_563],
];

/// The frame of `body`'s orbit in Elite's sky frame: x to the ascending node, z the orbit's axis **against** the
/// motion (a body stands at the angle -(argument of periapsis + true anomaly) from x). An orbit's node and
/// inclination are counted in the frame of its parent's orbit, turned on by the parent's argument of periapsis
/// (measured, [`SKY_FROM_ROOT`]). The second value: every parent's orbit was known. A body is in several lists
/// (the journal's, the server's), and not every copy of a barycentre has its orbit: the first copy that has one
/// counts (0.43.388 took the first copy, found none at HIP 63835 and drew the disc 80 degrees off). The last
/// parent is the system's root, which has no orbit.
fn orbit_frame(body: &BodyScan, bodies: &[&BodyScan]) -> Option<(M3, bool)> {
    let o = body.orbit?;
    let mut m = mul(&rz(f64::from(o.ascending_node)), &rx(f64::from(o.inclination)));
    let mut whole = true;
    let above = body.parents.len().saturating_sub(1);
    for parent in &body.parents[..above] {
        let known = bodies.iter().filter(|b| b.body_id == parent.body_id).find_map(|b| b.orbit.filter(|o| o.period > 0.0));
        let Some(po) = known else {
            whole = false;
            break;
        };
        let frame = mul(&mul(&rz(f64::from(po.ascending_node)), &rx(f64::from(po.inclination))), &rz(-f64::from(po.periapsis)));
        m = mul(&frame, &m);
    }
    Some((mul(&SKY_FROM_ROOT, &m), whole))
}

/// The axis the bodies of `body`'s pair go round anticlockwise, in Elite's sky frame: the disc's axis.
fn orbit_axis(body: &BodyScan, bodies: &[&BodyScan]) -> [f32; 3] {
    match orbit_frame(body, bodies) {
        Some((m, _)) => turn(&m, [0.0, 0.0, -1.0]).map(|v| v as f32),
        None => [0.0, 1.0, 0.0],
    }
}

/// The true anomaly (degrees) of an orbit at `now`, and its distance over the semi-major axis.
fn anomaly(o: &OrbitScan, now: i64) -> (f64, f64) {
    let e = f64::from(o.eccentricity).clamp(0.0, 0.99);
    let m = (f64::from(o.mean_anomaly) + 360.0 * (now - o.epoch) as f64 / o.period).to_radians();
    let mut big_e = m;
    for _ in 0..40 {
        big_e = m + e * big_e.sin();
    }
    let nu = 2.0 * ((1.0 + e).sqrt() * (big_e / 2.0).sin()).atan2((1.0 - e).sqrt() * (big_e / 2.0).cos());
    (nu.to_degrees(), 1.0 - e * big_e.cos())
}

/// Where `body` stands from its pair's barycentre at `now`, in Elite's sky frame (unit). For a companion star that
/// is also its direction from the hole, which stands opposite.
fn direction(body: &BodyScan, bodies: &[&BodyScan], now: i64) -> Option<[f64; 3]> {
    let o = body.orbit.filter(|o| o.period > 0.0 && o.epoch > 0)?;
    let (nu, _) = anomaly(&o, now);
    // without every parent's orbit the place is a guess: no stream then
    let (frame, _) = orbit_frame(body, bodies).filter(|f| f.1)?;
    let m = mul(&frame, &rz(-(f64::from(o.periapsis) + nu)));
    Some(turn(&m, [1.0, 0.0, 0.0]))
}

/// The opacity of ionised hydrogen to electron scattering, m^2/kg.
const KAPPA_ES: f64 = 0.034;

/// The stream of `star` (its orbit `o`) to a hole of `mass` suns, `a` metres away at periapsis, whose disc reaches
/// `outer` r_s (at its widest; `outline` its shape, [`disc_edge`]). Lubow & Shu 1975: the gas leaves the inner Lagrange point at the speed of sound of the star's
/// surface, at the angle theta_s ahead of the line to the hole (cos 2 theta_s = -4/(3A) + sqrt(1 - 8/(9A)), A the
/// potential's second derivative there), and falls freely in the two bodies' field; its cross-section is a
/// Gaussian of width c_s / (Omega sqrt(A)). Its optical depth across is the electron scattering of the disc's
/// accretion rate through that width at the gas's speed.
#[allow(clippy::too_many_arguments)]
fn stream(star: &BodyScan, o: &OrbitScan, mass: f64, a: f64, outer: f64, outline: &[f64; 4], bodies: &[&BodyScan], now: i64) -> Option<Stream> {
    // the companion's place changes by a quarter of a degree per step: the values are not rewritten more often
    let step = (o.period / 1440.0).max(1.0);
    let now = ((now as f64 / step).round() * step) as i64;
    let dir = direction(star, bodies, now)?;
    let m_star = f64::from(o.stellar_mass);
    let r_s = r_s_metres(mass);
    let omega = (G * (mass + m_star) * SUN_KG / (a * a * a)).sqrt();
    // ionised hydrogen and helium, mean molecular weight 0.6: c_s^2 = k T / (0.6 m_p)
    let c_s = (13_757.0 * f64::from(star.surface_temperature).max(1000.0)).sqrt();
    let path = stream_path(mass / (mass + m_star), c_s / (omega * a), outer * r_s / a, outline)?;
    let sigma = c_s / (omega * path.curvature.sqrt());
    let tau = KAPPA_ES * accretion_rate(mass, FED) / ((2.0 * std::f64::consts::PI).sqrt() * sigma * c_s);
    let k = a / r_s;
    Some(Stream {
        star: dir.map(|v| v as f32),
        l1: (path.l1 * k) as f32,
        mid: [(path.mid[0] * k) as f32, (path.mid[1] * k) as f32],
        impact: path.impact as f32,
        sigma: (sigma / r_s) as f32,
        tau: [tau as f32, (tau * c_s / (path.speed * omega * a)) as f32],
        temperature: star.surface_temperature,
        star_radius: (f64::from(star.radius) / r_s) as f32,
        separation: (a * anomaly(o, now).1 / r_s) as f32,
    })
}

/// A stream's path in units of the two bodies' distance, the hole at the origin, the star at x = 1, y ahead.
struct StreamPath {
    /// The inner Lagrange point's x.
    l1: f64,
    /// The potential's second derivative there, A.
    curvature: f64,
    /// The path's middle by its length.
    mid: [f64; 2],
    /// The azimuth where it reaches the disc's rim, radians.
    impact: f64,
    /// Its speed there, in units of the orbital speed scale Omega a.
    speed: f64,
}

/// The free fall from the inner Lagrange point to the rim round a hole of the mass share `hole`, the gas leaving at
/// the speed `eps` (the restricted three-body problem in the frame turning with the pair): the rim `rim` at its
/// widest, `outline` its shape ([`disc_edge`]). `None` when the disc reaches the Lagrange point or the gas never
/// gets to the rim.
fn stream_path(hole: f64, eps: f64, rim: f64, outline: &[f64; 4]) -> Option<StreamPath> {
    let star = 1.0 - hole;
    // the barycentre is at x = star; the pull along the axis between the two is zero at the Lagrange point
    let pull = |x: f64| (x - star) - hole / (x * x) + star / ((1.0 - x) * (1.0 - x));
    let (mut lo, mut hi) = (1e-6, 1.0 - 1e-6);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if pull(mid) < 0.0 { lo = mid } else { hi = mid }
    }
    let l1 = 0.5 * (lo + hi);
    if rim >= l1 {
        return None;
    }
    let curvature = hole / l1.powi(3) + star / (1.0 - l1).powi(3);
    let theta = 0.5 * (-4.0 / (3.0 * curvature) + (1.0 - 8.0 / (9.0 * curvature)).sqrt()).acos();
    let acc = |p: [f64; 4]| -> [f64; 4] {
        let (x, y, vx, vy) = (p[0], p[1], p[2], p[3]);
        let r1 = (x * x + y * y).powf(1.5);
        let r2 = ((x - 1.0) * (x - 1.0) + y * y).powf(1.5);
        [vx, vy, 2.0 * vy + (x - star) - hole * x / r1 - star * (x - 1.0) / r2, -2.0 * vx + y - hole * y / r1 - star * y / r2]
    };
    let add = |p: [f64; 4], k: [f64; 4], h: f64| -> [f64; 4] { std::array::from_fn(|i| p[i] + h * k[i]) };
    let mut p = [l1, 0.0, -eps * theta.cos(), eps * theta.sin()];
    let mut points = vec![(0.0, [p[0], p[1]])];
    let h = 1e-3;
    for _ in 0..20_000 {
        let k1 = acc(p);
        let k2 = acc(add(p, k1, 0.5 * h));
        let k3 = acc(add(p, k2, 0.5 * h));
        let k4 = acc(add(p, k3, h));
        let next: [f64; 4] = std::array::from_fn(|i| p[i] + h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
        let (r0, r1) = (p[0].hypot(p[1]), next[0].hypot(next[1]));
        let edge = |q: &[f64; 4], r: f64| rim * outline_at(outline, q[0] / r.max(1e-12));
        if r1 <= edge(&next, r1) {
            let (e0, e1) = (r0 - edge(&p, r0), r1 - edge(&next, r1));
            let t = e0 / (e0 - e1);
            let end: [f64; 4] = std::array::from_fn(|i| p[i] + t * (next[i] - p[i]));
            let length = points.last().map_or(0.0, |l| l.0) + (end[0] - p[0]).hypot(end[1] - p[1]);
            let mid = points.iter().find(|q| q.0 >= 0.5 * length).map_or([end[0], end[1]], |q| q.1);
            return Some(StreamPath { l1, curvature, mid, impact: end[1].atan2(end[0]), speed: end[2].hypot(end[3]) });
        }
        if r1 > 1.5 {
            return None;
        }
        let length = points.last().map_or(0.0, |l| l.0) + (next[0] - p[0]).hypot(next[1] - p[1]);
        points.push((length, [next[0], next[1]]));
        p = next;
    }
    None
}

/// The blackbody table: linear sRGB radiance per [`TABLE_ROWS`] temperatures, the Sun's surface luminance 1.
pub fn blackbody_table() -> [[f64; 3]; TABLE_ROWS] {
    let sun = crate::star_light::blackbody_xyz_unclamped(5778.0)[1];
    let mut table = [[0.0; 3]; TABLE_ROWS];
    for (i, row) in table.iter_mut().enumerate() {
        let t = 10f64.powf(TABLE_LOG_T0 + i as f64 * TABLE_STEP);
        let [x, y, z] = crate::star_light::blackbody_xyz_unclamped(t);
        let rgb = [3.2406 * x - 1.5372 * y - 0.4986 * z, -0.9689 * x + 1.8758 * y + 0.0415 * z, 0.0557 * x - 0.2040 * y + 1.0570 * z];
        *row = rgb.map(|c| c.max(0.0) / sun);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal_reader::{BodyParent, OrbitScan};

    fn body(id: i32, star_type: &str, mass: f32, radius_m: f32, parent: i32, a_m: f32) -> BodyScan {
        BodyScan {
            body_id: id,
            star_type: star_type.into(),
            radius: radius_m,
            parents: vec![BodyParent { body_id: parent }],
            orbit: Some(OrbitScan { stellar_mass: mass, semi_major_axis: a_m, inclination: 30.0, ..OrbitScan::default() }),
            ..BodyScan::default()
        }
    }

    #[test]
    fn eggleton_matches_the_known_values() {
        // q = 1: 0.3789 (Eggleton 1983); small q: Paczynski's 0.462 (q / (1 + q))^(1/3) within 2 %.
        assert!((roche_lobe(1.0) - 0.3789).abs() < 1e-4);
        for q in [0.05f64, 0.1, 0.3] {
            let p = 0.462 * (q / (1.0 + q)).cbrt();
            assert!((roche_lobe(q) - p).abs() / p < 0.02, "{q}: {} against {p}", roche_lobe(q));
        }
        // the two lobes never overlap
        for q in [0.01f64, 0.1, 1.0, 10.0, 100.0] {
            assert!(roche_lobe(q) + roche_lobe(1.0 / q) < 1.0);
        }
    }

    #[test]
    fn a_stellar_disc_is_millions_of_kelvin_inside_and_ten_thousand_far_out() {
        let ts = t_scale(4.777, FED);
        let peak = (40..200).map(|i| temperature(ts, f64::from(i) / 10.0)).fold(0.0, f64::max);
        assert!(peak > 3e6 && peak < 3e7, "{peak}");
        // the outer disc near 10^4 K at some 1e5 r_s
        let far = temperature(ts, 1e5);
        assert!(far > 3e3 && far < 3e4, "{far}");
        assert_eq!(temperature(ts, 2.9), 0.0);
    }

    #[test]
    fn a_lone_hole_is_bare() {
        // Outords LM-W f1-3: 4.777 solar masses, alone.
        let hole = body(0, "H", 4.777, 14093.0, -1, 0.0);
        let hole = BodyScan { parents: vec![], ..hole };
        let bare = at(Some(&hole), &[std::slice::from_ref(&hole)]);
        assert_eq!(bare, Disc { hole: true, ..Disc::NONE });
        assert_eq!(bare.assignments(), vec![("x551", "0".to_string()), ("x553", "1".to_string())]);
        // a neutron star nearer the commander: Elite's own lens there
        let ns = BodyScan { body_id: 5, star_type: "N".into(), distance_from_arrival_ls: 100.0, ..BodyScan::default() };
        let far = BodyScan { distance_from_arrival_ls: 5000.0, ..hole.clone() };
        assert_eq!(at(None, &[&[far.clone(), ns.clone()]]), Disc::NONE);
        assert!(at(Some(&far), &[&[far.clone(), ns]]).hole);
    }

    #[test]
    fn a_companion_that_fills_its_roche_lobe_feeds_a_disc_in_its_orbital_plane() {
        // A 7 solar mass hole and a 1 solar mass star 4e9 m apart: the star's lobe is 0.25 a = 1e9 m.
        let hole = body(1, "H", 7.0, 20_000.0, 0, 0.5e9);
        let full = body(2, "K", 1.0, 1.1e9, 0, 3.5e9);
        let small = body(2, "K", 1.0, 0.7e9, 0, 3.5e9);
        let lists = [hole.clone(), full.clone()];
        let d = at(Some(&hole), &[&lists]);
        assert_eq!(d.kind, Kind::Companion);
        assert_eq!(d.normal, orbit_axis(&full, &[&hole, &full]));
        // no orbital period in the scan: where the star stands is not known, so no stream
        assert_eq!(d.stream, Stream::NONE);
        // the outer edge the largest simple orbit round the hole (7/8 of the mass) in r_s of 7 suns (20.7 km)
        let want = 4e9 * disc_edge(7.0 / 8.0).0 / r_s_metres(7.0);
        assert!((f64::from(d.outer) - want).abs() / want < 1e-3);
        assert_eq!(d.outline, disc_edge(7.0 / 8.0).1.map(|v| v as f32));
        assert_eq!(at(Some(&hole), &[&[hole.clone(), small]]), Disc { hole: true, ..Disc::NONE });
        // a star of another pair does not feed it
        let elsewhere = BodyScan { parents: vec![BodyParent { body_id: 9 }], ..full };
        assert_eq!(at(Some(&hole), &[&[hole.clone(), elsewhere]]), Disc { hole: true, ..Disc::NONE });
    }

    #[test]
    fn the_servers_copies_make_a_disc_once_every_orbit_above_the_pair_is_known() {
        let api = |b: BodyScan| BodyScan { scan_type: "API".into(), ..b };
        let (hole, star) = (api(body(1, "H", 7.0, 20_000.0, 0, 0.5e9)), api(body(2, "K", 1.0, 1.1e9, 0, 3.5e9)));
        // GRS 1915+105: the pair goes round the system's root
        assert_eq!(at(None, &[&[], &[hole.clone(), star.clone()]]).kind, Kind::Companion);
        // HIP 63835: round a barycentre with an orbit of its own, which the server does not keep
        let nested = |b: &BodyScan| BodyScan { parents: vec![BodyParent { body_id: 8 }, BodyParent { body_id: 0 }], ..b.clone() };
        let pair = [nested(&hole), nested(&star)];
        assert_eq!(at(None, &[&[], &pair]).kind, Kind::None);
        assert!(status(true, None, &[&[], &pair], LensCopy::Ready).contains("no disc yet"));
        let mut centre = body(8, "", 0.0, 0.0, 0, 1e10);
        centre.orbit.as_mut().unwrap().period = 1e6;
        assert_eq!(at(None, &[&[centre], &pair]).kind, Kind::Companion);
    }

    /// GRS 1915+105's two scans of 2026-12-17 as the server has them, through its answer and back: the disc and its
    /// stream are the ones the commander's own scans gave in the game (`z551` 1 158 990.9, `w573` 3723).
    #[test]
    fn the_servers_answer_gives_the_disc_of_the_commanders_own_scans() {
        use edcas_common::{api::{BodyResponse, StarOrbit}, journal::Scan};
        let scans = [
            r#"{"timestamp": "2026-12-17T21:53:48Z", "event": "Scan", "ScanType": "AutoScan", "BodyName": "GRS 1915+105", "BodyID": 2, "SystemAddress": 1, "StarSystem": "V1487 Aquilae", "DistanceFromArrivalLS": 0.0, "Parents": [{"Null": 0}], "StarType": "H", "StellarMass": 14.0, "Radius": 41299.988281, "SemiMajorAxis": 7078206539.154053, "Eccentricity": 0.453639, "OrbitalInclination": 57.434115, "Periapsis": 159.584211, "OrbitalPeriod": 8231437.265873, "AscendingNode": 0.0, "MeanAnomaly": 188.622588, "SurfaceTemperature": 3723.0, "WasDiscovered": true, "WasMapped": false}"#,
            r#"{"timestamp": "2026-12-17T21:53:48Z", "event": "Scan", "ScanType": "AutoScan", "BodyName": "V1487 Aquilae", "BodyID": 1, "SystemAddress": 1, "StarSystem": "V1487 Aquilae", "DistanceFromArrivalLS": 0.0, "Parents": [{"Null": 0}], "StarType": "K_OrangeGiant", "StellarMass": 0.695313, "Radius": 16976413696.0, "SemiMajorAxis": 142519772052.7649, "Eccentricity": 0.453639, "OrbitalInclination": 57.434115, "Periapsis": 339.584206, "OrbitalPeriod": 8231437.265873, "AscendingNode": 0.0, "MeanAnomaly": 188.6227, "SurfaceTemperature": 3723.0, "WasDiscovered": true, "WasMapped": false}"#,
        ];
        let bodies = scans.map(|line| {
            let scan: Scan = serde_json::from_str(line).unwrap();
            let answer = serde_json::json!({
                "id": scan.body_id, "system_address": 1, "name": scan.body_name, "is_star": true, "body_class": scan.star_type,
                "distance_from_arrival_ls": null, "radius": scan.radius, "mass_em": null, "surface_temperature": scan.surface_temperature,
                "surface_gravity": null, "landable": false, "atmosphere": null, "volcanism": null, "terraform_state": null,
                "tidal_lock": false, "was_discovered": true, "was_mapped": false, "estimated_value": null,
                "rings": [], "materials": [], "parents": [], "orbit": StarOrbit::of(&scan),
            });
            crate::app::body_from_api(&serde_json::from_value::<BodyResponse>(answer).unwrap())
        });
        let d = at(None, &[&[], &bodies]);
        assert_eq!(d.kind, Kind::Companion);
        assert!((d.outer / 1_158_990.9 - 1.0).abs() < 1e-4, "{}", d.outer);
        assert_ne!(d.stream, Stream::NONE);
    }

    #[test]
    fn sagittarius_a_glows_dim_and_red() {
        let sgr = BodyScan { star_type: "SupermassiveBlackHole".into(), ..BodyScan::default() };
        let d = at(Some(&sgr), &[std::slice::from_ref(&sgr)]);
        assert_eq!(d.kind, Kind::Supermassive);
        let peak = (40..200).map(|i| temperature(f64::from(d.t_scale), f64::from(i) / 10.0)).fold(0.0, f64::max);
        assert!(peak > 1500.0 && peak < 6000.0, "{peak}");
    }

    #[test]
    fn the_table_is_the_sun_at_one_and_blue_white_when_hot() {
        let t = blackbody_table();
        let lum = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        // brighter with every step, the Sun's 5778 K between its neighbours at luminance 1
        assert!(t.windows(2).all(|w| lum(w[1]) > lum(w[0])));
        let i = ((5778f64.log10() - TABLE_LOG_T0) / TABLE_STEP).floor() as usize;
        assert!(lum(t[i]) < 1.0 && lum(t[i + 1]) > 1.0, "{} {}", lum(t[i]), lum(t[i + 1]));
        // far into Rayleigh-Jeans the radiance grows as T: the last step is 10^(5/31) = 1.45 times
        let r = lum(t[TABLE_ROWS - 1]) / lum(t[TABLE_ROWS - 2]);
        assert!((r - 10f64.powf(TABLE_STEP)).abs() < 0.01, "{r}");
        let hot = t[TABLE_ROWS - 1];
        assert!(hot[2] > hot[0], "{hot:?}");
        assert!(t[0][0] > t[0][2], "{:?}", t[0]);
        assert_eq!(Disc::NONE.assignments(), vec![("x551", "0".to_string()), ("x553", "0".to_string())]);
        let on = Disc { hole: true, kind: Kind::Companion, t_scale: 1e8, outer: 9e4, normal: [0.0, 1.0, 0.0], r_s: 45766.0, t_irr: 3.2e6, aspect: 0.029, stream: Stream::NONE, outline: [0.97, 0.09, -0.06, -0.02] }.assignments(); // any value
        assert_eq!(on.len(), 28 + 3 * TABLE_ROWS);
        assert!(on.contains(&("w576", "0.9700".to_string())), "{on:?}");
        assert!(on.contains(&("w560", "45766.0".to_string())) && on.contains(&("w562", "0.02900".to_string())), "{on:?}");
        assert_eq!(on.last().unwrap().0, format!("z{}", TABLE_ROW + TABLE_ROWS as u32 - 1).as_str());
    }

    /// HIP 63835 as the journal of 2026-12-11 16:48:28 UTC has it: the pair A (an O star) and B (the hole) round
    /// the barycentre 1, which goes round the system's with the pair of the holes C and D.
    fn hip_63835() -> Vec<BodyScan> {
        let epoch = 1_797_007_708; // 2026-12-11T16:48:28Z
        let orbit = |m: f32, a: f32, e: f32, i: f32, w: f32, node: f32, anomaly: f32, period: f64| {
            Some(OrbitScan { stellar_mass: m, semi_major_axis: a, eccentricity: e, inclination: i, ascending_node: node, periapsis: w, mean_anomaly: anomaly, period, epoch })
        };
        let parents = |ids: &[i32]| ids.iter().map(|&body_id| BodyParent { body_id }).collect::<Vec<_>>();
        vec![
            BodyScan { body_id: 1, parents: parents(&[0]), orbit: orbit(0.0, 1.955e10, 0.051_722, -23.221_865, 100.687_02, -150.469_03, 274.224_36, 4_580_900.7), ..BodyScan::default() },
            BodyScan {
                body_id: 2,
                star_type: "O".into(),
                radius: 1.012_48e10,
                surface_temperature: 84_281.0,
                parents: parents(&[1, 0]),
                orbit: orbit(74.871_09, 2.746_712e9, 0.051_849, 31.4296, 179.666_39, -179.718_52, 95.718_52, 116_298.97),
                ..BodyScan::default()
            },
            BodyScan {
                body_id: 3,
                star_type: "H".into(),
                parents: parents(&[1, 0]),
                orbit: orbit(15.496_094, 1.327_104_4e10, 0.051_849, 31.4296, 359.666_38, -179.718_52, 95.718_52, 116_298.97),
                ..BodyScan::default()
            },
        ]
    }

    #[test]
    fn the_companion_stands_where_elites_depth_buffer_has_it() {
        // ed_frame66805 (2026-12-11 17:13:00 UTC; the three orbits fit best 156 s later): the star seen from the
        // hole, from a sphere fitted through Elite's depth values on its surface.
        let bodies = hip_63835();
        let refs: Vec<&BodyScan> = bodies.iter().collect();
        let now = 1_797_007_708 + 24 * 60 + 32 + 156;
        let seen = [-0.4999, 0.1339, -0.8557];
        let dir = direction(&bodies[1], &refs, now).unwrap();
        let angle = (dir[0] * seen[0] + dir[1] * seen[1] + dir[2] * seen[2]).clamp(-1.0, 1.0).acos().to_degrees();
        assert!(angle < 0.3, "{angle} degrees: {dir:?}");
        // the server's copy of the barycentre, without its orbit and first in the lists, changes nothing ...
        let bare = BodyScan { body_id: 1, parents: vec![BodyParent { body_id: 0 }], ..BodyScan::default() };
        let server = [bare.clone()];
        assert_eq!(at_time(Some(&bodies[2]), &[&server, &bodies], now), at_time(Some(&bodies[2]), &[&bodies], now));
        // ... and with no copy that has it there is a disc but no stream
        let lone = [bare, bodies[1].clone(), bodies[2].clone()];
        let d = at_time(Some(&lone[2]), &[&lone], now);
        assert!(d.kind == Kind::Companion && d.stream == Stream::NONE, "{d:?}");
        // the hole stands opposite, and the star lies in the plane of the disc it feeds
        let hole = direction(&bodies[2], &refs, now).unwrap();
        assert!((0..3).all(|i| (hole[i] + dir[i]).abs() < 1e-3), "{hole:?}");
        let d = at_time(Some(&bodies[2]), &[&bodies], now);
        assert_eq!(d.kind, Kind::Companion);
        let n = d.normal.map(f64::from);
        assert!((n[0] * dir[0] + n[1] * dir[1] + n[2] * dir[2]).abs() < 1e-3, "{n:?}");
        assert!((n[0] + 0.4378).abs() < 0.01 && (n[1] - 0.8121).abs() < 0.01 && (n[2] - 0.3857).abs() < 0.01, "{n:?}");
        // the star goes anticlockwise round that axis: a quarter of an hour later it is ahead
        let later = direction(&bodies[1], &refs, now + 900).unwrap();
        let ahead = [n[1] * dir[2] - n[2] * dir[1], n[2] * dir[0] - n[0] * dir[2], n[0] * dir[1] - n[1] * dir[0]];
        assert!(later[0] * ahead[0] + later[1] * ahead[1] + later[2] * ahead[2] > 0.0);
    }

    #[test]
    fn the_stream_falls_from_the_lagrange_point_to_the_rim_ahead_of_the_star() {
        // HIP 63835: the hole has 0.171 of the mass. The Lagrange point is at 0.344 of the distance from it, the
        // gas leaves 20.8 degrees ahead of the line to the hole (Lubow & Shu 1975); a round rim at 0.219 it meets
        // some 13 degrees ahead of the star, the disc's own oval edge (0.166 at its widest) some 20.
        let hole = 15.496 / (15.496 + 74.871);
        let p = stream_path(hole, 0.039, 0.219, &[1.0, 0.0, 0.0, 0.0]).unwrap();
        assert!((p.l1 - 0.344).abs() < 0.002, "{}", p.l1);
        assert!((p.curvature - 7.13).abs() < 0.05, "{}", p.curvature);
        assert!((p.impact.to_degrees() - 12.9).abs() < 1.0, "{}", p.impact.to_degrees());
        let mid = p.mid[0].hypot(p.mid[1]);
        assert!(mid < p.l1 && mid > 0.219 && p.mid[1] > 0.0, "{:?}", p.mid);
        let (edge, outline) = disc_edge(hole);
        let q = stream_path(hole, 0.039, edge, &outline).unwrap();
        assert!((q.impact.to_degrees() - 20.0).abs() < 2.0 && q.speed > p.speed, "{} {}", q.impact.to_degrees(), q.speed);
        // a disc out to the Lagrange point has no stream
        assert!(stream_path(0.171, 0.039, 0.4, &[1.0, 0.0, 0.0, 0.0]).is_none());
        // the values the shader gets: lengths in r_s, the gas opaque at the star and half see-through at the rim
        let bodies = hip_63835();
        let s = at_time(Some(&bodies[2]), &[&bodies], 1_797_009_336).stream;
        assert!((f64::from(s.l1) * 45_766.0 / 1.6018e10 - 0.344).abs() < 0.03, "{}", s.l1);
        assert!(s.sigma > 2000.0 && s.sigma < 8000.0, "{}", s.sigma);
        assert!(s.tau[0] > 3.0 && s.tau[0] < 15.0 && s.tau[1] > 0.2 && s.tau[1] < 1.0, "{:?}", s.tau);
        assert_eq!(s.temperature, 84_281.0);
        // the star's surface is 6.1e9 m from the hole, a little beyond the Lagrange point (Elite's star is a ball)
        assert!((f64::from(s.separation - s.star_radius) * 45_766.0 - 6.1e9).abs() < 0.2e9, "{} {}", s.separation, s.star_radius);
    }

    /// The owner at GRS 1915+105 (2026-12-18): "inspect the disk size. Look up if it has the right size for the black
    /// hole". The journal's scans there: the hole 14 solar masses, its star V1487 Aquilae a K giant of 0.695 that fills
    /// its Roche lobe at periapsis (1 AU apart, eccentricity 0.4536).
    #[test]
    fn the_disc_at_grs_1915_105_is_about_as_wide_as_the_real_one() {
        let mut hole = body(1, "H", 14.0, 41_299.988, 0, 7.078_206_5e9);
        let mut star = body(2, "K_OrangeGiant", 0.695_313, 1.697_641_4e10, 0, 1.425_197_7e11);
        for b in [&mut hole, &mut star] {
            b.orbit.as_mut().unwrap().eccentricity = 0.453_639;
        }
        let disc = of_hole(&hole, &[&hole, &star], 0);
        assert!(disc.kind == Kind::Companion);
        // 0.585 of the 272 ls between the two at periapsis: 160 ls, 1.16 million times the hole's 41 km
        let ls = f64::from(disc.outer) * f64::from(disc.r_s) / C;
        assert!((ls - 160.0).abs() < 3.0, "{ls}");
        assert!((f64::from(disc.outer) - 1.157e6).abs() < 2e4, "{}", disc.outer);
        // The real pair (Reid et al. 2014, Steeghs et al. 2013): 12.4 and 0.5 solar masses, a circular orbit of 33.85
        // days, so 240 ls apart (Kepler) and a disc of 0.577 of that (Paczynski's 0.6 / (1 + q)): 138 ls. Elite's pair
        // stands wider apart, so its disc is a sixth wider.
        let a = (G * (12.4 + 0.5) * SUN_KG * (33.85 * 86_400.0_f64).powi(2) / (4.0 * std::f64::consts::PI.powi(2))).cbrt();
        let real = 0.6 / (1.0 + 0.5 / 12.4) * a / C;
        assert!((real - 138.0).abs() < 3.0 && (ls / real - 1.0).abs() < 0.2, "{real}");
        // and inside the hole's own Roche lobe
        assert!(ls < 272.0 * roche_lobe(14.0 / 0.695_313), "{ls}");
    }

    #[test]
    fn the_disc_ends_at_the_largest_orbit_that_crosses_no_other() {
        // Paczynski's fit 0.6 / (1 + q) for 0.03 < q < 1 (q the companion's mass over the hole's), within 4 % (the
        // fit's own scatter)
        for hole in [0.5, 0.65, 0.8, 0.9, 0.95] {
            let want = 0.6 / (1.0 + (1.0 - hole) / hole);
            let (edge, _) = disc_edge(hole);
            assert!((edge - want).abs() / want < 0.04, "{hole}: {edge} against {want}");
        }
        // within the hole's Roche lobe, and at HIP 63835 (the companion 4.8 times the hole) 0.166 of the separation,
        // 0.73 of the 0.9 lobe drawn before
        for hole in [0.03, 0.1, 0.3, 0.5, 0.7, 0.97] {
            assert!(disc_edge(hole).0 < roche_lobe(hole / (1.0 - hole)), "{hole}");
        }
        let (edge, outline) = disc_edge(15.496 / (15.496 + 74.871));
        assert!((edge - 0.166).abs() < 0.003, "{edge}");
        // the outline: widest at about 1, some 0.98 on the companion's side, 0.85 on the far side
        let widest = (0..=200).map(|i| outline_at(&outline, -1.0 + i as f64 / 100.0)).fold(0.0, f64::max);
        assert!((widest - 1.0).abs() < 0.01, "{widest}");
        assert!((outline_at(&outline, 1.0) - 0.98).abs() < 0.03 && (outline_at(&outline, -1.0) - 0.85).abs() < 0.02, "{outline:?}");
    }

    #[test]
    fn a_fed_disc_is_thick_and_its_rim_heated_by_the_inner_disc() {
        // HIP 63835 B, 15.496 solar masses, at 75 900 r_s (its rim before 0.43.393; since, 55 000 r_s at most).
        let m = 15.496;
        let r_s = r_s_metres(m);
        assert!((r_s - 45_766.0).abs() < 50.0, "{r_s}");
        // The scale height is 3 % of the radius at the rim (Frank, King & Raine eq. 5.49) ...
        let h = aspect(m, FED, 75_900.0 * r_s);
        assert!((h - 0.029).abs() < 0.001, "{h}");
        // ... and the irradiation makes the rim 11 900 K where the gas's own heating gives 4400 K: it is the hotter
        // of the two from 3 / (4 C) = 1500 r_s on.
        let rim = t_irradiation(m, FED) * 75_900f64.powf(-0.5);
        assert!((rim - 11_860.0).abs() < 150.0, "{rim}");
        assert!((temperature(t_scale(m, FED), 75_900.0) - 4440.0).abs() < 100.0);
        let cross = 3.0 / (4.0 * IRRADIATION);
        let (irr, own) = (t_irradiation(m, FED) * cross.powf(-0.5), t_scale(m, FED) * cross.powf(-0.75));
        assert!((irr / own - 1.0).abs() < 0.01, "{irr} {own}");
    }

    #[test]
    fn the_status_says_why_a_hole_shows_no_disc_or_no_lens() {
        // Report of 2026-12-02 (client 0.43.318): Scaulo MI-S e4-261, its arrival star a black hole of 8,631 m (2.9
        // solar masses), the system's other stars two Y dwarfs thousands of ls out. Every step worked (x553 = 1,
        // the star copy made from the player's own export) and x551 = 0: a lone hole has no disc, and nothing told
        // the player so.
        let hole = BodyScan { body_name: "Scaulo MI-S e4-261".into(), parents: vec![], ..body(0, "H", 2.92, 8631.0, -1, 0.0) };
        let dwarf = BodyScan { body_name: "Scaulo MI-S e4-261 3".into(), distance_from_arrival_ls: 3800.0, ..body(6, "Y", 0.05, 4.4e7, -1, 0.0) };
        let lists = [hole.clone(), dwarf];
        let at_hole = |copy| status(true, None, &[&lists], copy);
        let ready = at_hole(LensCopy::Ready);
        assert!(ready.starts_with("Scaulo MI-S e4-261: EDCAS's lens, to scale") && ready.contains("no disc"), "{ready}");
        // an older 3DMigoto file: the one case that still takes a restart
        assert!(at_hole(LensCopy::OldDll).contains("press Update under Shader Mods"));
        assert!(at_hole(LensCopy::Waiting).contains("without a restart"));
        assert!(at_hole(LensCopy::Loading).contains("no restart"));
        assert!(at_hole(LensCopy::Failed).contains("Save Diagnostics"));
        assert!(at_hole(LensCopy::NotInstalled).contains("not installed"));
        // the game never made the sky shader edcas.ini replaces: said, with what to do
        let not_made = at_hole(LensCopy::SkyNotMade);
        assert!(not_made.contains("did not make the sky shader") && not_made.contains("aa79b1b7c92b01ac") && not_made.contains("Save Diagnostics"), "{not_made}");
        let unconfirmed = at_hole(LensCopy::Unconfirmed);
        assert!(unconfirmed.starts_with(&ready) && unconfirmed.contains("Not yet confirmed"), "{unconfirmed}");
        // off, or no black hole known: nothing to say
        assert_eq!(status(false, None, &[&lists], LensCopy::Ready), "");
        assert_eq!(status(true, None, &[&lists[1..]], LensCopy::Ready), "");
        // a neutron star is the game's own lens
        let ns = BodyScan { body_name: "Plooe Thoi EP-R d4-9 A".into(), star_type: "N".into(), ..BodyScan::default() };
        assert!(status(true, Some(&ns), &[std::slice::from_ref(&ns)], LensCopy::Ready).contains("neutron star"));
        // a fed hole names its disc
        let fed_hole = BodyScan { body_name: "fed".into(), ..body(1, "H", 7.0, 20_000.0, 0, 0.5e9) };
        let pair = [fed_hole.clone(), body(2, "K", 1.0, 1.1e9, 0, 3.5e9)];
        assert!(status(true, Some(&fed_hole), &[&pair], LensCopy::Ready).contains("accretion disc fed by its companion"));
    }

    #[test]
    fn the_fed_hole_is_the_lens_where_the_server_has_no_distances() {
        // HIP 63835, 2026-12-12 (the test pilot's visit): the server has A to D without a distance, D first. Taken
        // as 0 ls, all four stood at the arrival point and D, dark, was the lens: B's disc never came.
        let server: Vec<BodyScan> = [(5, "D", "H"), (4, "C", "H"), (3, "B", "H"), (2, "A", "O")]
            .iter()
            .map(|&(id, name, class)| BodyScan {
                body_id: id,
                body_name: format!("HIP 63835 {name}"),
                star_type: class.into(),
                scan_type: "API".into(),
                distance_unknown: true,
                parents: vec![BodyParent { body_id: if id < 4 { 1 } else { 6 } }, BodyParent { body_id: 0 }],
                ..BodyScan::default()
            })
            .collect();
        // the commander's own scans of A and B (EDSM: B 56 ls from the arrival point at A)
        let journal: Vec<BodyScan> = hip_63835().into_iter().map(|b| BodyScan { distance_from_arrival_ls: if b.body_id == 3 { 55.5 } else { 0.0 }, ..b }).collect();
        let id = |b: Option<&BodyScan>| b.map(|b| b.body_id);
        let lists: [&[BodyScan]; 2] = [&journal, &server];
        assert_eq!(id(lens_body(None, &lists)), Some(3));
        assert_eq!(id(lens_body(Some(&journal[1]), &lists)), Some(3));
        assert!(lens_body(None, &lists).unwrap().orbit.is_some(), "the journal's copy, not the server's");
        assert_eq!(at_time(None, &lists, 1_797_009_336).kind, Kind::Companion);
        // with the server's copies alone nothing says whether a star feeds a hole, and the status says so
        let said = status(true, None, &[&[], &server], LensCopy::Ready);
        assert!(said.contains("no disc yet") && said.contains("scans"), "{said}");
        // as close, a fed hole before a dark one (first in the list); a closer dark one still before it
        let dark = BodyScan { distance_from_arrival_ls: 55.5, ..body(5, "H", 3.7, 10_900.0, 6, 1e9) };
        let both: Vec<BodyScan> = std::iter::once(dark.clone()).chain(journal.iter().cloned()).collect();
        assert_eq!(id(lens_body(None, &[&both, &server])), Some(3));
        let closer = [BodyScan { distance_from_arrival_ls: 10.0, ..dark }];
        assert_eq!(id(lens_body(None, &[&closer, &journal, &server])), Some(5));
    }

    #[test]
    fn sagittarius_a_star_known_only_from_the_server_gets_its_flow() {
        // The game writes no Scan of Sagittarius A* on arrival (FSDJump, then nothing: journal 2022-11-11 on the
        // owner's machine, where every other arrival has its AutoScan). The server's body has no orbit (no mass) and
        // no distance (app::body_from_api): the disc still comes, kind 3, at 4.3 million solar masses.
        let sgr = BodyScan { body_id: 1, body_name: "Sagittarius A*".into(), star_type: "SupermassiveBlackHole".into(), radius: 1.0813403e10, scan_type: "API".into(), ..BodyScan::default() };
        let source2 = BodyScan { body_id: 2, body_name: "Source 2".into(), star_type: "B".into(), scan_type: "API".into(), ..BodyScan::default() };
        let api = [sgr.clone(), source2];
        let journal: [BodyScan; 0] = [];
        let d = at(None, &[&journal, &api]);
        assert!(d.hole && d.kind == Kind::Supermassive, "{d:?}");
        assert!((d.t_scale - t_scale(4.3e6, SGR_A) as f32).abs() < 1.0);
        let rows = d.assignments();
        assert!(rows.contains(&("x551", "1".to_string())) && rows.contains(&("w551", "3".to_string())), "{rows:?}");
        let said = status(true, None, &[&journal, &api], LensCopy::Ready);
        assert!(said.starts_with("Sagittarius A*: EDCAS's lens") && said.contains("next to invisible"), "{said}");
        // without the server's bodies nothing is known of it: no lens, no disc, nothing said
        assert_eq!(at(None, &[&journal]), Disc::NONE);
        assert_eq!(status(true, None, &[&journal], LensCopy::Ready), "");
    }
}
