//! Planet clouds: whether the sky of the planet the commander is at has clouds, and what
//! they look like, worked out from its atmosphere (the physics: `scripts/ed-shader/CLOUDS-RESEARCH.md`,
//! "the report", its sections as §).
//!
//! A gas forms ice clouds where the air is colder than the gas's frost point at the
//! pressure it has in the mix. The frost point comes from Clausius–Clapeyron, anchored at
//! the gas's triple point. A frost point above the gas's triple point means the gas condenses
//! to droplets, not ice. The margin `ΔT = T_s − T_f` between the surface temperature and the
//! frost point decides, by three regimes (§1.3): within 20 K the gas is buffered at its frost
//! point (low clouds and ground fog); the main gas 20 to 90 K above it condenses only up high
//! (sparse, faint clouds); a trace gas that still freezes at the cold side of the day
//! (`T_cold = 0.7 T_s`, §6.1) makes a thin veil. More than 90 K above every frost point the sky is
//! clear (§1.5, §6.3). How opaque a layer is follows the mass it can condense, `W = f q p / g`
//! (§1.4): the vapour column, and so the planet's gravity. When a trace gas makes the clouds
//! and the main gas is in its high regime, there is a second, higher layer.
//!
//! The drawing is done by 3DMigoto (`scripts/ed-shader/edcas_clouds.hlsl`); EDCAS writes
//! the values it reads, `x503` to `w504`, `z505`, `x501` and `y501` (the layer's base and thickness in metres), `x507`, `y507`, `w507`, `x508` and `x509` of `ShaderFixes/edcas_params.txt` (see
//! [`crate::ground_tint`], which owns that file). The shader draws either a thin shell
//! (`z505 = 0`) or a ray-marched slab of the thickness `z505`; the slab costs frames.
//!
//! The same margins tell whether the planet fogs up at night (`x507`, with the planet's radius
//! in `w507`): fog forms where the air near the ground cools to the gas's frost point overnight
//! (§2.5, §6.2): the main gas within 30 K of it, a trace gas that freezes at the cold side.
//! A trace gas makes less, a tidally locked body (long nights, §2.7) more.

use crate::journal_reader::BodyScan;
use crate::weather::{self, Weather};

/// Gas constant, J/(mol K).
const R: f64 = 8.314;
/// How cold the top of a thin atmosphere gets, as a share of the surface temperature.
const TOP_OF_AIR: f64 = 0.6;
/// Gases with less than this share (percent) of the air don't make clouds of their own.
const MIN_PERCENT: f32 = 0.01;

// The regimes (§1.3, §6.1, §6.2), each one named constant.
/// More than this above its frost point a gas makes no clouds at any height (the report's 80 to
/// 100 K, §1.3 "ΔT ≫ 80 K: the main gas never condenses", §6.3).
const CLEAR_MARGIN_K: f64 = 90.0;
/// Within this of its frost point a gas is buffered: frost, ground fog, low clouds (§1.3).
const BUFFERED_MARGIN_K: f64 = 20.0;
/// The cold side of the day and the globe, as a share of the surface temperature: the report's
/// `T_cold ≈ T_s − (0.25 to 0.35) T_s` (§6.1 item 2), its middle.
const COLD_SIDE: f64 = 0.7;
/// The main gas fogs up overnight within this of its frost point (§6.2, "Dawn ground fog").
const MAIN_FOG_MARGIN_K: f64 = 30.0;
/// The share of the vapour column that condenses into cloud, `f` of §1.4 and §6.1 item 4 (0.1 to
/// 0.5 there; its middle).
const CONDENSED_SHARE: f64 = 0.3;

// 2026-10-26: tuned in game on a pure CO2 world (Hegoea XL-K c22-8 6 e), where the model
// gave x503 0.630, x504 0.508, w503 1.6 and the player found x503 0.35, x504 0.22, w503 0.8 right (Mars's
// cloud optical depth of 0.1 to 0.5 backs the thinner opacity). Later that day, with the clouds
// visible on the approach as well, x503 0.25 and x504 0.09 looked right (coverage x 0.72, opacity
// x 0.39 on top). The physics above stays as it was; these three map it to how the clouds of a
// thin atmosphere look, on every planet.
/// Share of the modelled coverage that is drawn (x503).
const COVERAGE_SCALE: f64 = 0.40;
/// Share of the modelled opacity that is drawn (x504), after the strength setting, where the
/// planet's gravity is unknown (today's opacity, from the gas's partial pressure). The model's
/// opacity is at least 0.15, so at full strength the drawn one is at least 0.15 * 0.18 = 0.03.
const OPACITY_SCALE: f32 = 0.18;
/// The clouds' brightness (w503).
const BRIGHTNESS: f32 = 0.8;

// 2026-10-26: the same world (Hegoea XL-K c22-8 6 e) with the volumetric slab on: z505 0.1 and
// x504 0.6 looked right, where the thin shell wanted x504 0.09. In the slab x504 is the alpha of a
// vertical path through all of it, so it is the thin opacity times 0.6 / 0.09. Mars and Pluto
// have thin flat cloud layers, and their fog hugs the ground, hence the other thicknesses.
// 2026-10-27, the next night there: x504 0.6 drew nearly opaque white masses, 0.3 veils with the
// stars showing through, as Mars's clouds (optical depth 0.15 to 0.5). So 0.3 / 0.09; the
// thickest air (thin 0.144) comes to 0.48.
/// How many times the thin shell's opacity the slab's x504 is (0.3 / 0.09).
const SLAB_OPACITY_SCALE: f32 = 0.3 / 0.09;
/// The slab's thickness (z505) for clouds in the middle of the air, in fog on the ground and
/// for high clouds.
const THICKNESS: f32 = 0.1;
const FOG_THICKNESS: f32 = 0.2;
const HIGH_THICKNESS: f32 = 0.06;

// Heights above the ground, in scale heights H = R T / (mu g) (§6.1 item 5, §6.2), since 2026-11-11
// (client 0.43.123). Elite's own atmosphere shell, in which z503 and z505 were shares, is 102 to 125 km
// deep on the four bodies measured (RenderDoc, README-ELITE.md) whatever their scale height (8 to 118 km),
// with its base 7 to 17 km under the ground; on 6 e (no capture) its mean, 112 km with the base 13 km
// under the ground, puts the tuned deck (z503 0.239, z505 0.1) at 8.2 to 19.3 km over the ground:
// 0.18 to 0.42 of 6 e's 45.8 km scale height.
/// The buffered deck's base: 0.05 H where the gas freezes at the ground, rising by this share of H
/// per kelvin of margin to 0.3 H (the report's 0.05 to 0.3 H for low decks); 6 e's 7.9 K come to 0.177 H.
const BUFFERED_BASE_PER_K: f64 = 0.016;
/// A slab's thickness in scale heights per share of Elite's shell it had (z505): 112 km / 45.8 km,
/// so that 6 e's 0.1 stays its 11.2 km.
const THICKNESS_SCALE_HEIGHTS: f64 = 112.0 / 45.84;
/// A layer is no thicker than this scale height gives it: Mars's 11.1 km, so a deck of 2.7 km at most.
///
/// The thickness goes with the scale height, and on bodies of little gravity that is 20 to 46 km: a deck
/// 5.1 km thick on Antliae Sector TY-S b3-3 1 (0.05 g, argon, 21 km), 11.2 km on 6 e. Drawn with the shapes
/// of a thin layer, such a layer seen from inside its own height is a row of rounded, smeared lumps: four
/// raters of four on pictures of the game named it first ("a cumulus bank, not a thin ice veil",
/// 2026-12-26; `target/sheets/n26/v.jpg`). Client 0.43.520 held the thickness to what Mars's scale height
/// gives (2.7 km), which is a limit no measurement sets. Branch deep-haze: the thickness is the body's own
/// again, and the share of it beyond Mars's goes to the shader (`z508`), which draws that much of the layer
/// as a deep haze of ice: no outlines, strata in place of lobes.
const DEEP_FROM_SCALE_HEIGHT_M: f64 = 11_100.0;
/// The main gas's high clouds sit this many scale heights up (§6.2: 5 to 8 H), or under the top of
/// Elite's atmosphere where that is lower (the shader holds them there).
const HIGH_BASE_SCALE_HEIGHTS: f64 = 5.0;

/// The waves' amplitude at the bottom and the top of its range, and the heights (scale heights) where
/// it reaches them (CLOUD-TYPES-PLAN.md phase 2; CLOUDS-RESEARCH.md §2.2: waves grow as the density falls).
const WAVE_AMPLITUDE: (f64, f64) = (0.2, 0.6);
const WAVE_HEIGHTS: (f64, f64) = (2.0, 6.0);
/// The thin veil's waves, a share of that amplitude at its height: its own streaks and wisps lead.
const VEIL_WAVES: f64 = 0.5;
/// The main gas's high clouds' waves, a share of that amplitude: none. At the full share (0.5 at 5 H,
/// until client 0.43.157) the troughs fell under the cover's threshold and cut every streak into lumps
/// with a rippled edge; with none the same clouds are long smooth filaments. The owner's choice of 0.5,
/// 0.25 and 0 in replays of Slege ZL-I b43-1 2 by day and at dusk (2026-11-13,
/// `ed-captures/renderdoc/thin-clouds/streak-choices.png`): "C looks best by far". The research has
/// them filamentary and rippled both (CLOUDS-RESEARCH.md §5.4): this takes the ripple.
const HIGH_WAVES: f64 = 0.0;
/// The pattern's size `y503` (larger = smaller clouds): 8 makes a cloud about half the layer's height
/// wide. The main gas's high clouds are finer, thinner streaks and more of them at the same cover: the
/// owner's choice of 5.5, 8 and 12 in the same replays (`C-variants.png`).
const SIZE: f32 = 8.0;
const HIGH_SIZE: f32 = 12.0;

/// The amplitude of the waves across the wind in a layer of `regime` whose base is `scale_heights`
/// over the ground: none in the buffered deck (its forms are phase 3's), the amplitude rising from
/// 0.2 at 2 H to 0.6 at 6 H, of which the veil has half and the main gas's high clouds none
/// ([`HIGH_WAVES`]).
fn wave_amplitude(regime: Regime, scale_heights: f64) -> f64 {
    let share = ((scale_heights - WAVE_HEIGHTS.0) / (WAVE_HEIGHTS.1 - WAVE_HEIGHTS.0)).clamp(0.0, 1.0);
    let amplitude = WAVE_AMPLITUDE.0 + (WAVE_AMPLITUDE.1 - WAVE_AMPLITUDE.0) * share;
    match regime {
        Regime::Buffered => 0.0,
        Regime::Veil => VEIL_WAVES * amplitude,
        Regime::High => HIGH_WAVES * amplitude,
    }
}

/// The buffered deck's cells by night and rows by day (CLOUD-TYPES-PLAN.md phase 3), their strengths:
/// moderate, the deck stays the tuned one with a structure.
const DECK_CELLS: f64 = 0.5;
const DECK_ROWS: f64 = 0.5;
/// Cloud streets need a steady wind to line the convection up (CLOUD-TYPES-THIN-ATMOSPHERES.md §4,
/// radiatus): the deck's rows only from this wind (m/s) up.
const ROWS_MIN_WIND_MS: f64 = 6.0;

/// Fall streaks (virga) under an ice veil (CLOUD-TYPES-PLAN.md phase 4): one slab thickness long in air
/// of [`VIRGA_PRESSURE_PA`], longer in thinner air (crystals fall faster, CLOUD-TYPES-THIN-ATMOSPHERES.md
/// summary 4) by the square root of the pressure's ratio, 0.5 to 1.5 times; shorter the further the gas
/// is above its frost point at the ground (they sublimate sooner, S14), down to 0.3 times at the clear
/// sky's margin.
const VIRGA_PRESSURE_PA: f64 = 1000.0;
/// The fall streaks' strength: 1 draws them at the length [`virga_length`] works out. Stretching the slab
/// march they cost +0.44 to +0.54 ms of GPU time on ed_frame511315 (tails under its whole deck), over
/// CLOUD-TYPES-PLAN.md's 0.15 ms per form, and were off. With their own samples (0.43.142) they cost
/// +0.14 ms there at any length from 0.5 to 1.5 (2.198 to 2.336 ms for the pass, the same shader against
/// itself within 0.001) and +0.06 ms on a veil seen from below (ed_frame171605): timed 2026-11-12 with
/// renderdoc/passtime.py, PERFORMANCE.md. On since 0.43.144.
const VIRGA_STRENGTH: f64 = 1.0;

/// The fall streaks' length under a layer, in slab thicknesses: ice veils only.
fn virga_length(regime: Regime, droplets: bool, pressure_pa: f64, margin_k: f64) -> f64 {
    if regime != Regime::Veil || droplets || pressure_pa <= 0.0 {
        return 0.0;
    }
    let fall = (VIRGA_PRESSURE_PA / pressure_pa).sqrt().clamp(0.5, 1.5);
    let sublimation = 1.0 - 0.7 * ((margin_k - BUFFERED_MARGIN_K) / (CLEAR_MARGIN_K - BUFFERED_MARGIN_K)).clamp(0.0, 1.0);
    fall * sublimation
}

/// How much softer a droplet layer's edges are (`w530`, CLOUD-TYPES-PLAN.md phase 6).
const DROPLET_EDGES: f32 = 1.0;

/// The smooth veil's smoothness and its halo's strength (CLOUD-TYPES-PLAN.md phase 5).
const SMOOTH_VEIL: f32 = 1.0;
const HALO: f32 = 1.0;

/// The drawn cover (`x503`) from which a slow veil of water ice is the smooth one ([`smooth_veil`]).
const SMOOTH_VEIL_COVER: f64 = 0.2;

/// How strongly the cover follows the local time (`w501`; the shader's `slabThreshold`): thickest at
/// dawn, dusk and night, thinnest at noon (§2.5, §5.5, §6.4 anchor 5). The main gas's high clouds more:
/// they belong to dawn, dusk and night (§6.2, "sunlit only at twilight"), 1.64 times at the
/// terminator, 0.36 under the sun.
const LOCAL_TIME: f32 = 1.0;
const HIGH_LOCAL_TIME: f32 = 1.5;

/// The column mass (kg/m²) at which a low sun reddens as through Earth's air, the shader's (1, 0.55,
/// 0.35): Rayleigh scattering's optical depth grows with the column (§5.2: thin clear air reddens
/// little). Mars's 160 kg/m² come to 0.016, 6 e's 1 250 to 0.125.
const DENSE_COLUMN: f64 = 10_000.0;

/// The cloud strength setting at which the drawn optical depths below are stated: the default (70 %).
const REFERENCE_STRENGTH: f32 = 0.7;

/// The depth of the fog (`y507`, metres) the shader draws when nothing sets it: what the fog
/// setting starts at.
pub const FOG_DEPTH_M: f32 = 800.0;
/// The softness of the clouds' edge (`x508`) the shader draws when nothing sets it; the softness
/// setting scales it (larger = softer).
pub const EDGE_SOFTNESS: f32 = 0.5;
/// The strength of the canopy frost (`x509`) the shader draws when nothing sets it; the frost
/// setting scales it.
pub const FROST_STRENGTH: f32 = 1.0;

/// The lamps' glow in fog (`w509`) as a share of the physical one, as `edcas.ini` has it.
pub const LAMP_GLOW: f32 = 0.1;

// 2026-10-27: tuned in game on the same world (Hegoea XL-K c22-8 6 e: pure CO2, 804.6 Pa, 156.03 K,
// m 0.127) at clouds strength 72 %, where a ground fog density x507 of 0.1 looked right. Since
// 2026-11-11 the fog's share is 1 where the gas freezes at the ground and falls with the square of
// its margin to 0 at the margin where it no longer fogs up (30 K for the main gas, the cold side
// for a trace gas): 6 e's 7.9 K of 30 come to (1 - 7.9 / 30)² = 0.54, times 0.72 times 0.24 = 0.094,
// within 10 % of the 0.10 tuned (the linear fall gave 0.127, 27 % over).
/// The fog density (x507) of a planet whose gas freezes at the ground, with the clouds at full
/// strength and the gas the whole air.
const FOG_SCALE: f64 = 0.24;
/// How much more fog a tidally locked body gets: its nights are long (§2.7), capped at [`FOG_SCALE`].
const LOCKED_FOG: f64 = 1.5;

/// A gas that can freeze into clouds: its triple point, heat of sublimation and its ice.
struct Ice {
    /// The game's name for the gas.
    name: &'static str,
    /// What the clouds are called when they are ice, and when they are droplets.
    label: &'static str,
    droplets: &'static str,
    /// Triple point temperature, K.
    t_triple: f64,
    /// Triple point pressure, Pa.
    p_triple: f64,
    /// Heat of sublimation, J/mol.
    latent: f64,
    /// The ice's density, kg/m³ (§1.4: water 920, CO2 1600; the others' solid densities).
    density: f64,
    /// The cloud particles' effective radius, m (§6.1 item 4: water 2 to 5 µm, CO2 about 1 µm;
    /// 2 µm where the report gives none).
    particle_m: f64,
}

const ICES: [Ice; 9] = [
    Ice { name: "CarbonDioxide", label: "carbon dioxide ice", droplets: "carbon dioxide clouds", t_triple: 216.58, p_triple: 518_000.0, latent: 25_200.0, density: 1600.0, particle_m: 1e-6 },
    Ice { name: "Water", label: "water ice", droplets: "water clouds", t_triple: 273.16, p_triple: 611.66, latent: 51_000.0, density: 920.0, particle_m: 3e-6 },
    Ice { name: "Ammonia", label: "ammonia ice", droplets: "ammonia clouds", t_triple: 195.4, p_triple: 6_060.0, latent: 28_900.0, density: 820.0, particle_m: 2e-6 },
    Ice { name: "Methane", label: "methane ice", droplets: "methane clouds", t_triple: 90.69, p_triple: 11_696.0, latent: 9_130.0, density: 520.0, particle_m: 2e-6 },
    Ice { name: "Nitrogen", label: "nitrogen ice", droplets: "nitrogen clouds", t_triple: 63.15, p_triple: 12_520.0, latent: 6_290.0, density: 1030.0, particle_m: 2e-6 },
    Ice { name: "Oxygen", label: "oxygen ice", droplets: "oxygen clouds", t_triple: 54.36, p_triple: 146.3, latent: 7_260.0, density: 1530.0, particle_m: 2e-6 },
    Ice { name: "SulphurDioxide", label: "sulphur dioxide ice", droplets: "sulphur dioxide clouds", t_triple: 197.69, p_triple: 1_670.0, latent: 32_300.0, density: 1900.0, particle_m: 2e-6 },
    Ice { name: "Argon", label: "argon ice", droplets: "argon clouds", t_triple: 83.81, p_triple: 68_900.0, latent: 7_610.0, density: 1620.0, particle_m: 2e-6 },
    Ice { name: "Neon", label: "neon ice", droplets: "neon clouds", t_triple: 24.56, p_triple: 43_370.0, latent: 2_050.0, density: 1440.0, particle_m: 2e-6 },
];

impl Ice {
    /// The temperature below which the gas, at this partial pressure (Pa), freezes. `None`
    /// where the extrapolation breaks down (absurd pressures).
    fn frost_point(&self, partial_pa: f64) -> Option<f64> {
        let inverse = 1.0 / self.t_triple - (R / self.latent) * (partial_pa / self.p_triple).ln();
        (inverse > 0.0).then(|| 1.0 / inverse)
    }

    /// The pressure (Pa) of the gas over its ice at `kelvin`: the same curve read the other way.
    fn vapour_pressure(&self, kelvin: f64) -> f64 {
        self.p_triple * (-(self.latent / R) * (1.0 / kelvin - 1.0 / self.t_triple)).exp()
    }
}

/// Molar mass (kg/mol) of the game's gases; others count as 30 g/mol.
pub(crate) fn molar_mass(gas: &str) -> f64 {
    match gas {
        "CarbonDioxide" => 0.044,
        "SulphurDioxide" => 0.064,
        "Nitrogen" => 0.028,
        "Oxygen" => 0.032,
        "Argon" => 0.040,
        "Neon" => 0.020,
        "Helium" => 0.004,
        "Hydrogen" => 0.002,
        "Methane" => 0.016,
        "Ammonia" => 0.017,
        "Water" => 0.018,
        _ => 0.030,
    }
}

/// How strongly a molecule of the gas scatters light (Rayleigh) against one of Earth's air, at 550 nm:
/// 4.51e-27 cm² for air (Bodhaine et al. 1999, "On Rayleigh optical depth calculations", table 3). The
/// gases' cross-sections from their refractive index and King factor: nitrogen 4.63, oxygen 4.07,
/// carbon dioxide 11.6, methane 9.92, argon 3.99, helium 0.061 (dispersion formulas in He et al. 2021,
/// ACP 21, 14927, table 1, which give their table 2 at 532 nm), hydrogen 0.97 (Cox 2000), and from one
/// index at 589 nm with a King factor of 1 neon 0.23, ammonia 7.1, sulphur dioxide 23.6, water 3.3
/// (within some percent). Another gas counts as air. Methane also absorbs in the red (its overtone
/// bands are as strong as its scattering from 475 nm on, He et al. 2021): not in here.
pub(crate) fn rayleigh(gas: &str) -> f64 {
    let cross_section = match gas {
        "CarbonDioxide" => 11.6,
        "SulphurDioxide" => 23.6,
        "Nitrogen" => 4.63,
        "Oxygen" => 4.07,
        "Argon" => 3.99,
        "Neon" => 0.23,
        "Helium" => 0.061,
        "Hydrogen" => 0.97,
        "Methane" => 9.92,
        "Ammonia" => 7.1,
        "Water" => 3.3,
        _ => AIR_CROSS_SECTION,
    };
    cross_section / AIR_CROSS_SECTION
}

/// Earth's air: a molecule's Rayleigh cross-section at 550 nm (1e-27 cm²), the optical depth of the
/// whole of it straight up from sea level at 610, 550 and 465 nm (Bodhaine et al. 1999, table 3; 465
/// from 450 by the table's own slope), its column (kg/m², 101 325 Pa over 9.80665 m/s²) and its
/// mean molar mass (kg/mol).
const AIR_CROSS_SECTION: f64 = 4.5105;
const EARTH_RAYLEIGH_DEPTH: [f64; 3] = [0.06366, 0.09707, 0.1934];
const EARTH_COLUMN: f64 = 10_332.0;
const EARTH_MOLAR_MASS: f64 = 0.028_964_9;

/// The Rayleigh optical depth of the whole air straight up from the ground, in red, green and blue
/// (`x550`, `y550`, `z550`: the shader filters the sunlight by it, `airTint` in `edcas_clouds.hlsl`):
/// Earth's times the count of molecules over a square metre against Earth's (the column `p / g` over
/// the mean molar mass) and the gases' scattering against air's. Zeroes where the gravity is unknown.
/// Earth gets (0.064, 0.097, 0.193); Mars (610 Pa of carbon dioxide at 3.71 m/s²) 0.0026 in green,
/// as worked out for Gale crater (Lemmon et al. 2024: "almost 0.01 at 440 nm").
pub(crate) fn rayleigh_depth(gases: &[(&str, f32)], pressure: f64, gravity_ms2: f32) -> [f32; 3] {
    if gravity_ms2 <= 0.0 || pressure <= 0.0 {
        return [0.0; 3];
    }
    let total: f64 = gases.iter().map(|(_, p)| f64::from(*p)).sum();
    let scattering = if total > 0.0 { gases.iter().map(|(g, p)| rayleigh(g) * f64::from(*p)).sum::<f64>() / total } else { 1.0 };
    let molecules = pressure / f64::from(gravity_ms2) / EARTH_COLUMN * (EARTH_MOLAR_MASS / mean_molar_mass(gases));
    EARTH_RAYLEIGH_DEPTH.map(|depth| (depth * molecules * scattering) as f32)
}

/// The methane over the ground in km-amagat (`w550`: the shader's `methaneTint` takes the red, then the
/// green, as on Titan, Uranus and Neptune): its molecules over a square metre, the column `p / g` over the
/// mean molar mass times its share, over the 2.687e28 of one km-amagat (a kilometre of gas at 0 °C and
/// 1 atm). Mixed evenly through the air, as the scattering is. Titan (146.7 kPa, 1.352 m/s², 5.7 % near the
/// ground) comes out at 5.1; its own methane thins with height, measured 2.86 (Tokano et al. 2006). 0
/// without methane or where the gravity is unknown.
pub(crate) fn methane_column(gases: &[(&str, f32)], pressure: f64, gravity_ms2: f32) -> f32 {
    let total: f64 = gases.iter().map(|(_, p)| f64::from(*p)).sum();
    let share: f64 = gases.iter().filter(|(g, _)| *g == "Methane").map(|(_, p)| f64::from(*p)).sum::<f64>();
    if gravity_ms2 <= 0.0 || pressure <= 0.0 || total <= 0.0 || share <= 0.0 {
        return 0.0;
    }
    let molecules = pressure / f64::from(gravity_ms2) / mean_molar_mass(gases) * AVOGADRO * share / total;
    (molecules / KM_AMAGAT) as f32
}

const AVOGADRO: f64 = 6.022_140_76e23;
/// Molecules over a square metre in a column of one km-amagat.
const KM_AMAGAT: f64 = 2.686_78e28;

/// The air's mean molar mass (kg/mol), the gases weighed by their share; 30 g/mol without any.
pub(crate) fn mean_molar_mass(gases: &[(&str, f32)]) -> f64 {
    let total: f64 = gases.iter().map(|(_, p)| f64::from(*p)).sum();
    if total > 0.0 {
        gases.iter().map(|(g, p)| molar_mass(g) * f64::from(*p)).sum::<f64>() / total
    } else {
        0.030
    }
}

/// The three ways a gas condenses in a thin atmosphere (§1.3), by its margin `ΔT = T_s − T_f`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    /// Within 20 K of its frost point (or under it), any gas: frost, ground fog, low clouds.
    Buffered,
    /// A trace gas 20 to 90 K above its frost point that still freezes at the cold side
    /// (`T_f ≥ 0.7 T_s`): the thin, streaky veil.
    Veil,
    /// The main gas 20 to 90 K above its frost point: it condenses only up high, sparse and faint.
    High,
}

impl Regime {
    /// The vertical optical depth through a dense patch at the default strength (70 %) the regime is
    /// drawn with, from the least to the most cloud (`CLOUDS-PLAN.md` phase 1: veils and fog keep
    /// today's visible level, main-gas high clouds are faint by day, §6.2), and the physical optical
    /// depths (log10) mapped onto it: the 5th to 95th percentile of the 2 359 landable bodies with air
    /// in the journals of 2026-11-11, rounded to whole decades, with 6 e (buffered, 3.5e5) on today's
    /// 0.36. Physically most of these columns would be far more opaque (a pure CO2 world's buffered
    /// cloud holds hundreds of kg/m²); the order between bodies is what is kept.
    ///
    /// The main gas's high clouds were 0.04 to 0.10 until client 0.43.156 (the grade's recommendation,
    /// taken by the plan without the owner's answer to its question 1): on Slege ZL-I b43-1 2 (argon,
    /// 24.5 K above its frost point) nothing was seen of them by day, where the released 0.43.121 drew
    /// a slab of 0.38 ("clouds are also super thin", the owner, 2026-11-12). The owner's choice of four
    /// levels in replays of that body by day and at dusk (`ed-captures/renderdoc/thin-clouds/`): 0.12 to
    /// 0.30, there by day without a search, and still under the low deck's range.
    fn drawn_depth(self) -> ((f32, f32), (f64, f64)) {
        match self {
            Regime::Buffered => ((0.15, 0.45), (2.0, 7.0)),
            Regime::Veil => ((0.05, 0.45), (2.0, 5.0)),
            Regime::High => ((0.12, 0.30), (3.0, 6.0)),
        }
    }
}

/// The air of a planet as its scan gives it.
#[derive(Clone, Copy, Debug)]
pub struct Air<'a> {
    /// The game's names with their share in percent.
    pub gases: &'a [(&'a str, f32)],
    pub pressure_pa: f32,
    pub surface_k: f32,
    /// m/s²; 0 where unknown.
    pub gravity_ms2: f32,
    pub tidal_lock: bool,
}

impl<'a> Air<'a> {
    /// Air of unknown gravity on a body that turns.
    pub fn new(gases: &'a [(&'a str, f32)], pressure_pa: f32, surface_k: f32) -> Self {
        Air { gases, pressure_pa, surface_k, gravity_ms2: 0.0, tidal_lock: false }
    }

    pub fn with_gravity(self, gravity_ms2: f32) -> Self {
        Air { gravity_ms2, ..self }
    }
}

/// What 3DMigoto gets. The names are the shader's `IniParams`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clouds {
    /// `x503`: share of the sky covered, 0 = no clouds.
    pub coverage: f32,
    /// `y503`: clouds across the visible sky (larger = smaller clouds).
    pub size: f32,
    /// `z503`: height, 0 = at the ground, 1 = highest.
    pub height: f32,
    /// `w503`
    pub brightness: f32,
    /// `x504` of the thin shell (`z505 = 0`): the largest alpha.
    pub opacity: f32,
    /// `x504` of the slab (`z505 > 0`): the alpha of a vertical path through all of it.
    pub slab_opacity: f32,
    /// `z505`: how thick the slab is (the fraction of the atmosphere), used while `volumetric`.
    pub thickness: f32,
    /// `x501`: the layer's base over the ground (the planet's radius `w507`), metres; 0 where the
    /// gravity is unknown: the shader then places it by `z503` and `z505` in Elite's shell as before.
    pub base_m: f32,
    /// `y501`: the slab's thickness, metres (the Thickness setting in it, as in `thickness`).
    pub thickness_m: f32,
    /// `z508`: the share of that thickness beyond a layer of Mars's scale height (`DEEP_FROM_SCALE_HEIGHT_M`):
    /// the shader draws that much of it as a deep haze of ice, not as taller clouds. 0 on Mars and below.
    pub deep: f32,
    /// `z501`: the wind the clouds drift with, m/s (the shader's clock is `z515`); 0 = still.
    pub wind_ms: f32,
    /// `w501`: how strongly the cover follows the local time (1: 1.43 times `x503` at the terminator
    /// and at night, 0.57 times under the sun; the mean over the day side kept); 0 = not at all.
    pub local_time: f32,
    /// `x502`: how strongly the air reddens a low sun, its column mass `p / g` over a dense one's
    /// (Earth's 10 000 kg/m²), 0.01 to 1; 0 where the gravity is unknown (the shader then reddens as
    /// before, fully).
    pub reddening: f32,
    /// `y502`: the air's scale height, metres; 0 where unknown.
    pub scale_height_m: f32,
    /// `z502`: the slab's shadow on the ground (`edcas_cloud_shade.hlsl`): 1 = drawn, 0 = not (the
    /// pass does not run). The player's setting: the forecast starts out with it on and
    /// [`crate::ground_tint`] sets it from the settings, off without the slab.
    pub shadows: bool,
    /// `x550`, `y550`, `z550`: the air's Rayleigh optical depth straight up from the ground in red,
    /// green and blue ([`rayleigh_depth`]); zeroes where the gravity is unknown (the shader then
    /// reddens a low sun by `x502` as before).
    pub air_depth: [f32; 3],
    /// `w550`: the methane over the ground, km-amagat ([`methane_column`]); 0 = none.
    pub methane_kmam: f32,
    /// `x521` to `w521`: the main gas's high clouds over a trace gas's layer ([`Forecast::high`]),
    /// drawn as a thin shell above the slab: their cover, height over the ground (m), the alpha of a
    /// vertical path through a dense patch, and their wind (m/s). Cover 0 = none (also where the
    /// gravity, and so their height, is unknown).
    pub high: [f32; 4],
    /// Rows 618 and 619: the wind's belts by latitude ([`belts`]).
    pub belts: Belts,
    /// `x522` to `w522`, `x528` to `z528`: the photochemical haze, also over a sky without clouds.
    pub haze: Haze,
    /// `x529`, `y529`: the amplitude of the waves across the wind (undulatus, noctilucent bands and
    /// billows) in the clouds' own layer and in the second layer ([`wave_amplitude`]); 0 = none.
    pub waves: [f32; 2],
    /// `z529`, `w529`: the buffered deck's cells by night and rows along the wind by day, their
    /// strengths (the rows only in a wind of [`ROWS_MIN_WIND_MS`] or more); 0 = none.
    pub deck: [f32; 2],
    /// `x530`: the length of the fall streaks under an ice veil, in slab thicknesses ([`virga_length`]
    /// times [`VIRGA_STRENGTH`]); 0 = none.
    pub virga: f32,
    /// `y530`: how smooth the veil is, its streaks and wisps taken away towards a sheet (cirrostratus
    /// nebulosus, [`Forecast::smooth_veil`]); 0 = as before, 1 = smooth.
    pub smooth: f32,
    /// `z530`: the 22 degree halo's strength (water ice's hexagonal crystals; the smooth veil); 0 = none.
    pub halo: f32,
    /// `w530`: a droplet layer's softer edges (less erosion: droplets do not fall out in wisps); 0 for ice.
    pub droplet_edges: f32,
    /// Draw the slab (`z505` = thickness, `x504` = slab opacity) instead of the thin shell
    /// (`z505` = 0, `x504` = opacity). The player's setting; the forecast starts out with it on
    /// and [`crate::ground_tint`] sets it from the settings.
    pub volumetric: bool,
    /// `y504`: 0 = puffy, 1 = cirrus streaks.
    pub streaks: f32,
    /// Twilight glow. No longer in the values file: the shader doesn't read `z504` any more.
    pub glow: f32,
    /// `w504`
    pub iridescence: f32,
    /// `x507`: how dense the ground fog is (1 = about 400 m of sight), 0 = none. The player's
    /// fog setting zeroes it in [`crate::ground_tint`].
    pub fog: f32,
    /// `w507`: the planet's radius in metres, for the fog's metres; 0 where the body is not known
    /// ([`for_body`] fills it in).
    pub radius_m: f32,
    /// `y507`: how deep the fog is, in metres. The shader reads 0 as its own 800, so the player's
    /// setting is always written (the forecast starts at [`FOG_DEPTH_M`]).
    pub fog_depth_m: f32,
    /// `x508`: how soft the clouds' edge is (larger = softer). The shader reads 0 as its own 0.5,
    /// so the setting never writes 0 (the forecast starts at [`EDGE_SOFTNESS`]).
    pub softness: f32,
    /// `x509`: how strong the frost on the cockpit canopy is (`scripts/ed-shader/edcas_canopy_ice.hlsl`
    /// draws it while the ship is in cloud or fog). The shader reads 0 as its own 1, so the
    /// setting never writes 0 (the forecast starts at [`FROST_STRENGTH`]).
    pub frost: f32,
    /// `w509`: how strongly the game's lamps light the fog, a factor of the physical glow
    /// (`scripts/ed-shader/edcas_lights.hlsl`); 0 is none. Set from the settings in
    /// [`crate::ground_tint`] (the forecast starts at [`LAMP_GLOW`]).
    pub lamp_glow: f32,
}

impl Clouds {
    /// No clouds. Only `x503` matters then; the writer leaves the others as they are.
    pub const NONE: Clouds = Clouds { coverage: 0.0, size: 0.0, height: 0.0, brightness: 0.0, opacity: 0.0, slab_opacity: 0.0, thickness: 0.0, base_m: 0.0, deep: 0.0, thickness_m: 0.0, wind_ms: 0.0, local_time: 0.0, reddening: 0.0, scale_height_m: 0.0, shadows: false, air_depth: [0.0; 3], methane_kmam: 0.0, high: [0.0; 4], belts: Belts::ONE, haze: Haze::NONE, waves: [0.0; 2], deck: [0.0; 2], virga: 0.0, smooth: 0.0, halo: 0.0, droplet_edges: 0.0, volumetric: false, streaks: 0.0, glow: 0.0, iridescence: 0.0, fog: 0.0, radius_m: 0.0, fog_depth_m: 0.0, softness: 0.0, frost: 0.0, lamp_glow: 0.0 };

    /// The values file's lines. Without clouds that is `x503 = 0`, `x507 = 0` and `x521 = 0` alone: the other
    /// values are left as they were, so the file keeps the last clouds' look (or the defaults of
    /// `edcas.ini` before any), but the fog of the last planet doesn't stay on one without air.
    /// `z505` is the thickness for the slab and 0 for the thin shell, and `x504` goes with it.
    /// `y507`, `x508`, `x509` and `w509` (the fog's depth, the clouds' edge, the canopy frost, the lamps' glow) come last, with clouds
    /// only: the frost needs cloud or fog anyway, and its own measure fades out without them.
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        if self.coverage <= 0.0 {
            let mut lines = vec![("x503", "0.000".to_string()), ("x507", "0.000".to_string()), ("x521", "0.000".to_string())];
            lines.extend(self.body_assignments());
            lines.extend(self.haze.assignments());
            return lines;
        }
        // A slab of no thickness (Cloud Thickness 0 %) is the thin shell, with the shell's opacity:
        // the slab's x504 drew it about three times too opaque.
        let (opacity, thickness) =
            if self.volumetric && self.thickness > 0.0 { (self.slab_opacity, self.thickness) } else { (self.opacity, 0.0) };
        [
            ("x503", self.coverage),
            ("y503", self.size),
            ("z503", self.height),
            ("w503", self.brightness),
            ("x504", opacity),
            ("y504", self.streaks),
            ("w504", self.iridescence),
            ("z505", thickness),
        ]
        .map(|(name, v)| (name, format!("{v:.3}")))
        .into_iter()
        .chain([
            ("x501", format!("{:.0}", self.base_m)),
            ("y501", format!("{:.0}", self.thickness_m)),
            ("z501", format!("{:.1}", self.wind_ms)),
            ("w501", format!("{:.2}", self.local_time)),
            ("x502", format!("{:.3}", self.reddening)),
            ("y502", format!("{:.0}", self.scale_height_m)),
            ("z502", if self.shadows && self.volumetric { "1" } else { "0" }.to_string()),
            ("x550", format!("{:.4}", self.air_depth[0])),
            ("y550", format!("{:.4}", self.air_depth[1])),
            ("z550", format!("{:.4}", self.air_depth[2])),
            ("w550", format!("{:.4}", self.methane_kmam)),
            ("x507", format!("{:.3}", self.fog)),
            ("w507", format!("{:.0}", self.radius_m)),
            ("y507", format!("{:.0}", self.fog_depth_m)),
            ("x508", format!("{:.3}", self.softness)),
            ("z508", format!("{:.3}", self.deep)),
            ("x509", format!("{:.3}", self.frost)),
            ("w509", format!("{:.3}", self.lamp_glow)),
            ("x521", format!("{:.3}", self.high[0])),
            ("y521", format!("{:.0}", self.high[1])),
            ("z521", format!("{:.3}", self.high[2])),
            ("w521", format!("{:.1}", self.high[3])),
            ("x529", format!("{:.3}", self.waves[0])),
            ("y529", format!("{:.3}", self.waves[1])),
            ("z529", format!("{:.3}", self.deck[0])),
            ("w529", format!("{:.3}", self.deck[1])),
            ("x530", format!("{:.3}", self.virga)),
            ("y530", format!("{:.3}", self.smooth)),
            ("z530", format!("{:.3}", self.halo)),
            ("w530", format!("{:.3}", self.droplet_edges)),
        ])
        .chain(self.belts.assignments())
        .chain(self.haze.assignments())
        .collect()
    }

    /// The body's own rows, written with or without clouds: the scale height `y502`, the air's
    /// column (row 550) and the radius `w507` (0 where unknown). They describe the body, not the
    /// clouds' look, so none may stay from the last one: on a moon without clouds (Outorns EH-S
    /// d5-2 A 2 b, 425.6 km) its neighbour's 7,392.5 km radius and thick ammonia air stayed, and
    /// the dust haze took its sunlight's colour from that air (ed_frame133319, 2026-11-23).
    /// So the wind's belts (rows 618 and 619), which the dust blows in on every body, and the shade pass's switch
    /// `z502`, which a dust storm's dimming of the ground needs too (the review of 2026-12-28: a cloudy planet's
    /// belts and switch stayed on the next planet without clouds).
    fn body_assignments(&self) -> Vec<(&'static str, String)> {
        let mut rows = vec![
            ("y502", format!("{:.0}", self.scale_height_m)),
            ("x550", format!("{:.4}", self.air_depth[0])),
            ("y550", format!("{:.4}", self.air_depth[1])),
            ("z550", format!("{:.4}", self.air_depth[2])),
            ("w550", format!("{:.4}", self.methane_kmam)),
            ("w507", format!("{:.0}", self.radius_m)),
            ("z502", if self.shadows && self.volumetric { "1" } else { "0" }.to_string()),
        ];
        rows.extend(self.belts.assignments());
        rows
    }
}

/// The most wind belts between the poles the shader takes (rows 618 and 619 hold seven turns and the count).
pub const MAX_BELTS: usize = 7;

/// How fast the weather's regions and a storm travel over the wind of the layer (the shader's `REGION_DRIFT`).
pub const REGION_DRIFT: f64 = 0.35;

/// The wind's belts by latitude, south pole to north pole (client 0.43.514; the second stage of the wind
/// field, `edcas_clouds.hlsl` `setWind`). Inside a belt the clouds turn about the spin axis as one piece;
/// `turn[b]` is how fast belt `b` turns against a layer whose wind blows east at its own speed on the
/// equator (1, the one belt of 0.43.513), negative for a wind to the west.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Belts {
    pub n: u8,
    pub turn: [f32; MAX_BELTS],
}

impl Belts {
    /// One belt round the whole planet, east at the layer's wind.
    pub const ONE: Belts = Belts { n: 1, turn: [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] };

    fn assignments(&self) -> [(&'static str, String); 8] {
        let t = |i: usize| format!("{:.3}", self.turn[i]);
        [("x618", t(0)), ("y618", t(1)), ("z618", t(2)), ("w618", t(3)), ("x619", t(4)), ("y619", t(5)), ("z619", t(6)), ("w619", self.n.to_string())]
    }

    /// How fast the belt at the latitude `lat` (radians) turns against the layer's own turn; the edges as
    /// the shader's `beltPlace` without its meander.
    pub fn turn_at(&self, lat: f64) -> f64 {
        let n = usize::from(self.n.max(1));
        let b = (((lat / std::f64::consts::PI + 0.5) * n as f64).floor().max(0.0) as usize).min(n - 1);
        f64::from(self.turn[b])
    }

    /// The wind's speed in belt `b` over the layer's own, east positive, at the belt's middle latitude.
    pub fn speed(&self, b: usize) -> f64 {
        f64::from(self.turn[b]) * belt_latitude(b, usize::from(self.n)).cos()
    }
}

/// The middle latitude of belt `b` of `n`, radians, south negative.
fn belt_latitude(b: usize, n: usize) -> f64 {
    ((b as f64 + 0.5) / n as f64 - 0.5) * std::f64::consts::PI
}

/// How many belts a planet's wind falls into and how each blows, from its spin (`rotation_period_s`, the
/// journal's, either sign), its radius (m) and the cloud layer's wind (m/s).
///
/// The count is the planet's width in Rhines scales: a jet is about pi sqrt(U / beta) wide, beta = 2 Omega / R
/// on the equator, so pole to pole there is room for sqrt(2 Omega R / U) of them (Rhines 1975, "Waves and
/// turbulence on a beta-plane"; Earth at 30 m/s: 5.6, its three cells a hemisphere; Mars 4; Jupiter at 50 m/s
/// 22; Venus and Titan under 1, one wind round the whole planet). A slow or locked body so keeps the one belt
/// it had, blowing east (superrotation, as on Venus and Titan).
///
/// With more than one, the belt next to the equator blows west at half the wind (the trades), the next one
/// east at the full wind (the westerlies) and so on in turn, weaker towards the poles by the square root of
/// the latitude's cosine (Earth's polar easterlies are about half its westerlies). The two hemispheres are the
/// same; with an odd count one belt lies across the equator.
pub fn belts(rotation_period_s: f32, radius_m: f32, wind_ms: f32) -> Belts {
    let period = f64::from(rotation_period_s).abs();
    let (radius, wind) = (f64::from(radius_m), f64::from(wind_ms));
    if period <= 0.0 || radius <= 0.0 || wind <= 0.0 {
        return Belts::ONE;
    }
    let omega = std::f64::consts::TAU / period;
    let n = ((2.0 * omega * radius / wind).sqrt().round() as usize).clamp(1, MAX_BELTS);
    if n == 1 {
        return Belts::ONE;
    }
    let mut turn = [0.0; MAX_BELTS];
    for (b, t) in turn.iter_mut().enumerate().take(n) {
        // How many belts lie between this one and the equator.
        let from_equator = if n % 2 == 1 { b.abs_diff((n - 1) / 2) } else if b >= n / 2 { b - n / 2 } else { n / 2 - 1 - b };
        let cos = belt_latitude(b, n).cos();
        let speed = if from_equator == 0 { -0.5 } else if from_equator % 2 == 1 { cos.sqrt() } else { -cos.sqrt() };
        *t = (speed / cos) as f32;
    }
    Belts { n: n as u8, turn }
}

/// What makes a planet's photochemical haze (§4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HazeKind {
    /// Methane with nitrogen: tholins, orange-brown, blue in forward scatter (Titan, Pluto).
    Tholin,
    /// Methane alone: hydrocarbons, yellow-grey.
    Hydrocarbon,
    /// Ammonia: hydrazine, white-yellow (Jupiter's by analogy).
    Hydrazine,
    /// Sulphur dioxide with water: sulphur and sulphuric acid, pale yellow (Venus).
    Sulphur,
}

impl HazeKind {
    /// Its colour (linear) and how blue it turns in forward scatter.
    fn look(self) -> ([f32; 3], f32) {
        match self {
            HazeKind::Tholin => ([0.80, 0.52, 0.28], 1.0),
            HazeKind::Hydrocarbon => ([0.78, 0.74, 0.58], 0.0),
            HazeKind::Hydrazine => ([0.92, 0.90, 0.74], 0.0),
            HazeKind::Sulphur => ([0.95, 0.86, 0.55], 0.0),
        }
    }

    fn words(self) -> &'static str {
        match self {
            HazeKind::Tholin => "orange haze",
            HazeKind::Hydrocarbon => "yellow-grey haze",
            HazeKind::Hydrazine => "white-yellow haze",
            HazeKind::Sulphur => "pale yellow haze",
        }
    }
}

/// The photochemical haze the shader draws in closed form (`photoHaze` in `edcas_clouds.hlsl`): rows
/// `x522` (vertical optical depth from the ground, 0 = none), `y522` (scale height, m), `z522` (the
/// ground's radius, m), `w522` (blue in forward scatter), `x528` to `z528` (colour).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haze {
    pub kind: Option<HazeKind>,
    pub depth: f32,
    pub scale_height_m: f32,
    pub radius_m: f32,
    pub forward_blue: f32,
    pub colour: [f32; 3],
}

impl Haze {
    pub const NONE: Haze = Haze { kind: None, depth: 0.0, scale_height_m: 0.0, radius_m: 0.0, forward_blue: 0.0, colour: [0.0; 3] };

    /// `x522 = 0` alone without haze (the rest stays for 3DMigoto's fade to 0).
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        if self.depth <= 0.0 || self.radius_m <= 0.0 {
            return vec![("x522", "0.000".to_string())];
        }
        vec![
            ("x522", format!("{:.4}", self.depth)),
            ("y522", format!("{:.0}", self.scale_height_m)),
            ("z522", format!("{:.0}", self.radius_m)),
            ("w522", format!("{:.2}", self.forward_blue)),
            ("x528", format!("{:.3}", self.colour[0])),
            ("y528", format!("{:.3}", self.colour[1])),
            ("z528", format!("{:.3}", self.colour[2])),
        ]
    }
}

/// The haze an air makes in sunlight (§4.2; no gate on the star's distance: Pluto's haze forms at
/// 30 to 50 AU): its parent gas at any share is the switch, the vertical optical depth 0.01 to 0.1
/// (§6.2) grows with the square roots of the parent's share and of the column mass (per 1 000 kg/m²),
/// halved for methane without nitrogen (tholins need the nitrogen), times the strength over the
/// default. 0.5 % methane in Pluto's 1.6 kg/m² comes to the floor, 0.01; 2 % in 1 kPa at 0.1 g to
/// 0.023; pure methane at 1 kPa and 0.15 g to 0.084. None without the gravity (no column, no height).
fn haze(air: &Air, strength: f32, scale_height: f64) -> Haze {
    if air.gravity_ms2 <= 0.0 || scale_height <= 0.0 || strength <= 0.0 {
        return Haze::NONE;
    }
    let share = |name: &str| air.gases.iter().filter(|(n, _)| *n == name).map(|(_, p)| f64::from(*p)).sum::<f64>();
    let column = f64::from(air.pressure_pa) / f64::from(air.gravity_ms2);
    let min = f64::from(MIN_PERCENT);
    let mut kinds = Vec::new();
    let methane = share("Methane");
    if methane >= min {
        kinds.push(if share("Nitrogen") >= 1.0 { (HazeKind::Tholin, methane, 1.0) } else { (HazeKind::Hydrocarbon, methane, 0.5) });
    }
    if share("Ammonia") >= min {
        kinds.push((HazeKind::Hydrazine, share("Ammonia"), 1.0));
    }
    if share("SulphurDioxide") >= min && share("Water") >= min {
        kinds.push((HazeKind::Sulphur, share("SulphurDioxide"), 1.0));
    }
    let depth = |percent: f64, factor: f64| (0.01 + 0.09 * ((percent / 100.0).sqrt() * (column / 1000.0).sqrt()).clamp(0.0, 1.0)) * factor;
    let Some((kind, percent, factor)) = kinds.into_iter().max_by(|a, b| depth(a.1, a.2).total_cmp(&depth(b.1, b.2))) else {
        return Haze::NONE;
    };
    let (colour, forward_blue) = kind.look();
    Haze {
        kind: Some(kind),
        depth: (depth(percent, factor) * f64::from(strength / REFERENCE_STRENGTH)) as f32,
        scale_height_m: scale_height as f32,
        radius_m: 0.0,
        forward_blue,
        colour,
    }
}

/// Why a planet has no clouds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoClouds {
    /// No atmosphere, or the scan has none of its data.
    Airless,
    /// There is air, but none of its gases freeze into clouds (helium, hydrogen, …).
    NothingFreezes,
    /// Every gas that could is too warm to freeze at any height, or more than 90 K above its frost point.
    TooWarm,
}

/// The main gas's high, faint clouds over a trace gas's layer (§3.1: Mars's CO2 clouds over its
/// water belt): decided here, drawn as the thin shell above the slab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HighLayer {
    /// What they are made of ("carbon dioxide ice").
    pub label: &'static str,
    /// The gas's margin above its frost point, K (20 to 90).
    pub margin_k: f64,
    /// Share of the sky covered, as `x503`.
    pub coverage: f32,
    /// The alpha of a vertical path through a dense patch at the strength asked for.
    pub opacity: f32,
}

/// The clouds for an atmosphere and where they come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forecast {
    pub clouds: Clouds,
    /// What the clouds are made of ("water ice", "water clouds" for droplets) and how high
    /// the gas's frost line is: 0 at the ground,
    /// 1 at the top of the air. Negative: the gas freezes right at the surface.
    pub source: Result<(&'static str, f64), NoClouds>,
    /// How the clouds' gas condenses; `None` without clouds.
    pub regime: Option<Regime>,
    /// The main gas's high clouds above a trace gas's layer, when it has them.
    pub high: Option<HighLayer>,
    /// The layer is droplets (the gas's frost point above its triple point): no virga, halo or
    /// iridescence, and no ice names (CLOUD-TYPES-THIN-ATMOSPHERES.md summary 3).
    pub droplets: bool,
    /// A thin veil of water ice that is broad and slow: the smooth veil, cirrostratus-like ([`smooth_veil`]).
    pub smooth_veil: bool,
}

impl Forecast {
    pub const AIRLESS: Forecast = Forecast { clouds: Clouds::NONE, source: Err(NoClouds::Airless), regime: None, high: None, droplets: false, smooth_veil: false };

    /// The clouds to draw in `weather`: a storm's warm dust thins the low layers (the deck and the veil) and
    /// its wind carries them faster. The main gas's high clouds stay: five scale heights up, over the
    /// three a storm's dust reaches (CLOUDS-RESEARCH.md §6). The forecast itself, and so its words, is the
    /// calm one.
    pub fn in_weather(&self, weather: &Weather) -> Clouds {
        let c = self.clouds;
        match self.regime {
            Some(Regime::Buffered | Regime::Veil) => {
                Clouds { coverage: (f64::from(c.coverage) * weather.cloud_cover()) as f32, wind_ms: (f64::from(c.wind_ms) * weather.drift) as f32, ..c }
            }
            Some(Regime::High) | None => c,
        }
    }

    /// No clouds and no haze, but the body's own rows (Clouds::body_assignments): for the clouds
    /// switched off, so the dust haze still has the body's air.
    pub fn body_only(&self) -> Forecast {
        let c = &self.clouds;
        let clouds = Clouds { radius_m: c.radius_m, scale_height_m: c.scale_height_m, air_depth: c.air_depth, methane_kmam: c.methane_kmam, belts: c.belts, ..Clouds::NONE };
        Forecast { clouds, ..Forecast::AIRLESS }
    }

    /// One line for the settings, e.g. "Clouds: sulphur dioxide ice, cirrus-like veil, sparse".
    pub fn summary(&self) -> String {
        let text = self.clouds_summary();
        match self.clouds.haze.kind {
            Some(kind) if self.clouds.haze.depth > 0.0 => format!("{text}; {}", kind.words()),
            _ => text,
        }
    }

    fn clouds_summary(&self) -> String {
        match self.source {
            Err(NoClouds::Airless) => "No clouds: no atmosphere here".to_string(),
            Err(NoClouds::NothingFreezes) => "No clouds: none of its gases freeze".to_string(),
            Err(NoClouds::TooWarm) => "No clouds: too warm for any gas to freeze".to_string(),
            Ok((label, _)) => {
                // The words go by the modelled coverage, before it is scaled for drawing.
                let c = f64::from(self.clouds.coverage) / COVERAGE_SCALE;
                let spread = if c < 0.3 {
                    "sparse"
                } else if c < 0.5 {
                    "scattered"
                } else {
                    "widespread"
                };
                let fog = if self.clouds.fog > 0.0 { ", with ground fog" } else { "" };
                let form = match self.regime {
                    Some(Regime::Buffered) => format!("low {}, {spread}{fog}", layer_name(Regime::Buffered, self.droplets, false)),
                    Some(Regime::Veil) => format!("{}, {spread}{fog}", layer_name(Regime::Veil, self.droplets, self.smooth_veil)),
                    Some(Regime::High) | None => format!("{}, faint{fog}", layer_name(Regime::High, self.droplets, false)),
                };
                match self.high {
                    Some(high) => format!("Clouds: {label}, {form}; above: {}, {}, faint", high.label, layer_name(Regime::High, false, false)),
                    None => format!("Clouds: {label}, {form}"),
                }
            }
        }
    }
}

/// The name a layer goes by in the settings: the cloud catalogue's word for the form the physics allows
/// at 0.001 to 0.1 atm (CLOUD-TYPES-THIN-ATMOSPHERES.md §8), "-like" or "-type" since the substance is
/// rarely water. Cirrus, cirrostratus and the noctilucent forms are ice by definition: a droplet veil is a
/// "thin veil", droplet high clouds "thin high clouds". Never a name §8 says to avoid (cumulus,
/// cumulonimbus, nimbostratus, anvil, rain, drizzle).
fn layer_name(regime: Regime, droplets: bool, smooth: bool) -> &'static str {
    match regime {
        Regime::Buffered => "stratocumulus-like deck",
        Regime::Veil if droplets => "thin veil",
        Regime::Veil if smooth => "cirrostratus-like veil",
        Regime::Veil => "cirrus-like veil",
        Regime::High if droplets => "thin high clouds",
        Regime::High => "noctilucent-type high clouds",
    }
}

/// Whether a thin veil is the smooth one, cirrostratus nebulosus (CLOUD-TYPES-PLAN.md phase 5): water
/// ice (the halo's crystals), broad (drawn cover [`SMOOTH_VEIL_COVER`] or more) and in light wind (the
/// lower third of the veil's wind range, a stable layer: CT §3 "nebulosus: stable air, light wind").
fn smooth_veil(regime: Regime, gas: &str, droplets: bool, coverage: f64, wind_ms: f64) -> bool {
    let light_wind = wind(Regime::Veil, BUFFERED_MARGIN_K + (CLEAR_MARGIN_K - BUFFERED_MARGIN_K) / 3.0);
    regime == Regime::Veil && gas == "Water" && !droplets && coverage >= SMOOTH_VEIL_COVER && wind_ms <= light_wind + 1e-3
}

/// One gas of the air that can make clouds, and how.
struct Candidate {
    ice: &'static Ice,
    /// Its share of the air, percent.
    percent: f64,
    partial: f64,
    t_frost: f64,
    /// `T_s − T_f`, K.
    margin: f64,
    /// The frost line's height as a share of the air (0 at the ground, 1 at the top).
    m: f64,
    regime: Regime,
    main: bool,
}

/// The vertical optical depth a regime is drawn with at the default strength: the physical one (the
/// condensed column `W = f q p / g`, §1.4, §6.1 item 4) mapped in log10 onto the regime's range, or,
/// with the gravity unknown, today's opacity (from the gas's partial pressure), held under the
/// regime's top.
fn drawn_depth(c: &Candidate, air: &Air, mean_molar: f64) -> f32 {
    let ((least, most), (low, high)) = c.regime.drawn_depth();
    if air.gravity_ms2 <= 0.0 {
        let alpha = ((c.partial.log10() / 4.0).clamp(0.15, 0.8) as f32) * REFERENCE_STRENGTH * OPACITY_SCALE * SLAB_OPACITY_SCALE;
        return (-(1.0 - alpha).ln()).min(most);
    }
    // The vapour column the gas can hold: its own partial pressure, at most what its ice lets the
    // air at the surface temperature carry (§1.4 "the limit is the saturation vapour pressure"; at
    // the cold side it would leave a trace veil nothing, see CLOUDS-PLAN's deviations).
    let vapour = c.partial.min(c.ice.vapour_pressure(f64::from(air.surface_k)));
    let condensed = CONDENSED_SHARE * (molar_mass(c.ice.name) / mean_molar) * vapour / f64::from(air.gravity_ms2);
    let tau = 1.5 * condensed / (c.ice.density * c.ice.particle_m);
    let share = ((tau.max(1e-12).log10() - low) / (high - low)).clamp(0.0, 1.0) as f32;
    least + (most - least) * share
}

/// The slab's alpha along a vertical path (`x504` of the slab) for an optical depth drawn at the
/// default strength, at `strength` (linear in the strength, as before).
fn slab_alpha(depth: f32, strength: f32) -> f32 {
    ((1.0 - (-depth).exp()) * strength / REFERENCE_STRENGTH).min(0.999)
}

/// The clouds of an atmosphere at `strength` (0–1), how visible the clouds are made.
pub fn forecast(air: &Air, strength: f32) -> Forecast {
    let (pressure, surface) = (f64::from(air.pressure_pa), f64::from(air.surface_k));
    if air.gases.is_empty() || pressure <= 0.0 || surface <= 0.0 {
        return Forecast::AIRLESS;
    }
    let strength = strength.clamp(0.0, 1.0);
    let mean_molar = mean_molar_mass(air.gases);
    // In metres over the ground where the scale height is known.
    let scale_height = if air.gravity_ms2 > 0.0 { R * surface / (mean_molar * f64::from(air.gravity_ms2)) } else { 0.0 };
    let haze = haze(air, strength, scale_height);
    let air_depth = rayleigh_depth(air.gases, pressure, air.gravity_ms2);
    let methane_kmam = methane_column(air.gases, pressure, air.gravity_ms2);
    let top = TOP_OF_AIR * surface;
    let cold = COLD_SIDE * surface;
    let main_gas = air.gases.iter().fold(None, |best: Option<(&str, f32)>, &(name, percent)| match best {
        Some((_, most)) if most >= percent => best,
        _ => Some((name, percent)),
    });
    let mut candidates = Vec::new();
    let mut freezers = 0;
    for &(name, percent) in air.gases {
        let Some(ice) = ICES.iter().find(|i| i.name == name) else { continue };
        let partial = pressure * f64::from(percent) / 100.0;
        if percent < MIN_PERCENT || partial <= 0.0 {
            continue;
        }
        let Some(t_frost) = ice.frost_point(partial) else { continue };
        freezers += 1;
        let margin = surface - t_frost;
        let m = margin / (surface - top);
        if m >= 1.0 || margin > CLEAR_MARGIN_K {
            continue;
        }
        let main = main_gas.is_some_and(|(n, _)| n == name);
        let regime = if margin < BUFFERED_MARGIN_K {
            Regime::Buffered
        } else if main {
            Regime::High
        } else if t_frost >= cold {
            Regime::Veil
        } else {
            continue;
        };
        candidates.push(Candidate { ice, percent: f64::from(percent), partial, t_frost, margin, m, regime, main });
    }
    // The gas that freezes lowest makes the clouds; the main gas's high clouds only when no other
    // gas makes any, else they are the second layer above.
    let lowest = |high: bool| candidates.iter().filter(|c| (c.regime == Regime::High) == high).min_by(|a, b| a.margin.total_cmp(&b.margin));
    let Some(c) = lowest(false).or_else(|| lowest(true)) else {
        let clouds = Clouds { haze, scale_height_m: scale_height as f32, air_depth, methane_kmam, ..Clouds::NONE };
        return Forecast { clouds, source: Err(if freezers == 0 { NoClouds::NothingFreezes } else { NoClouds::TooWarm }), ..Forecast::AIRLESS };
    };
    let (m, percent) = (c.m, c.percent);

    // A trace gas covers less of the sky: full cover from a quarter of the air up.
    let abundance = ((percent / 100.0).sqrt() + 0.3).clamp(0.0, 1.0);
    let coverage = match c.regime {
        Regime::Buffered => COVERAGE_SCALE * abundance * if m < 0.0 { 0.5 } else { (0.15 + 0.55 * (1.0 - m)).clamp(0.0, 0.7) },
        // 10 to 28 %, more the more of the cold side's range the gas is saturated over: 0 where it
        // just freezes at T_cold, 1 at the buffered regime's edge.
        Regime::Veil => 0.10 + 0.18 * ((c.t_frost - cold) / (surface - BUFFERED_MARGIN_K - cold).max(1e-6)).clamp(0.0, 1.0),
        Regime::High => high_coverage(c.margin),
    };
    let height = if m < 0.0 { 0.1 } else { (0.15 + 0.7 * m).clamp(0.1, 0.85) };
    let slab = slab_alpha(drawn_depth(c, air, mean_molar), strength);
    // Fog hugs the ground, high clouds are thin flat layers, the rest is in between.
    let thickness = if m < 0.0 {
        FOG_THICKNESS
    } else if m > 0.66 {
        HIGH_THICKNESS
    } else {
        THICKNESS
    };
    let base_scale_heights = match c.regime {
        Regime::Buffered => (0.05 + BUFFERED_BASE_PER_K * c.margin).clamp(0.05, 0.3),
        // 1 H at the buffered regime's edge to 4 H at the clear sky's (§6.2: 1 to 4 H).
        Regime::Veil => 1.0 + 3.0 * ((c.margin - BUFFERED_MARGIN_K) / (CLEAR_MARGIN_K - BUFFERED_MARGIN_K)).clamp(0.0, 1.0),
        Regime::High => HIGH_BASE_SCALE_HEIGHTS,
    };

    // Ground fog where the gas reaches its frost point near the ground on the cold side: the main
    // gas within 30 K of it, a trace gas that freezes at T_cold (§6.1, §6.2). Full where it freezes
    // at the surface, falling with the square of the margin's share of that range.
    let fog_range = if c.main { MAIN_FOG_MARGIN_K } else { surface - cold };
    let fog_share = (1.0 - c.margin.max(0.0) / fog_range).clamp(0.0, 1.0).powi(2);
    let locked = if air.tidal_lock { LOCKED_FOG } else { 1.0 };
    let fog = (FOG_SCALE * abundance * fog_share * locked).min(FOG_SCALE) * f64::from(strength);

    // The main gas's high clouds over a trace gas's layer.
    let high = if c.main {
        None
    } else {
        lowest(true).map(|h| HighLayer {
            label: h.ice.label,
            margin_k: h.margin,
            coverage: high_coverage(h.margin) as f32,
            opacity: slab_alpha(drawn_depth(h, air, mean_molar), strength),
        })
    };
    let high_row = match high {
        Some(h) if scale_height > 0.0 => {
            [h.coverage, (HIGH_BASE_SCALE_HEIGHTS * scale_height) as f32, h.opacity, wind(Regime::High, h.margin_k) as f32]
        }
        _ => [0.0; 4],
    };
    let clouds = Clouds {
        coverage: coverage as f32,
        size: if c.regime == Regime::High { HIGH_SIZE } else { SIZE },
        height: height as f32,
        brightness: BRIGHTNESS,
        opacity: slab / SLAB_OPACITY_SCALE,
        slab_opacity: slab,
        thickness,
        base_m: (base_scale_heights * scale_height) as f32,
        thickness_m: (THICKNESS_SCALE_HEIGHTS * f64::from(thickness) * scale_height) as f32,
        deep: (1.0 - DEEP_FROM_SCALE_HEIGHT_M / scale_height.max(DEEP_FROM_SCALE_HEIGHT_M)) as f32,
        wind_ms: wind(c.regime, c.margin) as f32,
        local_time: if c.regime == Regime::High { HIGH_LOCAL_TIME } else { LOCAL_TIME },
        reddening: if air.gravity_ms2 > 0.0 { (pressure / f64::from(air.gravity_ms2) / DENSE_COLUMN).clamp(0.01, 1.0) as f32 } else { 0.0 },
        scale_height_m: scale_height as f32,
        shadows: true,
        air_depth,
        methane_kmam,
        high: high_row,
        // One belt until the body's spin and size are at hand (for_body).
        belts: Belts::ONE,
        haze,
        // The waves need the layer's height in scale heights, so the gravity (none where unknown).
        waves: if scale_height > 0.0 {
            [wave_amplitude(c.regime, base_scale_heights) as f32, if high_row[0] > 0.0 { wave_amplitude(Regime::High, HIGH_BASE_SCALE_HEIGHTS) as f32 } else { 0.0 }]
        } else {
            [0.0; 2]
        },
        virga: (virga_length(c.regime, c.t_frost > c.ice.t_triple, pressure, c.margin) * VIRGA_STRENGTH) as f32,
        smooth: 0.0,
        halo: 0.0,
        droplet_edges: if c.t_frost > c.ice.t_triple { DROPLET_EDGES } else { 0.0 },
        deck: if c.regime == Regime::Buffered {
            [DECK_CELLS as f32, if wind(c.regime, c.margin) >= ROWS_MIN_WIND_MS { DECK_ROWS as f32 } else { 0.0 }]
        } else {
            [0.0; 2]
        },
        volumetric: true,
        streaks: if m < 0.0 { 0.3 } else { (0.6 + 0.4 * m).clamp(0.0, 1.0) } as f32,
        glow: if height > 0.5 { 1.0 } else { 0.3 },
        // Iridescence for fresh, uniform crystals: the main gas's high clouds (Mars's CO2 twilight
        // clouds, §5.3); the shader shows it at dawn and dusk only.
        // Droplets have none (CLOUD-TYPES-PLAN.md phase 6: iridescence belongs to fresh ice crystals).
        iridescence: if c.regime == Regime::High && c.t_frost <= c.ice.t_triple { 0.5 } else { 0.0 },
        fog: fog as f32,
        radius_m: 0.0,
        fog_depth_m: FOG_DEPTH_M,
        softness: EDGE_SOFTNESS,
        frost: FROST_STRENGTH,
        lamp_glow: LAMP_GLOW,
    };
    let droplets = c.t_frost > c.ice.t_triple;
    let label = if droplets { c.ice.droplets } else { c.ice.label };
    let smooth_veil = smooth_veil(c.regime, c.ice.name, droplets, coverage, f64::from(clouds.wind_ms));
    // The smooth veil is a sheet with the 22 degree halo (water ice only, as smooth_veil asks).
    let clouds = if smooth_veil { Clouds { smooth: SMOOTH_VEIL, halo: HALO, ..clouds } } else { clouds };
    Forecast { clouds, source: Ok((label, m)), regime: Some(c.regime), high, droplets, smooth_veil }
}

/// The wind of a layer in `regime` at `margin` K above its frost point, m/s ([`weather::in_layer`]).
fn wind(regime: Regime, margin: f64) -> f64 {
    let share = match regime {
        Regime::Buffered => margin / BUFFERED_MARGIN_K,
        Regime::Veil | Regime::High => (margin - BUFFERED_MARGIN_K) / (CLEAR_MARGIN_K - BUFFERED_MARGIN_K),
    };
    weather::in_layer(regime, share)
}

/// The share of the sky the main gas's high clouds cover, at the clear sky's edge (90 K over the frost
/// point) and at the buffered regime's (20 K). Sporadic, a few per cent (§6.2): 3 to 6 % until client
/// 0.43.156, raised with their optical depth by the owner's choice ([`Regime::drawn_depth`]); the
/// released 0.43.121 drew 12 % on that body.
const HIGH_COVER: (f64, f64) = (0.055, 0.11);

/// The share of the sky the main gas's high clouds cover ([`HIGH_COVER`]).
fn high_coverage(margin: f64) -> f64 {
    HIGH_COVER.0 + (HIGH_COVER.1 - HIGH_COVER.0) * ((CLEAR_MARGIN_K - margin) / (CLEAR_MARGIN_K - BUFFERED_MARGIN_K)).clamp(0.0, 1.0)
}

/// The base gas of an `AtmosphereType` ("CarbonDioxideRich" → "CarbonDioxide"), for scans
/// that carry the type but no composition.
fn base_gas(atmosphere_type: &str) -> Option<&str> {
    let gas = atmosphere_type.strip_suffix("Rich").unwrap_or(atmosphere_type);
    ICES.iter().any(|i| i.name == gas).then_some(gas)
}

/// The forecast of a body's air, without its radius ([`for_body`]).
fn air_forecast(body: &BodyScan, strength: f32) -> Forecast {
    let Some(exo) = &body.exo else { return Forecast::AIRLESS };
    let gases: Vec<(&str, f32)> = if exo.composition.is_empty() {
        match base_gas(&exo.atmosphere_type) {
            Some(gas) => vec![(gas, 100.0)],
            None => return Forecast::AIRLESS,
        }
    } else {
        exo.composition.iter().map(|g| (g.name.as_str(), g.percent)).collect()
    };
    let air = Air { tidal_lock: body.tidal_lock, ..Air::new(&gases, exo.surface_pressure, body.surface_temperature).with_gravity(body.surface_gravity) };
    forecast(&air, strength)
}

/// The clouds of a scanned body. Bodies the commander hasn't scanned (only known from the
/// server) have no atmosphere data, so no clouds.
pub fn for_body(body: &BodyScan, strength: f32) -> Forecast {
    let mut forecast = air_forecast(body, strength);
    // The radius with or without clouds (Clouds::body_assignments).
    forecast.clouds.radius_m = body.radius;
    forecast.clouds.belts = belts(body.rotation_period, body.radius, forecast.clouds.wind_ms);
    if forecast.clouds.haze.depth > 0.0 {
        forecast.clouds.haze.radius_m = body.radius;
    }
    forecast
}

#[cfg(test)]
mod tests;
