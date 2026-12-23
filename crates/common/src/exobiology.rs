//! Which exobiology a body can carry, from its scan and its system's stars.
//!
//! The habitats per species come from `data/exobiology.json`, which
//! `scripts/exobiology/build.py` derives from the biological codex finds commanders shared,
//! joined to their bodies' scans: per atmosphere and body class the gravity, temperature and
//! pressure a species was found at, whether it needs volcanism or a sulphur dioxide trace,
//! and the stars it grows under. A species can grow on a body that fits any of its habitats.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const DATA: &str = include_str!("../data/exobiology.json");

#[derive(Deserialize)]
struct Data {
    genera: BTreeMap<String, String>,
    species: Vec<Species>,
    /// The colour of each codex variant, as commanders' games named it.
    #[serde(default)]
    variants: BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct Species {
    /// Codex symbol, e.g. `$Codex_Ent_Stratum_07_Name;`.
    pub symbol: String,
    /// Genus codex symbol, e.g. `$Codex_Ent_Stratum_Genus_Name;`.
    pub genus: String,
    pub name: String,
    /// How many finds the habitats were derived from.
    pub finds: u32,
    habitats: Vec<Habitat>,
    /// Classes of the star the body orbits it was never found under, though expected often.
    #[serde(default)]
    not_under: Vec<String>,
    /// The only classes it grows under, of the star the body orbits or the main star.
    only_under: Option<OnlyUnder>,
    /// Found only within this distance of systems it was found in before.
    near: Option<Near>,
    /// Found only in some places, which the rules can't tell apart.
    #[serde(default)]
    location_bound: bool,
}

/// Where a species was found: one atmosphere on one body class, with the ranges of its finds.
#[derive(Deserialize, Clone)]
pub struct Habitat {
    atmosphere: String,
    body: String,
    /// How many finds it was derived from.
    finds: u32,
    /// m/s².
    gravity: Option<[f32; 2]>,
    /// K.
    temperature: Option<[f32; 2]>,
    /// Pa.
    pressure: Option<[f32; 2]>,
    volcanism: Option<Volcanism>,
    /// Least sulphur dioxide share of the atmosphere, in percent.
    so2_min: Option<f32>,
    /// Share of the surface-scanned bodies this habitat fits on which the genus was found.
    share: Option<f32>,
    /// The same over bodies with a single biological signal, where the one genus is often another.
    share_one: Option<f32>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum Volcanism {
    /// "none": only without volcanism.
    None(NoVolcanism),
    /// Only with one of these kinds ("water geysers", "rocky magma"…).
    OneOf(Vec<String>),
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "lowercase")]
enum NoVolcanism {
    None,
}

#[derive(Deserialize)]
struct OnlyUnder {
    /// "parent" (the star the body orbits) or "main".
    star: String,
    classes: Vec<String>,
}

#[derive(Deserialize)]
struct Near {
    radius_ly: f32,
    systems: Vec<[f32; 3]>,
}

fn data() -> &'static Data {
    static PARSED: OnceLock<Data> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(DATA).expect("data/exobiology.json is valid"))
}

/// The name of a genus by its codex symbol, if any species of it is known.
pub fn genus_name(genus: &str) -> Option<&'static str> {
    data().genera.get(genus).map(String::as_str)
}

/// Every species with known habitats.
pub fn all_species() -> &'static [Species] {
    &data().species
}

/// The genera with their names, by codex symbol.
pub fn all_genera() -> impl Iterator<Item = (&'static str, &'static str)> {
    data().genera.iter().map(|(k, v)| (k.as_str(), v.as_str()))
}

/// A colour a species grows in, and what decides it.
pub struct Variant {
    /// Codex symbol, e.g. `$Codex_Ent_Stratum_07_M_Name;`.
    pub symbol: &'static str,
    pub colour: &'static str,
    /// The star class (`M`, `TTS`…) or crust material (`Polonium`) that gives this colour.
    pub code: &'static str,
}

impl Variant {
    /// Whether the colour comes from the star (a class code) rather than the crust (an element).
    pub fn from_star(&self) -> bool {
        self.code.len() <= 3 && self.code.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && self.code.chars().skip(1).all(|c| c.is_ascii_uppercase() || c == 'e')
    }
}

/// The species a codex entry is a variant of: `$Codex_Ent_Stratum_07_K_Name;` → Stratum
/// Tectonicas. Older species are their own variants.
pub fn species_of_codex(entry: &str) -> Option<&'static Species> {
    let species = data().species.iter().find(|s| s.symbol == entry);
    species.or_else(|| {
        // Odyssey variants add a colour code before "_Name;".
        let base = entry.strip_suffix("_Name;")?;
        let (head, _colour) = base.rsplit_once('_')?;
        let symbol = format!("{head}_Name;");
        data().species.iter().find(|s| s.symbol == symbol)
    })
}

/// What the prediction needs to know of a body and its system, in journal units.
#[derive(Clone, Debug, Default)]
pub struct BodyFacts {
    pub planet_class: String,
    /// `AtmosphereType`; empty or "None" for an airless body.
    pub atmosphere_type: String,
    /// Sulphur dioxide share of the atmosphere, in percent.
    pub so2_percent: f32,
    /// m/s².
    pub surface_gravity: f32,
    /// K.
    pub surface_temperature: f32,
    /// Pa; 0 when unknown.
    pub surface_pressure: f32,
    /// The scan's `Volcanism` text; empty for none.
    pub volcanism: String,
    /// `StarType` of the star the body orbits; empty when not scanned.
    pub parent_star: String,
    /// `StarType` of the system's main star; empty when not scanned.
    pub main_star: String,
    /// The system's position (ly), when known.
    pub position: Option<[f32; 3]>,
    /// Biological signals the FSS or a surface scan counted; `None` when not scanned.
    pub bio_signals: Option<i32>,
}

/// A species the body's conditions allow.
pub struct Possible {
    pub species: &'static Species,
    /// It grows only in some places: near earlier finds (unchecked without the system's
    /// position) or somewhere the rules can't tell.
    pub depends_on_location: bool,
    /// How often surface scans found the genus on bodies like this one (0–1), with a single
    /// signal when the body has one; `None` where too few such bodies were scanned.
    pub share: Option<f32>,
    /// Outside the gravity, temperature or pressure any find of it had: a guess from
    /// [`closest_species`], not a fit.
    pub outside_known_range: bool,
}

impl Possible {
    /// The genus' [`Self::share`] in whole percent, for display: "~18 %".
    pub fn percent(&self) -> Option<u32> {
        self.share.map(|s| (s * 100.0).round() as u32)
    }
}

/// Sorts possible species the likeliest first (by [`Possible::share`], unknown last), then by
/// `then`.
pub fn sort_by_likelihood<K: Ord>(possible: &mut [Possible], then: impl Fn(&Possible) -> K) {
    possible.sort_by(|a, b| {
        let share = |p: &Possible| p.share.map_or(-1, |s| (s * 1000.0).round() as i32);
        share(b).cmp(&share(a)).then_with(|| then(a).cmp(&then(b)))
    });
}

/// The species `body` can carry, most often found first.
pub fn possible_species(body: &BodyFacts) -> Vec<Possible> {
    let mut out: Vec<Possible> = data()
        .species
        .iter()
        .filter(|s| s.stars_allow(body))
        .filter_map(|s| {
            let habitat = s.habitats.iter().find(|h| h.holds(body))?;
            let unchecked_place = match (&s.near, body.position) {
                (Some(near), Some(pos)) => {
                    if !near.systems.iter().any(|p| distance(*p, pos) <= near.radius_ly) {
                        return None;
                    }
                    false
                }
                (Some(_), None) => true,
                (None, _) => false,
            };
            let share = if body.bio_signals == Some(1) { habitat.share_one } else { habitat.share };
            Some(Possible { species: s, depends_on_location: unchecked_place || s.location_bound, share, outside_known_range: false })
        })
        .collect();
    out.sort_by(|a, b| b.species.finds.cmp(&a.species.finds).then_with(|| a.species.name.cmp(&b.species.name)));
    out
}

/// For a body with biological signals that no species fits: the species that fit it in
/// everything but gravity, temperature and pressure, one per genus, the nearest to its finds'
/// ranges first. Something grows there, and our finds stop short of such bodies.
pub fn closest_species(body: &BodyFacts) -> Vec<Possible> {
    let mut near: Vec<(f32, &'static Species)> = data()
        .species
        .iter()
        .filter(|s| s.stars_allow(body))
        .filter_map(|s| s.habitats.iter().filter_map(|h| h.distance_past(body)).reduce(f32::min).map(|d| (d, s)))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.finds.cmp(&a.1.finds)));
    let mut out: Vec<Possible> = Vec::new();
    for (_, s) in near {
        if !out.iter().any(|p| p.species.genus == s.genus) {
            out.push(Possible { species: s, depends_on_location: s.location_bound || s.near.is_some(), share: None, outside_known_range: true });
        }
    }
    out
}

impl Species {
    /// Where it was found, most finds first.
    pub fn habitats(&self) -> Vec<&Habitat> {
        let mut out: Vec<&Habitat> = self.habitats.iter().collect();
        out.sort_by_key(|h| std::cmp::Reverse(h.finds));
        out
    }

    /// The colours it grows in, by their codex variants.
    pub fn variants(&self) -> Vec<Variant> {
        let head = self.symbol.trim_end_matches("_Name;");
        data()
            .variants
            .iter()
            .filter_map(|(symbol, colour)| {
                let code = symbol.strip_prefix(head)?.strip_prefix('_')?.strip_suffix("_Name;")?;
                Some(Variant { symbol, colour, code })
            })
            .collect()
    }

    /// The star rules in words: "the star it orbits is never M", "the system's main star is N"…
    pub fn star_needs(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(only) = &self.only_under {
            let star = if only.star == "main" { "the system's main star" } else { "the star it orbits" };
            out.push(format!("{star} is one of: {}", stars_in_words(&only.classes)));
        }
        if !self.not_under.is_empty() {
            out.push(format!("never found around {}", stars_in_words(&self.not_under)));
        }
        out
    }

    /// How far from earlier finds it was ever found, ly; it doesn't spread further.
    pub fn near_radius_ly(&self) -> Option<f32> {
        self.near.as_ref().map(|n| n.radius_ly)
    }

    /// Found only in some places, which the habitats can't tell apart.
    pub fn location_bound(&self) -> bool {
        self.location_bound
    }

    /// Whether this species belongs to the genus with codex symbol `genus`.
    pub fn in_genus(&self, genus: &str) -> bool {
        self.genus == genus
    }

    /// The genus' name.
    pub fn genus_name(&self) -> &'static str {
        genus_name(&self.genus).unwrap_or("")
    }

    /// The atmospheres it was found in, most finds first ("None" for airless).
    pub fn atmospheres(&self) -> Vec<&str> {
        self.ranked(|h| &h.atmosphere)
    }

    /// The body classes it was found on, most finds first.
    pub fn body_classes(&self) -> Vec<&str> {
        self.ranked(|h| &h.body)
    }

    fn ranked<'a>(&'a self, key: impl Fn(&'a Habitat) -> &'a String) -> Vec<&'a str> {
        let mut counts: Vec<(&str, u32)> = Vec::new();
        for h in &self.habitats {
            match counts.iter_mut().find(|(k, _)| *k == key(h).as_str()) {
                Some((_, n)) => *n += h.finds,
                None => counts.push((key(h), h.finds)),
            }
        }
        counts.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        counts.into_iter().map(|(k, _)| k).collect()
    }

    /// The surface gravity it was found at over all habitats, m/s².
    pub fn gravity_range(&self) -> Option<[f32; 2]> {
        span(self.habitats.iter().filter_map(|h| h.gravity))
    }

    /// The surface temperature it was found at over all habitats, K.
    pub fn temperature_range(&self) -> Option<[f32; 2]> {
        span(self.habitats.iter().filter_map(|h| h.temperature))
    }

    /// What else it needs, in words: volcanism, a sulphur dioxide trace, stars, places.
    pub fn needs(&self) -> Vec<String> {
        let mut out = Vec::new();
        let volcanic: Vec<&Vec<String>> = self.habitats.iter().filter_map(|h| match &h.volcanism {
            Some(Volcanism::OneOf(kinds)) => Some(kinds),
            _ => None,
        }).collect();
        if !volcanic.is_empty() && volcanic.len() == self.habitats.len() {
            let mut kinds: Vec<&str> = volcanic.iter().flat_map(|k| k.iter().map(String::as_str)).collect();
            kinds.sort();
            kinds.dedup();
            out.push(format!("volcanism ({})", kinds.join(", ")));
        } else if self.habitats.iter().all(|h| matches!(h.volcanism, Some(Volcanism::None(_)))) {
            out.push("no volcanism".into());
        }
        if self.habitats.iter().all(|h| h.so2_min.is_some()) {
            out.push("sulphur dioxide in the air".into());
        }
        if let Some(only) = &self.only_under {
            let star = if only.star == "main" { "main star" } else { "star" };
            out.push(format!("{star}: {}", stars_in_words(&only.classes)));
        }
        if !self.not_under.is_empty() {
            out.push(format!("never around {}", stars_in_words(&self.not_under)));
        }
        if let Some(near) = &self.near {
            out.push(format!("within {:.0} ly of earlier finds", near.radius_ly));
        } else if self.location_bound {
            out.push("only in some places".into());
        }
        out
    }

    fn stars_allow(&self, b: &BodyFacts) -> bool {
        let parent = star_class(&b.parent_star);
        if !parent.is_empty() && self.not_under.iter().any(|c| c == parent) {
            return false;
        }
        match &self.only_under {
            Some(only) => {
                let star = if only.star == "main" { &b.main_star } else { &b.parent_star };
                let class = star_class(star);
                class.is_empty() || only.classes.iter().any(|c| c == class)
            }
            None => true,
        }
    }
}

impl Habitat {
    /// `AtmosphereType` it was found in; "None" for airless bodies.
    pub fn atmosphere(&self) -> &str {
        &self.atmosphere
    }

    /// The body class (`PlanetClass`).
    pub fn body(&self) -> &str {
        &self.body
    }

    /// How many finds it was derived from.
    pub fn finds(&self) -> u32 {
        self.finds
    }

    /// m/s².
    pub fn gravity(&self) -> Option<[f32; 2]> {
        self.gravity
    }

    /// K.
    pub fn temperature(&self) -> Option<[f32; 2]> {
        self.temperature
    }

    /// Pa.
    pub fn pressure(&self) -> Option<[f32; 2]> {
        self.pressure
    }

    /// The volcanism it needs in words: "none", "water geysers or carbon dioxide geysers";
    /// `None` when it doesn't matter.
    pub fn volcanism(&self) -> Option<String> {
        match &self.volcanism {
            None => None,
            Some(Volcanism::None(_)) => Some("none".into()),
            Some(Volcanism::OneOf(kinds)) => Some(or_list(kinds)),
        }
    }

    /// Least sulphur dioxide share of the atmosphere it was found with, in percent.
    pub fn so2_min(&self) -> Option<f32> {
        self.so2_min
    }

    /// How far `b` is past this habitat's ranges, in widths of the range summed over gravity,
    /// temperature and pressure, when it fits in everything else.
    fn distance_past(&self, b: &BodyFacts) -> Option<f32> {
        let loose = Habitat { gravity: None, temperature: None, pressure: None, ..self.clone() };
        if !loose.holds(b) {
            return None;
        }
        let past = |range: Option<[f32; 2]>, v: f32| {
            range.map_or(0.0, |[lo, hi]| (lo - v).max(v - hi).max(0.0) / (hi - lo).max(1e-3))
        };
        let pressure = if b.surface_pressure > 0.0 { past(self.pressure, b.surface_pressure) } else { 0.0 };
        Some(past(self.gravity, b.surface_gravity) + past(self.temperature, b.surface_temperature) + pressure)
    }

    fn holds(&self, b: &BodyFacts) -> bool {
        let atmosphere = if b.atmosphere_type.is_empty() { "None" } else { &b.atmosphere_type };
        let within = |range: Option<[f32; 2]>, v: f32| range.is_none_or(|[lo, hi]| v >= lo && v <= hi);
        self.atmosphere == atmosphere
            && self.body == b.planet_class
            && within(self.gravity, b.surface_gravity)
            && within(self.temperature, b.surface_temperature)
            // A pressure the scan doesn't give can't rule anything out.
            && (b.surface_pressure <= 0.0 || within(self.pressure, b.surface_pressure))
            && self.so2_min.is_none_or(|min| b.so2_percent >= min)
            && match &self.volcanism {
                None => true,
                Some(Volcanism::None(_)) => volcanism_kind(&b.volcanism).is_empty(),
                Some(Volcanism::OneOf(kinds)) => {
                    kinds.contains(&volcanism_kind(&b.volcanism))
                }
            }
    }
}

/// A star type as the rules group them: giants with their class (K_OrangeGiant → K), dwarfs,
/// Wolf-Rayets and carbon stars by family (DAB → D, WC → W, CN → C), the rest as they are.
pub fn star_class(star_type: &str) -> &str {
    let mut chars = star_type.chars();
    match (chars.next(), chars.next()) {
        (Some('O' | 'B' | 'A' | 'F' | 'G' | 'K' | 'M'), None | Some('_')) => &star_type[..1],
        (Some('D' | 'W' | 'C'), _) => &star_type[..1],
        _ => star_type,
    }
}

/// "minor water geysers volcanism" → "water geysers"; no volcanism → "".
fn volcanism_kind(volcanism: &str) -> String {
    let v = volcanism.trim().to_lowercase();
    if v.is_empty() || v == "no volcanism" {
        return String::new();
    }
    let v = v.strip_prefix("major ").or_else(|| v.strip_prefix("minor ")).unwrap_or(&v);
    v.strip_suffix(" volcanism").unwrap_or(v).to_string()
}

/// Star classes as the reader knows them: "B or K stars", "neutron stars or black holes".
pub fn stars_in_words(classes: &[String]) -> String {
    let mut lettered: Vec<String> = Vec::new();
    let mut named: Vec<String> = Vec::new();
    for c in classes {
        let name = match c.as_str() {
            "N" => "neutron stars",
            "H" => "black holes",
            "D" => "white dwarfs",
            "W" => "Wolf-Rayet stars",
            "C" => "carbon stars",
            "AeBe" => "Herbig Ae/Be stars",
            "TTS" => "T Tauri stars",
            "SupermassiveBlackHole" => "supermassive black holes",
            other => {
                lettered.push(other.to_string());
                continue;
            }
        };
        named.push(name.to_string());
    }
    if !lettered.is_empty() {
        named.insert(0, format!("{} stars", or_list(&lettered)));
    }
    or_list(&named)
}

/// "A", "A or B", "A, B or C".
fn or_list(items: &[String]) -> String {
    match items.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, head)) => format!("{} or {last}", head.join(", ")),
        None => String::new(),
    }
}

fn span(ranges: impl Iterator<Item = [f32; 2]>) -> Option<[f32; 2]> {
    ranges.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(body: &BodyFacts) -> Vec<&'static str> {
        possible_species(body).iter().map(|p| p.species.name.as_str()).collect()
    }

    #[test]
    fn the_data_loads() {
        assert!(all_species().len() > 100);
        assert!(all_species().iter().all(|s| !s.habitats.is_empty() && !s.name.starts_with('$')));
        assert_eq!(genus_name("$Codex_Ent_Stratum_Genus_Name;"), Some("Stratum"));
    }

    #[test]
    fn a_thin_co2_high_metal_world_can_carry_stratum_tectonicas() {
        let body = BodyFacts {
            planet_class: "High metal content body".into(),
            atmosphere_type: "CarbonDioxide".into(),
            surface_gravity: 2.5,
            surface_temperature: 180.0,
            surface_pressure: 3000.0,
            parent_star: "K".into(),
            main_star: "K".into(),
            ..Default::default()
        };
        let found = names(&body);
        assert!(found.contains(&"Stratum Tectonicas"), "{found:?}");
        // Far too warm for it, and it's off the list.
        let hot = BodyFacts { surface_temperature: 900.0, ..body };
        assert!(!names(&hot).contains(&"Stratum Tectonicas"));
    }

    // Bug report on build 183: Stratum Tectonicas listed first on six thin-atmosphere high
    // metal bodies with one biological signal; mapping found only Bacterium. Four orbit a lone
    // G or A star, under which our scans found Tectonicas on ~2 % of such bodies (not under
    // them any more); on the other two it's possible but rare with one signal, so Bacterium
    // comes first. Values from our database, body 1 from its screenshot (its star unknown).
    #[test]
    fn report_183_tectonicas_bodies() {
        let body = |atm: &str, g: f32, t: f32, pa: f32, so2: f32, star: &str| BodyFacts {
            planet_class: "High metal content body".into(),
            atmosphere_type: atm.into(),
            so2_percent: so2,
            surface_gravity: g,
            surface_temperature: t,
            surface_pressure: pa,
            parent_star: star.into(),
            main_star: star.into(),
            bio_signals: Some(1),
            ..Default::default()
        };
        let bodies = [
            ("Dryuae Aip DY-I d9-0 3", body("SulphurDioxide", 0.56 * 9.80665, 406.0, 0.0, 100.0, ""), true),
            ("Blaesms JN-R d5-0 7", body("Oxygen", 4.295168, 169.59258, 5658.466, 0.5, "G"), false),
            ("Blaesms JN-R d5-0 5", body("Oxygen", 4.406831, 209.41246, 8526.582, 0.5, "G"), false),
            ("Blaesms JN-R d5-0 3", body("CarbonDioxide", 5.16285, 294.61935, 1388.4093, 0.0, "G"), false),
            ("Blaesms ZB-J d10-0 A 7", body("SulphurDioxide", 3.71624, 161.9742, 327.23874, 100.0, "F"), true),
            ("Blaesms YB-J d10-0 4", body("SulphurDioxide", 4.832221, 404.5609, 183.1734, 100.0, "A"), false),
        ];
        for (name, facts, tectonicas) in bodies {
            let mut possible = possible_species(&facts);
            sort_by_likelihood(&mut possible, |p| p.species.name.clone());
            let names: Vec<&str> = possible.iter().map(|p| p.species.name.as_str()).collect();
            let tect = possible.iter().find(|p| p.species.name == "Stratum Tectonicas");
            assert_eq!(tect.is_some(), tectonicas, "{name}: {names:?}");
            // With one signal the likeliest genus is Bacterium, and Tectonicas is said to be rare.
            assert_eq!(possible[0].species.genus_name(), "Bacterium", "{name}: {names:?}");
            if let Some(t) = tect {
                assert!(t.percent().is_some_and(|p| p < 40), "{name}: {:?}", t.share);
            }
        }
    }

    // Second report on build 183: Blaesms BN-H d11-0 A 5 has one biological signal and the
    // panel named no genus. At 5.96 m/s² it is past every thin-oxygen high metal body with a
    // find or genus list in our data (the heaviest: 5.66), so no habitat fits; the nearest
    // ones still name Bacterium, which a body with a signal must show rather than nothing.
    #[test]
    fn report_183_heavy_oxygen_body_still_names_bacterium() {
        let body = BodyFacts {
            planet_class: "High metal content body".into(),
            atmosphere_type: "Oxygen".into(),
            surface_gravity: 5.964085,
            surface_temperature: 220.6705,
            surface_pressure: 5698.3667,
            parent_star: "F".into(),
            main_star: "F".into(),
            bio_signals: Some(1),
            ..Default::default()
        };
        let fits = possible_species(&body);
        let candidates = if fits.is_empty() { closest_species(&body) } else { fits };
        assert!(candidates.iter().any(|p| p.species.name == "Bacterium Volu"), "{:?}", candidates.iter().map(|p| &p.species.name).collect::<Vec<_>>());
        assert_eq!(candidates[0].species.genus_name(), "Bacterium");
        // Just inside the ranges surface scans showed, it fits outright.
        let lighter = BodyFacts { surface_gravity: 5.1, ..body };
        assert!(possible_species(&lighter).iter().any(|p| p.species.name == "Bacterium Volu" && !p.outside_known_range));
    }

    #[test]
    fn electricae_pluma_follows_the_main_star() {
        let body = |main: &str| BodyFacts {
            planet_class: "Icy body".into(),
            atmosphere_type: "Argon".into(),
            surface_gravity: 1.0,
            surface_temperature: 100.0,
            parent_star: "M".into(),
            main_star: main.into(),
            ..Default::default()
        };
        assert!(names(&body("N")).contains(&"Electricae Pluma"));
        assert!(!names(&body("K")).contains(&"Electricae Pluma"));
    }

    #[test]
    fn brain_trees_grow_only_near_earlier_finds() {
        let tree = all_species().iter().find(|s| s.genus == "$Codex_Ent_Brancae_Name;" && s.near.is_some()).expect("a brain tree with a place");
        let near = tree.near.as_ref().unwrap();
        let at = near.systems[0];
        assert!(near.systems.iter().any(|p| distance(*p, at) <= near.radius_ly));
        assert!(!near.systems.iter().any(|p| distance(*p, [at[0] + 50_000.0, at[1], at[2]]) <= near.radius_ly));
    }

    #[test]
    fn codex_variants_find_their_species() {
        assert_eq!(species_of_codex("$Codex_Ent_Stratum_07_K_Name;").map(|s| s.name.as_str()), Some("Stratum Tectonicas"));
        assert_eq!(species_of_codex("$Codex_Ent_Bacterial_04_Antimony_Name;").map(|s| s.name.as_str()), Some("Bacterium Acies"));
        assert!(species_of_codex("$Codex_Ent_SeedABCD_01_Name;").is_some_and(|s| s.genus_name() == "Brain Tree"));
        assert!(species_of_codex("$Codex_Ent_IceGeysers_WaterGeysers_Name;").is_none());
    }

    #[test]
    fn species_describe_their_needs() {
        let fumerola = all_species().iter().find(|s| s.name == "Fumerola Aquatis").unwrap();
        assert!(fumerola.needs().iter().any(|n| n.starts_with("volcanism")), "{:?}", fumerola.needs());
        let pluma = all_species().iter().find(|s| s.name == "Electricae Pluma").unwrap();
        assert!(pluma.needs().iter().any(|n| n.starts_with("main star")), "{:?}", pluma.needs());
        assert_eq!(stars_in_words(&["B".into(), "K".into(), "H".into()]), "B or K stars or black holes");
        assert_eq!(stars_in_words(&["N".into()]), "neutron stars");
        assert!(pluma.atmospheres()[0] == "Argon");
    }

    #[test]
    fn species_know_their_colours() {
        let tectonicas = all_species().iter().find(|s| s.name == "Stratum Tectonicas").unwrap();
        let variants = tectonicas.variants();
        let m = variants.iter().find(|v| v.code == "M").expect("an M variant");
        assert_eq!(m.colour, "Green");
        assert!(m.from_star());
        let acies = all_species().iter().find(|s| s.name == "Bacterium Acies").unwrap();
        assert!(acies.variants().iter().any(|v| !v.from_star() && v.code == "Polonium"));
        assert!(variants.iter().all(|v| v.colour.chars().all(|c| c.is_ascii_alphabetic())));
    }

    #[test]
    fn names_and_colours_are_the_english_games() {
        // Commanders' games upload them in their own language; scripts/exobiology/build.py translates.
        const COLOURS: [&str; 24] = [
            "Amethyst", "Aquamarine", "Blue", "Cobalt", "Cyan", "Emerald", "Gold", "Green", "Grey", "Indigo", "Lime", "Magenta",
            "Maroon", "Mauve", "Mulberry", "Ocher", "Orange", "Peach", "Red", "Sage", "Teal", "Turquoise", "White", "Yellow",
        ];
        for (variant, colour) in &data().variants {
            assert!(COLOURS.contains(&colour.as_str()), "{variant}: {colour}");
        }
        for name in all_species().iter().map(|s| &s.name).chain(data().genera.values()) {
            assert!(name.is_ascii() && name.split(' ').all(|w| w.starts_with(|c: char| c.is_ascii_uppercase())), "{name}");
        }
    }

    #[test]
    fn star_types_group_into_classes() {
        assert_eq!(star_class("K_OrangeGiant"), "K");
        assert_eq!(star_class("DAB"), "D");
        assert_eq!(star_class("AeBe"), "AeBe");
        assert_eq!(star_class("A"), "A");
        assert_eq!(star_class("TTS"), "TTS");
        assert_eq!(star_class("MS"), "MS");
    }

    #[test]
    fn volcanism_reads_as_its_kind() {
        assert_eq!(volcanism_kind("minor water geysers volcanism"), "water geysers");
        assert_eq!(volcanism_kind(""), "");
        assert_eq!(volcanism_kind("rocky magma volcanism"), "rocky magma");
    }
}
