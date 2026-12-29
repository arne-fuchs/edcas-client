//! The weather of a planet with air: one wind for everything it moves (the dust near the ground,
//! [`crate::planet_dust`]; the clouds' drift, [`crate::planet_clouds`]), and whether it is calm, windy
//! or a dust storm right now.
//!
//! **The wind of a body** has two places. Near the ground ([`near_ground`]) it is the gust that lifts
//! sand, against the friction speed at which this air, gravity and grain start to move. In a cloud
//! layer ([`in_layer`]) it is the steady wind of the height the layer condenses at. They are not one
//! number: a gust a man's height up and a mean wind kilometres up differ on every planet measured. What
//! ties them is the air (`the_two_winds_fit_one_physical_wind` in the tests) and the weather, which
//! drives both by one factor ([`Weather::gust`]).
//!
//! **The weather** ([`at`]) is a pure function of the body's name and the wall clock: the same storm
//! after a restart, and for every player at that body. Calm changes nothing; windy weather is the whole
//! body's.
//!
//! **A storm has a place** (client 0.43.516): a round patch 0.2 to 0.5 of the radius wide, drawn with the
//! storm, that travels along its latitude with its belt's weather ([`Weather::patch`]). The rows of the body
//! are the weather's outside it ([`Weather::outside`]); rows 625 and 626 ([`StormPatch`]) say where the
//! patch is and what the dust's strength, fronts and haze and the low clouds' cover are inside it over
//! outside, and the shaders put the two together by the place (`stormAt`, edcas_clouds.hlsl).
//!
//! **The wind rows (`y515`, `z501`) keep the factor of the arrival** ([`Weather::drift`], held by
//! `ground_tint::Updater`). The shaders place their patterns at the wind times the seconds since the
//! game started, so another wind moves everything already blown: 0.1 m/s is 290 m of dust after an
//! hour. A wind that rose over minutes would be seen as the land's dust racing, and as it fell, blowing
//! backwards.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::journal_reader::BodyScan;
use crate::planet_clouds::Regime;
use crate::planet_dust;

/// Below this the scan's "atmosphere" is too thin for the wind to move anything (the journals
/// list no atmosphere under it, 2026-10-29).
pub(crate) const MIN_PRESSURE_PA: f32 = 100.0;

/// The friction speed over the wind at 1.5 m: the log law over a roughness of 1 cm,
/// `0.4 / ln(1.5 / 0.01)`.
const FRICTION_PER_WIND: f64 = 0.080;
/// The friction speed of a gust that lifts dust, m/s: 15 m/s at 1.5 m (Jezero). One value for every
/// body: the winds that are known vary far less than the threshold does.
pub(crate) const GUST_FRICTION: f64 = FRICTION_PER_WIND * 15.0;
/// The range of the wind (m/s) the dust's shader is given: the wind at 1.5 m at which the sand starts to
/// move, 20.7 on Mars (the classical threshold; the dust moves in gusts of about that). The floor is
/// for the eye: at 3 m/s the streaks looked still, at 10 they moved (7 c in Pro Thaa RR-W d1-67,
/// 2026-10-29).
const GROUND_RANGE_MS: (f64, f64) = (10.0, 25.0);

/// The wind the clouds drift with, m/s, by regime (CLOUDS-RESEARCH.md §5.5: Mars's mesospheric clouds 15
/// to 107 m/s; lower layers slower): the buffered deck 5 to 10, the veil 20 to 40, the main gas's high
/// clouds 40 to 80, each rising with the margin (the higher in its range the layer sits). Overhead that is
/// 0.03 to 0.06 degrees a second at the layers' heights: a drift, not a slide.
fn layer_range_ms(regime: Regime) -> (f64, f64) {
    match regime {
        Regime::Buffered => (5.0, 10.0),
        Regime::Veil => (20.0, 40.0),
        Regime::High => (40.0, 80.0),
    }
}

/// The wind of a cloud layer in `regime`, m/s, `share` (0 to 1) of the way up the regime's range.
pub(crate) fn in_layer(regime: Regime, share: f64) -> f64 {
    let (slow, fast) = layer_range_ms(regime);
    slow + (fast - slow) * share.clamp(0.0, 1.0)
}

/// The wind near the ground of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NearGround {
    /// The gust's friction speed over the one at which sand starts to move.
    pub gust: f64,
    /// The wind at 1.5 m at which it does, m/s, in the range the shader takes.
    pub wind_ms: f64,
}

/// The wind near the ground where sand starts to move at the friction speed `threshold` (m/s).
pub(crate) fn near_ground(threshold: f64) -> NearGround {
    NearGround { gust: GUST_FRICTION / threshold, wind_ms: (threshold / FRICTION_PER_WIND).clamp(GROUND_RANGE_MS.0, GROUND_RANGE_MS.1) }
}

/// The friction speed (m/s) at which the wind starts to move the grains that move most easily:
/// `0.157 (γ ρ_grain g)^(1/4) / sqrt(ρ_air)`. The reduction of Shao and Lu's threshold at its minimum
/// over the grain size (the report's own, not a published formula); it gives Earth 0.2 and Mars
/// 1.5 m/s as Kok et al. 2012 (Table 2.3) do, Titan 0.05 and Venus 0.035 against their 0.04 and 0.02.
pub(crate) fn start_threshold(air_density: f64, gravity: f64, grain_density: f64, cohesion: f64) -> f64 {
    0.157 * (cohesion * grain_density * gravity).powf(0.25) / air_density.sqrt()
}

/// The share of the time a place on a body whose air can lift dust has a storm; **0 switches storms off**.
///
/// No measured share for one place was found; this is the upper end of the nearest figure there is:
/// InSight's wind was over the 15 m/s that lifts dust 0.4 to 1.4 % of the time ("Planetary dust and
/// wind rendering.md"). One value for every body: no storm was ever timed on another world like these.
const STORM_SHARE: f64 = 0.015;
/// A storm's radius as an angle at the planet's centre, radians: Mars's regional storms cover over
/// 1.6 million km2 (Cantor et al. 2001), a radius of 0.21 there; local ones less, the largest a hemisphere.
const STORM_RADIUS: (f64, f64) = (0.2, 0.5);
/// The share of a sphere a storm of the mean radius covers, `(1 - cos r) / 2` averaged over the range.
const STORM_COVER: f64 = 0.0325;
/// The share of the time a body has a storm somewhere, so that one place has [`STORM_SHARE`].
const STORM_BODY_SHARE: f64 = STORM_SHARE / STORM_COVER;
/// A storm's middle lies no nearer a pole than this latitude (its sine): the belts' winds are weak there.
const STORM_MAX_SIN_LAT: f64 = 0.866;
/// From this share of its radius outwards a storm fades (the shader's `STORM_CORE`).
pub const STORM_CORE: f64 = 0.55;
/// How long a storm lasts, days: Mars's regional ones over 3 sols by definition (Cantor et al. 2001),
/// days to weeks (CLOUDS-RESEARCH.md, the table of aerosols).
const STORM_DAYS: (f64, f64) = (2.0, 6.0);
/// One storm at most in each of these spans of a body's time, days.
const STORM_SLOT_DAYS: f64 = 8.0;
/// How long a storm takes to come up and to go, s.
const STORM_RAMP_S: f64 = 20.0 * 60.0;

/// The same for windy weather: about an hour in seven, a quarter to three quarters of a day long. A judgement,
/// not a measurement (Mars's wind goes from 5.5 m/s on average to 7.9 at midday).
const WINDY_SHARE: f64 = 0.15;
const WINDY_DAYS: (f64, f64) = (0.25, 0.75);
const WINDY_SLOT_DAYS: f64 = 3.0;
const WINDY_RAMP_S: f64 = 10.0 * 60.0;

/// The gust over the calm one's 15 m/s: in a storm 27.5 m/s, the middle of the 25 to 30 at Viking Lander 1
/// in a local dust storm (Moore and Guinness 1984, NTRS 19840015419); in windy weather a judgement.
const STORM_GUST: f64 = 27.5 / 15.0;
const WINDY_GUST: f64 = 1.25;
/// The dust haze of a storm over what the stronger gust alone gives it. With this Mars's column in a storm
/// comes to 3.0, the middle of the 1 to 5 measured in its regional storms (CLOUDS-RESEARCH.md): 86 times the
/// calm one's 0.035, which is itself a tenth of the measured clear season's 0.2 to 0.5 (`planet_dust.rs`
/// `DUST_HAZE` says why).
///
/// Until client 0.43.519 this was 4.8, the storm's column over the clear season's (3 over 0.35) laid on that
/// thinned calm haze: a storm of 0.3 on Mars, a third to a seventeenth of the measured. In the game the
/// ground of a landed ship stood crisp to a hard horizon under a sky of dust, stars shone through, and from
/// its rim a storm could not be told from haze (four raters of four, 2026-12-26). At 3.0 a tenth of the
/// light of a star overhead is left and the ground fades within some 5 km, as in the storm of 2018 (under
/// 3 km at a column over 8).
const STORM_HAZE: f64 = 48.0;
/// The low clouds' cover left in a storm: the warm dust keeps ice clouds from forming, they "virtually
/// disappear" (Mars Global Surveyor's TES, christensen.asu.edu). How many are left is a judgement.
const STORM_CLOUDS: f64 = 0.3;

/// The weather moves in steps of this, s: longer than 3DMigoto's 4 s glide to a new value, short against
/// the ramps, and the values file and the log are not written four times a second while it changes.
const STEP_S: f64 = 10.0;
const DAY_S: f64 = 86_400.0;

/// What a body's weather is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Calm,
    Windy,
    Storm,
}

/// The weather at a body at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    /// How far the windy weather is there, 0 to 1.
    windy: f64,
    /// How far the storm is there, 0 to 1.
    storm: f64,
    /// The factor of the wind rows: the gust outside a storm as it was at the arrival (the module's text says why).
    pub drift: f64,
    /// Where the storm began and how long ago; meaningless without one.
    origin: Origin,
}

/// Where a storm's middle was when it began (radians; the longitude as the game's, east positive), its radius
/// (radians) and the seconds since.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Origin {
    lat: f64,
    lon: f64,
    radius: f64,
    age_s: f64,
}

const NO_ORIGIN: Origin = Origin { lat: 0.0, lon: 0.0, radius: 0.0, age_s: 0.0 };

/// A storm's patch now: its middle (radians, the longitude east positive) and its radius (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub lat: f64,
    pub lon: f64,
    pub radius: f64,
}

impl Patch {
    /// The middle as a direction in the planet's frame: the game's latitude is asin(y), its longitude atan2(z, x).
    pub fn centre(&self) -> [f64; 3] {
        [self.lat.cos() * self.lon.cos(), self.lat.sin(), self.lat.cos() * self.lon.sin()]
    }

    /// How far the storm is there at a place (degrees, as Status.json gives them), 0 to 1: the shader's `stormAt`.
    pub fn share_at(&self, lat_deg: f64, lon_deg: f64) -> f64 {
        let here = Patch { lat: lat_deg.to_radians(), lon: lon_deg.to_radians(), radius: 0.0 }.centre();
        let dot: f64 = here.iter().zip(self.centre()).map(|(a, b)| a * b).sum();
        let chord = (2.0 - 2.0 * dot).max(0.0).sqrt();
        let t = ((chord - STORM_CORE * self.radius) / ((1.0 - STORM_CORE) * self.radius)).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

/// Rows 625 and 626: where a storm is and what it does there. Written with the dust's rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StormPatch {
    /// `x625`..`z625`: the middle, a direction in the planet's frame.
    pub centre: [f32; 3],
    /// `w625`: the radius as an angle, radians; 0 = no storm.
    pub radius: f32,
    /// `x626`: the dust's strength inside over outside.
    pub dust: f32,
    /// `y626`: the dust haze's depth inside over outside.
    pub haze: f32,
    /// `z626`: the share of the ground the dust's fronts lie over inside (the dust's `z519` there).
    pub activity: f32,
    /// `w626`: the low clouds' cover inside over outside.
    pub clouds: f32,
    /// `x629`: the lifted dust's scale height inside, metres (the dust's `x628` there).
    pub layer_m: f32,
    /// `y629`: the lifted dust's steady part inside (the dust's `y628` there).
    pub steady: f32,
}

impl StormPatch {
    pub const NONE: StormPatch = StormPatch { centre: [0.0; 3], radius: 0.0, dust: 1.0, haze: 1.0, activity: 1.0, clouds: 1.0, layer_m: 0.0, steady: 0.0 };

    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        if self.radius <= 0.0 {
            return vec![("w625", "0.000".to_string())];
        }
        let f = |v: f32| format!("{v:.3}");
        let [x, y, z] = self.centre;
        vec![("x625", format!("{x:.4}")), ("y625", format!("{y:.4}")), ("z625", format!("{z:.4}")), ("w625", f(self.radius)), ("x626", f(self.dust)), ("y626", f(self.haze)), ("z626", f(self.activity)), ("w626", f(self.clouds)), ("x629", format!("{:.1}", self.layer_m)), ("y629", f(self.steady))]
    }
}

impl Weather {
    pub const CALM: Weather = Weather { windy: 0.0, storm: 0.0, drift: 1.0, origin: NO_ORIGIN };

    fn of(windy: f64, storm: f64) -> Weather {
        let still = Weather { windy, storm, drift: 1.0, origin: NO_ORIGIN };
        Weather { drift: still.outside().gust(), ..still }
    }

    /// The weather outside the storm's patch: what the body's own rows are written from.
    pub fn outside(&self) -> Weather {
        Weather { storm: 0.0, ..*self }
    }

    /// How far the storm is there inside its patch, 0 to 1.
    pub fn storm_level(&self) -> f64 {
        self.storm
    }

    /// The latitude the storm travels along, radians.
    pub fn storm_latitude(&self) -> f64 {
        self.origin.lat
    }

    /// The storm's patch now, where its weather travels east at `turn` radians a second (negative west);
    /// none without a storm.
    pub fn patch(&self, turn: f64) -> Option<Patch> {
        (self.storm > 0.0 && self.origin.radius > 0.0).then(|| Patch { lat: self.origin.lat, lon: wrap(self.origin.lon + turn * self.origin.age_s), radius: self.origin.radius })
    }

    /// The settings' line for a commander at `here` (latitude and longitude in degrees; None far from the
    /// ground), the storm travelling at `turn` (see [`Self::patch`]).
    pub fn status(&self, here: Option<(f64, f64)>, turn: f64) -> String {
        let Some(patch) = self.patch(turn).filter(|_| self.storm >= 0.5) else { return self.outside().line().to_string() };
        if here.is_some_and(|(lat, lon)| patch.share_at(lat, lon) >= 0.5) {
            return State::Storm.line().to_string();
        }
        format!("{}, a dust storm at {:.0}° / {:.0}°", self.outside().line(), patch.lat.to_degrees(), patch.lon.to_degrees())
    }

    /// The same weather with the wind rows' factor of an earlier moment.
    pub fn with_drift(self, drift: f64) -> Weather {
        Weather { drift, ..self }
    }

    /// The wind over the calm one's.
    pub fn gust(&self) -> f64 {
        1.0 + ((WINDY_GUST - 1.0) * self.windy).max((STORM_GUST - 1.0) * self.storm)
    }

    /// The dust haze over what the gust gives it.
    pub fn haze(&self) -> f64 {
        1.0 + (STORM_HAZE - 1.0) * self.storm
    }

    /// The low clouds' cover over the calm one.
    pub fn cloud_cover(&self) -> f64 {
        1.0 - (1.0 - STORM_CLOUDS) * self.storm
    }

    /// The wind near the ground, m/s, for a calm one of `calm_ms`, in the range the shader takes.
    pub fn ground_wind(&self, calm_ms: f64) -> f64 {
        (calm_ms * self.drift).min(GROUND_RANGE_MS.1.max(calm_ms))
    }

    pub fn state(&self) -> State {
        if self.storm >= 0.5 {
            State::Storm
        } else if self.windy >= 0.5 {
            State::Windy
        } else {
            State::Calm
        }
    }

    /// The weather in a word: a storm where the body has one anywhere (the log's line).
    pub fn line(&self) -> &'static str {
        self.state().line()
    }
}

impl State {
    fn line(self) -> &'static str {
        match self {
            State::Calm => "Weather now: calm",
            State::Windy => "Weather now: windy",
            State::Storm => "Weather now: dust storm",
        }
    }
}

/// An angle into -pi to pi.
fn wrap(angle: f64) -> f64 {
    (angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

/// Seconds since 1970, by the computer's clock.
pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Whether the body has air enough for a wind.
pub fn has_air(body: &BodyScan) -> bool {
    body.exo.as_ref().is_some_and(|e| e.surface_pressure >= MIN_PRESSURE_PA)
}

/// The weather at `body` at `unix_s` (seconds since 1970). Storms only where the air can lift dust; calm
/// without air.
pub fn at(body: &BodyScan, unix_s: f64) -> Weather {
    if !has_air(body) {
        return Weather::CALM;
    }
    let time = (unix_s / STEP_S).floor() * STEP_S;
    let (storm, origin) = if planet_dust::can_lift(body) { storm_at(&body.body_name, time) } else { (0.0, NO_ORIGIN) };
    Weather { origin, ..Weather::of(spell(&body.body_name, "windy", time, &WINDY).0, storm) }
}

/// How far a storm is there on `body` and where it began: the place and the size are drawn with the spell.
fn storm_at(body: &str, unix_s: f64) -> (f64, Origin) {
    let (level, slot, age_s) = spell(body, "storm", unix_s, &STORMS);
    if level <= 0.0 {
        return (0.0, NO_ORIGIN);
    }
    let draw = |what: &str| draw(body, "storm", what, slot);
    let lat = ((2.0 * draw("latitude") - 1.0) * STORM_MAX_SIN_LAT).asin();
    let lon = (2.0 * draw("longitude") - 1.0) * std::f64::consts::PI;
    let radius = STORM_RADIUS.0 + (STORM_RADIUS.1 - STORM_RADIUS.0) * draw("radius");
    (level, Origin { lat, lon, radius, age_s })
}

/// How often and how long a kind of weather comes.
struct Spells {
    share: f64,
    days: (f64, f64),
    slot_days: f64,
    ramp_s: f64,
}

const STORMS: Spells = Spells { share: STORM_BODY_SHARE, days: STORM_DAYS, slot_days: STORM_SLOT_DAYS, ramp_s: STORM_RAMP_S };
const WINDY: Spells = Spells { share: WINDY_SHARE, days: WINDY_DAYS, slot_days: WINDY_SLOT_DAYS, ramp_s: WINDY_RAMP_S };

/// How far a `kind` of weather is there on `body`, 0 to 1, with the slot's number and the seconds since the
/// spell began. The body's time is cut into slots, the cuts
/// elsewhere on every body; a slot has one spell or none, whole inside it, with a length and a place in
/// the slot drawn from the body's name and the slot's number.
fn spell(body: &str, kind: &str, unix_s: f64, spells: &Spells) -> (f64, i64, f64) {
    let slot_s = spells.slot_days * DAY_S;
    let time = unix_s + draw(body, kind, "phase", 0) * slot_s;
    let slot = (time / slot_s).floor();
    let into = time - slot * slot_s;
    let draw = |what: &str| draw(body, kind, what, slot as i64);
    let mean_days = 0.5 * (spells.days.0 + spells.days.1);
    if draw("whether") >= spells.share * spells.slot_days / mean_days {
        return (0.0, slot as i64, 0.0);
    }
    // From the middle of the rise to the middle of the fall.
    let length = (spells.days.0 + (spells.days.1 - spells.days.0) * draw("length")) * DAY_S;
    let start = 0.5 * spells.ramp_s + (slot_s - length - spells.ramp_s) * draw("start");
    let rise = (into - start) / spells.ramp_s + 0.5;
    let fall = (start + length - into) / spells.ramp_s + 0.5;
    let level = rise.min(fall).clamp(0.0, 1.0);
    (level * level * (3.0 - 2.0 * level), slot as i64, into - start)
}

/// A number from 0 to 1 that belongs to these four alone (FNV-1a, then MurmurHash3's finaliser). Written out,
/// not the standard library's hasher, which may differ between Rust versions: the storms would move.
fn draw(body: &str, kind: &str, what: &str, slot: i64) -> f64 {
    let bytes = [body, kind, what].into_iter().flat_map(|s| s.bytes().chain([0])).chain(slot.to_le_bytes());
    let mut h = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    h = (h ^ (h >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 33;
    (h >> 11) as f64 / (1_u64 << 53) as f64
}

#[cfg(test)]
pub(crate) mod tests;
