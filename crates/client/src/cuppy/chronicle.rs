//! What the commander has done so far, from every journal: what makes a thing their *first*.
//!
//! [`crate::journal_follow`] replays the whole folder once, oldest first, and then follows the
//! newest journal. The same rules run over both: the pass through the past fills the records
//! and its [`Moment`]s are thrown away ([`JournalLog::set_loaded`]), so nothing achieved before
//! Cuppy was switched on (or before this start of EDCAS) is ever announced. The journals can
//! always rebuild the records, so nothing is saved. What happens after the pass is also counted
//! ([`Chronicle::counts`]), for [`super::memory`].
//!
//! A pass of its own, not [`crate::body_finds`]': Cuppy needs every `Scan`, the most common
//! large event there is, and a shared pass would have every player's client parse them for a
//! companion that is off by default. This one only runs while Cuppy is on.
//!
//! One record per commander: a journal folder often holds several accounts.
//!
//! **The leg** ([`Leg`]) is what happened since EDCAS started or since the last station:
//! the explorer's own work ([`Moment::Find`], [`Moment::SystemDone`] ...) is counted there,
//! and so is how often a piece of commentary was due ([`Chronicle::leg_times`]), so a veteran
//! hears the first ones of every evening, not only of their life.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use edcas_common::names;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::knows::{Experience, Family, Level};
use super::lines::{More, Topic};
use super::lore::{self, Kin, Met, Subject};
use super::play::{self, Around, Did, Play};
use super::special::{Kind, Special};
use super::side::{self, Land, Pledge};
use super::who::{Ground, Side, Trade, Who};
use super::work::{Session, Work};
use super::Readout;
use crate::journal_follow::JournalLog;
use crate::journal_reader::{Discovery, Standing};
use crate::settings::game_graphics::CuppySettings;

/// Something that just happened and Cuppy may remark on.
#[derive(Clone, Debug, PartialEq)]
pub enum Moment {
    /// The first of a kind of star, in words ("neutron star").
    FirstStar(String),
    /// The first of a kind of planet, in words ("water world").
    FirstPlanet(String),
    FirstLanding,
    FirstFootfall,
    FirstDiscovery,
    FirstMapping,
    /// Farther from Sol than ever, past this many light years ([`FAR_MARKS`]).
    FarFromSol(u32),
    /// The longest jump so far, in light years.
    JumpRecord(f32),
    /// A promotion: the new rank's name, and whose navy it is of.
    Rank(String, Option<Side>),
    /// One of the first ranks of a career, which everybody passes within hours: its name.
    FirstRung(String),
    /// Dropped out of supercruise at a star, hot, with nothing there to drop at.
    StarExit,
    NeutronBoost,
    Rebuy,
    ShipBought(String),
    /// Docked after this many jumps.
    LongTrip(u32),
    /// Scanned a planet with something rare about it, for the first time.
    Special(Special),
    /// A planet nobody had found that is worth something, or one with life on it.
    Find(Find),
    /// Every body of a system scanned (`FSSAllBodiesFound`): how many, how many nobody had found.
    /// `new` is `None` when some were scanned on an earlier visit: then nobody knows.
    SystemDone { bodies: u32, new: Option<u32> },
    /// A planet nobody had mapped, mapped: its name, the probes it took, and how that compares.
    Mapped { body: String, probes: u32, more: More },
    /// The third sample of a species: its name.
    Sampled(String),
    /// A new entry in the codex: what of, in English.
    Codex(String),
    /// A planet with several kinds of life is left: its name, and what was done there in words.
    Visited { body: String, done: String },
    // The work of the other trades ([`super::work`]). Sums are credits, and of the whole stop.
    /// What was bought was sold: the profit.
    Sold(i64),
    /// The same, and more than ever before.
    BestSale(i64),
    /// What was mined was sold.
    OreSold(i64),
    /// Tonnes for a construction site.
    Delivered(u32),
    /// An asteroid with a core: of what.
    Motherlode(String),
    /// An asteroid with a lot of one thing: "44 % Painite".
    RichRock(String),
    Cracked,
    BigBounty(i64),
    BigThargoid(i64),
    /// Bounties and bonds paid out.
    Vouchers(i64),
    /// An assassination mission done: its reward.
    Target(i64),
    /// A massacre mission done: its kills.
    Massacre(u32),
    FootMission,
    DataSold(i64),
    SamplesSold(i64),
    /// They do something they hardly do lately.
    NewFor(Trade),
    // At an engineer's workshop ([`super::workshop`]).
    /// A blueprint at its highest grade, and that full: on which module.
    UpgradeFinished(String),
    /// An experimental effect put on a module.
    EffectApplied(String),
    /// An engineer works for the commander now, or gives them the highest grade.
    EngineerUnlocked(String),
    EngineerBest(String),
    // Whose side they are on ([`super::side`]).
    /// Into a system their Power holds, from one it doesn't.
    HomeGround,
    /// Into a system another Power holds, from one none or their own does: its name.
    RivalGround(String),
    /// A stronghold of their Power, never visited before.
    Stronghold,
    /// Their Power is losing this system.
    Slipping,
    /// A new rank with their Power.
    PowerRank(u32),
    /// They pledged to this Power, or went over to it.
    Pledged(String),
    LeftPower,
    /// They met something Cuppy knows of ([`super::lore`]).
    Met(Encounter),
}

/// What Cuppy knows of was met: a system reached, a station docked at, a codex entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Encounter {
    pub subjects: Vec<&'static Subject>,
    /// Never in this system before.
    pub first: bool,
    pub place: Place,
}

impl Encounter {
    pub fn of(met: Met) -> Encounter {
        let place = match met {
            Met::System(_) | Met::Kin(Kin::Leaving) => Place::System,
            Met::Codex(_) | Met::Genus(_) | Met::Kin(Kin::Relic | Kin::Part | Kin::Wreck) => Place::Thing,
            Met::Station(_) | Met::Site(_) | Met::Signal(_) | Met::Ship(_) | Met::Engineer(_) | Met::Kin(Kin::Sentinel) => Place::Spot,
        };
        Encounter { subjects: lore::of(met), first: false, place }
    }

    /// An engineer, or the base where one works.
    pub fn is_of_an_engineer(&self) -> bool {
        self.subjects.iter().any(|s| s.is_of_an_engineer())
    }
}

/// How long what was met is still there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The system: until the next jump.
    System,
    /// A station, a site, a signal, an engineer, a shipyard: until the ship is in supercruise again.
    Spot,
    /// No place but a thing: a star's class, a plant. It gives way to a place.
    Thing,
}

impl Moment {
    /// Of the commander's side: not for one who doesn't want Cuppy to take it.
    pub fn is_of_side(&self) -> bool {
        matches!(self, Moment::HomeGround | Moment::RivalGround(_) | Moment::Stronghold | Moment::Slipping | Moment::PowerRank(_) | Moment::Pledged(_) | Moment::LeftPower)
    }
}

/// A find, and what it is worth: of a burst of scans the one with the most is told of.
#[derive(Clone, Debug, PartialEq)]
pub struct Find {
    /// [`Topic::NewWorld`] or [`Topic::Life`].
    pub topic: Topic,
    /// The body's name without its system's: "A 3 b".
    pub body: String,
    /// "water world", "2 kinds of life".
    pub fact: String,
    pub value: u32,
    /// How far it is, its gravity and heat.
    pub more: More,
}

/// What happened since EDCAS started or since the last station.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leg {
    pub jumps: u32,
    /// Bodies scanned, each once.
    pub bodies: u32,
    /// Of them, the ones nobody had found before.
    pub new: u32,
    /// Planets mapped, whoever was there first.
    pub mapped: u32,
    pub sampled: u32,
}

impl Leg {
    /// The leg in words: "31 jumps, 280 bodies scanned, 190 of them new, 4 planets mapped".
    pub fn in_words(&self) -> String {
        let n = |n: u32, one: &str, many: &str| format!("{} {}", edcas_common::format::group_thousands(i64::from(n)), if n == 1 { one } else { many });
        let mut parts = Vec::new();
        if self.jumps > 0 {
            parts.push(n(self.jumps, "jump", "jumps"));
        }
        if self.bodies > 0 {
            parts.push(n(self.bodies, "body scanned", "bodies scanned"));
            if self.new == self.bodies && self.bodies > 1 {
                parts.push("all of them new".to_string());
            } else if self.new > 0 {
                parts.push(format!("{} of them new", edcas_common::format::group_thousands(i64::from(self.new))));
            }
        }
        if self.mapped > 0 {
            parts.push(n(self.mapped, "planet mapped", "planets mapped"));
        }
        if self.sampled > 0 {
            parts.push(n(self.sampled, "species sampled", "species sampled"));
        }
        parts.join(", ")
    }
}

/// The system of the last scan: its bodies scanned, and which of them nobody had found or mapped.
#[derive(Clone, Default)]
struct Here {
    address: i64,
    name: String,
    scanned: HashSet<i64>,
    new: HashSet<i64>,
    unmapped: HashSet<i64>,
    /// The bodies nobody had mapped before the commander did.
    first_maps: HashSet<i64>,
    /// The bodies with [`LIFE_FIND`] kinds of life or more: name and kinds.
    life: HashMap<i64, (String, u32)>,
    /// What was done on them, and on which one the commander is at work.
    visits: HashMap<i64, Visit>,
    on: Option<i64>,
}

/// What was done on a planet with life, over all landings there.
#[derive(Clone, Default)]
struct Visit {
    sampled: HashSet<String>,
    codex: u32,
    /// Something came on top since it was last told of, and whether it ever was.
    news: bool,
    told: bool,
}

impl Visit {
    /// "a first map, 4 of 5 kinds of life sampled, 2 new codex entries".
    fn in_words(&self, kinds: u32, first_map: bool) -> String {
        let mut parts = Vec::new();
        if first_map {
            parts.push("a first map".to_string());
        }
        match self.sampled.len() as u32 {
            0 => {}
            2 if kinds == 2 => parts.push("both kinds of life sampled".to_string()),
            n if n == kinds => parts.push(format!("all {n} kinds of life sampled")),
            n if n < kinds => parts.push(format!("{n} of {kinds} kinds of life sampled")),
            n => parts.push(format!("{n} species sampled")),
        }
        match self.codex {
            0 => {}
            1 => parts.push("one new codex entry".to_string()),
            n => parts.push(format!("{n} new codex entries")),
        }
        parts.join(", ")
    }
}

/// What a scan measured of a planet, for the lines that name it.
fn measures(scan: &Value) -> More {
    let mut more = More::default();
    if let Some(ls) = scan["DistanceFromArrivalLS"].as_f64().filter(|ls| *ls >= 10.0) {
        more.add("{far}", format!("{} light seconds", edcas_common::format::group_thousands(ls.round() as i64)));
    }
    if let Some(g) = scan["SurfaceGravity"].as_f64().map(|a| a / 9.80665).filter(|g| *g >= 0.01) {
        more.add("{gravity}", format!("{g:.2} g"));
    }
    if let Some(kelvin) = scan["SurfaceTemperature"].as_f64().filter(|k| *k >= 1.0) {
        more.add("{heat}", format!("{} K", edcas_common::format::group_thousands(kelvin.round() as i64)));
    }
    more
}

/// "4 probes", "one probe".
pub fn probes_in_words(n: u32) -> String {
    if n == 1 { "one probe".to_string() } else { format!("{n} probes") }
}

/// What a find is worth, by the planet's class; terraformable adds a little.
fn world_value(class: &str, terraformable: bool) -> Option<u32> {
    let value = match class {
        "Earthlike body" => 50,
        "Ammonia world" => 40,
        "Water world" => 30,
        _ if terraformable => 20,
        _ => return None,
    };
    Some(value + u32::from(terraformable))
}

/// So many kinds of life on one body are a find; one kind is on most bodies with any.
const LIFE_FIND: u32 = 2;
/// So many are worth more than a terraformable planet: few bodies have them.
const LIFE_RICH: u32 = 4;

/// What life on a body is worth beside [`world_value`].
fn life_value(kinds: u32) -> u32 {
    if kinds >= LIFE_RICH { 22 + kinds.min(7) } else { 10 + kinds }
}

/// The distances from Sol that count as a record when first passed, in light years. Marks,
/// not every jump: on the way out each jump would be a record.
pub const FAR_MARKS: [u32; 11] = [500, 1_000, 2_000, 5_000, 10_000, 20_000, 30_000, 40_000, 50_000, 60_000, 65_000];
/// A jump is a record when it beats the last one that counted by this many light years.
const JUMP_STEP: f32 = 5.0;
/// This many jumps without docking make a long trip.
const LONG_TRIP: u32 = 20;
/// Minutes at a Guardian site that make leaving it worth a word.
const GUARDIAN_STAY: i64 = 15;
/// An exit at a star was too close when the ship was too hot within so many seconds of it.
const SCORCHED: i64 = 30;
/// A drop event this close before an exit (seconds) says what the exit was for.
const PLANNED: i64 = 10;
/// `JetConeBoost`'s value at a neutron star; a white dwarf gives 1.5.
const NEUTRON: f64 = 4.0;
/// Moments kept for the reader, which looks every quarter of a second.
const KEPT: usize = 32;

/// How much happened while Cuppy was looking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counts {
    pub jumps: u64,
    pub landings: u64,
    pub scans: u64,
}

impl Counts {
    /// What came on top of `before`.
    pub fn since(self, before: Counts) -> Counts {
        Counts {
            jumps: self.jumps.saturating_sub(before.jumps),
            landings: self.landings.saturating_sub(before.landings),
            scans: self.scans.saturating_sub(before.scans),
        }
    }

    pub fn add(&mut self, more: Counts) {
        self.jumps += more.jumps;
        self.landings += more.landings;
        self.scans += more.scans;
    }
}

/// One commander's record.
#[derive(Clone, Default)]
struct Record {
    stars: HashSet<String>,
    planets: HashSet<String>,
    landed: bool,
    walked: bool,
    discovered: bool,
    mapped: bool,
    /// The farthest of [`FAR_MARKS`] passed.
    far: u32,
    jump: f32,
    /// The most credits a login showed.
    credits: i64,
    jumps_since_dock: u32,
    /// The most profit made at one stop.
    best_sale: i64,
    pledge: Option<Pledge>,
    /// The special planets scanned: system address and `BodyID`. Only those, not every body:
    /// the whole record is copied for each new snapshot.
    special: HashSet<(i64, i64)>,
    /// How they play.
    play: Play,
    /// What they have seen of the Guardians, of life ...
    experience: Experience,
    /// The systems they were in. Shared: only a jump somewhere new copies it.
    visited: Arc<HashSet<i64>>,
}

#[derive(Clone, Default)]
pub struct Chronicle {
    commander: String,
    records: HashMap<String, Record>,
    /// Where the commander is. An inhabited system's "undiscovered" bodies are only pre-charted.
    around: Around,
    /// The ship's hull, 0 to 1, as the last event told it; `None` when unknown.
    hull: Option<f32>,
    /// Hull damage is the SRV's while the commander drives one.
    in_srv: bool,
    /// The last heat warning, and the last exit at a star with nothing to drop at.
    hot_at: Option<DateTime<Utc>>,
    star_exit: Option<DateTime<Utc>>,
    /// Since when they are at a Guardian site.
    guardian_site: Option<DateTime<Utc>>,
    /// The last drop at something: a signal source, a destination, an interdiction.
    dropped_at: Option<DateTime<Utc>>,
    /// The stars scanned in the last scan's system: its address, and their radii by `BodyID`.
    suns: (i64, HashMap<i64, f64>),
    /// How many bodies were scanned.
    scans: u64,
    moments: VecDeque<(u64, Moment)>,
    /// How many moments there were.
    count: u64,
    /// What happened since the past was read, whoever the commander was.
    live: Counts,
    here: Here,
    leg: Leg,
    /// How often each kind of moment happened on the leg, whatever its fact.
    leg_times: HashMap<std::mem::Discriminant<Moment>, u32>,
    work: Work,
    land: Land,
    /// Since the login the game hasn't said yet whom they are pledged to.
    pledge_open: bool,
    pub loaded: bool,
}

impl Chronicle {
    /// The moments after the first `seen`, oldest first.
    pub fn since(&self, seen: u64) -> impl Iterator<Item = &Moment> {
        self.moments.iter().filter(move |(n, _)| *n > seen).map(|(_, m)| m)
    }

    /// How often a moment of this kind happened, this one included: the work of a trade in this
    /// session, everything else on this leg.
    pub fn times(&self, moment: &Moment) -> u32 {
        self.work.times(moment).or_else(|| self.leg_times.get(&std::mem::discriminant(moment)).copied()).unwrap_or(0)
    }

    /// What was done this session, and which session it is.
    pub fn session(&self) -> (Session, u32) {
        (self.work.session, self.work.number)
    }

    /// Whether they are at a Guardian site.
    pub fn at_guardians(&self) -> bool {
        self.guardian_site.is_some()
    }

    /// What happened since EDCAS started or since the last station.
    pub fn leg(&self) -> Leg {
        self.leg
    }

    /// A new leg begins: at a station, and when the past has been read.
    fn new_leg(&mut self) {
        self.leg = Leg::default();
        self.leg_times.clear();
    }

    /// A body's name as a line says it: without its system's, where that is known.
    fn short(&self, body: &str) -> String {
        super::special::body_name(body, if self.here.name.is_empty() { "\0" } else { &self.here.name })
    }

    /// The commander is at work on a planet with several kinds of life: one summary will tell of it.
    pub fn is_visiting(&self) -> bool {
        self.here.on.is_some()
    }

    /// The commander is at work on this body; `None`: not one a summary is made of.
    fn works_on(&mut self, v: &Value, body: &str) -> Option<&mut Visit> {
        let body = v[body].as_i64().filter(|b| v["SystemAddress"].as_i64() == Some(self.here.address) && self.here.life.contains_key(b))?;
        self.here.on = Some(body);
        Some(self.here.visits.entry(body).or_default())
    }

    /// The planet is left behind: what was done there.
    fn leave(&mut self) {
        let Some(body) = self.here.on.take() else { return };
        let Some((name, kinds)) = self.here.life.get(&body).cloned() else { return };
        let first_map = self.here.first_maps.contains(&body);
        let Some(visit) = self.here.visits.get_mut(&body).filter(|v| v.news) else { return };
        visit.news = false;
        let done = visit.in_words(kinds, first_map && !visit.told);
        visit.told = true;
        if self.loaded {
            self.happened(Moment::Visited { body: self.short(&name), done });
        }
    }

    /// The name of the system the commander is in; empty where it isn't known.
    pub fn system(&self) -> &str {
        &self.here.name
    }

    /// The system the commander is in from here on.
    fn enter(&mut self, address: i64, name: &str) {
        if self.here.address != address {
            self.here = Here { address, ..Here::default() };
        }
        if self.here.name.is_empty() {
            self.here.name = name.to_string();
        }
    }

    /// How many moments there were, for [`Self::since`].
    pub fn count(&self) -> u64 {
        self.count
    }

    /// How many bodies were scanned: a change means the scanning goes on.
    pub fn scans(&self) -> u64 {
        self.scans
    }

    /// What happened since the old journals were read.
    pub fn counts(&self) -> Counts {
        self.live
    }

    pub fn hull(&self) -> Option<f32> {
        self.hull
    }

    /// The most credits `commander` had at a login.
    pub fn credits(&self, commander: &str) -> i64 {
        self.records.get(commander).map_or(0, |r| r.credits)
    }

    fn record(&mut self) -> &mut Record {
        self.records.entry(self.commander.clone()).or_default()
    }

    /// How the commander plays, as of the last event.
    pub fn play(&self) -> Option<&Play> {
        self.records.get(&self.commander).map(|r| &r.play)
    }

    /// Whom Cuppy talks to at `now`, as far as `wishes` let it know.
    pub fn who(&self, now: DateTime<Utc>, wishes: &CuppySettings) -> Who {
        let mut who = Who::default();
        if let Some(p) = self.play().filter(|_| wishes.play) {
            (who.lately, who.years) = p.mine();
            who.now = p.now(now.timestamp());
            who.habits = p.habits();
        }
        if let Some(seen) = self.records.get(&self.commander).filter(|_| wishes.play).map(|r| &r.experience) {
            for family in [Family::Guardians, Family::Thargoids, Family::Exobiology, Family::Mining] {
                seen.level(family).into_iter().for_each(|level| who.knows.set(family, level));
            }
        }
        if let Some(trade) = wishes.trade.filter(|_| wishes.play) {
            (who.lately, who.years) = (Some(trade), Some(trade));
        }
        if let Some((pledge, (power, side))) = self.pledge().filter(|_| wishes.side) {
            (who.power, who.side) = (Some(power), Some(side));
            who.knows.set(Family::Power, if pledge.is_recruit(now) { Level::New } else { Level::Familiar });
            who.power_rank = pledge.rank;
            who.ground = self.land.ground(Some(pledge));
            who.holder = self.land.holder.as_deref().and_then(side::power).map(|(_, side)| side);
        }
        who
    }

    /// The commander's pledge, where it gives a side.
    fn pledge(&self) -> Option<(&Pledge, (&'static str, Side))> {
        let pledge = self.records.get(&self.commander)?.pledge.as_ref()?;
        Some((pledge, side::power(&pledge.power)?))
    }

    /// Tells of the ground they came to with a jump from ground that was `before`; `new`: they never
    /// were in this system.
    fn tread(&mut self, before: Ground, new: bool) {
        let Some((pledge, _)) = self.pledge() else { return };
        let ground = self.land.ground(Some(pledge));
        let moment = match ground {
            Ground::Home if self.land.stronghold && new => Moment::Stronghold,
            Ground::Home if before != Ground::Home => Moment::HomeGround,
            Ground::Rival if before != Ground::Rival => Moment::RivalGround(self.land.holder.clone().unwrap_or_default()),
            _ => return self.slips(ground),
        };
        self.work.count(&moment);
        self.happened(moment);
        self.slips(ground);
    }

    fn slips(&mut self, ground: Ground) {
        if ground == Ground::Home && self.land.slipping && self.work.first_slip(self.here.address) {
            self.work.count(&Moment::Slipping);
            self.happened(Moment::Slipping);
        }
    }

    /// What the journal says of the commander's Power.
    fn powerplay(&mut self, v: &Value, time: Option<DateTime<Utc>>) {
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        let known = self.pledge().is_some();
        let pledged = |power: &str| time.map(|since| Pledge { power: power.to_string(), since, rank: 0 });
        match text("event") {
            // Seconds after a login: until then the last one is taken to hold, but no longer than
            // until they go somewhere.
            "LoadGame" => self.pledge_open = true,
            "FSDJump" | "Docked" | "Undocked" if self.pledge_open => {
                self.pledge_open = false;
                self.record().pledge = None;
            }
            "Powerplay" => {
                self.pledge_open = false;
                self.record().pledge = time.and_then(|t| Pledge::of(v, t));
            }
            "PowerplayMerits" => self.pledge_open = false,
            "PowerplayJoin" | "PowerplayDefect" => {
                self.pledge_open = false;
                let power = if text("event") == "PowerplayJoin" { text("Power") } else { text("ToPower") };
                self.record().pledge = pledged(power);
                if side::power(power).is_some() {
                    self.happened(Moment::Pledged(power.to_string()));
                }
            }
            "PowerplayLeave" => {
                self.record().pledge = None;
                if known {
                    self.happened(Moment::LeftPower);
                }
            }
            "PowerplayRank" if known => {
                let rank = side::rank_of(v);
                if let Some(pledge) = &mut self.record().pledge {
                    pledge.rank = rank;
                }
                let moment = Moment::PowerRank(rank);
                self.work.count(&moment);
                self.happened(moment);
            }
            _ => {}
        }
    }

    /// What Cuppy makes of the commander, for the settings; `told`: what it told them of the galaxy.
    pub fn readout(&self, now: DateTime<Utc>, told: &BTreeSet<String>) -> Readout {
        let play = match self.play() {
            Some(p) if self.loaded => match self.records.get(&self.commander).map(|r| r.experience.in_words()) {
                Some(well) if !well.is_empty() => format!("{}. {well}", p.in_words()),
                _ => p.in_words(),
            },
            _ => "Reading your journals ...".to_string(),
        };
        let side = match self.records.get(&self.commander).and_then(|r| r.pledge.as_ref()) {
            Some(pledge) => pledge.in_words(now),
            None => "Not pledged to a Power: no side".to_string(),
        };
        Readout { play, side, lore: lore::in_words(told) }
    }

    /// Counts the time into the picture of how the commander plays.
    fn played(&mut self, v: &Value, time: i64) {
        let trade = play::trade_of(v, &self.around);
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        let did = match text("event") {
            "HeatWarning" => Some(Did::Heat),
            "HullDamage" if v["PlayerPilot"].as_bool() == Some(true) && v["Fighter"].as_bool() != Some(true) && v["Health"].as_f64().is_some_and(|h| h < 0.5) => Some(Did::LowHull),
            "Resurrect" if text("Option") == "rebuy" => Some(Did::Rebuy),
            "CommitCrime" if is_deliberate(text("CrimeType")) => Some(Did::Crime),
            "MarketSell" if v["BlackMarket"].as_bool() == Some(true) => Some(Did::BlackMarket),
            "ColonisationContribution" => Some(Did::Colony),
            // A squadron's carrier is not their own.
            "CarrierJumpRequest" if text("CarrierType") != "SquadronCarrier" => Some(Did::CarrierJump),
            "EngineerCraft" => Some(Did::Craft),
            _ => None,
        };
        let play = &mut self.record().play;
        play.at(time, trade);
        if let Some(did) = did {
            play.did(did);
        }
        match text("event") {
            "WingJoin" | "WingAdd" => play.wing(true),
            "WingLeave" => play.wing(false),
            _ => {}
        }
        // An explorer maps a ring too: mining is said to begin at the first asteroid.
        let begins = !(trade == Some(Trade::Miner) && text("event") == "SAAScanComplete");
        if let Some(trade) = trade.filter(|t| begins && self.loaded && self.play().is_some_and(|p| p.is_new_ground(*t))) {
            if self.work.first_of(trade) {
                self.happened(Moment::NewFor(trade));
            }
        }
    }

    /// The commander is in this system; returns whether they never were before.
    fn visit(&mut self, address: i64) -> bool {
        let visited = &mut self.record().visited;
        !visited.contains(&address) && Arc::make_mut(visited).insert(address)
    }

    /// Something was met: worth a moment if Cuppy knows of it.
    fn met(&mut self, met: Met, first: bool) {
        if !self.loaded {
            return;
        }
        let met = Encounter { first, ..Encounter::of(met) };
        if !met.subjects.is_empty() {
            self.happened(Moment::Met(met));
        }
    }

    fn happened(&mut self, moment: Moment) {
        *self.leg_times.entry(std::mem::discriminant(&moment)).or_default() += 1;
        self.count += 1;
        self.moments.push_back((self.count, moment));
        if self.moments.len() > KEPT {
            self.moments.pop_front();
        }
    }

    /// [`Self::happened`] when `flag` of the record was not set yet.
    fn first(&mut self, flag: fn(&mut Record) -> &mut bool, moment: Moment) {
        if !std::mem::replace(flag(self.record()), true) {
            self.happened(moment);
        }
    }

    /// Where the commander is now; `told`: passing a mark of distance is worth a word. Returns
    /// whether they never were in this system.
    fn at(&mut self, v: &Value, told: bool) -> bool {
        // Logging in at a Guardian site is staying there.
        if v["event"] != "Location" || v["Docked"] == true {
            self.guardian_site = None;
        }
        let mut first = false;
        self.around.populated = v["Population"].as_i64().unwrap_or(0) > 0;
        if let Some(address) = v["SystemAddress"].as_i64() {
            self.enter(address, v["StarSystem"].as_str().unwrap_or_default());
            let new = self.visit(address);
            first = new;
            let before = std::mem::replace(&mut self.land, Land::of(v)).ground(self.pledge().map(|(p, _)| p));
            if told {
                self.record().play.jumped(new);
                self.tread(before, new);
            }
        }
        let pos: Vec<f64> = v["StarPos"].as_array().map(|p| p.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        if pos.len() != 3 {
            return first;
        }
        let from_sol = pos.iter().map(|c| c * c).sum::<f64>().sqrt();
        let Some(&mark) = FAR_MARKS.iter().rev().find(|m| f64::from(**m) <= from_sol) else { return first };
        let record = self.record();
        if mark > record.far {
            record.far = mark;
            if told {
                self.happened(Moment::FarFromSol(mark));
            }
        }
        first
    }

    fn scan(&mut self, v: &Value) {
        let (system, body) = (v["SystemAddress"].as_i64().unwrap_or(0), v["BodyID"].as_i64().unwrap_or(-1));
        if self.suns.0 != system {
            self.suns = (system, HashMap::new());
        }
        if let (Some(_), Some(radius)) = (v["StarType"].as_str(), v["Radius"].as_f64()) {
            self.suns.1.insert(body, radius);
        }
        // A nav beacon tells of every body at once: seen on paper only.
        if v["ScanType"].as_str() == Some("NavBeaconDetail") {
            return;
        }
        self.enter(system, v["StarSystem"].as_str().unwrap_or_default());
        let new = v["WasDiscovered"].as_bool().is_some_and(|discovered| {
            Discovery { discovered, mapped: v["WasMapped"].as_bool().unwrap_or(false), footfalled: None, reported: false }.standing(self.around.populated) == Standing::First
        });
        let class = v["PlanetClass"].as_str().unwrap_or_default();
        let find = (new && self.loaded)
            .then(|| world_value(class, v["TerraformState"].as_str() == Some("Terraformable")))
            .flatten()
            .filter(|_| !self.here.new.contains(&body))
            .map(|value| {
                let words = planet_words(class);
                let fact = if value % 10 == 1 && !words.starts_with("terraformable") { format!("terraformable {words}") } else { words };
                Find { topic: Topic::NewWorld, body: self.short(v["BodyName"].as_str().unwrap_or_default()), fact, value, more: measures(v) }
            });
        if let Some(kind) = v["StarType"].as_str().map(star_words).filter(|k| !k.is_empty()) {
            if self.record().stars.insert(kind.clone()) {
                self.happened(Moment::FirstStar(kind));
            }
        } else if let Some(kind) = Some(class).map(planet_words).filter(|k| !k.is_empty()) {
            if self.record().planets.insert(kind.clone()) {
                self.happened(Moment::FirstPlanet(kind));
            }
            if let Some(special) = Special::of(v, |star| self.suns.1.get(&star).copied()) {
                if self.record().special.insert((system, body)) {
                    // A find says it better: what it is, and that nobody had it before.
                    let said_by_find = find.is_some() && matches!(special.kind, Kind::EarthLike | Kind::RareClass);
                    if !said_by_find {
                        self.happened(Moment::Special(special));
                    }
                }
            }
            if let Some(find) = find {
                self.happened(Moment::Find(find));
            }
            if v["WasMapped"].as_bool() == Some(false) && !self.around.populated {
                self.here.unmapped.insert(body);
            }
        } else {
            // A belt's cluster.
            return;
        }
        self.scans += 1;
        self.live.scans += u64::from(self.loaded);
        if self.here.scanned.insert(body) {
            self.leg.bodies += 1;
        }
        if new && self.here.new.insert(body) {
            self.leg.new += 1;
        }
        if new {
            self.first(|r| &mut r.discovered, Moment::FirstDiscovery);
        }
    }

    /// Signals found on a body by the system scanner: life on it may be a find.
    fn signals(&mut self, v: &Value) {
        let life: u64 = v["Signals"].as_array().into_iter().flatten().filter(|s| s["Type"].as_str().is_some_and(|t| t.contains("Biological"))).filter_map(|s| s["Count"].as_u64()).sum();
        let life = u32::try_from(life).unwrap_or(u32::MAX);
        let name = v["BodyName"].as_str().unwrap_or_default();
        if let Some(body) = v["BodyID"].as_i64().filter(|_| life >= LIFE_FIND) {
            // The signals of a body may come before the first scan in its system.
            self.enter(v["SystemAddress"].as_i64().unwrap_or(0), "");
            self.here.life.insert(body, (name.to_string(), life));
        }
        if life >= LIFE_FIND && self.loaded {
            let body = self.short(name);
            self.happened(Moment::Find(Find { topic: Topic::Life, body, fact: format!("{life} kinds of life"), value: life_value(life), more: More::default() }));
        }
    }
}

impl JournalLog for Chronicle {
    const NAME: &'static str = "cuppy-chronicle";
    const EVENTS: &'static [&'static [u8]] = &[
        b"\"event\":\"Commander\"",
        b"\"event\":\"LoadGame\"",
        b"\"event\":\"Location\"",
        b"\"event\":\"FSDJump\"",
        b"\"event\":\"CarrierJump\"",
        b"\"event\":\"Scan\"",
        b"\"event\":\"SAAScanComplete\"",
        b"\"event\":\"FSSBodySignals\"",
        b"\"event\":\"FSSAllBodiesFound\"",
        b"\"event\":\"ScanOrganic\"",
        b"\"event\":\"CodexEntry\"",
        b"\"event\":\"Touchdown\"",
        b"\"event\":\"Disembark\"",
        b"\"event\":\"Promotion\"",
        b"\"event\":\"Docked\"",
        b"\"event\":\"SupercruiseExit\"",
        b"\"event\":\"SupercruiseDestinationDrop\"",
        b"\"event\":\"USSDrop\"",
        b"\"event\":\"Interdicted\"",
        b"\"event\":\"HeatWarning\"",
        b"\"event\":\"JetConeBoost\"",
        b"\"event\":\"Resurrect\"",
        b"\"event\":\"ShipyardBuy\"",
        b"\"event\":\"ShipyardSwap\"",
        b"\"event\":\"Loadout\"",
        b"\"event\":\"HullDamage\"",
        b"\"event\":\"Repair\"",
        b"\"event\":\"RepairAll\"",
        b"\"event\":\"RepairDrone\"",
        b"\"event\":\"LaunchSRV\"",
        // The Nomad, a lander; it docks as an SRV does.
        b"\"event\":\"LaunchVessel\"",
        b"\"event\":\"StartJump\"",
        b"\"event\":\"DockSRV\"",
        b"\"event\":\"SRVDestroyed\"",
        // How the commander plays ([`super::play`]). Left out for what they cost: `ShipTargeted`,
        // `Music`, `ReceiveText`, `FSSSignalDiscovered`, half of all lines there are.
        b"\"event\":\"Statistics\"",
        b"\"event\":\"Rank\"",
        b"\"event\":\"Embark\"",
        b"\"event\":\"FSSDiscoveryScan\"",
        b"\"event\":\"MultiSellExplorationData\"",
        b"\"event\":\"SellExplorationData\"",
        b"\"event\":\"SellOrganicData\"",
        b"\"event\":\"MarketBuy\"",
        b"\"event\":\"MarketSell\"",
        b"\"event\":\"CarrierTradeOrder\"",
        b"\"event\":\"ColonisationContribution\"",
        b"\"event\":\"MissionCompleted\"",
        b"\"event\":\"ProspectedAsteroid\"",
        b"\"event\":\"MiningRefined\"",
        b"\"event\":\"AsteroidCracked\"",
        b"\"event\":\"Bounty\"",
        b"\"event\":\"FactionKillBond\"",
        b"\"event\":\"CapShipBond\"",
        b"\"event\":\"BookDropship\"",
        b"\"event\":\"DropshipDeploy\"",
        b"\"event\":\"CollectItems\"",
        b"\"event\":\"CommitCrime\"",
        b"\"event\":\"WingJoin\"",
        b"\"event\":\"WingAdd\"",
        b"\"event\":\"WingLeave\"",
        b"\"event\":\"CarrierJumpRequest\"",
        b"\"event\":\"EngineerCraft\"",
        b"\"event\":\"EngineerProgress\"",
        b"\"event\":\"RedeemVoucher\"",
        // Whose side they are on ([`super::side`]); who holds a system stands in the jump.
        b"\"event\":\"Powerplay\"",
        b"\"event\":\"PowerplayJoin\"",
        b"\"event\":\"PowerplayLeave\"",
        b"\"event\":\"PowerplayDefect\"",
        b"\"event\":\"PowerplayRank\"",
        b"\"event\":\"PowerplayMerits\"",
        // What Cuppy knows of ([`super::lore`]).
        b"\"event\":\"ApproachSettlement\"",
        b"\"event\":\"LeaveBody\"",
        b"\"event\":\"SupercruiseEntry\"",
        b"\"event\":\"CollectCargo\"",
        b"\"event\":\"MaterialCollected\"",
        b"\"event\":\"ModuleBuy\"",
    ];

    fn apply(&mut self, v: &Value) {
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        let yes = |k: &str| v[k].as_bool() == Some(true);
        let time = DateTime::parse_from_rfc3339(text("timestamp")).ok().map(|t| t.with_timezone(&Utc));
        let within = |then: Option<DateTime<Utc>>, seconds: i64| then.zip(time).is_some_and(|(a, b)| (0..=seconds).contains(&(b - a).num_seconds()));
        let login = match text("event") {
            "Commander" => text("Name"),
            "LoadGame" => text("Commander"),
            _ => "",
        };
        if !login.is_empty() && login != self.commander {
            self.guardian_site = None;
            self.work.new_session();
        }
        if let Some(time) = time {
            // The first event of a login: the others follow within seconds.
            if !login.is_empty() && self.work.is_back(time) {
                self.work.new_session();
            }
            self.work.seen(time);
            // What the game writes at every login is no playing yet.
            if !matches!(text("event"), "Commander" | "LoadGame" | "Statistics" | "Rank" | "Location" | "Loadout" | "EngineerProgress") {
                self.played(v, time.timestamp());
            }
        }
        self.powerplay(v, time);
        self.record().experience.apply(v);
        let best = &mut self.records.entry(self.commander.clone()).or_default().best_sale;
        if let Some(moment) = self.work.apply(v, &self.around, best).filter(|_| self.loaded) {
            self.happened(moment);
        }
        match text("event") {
            "Commander" => self.commander = text("Name").to_string(),
            "Statistics" => self.record().play.statistics(v),
            "Rank" => self.record().play.rank(v),
            "MiningRefined" => {
                let what = names::commodity_key(text("Type"));
                if !self.around.mined.contains(&what) {
                    self.around.mined.push(what);
                }
            }
            "LoadGame" => {
                self.commander = text("Commander").to_string();
                self.around.on_foot = false;
                self.around.mined.clear();
                self.record().play.new_session();
                let credits = v["Credits"].as_i64().unwrap_or(0);
                let record = self.record();
                record.credits = record.credits.max(credits);
                self.in_srv = false;
                self.hull = None;
            }
            "Location" | "CarrierJump" => {
                if text("event") == "Location" {
                    self.around.on_foot = yes("OnFoot");
                    self.in_srv = yes("InSRV");
                }
                let first = self.at(v, false);
                // Where they log in they have been before.
                if let Some(address) = v["SystemAddress"].as_i64().filter(|_| text("event") == "CarrierJump") {
                    self.met(Met::System(address), first);
                }
            }
            "FSDJump" => {
                // In a taxi someone else flies.
                let own = !yes("Taxi");
                let first = self.at(v, own);
                if own {
                    if let Some(address) = v["SystemAddress"].as_i64() {
                        self.met(Met::System(address), first);
                    }
                    self.live.jumps += u64::from(self.loaded);
                    self.leg.jumps += 1;
                    let jump = v["JumpDist"].as_f64().unwrap_or(0.0) as f32;
                    let record = self.record();
                    record.jumps_since_dock += 1;
                    // The very first jump is no record: there is nothing it beats.
                    if record.jump == 0.0 {
                        record.jump = jump;
                    } else if jump >= record.jump + JUMP_STEP {
                        record.jump = jump;
                        self.happened(Moment::JumpRecord(jump));
                    }
                }
            }
            "Scan" => self.scan(v),
            "SAAScanComplete" => {
                // The words of it are a planet's; a ring is mapped for its hotspots.
                if !play::is_ring(text("BodyName")) {
                    self.leg.mapped += 1;
                    self.first(|r| &mut r.mapped, Moment::FirstMapping);
                }
                let (system, body) = (v["SystemAddress"].as_i64().unwrap_or(0), v["BodyID"].as_i64().unwrap_or(-1));
                if system == self.here.address && self.here.unmapped.remove(&body) {
                    self.here.first_maps.insert(body);
                    let probes = u32::try_from(v["ProbesUsed"].as_u64().unwrap_or(0)).unwrap_or(0);
                    let name = self.short(text("BodyName"));
                    if self.loaded && probes > 0 {
                        let target = u32::try_from(v["EfficiencyTarget"].as_u64().unwrap_or(0)).unwrap_or(0);
                        let mut more = More::default();
                        // Only a target that was met: nobody asked for a grade.
                        if probes <= target {
                            more.add("{target}", target.to_string());
                        }
                        if probes < target {
                            more.add("{spare}", (target - probes).to_string());
                        }
                        if self.leg.mapped > 1 {
                            more.add("{maps}", self.leg.mapped.to_string());
                        }
                        self.happened(Moment::Mapped { body: name, probes, more });
                    }
                }
            }
            "FSSBodySignals" => self.signals(v),
            "FSSAllBodiesFound" => {
                let system = v["SystemAddress"].as_i64().unwrap_or(0);
                let bodies = u32::try_from(v["Count"].as_u64().unwrap_or(0)).unwrap_or(0);
                let seen_all = system == self.here.address && self.here.scanned.len() >= bodies as usize;
                let new = seen_all.then(|| u32::try_from(self.here.new.len()).unwrap_or(0).min(bodies));
                if self.loaded && bodies > 0 {
                    self.happened(Moment::SystemDone { bodies, new });
                }
            }
            "ScanOrganic" if text("ScanType") == "Log" => {
                self.works_on(v, "Body");
                self.met(Met::Genus(text("Genus")), false);
            }
            "ScanOrganic" if text("ScanType") == "Analyse" => {
                self.leg.sampled += 1;
                let species = edcas_common::exobiology::species_of_codex(text("Species")).map_or_else(|| text("Species_Localised").to_string(), |s| s.name.clone());
                if let Some(visit) = self.works_on(v, "Body").filter(|_| !species.is_empty()) {
                    visit.news |= visit.sampled.insert(species.clone());
                }
                if self.loaded && !species.is_empty() {
                    self.happened(Moment::Sampled(species));
                }
            }
            // The entry's own name comes in the game's language: by its symbol it is English.
            "CodexEntry" if self.loaded => {
                let symbol = text("Name");
                let species = edcas_common::exobiology::species_of_codex(symbol);
                let name = species.map(|s| s.name.as_str()).or_else(|| lore::codex_name(symbol));
                if let Some(name) = name.filter(|_| yes("IsNewEntry")) {
                    // (From space a planet or a star is an entry too: that is no visit.)
                    if let Some(visit) = v["Latitude"].is_number().then(|| self.works_on(v, "BodyID")).flatten() {
                        visit.codex += 1;
                        visit.news = true;
                    }
                    self.happened(Moment::Codex(name.to_string()));
                }
                self.met(species.map_or(Met::Codex(symbol), |s| Met::Genus(&s.genus)), false);
            }
            "ApproachSettlement" => {
                let guardian = text("Name").starts_with("$Ancient");
                self.guardian_site = self.guardian_site.or(time).filter(|_| guardian);
                self.met(Met::Site(text("Name")), false);
            }
            "SupercruiseEntry" | "LeaveBody" => {
                if self.guardian_site.take().zip(time).is_some_and(|(since, now)| (now - since).num_minutes() >= GUARDIAN_STAY) {
                    self.met(Met::Kin(Kin::Leaving), false);
                }
            }
            // `AncientRelicTG` is of the Thargoids.
            "CollectCargo" if text("Type").to_lowercase().starts_with("ancient") && !text("Type").to_lowercase().ends_with("tg") => self.met(Met::Kin(Kin::Relic), false),
            "MaterialCollected" if text("Name").starts_with("guardian_sentinel_") => self.met(Met::Kin(Kin::Wreck), false),
            "ModuleBuy" if text("BuyItem").contains("guardian") => self.met(Met::Kin(Kin::Part), false),
            "Touchdown" if v["PlayerControlled"].as_bool() != Some(false) && v["OnPlanet"].as_bool() != Some(false) && !yes("Taxi") => {
                self.live.landings += u64::from(self.loaded);
                self.first(|r| &mut r.landed, Moment::FirstLanding);
            }
            // Into supercruise or away: the system is still the old one.
            "StartJump" if !yes("Taxi") => self.leave(),
            "Embark" => {
                self.around.on_foot = false;
                self.in_srv = yes("SRV");
            }
            "Disembark" => {
                self.around.on_foot = true;
                if yes("OnPlanet") {
                    self.first(|r| &mut r.walked, Moment::FirstFootfall);
                }
            }
            "Promotion" => {
                for (field, level) in v.as_object().into_iter().flatten() {
                    if let Some(rank) = level.as_u64().and_then(|n| crate::views::pilot::rank_name_of(field, n)) {
                        let navy = match field.as_str() {
                            "Empire" => Some(Side::Empire),
                            "Federation" => Some(Side::Federation),
                            _ => None,
                        };
                        // "Mostly Harmless"; in a navy "Recruit" and "Cadet", "Outsider" and "Serf".
                        let first = level.as_u64().is_some_and(|n| n <= if navy.is_some() { 2 } else { 1 });
                        self.happened(if first { Moment::FirstRung(rank.to_string()) } else { Moment::Rank(rank.to_string(), navy) });
                    }
                }
            }
            "Docked" => {
                self.new_leg();
                let jumps = std::mem::take(&mut self.record().jumps_since_dock);
                if jumps >= LONG_TRIP && !yes("Taxi") {
                    self.happened(Moment::LongTrip(jumps));
                }
                if let Some(id) = v["MarketID"].as_i64() {
                    self.met(Met::Station(id), false);
                }
            }
            "SupercruiseDestinationDrop" | "USSDrop" | "Interdicted" => {
                self.dropped_at = time;
                self.met(Met::Signal(if text("event") == "USSDrop" { text("USSType") } else { text("Type") }), false);
            }
            // "Star" alone says little: it is the nearest body of any drop in open space. One
            // commander's journals have 1,900 of them, 119 within a minute of the arrival with
            // no signal source, destination or interdiction: nav beacons, carriers, the end of
            // an evening. Only the heat tells the star itself.
            "SupercruiseExit" if text("BodyType") == "Star" && !yes("Taxi") && !within(self.dropped_at, PLANNED) => {
                if within(self.hot_at, SCORCHED) {
                    self.happened(Moment::StarExit);
                } else {
                    self.star_exit = time;
                }
            }
            "HeatWarning" => {
                self.hot_at = time;
                if within(self.star_exit.take(), SCORCHED) {
                    self.happened(Moment::StarExit);
                }
            }
            "JetConeBoost" if v["BoostValue"].as_f64().unwrap_or(0.0) >= NEUTRON => self.happened(Moment::NeutronBoost),
            "Resurrect" => {
                self.hull = None;
                self.here.on = None;
                if text("Option") == "rebuy" {
                    self.happened(Moment::Rebuy);
                }
            }
            "ShipyardBuy" => {
                self.hull = None;
                self.happened(Moment::ShipBought(names::ship(text("ShipType"))));
                self.met(Met::Ship(text("ShipType")), false);
            }
            "EngineerCraft" => self.met(Met::Engineer(v["EngineerID"].as_i64().unwrap_or(0)), false),
            "ShipyardSwap" => self.hull = None,
            "Loadout" => self.hull = v["HullHealth"].as_f64().map(|h| h as f32),
            "HullDamage" if yes("PlayerPilot") && !yes("Fighter") && !self.in_srv => self.hull = v["Health"].as_f64().map(|h| h as f32),
            "RepairAll" => self.hull = Some(1.0),
            "Repair" => {
                let is_hull = |i: &Value| i.as_str().is_some_and(|i| i.eq_ignore_ascii_case("hull") || i.eq_ignore_ascii_case("all"));
                if is_hull(&v["Item"]) || v["Items"].as_array().is_some_and(|i| i.iter().any(is_hull)) {
                    self.hull = Some(1.0);
                }
            }
            // How whole it is after a limpet isn't told; the next damage tells.
            "RepairDrone" => self.hull = None,
            "LaunchSRV" | "LaunchVessel" => self.in_srv = true,
            "DockSRV" | "SRVDestroyed" => self.in_srv = false,
            _ => {}
        }
    }

    /// The past is known from here on, and none of it is news.
    fn set_loaded(&mut self) {
        self.moments.clear();
        self.new_leg();
        self.work.new_session();
        self.loaded = true;
    }

    fn summary(&self) -> String {
        format!("the milestones of {} commanders ({} of them past)", self.records.len(), self.count)
    }
}

/// A crime nobody commits by accident: no parking, no speeding, no stray shot.
fn is_deliberate(crime: &str) -> bool {
    matches!(
        crime,
        "murder" | "assault" | "piracy" | "interdiction" | "onFoot_murder" | "onFoot_propertyTheft" | "onFoot_identityTheft" | "onFoot_dataTransfer" | "onFoot_eBreachUse" | "onFoot_overchargeIntent" | "onFoot_arcCutterUse"
    )
}

/// A star's kind in words, as a line names it: "class K star", "white dwarf", "red giant".
/// The families count as one kind: a DA and a DB are both white dwarfs.
fn star_words(code: &str) -> String {
    let code = code.trim();
    if code.contains('_') {
        // "Red giant (M)".
        return names::star_type(code).split(" (").next().unwrap_or_default().to_lowercase();
    }
    match edcas_common::exobiology::star_class(code) {
        "" => String::new(),
        c @ ("O" | "B" | "A" | "F" | "G" | "K" | "M") => format!("class {c} star"),
        c @ ("L" | "T" | "Y") => format!("class {c} brown dwarf"),
        "N" => "neutron star".to_string(),
        "H" => "black hole".to_string(),
        "SupermassiveBlackHole" => "supermassive black hole".to_string(),
        "D" => "white dwarf".to_string(),
        "W" => "Wolf-Rayet star".to_string(),
        "C" => "carbon star".to_string(),
        other => names::star_type(other),
    }
}

/// A planet's kind in words: "icy body", "class I gas giant", "Earth-like world".
pub(super) fn planet_words(class: &str) -> String {
    match class.trim() {
        "Earthlike body" => "Earth-like world".to_string(),
        c => c.strip_prefix("Sudarsky ").map_or_else(|| c.to_lowercase(), str::to_string),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use super::super::who::Habit;
    use crate::journal_follow::feed;

    /// A journal line of `event` with more fields, `second` seconds after noon.
    pub fn ev(second: u32, event: &str, fields: &str) -> String {
        let comma = if fields.is_empty() { "" } else { ", " };
        format!("{{ \"timestamp\":\"2026-12-20T12:{:02}:{:02}Z\", \"event\":\"{event}\"{comma}{fields} }}\n", second / 60, second % 60)
    }

    /// A chronicle that has read `past` and then saw `live`.
    pub fn after(past: &[String], live: &[String]) -> Chronicle {
        let mut c = Chronicle::default();
        feed(&mut c, past.concat().as_bytes());
        c.set_loaded();
        feed(&mut c, live.concat().as_bytes());
        c
    }

    fn told(past: &[String], live: &[String]) -> Vec<Moment> {
        after(past, live).since(0).cloned().collect()
    }

    #[test]
    fn what_cuppy_knows_of_is_met_in_every_way_the_journal_tells_it() {
        let met = |past: &[String], live: String| {
            after(past, &[live]).since(0).find_map(|m| if let Moment::Met(e) = m { Some((e.subjects[0].name, e.first, e.place)) } else { None })
        };
        let sol = |event: &str, more: &str| ev(0, event, &format!(r#""SystemAddress":10477373803, "StarSystem":"Sol", "StarPos":[0.0,0.0,0.0]{more}"#));
        assert_eq!(met(&[], sol("FSDJump", "")), Some(("Sol", true, Place::System)));
        assert_eq!(met(&[], sol("CarrierJump", "")), Some(("Sol", true, Place::System)));
        assert_eq!(met(&[sol("Location", "")], sol("FSDJump", "")), Some(("Sol", false, Place::System)), "they have been here");
        assert_eq!(met(&[], sol("FSDJump", r#", "Taxi":true"#)), None, "someone else flies");
        assert_eq!(met(&[], sol("Location", "")), None, "logging in is no arrival");
        for (event, fields, name, place) in [
            ("Docked", r#""StationName":"Hutton Orbital", "MarketID":3228728832"#, "Hutton Orbital", Place::Spot),
            ("ApproachSettlement", r#""Name":"$Ancient:#index=2;", "Name_Localised":"Antike Ruinen (2)""#, "Cuppy at the ruins", Place::Spot),
            ("USSDrop", r#""USSType":"$USS_Type_NonHuman;", "USSThreat":5"#, "The first Thargoids", Place::Spot),
            ("SupercruiseDestinationDrop", r#""Type":"Titan Taranis", "Threat":9"#, "Titan Taranis", Place::Spot),
            ("ShipyardBuy", r#""ShipType":"empire_courier", "ShipPrice":1"#, "Gutamaya", Place::Spot),
            ("EngineerCraft", r#""Engineer":"Felicity", "EngineerID":300160"#, "Elvira Martuuk", Place::Spot),
            ("CodexEntry", r#""Name":"$Codex_Ent_Neutron_Stars_Name;", "IsNewEntry":false"#, "Neutron stars", Place::Thing),
            ("CodexEntry", r#""Name":"$Codex_Ent_Bacterial_01_L_Name;", "IsNewEntry":true"#, "The first plants", Place::Thing),
            ("CollectCargo", r#""Type":"ancienturn", "Type_Localised":"Guardian-Urne", "Stolen":false"#, "Cuppy and the relics", Place::Thing),
            ("MaterialCollected", r#""Category":"Manufactured", "Name":"guardian_sentinel_wreckagecomponents", "Count":3"#, "Cuppy and the wreck", Place::Thing),
            ("ModuleBuy", r#""Slot":"Slot02_Size5", "BuyItem":"$int_guardianfsdbooster_size5_name;", "BuyPrice":1"#, "Cuppy and the new part", Place::Thing),
            ("ScanOrganic", r#""ScanType":"Log", "Genus":"$Codex_Ent_Tussocks_Genus_Name;", "Species":"$Codex_Ent_Tussocks_09_Name;""#, "The first plants", Place::Thing),
        ] {
            assert_eq!(met(&[], ev(0, event, fields)), Some((name, false, place)), "{event}");
            assert_eq!(after(&[ev(0, event, fields)], &[]).since(0).count(), 0, "nothing of the past");
        }
        for (event, fields) in [
            ("Docked", r#""StationName":"K7Q-B1L", "MarketID":3700000000"#),
            ("CollectCargo", r#""Type":"AncientRelicTG", "Stolen":false"#),
            ("CollectCargo", r#""Type":"gold", "Stolen":false"#),
            ("MaterialCollected", r#""Category":"Raw", "Name":"iron", "Count":3"#),
            ("ModuleBuy", r#""Slot":"Slot02_Size5", "BuyItem":"$int_shieldgenerator_size5_class3_name;""#),
        ] {
            assert_eq!(met(&[], ev(0, event, fields)), None, "{event} {fields}");
        }
    }

    #[test]
    fn a_guardian_site_is_left_in_supercruise_and_a_long_stay_gets_a_goodbye() {
        let near = |s| ev(s, "ApproachSettlement", r#""Name":"$Ancient_Small_001:#index=1;""#);
        let at = |past: &[String]| after(past, &[]).at_guardians();
        assert!(at(&[near(0)]));
        let undocked = ev(9, "Location", r#""Docked":false, "SystemAddress":1, "StarSystem":"X""#);
        assert!(at(&[near(0), undocked]), "logged out and in again there");
        for (event, fields) in [("SupercruiseEntry", ""), ("LeaveBody", ""), ("Location", r#""Docked":true"#), ("ApproachSettlement", r#""Name":"Smith's Rest""#), ("FSDJump", r#""StarSystem":"Y""#)] {
            assert!(!at(&[near(0), ev(9, event, fields)]), "{event}");
        }
        let goodbye = |stay: u32| after(&[near(0)], &[near(60), ev(stay, "SupercruiseEntry", ""), ev(stay + 9, "LeaveBody", "")]).since(0).filter(|m| matches!(m, Moment::Met(e) if e.place == Place::System)).count();
        assert_eq!([goodbye(14 * 60), goodbye(15 * 60)], [0, 1], "from the first approach on, and only once");
    }

    const STAR: &str = r#""ScanType":"AutoScan", "BodyName":"X", "DistanceFromArrivalLS":0.0, "StarType":"N", "WasDiscovered":true, "WasMapped":false"#;
    const LAND: &str = r#""PlayerControlled":true, "OnStation":false, "OnPlanet":true"#;

    #[test]
    fn a_first_is_told_once_and_never_when_the_history_has_it() {
        let firsts = [
            (ev(0, "Scan", STAR), Moment::FirstStar("neutron star".into())),
            (ev(0, "Scan", r#""PlanetClass":"Water world", "WasDiscovered":true"#), Moment::FirstPlanet("water world".into())),
            (ev(0, "Touchdown", LAND), Moment::FirstLanding),
            (ev(0, "Disembark", r#""OnStation":false, "OnPlanet":true"#), Moment::FirstFootfall),
            (ev(0, "SAAScanComplete", r#""BodyName":"X 1""#), Moment::FirstMapping),
        ];
        for (line, moment) in firsts {
            assert_eq!(told(&[], &[line.clone(), line.clone()]), [moment], "told once");
            assert_eq!(told(&[line.clone()], &[line]), [], "a veteran hears nothing");
        }
    }

    #[test]
    fn a_mapped_ring_is_not_the_first_planet_mapped() {
        let map = |name: &str| ev(0, "SAAScanComplete", &format!(r#""BodyName":"{name}""#));
        assert_eq!(told(&[], &[map("X 1 A Ring")]), []);
        assert_eq!(told(&[map("X 1 A Ring")], &[map("X 1 B Ring"), map("X 1")]), [Moment::FirstMapping], "the rings before it don't take it away");
    }

    #[test]
    fn the_kinds_of_stars_and_planets_are_families() {
        let star = |t: &str| ev(0, "Scan", &STAR.replace("\"N\"", &format!("\"{t}\"")));
        assert_eq!(told(&[star("DA")], &[star("DB"), star("M_RedGiant"), star("M")]), [Moment::FirstStar("red giant".into()), Moment::FirstStar("class M star".into())]);
        assert_eq!(planet_words("Sudarsky class I gas giant"), "class I gas giant");
        assert_eq!(planet_words("Earthlike body"), "Earth-like world");
        assert_eq!(star_words("TTS"), "T Tauri star");
        let beacon = star("H").replace("AutoScan", "NavBeaconDetail");
        assert_eq!(told(&[], &[beacon]), [], "a nav beacon's list is no visit");
    }

    #[test]
    fn a_discovery_is_one_only_where_nobody_lives() {
        let found = ev(0, "Scan", &STAR.replace("\"WasDiscovered\":true", "\"WasDiscovered\":false"));
        let past = [ev(0, "Scan", STAR)];
        assert_eq!(told(&past, &[found.clone(), found.clone()]), [Moment::FirstDiscovery]);
        assert_eq!(told(&past, &[ev(0, "Location", r#""Population":5000"#), found]), [], "pre-charted");
    }

    #[test]
    fn landings_by_taxi_or_by_the_recalled_ship_are_not_the_commanders() {
        let recalled = ev(0, "Touchdown", &LAND.replace("\"PlayerControlled\":true", "\"PlayerControlled\":false"));
        let taxi = ev(0, "Touchdown", &format!("{LAND}, \"Taxi\":true"));
        let station = ev(0, "Disembark", r#""OnStation":true, "OnPlanet":false"#);
        assert_eq!(told(&[], &[recalled, taxi, station]), []);
    }

    #[test]
    fn a_special_planet_is_told_once_ever_and_only_from_a_scan_of_ones_own() {
        use super::super::special::{tests::scan, Kind};
        let heavy = |id: &str| ev(0, "Scan", &scan(&[("Landable", "true"), ("SurfaceGravity", "46.0"), ("BodyID", id)]));
        let kinds = |past: &[String], live: &[String]| told(past, live).into_iter().filter_map(|m| if let Moment::Special(s) = m { Some((s.kind, s.body)) } else { None }).collect::<Vec<_>>();
        let one = (Kind::HeavyLanding, "planet 3".to_string());
        assert_eq!(kinds(&[], &[heavy("7"), heavy("7")]), [one.clone()], "scanned twice");
        assert_eq!(kinds(&[heavy("7")], &[heavy("7")]), [], "scanned in an earlier journal");
        assert_eq!(kinds(&[heavy("7")], &[heavy("8")]), [one.clone()], "another body");
        let beacon = heavy("7").replace("Detailed", "NavBeaconDetail");
        assert_eq!(kinds(&[], &[beacon.clone()]), [], "a nav beacon's list");
        assert_eq!(kinds(&[beacon], &[heavy("7")]), [one], "and its list doesn't use it up");
        // The star's size comes from the star's own scan, and only for its own system.
        let star = |system: &str| ev(0, "Scan", &format!("{STAR}, \"BodyID\":1, \"SystemAddress\":{system}, \"Radius\":695700000.0"));
        let near = ev(1, "Scan", &scan(&[("SemiMajorAxis", "2000000000.0")]));
        assert_eq!(kinds(&[], &[star("42"), near.clone()]), [(Kind::CloseToStar, "planet 3".to_string())]);
        assert_eq!(kinds(&[], &[star("43"), near]), []);
    }

    pub fn jump(second: u32, x: f64, dist: f64) -> String {
        ev(second, "FSDJump", &format!("\"StarPos\":[{x:.1},0.0,0.0], \"Population\":0, \"JumpDist\":{dist:.2}"))
    }

    #[test]
    fn distance_from_sol_is_told_at_marks_beyond_the_record() {
        assert_eq!(told(&[jump(0, 900.0, 20.0)], &[jump(1, 950.0, 20.0), jump(2, 990.0, 20.0), jump(3, 1010.0, 20.0), jump(4, 1030.0, 20.0)]), [Moment::FarFromSol(1_000)]);
        // Where the commander starts is no achievement.
        let start = ev(0, "Location", r#""StarPos":[700.0,0.0,0.0], "Population":0"#);
        assert_eq!(told(&[], &[start, jump(1, 710.0, 20.0)]), []);
    }

    #[test]
    fn a_jump_record_beats_the_last_by_a_step() {
        assert_eq!(told(&[], &[jump(0, 1.0, 20.0)]), [], "the first jump beats nothing");
        assert_eq!(told(&[jump(0, 1.0, 20.0)], &[jump(1, 2.0, 24.0), jump(2, 3.0, 26.0), jump(3, 4.0, 30.0)]), [Moment::JumpRecord(26.0)]);
    }

    #[test]
    fn a_promotion_names_the_rank() {
        assert_eq!(told(&[], &[ev(0, "Promotion", "\"Explore\":3")]), [Moment::Rank("Surveyor".into(), None)]);
        // The first steps, which nobody is praised for.
        let promoted = |field: &str, rank: u32| told(&[], &[ev(0, "Promotion", &format!("\"{field}\":{rank}"))]).remove(0);
        assert_eq!(promoted("Combat", 1), Moment::FirstRung("Mostly Harmless".into()));
        assert_eq!(promoted("Combat", 2), Moment::Rank("Novice".into(), None));
        assert_eq!(promoted("Empire", 2), Moment::FirstRung("Serf".into()));
        assert_eq!(promoted("Federation", 3), Moment::Rank("Midshipman".into(), Some(Side::Federation)));
    }

    #[test]
    fn only_a_hot_drop_at_a_star_is_a_close_exit() {
        let exit = |s| ev(s, "SupercruiseExit", r#""Body":"X A", "BodyType":"Star""#);
        let hot = |s| ev(s, "HeatWarning", "");
        assert_eq!(told(&[], &[jump(0, 1.0, 9.0), exit(30)]), [], "a cool drop: a nav beacon, open space");
        assert_eq!(told(&[], &[hot(20), exit(30), hot(35)]), [Moment::StarExit], "hot before");
        assert_eq!(told(&[], &[exit(30), hot(35), hot(40)]), [Moment::StarExit], "hot after, told once");
        assert_eq!(told(&[], &[exit(30), hot(90)]), [], "hot for another reason");
        for why in ["SupercruiseDestinationDrop", "USSDrop", "Interdicted"] {
            assert_eq!(told(&[], &[hot(20), ev(29, why, ""), exit(30), hot(31)]), [], "{why}");
        }
    }

    #[test]
    fn the_commentary_moments() {
        assert_eq!(told(&[], &[ev(0, "JetConeBoost", "\"BoostValue\":4.0"), ev(1, "JetConeBoost", "\"BoostValue\":1.5")]), [Moment::NeutronBoost]);
        assert_eq!(told(&[], &[ev(0, "Resurrect", r#""Option":"rebuy""#), ev(1, "Resurrect", r#""Option":"recover""#)]), [Moment::Rebuy]);
        assert_eq!(told(&[], &[ev(0, "ShipyardBuy", r#""ShipType":"python_nx", "ShipType_Localised":"Python Mk II""#)])[..1], [Moment::ShipBought("Python Mk II".into())]);
        let dock = ev(50, "Docked", r#""StationName":"X""#);
        let trip = |n: u32| (0..n).map(|s| jump(s, 1.0, 9.0)).chain([dock.clone()]).collect::<Vec<_>>();
        assert_eq!(told(&[], &trip(19)), []);
        assert_eq!(told(&[], &trip(20)), [Moment::LongTrip(20)]);
    }

    #[test]
    fn the_hull_is_the_ships_and_whole_after_a_repair() {
        let hit = |fields: &str| ev(0, "HullDamage", &format!("\"Health\":0.39, {fields}"));
        let ship = hit(r#""PlayerPilot":true, "Fighter":false"#);
        assert_eq!(after(&[], &[ship.clone()]).hull(), Some(0.39));
        assert_eq!(after(&[], &[hit(r#""PlayerPilot":true, "Fighter":true"#)]).hull(), None, "the fighter's");
        assert_eq!(after(&[], &[ev(0, "LaunchSRV", ""), ship.clone()]).hull(), None, "the SRV's");
        let nomad = ev(0, "LaunchVessel", r#""VesselType":"lander01", "PlayerControlled":true"#);
        assert_eq!(after(&[], &[nomad.clone(), ship.clone()]).hull(), None, "the Nomad's");
        assert_eq!(after(&[], &[nomad, ev(1, "Disembark", r#""SRV":true"#), ev(2, "Embark", r#""SRV":true"#), ship.clone()]).hull(), None, "the Nomad's after a walk");
        assert_eq!(after(&[], &[ev(0, "Location", r#""InSRV":true"#), ship.clone()]).hull(), None, "logged in there");
        assert_eq!(after(&[], &[ev(0, "LaunchVessel", ""), ev(1, "DockSRV", ""), ship.clone()]).hull(), Some(0.39), "back in the ship");
        assert_eq!(after(&[], &[ship.clone(), ev(1, "Repair", r#""Items":[ "Hull", "Wear" ]"#)]).hull(), Some(1.0));
        assert_eq!(after(&[], &[ship.clone(), ev(1, "Repair", r#""Item":"Paint""#)]).hull(), Some(0.39));
        assert_eq!(after(&[], &[ship, ev(1, "RepairAll", "")]).hull(), Some(1.0));
    }

    #[test]
    fn each_commander_has_a_record_of_their_own() {
        let cmdr = |n: &str| ev(0, "LoadGame", &format!("\"Commander\":\"{n}\", \"Credits\":5000000"));
        let land = ev(1, "Touchdown", LAND);
        assert_eq!(told(&[cmdr("Veteran"), land.clone()], &[cmdr("Novice"), land.clone(), cmdr("Veteran"), land]), [Moment::FirstLanding]);
        assert_eq!(after(&[cmdr("Veteran")], &[]).credits("Veteran"), 5_000_000);
        assert_eq!(after(&[cmdr("Veteran")], &[]).credits("Novice"), 0);
    }

    /// A planet "X {id}" of system 42, as `special::tests::scan` makes it but not mapped, with
    /// changes.
    pub fn world(id: u32, changes: &[(&str, &str)]) -> String {
        let (id, name) = (id.to_string(), format!("\"X {id}\""));
        ev(0, "Scan", &super::super::special::tests::scan(&[&[("BodyID", id.as_str()), ("BodyName", name.as_str()), UNMAPPED], changes].concat()))
    }

    pub const NEW: (&str, &str) = ("WasDiscovered", "false");
    pub const UNMAPPED: (&str, &str) = ("WasMapped", "false");
    pub const TERRAFORMABLE: (&str, &str) = ("TerraformState", "\"Terraformable\"");
    pub const WATER: (&str, &str) = ("PlanetClass", "\"Water world\"");

    /// The explorer's moments of `live`, after a past that has seen every kind of planet used.
    fn explored(live: &[String]) -> Vec<Moment> {
        let elsewhere = ("SystemAddress", "41");
        let past = [world(90, &[elsewhere]), world(91, &[WATER, elsewhere]), world(92, &[("PlanetClass", "\"Earthlike body\""), elsewhere])];
        told(&past, live).into_iter().filter(|m| !matches!(m, Moment::FirstDiscovery | Moment::FirstMapping)).collect()
    }

    fn known(all: &[(&'static str, &str)]) -> More {
        let mut more = More::default();
        all.iter().for_each(|(name, words)| more.add(name, words.to_string()));
        more
    }

    #[test]
    fn a_find_and_a_map_bring_what_was_measured() {
        let far = |ls: &'static str| [NEW, WATER, ("DistanceFromArrivalLS", ls), ("SurfaceGravity", "9.022"), ("SurfaceTemperature", "296.7")];
        let more_of = |live: &[String]| match explored(live).pop() {
            Some(Moment::Find(f)) => f.more,
            Some(Moment::Mapped { more, .. }) => more,
            other => panic!("{other:?}"),
        };
        assert_eq!(more_of(&[world(3, &far("1240.4"))]), known(&[("{far}", "1,240 light seconds"), ("{gravity}", "0.92 g"), ("{heat}", "297 K")]));
        assert!(!format!("{:?}", more_of(&[world(3, &far("0.6"))])).contains("far"), "one light second is no way to go");
        let map = |id: u32, used: u32| ev(0, "SAAScanComplete", &format!(r#""BodyName":"X {id}", "SystemAddress":42, "BodyID":{id}, "ProbesUsed":{used}, "EfficiencyTarget":6"#));
        assert_eq!(more_of(&[world(3, &[UNMAPPED]), map(3, 6)]), known(&[("{target}", "6")]));
        assert_eq!(more_of(&[world(3, &[UNMAPPED]), map(3, 9)]), More::default(), "over the target: not a word about it");
        let second = [world(3, &[UNMAPPED]), map(3, 9), world(4, &[UNMAPPED]), map(4, 9)];
        assert_eq!(more_of(&second), known(&[("{maps}", "2")]));
    }

    fn find(body: &str, fact: &str, value: u32) -> Moment {
        Moment::Find(Find { topic: Topic::NewWorld, body: body.into(), fact: fact.into(), value, more: known(&[("{gravity}", "0.51 g"), ("{heat}", "400 K")]) })
    }

    #[test]
    fn a_find_is_a_planet_nobody_had_found_that_is_worth_something() {
        assert_eq!(explored(&[world(3, &[NEW, TERRAFORMABLE])]), [find("planet 3", "terraformable high metal content body", 21)]);
        assert_eq!(explored(&[world(3, &[NEW, WATER, TERRAFORMABLE])]), [find("planet 3", "terraformable water world", 31)]);
        assert_eq!(explored(&[world(3, &[WATER])]), [], "found before");
        assert_eq!(explored(&[world(3, &[NEW])]), [], "nobody's, but worth little");
        assert_eq!(explored(&[world(3, &[NEW, TERRAFORMABLE]), world(3, &[NEW, TERRAFORMABLE])]).len(), 1, "scanned twice: the map's scan");
        assert_eq!(explored(&[ev(0, "Location", r#""SystemAddress":42, "Population":5000"#), world(3, &[NEW, WATER])]), [], "pre-charted");
        assert_eq!(told(&[world(3, &[NEW, WATER])], &[]), [], "nothing of the past");
        // An Earth-like world is a special planet too: the find says it, once.
        let elw = explored(&[world(3, &[NEW, ("PlanetClass", "\"Earthlike body\"")])]);
        assert_eq!(elw, [find("planet 3", "Earth-like world", 50)]);
    }

    #[test]
    fn life_is_a_find_from_two_kinds_on() {
        let signals = |n: u32| ev(0, "FSSBodySignals", &format!(r#""BodyName":"X 3 a", "BodyID":8, "SystemAddress":42, "Signals":[ {{ "Type":"$SAA_SignalType_Geological;", "Count":4 }}, {{ "Type":"$SAA_SignalType_Biological;", "Count":{n} }} ]"#));
        assert_eq!(explored(&[world(3, &[]), signals(1)]), []);
        let life = Moment::Find(Find { topic: Topic::Life, body: "3 a".into(), fact: "2 kinds of life".into(), value: 12, more: More::default() });
        assert_eq!(explored(&[world(3, &[]), signals(2)]), [life]);
    }

    #[test]
    fn a_planet_with_life_is_summed_up_when_it_is_left() {
        let signals = |n: u32| ev(0, "FSSBodySignals", &format!(r#""BodyName":"X 3 a", "BodyID":8, "SystemAddress":42, "Signals":[ {{ "Type":"$SAA_SignalType_Biological;", "Count":{n} }} ]"#));
        let organic = |kind: &str, species: &str| ev(0, "ScanOrganic", &format!(r#""ScanType":"{kind}", "Species":"{species}", "Species_Localised":"{species}", "SystemAddress":42, "Body":8"#));
        let codex = |at: &str| ev(0, "CodexEntry", &format!(r#""Name":"$Codex_Ent_Bacterial_01_L_Name;", "SystemAddress":42, "BodyID":8, "IsNewEntry":true{at}"#));
        let (away, ground) = (ev(9, "StartJump", r#""JumpType":"Supercruise""#), r#", "Latitude":1.5"#);
        let visited = |live: &[String]| explored(&[&[world(1, &[])], live].concat()).into_iter().filter_map(|m| if let Moment::Visited { body, done } = m { Some((body, done)) } else { None }).collect::<Vec<_>>();
        let one = |done: &str| ("3 a".to_string(), done.to_string());
        let work = [signals(2), codex(ground), organic("Log", "A"), organic("Analyse", "A"), away.clone()];
        assert_eq!(visited(&work), [one("1 of 2 kinds of life sampled, one new codex entry")]);
        // Back again: only when something came on top, and then all of it but the map.
        assert_eq!(visited(&[&work[..], &[organic("Log", "B"), away.clone()]].concat()).len(), 1);
        assert_eq!(visited(&[&work[..], &[organic("Analyse", "B"), away.clone()]].concat())[1], one("both kinds of life sampled, one new codex entry"));
        // One kind of life, or nothing done, is no summary; nor is an entry made from space.
        assert_eq!(visited(&[signals(1), organic("Analyse", "A"), away.clone()]), []);
        assert_eq!(visited(&[signals(2), organic("Log", "A"), away.clone()]), []);
        assert_eq!(visited(&[signals(2), codex(""), away.clone()]), []);
        let own = ev(0, "Scan", r#""ScanType":"Detailed", "BodyName":"X 3 a", "BodyID":8, "StarSystem":"X", "SystemAddress":42, "PlanetClass":"Rocky body", "WasDiscovered":true, "WasMapped":false"#);
        let map = ev(0, "SAAScanComplete", r#""BodyName":"X 3 a", "SystemAddress":42, "BodyID":8, "ProbesUsed":4, "EfficiencyTarget":6"#);
        assert_eq!(visited(&[own, signals(2), map, organic("Analyse", "A"), away.clone(), organic("Analyse", "B"), away]), [one("a first map, 1 of 2 kinds of life sampled"), one("both kinds of life sampled")]);
    }

    #[test]
    fn rich_life_is_worth_more_than_a_terraformable_planet_and_less_than_water() {
        let (land, water) = (world_value("High metal content body", true).unwrap(), world_value("Water world", false).unwrap());
        assert!(life_value(3) < land && life_value(4) > land && life_value(40) < water);
    }

    #[test]
    fn a_system_done_counts_its_new_bodies_and_only_what_it_saw() {
        let done = |count: u32| ev(0, "FSSAllBodiesFound", &format!(r#""SystemName":"X", "SystemAddress":42, "Count":{count}"#));
        let cluster = ev(0, "Scan", r#""ScanType":"Detailed", "BodyName":"X A Belt Cluster 1", "BodyID":20, "StarSystem":"X", "SystemAddress":42, "WasDiscovered":false"#);
        let three = [world(1, &[NEW]), world(2, &[NEW]), cluster, world(3, &[])];
        assert_eq!(explored(&[&three[..], &[done(3)]].concat()), [Moment::SystemDone { bodies: 3, new: Some(2) }]);
        assert_eq!(explored(&[&three[..], &[done(4)]].concat()), [Moment::SystemDone { bodies: 4, new: None }], "one scanned on another visit");
        let elsewhere = ev(0, "FSDJump", r#""StarSystem":"Y", "SystemAddress":43, "StarPos":[1.0,0.0,0.0], "JumpDist":9.0"#);
        assert_eq!(explored(&[&three[..], &[elsewhere, done(3)]].concat()), [Moment::SystemDone { bodies: 3, new: None }], "another system's");
    }

    #[test]
    fn a_first_map_is_one_nobody_had_made() {
        let map = |id: u32| ev(0, "SAAScanComplete", &format!(r#""BodyName":"X {id}", "SystemAddress":42, "BodyID":{id}, "ProbesUsed":4, "EfficiencyTarget":6"#));
        assert_eq!(explored(&[world(3, &[UNMAPPED]), map(3)]), [Moment::Mapped { body: "planet 3".into(), probes: 4, more: known(&[("{target}", "6"), ("{spare}", "2")]) }]);
        assert_eq!(explored(&[world(3, &[("WasMapped", "true")]), map(3)]), [], "mapped before");
        assert_eq!(explored(&[world(3, &[UNMAPPED]), map(3), map(3)]).len(), 1);
        // The leg counts every planet mapped, but no ring.
        let ring = ev(0, "SAAScanComplete", r#""BodyName":"X 3 A Ring", "SystemAddress":42, "BodyID":30, "ProbesUsed":4, "EfficiencyTarget":6"#);
        assert_eq!(after(&[], &[world(3, &[UNMAPPED]), map(3), world(4, &[("WasMapped", "true")]), map(4), ring]).leg().mapped, 2);
    }

    #[test]
    fn a_species_is_done_with_its_third_sample_and_named_in_english() {
        let organic = |kind: &str| ev(0, "ScanOrganic", &format!(r#""ScanType":"{kind}", "Species":"$Codex_Ent_Tussocks_09_Name;", "Species_Localised":"Tussock Propagito (de)", "SystemAddress":42, "Body":3"#));
        assert_eq!(explored(&[organic("Log"), organic("Sample"), organic("Analyse")]), [Moment::Sampled("Tussock Propagito".into())]);
        let codex = |name: &str, new: bool| ev(0, "CodexEntry", &format!(r#""Name":"{name}", "Name_Localised":"local", "IsNewEntry":{new}"#));
        let codex_of = |line: String| explored(&[line]).into_iter().filter(|m| !matches!(m, Moment::Met(_))).collect::<Vec<_>>();
        assert_eq!(codex_of(codex("$Codex_Ent_Bacterial_01_L_Name;", true)), [Moment::Codex("Bacterium Aurasus".into())]);
        assert_eq!(codex_of(codex("$Codex_Ent_Bacterial_01_L_Name;", false)), []);
        assert_eq!(codex_of(codex("$Codex_Ent_K_Type_Name;", true)), [Moment::Codex("class K star".into())], "in English, whatever the game's language");
        assert_eq!(codex_of(codex("$Codex_Ent_Nobody_Knows_Name;", true)), [], "and nothing where the name isn't known");
    }

    #[test]
    fn the_leg_counts_since_the_start_or_the_last_station() {
        let c = after(&[jump(0, 1.0, 9.0)], &[jump(1, 2.0, 9.0), world(1, &[NEW]), world(2, &[]), world(2, &[]), jump(2, 3.0, 9.0)]);
        assert_eq!(c.leg(), Leg { jumps: 2, bodies: 2, new: 1, mapped: 0, sampled: 0 });
        assert_eq!(c.leg().in_words(), "2 jumps, 2 bodies scanned, 1 of them new");
        assert_eq!(Leg { jumps: 1, bodies: 3, new: 3, mapped: 1, sampled: 2 }.in_words(), "1 jump, 3 bodies scanned, all of them new, 1 planet mapped, 2 species sampled");
        let c = after(&[], &[jump(1, 2.0, 9.0), ev(2, "Docked", r#""StationName":"X""#), jump(3, 2.0, 9.0)]);
        assert_eq!(c.leg().jumps, 1, "a station begins a new leg");
        let boost = ev(0, "JetConeBoost", "\"BoostValue\":4.0");
        let c = after(&[boost.clone(), boost.clone()], &[boost.clone()]);
        assert_eq!(c.times(&Moment::NeutronBoost), 1, "the past's are not this leg's");
    }

    #[test]
    fn work_is_told_live_only_and_routine_counts_by_the_session() {
        let dock = ev(0, "Docked", r#""StationName":"X""#);
        let sale = ev(0, "MarketSell", r#""Type":"gold", "Count":100, "SellPrice":9000, "TotalSale":900000, "AvgPricePaid":7000"#);
        assert_eq!(told(&[dock.clone(), sale.clone()], &[]), [], "nothing of the past");
        let c = after(&[dock.clone(), sale.clone()], &[dock.clone(), sale.clone(), dock.clone(), sale.clone()]);
        assert_eq!(c.times(&Moment::Sold(0)), 2, "a station begins a new leg, not a new session");
        assert_eq!(c.session().0.in_words(), "200 tonnes sold, 400,000 profit");
        // The commander comes back an hour later: the game names them, then writes the login.
        let mut c = c;
        feed(&mut c, ev(2999, "Commander", r#""Name":"Test""#).as_bytes());
        feed(&mut c, ev(3000, "LoadGame", r#""Commander":"Test""#).as_bytes());
        assert_eq!(c.session().0, Session::default());
    }

    #[test]
    fn something_they_hardly_do_is_told_of_once_a_session() {
        let line = |minute: u32, event: &str, fields: &str| format!("{{ \"timestamp\":\"2026-12-20T{:02}:{:02}:00Z\", \"event\":\"{event}\", {fields} }}\n", minute / 60, minute % 60);
        let kill = |minute: u32| line(minute, "Bounty", r#""TotalReward":1000, "VictimFaction":"X""#);
        let past: Vec<String> = (0..60).map(|n| line(4 * n, "ProspectedAsteroid", r#""Materials":[], "Remaining":100.0"#)).collect();
        let new = |past: &[String]| told(past, &[kill(260), kill(261), kill(270)]).into_iter().filter(|m| matches!(m, Moment::NewFor(_))).collect::<Vec<_>>();
        assert_eq!(new(&past), [Moment::NewFor(Trade::Fighter)]);
        assert_eq!(new(&past[..20]), [], "no clear trade yet, so nothing is new for them");
        let fighting: Vec<String> = (0..60).map(|n| kill(4 * n)).collect();
        assert_eq!(new(&fighting), [], "their trade");
        // Mining begins at an asteroid, not with a ring mapped.
        let ring = line(260, "SAAScanComplete", r#""BodyName":"X 3 A Ring", "SystemAddress":42, "BodyID":30, "ProbesUsed":4"#);
        let rock = line(262, "ProspectedAsteroid", r#""Materials":[], "Remaining":100.0"#);
        let mines = |live: &[String]| told(&fighting, live).contains(&Moment::NewFor(Trade::Miner));
        assert_eq!((mines(&[ring.clone()]), mines(&[ring, rock])), (false, true));
    }

    /// A jump into a system of `holder`, with this week's work for and against them.
    pub fn into(address: i64, holder: &str, state: &str, with: i64, against: i64) -> String {
        ev(0, "FSDJump", &format!(r#""SystemAddress":{address}, "StarSystem":"S{address}", "StarPos":[1.0,1.0,1.0], "JumpDist":5.0, "ControllingPower":"{holder}", "PowerplayState":"{state}", "PowerplayStateReinforcement":{with}, "PowerplayStateUndermining":{against}"#))
    }

    pub const PLEDGED: &str = r#""Power":"Aisling Duval", "Rank":4, "Merits":9000, "TimePledged":8640000"#;

    #[test]
    fn whose_ground_it_is_is_told_when_it_changes() {
        let (mine, other) = ("Aisling Duval", "Jerome Archer");
        let past = [ev(0, "Powerplay", PLEDGED), into(1, mine, "Stronghold", 0, 0), into(9, "", "", 0, 0)];
        let live = [into(2, mine, "Exploited", 0, 0), into(3, mine, "Exploited", 0, 0), into(4, other, "Fortified", 0, 90_000), into(5, "Zemina Torval", "Exploited", 0, 0), into(1, mine, "Stronghold", 0, 0), into(6, mine, "Stronghold", 0, 0)];
        assert_eq!(told(&past, &live), [Moment::HomeGround, Moment::RivalGround(other.into()), Moment::HomeGround, Moment::Stronghold]);
        assert_eq!(told(&past[1..], &live), [], "nobody is pledged");
        // Losing it: once a session for each system.
        let live = [into(2, mine, "Exploited", 100, 9_000), into(3, mine, "Exploited", 8_000, 9_000), into(2, mine, "Exploited", 100, 9_100)];
        assert_eq!(told(&past, &live), [Moment::HomeGround, Moment::Slipping]);
    }

    #[test]
    fn the_pledge_follows_the_journal() {
        let on = CuppySettings::default();
        let now = "2026-12-20T13:00:00Z".parse().unwrap();
        let who = |past: &[String], live: &[String]| after(past, live).who(now, &on);
        let pledged = [ev(0, "Powerplay", PLEDGED)];
        let seen = who(&pledged, &[into(2, "Aisling Duval", "Exploited", 0, 0)]);
        assert_eq!((seen.power, seen.side, seen.knows.of(Family::Power), seen.ground, seen.holder), (Some("Aisling Duval"), Some(Side::Empire), Some(Level::Familiar), Ground::Home, Some(Side::Empire)));
        assert_eq!(after(&pledged, &[]).who(now, &CuppySettings { side: false, play: false, ..on }), Who::default(), "not wished for");
        assert_eq!(who(&[ev(0, "Powerplay", r#""Power":"Somebody New", "TimePledged":1"#)], &[]).side, None);
        // At a login the game says it again; where it doesn't, they left on another machine.
        let login = ev(1, "LoadGame", r#""Commander":"Test""#);
        let pledged = [login.clone(), pledged[0].clone()];
        assert_eq!(who(&pledged, &[login.clone()]).side, Some(Side::Empire));
        assert_eq!(who(&pledged, &[login.clone(), into(2, "Aisling Duval", "Exploited", 0, 0)]).side, None);
        assert_eq!(who(&pledged, &[login, ev(2, "Powerplay", PLEDGED), into(2, "Aisling Duval", "Exploited", 0, 0)]).side, Some(Side::Empire));
        // Joining, going over, leaving.
        let join = |power: &str| ev(3, "PowerplayJoin", &format!(r#""Power":"{power}""#));
        let recruit = who(&[], &[join("Yuri Grom")]);
        assert_eq!((recruit.side, recruit.knows.of(Family::Power)), (Some(Side::Independent), Some(Level::New)));
        let over = ev(4, "PowerplayDefect", r#""FromPower":"Yuri Grom", "ToPower":"Edmund Mahon""#);
        let leave = ev(5, "PowerplayLeave", r#""Power":"Edmund Mahon""#);
        assert_eq!(told(&[], &[join("Yuri Grom"), over.clone(), leave.clone()]), [Moment::Pledged("Yuri Grom".into()), Moment::Pledged("Edmund Mahon".into()), Moment::LeftPower]);
        assert_eq!(who(&[], &[join("Yuri Grom"), over, leave]).side, None);
        let rank = ev(6, "PowerplayRank", r#""Power":"Aisling Duval", "Rank":10"#);
        assert_eq!(told(&pledged, &[rank.clone()]), [Moment::PowerRank(10)]);
        assert_eq!((who(&pledged, &[]).power_rank, who(&pledged, &[rank]).power_rank), (4, 10));
        assert_eq!(told(&[], &[ev(0, "Promotion", "\"Empire\":3")]), [Moment::Rank("Master".into(), Some(Side::Empire))]);
        assert_eq!(after(&pledged, &[ev(7, "PowerplayMerits", r#""MeritsGained":3200"#)]).session().0.in_words(), "3,200 merits");
    }

    #[test]
    fn what_they_know_of_the_guardians_comes_from_their_past_and_is_each_commanders_own() {
        let on = CuppySettings::default();
        let now = "2026-12-20T13:00:00Z".parse().unwrap();
        let login = |who: &str| ev(0, "LoadGame", &format!(r#""Commander":"{who}""#));
        let ruins = |body: u32| ev(0, "ApproachSettlement", &format!(r#""Name":"$Ancient:#index=1;", "SystemAddress":5, "BodyID":{body}"#));
        let mut past = vec![login("Old Hand")];
        past.extend((0..10).map(ruins));
        let level = |past: &[String], live: &[String], wishes: &CuppySettings| after(past, live).who(now, wishes).knows.of(Family::Guardians);
        assert_eq!(level(&past, &[login("Old Hand")], &on), Some(Level::Expert));
        assert_eq!(level(&past, &[login("Old Hand")], &CuppySettings { play: false, ..on }), None, "not wished for");
        assert_eq!(level(&past, &[login("Newcomer")], &on), Some(Level::New));
        assert_eq!(level(&past, &[login("Newcomer"), ruins(1), ruins(2)], &on), Some(Level::Familiar), "it goes on while they play");
        assert!(after(&past, &[login("Old Hand")]).readout(now, &BTreeSet::new()).play.ends_with(". You know the Guardians well"));
    }

    #[test]
    fn the_picture_of_the_play_comes_from_the_journals_and_the_settings_have_the_last_word() {
        let on = CuppySettings::default();
        // Four hours of kills on foot, one every four minutes, then a sale of what was mined.
        let at = |minute: u32| format!("2026-12-20T{:02}:{:02}:00Z", 12 + minute / 60, minute % 60);
        let line = |minute: u32, event: &str, fields: &str| format!("{{ \"timestamp\":\"{}\", \"event\":\"{event}\", {fields} }}\n", at(minute));
        let mut past = vec![line(0, "LoadGame", r#""Commander":"Test", "Credits":1"#), line(1, "Disembark", r#""OnStation":true, "OnPlanet":false"#)];
        past.extend((0..60).map(|n| line(2 + 4 * n, "Bounty", r#""TotalReward":1000"#)));
        past.push(line(245, "Embark", r#""OnStation":true"#));
        past.push(line(250, "MiningRefined", r#""Type":"$Platinum_Name;""#));
        past.push(line(251, "MarketSell", r#""Type":"platinum", "Count":4"#));
        let c = after(&past, &[]);
        let now = at(252).parse().unwrap();
        let who = c.who(now, &on);
        assert_eq!((who.lately, who.years, who.now), (Some(Trade::Mercenary), Some(Trade::Mercenary), Some(Trade::Miner)));
        assert_eq!(c.readout(Utc::now(), &BTreeSet::new()).play, "Lately: mostly work on foot. Over the years: mostly work on foot");
        let by_hand = CuppySettings { trade: Some(Trade::Trader), ..on };
        assert_eq!(c.who(now, &by_hand).lately, Some(Trade::Trader));
        assert_eq!(c.who(now, &CuppySettings { play: false, ..by_hand }), Who::default(), "switched off it knows nothing");
        assert!(Chronicle::default().readout(Utc::now(), &BTreeSet::new()).play.starts_with("Reading"));
    }

    /// Not a check: what the rules make of a real journal folder, to judge them by. Run by hand:
    /// `EDCAS_CUPPY_JOURNALS=<folder> cargo test -p edcas-client --lib what_a_real -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a journal folder"]
    fn what_a_real_journal_folder_would_have_said() {
        let Ok(dir) = std::env::var("EDCAS_CUPPY_JOURNALS") else { return };
        let mut files = crate::journal_reader::find_all_journal_files(std::path::Path::new(&dir));
        files.reverse();
        let mut c = Chronicle::default();
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        let started = std::time::Instant::now();
        // The habits' rates every four hours of play, and what the picture said.
        let mut rates: [Vec<f32>; 7] = Default::default();
        let (mut looked, mut habits) = (0.0, std::collections::BTreeMap::<String, usize>::new());
        for f in &files {
            for line in std::fs::read(f).unwrap_or_default().split_inclusive(|&b| b == b'\n') {
                let seen = c.count();
                feed(&mut c, line);
                for m in c.since(seen) {
                    let name = format!("{m:?}");
                    if let Moment::Special(s) = m {
                        *counts.entry(format!("  {:?}", s.kind)).or_default() += 1;
                    }
                    *counts.entry(name.split('(').next().unwrap_or_default().to_string()).or_default() += 1;
                }
                if let Some(p) = c.play().filter(|p| p.played() >= looked + 48.0) {
                    looked = p.played();
                    rates.iter_mut().zip(p.rates()).for_each(|(all, rate)| all.push(rate));
                    for h in Habit::ALL.into_iter().filter(|h| p.habits().has(*h)) {
                        *habits.entry(format!("{h:?}")).or_default() += 1;
                    }
                }
            }
        }
        println!("{} files in {:.1} s: {}, {} scans\n{counts:#?}", files.len(), started.elapsed().as_secs_f32(), c.summary(), c.scans());
        // One line an account, without its name.
        let mut plays: Vec<&Play> = c.records.values().map(|r| &r.play).collect();
        plays.sort_by(|a, b| b.played().total_cmp(&a.played()));
        for (n, p) in plays.into_iter().enumerate() {
            println!("account {}: {}\n  {}\n  {:.2?}", n + 1, p.report(), p.in_words(), p.rates());
        }
        for (all, what) in rates.iter_mut().zip(["danger", "crimes", "new systems", "wing", "colony", "carrier", "craft"]) {
            all.retain(|r| !r.is_nan());
            all.sort_by(f32::total_cmp);
            let at = |share: usize| all.get(all.len() * share / 100).copied().unwrap_or_default();
            println!("{what}: 10 % {:.2}, 25 % {:.2}, half {:.2}, 75 % {:.2}, 90 % {:.2}", at(10), at(25), at(50), at(75), at(90));
        }
        println!("of {} looks: {habits:?}", rates[0].len());
    }
}
