//! Cuppy's brain: what it feels and whether it speaks, from what the journal reader knows.
//! Rules only: no files, no threads, and the time is handed in, so each rule has its test.
//!
//! **Rank.** A warning outranks a first of a life, a first a round number together or a special
//! planet, those a find (of any trade), a find something new for the commander, that finished work
//! (of any trade), finished work commentary, commentary flavour ([`Weight`]). One exception: a planet to land on with crushing gravity ranks with the
//! everyday firsts, so "your first rocky body" doesn't hide the danger. A note of the session's work or of
//! the leg so far ([`trip_gap`]) fills a long silence before a remark about nothing would, and once
//! a session that remark is about a habit of the commander's.
//!
//! **Moods and how long they hold** (then Idle again):
//!
//! | What | Mood | Holds |
//! |---|---|---|
//! | Interdiction | Alert | while it lasts and 3 s more |
//! | Heat over 100 % | Alert | while it lasts and 5 s more |
//! | Hull under half | Worried | 30 s from the line |
//! | Fuel under a quarter, no fuel star | Alert | 20 s from the line |
//! | A milestone | Happy | 12 s |
//! | A special planet | Happy (a pretty one), Thinking (an oddity), Worried (a danger) | 12 s |
//! | A find | Happy | 12 s |
//! | Finished work, something new for them, the session or the leg so far | Happy, gently | 10 s |
//! | Commentary | Thinking (close to a star: Worried) | 10 s |
//! | The old journals are being read | Thinking | until they are |
//! | [`SLEEP_AFTER`] of supercruise with nothing happening | Asleep | until something does |
//!
//! Fuel and hull can stay low for an hour; an alarm that beats for an hour is nagging, so
//! their face goes after its moment. Hull wears Worried, not Alert: the plan's event list puts
//! it under "spiky", but its rule 2 and the agreed preview page don't, and they are quieter.
//!
//! **The talk budget.** [`gap`] is the least time between two lines, [`remark_gap`] the silence
//! before a remark about nothing; both by the player's setting. A warning breaks the gap, but
//! is said once per incident: it must have been over ([`Warning::over`]) and its cooldown
//! ([`Warning::cooldown`]) gone by before it is said again. A milestone that finds the gap
//! closed waits a while ([`Note::fresh`]), finished work half a gap longer; the one with the most weight is kept, the rest only
//! show on Cuppy's face or are let go. Special planets and finds come in bursts (a system honked,
//! or scanned body by body): they wait until the scans have stopped ([`SCANS_SETTLE`]), and the
//! rarest one (of finds the one worth most) speaks for all; a jump leaves the special planets
//! behind, while finds and finished work are said of "that system" after it. What is sold comes in
//! many small events, each with the sum so far: the sum is told once no more was added
//! ([`SUM_SETTLES`]). On a planet with several kinds of life the map, the samples and the codex entries only show
//! on the face: one line sums them up when the ship leaves ([`Chronicle::is_visiting`]). For [`TOUCHDOWN`] after a
//! landing nothing but a warning is said: most pilots are out of the seat two seconds later. In a menu, in combat and while docking or landing only
//! warnings come through. The round numbers of the time together ([`super::memory`]) wait as
//! milestones do ([`Brain::offer`]).
//!
//! **The galaxy.** What Cuppy knows of a place or a thing met ([`super::lore`]) waits in a slot of its
//! own ([`Tale`]) and is said when nothing else waits, half a gap later than a find would be, and at
//! most as every third line ([`LORE_SHARE`]); the next ordinary line gives way to it, so an hour holds
//! no more lines than without ([`TALE_OWES`]). Only the first visit to a great landmark and Cuppy's own
//! feelings at a Guardian site are different: they rank with a special planet and keep no share. Each fact is told once, ever: what was told is
//! handed in, from [`super::memory`].
//!
//! **At an engineer's workshop** one visit writes dozens of events and touches four things Cuppy can speak of:
//! an upgrade or an effect, the engineer's own news, what it knows of the engineer, and the habit of somebody
//! often there. It says one of them ([`Brain::bench`]); only something weightier may follow, so news of the
//! engineer still does. The others show on its face.
//!
//! **Out of sight.** Nobody hears a line said while Cuppy isn't on the screen: on foot, in a map, in the camera
//! suite, with the HUD off ([`Flight::hides_cuppy`]). Then it says nothing and saves what happens ([`Brain::saved`]),
//! each thing once and the weightiest first, and tells it one after another when it is back; a line that went off
//! the screen before it could be read is said again. Only what is about its very moment passes ([`Note::passes`]).
//!
//! **Routine.** Commentary fades the more often a thing has happened on this leg, since EDCAS
//! started or since the last station ([`worth_a_word`]; the face still shows it), the work of the
//! trades with the times it was done this session, whose ground a system is faster still
//! ([`worth_a_word_of_ground`]). A warning is told with a joke [`JOKES`] times while
//! EDCAS runs, then in its short plain form ([`lines::PLAIN`]).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use super::chronicle::{self, Chronicle, Encounter, Leg, Moment};
#[cfg(test)]
use super::knows::{Family, Knows, Level};
use super::lines::{self, More, Topic, Turns, Variant};
use super::lore::{self, Fact, Kin, Met, Sort, Subject};
use super::memory::Mark;
use super::sight::BLINK;
use super::special::{Kind, Special};
use super::who::{Cond, Habit, Side, Who};
use super::work::money;
use super::Mood;
use crate::info_panel::scoopable;
use crate::journal_reader::Place;
use crate::settings::game_graphics::{CuppyReading, CuppySettings, CuppyTalk};

const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

const fn mins(n: u64) -> Duration {
    Duration::from_secs(60 * n)
}

/// The least time between two lines (a warning breaks it); `None`: warnings only.
pub fn gap(talk: CuppyTalk) -> Option<Duration> {
    match talk {
        CuppyTalk::WarningsOnly => None,
        CuppyTalk::Rarely => Some(mins(15)),
        CuppyTalk::Sometimes => Some(mins(6)),
        CuppyTalk::Often => Some(mins(2)),
    }
}

/// The silence before a remark about nothing; `None`: never.
pub fn remark_gap(talk: CuppyTalk) -> Option<Duration> {
    match talk {
        CuppyTalk::WarningsOnly => None,
        CuppyTalk::Rarely => Some(mins(90)),
        CuppyTalk::Sometimes => Some(mins(45)),
        CuppyTalk::Often => Some(mins(20)),
    }
}

/// The silence before a note of the leg so far, when the leg has grown since the last one by
/// [`TRIP_JUMPS`] jumps or [`TRIP_BODIES`] bodies; `None`: never.
pub fn trip_gap(talk: CuppyTalk) -> Option<Duration> {
    match talk {
        CuppyTalk::WarningsOnly => None,
        CuppyTalk::Rarely => Some(mins(50)),
        CuppyTalk::Sometimes => Some(mins(25)),
        CuppyTalk::Often => Some(mins(10)),
    }
}

const TRIP_JUMPS: u32 = 10;
const TRIP_BODIES: u32 = 50;

/// The session's work so far is told when it has grown by this much ([`super::work::Session::size`]),
/// and by half of what it was when last told: a long evening of one work isn't counted aloud
/// every time it is quiet.
const TALLY_GROWS: u32 = 10;

/// How much a note weighs: of two that want the same moment the heavier waits.
type Weight = u8;
const COMMENTARY: Weight = 0;
/// A system scanned completely, a planet mapped, a species sampled, a codex entry, a hold sold, a
/// mission done.
const WORK: Weight = 1;
/// Something they hardly do. Over finished work: it comes once a session, and the first asteroid
/// cracked would take its place.
const NEW_FOR: Weight = 2;
/// A planet nobody had found that is worth something, life, a rich asteroid, a big bounty.
const FIND: Weight = 3;
/// A special planet; the round numbers together.
const PLANET: Weight = 4;
/// The everyday firsts: a first class K star, a jump record.
const FIRST: Weight = 5;
/// Rare firsts, distance marks.
const RARE: Weight = 6;
/// Once in a life: a first landing, a rank, credits.
const ONCE: Weight = 7;

/// So much supercruise with nothing happening puts Cuppy to sleep.
pub const SLEEP_AFTER: Duration = mins(10);
/// A remark needs a sign of life from the game (a fresh `Status.json`) this recent: with the
/// game closed or paused nobody is there to hear it.
const SIGN_OF_LIFE: Duration = secs(60);
/// A special planet is told of when no body was scanned for this long, or at the latest so
/// long after its scan.
const SCANS_SETTLE: Duration = secs(6);
const SCANS_MOST: Duration = secs(40);
/// A sum is told of when nothing was added for this long.
const SUM_SETTLES: Duration = secs(6);
/// So many other lines between two about the galaxy: at most every third is one.
const LORE_SHARE: u32 = 2;
/// A tale lets the place come into view first, and is told within so long: a place is left behind
/// sooner, a thing scanned is as true a few minutes later.
const TALE_WAITS: Duration = secs(6);
/// Cuppy is back on the screen this long before it speaks; after boarding the HUD comes up first.
const BACK: Duration = secs(2);
const BOARDING: Duration = secs(5);
/// After a touchdown most pilots leave the seat at once (126 landings: half of them within 2 s, all but one within
/// 20): a line begun then is cut off.
const TOUCHDOWN: Duration = secs(15);
/// What was saved up while nobody saw Cuppy ([`Brain::saved`]): so many things at most. The first is told when the
/// ordinary [`gap`] allows, the others this long after one another as long as the silence of the time out of sight
/// pays for them, a gap each: an hour never holds more lines than the player's setting has room for.
const SAVED_MOST: usize = 5;
const SAVED_PAUSE: Duration = secs(30);
/// A map, a sample or a codex entry is news for so long, the time out of sight counted: "4 probes for this planet"
/// after a walk among its plants is old (the owner, 2026-12-29).
const SMALL_FRESH: Duration = mins(5);
/// And what happened out of sight is told within so long after Cuppy is back.
const SAVED_FRESH: Duration = mins(20);
/// The end of [`bubble_time`]: the fade and the second for the files' way into the game. A bubble that goes off the
/// screen before that was cut off, and its line is said again, also when it had been read already (the owner, 2026-12-29).
const FADES: Duration = Duration::from_millis(1300);
const TALE_FRESH: Duration = mins(12);
/// Cuppy's own feelings are few: so long between two of them, and [`lines::TINT_RESTS`] between two of a kind.
/// What it feels about a thing (a relic, a log) is said while it's in hand or not at all.
const OWN_RESTS: Duration = mins(20);
const OWN_FRESH: Duration = mins(3);
/// A tale takes the room of the next ordinary line within so long.
const TALE_OWES: Duration = mins(60);
/// The fuel and the hull that warn, and where the incident is over (shares of the whole).
const FUEL_LOW: f32 = 0.25;
const FUEL_BACK: f32 = 0.30;
const HULL_LOW: f32 = 0.50;
const HULL_BACK: f32 = 0.60;
/// The credits worth a word, and the words.
const CREDITS: [(i64, &str); 4] = [(1_000_000, "one million"), (10_000_000, "ten million"), (100_000_000, "one hundred million"), (1_000_000_000, "one billion")];

/// So often a warning comes with a joke, then plainly.
const JOKES: u32 = 3;
/// The plain form is one sentence, and none is said twice in an hour: in between, the others again.
const PLAIN_RESTS: Duration = mins(60);

/// Whether the `n`th time of something ordinary still gets a line: the first three times, every
/// fifth time up to thirty, then every twenty-fifth.
fn worth_a_word(n: u32) -> bool {
    n <= 3 || (n <= 30 && n.is_multiple_of(5)) || n.is_multiple_of(25)
}

/// The same for whose ground a system is: that changes every few jumps, so the first time in a
/// session, then every tenth.
fn worth_a_word_of_ground(n: u32) -> bool {
    n <= 1 || n.is_multiple_of(10)
}

/// How long the bubble stands for a line: the shader types 38 letters a second, holds 4.5 s
/// and the reading time's seconds per letter on top ([`CuppyReading::per_letter`], `x624`),
/// and fades; a second on top for the files' way into the game.
pub fn bubble_time(line: &str, reading: CuppyReading) -> Duration {
    let letters = line.chars().count().min(255) as f32;
    Duration::from_secs_f32(letters / 38.0 + 5.8 + letters * reading.per_letter())
}

/// What the brain needs of the ship's state, as [`Place`] has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flight {
    /// The commander is in the game, and its `Status.json` is from now, not from the last
    /// session (the reader has seen it change).
    pub live: bool,
    /// Counts the fresh reads of `Status.json`.
    pub seq: u64,
    pub commander: String,
    pub balance: Option<i64>,
    /// The main tank, 0 to 1; `None` out of the ship or when the tank's size is unknown.
    pub fuel: Option<f32>,
    /// Whether there is a star to scoop at, here or on the route; `None` while the star
    /// here is unknown.
    pub fuel_star: Option<bool>,
    pub scooping: bool,
    pub overheating: bool,
    pub interdicted: bool,
    pub docked: bool,
    /// Out of the ship: on foot, in the SRV or in a taxi. The ship's HUD isn't there, nor a Cuppy that stands in it.
    pub away: bool,
    /// A map, a station's services, a scanner or a panel is open over the cockpit.
    pub screen: bool,
    /// Whether the game drew Cuppy just now, as EDCAS's DLL reports it ([`super::sight`]): only it knows of the
    /// camera suite, a HUD switched off and Elite's own menu. `None`: it doesn't say.
    pub drawn: Option<bool>,
    pub supercruise: bool,
    /// In witch space: the system in the data is the one left behind.
    pub jumping: bool,
    /// On the ground, in a ship or a lander; and out of it, on foot.
    pub landed: bool,
    pub on_foot: bool,
    /// Under attack.
    pub danger: bool,
    /// A menu or map is open, there is a fight, or the ship is docking or landing.
    pub busy: bool,
    /// The last Todo entry whose materials got complete, and how many did before.
    pub complete: (u64, String),
}

impl Flight {
    pub fn of(place: &Place) -> Flight {
        let s = &place.status;
        let own_ship = !s.in_srv() && !s.in_fighter() && !s.on_foot() && !s.in_taxi();
        let star_here = || {
            let mut stars = place.bodies.iter().filter(|b| !b.star_type.is_empty());
            if stars.clone().any(|b| scoopable(&b.star_type)) || place.route_ahead.iter().any(|r| scoopable(&r.star_class)) {
                return Some(true);
            }
            stars.any(|b| b.is_main_star()).then_some(false)
        };
        Flight {
            live: s.status_seq > 0 && (s.flags != 0 || s.flags2 != 0),
            seq: s.status_seq,
            commander: place.commander.clone(),
            balance: s.balance,
            fuel: (own_ship && s.fuel_known && place.fuel_capacity > 0.0).then(|| s.fuel_main / place.fuel_capacity),
            fuel_star: star_here(),
            scooping: s.scooping_fuel(),
            overheating: own_ship && s.overheating(),
            interdicted: s.being_interdicted(),
            docked: s.docked(),
            away: s.on_foot() || s.in_srv() || s.in_taxi(),
            screen: s.gui_focus != 0,
            drawn: None,
            supercruise: s.supercruise(),
            jumping: place.jump.is_some(),
            landed: s.landed(),
            on_foot: s.on_foot(),
            danger: s.in_danger(),
            busy: s.gui_focus != 0 || s.in_danger() || (s.hardpoints() && !s.analysis_mode()) || (s.landing_gear() && !s.docked() && !s.landed()),
            complete: Default::default(),
        }
    }
}

impl Flight {
    /// Nobody can see Cuppy; `in_hud`: it stands in the ship's HUD. What the game drew is what counts.
    fn hides_cuppy(&self, in_hud: bool) -> bool {
        self.drawn.map_or(self.screen || (self.away && in_hud), |drawn| !drawn)
    }
}

/// The warnings, the most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Warning {
    Interdiction,
    Heat,
    Hull,
    Fuel,
}

impl Warning {
    const ALL: [Warning; 4] = [Warning::Interdiction, Warning::Heat, Warning::Hull, Warning::Fuel];

    fn topic(self) -> Topic {
        match self {
            Warning::Interdiction => Topic::Interdiction,
            Warning::Heat => Topic::Heat,
            Warning::Hull => Topic::Hull,
            Warning::Fuel => Topic::Fuel,
        }
    }

    fn on(self, f: &Flight, hull: Option<f32>) -> bool {
        match self {
            Warning::Interdiction => f.interdicted,
            Warning::Heat => f.overheating,
            Warning::Hull => !f.docked && hull.is_some_and(|h| h < HULL_LOW),
            // Silent while the star here is unknown: the line says it gives no fuel.
            Warning::Fuel => !f.docked && !f.jumping && !f.scooping && f.fuel_star == Some(false) && f.fuel.is_some_and(|t| t < FUEL_LOW),
        }
    }

    /// The incident is over, once this held for [`Self::settle`]. Not the opposite of
    /// [`Self::on`]: a tank at a quarter or a heat at 100 % would cross the line back and forth.
    fn over(self, f: &Flight, hull: Option<f32>) -> bool {
        match self {
            Warning::Interdiction => !f.interdicted,
            Warning::Heat => !f.overheating,
            Warning::Hull => hull.is_none_or(|h| h >= HULL_BACK),
            Warning::Fuel => f.fuel.is_some_and(|t| t >= FUEL_BACK),
        }
    }

    fn settle(self) -> Duration {
        match self {
            Warning::Interdiction | Warning::Heat => secs(10),
            Warning::Hull | Warning::Fuel => Duration::ZERO,
        }
    }

    /// The least time between two lines of this warning, also for a new incident, when it was
    /// said so many `times`. A ship in a fight is too hot every other minute, and its pilot means
    /// it: a heat said again keeps the player's own gap, and after the jokes an hour; the face shows each.
    fn cooldown(self, times: u32, talk: CuppyTalk) -> Duration {
        match self {
            Warning::Interdiction => mins(1),
            Warning::Heat if times < JOKES => gap(talk).unwrap_or(mins(2)),
            Warning::Heat => PLAIN_RESTS,
            Warning::Hull => mins(5),
            Warning::Fuel => mins(10),
        }
    }

    /// Its mood, the mood's strength, and how long that holds; `while_on`: from its last
    /// moment on, else from its line on.
    fn face(self) -> (Mood, f32, Duration, bool) {
        match self {
            Warning::Interdiction => (Mood::Alert, 1.0, secs(3), true),
            Warning::Heat => (Mood::Alert, 0.9, secs(5), true),
            Warning::Hull => (Mood::Worried, 0.8, secs(30), false),
            Warning::Fuel => (Mood::Alert, 0.6, secs(20), false),
        }
    }
}

/// What the brain remembers of a warning.
#[derive(Clone, Copy, Default)]
struct Incident {
    /// Said for this incident.
    told: bool,
    /// How often it was said since EDCAS started.
    times: u32,
    last: Option<Instant>,
    over_since: Option<Instant>,
    face_until: Option<Instant>,
    /// When it was said plainly.
    plain: Option<Instant>,
}

/// A milestone or a piece of commentary that waits for its moment.
#[derive(Clone, Debug)]
struct Note {
    topic: Topic,
    fact: String,
    /// What else is known of it, for the lines that name it.
    more: More,
    weight: Weight,
    /// Of two finds the one worth more waits.
    value: u32,
    /// The special planet it is about.
    planet: Option<Special>,
    /// The planet its line names, and the system that one is in while the ship is there too.
    body: String,
    system: String,
    /// It comes of scans and waits until they stop.
    burst: bool,
    /// It is a sum that may still grow.
    sum: bool,
    mood: Mood,
    strength: f32,
    hold: Duration,
    /// Not worth a word after this long.
    fresh: Duration,
    born: Instant,
    /// When it really happened: `born` stands still while nobody sees Cuppy.
    happened: Instant,
    /// Its mood was shown already.
    shown: bool,
    /// Too ordinary for words: only its mood shows.
    routine: bool,
    /// It becomes routine on a leg ([`worth_a_word`]).
    fades: bool,
}

impl Note {
    fn new(topic: Topic, fact: String, weight: Weight, born: Instant) -> Note {
        let (mood, strength, hold) = match (topic, weight) {
            (Topic::StarExit, _) => (Mood::Worried, 0.5, secs(10)),
            (Topic::Slipping, _) => (Mood::Worried, 0.4, secs(12)),
            (Topic::HomeGround, _) => (Mood::Happy, 0.3, secs(8)),
            (Topic::LeftPower, _) => (Mood::Thinking, 0.6, secs(12)),
            (_, COMMENTARY) => (Mood::Thinking, 0.6, secs(10)),
            (Topic::Special(kind), _) => {
                let (mood, strength) = planet_face(kind);
                (mood, strength, secs(12))
            }
            (t, _) if t.is_together() => (Mood::Happy, 0.8, secs(12)),
            (_, WORK) => (Mood::Happy, 0.4, secs(10)),
            (_, NEW_FOR) => (Mood::Happy, 0.5, secs(10)),
            (_, FIND) => (Mood::Happy, 0.6, secs(12)),
            (_, w) => (Mood::Happy, 0.4 + 0.2 * f32::from(w - PLANET), secs(12)),
        };
        // Commentary is about this very moment; a first is still one a quarter of an hour later,
        // long enough to outwait the gap of "Rarely". A special planet is news while the ship
        // is in its system; looking for it in the system scanner takes minutes too. A find and
        // finished work are as true a few systems later: they outwait the gap of "Sometimes".
        // A round number together is as true a while later: it outlasts the gap of "Rarely".
        let fresh = match weight {
            _ if topic.is_together() => mins(20),
            _ if matches!(topic, Topic::Special(_) | Topic::Stronghold | Topic::Slipping) => mins(10),
            // About the rock in front of the ship.
            _ if matches!(topic, Topic::Motherlode | Topic::RichRock | Topic::Cracked) => mins(2),
            // The hull's warning came seconds before: it has to outwait that one's gap.
            _ if topic == Topic::Rebuy => mins(10),
            COMMENTARY => secs(20),
            WORK | NEW_FOR | FIND => mins(10),
            // A first outlasts the gap of "Rarely": a find said a minute before must not cost it.
            _ => mins(15),
        };
        let burst = matches!(topic, Topic::NewWorld | Topic::Life | Topic::SystemDone | Topic::SystemAllNew);
        let fades = weight == COMMENTARY || matches!(topic, Topic::Sampled | Topic::Stronghold | Topic::Slipping | Topic::PowerRank | Topic::UpgradeFinished | Topic::EffectApplied) || (topic.is_trade_work() && topic != Topic::BestSale);
        // (At a workshop the next roll follows within seconds, and may bring more to tell.)
        let sum = topic.is_of_workshop() || matches!(topic, Topic::Sold | Topic::BestSale | Topic::OreSold | Topic::Delivered | Topic::Vouchers | Topic::DataSold | Topic::SamplesSold);
        Note { planet: None, more: More::default(), body: String::new(), system: String::new(), value: 0, burst, sum, topic, fact, weight, mood, strength, hold, fresh, born, happened: born, shown: false, routine: false, fades }
    }

    /// About this very moment, or the rock in front of the ship: soon it isn't true any more.
    fn passes(&self) -> bool {
        matches!(self.topic, Topic::StarExit | Topic::NeutronBoost | Topic::Motherlode | Topic::RichRock | Topic::Cracked)
    }

    /// Too long ago to speak of, or overtaken: who stands on the ground knows of its map and its life.
    fn is_old(&self, now: Instant, down: bool) -> bool {
        is_old(self.topic, self.happened, now, down)
    }

    /// The silence it wants before it. Finished work is worth less than a find: it waits half a gap more, so a busy
    /// evening isn't a line at every gap's end.
    fn gap(&self, talk: CuppyTalk) -> Option<Duration> {
        gap(talk).map(|g| if self.weight == WORK { g * 3 / 2 } else { g })
    }

    /// Whether one line does for both: the same thing again, or two finds of the same scans.
    fn is_one_with(&self, other: &Note) -> bool {
        self.topic == other.topic || (self.burst && other.burst)
    }

    /// Whether this note takes the place of `other`, the one waiting.
    fn wins(&self, other: &Note) -> bool {
        match (&self.planet, &other.planet) {
            (Some(new), Some(old)) => new.beats(old),
            _ if self.weight == other.weight => self.value >= other.value,
            _ => self.weight > other.weight,
        }
    }

    fn of(moment: &Moment, now: Instant) -> Note {
        let thousands = |n: u32| edcas_common::format::group_thousands(i64::from(n));
        // Of two sums the bigger one waits, in thousands of credits.
        let paid = |topic, credits: i64, weight| Note { value: u32::try_from(credits / 1000).unwrap_or(0), ..Note::new(topic, money(credits), weight, now) };
        let (topic, fact, weight) = match moment {
            Moment::Sold(n) => return paid(Topic::Sold, *n, WORK),
            Moment::BestSale(n) => return paid(Topic::BestSale, *n, FIND),
            Moment::OreSold(n) => return paid(Topic::OreSold, *n, WORK),
            Moment::BigBounty(n) => return paid(Topic::BigBounty, *n, FIND),
            Moment::BigThargoid(n) => return paid(Topic::BigThargoid, *n, FIND),
            Moment::Vouchers(n) => return paid(Topic::Vouchers, *n, WORK),
            Moment::Target(n) => return paid(Topic::Target, *n, WORK),
            Moment::DataSold(n) => return paid(Topic::DataSold, *n, WORK),
            Moment::SamplesSold(n) => return paid(Topic::SamplesSold, *n, WORK),
            Moment::Delivered(1) => (Topic::Delivered, "one tonne".to_string(), WORK),
            Moment::Delivered(n) => (Topic::Delivered, format!("{} tonnes", thousands(*n)), WORK),
            Moment::Massacre(kills) => return Note { value: *kills, ..Note::new(Topic::Massacre, kills.to_string(), WORK, now) },
            Moment::Motherlode(what) => (Topic::Motherlode, what.clone(), FIND),
            Moment::RichRock(share) => (Topic::RichRock, share.clone(), FIND),
            Moment::Cracked => (Topic::Cracked, String::new(), WORK),
            Moment::FootMission => (Topic::FootMission, String::new(), WORK),
            Moment::NewFor(trade) => (Topic::NewFor(*trade), String::new(), NEW_FOR),
            Moment::EngineerUnlocked(name) => (Topic::EngineerUnlocked, name.clone(), FIRST),
            Moment::EngineerBest(name) => (Topic::EngineerBest, name.clone(), FIRST),
            // Before an effect put on in the same visit.
            Moment::UpgradeFinished(module) => return Note { value: 1, ..Note::new(Topic::UpgradeFinished, module.clone(), WORK, now) },
            Moment::EffectApplied(module) => (Topic::EffectApplied, module.clone(), WORK),
            Moment::Special(s) => {
                let weight = if s.kind == Kind::HeavyLanding { FIRST } else { PLANET };
                return Note { planet: Some(s.clone()), body: s.body.clone(), burst: true, ..Note::new(Topic::Special(s.kind), s.fact.clone(), weight, now) };
            }
            Moment::Find(f) => return Note { body: f.body.clone(), value: f.value, more: f.more.clone(), ..Note::new(f.topic, f.fact.clone(), FIND, now) },
            Moment::Mapped { body, probes, more } => {
                return Note { body: body.clone(), more: more.clone(), ..Note::new(Topic::Mapped, chronicle::probes_in_words(*probes), WORK, now) };
            }
            Moment::SystemDone { bodies, new } => {
                let note = match new {
                    Some(new) if new == bodies => Note::new(Topic::SystemAllNew, thousands(*bodies), WORK, now),
                    Some(new) => Note::new(Topic::SystemDone, format!("{new} of {bodies}"), WORK, now),
                    None => Note::new(Topic::SystemDone, String::new(), WORK, now),
                };
                // A star alone is no system to speak of; nothing new, or nobody knows: the face only.
                // In unknown space nearly every system is new: only a big one stays news.
                return Note { routine: *bodies < SYSTEM_WORTH || new.is_none_or(|n| n == 0), fades: *bodies < BIG_SYSTEM, ..note };
            }
            // Before any planet but the best: the next system's scans come soon after.
            Moment::Visited { body, done } => return Note { body: body.clone(), value: 35, ..Note::new(Topic::Visit, done.clone(), FIND, now) },
            Moment::Sampled(species) => (Topic::Sampled, species.clone(), WORK),
            Moment::Codex(species) => (Topic::Codex, species.clone(), WORK),
            Moment::FirstLanding => (Topic::Landing, String::new(), ONCE),
            Moment::FirstFootfall => (Topic::Footfall, String::new(), ONCE),
            Moment::FirstDiscovery => (Topic::Discovery, String::new(), ONCE),
            Moment::FirstMapping => (Topic::Mapping, String::new(), ONCE),
            Moment::Rank(name, _) => (Topic::Rank, name.clone(), ONCE),
            Moment::FirstRung(name) => (Topic::FirstRung, name.clone(), ONCE),
            Moment::HomeGround => (Topic::HomeGround, String::new(), COMMENTARY),
            Moment::RivalGround(holder) => (Topic::RivalGround, holder.clone(), COMMENTARY),
            Moment::Stronghold => (Topic::Stronghold, String::new(), FIND),
            Moment::Slipping => (Topic::Slipping, String::new(), FIND),
            Moment::PowerRank(rank) => return Note { value: *rank, ..Note::new(Topic::PowerRank, format!("rank {rank}"), FIRST, now) },
            Moment::Pledged(power) => (Topic::Pledged, power.clone(), RARE),
            Moment::LeftPower => (Topic::LeftPower, String::new(), RARE),
            Moment::FarFromSol(ly) => (Topic::FarFromSol, thousands(*ly), RARE),
            Moment::FirstStar(kind) => match kind.as_str() {
                "neutron star" => (Topic::NeutronStar, String::new(), RARE),
                "black hole" => (Topic::BlackHole, String::new(), RARE),
                k => (Topic::Star, kind.clone(), if k.starts_with("class ") { FIRST } else { RARE }),
            },
            Moment::FirstPlanet(kind) => match kind.as_str() {
                "Earth-like world" => (Topic::EarthLike, String::new(), RARE),
                k => (Topic::Planet, kind.clone(), if k.ends_with(" world") || k.contains("life") { RARE } else { FIRST }),
            },
            Moment::JumpRecord(ly) => (Topic::JumpRecord, format!("{:.0}", ly.floor()), FIRST),
            Moment::StarExit => (Topic::StarExit, String::new(), COMMENTARY),
            Moment::NeutronBoost => (Topic::NeutronBoost, String::new(), COMMENTARY),
            Moment::Rebuy => (Topic::Rebuy, String::new(), COMMENTARY),
            Moment::ShipBought(ship) => (Topic::ShipBought, ship.clone(), COMMENTARY),
            Moment::LongTrip(jumps) => (Topic::LongTrip, jumps.to_string(), COMMENTARY),
            // Never waits here: it has a slot of its own ([`Tale`]).
            Moment::Met(_) => return Note { routine: true, ..Note::new(Topic::Lore, String::new(), COMMENTARY, now) },
        };
        Note::new(topic, fact, weight, now)
    }
}

/// Something Cuppy knows of was met and is still to be told of. Which fact is chosen when it is told.
#[derive(Clone, Debug)]
struct Tale {
    met: Encounter,
    born: Instant,
    /// A feeling of Cuppy's own at a Guardian site.
    own: bool,
}

impl Tale {
    /// It goes before a find: the first visit to a great landmark, or a feeling.
    fn is_great(&self) -> bool {
        self.own || self.met.first && self.met.subjects.iter().any(|s| s.great)
    }

    /// What it is about has been left behind.
    fn is_over(&self, now: Instant, f: &Flight) -> bool {
        let age = now.duration_since(self.born);
        // The two readers of the journal may be a moment apart.
        let left = age >= secs(5) && (f.jumping || (f.supercruise && self.met.place == chronicle::Place::Spot));
        left || age > if self.own && self.met.place == chronicle::Place::Thing { OWN_FRESH } else { TALE_FRESH }
    }

    /// Whether it takes the place of `other`: the newer one does, but a thing gives way to a place,
    /// and everything to a landmark.
    fn wins(&self, other: &Tale) -> bool {
        let rank = |t: &Tale| (t.is_great(), t.met.place != chronicle::Place::Thing);
        rank(self) >= rank(other)
    }
}

/// A system with fewer bodies is not worth a word when it is scanned completely; one with this
/// many is worth one however many came before it.
const SYSTEM_WORTH: u32 = 3;
const BIG_SYSTEM: u32 = 20;

/// Whether something of this topic that `happened` then is old news ([`Note::is_old`]).
fn is_old(topic: Topic, happened: Instant, now: Instant, down: bool) -> bool {
    let small = matches!(topic, Topic::Mapped | Topic::Sampled | Topic::Codex);
    small && now.duration_since(happened) > SMALL_FRESH || down && matches!(topic, Topic::Mapped | Topic::Life)
}

/// What Cuppy makes of a special planet, and how strongly.
fn planet_face(kind: Kind) -> (Mood, f32) {
    match kind {
        // Worried, not Alert: spikes are for what happens now, and nobody is landing yet.
        Kind::HeavyLanding => (Mood::Worried, 0.6),
        Kind::EarthLike | Kind::RareClass | Kind::RingedLanding => (Mood::Happy, 0.5),
        _ => (Mood::Thinking, 0.6),
    }
}

/// The mood a topic's line comes with, for the list of lines.
#[cfg(test)]
pub(super) fn mood_of(topic: Topic) -> Mood {
    if let Some(w) = Warning::ALL.into_iter().find(|w| w.topic() == topic) {
        return w.face().0;
    }
    let weight = match topic {
        Topic::Asleep => return Mood::Asleep,
        Topic::Remark | Topic::Habit => return Mood::Idle,
        Topic::Trip | Topic::Tally => return TRIP_FACE.0,
        Topic::NewFor(_) => NEW_FOR,
        Topic::BestSale | Topic::Motherlode | Topic::RichRock | Topic::BigBounty | Topic::BigThargoid => FIND,
        t if t.is_trade_work() => WORK,
        Topic::StarExit | Topic::NeutronBoost | Topic::Rebuy | Topic::ShipBought | Topic::LongTrip | Topic::HomeGround | Topic::RivalGround => COMMENTARY,
        Topic::Stronghold => FIND,
        Topic::NewWorld | Topic::Life | Topic::Visit => FIND,
        Topic::SystemAllNew | Topic::SystemDone | Topic::Mapped | Topic::Sampled | Topic::Codex | Topic::UpgradeFinished | Topic::EffectApplied | Topic::MaterialsReady => WORK,
        _ => FIRST,
    };
    Note::new(topic, String::new(), weight, Instant::now()).mood
}

/// The face of a note of the session or the leg so far: mood, strength, how long.
const TRIP_FACE: (Mood, f32, Duration) = (Mood::Happy, 0.3, secs(10));

/// A line that went off the screen before it could be read.
struct Cut {
    line: String,
    topic: Topic,
    at: Instant,
    /// What it was made of, to say it in other words; `None`: these words are the only ones.
    of: Option<Told>,
    /// The mood it came with, and how strong.
    face: Option<(Mood, f32)>,
}

/// What a line was made of: its fact, its planet, and what else was known.
type Told = (String, String, More);

/// What Cuppy does now.
#[derive(Clone, Debug, PartialEq)]
pub struct Thought {
    pub mood: Mood,
    pub strength: f32,
    /// A line to say from now on.
    pub line: Option<String>,
}

pub struct Brain {
    /// When it first saw the commander in the game: the first remark counts from there.
    awake: Option<Instant>,
    /// The last [`Brain::step`], and whether nobody saw Cuppy then.
    looked: Option<Instant>,
    hidden: bool,
    /// From when on Cuppy is back on the screen and may speak.
    back: Option<Instant>,
    /// What happened while nobody saw Cuppy, the weightiest first: told one after another afterwards.
    saved: Vec<Note>,
    /// How much silence that time out of sight has left to pay with.
    silence: Duration,
    /// The last line's text while its bubble stands, and the line that went off the screen unread.
    last_words: String,
    last_told: Option<Told>,
    cut: Option<Cut>,
    /// The ship or the lander is off the ground, and since when it is down.
    aloft: bool,
    down: Option<Instant>,
    last_line: Option<Instant>,
    /// Until when the last line's bubble stands, and whose warning it is.
    bubble: Option<(Instant, Option<Warning>)>,
    /// The player's reading time, as of the last [`Brain::step`]: how long a bubble stands.
    reading: CuppyReading,
    incidents: [Incident; 4],
    /// Moments of the chronicle already heard.
    heard: u64,
    waiting: Option<Note>,
    /// What was met and may be told of, and how many other lines there were since the last one told.
    tale: Option<Tale>,
    since_lore: u32,
    /// When the last tale was told, until it has taken another line's room.
    owes: Option<Instant>,
    /// The weightiest line about an engineer's work at this stop.
    bench: Option<Weight>,
    /// What it had a feeling about, and when.
    felt: Vec<(&'static str, Instant)>,
    /// The bodies scanned so far, and when the last one was.
    scans: (u64, Option<Instant>),
    /// A milestone's or a commentary's mood: which, how strong, until when.
    face: Option<(Mood, f32, Instant)>,
    /// The commander whose credits are followed, and the most they had.
    purse: Option<(String, i64)>,
    /// The count of [`Flight::complete`] told of; what was before Cuppy looked is no news.
    complete: Option<u64>,
    /// Supercruise with nothing happening since then.
    quiet_cruise: Option<Instant>,
    asleep: bool,
    /// The last `Status.json` seen, and when.
    life: Option<(u64, Instant)>,
    /// Which variant of a topic comes next.
    turns: Turns,
    /// Whom it talks to, as of the last [`Brain::step`].
    who: Who,
    /// What the last line was about, and which variant it was.
    topic: Option<Topic>,
    variant: Option<&'static Variant>,
    /// The fact it told, where it was one about the galaxy.
    fact: Option<&'static Fact>,
    /// The leg when its last note was said.
    leg_told: Leg,
    /// Which session it is, how big its work was when last told, and whether a habit was.
    session: (u32, u32, bool),
}

impl Brain {
    /// `seed` picks which variant of a topic comes first, so a restart doesn't begin with
    /// the same words every time.
    pub fn new(seed: usize) -> Brain {
        Brain {
            awake: None,
            looked: None,
            hidden: false,
            back: None,
            saved: Vec::new(),
            silence: Duration::ZERO,
            last_words: String::new(),
            last_told: None,
            cut: None,
            aloft: false,
            down: None,
            last_line: None,
            bubble: None,
            reading: CuppyReading::Normal,
            incidents: Default::default(),
            heard: 0,
            waiting: None,
            tale: None,
            since_lore: LORE_SHARE,
            owes: None,
            bench: None,
            felt: Vec::new(),
            scans: (0, None),
            face: None,
            purse: None,
            complete: None,
            quiet_cruise: None,
            asleep: false,
            life: None,
            turns: Turns::new(seed),
            who: Who::default(),
            topic: None,
            variant: None,
            fact: None,
            leg_told: Leg::default(),
            session: (0, 0, false),
        }
    }

    /// What was said before EDCAS started: the names of the variants, the newest last.
    pub fn remember(&mut self, said: &[String]) {
        self.turns.remember(said);
    }

    /// What the last line was about, for the log.
    pub fn topic(&self) -> Option<Topic> {
        self.topic
    }

    /// Which variant the last line was.
    pub fn variant(&self) -> Option<&'static Variant> {
        self.variant
    }

    /// What the last line told of the galaxy: from now on it counts as told.
    pub fn fact(&self) -> Option<&'static Fact> {
        self.fact
    }

    /// The game gave a sign of life just now: it runs, and is not paused.
    pub fn alive(&self, now: Instant) -> bool {
        self.life.is_some_and(|(_, at)| now.duration_since(at) <= SIGN_OF_LIFE)
    }

    /// Takes a round number of the time together as a milestone to tell of. `false`: one as
    /// good waits already, ask again later.
    pub fn offer(&mut self, now: Instant, mark: &Mark) -> bool {
        // Under the firsts of a life: a round number is as true twenty minutes later, a new
        // player's first class K star wants its moment now.
        let note = Note::new(mark.topic, mark.fact.clone(), PLANET, now);
        if self.hidden {
            self.save(note, false);
            return true;
        }
        if self.waiting.as_ref().is_some_and(|w| w.weight >= note.weight) {
            return false;
        }
        self.waiting = Some(note);
        self.wake(now);
        true
    }

    /// Looks at the state of things at `now`. Called a few times a second. `told`: the facts about the
    /// galaxy that were told already, by their names.
    pub fn step(&mut self, now: Instant, wishes: CuppySettings, f: &Flight, past: &Chronicle, who: &Who, told: &BTreeSet<String>) -> Thought {
        let talk = wishes.talk;
        self.reading = wishes.reading;
        if self.who != *who {
            self.who = who.clone();
        }
        let since = self.looked.replace(now).map_or(Duration::ZERO, |t| now.duration_since(t));
        let was_hidden = std::mem::replace(&mut self.hidden, f.live && f.hides_cuppy(wishes.in_hud));
        if self.hidden {
            self.back = Some(now + if f.away { BOARDING } else { BACK });
            if !was_hidden {
                // The game's own word comes late: the moment itself counts.
                self.vanish(now, if f.drawn.is_some() { BLINK } else { Duration::ZERO });
            }
        }
        if self.hidden {
            self.silence = (self.silence + since).min(SAVED_MOST as u32 * gap(talk).unwrap_or_default());
        }
        // On the screen, and has been for a moment.
        let seen = self.back.is_none_or(|t| now >= t);
        if !seen {
            self.keep(since);
        }
        self.listen(now, &wishes, f, past, told);
        self.saved.truncate(if gap(talk).is_some() { SAVED_MOST } else { 0 });
        self.saved.retain(|n| now.duration_since(n.born) <= n.fresh);
        if !f.live {
            // At the main menu or with the game closed: nobody to talk to.
            self.quiet_cruise = None;
            self.asleep = false;
            return Thought { mood: if past.loaded { Mood::Idle } else { Mood::Thinking }, strength: 0.6, line: None };
        }
        self.awake.get_or_insert(now);
        if self.life.is_none_or(|(seq, _)| seq != f.seq) {
            self.life = Some((f.seq, now));
        }

        if !seen {
            self.quiet_cruise = None;
            self.asleep = false;
            return Thought { mood: Mood::Idle, strength: 0.6, line: None };
        }

        let settling = self.touches_down(now, f);
        let mut line = self.warn(now, talk, f, past.hull());
        let alarm = Warning::ALL.into_iter().zip(self.incidents).find(|(_, i)| i.face_until.is_some_and(|t| t > now)).map(|(w, _)| w);
        if alarm.is_none() && !f.busy && !settling {
            line = line
                .or_else(|| self.say_again(now))
                .or_else(|| self.tell(now, talk, told, true))
                .or_else(|| self.catch_up(now, talk))
                .or_else(|| self.remark_on_note(now, talk))
                .or_else(|| self.tell(now, talk, told, false));
        }
        if self.waiting.as_ref().is_some_and(|n| now.duration_since(n.born) > n.fresh) {
            self.waiting = None;
        }
        let face = self.face.filter(|(_, _, until)| *until > now && !f.busy);
        line = line.or_else(|| self.doze(now, talk, f, past, settling || alarm.is_some() || face.is_some() || line_is_up(&self.bubble, now)));
        // A note of the leg brings its face along.
        let face = self.face.filter(|(_, _, until)| *until > now && !f.busy);

        let (mood, strength) = match (alarm, face) {
            (Some(w), _) => (w.face().0, w.face().1),
            (None, Some((mood, strength, _))) => (mood, strength),
            (None, None) if !past.loaded => (Mood::Thinking, 0.6),
            (None, None) if self.asleep => (Mood::Asleep, 0.6),
            // Among its own: uneasy near a Sentinel, else lost in thought.
            (None, None) if past.at_guardians() => (if f.danger { Mood::Worried } else { Mood::Thinking }, 0.5),
            (None, None) => (Mood::Idle, 0.6),
        };
        Thought { mood, strength, line }
    }

    /// Whether the ship came down a moment ago. Boarding one that stands there is no touchdown.
    fn touches_down(&mut self, now: Instant, f: &Flight) -> bool {
        if !f.landed || f.on_foot {
            self.aloft = !f.on_foot;
            self.down = None;
        } else if std::mem::take(&mut self.aloft) {
            self.down = Some(now);
        }
        self.down.is_some_and(|t| now.duration_since(t) < TOUCHDOWN)
    }

    /// Cuppy went off the screen, `late` ago: a line whose bubble was cut off is said again later, and what
    /// waits for its turn is saved with what happens from now on.
    fn vanish(&mut self, now: Instant, late: Duration) {
        if self.bubble.is_some_and(|(until, warning)| warning.is_none() && now + FADES < until + late) {
            self.bubble = None;
            let face = self.face.filter(|(_, _, until)| *until > now).map(|(mood, strength, _)| (mood, strength));
            self.cut = self.topic.map(|topic| Cut { line: std::mem::take(&mut self.last_words), topic, at: now, of: self.last_told.take(), face });
        }
        if let Some(note) = self.waiting.take() {
            self.save(note, true);
        }
    }

    /// Whether the line said last went off the screen unread: its bubble is not to come back half-way.
    pub fn was_cut_short(&self) -> bool {
        self.cut.is_some()
    }

    /// Keeps `note` until somebody sees Cuppy again. Of two that one line does for, the one that
    /// would win the moment.
    fn save(&mut self, note: Note, waited: bool) {
        if note.routine {
            return;
        }
        if let Some(i) = self.saved.iter().position(|n| n.is_one_with(&note)) {
            if !note.wins(&self.saved[i]) {
                return;
            }
            self.saved.remove(i);
        }
        let place = self.saved.iter().position(|n| n.weight < note.weight).unwrap_or(self.saved.len());
        // (What only waited for its turn when Cuppy went off the screen stays news as long as it would have.)
        let fresh = if note.passes() || waited { note.fresh } else { note.fresh.max(SAVED_FRESH) };
        self.saved.insert(place, Note { fresh, ..note });
    }

    /// Nobody sees Cuppy now: what waits gets no older, unless it is about this very moment.
    fn keep(&mut self, time: Duration) {
        let saved = self.saved.iter_mut().filter(|n| !n.passes()).map(|n| &mut n.born);
        for born in saved.chain(self.tale.iter_mut().map(|t| &mut t.born)) {
            *born += time;
        }
    }

    /// The line that went off the screen before it could be read, once more: with its face, and in other words
    /// where there are some, as its beginning may have been read.
    fn say_again(&mut self, now: Instant) -> Option<String> {
        let Cut { line, topic, of, face, .. } = self.cut.take()?;
        self.face = face.map(|(mood, strength)| (mood, strength, now + secs(12)));
        if let Some(again) = of.and_then(|(fact, body, more)| self.say_of(now, topic, &fact, &body, &more, None)) {
            return Some(again);
        }
        (self.topic, self.fact) = (Some(topic), None);
        self.show(now, &line, None);
        Some(line)
    }

    /// What happened while nobody saw Cuppy, one thing at a time.
    fn catch_up(&mut self, now: Instant, talk: CuppyTalk) -> Option<String> {
        let scanning = self.is_scanning(now);
        let next = self.saved.iter().position(|n| !(n.burst && scanning))?;
        let gap = self.saved[next].gap(talk)?;
        // What just happened goes first when it is more.
        if self.waiting.as_ref().is_some_and(|w| !w.routine && w.weight > self.saved[next].weight) {
            return None;
        }
        if self.last_line.is_some_and(|t| now.duration_since(t) < gap) {
            if self.silence < gap || self.bubble.is_some_and(|(until, _)| now < until + SAVED_PAUSE) {
                return None;
            }
            self.silence -= gap;
        }
        let note = self.saved.remove(next);
        self.face = Some((note.mood, note.strength, now + note.hold));
        if note.topic.is_of_workshop() {
            self.bench = self.bench.max(Some(note.weight));
        }
        self.wake(now);
        self.say_of(now, note.topic, &note.fact, &note.body, &note.more, None)
    }

    /// Bodies are being scanned one after another.
    fn is_scanning(&self, now: Instant) -> bool {
        self.scans.1.is_some_and(|t| now.duration_since(t) < SCANS_SETTLE)
    }

    /// Takes in what happened since the last look: of several things the weightiest waits,
    /// of equals the newest (of special planets the rarest).
    fn listen(&mut self, now: Instant, wishes: &CuppySettings, f: &Flight, past: &Chronicle, told: &BTreeSet<String>) {
        let planets = wishes.special_planets;
        if !past.loaded {
            return;
        }
        if self.scans.0 != past.scans() {
            self.scans = (past.scans(), Some(now));
        }
        // The next system has planets of its own, and another holder. (The two readers of the journal may be a moment
        // apart: a note that came with the arrival isn't of the system left behind.)
        let stays = |n: &Note| (planets && !f.jumping || n.planet.is_none()) && !(f.jumping && n.topic.is_of_this_system() && now.duration_since(n.born) >= secs(5));
        self.waiting = self.waiting.take().filter(stays);
        self.saved.retain(stays);
        if f.jumping {
            // From the next system on "planet 3" would be one there.
            for n in self.waiting.iter_mut().chain(&mut self.saved).filter(|n| !n.system.is_empty()) {
                n.body = format!("{} in {}", n.body, std::mem::take(&mut n.system));
            }
            self.cut = self.cut.take().filter(|c| !c.topic.names_body() && !c.topic.is_of_this_system());
        }
        self.cut = self.cut.take().filter(|c| now.duration_since(c.at) < if matches!(c.topic, Topic::StarExit | Topic::NeutronBoost) { secs(20) } else { SAVED_FRESH });
        // Another commander sits down: what is saved up isn't theirs.
        if f.live && self.purse.as_ref().is_some_and(|(who, _)| *who != f.commander) {
            self.saved.clear();
            self.cut = None;
        }
        if f.supercruise || f.jumping {
            self.bench = None;
        }
        // What waits of a planet that will be summed up is no news of its own any more.
        let summed_up = |t: Topic| past.is_visiting() && matches!(t, Topic::Mapped | Topic::Sampled | Topic::Codex);
        let down = f.landed || f.on_foot;
        self.waiting = self.waiting.take().filter(|n| !summed_up(n.topic) && !n.is_old(now, down));
        self.saved.retain(|n| !summed_up(n.topic) && !n.is_old(now, down));
        self.cut = self.cut.take().filter(|c| !summed_up(c.topic) && !is_old(c.topic, c.at, now, down));
        let bench = self.bench;
        self.tale = self.tale.take().filter(|t| wishes.lore && !t.is_over(now, f) && !(bench.is_some() && t.met.is_of_an_engineer()));
        let met = past.since(self.heard).filter_map(|m| if let Moment::Met(met) = m { Some(met.clone()) } else { None });
        // Who attacks at a Guardian site is a Sentinel. Begun anew while it goes on, so it is told of afterwards.
        let sentinel = (f.live && f.danger && past.at_guardians()).then(|| Encounter::of(Met::Kin(Kin::Sentinel)));
        for met in met.chain(sentinel).filter(|met| wishes.lore && !(bench.is_some() && met.is_of_an_engineer())) {
            let Some(fact) = self.untold(now, &met, told) else { continue };
            let tale = Tale { own: fact.sort == Sort::Own, met, born: now };
            if self.tale.as_ref().is_none_or(|t| tale.wins(t)) {
                self.tale = Some(tale);
            }
        }
        let heard = past
            .since(self.heard)
            .filter(|m| planets && !f.jumping || !matches!(m, Moment::Special(_)))
            .filter(|m| wishes.side || !m.is_of_side())
            .filter(|m| !matches!(m, Moment::Met(_)));
        let mut notes: Vec<Note> = heard
            .map(|m| {
                let mut note = Note::of(m, now);
                // A rank in a navy, for somebody who took one of the two sides.
                note.topic = match (m, self.who.side) {
                    (Moment::Rank(_, Some(navy)), Some(side)) if *navy == side => Topic::OwnNavy,
                    (Moment::Rank(_, Some(_)), Some(Side::Empire | Side::Federation)) => Topic::OtherNavy,
                    _ => note.topic,
                };
                if note.topic.names_body() {
                    note.system = past.system().to_string();
                }
                let worth = if matches!(note.topic, Topic::HomeGround | Topic::RivalGround) { worth_a_word_of_ground } else { worth_a_word };
                let said = note.topic.is_of_workshop() && bench.is_some_and(|b| b >= note.weight);
                Note { routine: note.routine || said || summed_up(note.topic) || (note.fades && !worth(past.times(m))), ..note }
            })
            .collect();
        self.heard = past.count();
        notes.extend(self.count_credits(now, f, past));
        if self.complete.replace(f.complete.0).is_some_and(|told| told != f.complete.0) {
            notes.push(Note::new(Topic::MaterialsReady, f.complete.1.clone(), WORK, now));
        }
        if !notes.is_empty() {
            self.wake(now);
        }
        for note in notes {
            // One line does for what was saved up and what comes just after.
            if self.hidden || (!note.routine && self.saved.iter().any(|s| s.is_one_with(&note))) {
                self.save(note, false);
                continue;
            }
            // A trade's routine only shows on the face and doesn't cost a waiting note its line. (An
            // explorer's does, as it always did: kept too, those lines made a tenth more an hour.)
            if note.routine && (note.topic.is_trade_work() || note.topic.is_of_side() || note.topic.is_of_workshop() || summed_up(note.topic)) && self.waiting.as_ref().is_some_and(|w| !w.routine) {
                self.face = Some((note.mood, note.strength, now + note.hold));
                continue;
            }
            if self.waiting.as_ref().is_none_or(|w| note.wins(w)) {
                self.waiting = Some(note);
            }
        }
    }

    /// A threshold of credits crossed while looking on. What the commander had when first
    /// seen, or at any login of the past, is no news.
    fn count_credits(&mut self, now: Instant, f: &Flight, past: &Chronicle) -> Option<Note> {
        let balance = f.balance.filter(|_| f.live && !f.commander.is_empty())?;
        let before = match &self.purse {
            Some((who, most)) if *who == f.commander => *most,
            _ => balance.max(past.credits(&f.commander)),
        };
        self.purse = Some((f.commander.clone(), before.max(balance)));
        let (_, words) = CREDITS.iter().rev().find(|(mark, _)| before < *mark && *mark <= balance)?;
        Some(Note::new(Topic::Credits, words.to_string(), ONCE, now))
    }

    fn warn(&mut self, now: Instant, talk: CuppyTalk, f: &Flight, hull: Option<f32>) -> Option<String> {
        let mut due = None;
        for (w, i) in Warning::ALL.into_iter().zip(&mut self.incidents) {
            if w.over(f, hull) {
                if now.duration_since(*i.over_since.get_or_insert(now)) >= w.settle() {
                    i.told = false;
                }
            } else {
                i.over_since = None;
            }
            if !w.on(f, hull) {
                continue;
            }
            let (_, _, hold, while_on) = w.face();
            if while_on {
                i.face_until = Some(now + hold);
            }
            if due.is_none() && !i.told && i.last.is_none_or(|t| now.duration_since(t) >= w.cooldown(i.times, talk)) {
                due = Some(w);
            }
        }
        let w = due?;
        // Only a more urgent warning cuts another one's bubble short.
        if let Some((until, Some(showing))) = self.bubble {
            if until > now && showing as u8 <= w as u8 {
                return None;
            }
        }
        let (_, _, hold, _) = w.face();
        let times = self.incidents[w as usize].times + 1;
        self.incidents[w as usize] = Incident { told: true, times, last: Some(now), face_until: Some(now + hold), ..self.incidents[w as usize] };
        self.wake(now);
        if times > JOKES && self.incidents[w as usize].plain.is_none_or(|t| now.duration_since(t) >= PLAIN_RESTS) {
            self.incidents[w as usize].plain = Some(now);
            let plain = lines::PLAIN.iter().find(|(t, _)| *t == w.topic()).map(|(_, all)| *all)?;
            let plain = self.turns.next(now, plain, &self.who, "", &More::default())?;
            return Some(self.put(now, w.topic(), plain, "", "", Some(w)));
        }
        self.say(now, w.topic(), "", "", Some(w))
    }

    /// The waiting milestone or commentary: its mood at once, its line when the gap allows.
    fn remark_on_note(&mut self, now: Instant, talk: CuppyTalk) -> Option<String> {
        let mut note = self.waiting.take()?;
        if now.duration_since(note.born) > note.fresh {
            return None;
        }
        let scanning = self.is_scanning(now) && now.duration_since(note.born) < SCANS_MOST;
        if (note.burst && scanning) || (note.sum && now.duration_since(note.born) < SUM_SETTLES) {
            self.waiting = Some(note);
            return None;
        }
        let face = (note.mood, note.strength, now + note.hold);
        if !note.shown {
            note.shown = true;
            self.face = Some(face);
        }
        if note.routine {
            return None;
        }
        let open = note.gap(talk).is_some_and(|g| self.last_line.is_none_or(|t| now.duration_since(t) >= g));
        if !open || line_is_up(&self.bubble, now) {
            self.waiting = Some(note);
            return None;
        }
        // An hour isn't to hold more lines for the tales: the next ordinary one only shows on the face.
        if note.weight <= FIND && self.owes.take().is_some_and(|t| now.duration_since(t) < TALE_OWES) {
            return None;
        }
        // The face again, so it goes with the words when they had to wait.
        self.face = Some(face);
        if note.topic.is_of_workshop() {
            self.bench = self.bench.max(Some(note.weight));
        }
        self.say_of(now, note.topic, &note.fact, &note.body, &note.more, None)
    }

    /// What is left to tell of `met`; its own feelings only while they aren't resting.
    fn untold(&self, now: Instant, met: &Encounter, told: &BTreeSet<String>) -> Option<&'static Fact> {
        let rests = |s: &Subject| self.felt.iter().any(|(who, at)| now.duration_since(*at) < if *who == s.name { lines::TINT_RESTS } else { OWN_RESTS });
        lore::untold(met.subjects.iter().filter(|s| !s.is_own() || !rests(s)), told, &self.who)
    }

    /// What Cuppy knows of the place or the thing met; `great`: only of a landmark seen for the first
    /// time, or a feeling of its own.
    fn tell(&mut self, now: Instant, talk: CuppyTalk, told: &BTreeSet<String>, great: bool) -> Option<String> {
        let tale = self.tale.as_ref()?;
        if now.duration_since(tale.born) < TALE_WAITS || line_is_up(&self.bubble, now) {
            return None;
        }
        let gap = gap(talk)?;
        let silent = |g: Duration| self.last_line.is_none_or(|t| now.duration_since(t) >= g);
        let turn = if great {
            tale.is_great() && silent(gap) && self.waiting.as_ref().is_none_or(|w| w.routine || w.weight <= PLANET)
        } else {
            silent(gap * 3 / 2) && self.waiting.is_none() && self.saved.is_empty() && self.since_lore >= LORE_SHARE
        };
        if !turn {
            return None;
        }
        let tale = self.tale.take()?;
        let fact = self.untold(now, &tale.met, told)?;
        if let Some(subject) = tale.met.subjects.iter().find(|s| s.is_own()).filter(|_| fact.sort == Sort::Own) {
            self.felt.retain(|(_, at)| now.duration_since(*at) < lines::TINT_RESTS);
            self.felt.push((subject.name, now));
        }
        if tale.met.is_of_an_engineer() {
            self.bench = self.bench.max(Some(WORK));
        }
        let strength = match fact.mood {
            Mood::Worried => 0.4,
            Mood::Happy => 0.5,
            _ => 0.6,
        };
        self.face = Some((fact.mood, strength, now + secs(12)));
        self.wake(now);
        let line = self.put(now, Topic::Lore, fact.line(&self.who), "", "", None);
        self.fact = Some(fact);
        // (The great ones are few in a life and cost nobody a find.)
        self.owes = Some(now).filter(|_| !tale.is_great());
        // A feeling is no lecture: for the share it is a line like any other.
        if fact.sort != Sort::Own {
            self.since_lore = 0;
        }
        Some(line)
    }

    /// A long silence: falling asleep on a long supercruise, a note of the session's work or of
    /// the leg so far, a remark about a habit or about nothing.
    fn doze(&mut self, now: Instant, talk: CuppyTalk, f: &Flight, past: &Chronicle, occupied: bool) -> Option<String> {
        let leg = past.leg();
        let (session, number) = past.session();
        if self.session.0 != number {
            self.session = (number, 0, false);
        }
        if !f.supercruise || f.jumping {
            self.quiet_cruise = None;
            self.asleep = false;
        } else if now.duration_since(*self.quiet_cruise.get_or_insert(now)) < SLEEP_AFTER {
            self.asleep = false;
        }
        // Among its own it makes no small talk.
        if occupied || f.busy || past.at_guardians() {
            return None;
        }
        let silence = now.duration_since(self.last_line.or(self.awake).unwrap_or(now));
        let may_talk = remark_gap(talk).is_some_and(|g| silence >= g);
        // Falling asleep happens once a cruise, and ten quiet minutes are behind it: the remark's long
        // silence on top meant it was never said.
        let may_yawn = gap(talk).is_some_and(|g| silence >= g * 3 / 2);
        if self.asleep {
            return None;
        }
        if self.quiet_cruise.is_some_and(|t| now.duration_since(t) >= SLEEP_AFTER) {
            self.asleep = true;
            return may_yawn.then(|| self.say(now, Topic::Asleep, "", "", None)).flatten();
        }
        // A new leg began at a station.
        if leg.jumps < self.leg_told.jumps || leg.bodies < self.leg_told.bodies {
            self.leg_told = Leg::default();
        }
        if session.size() >= self.session.1 + TALLY_GROWS.max(self.session.1 / 2) && trip_gap(talk).is_some_and(|g| silence >= g) && self.alive(now) {
            self.session.1 = session.size();
            self.face = Some((TRIP_FACE.0, TRIP_FACE.1, now + TRIP_FACE.2));
            return self.say(now, Topic::Tally, &session.in_words(), "", None);
        }
        let grown = leg.jumps >= self.leg_told.jumps + TRIP_JUMPS || leg.bodies >= self.leg_told.bodies + TRIP_BODIES;
        if grown && trip_gap(talk).is_some_and(|g| silence >= g) && self.alive(now) {
            self.leg_told = leg;
            self.face = Some((TRIP_FACE.0, TRIP_FACE.1, now + TRIP_FACE.2));
            return self.say(now, Topic::Trip, &leg.in_words(), "", None);
        }
        if !may_talk || !self.alive(now) {
            return None;
        }
        self.wake(now);
        // Once a session what it noticed about them, if anything.
        if !self.session.2 {
            // Not of the engineers' when that was just the talk.
            let who = Who { habits: if self.bench.is_some() { self.who.habits.without(Habit::Tinkerer) } else { self.who.habits }, ..self.who.clone() };
            if let Some(variant) = self.turns.next(now, lines::variants(Topic::Habit), &who, "", &More::default()) {
                self.session.2 = true;
                if variant.when.contains(&Cond::Habit(Habit::Tinkerer)) {
                    self.bench = self.bench.max(Some(WORK));
                }
                return Some(self.put(now, Topic::Habit, variant, "", "", None));
            }
        }
        self.say(now, Topic::Remark, "", "", None)
    }

    /// Something happened: a long supercruise counts as quiet from here on again.
    fn wake(&mut self, now: Instant) {
        self.asleep = false;
        if let Some(since) = &mut self.quiet_cruise {
            *since = now;
        }
    }

    /// The topic's next variant that fits whoever listens; `None`: none does.
    fn say(&mut self, now: Instant, topic: Topic, fact: &str, body: &str, warning: Option<Warning>) -> Option<String> {
        self.say_of(now, topic, fact, body, &More::default(), warning)
    }

    /// The same of a moment of which more is known than its fact.
    fn say_of(&mut self, now: Instant, topic: Topic, fact: &str, body: &str, more: &More, warning: Option<Warning>) -> Option<String> {
        let variant = self.turns.next(now, lines::variants(topic), &self.who, fact, more)?;
        let line = self.spell(now, topic, variant, (fact, body, more), warning);
        self.last_told = Some((fact.to_string(), body.to_string(), more.clone()));
        Some(line)
    }

    fn put(&mut self, now: Instant, topic: Topic, variant: &'static Variant, fact: &str, body: &str, warning: Option<Warning>) -> String {
        self.spell(now, topic, variant, (fact, body, &More::default()), warning)
    }

    fn spell(&mut self, now: Instant, topic: Topic, variant: &'static Variant, (fact, body, more): (&str, &str, &More), warning: Option<Warning>) -> String {
        let line = lines::fill(variant.text, fact, body, more);
        self.topic = Some(topic);
        self.variant = Some(variant);
        self.fact = None;
        self.since_lore += 1;
        self.show(now, &line, warning);
        line
    }

    fn show(&mut self, now: Instant, line: &str, warning: Option<Warning>) {
        self.last_line = Some(now);
        self.bubble = Some((now + bubble_time(line, self.reading), warning));
        self.last_words = line.to_string();
        self.last_told = None;
    }
}

fn line_is_up(bubble: &Option<(Instant, Option<Warning>)>, now: Instant) -> bool {
    bubble.is_some_and(|(until, _)| until > now)
}

#[cfg(test)]
mod tests {
    use super::super::chronicle::tests::{after, ev, into, world, NEW, PLEDGED, TERRAFORMABLE, WATER};
    use super::*;

    /// A brain in a game whose time the test sets, in seconds.
    struct Game {
        brain: Brain,
        start: Instant,
        talk: CuppyTalk,
        planets: bool,
        /// Cuppy stands on its own, not in the ship's HUD.
        free: bool,
        reading: CuppyReading,
        flight: Flight,
        who: Who,
        /// The facts told, as the memory keeps them.
        told: BTreeSet<String>,
        live: Vec<String>,
        past: Vec<String>,
    }

    impl Game {
        fn new(talk: CuppyTalk) -> Game {
            let flight = Flight { live: true, seq: 1, commander: "Test".into(), fuel: Some(1.0), fuel_star: Some(false), ..Flight::default() };
            Game { brain: Brain::new(0), start: Instant::now(), talk, planets: true, free: false, reading: CuppyReading::Normal, flight, who: Who::default(), told: BTreeSet::new(), live: Vec::new(), past: Vec::new() }
        }

        fn wishes(&self) -> CuppySettings {
            CuppySettings { enabled: true, talk: self.talk, special_planets: self.planets, reading: self.reading, in_hud: !self.free, ..CuppySettings::default() }
        }

        fn at(&mut self, second: u64) -> Thought {
            self.flight.seq += 1;
            let chronicle = after(&self.past, &self.live);
            let thought = self.brain.step(self.start + secs(second), self.wishes(), &self.flight, &chronicle, &self.who, &self.told);
            if thought.line.is_some() {
                self.told.extend(self.brain.fact().map(|f| f.id().to_string()));
            }
            thought
        }

        /// The topics said from one second to another, looking every second.
        fn said(&mut self, seconds: std::ops::Range<u64>) -> Vec<(u64, Topic)> {
            seconds.filter_map(|s| self.at(s).line.map(|_| (s, self.brain.topic().unwrap()))).collect()
        }

        fn knowing(mut self, family: Family, level: Level) -> Game {
            self.who.knows.set(family, level);
            self
        }

        fn happens(&mut self, event: &str, fields: &str) {
            self.live.push(ev(0, event, fields));
        }
    }

    /// Which topic a line is of, by the words around its fact.
    fn topic_of(said: &str) -> Topic {
        if lore::subjects().flat_map(|s| s.facts).flat_map(|f| f.lines).any(|v| v.text == said) {
            return Topic::Lore;
        }
        let bare = |l: &str| More::NAMES.iter().fold(l.replace("{body}", "{}"), |l, (name, _)| l.replace(name, "{}"));
        let fits = |l: &str| bare(l).split("{}").all(|part| said.contains(part));
        let plain = lines::PLAIN.iter().find(|(_, all)| all.iter().any(|v| v.text == said)).map(|(t, _)| *t);
        plain.or_else(|| lines::LINES.iter().find(|(_, all)| all.iter().any(|v| fits(v.text))).map(|(t, _)| *t)).unwrap_or_else(|| panic!("no topic says: {said}"))
    }

    #[test]
    fn complete_materials_are_told_once_and_not_those_from_before() {
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.complete = (3, "Overcharged G5".into());
        assert_eq!(g.said(0..5), []);
        g.flight.complete = (4, "Increased Range G5".into());
        let line = g.at(5).line.unwrap();
        assert!(line.contains("Increased Range G5") && topic_of(&line) == Topic::MaterialsReady, "{line}");
        assert_eq!(g.said(6..600), []);
    }

    const LAND: &str = r#""PlayerControlled":true, "OnPlanet":true"#;

    #[test]
    fn a_round_number_together_is_a_milestone_in_the_talk_budget() {
        let mark = |topic, fact: &str| crate::cuppy::memory::Mark::of(topic, fact);
        let mut g = Game::new(CuppyTalk::Rarely);
        g.at(0);
        assert!(g.brain.offer(g.start, &mark(Topic::JumpsTogether, "1,000")));
        let t = g.at(1);
        assert_eq!(t.mood, Mood::Happy);
        let line = t.line.unwrap();
        assert!(line.contains("1,000") && topic_of(&line) == Topic::JumpsTogether, "{line}");
        // The next one waits for the gap, as long as that takes with "Rarely", and takes no other's place.
        assert!(g.brain.offer(g.start + secs(2), &mark(Topic::HoursTogether, "50")));
        assert!(!g.brain.offer(g.start + secs(3), &mark(Topic::ScansTogether, "1,000")), "one waits already");
        assert_eq!(g.said(3..1200), [(901, Topic::HoursTogether)]);
        // Something once in a life goes first.
        let mut g = Game::new(CuppyTalk::Often);
        g.at(0);
        g.brain.offer(g.start, &mark(Topic::LandingsTogether, "25"));
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(1..600), [(1, Topic::Landing)]);
        // A warning too, and with "Warnings Only" it is never said.
        let mut g = Game::new(CuppyTalk::WarningsOnly);
        g.at(0);
        g.brain.offer(g.start, &mark(Topic::LandingsTogether, "25"));
        assert_eq!(g.said(1..1300), []);
    }

    /// A jump into this system.
    fn into_system(address: i64) -> String {
        ev(0, "FSDJump", &format!(r#""SystemAddress":{address}, "StarSystem":"X", "StarPos":[1.0,2.0,3.0], "JumpDist":10.0"#))
    }

    const SOL: i64 = 10_477_373_803;
    const VEGA: i64 = 301_958_431_924;
    const LOCKED: &str = r#""MarketID":3228728832"#;

    #[test]
    fn a_landmark_is_told_of_once_and_each_visit_tells_something_new() {
        let mut g = Game::new(CuppyTalk::Often);
        g.live.push(into_system(SOL));
        let t = (0..100).find_map(|s| g.at(s).line.map(|l| (s, l))).unwrap();
        assert_eq!(t, (6, lore::of(lore::Met::System(SOL))[0].facts[0].lines[0].text.to_string()), "once the place is in view");
        assert!(g.told.contains("sol-1"));
        // Later visits: another fact each, never the same one, and then nothing.
        let mut said = Vec::new();
        for visit in 1..9 {
            let mut again = Game::new(CuppyTalk::Often);
            again.told = std::mem::take(&mut g.told);
            again.past.push(into_system(SOL));
            again.live.push(into_system(SOL));
            said.extend((0..60).filter_map(|s| again.at(s).line.map(|_| (visit, again.brain.fact().unwrap().id()))));
            g.told = again.told;
        }
        assert_eq!(said, [(1, "sol-2"), (2, "sol-3"), (3, "founders-1")]);
    }

    #[test]
    fn the_first_visit_to_a_landmark_goes_before_a_find_and_everything_else_waits_for_silence() {
        // A find in the same moment: the landmark first, the find after the gap.
        let known = || world(9, &[NEW, WATER]);
        let mut g = Game::new(CuppyTalk::Often);
        g.past.push(known());
        g.live.extend([into_system(SOL), world(3, &[NEW, WATER])]);
        assert_eq!(g.said(0..300).iter().map(|s| s.1).collect::<Vec<_>>(), [Topic::Lore, Topic::NewWorld]);
        // Vega is no landmark, and Sol is none for somebody who was there before.
        for (before, system) in [(None, VEGA), (Some(SOL), SOL)] {
            let mut g = Game::new(CuppyTalk::Often);
            g.past.push(known());
            g.past.extend(before.map(into_system));
            g.live.extend([into_system(system), world(3, &[NEW, WATER])]);
            let said = g.said(0..400);
            assert_eq!(said.iter().map(|s| s.1).collect::<Vec<_>>(), [Topic::NewWorld, Topic::Lore]);
            assert_eq!(said[1].0 - said[0].0, 180, "a gap and a half");
        }
        // Something once in a life goes before the landmark too.
        let mut g = Game::new(CuppyTalk::Often);
        g.live.extend([into_system(SOL), ev(0, "Touchdown", LAND)]);
        assert_eq!(g.said(0..10), [(0, Topic::Landing)]);
    }

    #[test]
    fn at_most_every_third_line_is_about_the_galaxy() {
        let mut g = Game::new(CuppyTalk::Often);
        let mut said = Vec::new();
        // One place after another with something to tell, and a find now and then.
        for (n, system) in [VEGA, 306_253_399_220, 95_800_001_716, 5_069_000_943_017, 1_178_708_478_315, 671_760_262_777, 702_018_141, 673_101_718_769].into_iter().enumerate() {
            g.live.push(into_system(system));
            g.live.push(world(3 + n as u32, &[NEW, WATER]).replace("42", &system.to_string()));
            let from = n as u64 * 400;
            said.extend(g.said(from..from + 400).iter().map(|s| s.1));
        }
        assert!(said.iter().filter(|t| **t == Topic::Lore).count() >= 3, "{said:?}");
        for three in said.windows(3) {
            assert!(three.iter().filter(|t| **t == Topic::Lore).count() <= 1, "{said:?}");
        }
    }

    #[test]
    fn a_place_is_told_of_only_while_the_ship_is_there() {
        // In witch space again before it could be told: nothing.
        let mut g = Game::new(CuppyTalk::Often);
        g.live.push(into_system(SOL));
        assert_eq!(g.said(0..5), []);
        g.flight.jumping = true;
        assert_eq!(g.said(5..30), []);
        g.flight.jumping = false;
        assert_eq!(g.said(30..300), []);
        // A station is left behind in supercruise, a system isn't.
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Docked", LOCKED);
        g.at(0);
        g.flight.supercruise = true;
        assert_eq!(g.said(1..300), []);
        assert!(!g.told.contains("hutton-1"));
        // In a menu or a fight it waits.
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Docked", LOCKED);
        g.flight.busy = true;
        assert_eq!(g.said(0..60), []);
        g.flight.busy = false;
        assert_eq!(g.said(60..70), [(60, Topic::Lore)]);
    }

    #[test]
    fn nothing_is_told_of_the_galaxy_with_the_switch_off_or_with_warnings_only() {
        for (talk, lore) in [(CuppyTalk::Often, false), (CuppyTalk::WarningsOnly, true)] {
            let mut g = Game::new(talk);
            let chronicle = after(&[], &[into_system(SOL)]);
            for s in 0..400 {
                g.flight.seq += 1;
                let wishes = CuppySettings { lore, ..g.wishes() };
                assert_eq!(g.brain.step(g.start + secs(s), wishes, &g.flight, &chronicle, &g.who, &g.told).line, None);
            }
        }
    }

    #[test]
    fn a_thing_scanned_gives_way_to_the_place_and_a_side_has_its_own_words() {
        let codex = ev(0, "CodexEntry", r#""Name":"$Codex_Ent_G_Type_Name;", "IsNewEntry":false"#);
        let mut g = Game::new(CuppyTalk::Often);
        g.who.side = Some(Side::Empire);
        g.told.insert("sol-1".into());
        g.live.extend([into_system(SOL), codex.clone()]);
        g.said(0..10);
        assert_eq!(g.brain.variant().map(|v| v.name), Some("sol-2-empire"));
        // With nothing left to tell of the place, the star has its turn.
        let mut g = Game::new(CuppyTalk::Often);
        g.told.extend(["sol-1", "sol-2", "sol-3", "founders-1"].map(String::from));
        g.live.extend([into_system(SOL), codex]);
        g.said(0..10);
        assert_eq!(g.brain.fact().map(|f| f.id()), Some("g-stars-1"));
    }

    #[test]
    fn a_tale_takes_the_room_of_the_next_ordinary_line() {
        let find = |n: u32| world(3 + n, &[NEW, WATER]);
        // How many lines an hour and a half of finds holds, with a place to tell of at the start and without.
        let lines = |tale: bool, find_after: u64| {
            let mut g = Game::new(CuppyTalk::Often);
            g.past.push(world(99, &[NEW, WATER]));
            g.live.extend(tale.then(|| into_system(VEGA)));
            let mut said = g.said(0..find_after);
            for n in 0..3 {
                g.live.push(find(n));
                let from = find_after + 600 * u64::from(n);
                said.extend(g.said(from..from + 600));
            }
            said.iter().map(|s| s.1).collect::<Vec<_>>()
        };
        assert_eq!(lines(false, 300), [Topic::NewWorld; 3]);
        assert_eq!(lines(true, 300), [Topic::Lore, Topic::NewWorld, Topic::NewWorld]);
        assert_eq!(lines(true, 3700), [Topic::Lore, Topic::Remark, Topic::Remark, Topic::Remark, Topic::NewWorld, Topic::NewWorld, Topic::NewWorld], "an hour later it is forgiven");
        // A first is no ordinary line.
        let mut g = Game::new(CuppyTalk::Often);
        g.live.push(into_system(VEGA));
        g.said(0..300);
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(300..310), [(300, Topic::Landing)]);
    }

    #[test]
    fn a_lost_ship_gets_its_word_although_the_hull_was_warned_of() {
        let mut g = Game::new(CuppyTalk::Sometimes);
        g.happens("HullDamage", r#""Health":0.3, "PlayerPilot":true, "Fighter":false"#);
        assert_eq!(g.said(0..30), [(0, Topic::Hull)]);
        g.happens("Resurrect", r#""Option":"rebuy", "Cost":1, "Bankrupt":false"#);
        assert_eq!(g.said(30..900), [(360, Topic::Rebuy)]);
    }

    /// A roll at Ram Tah's, of whom Cuppy has something to tell: the grade and how full it is.
    fn roll(level: u32, quality: f32, more: &str) -> String {
        ev(0, "EngineerCraft", &format!(r#""Slot":"PowerPlant", "Module":"int_powerplant_size5_class5", "BlueprintName":"PowerPlant_Boosted", "Engineer":"Ram Tah", "EngineerID":300110, "Level":{level}, "Quality":{quality:.3}{more}"#))
    }

    const EFFECT: &str = r#", "ApplyExperimentalEffect":"special_powerplant_highcharge""#;
    const AT_RAM_TAHS: &str = r#""MarketID":128676743"#;

    fn progress(more: &str) -> String {
        ev(0, "EngineerProgress", &format!(r#""Engineer":"Ram Tah", "EngineerID":300110, {more}"#))
    }

    #[test]
    fn a_visit_at_a_workshop_is_one_line_however_many_rolls() {
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Docked", "");
        g.flight.busy = true;
        g.live.extend([roll(4, 1.0, ""), roll(5, 0.7, ""), roll(5, 1.0, ""), roll(5, 1.0, EFFECT)]);
        assert_eq!(g.said(0..60), [], "not in the menu");
        g.flight.busy = false;
        let line = g.at(60).line.unwrap();
        assert!(line.to_lowercase().contains("the power plant") && g.brain.topic() == Some(Topic::UpgradeFinished), "{line}");
        // Nothing more of it at this stop: not another module, not an effect, nor what it knows of Ram Tah.
        g.happens("EngineerCraft", r#""Slot":"MainEngines", "Module":"int_engine_size5_class5", "BlueprintName":"Engine_Dirty", "EngineerID":300110, "Level":5, "Quality":1.0"#);
        assert_eq!(g.at(400).mood, Mood::Idle, "until the rolls have stopped");
        assert_eq!(g.at(407), Thought { mood: Mood::Happy, strength: 0.4, line: None });
        g.live.push(roll(5, 1.0, EFFECT));
        assert_eq!(g.said(408..1200), []);
        // The next visit is another one, and an effect alone is worth a word too.
        g.flight.supercruise = true;
        g.at(1200);
        g.flight.supercruise = false;
        g.happens("Docked", "");
        g.live.push(roll(3, 1.0, EFFECT));
        assert_eq!(g.said(1201..1300), [(1207, Topic::EffectApplied)]);
    }

    #[test]
    fn news_of_an_engineer_goes_before_the_upgrade_and_may_follow_it() {
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Docked", "");
        g.flight.busy = true;
        g.live.extend([progress(r#""Progress":"Unlocked", "Rank":1"#), roll(1, 1.0, ""), progress(r#""Rank":5"#), roll(5, 1.0, "")]);
        g.at(0);
        g.flight.busy = false;
        let line = g.at(10).line.unwrap();
        assert!(line.contains("Ram Tah") && g.brain.topic() == Some(Topic::EngineerBest), "of the two the later one: {line}");
        assert_eq!(g.said(11..1000), []);
        // The upgrade was said, the menu opened again.
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Docked", "");
        g.live.push(roll(5, 1.0, ""));
        assert_eq!(g.said(0..20), [(6, Topic::UpgradeFinished)]);
        g.live.push(progress(r#""Rank":5"#));
        assert_eq!(g.said(20..400), [(126, Topic::EngineerBest)]);
    }

    #[test]
    fn what_cuppy_knows_of_an_engineer_and_the_habit_count_as_the_visits_line() {
        // Told of Ram Tah at the landing pad: the upgrade shows on the face, news of the engineer is said.
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Docked", AT_RAM_TAHS);
        assert_eq!(g.said(0..60), [(6, Topic::Lore)]);
        g.live.push(roll(5, 1.0, ""));
        assert_eq!(g.said(60..1000), []);
        g.live.push(progress(r#""Rank":5"#));
        assert_eq!(g.said(1000..1100), [(1006, Topic::EngineerBest)]);
        // Somebody often at the engineers' hears so once a session, but not with the visit's line said.
        let mut g = Game::new(CuppyTalk::Often);
        g.who.habits.add(Habit::Tinkerer);
        g.happens("Docked", "");
        g.live.push(roll(5, 1.0, ""));
        assert_eq!(g.said(0..1300), [(6, Topic::UpgradeFinished), (1206, Topic::Remark)]);
        g.flight.supercruise = true;
        g.said(1300..1310);
        g.flight.supercruise = false;
        assert_eq!(g.said(1310..2500), [(2406, Topic::Habit)]);
        // And after the habit no upgrade.
        g.live.push(roll(5, 0.5, ""));
        g.live.push(roll(5, 1.0, ""));
        assert_eq!(g.said(2500..3400), []);
    }

    const RUINS: &str = r#""Name":"$Ancient:#index=1;", "Name_Localised":"Antike Ruinen (1)""#;

    #[test]
    fn among_its_own_cuppy_is_quiet_and_says_its_few_lines_once() {
        let mut g = Game::new(CuppyTalk::Often).knowing(Family::Guardians, Level::New);
        g.happens("ApproachSettlement", RUINS);
        assert_eq!(g.at(0).mood, Mood::Thinking);
        // Before a find of the same moment, as a landmark is; and no small talk for two hours.
        g.live.push(world(3, &[NEW, WATER]));
        g.past.push(world(9, &[NEW, WATER]));
        let said = g.said(1..7200);
        assert_eq!(said.iter().map(|s| s.1).collect::<Vec<_>>(), [Topic::Lore, Topic::NewWorld]);
        assert_eq!(g.at(7200).mood, Mood::Thinking);
        // The next visits: the other feeling, then what it knows as they learn more, and every line once.
        let mut told = std::mem::take(&mut g.told);
        let visits = [(Level::New, "kin-ruins-2"), (Level::Familiar, "ruins-1"), (Level::Familiar, "ruins-6"), (Level::Expert, "ruins-2"), (Level::Expert, "ruins-3")];
        for (level, next) in visits {
            let mut g = Game::new(CuppyTalk::Often).knowing(Family::Guardians, level);
            g.told = told;
            g.happens("ApproachSettlement", RUINS);
            g.said(0..600);
            assert_eq!(g.brain.fact().map(|f| f.id()), Some(next));
            told = g.told;
        }
    }

    #[test]
    fn its_feelings_are_far_between_and_of_the_moment() {
        let mut g = Game::new(CuppyTalk::Often).knowing(Family::Guardians, Level::New);
        g.happens("ApproachSettlement", RUINS);
        g.happens("CollectCargo", r#""Type":"ancienturn""#);
        g.said(0..60);
        let mut ids = vec![g.brain.fact().unwrap().id()];
        for (from, event, fields) in [(300, "CollectCargo", r#""Type":"ancientorb""#), (1300, "CollectCargo", r#""Type":"ancientorb""#), (2700, "ApproachSettlement", RUINS), (3600, "CollectCargo", r#""Type":"ancientorb""#)] {
            g.happens(event, fields);
            if !g.said(from..from + 600).is_empty() {
                ids.push(g.brain.fact().unwrap().id());
            }
        }
        // The relic at 5 minutes is too soon after the first, the one at 21 is not; the ruins' second
        // feeling and the relics' are for another day, and somebody new hears no fact instead.
        assert_eq!(ids, ["kin-ruins-1", "kin-relic-1"]);
        // A thing that couldn't be spoken of within three minutes is let go.
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("CollectCargo", r#""Type":"ancienturn""#);
        g.flight.busy = true;
        g.said(0..200);
        g.flight.busy = false;
        assert_eq!(g.said(200..900), []);
    }

    #[test]
    fn a_sentinel_makes_it_uneasy_and_is_told_of_when_it_is_over() {
        let mut g = Game::new(CuppyTalk::Often);
        g.told.extend(["kin-ruins-1", "kin-ruins-2", "ruins-1", "guardians-1", "guardians-2", "guardians-3"].map(String::from));
        g.happens("ApproachSettlement", RUINS);
        g.at(0);
        (g.flight.danger, g.flight.busy) = (true, true);
        assert_eq!((1..200).filter(|s| g.at(*s).line.is_some()).count(), 0, "not in the fight");
        assert_eq!(g.at(200).mood, Mood::Worried);
        (g.flight.danger, g.flight.busy) = (false, false);
        assert_eq!(g.said(201..900), [(206, Topic::Lore)]);
        assert_eq!(g.brain.fact().map(|f| f.id()), Some("kin-sentinel-1"));
        // An attack anywhere else is no Sentinel.
        let mut g = Game::new(CuppyTalk::Often);
        g.at(0);
        g.flight.danger = true;
        assert_eq!(g.at(1).mood, Mood::Idle);
        g.flight.danger = false;
        assert_eq!(g.said(2..60), []);
    }

    #[test]
    fn low_fuel_is_said_once_not_every_second() {
        let mut g = Game::new(CuppyTalk::Sometimes);
        assert_eq!(g.at(0).line, None);
        g.flight.fuel = Some(0.24);
        let t = g.at(1);
        assert_eq!((t.mood, topic_of(&t.line.unwrap())), (Mood::Alert, Topic::Fuel));
        assert_eq!(g.said(2..2400), [], "the same incident, however long");
    }

    #[test]
    fn low_fuel_is_no_worry_with_a_star_to_scoop_at_or_one_nobody_knows() {
        for star in [Some(true), None] {
            let mut g = Game::new(CuppyTalk::Often);
            g.flight.fuel = Some(0.1);
            g.flight.fuel_star = star;
            assert_eq!(g.said(0..100), [], "{star:?}");
        }
        for calm in [|f: &mut Flight| f.docked = true, |f: &mut Flight| f.scooping = true, |f: &mut Flight| f.jumping = true] {
            let mut g = Game::new(CuppyTalk::Often);
            g.flight.fuel = Some(0.1);
            calm(&mut g.flight);
            assert_eq!(g.said(0..100), []);
        }
    }

    #[test]
    fn fuel_warns_again_only_after_a_refill_and_its_cooldown() {
        let mut g = Game::new(CuppyTalk::WarningsOnly);
        g.flight.fuel = Some(0.2);
        assert_eq!(g.said(0..10), [(0, Topic::Fuel)]);
        g.flight.fuel = Some(0.27);
        g.said(10..20);
        g.flight.fuel = Some(0.2);
        assert_eq!(g.said(20..1000), [], "27 % is no refill");
        let mut g = Game::new(CuppyTalk::WarningsOnly);
        g.flight.fuel = Some(0.2);
        g.said(0..10);
        g.flight.fuel = Some(0.9);
        g.said(10..20);
        g.flight.fuel = Some(0.2);
        assert_eq!(g.said(20..1000), [(600, Topic::Fuel)], "a new incident waits for the cooldown");
    }

    #[test]
    fn heat_interdiction_and_hull_have_their_own_cooldowns() {
        type Set = fn(&mut Game, bool);
        let cases: [(Topic, u64, Set); 3] = [
            (Topic::Interdiction, 60, |g, on| g.flight.interdicted = on),
            (Topic::Heat, 120, |g, on| g.flight.overheating = on),
            (Topic::Hull, 300, |g, on| g.live.push(ev(0, "HullDamage", if on { r#""Health":0.4, "PlayerPilot":true"# } else { r#""Health":0.9, "PlayerPilot":true"# }))),
        ];
        for (topic, cooldown, set) in cases {
            let mut g = Game::new(CuppyTalk::WarningsOnly);
            set(&mut g, true);
            assert_eq!(g.said(0..5), [(0, topic)]);
            set(&mut g, false);
            assert_eq!(g.said(5..20), []);
            set(&mut g, true);
            assert_eq!(g.said(20..600), [(cooldown, topic)], "{topic:?}: once for the new incident, at its cooldown's end");
        }
    }

    #[test]
    fn a_fight_that_runs_hot_is_not_counted_out_loud() {
        for (talk, minutes) in [(CuppyTalk::WarningsOnly, [0, 2, 5, 65, 125]), (CuppyTalk::Often, [0, 2, 5, 65, 125]), (CuppyTalk::Sometimes, [0, 7, 15, 75, 135]), (CuppyTalk::Rarely, [0, 15, 30, 90, 150])] {
            let mut g = Game::new(talk);
            let mut said = Vec::new();
            for s in 0..3 * 3600 {
                g.flight.overheating = s % 150 < 10;
                said.extend(g.at(s).line.filter(|_| g.brain.topic() == Some(Topic::Heat)).map(|_| s / 60));
            }
            assert_eq!(said, minutes, "{talk:?}: the gap of the setting, then an hour");
        }
    }

    #[test]
    fn a_heat_that_flickers_is_one_incident() {
        let mut g = Game::new(CuppyTalk::WarningsOnly);
        let mut said = Vec::new();
        for s in 0..600 {
            g.flight.overheating = s % 8 < 4;
            said.extend(g.at(s).line);
        }
        assert_eq!(said.len(), 1, "{said:?}");
    }

    #[test]
    fn the_more_urgent_warning_comes_first_and_cuts_in() {
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.fuel = Some(0.1);
        g.flight.overheating = true;
        let said = g.said(0..2);
        assert_eq!(said, [(0, Topic::Heat)], "heat before fuel, and fuel waits for the bubble");
        g.flight.interdicted = true;
        let t = g.at(2);
        assert_eq!((t.mood, topic_of(&t.line.unwrap())), (Mood::Alert, Topic::Interdiction), "cuts in");
        g.flight.interdicted = false;
        let later = g.said(3..30);
        assert_eq!(later.iter().map(|s| s.1).collect::<Vec<_>>(), [Topic::Fuel], "still true, so said after: {later:?}");
    }

    #[test]
    fn the_reading_time_adds_seconds_by_the_lines_length() {
        let secs_of = |letters: usize, reading| bubble_time(&"a".repeat(letters), reading).as_secs_f32();
        // Normal is the time before the setting: typing at 38 letters a second, 4.5 s held, a
        // second for the files, 0.3 s of fading.
        for letters in [10, 100, 255] {
            assert!((secs_of(letters, CuppyReading::Normal) - (letters as f32 / 38.0 + 5.8)).abs() < 1e-4);
        }
        let more = |letters, reading| secs_of(letters, reading) - secs_of(letters, CuppyReading::Normal);
        // A long line gets much more, a short one little.
        assert!((more(100, CuppyReading::Long) - 6.667).abs() < 0.01);
        assert!((more(100, CuppyReading::VeryLong) - 13.333).abs() < 0.01);
        assert!((more(15, CuppyReading::Long) - 1.0).abs() < 0.01);
        assert!((more(15, CuppyReading::VeryLong) - 2.0).abs() < 0.01);
        // The picture holds 255 letters at most: so does the time.
        assert_eq!(secs_of(400, CuppyReading::VeryLong), secs_of(255, CuppyReading::VeryLong));
    }

    #[test]
    fn a_slower_readers_bubble_stands_longer_and_the_next_warning_waits_for_it() {
        for reading in [CuppyReading::Normal, CuppyReading::Long, CuppyReading::VeryLong] {
            let mut g = Game::new(CuppyTalk::Often);
            g.reading = reading;
            g.flight.fuel = Some(0.1);
            g.flight.overheating = true;
            let heat = g.at(0).line.unwrap();
            let stands = bubble_time(&heat, reading).as_secs_f32();
            let said = g.said(1..120);
            assert_eq!(said, [(stands.ceil() as u64, Topic::Fuel)], "{reading:?}: the fuel waits until the heat's bubble of {stands} s has gone");
        }
    }

    #[test]
    fn a_warning_breaks_the_gap_and_a_milestone_does_not() {
        let mut g = Game::new(CuppyTalk::Sometimes);
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(0..30), [(0, Topic::Landing)]);
        g.flight.overheating = true;
        assert_eq!(g.said(30..31), [(30, Topic::Heat)], "breaks it");
        g.flight.overheating = false;
        g.happens("SAAScanComplete", "");
        assert_eq!(g.said(31..600), [(390, Topic::Mapping)], "six minutes after the last line, whatever it was");
    }

    #[test]
    fn the_frequency_steps_set_the_gap() {
        for (talk, first) in [(CuppyTalk::Often, Some(120)), (CuppyTalk::Sometimes, Some(360)), (CuppyTalk::Rarely, Some(900))] {
            let mut g = Game::new(talk);
            g.happens("Touchdown", LAND);
            assert_eq!(g.said(0..1).len(), 1);
            g.happens("Disembark", "\"OnPlanet\":true");
            // A first footfall is news long enough to outwait even the gap of "Rarely".
            assert_eq!(g.said(1..1200).first().map(|s| s.0), first, "{talk:?}");
        }
        let mut g = Game::new(CuppyTalk::WarningsOnly);
        g.happens("Touchdown", LAND);
        assert_eq!(g.at(0), Thought { mood: Mood::Happy, strength: 1.0, line: None }, "glad, but silent");
        assert_eq!(g.said(1..8000), []);
        g.flight.interdicted = true;
        assert_eq!(g.said(8000..8001).len(), 1);
    }

    #[test]
    fn what_happens_out_of_the_ship_is_told_back_on_board() {
        let steps = "\"OnPlanet\":true";
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.away = true;
        g.happens("Disembark", steps);
        assert_eq!(g.said(0..7200), [], "two hours on foot, and no Cuppy there to see");
        g.flight.away = false;
        assert_eq!(g.said(7200..7500), [(7204, Topic::Footfall)], "once the HUD is up");
        // A comment is of its moment, and a warning isn't used up.
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.away = true;
        g.happens("JetConeBoost", "\"BoostValue\":4.0");
        g.happens("HullDamage", "\"Health\":0.3, \"PlayerPilot\":true, \"Fighter\":false");
        assert_eq!(g.said(0..60), []);
        g.flight.away = false;
        assert_eq!(g.said(60..400), [(64, Topic::Hull)]);
        // Standing on its own it is there on foot too.
        let mut g = Game::new(CuppyTalk::Often);
        g.free = true;
        g.flight.away = true;
        g.happens("Disembark", steps);
        assert_eq!(g.said(0..60), [(0, Topic::Footfall)]);
    }

    const SAMPLED: &str = r#""ScanType":"Analyse", "Species":"$Codex_Ent_Tussocks_09_Name;", "Species_Localised":"Tussock", "SystemAddress":42, "Body":3"#;

    #[test]
    fn what_happens_out_of_sight_is_saved_and_told_one_after_another() {
        let evening = |talk: CuppyTalk, minutes: u64| {
            let mut g = Game::new(talk);
            g.flight.away = true;
            g.live.push(life(3, 3));
            assert_eq!(g.said(0..60), []);
            g.happens("Disembark", "\"OnPlanet\":true");
            g.happens("Promotion", "\"Explore\":3");
            assert_eq!(g.said(60..60 * minutes), []);
            g.flight.away = false;
            g.said(60 * minutes..60 * minutes + 3600).into_iter().map(|(at, topic)| (at - 60 * minutes, topic)).collect::<Vec<_>>()
        };
        // The weightiest first, of equals the older one; the silence out there pays for the others.
        let said = evening(CuppyTalk::Often, 30);
        assert_eq!(said.iter().map(|s| s.1).collect::<Vec<_>>()[..3], [Topic::Footfall, Topic::Rank, Topic::Life], "{said:?}");
        assert!(said[0].0 == 4 && said[1].0 < 60 && said[2].0 < 120, "{said:?}");
        // A short walk pays for none: they come a gap apart, and none is lost.
        let said = evening(CuppyTalk::Sometimes, 3);
        assert_eq!(said[..3], [(4, Topic::Footfall), (364, Topic::Rank), (724, Topic::Life)]);
        assert_eq!(evening(CuppyTalk::WarningsOnly, 30), []);
    }

    #[test]
    fn nothing_is_said_while_the_game_doesnt_show_cuppy() {
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.drawn = Some(true);
        assert_eq!(g.said(0..10), []);
        // The camera suite: the ship's own state says nothing of it.
        g.flight.drawn = Some(false);
        g.flight.fuel = Some(0.2);
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(10..600), [], "not even a warning: nobody would read it");
        g.flight.drawn = Some(true);
        let said = g.said(600..700);
        assert_eq!(said.iter().map(|s| s.1).collect::<Vec<_>>(), [Topic::Fuel, Topic::Landing], "{said:?}");
        // A map, as far as the client can tell by itself.
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.screen = true;
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(0..600), []);
        g.flight.screen = false;
        assert_eq!(g.said(600..700), [(601, Topic::Landing)]);
        // What the game shows is what counts.
        g.flight = Flight { screen: true, away: true, drawn: Some(true), ..g.flight };
        assert!(!g.flight.hides_cuppy(true));
    }

    #[test]
    fn a_line_that_went_off_the_screen_unread_is_said_again() {
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Touchdown", LAND);
        let line = g.at(0).line.unwrap();
        g.flight.drawn = Some(false);
        assert_eq!(g.said(2..60), []);
        assert!(g.brain.was_cut_short(), "its bubble is taken back");
        g.flight.drawn = Some(true);
        g.at(60);
        let again = g.at(61);
        let other = again.line.expect("said again");
        assert!(topic_of(&other) == Topic::Landing && other != line, "the same thing in other words: {other}");
        assert_eq!(again.mood, Mood::Happy, "and with its face");
        assert_eq!(g.said(62..150), []);
        assert!(!g.brain.was_cut_short());
        // One read to its end isn't.
        g.flight.drawn = Some(false);
        assert_eq!(g.said(150..160), []);
        g.flight.drawn = Some(true);
        assert_eq!(g.said(160..170), []);
        // "Planet 3" is another one in the next system: that line isn't repeated there.
        let mut g = explorer(CuppyTalk::Often);
        g.past.push(world(9, &[NEW, WATER]));
        g.live.push(world(3, &[NEW, WATER]));
        let said = g.said(0..8);
        assert_eq!(said.len(), 1, "{said:?}");
        g.flight.drawn = Some(false);
        g.at(8);
        assert!(g.brain.was_cut_short());
        g.flight.jumping = true;
        g.at(9);
        assert!(!g.brain.was_cut_short());
    }

    #[test]
    fn a_bubble_cut_off_just_before_it_fades_is_said_again() {
        // The game tells it a second late, `Status.json` at once: the same moment on the screen counts.
        for (by_the_game, late) in [(true, BLINK), (false, Duration::ZERO)] {
            for (before_the_fade, again) in [(2000, true), (300, true), (-300, false)] {
                let mut g = Game::new(CuppyTalk::Often);
                g.flight.drawn = by_the_game.then_some(true);
                g.happens("Touchdown", LAND);
                let line = g.at(0).line.unwrap();
                let fades = g.start + bubble_time(&line, CuppyReading::Normal) - FADES;
                let gone = if before_the_fade > 0 { fades - Duration::from_millis(before_the_fade as u64) } else { fades + Duration::from_millis(-before_the_fade as u64) };
                if by_the_game { g.flight.drawn = Some(false) } else { g.flight.screen = true }
                g.flight.seq += 1;
                let past = after(&g.past, &g.live);
                g.brain.step(gone + late, g.wishes(), &g.flight, &past, &g.who, &g.told);
                assert_eq!(g.brain.was_cut_short(), again, "{before_the_fade} ms before the fade, told by the game: {by_the_game}");
            }
        }
    }

    #[test]
    fn nothing_but_a_warning_is_said_right_after_a_touchdown() {
        let codex = |g: &mut Game| g.happens("CodexEntry", NEW_CODEX);
        let mut g = voyager(CuppyTalk::Often);
        g.at(0);
        g.flight.landed = true;
        codex(&mut g);
        assert_eq!(g.said(1..60), [(16, Topic::Codex)]);
        // Out of the seat at once: told after boarding, and the ship that stands there is no landing.
        let mut g = voyager(CuppyTalk::Often);
        g.at(0);
        g.flight.landed = true;
        codex(&mut g);
        assert_eq!(g.said(1..3), []);
        g.flight = Flight { landed: false, on_foot: true, away: true, ..g.flight };
        assert_eq!(g.said(3..60), []);
        g.flight = Flight { landed: true, on_foot: false, away: false, ..g.flight };
        assert_eq!(g.said(60..100), [(64, Topic::Codex)]);
        let mut g = voyager(CuppyTalk::Often);
        g.at(0);
        g.flight = Flight { landed: true, overheating: true, ..g.flight };
        assert_eq!(g.said(1..3), [(1, Topic::Heat)]);
    }

    #[test]
    fn what_was_done_long_ago_is_not_brought_up() {
        let map = r#""BodyName":"X 3", "SystemAddress":42, "BodyID":3, "ProbesUsed":4, "EfficiencyTarget":6"#;
        // Mapped from orbit, landed, a walk among the plants: back in the ship not a word of the probes.
        for walk in [30, 1200] {
            let mut g = voyager(CuppyTalk::Often);
            g.live.push(world(3, &[super::super::chronicle::tests::UNMAPPED]));
            g.happens("Touchdown", LAND);
            assert_eq!(g.said(0..60).iter().map(|s| s.1).collect::<Vec<_>>(), [Topic::Landing]);
            g.happens("SAAScanComplete", map);
            assert_eq!(g.said(60..70), [], "its turn hasn't come");
            g.flight = Flight { on_foot: true, away: true, ..g.flight };
            g.said(70..70 + walk);
            g.flight = Flight { on_foot: false, away: false, landed: true, ..g.flight };
            assert!(!g.said(70 + walk..1500 + walk).iter().any(|s| s.1 == Topic::Mapped), "{walk}");
        }
        // A sample: told after a short time out of sight, not after a long one.
        for (minutes, told) in [(4, true), (6, false)] {
            let mut g = voyager(CuppyTalk::Often);
            g.flight.away = true;
            g.happens("ScanOrganic", SAMPLED);
            g.said(0..60 * minutes);
            g.flight.away = false;
            assert_eq!(g.said(60 * minutes..60 * minutes + 600).iter().any(|s| s.1 == Topic::Sampled), told, "{minutes} minutes");
        }
    }

    #[test]
    fn work_on_a_planet_with_life_is_one_line_when_it_is_left() {
        let mut g = voyager(CuppyTalk::Often);
        g.live.push(world(3, &[super::super::chronicle::tests::UNMAPPED]));
        g.live.push(life(3, 2));
        assert_eq!(g.said(0..30).iter().map(|s| s.1).collect::<Vec<_>>(), [Topic::Life]);
        // The map waits for its turn, and gives way once the work begins.
        g.happens("SAAScanComplete", r#""BodyName":"X 3", "SystemAddress":42, "BodyID":3, "ProbesUsed":4, "EfficiencyTarget":6"#);
        assert_eq!(g.said(30..60), []);
        g.happens("ScanOrganic", SAMPLED);
        assert_eq!(g.at(60).mood, Mood::Happy, "the face shows it");
        let quiet: Vec<_> = g.said(61..900).into_iter().filter(|s| matches!(s.1, Topic::Mapped | Topic::Sampled)).collect();
        assert_eq!(quiet, []);
        g.happens("StartJump", r#""JumpType":"Supercruise""#);
        let line = (900..1100).find_map(|s| g.at(s).line).unwrap();
        assert!(topic_of(&line) == Topic::Visit && line.contains("1 of 2 kinds of life sampled") && line.to_lowercase().contains("a first map") && line.to_lowercase().contains("planet 3"), "{line}");
    }

    #[test]
    fn a_find_told_of_after_a_jump_names_its_system() {
        let mut g = explorer(CuppyTalk::Often);
        g.past.push(world(9, &[NEW, WATER]));
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(0..1), [(0, Topic::Landing)]);
        g.live.push(world(3, &[NEW, WATER]));
        assert_eq!(g.said(1..60), []);
        g.flight.jumping = true;
        assert_eq!(g.said(60..80), []);
        g.flight.jumping = false;
        let line = (80..600).find_map(|s| g.at(s).line).unwrap();
        assert!(line.to_lowercase().contains("planet 3 in x"), "{line}");
    }

    #[test]
    fn the_first_ranks_are_not_praised_and_the_low_ones_with_a_power_not_courted() {
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Promotion", "\"Combat\":1");
        assert_eq!(g.said(0..60), [(0, Topic::FirstRung)]);
        let court = |rank: u32| {
            let who = Who { side: Some(Side::Empire), power_rank: rank, ..Who::default() };
            lines::variants(Topic::PowerRank).iter().filter(|v| who.fits(v.when)).any(|v| v.text.contains("court"))
        };
        assert_eq!([3, 10].map(court), [false, true]);
    }

    #[test]
    fn a_warning_outranks_a_milestone_outranks_commentary() {
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("JetConeBoost", "\"BoostValue\":4.0");
        g.happens("Touchdown", LAND);
        g.happens("ShipyardBuy", "\"ShipType\":\"python_nx\"");
        g.flight.overheating = true;
        let t = g.at(0);
        assert_eq!((t.mood, topic_of(&t.line.unwrap())), (Mood::Alert, Topic::Heat));
        g.flight.overheating = false;
        assert_eq!(g.said(1..300), [(120, Topic::Landing)], "the landing is kept, the commentary let go");
    }

    #[test]
    fn nothing_in_the_history_is_announced() {
        let mut g = Game::new(CuppyTalk::Often);
        g.past = vec![ev(0, "Touchdown", LAND), ev(0, "ShipyardBuy", "\"ShipType\":\"python_nx\"")];
        assert_eq!(g.at(0), Thought { mood: Mood::Idle, strength: 0.6, line: None });
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(1..300), []);
    }

    #[test]
    fn while_the_history_is_read_it_thinks_and_says_nothing_of_it() {
        let mut brain = Brain::new(0);
        let flight = Flight { live: true, seq: 1, ..Flight::default() };
        let t = brain.step(Instant::now(), CuppySettings { talk: CuppyTalk::Often, ..CuppySettings::default() }, &flight, &Chronicle::default(), &Who::default(), &BTreeSet::new());
        assert_eq!((t.mood, t.line), (Mood::Thinking, None));
    }

    #[test]
    fn credits_are_told_when_crossed_and_not_when_found_or_had_before() {
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.balance = Some(2_000_000);
        assert_eq!(g.said(0..10), [], "had them when first seen");
        g.flight.balance = Some(500);
        g.said(10..20);
        g.flight.balance = Some(3_000_000);
        assert_eq!(g.said(20..30), [], "had a million before");
        g.flight.balance = Some(150_000_000);
        let line = g.at(30).line.unwrap();
        assert!(line.starts_with("One hundred million credits"), "the highest mark crossed: {line}");

        let mut g = Game::new(CuppyTalk::Often);
        g.past = vec![ev(0, "LoadGame", "\"Commander\":\"Test\", \"Credits\":20000000")];
        g.flight.balance = Some(900);
        g.said(0..5);
        g.flight.balance = Some(1_500_000);
        assert_eq!(g.said(5..10), [], "a login of the past had more");
        g.flight.commander = "Other".into();
        g.flight.balance = Some(90_000_000);
        assert_eq!(g.said(10..20), [], "another commander's purse is not a gain");
    }

    #[test]
    fn menus_combat_and_docking_hold_back_all_but_warnings() {
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.busy = true;
        g.happens("Touchdown", LAND);
        g.happens("ShipyardBuy", "\"ShipType\":\"python_nx\"");
        assert_eq!(g.at(0), Thought { mood: Mood::Idle, strength: 0.6, line: None });
        g.flight.interdicted = true;
        assert_eq!(g.said(1..2), [(1, Topic::Interdiction)]);
        g.flight.interdicted = false;
        g.said(2..200);
        g.flight.busy = false;
        assert_eq!(g.said(200..201), [(200, Topic::Landing)], "said once it is over");
    }

    /// The journal's fields of a planet in system 42 with `body` as its number and its name.
    fn planet(body: u32, changes: &[(&str, &str)]) -> String {
        let (id, name) = (body.to_string(), format!("\"X {body}\""));
        super::super::special::tests::scan(&[&[("BodyID", id.as_str()), ("BodyName", name.as_str())], changes].concat())
    }

    const HEAVY: &[(&str, &str)] = &[("Landable", "true"), ("SurfaceGravity", "46.1")];
    const EARTH: &[(&str, &str)] = &[("PlanetClass", "\"Earthlike body\"")];
    const FAST: &[(&str, &str)] = &[("OrbitalPeriod", "13000.0")];
    const PLAIN: &[(&str, &str)] = &[];

    /// A game whose commander has seen these kinds of planets before.
    fn explorer(talk: CuppyTalk) -> Game {
        let mut g = Game::new(talk);
        g.past = [PLAIN, EARTH].map(|p| ev(0, "Scan", &planet(90, p))).to_vec();
        g
    }

    #[test]
    fn a_special_planet_is_told_of_with_its_name_and_number() {
        let mut g = explorer(CuppyTalk::Sometimes);
        g.happens("Scan", &planet(3, HEAVY));
        let said: Vec<_> = (0..1000).map(|s| (s, g.at(s))).filter(|(_, t)| t.line.is_some()).collect();
        assert_eq!(said.len(), 1);
        let (second, thought) = &said[0];
        assert_eq!((*second, thought.mood), (6, Mood::Worried));
        assert_eq!(thought.line.as_deref(), Some("Planet 3 pulls with 4.7 g. You can land there, and it won't be gentle."));
        let mut g = explorer(CuppyTalk::Sometimes);
        g.happens("Scan", &planet(3, PLAIN));
        assert_eq!(g.said(0..1000), [], "an ordinary one");
    }

    #[test]
    fn of_a_burst_of_scans_one_planet_is_told_of_the_rarest() {
        let mut g = explorer(CuppyTalk::Often);
        let mut said = Vec::new();
        for s in 0..600 {
            match s {
                0 => g.happens("Scan", &planet(1, EARTH)),
                4 => g.happens("Scan", &planet(2, FAST)),
                8 => g.happens("Scan", &planet(3, EARTH)),
                12 => g.happens("Scan", &planet(4, PLAIN)),
                _ => {}
            }
            said.extend(g.at(s).line.map(|l| (s, topic_of(&l))));
        }
        assert_eq!(said, [(18, Topic::Special(Kind::ShortYear))], "once the scans have stopped, and only once");
        // Scans without an end don't hold it back for ever.
        let mut g = explorer(CuppyTalk::Often);
        g.happens("Scan", &planet(1, FAST));
        let first = (0..100).find(|s| {
            g.happens("Scan", &planet(2, PLAIN));
            g.at(*s).line.is_some()
        });
        assert_eq!(first, Some(40));
    }

    #[test]
    fn a_planet_scanned_before_is_no_news_and_neither_is_one_left_behind() {
        let mut g = explorer(CuppyTalk::Often);
        g.past.push(ev(0, "Scan", &planet(3, HEAVY)));
        g.happens("Scan", &planet(3, HEAVY));
        assert_eq!(g.said(0..1000), [], "scanned in an earlier journal");
        // Found in the system scanner, which holds Cuppy back, then told once it is closed.
        let mut g = explorer(CuppyTalk::Often);
        g.flight.busy = true;
        g.happens("Scan", &planet(3, HEAVY));
        assert_eq!(g.said(0..300), []);
        g.flight.busy = false;
        assert_eq!(g.said(300..301).len(), 1);
        // Jumped away before that: the planet is in the last system.
        let mut g = explorer(CuppyTalk::Often);
        g.happens("Scan", &planet(3, HEAVY));
        g.said(0..3);
        g.flight.jumping = true;
        g.said(3..10);
        g.flight.jumping = false;
        assert_eq!(g.said(10..1000), []);
    }

    #[test]
    fn special_planets_rank_under_warnings_and_milestones_and_over_commentary() {
        // One scan, two things to say: a first of its kind in a life wins, the danger excepted.
        let first_seen = |changes: &[(&str, &str)]| {
            let mut g = Game::new(CuppyTalk::Often);
            g.happens("Scan", &planet(3, changes));
            g.said(0..119)
        };
        assert_eq!(first_seen(EARTH), [(0, Topic::EarthLike)]);
        assert_eq!(first_seen(FAST), [(0, Topic::Planet)]);
        assert_eq!(first_seen(HEAVY), [(6, Topic::Special(Kind::HeavyLanding))]);
        // Both wait for a fight to end: the landing is said, the planet let go.
        let mut g = explorer(CuppyTalk::Often);
        g.flight.busy = true;
        g.happens("Touchdown", LAND);
        g.happens("Scan", &planet(3, HEAVY));
        g.said(0..10);
        g.flight.busy = false;
        assert_eq!(g.said(10..1000), [(10, Topic::Landing)]);
        // Commentary doesn't push a planet out.
        let mut g = explorer(CuppyTalk::Often);
        g.happens("Scan", &planet(3, FAST));
        g.at(0);
        g.happens("JetConeBoost", "\"BoostValue\":4.0");
        assert_eq!(g.said(1..300), [(6, Topic::Special(Kind::ShortYear))]);
        // A warning comes at once, and the planet after the gap it set.
        let mut g = explorer(CuppyTalk::Often);
        g.happens("Scan", &planet(3, HEAVY));
        g.flight.overheating = true;
        g.at(0);
        g.flight.overheating = false;
        assert_eq!(g.said(1..1000), [(120, Topic::Special(Kind::HeavyLanding))]);
    }

    #[test]
    fn special_planets_can_be_switched_off_and_warnings_only_says_none() {
        let mut g = explorer(CuppyTalk::Often);
        g.planets = false;
        g.happens("Scan", &planet(3, HEAVY));
        assert!((0..100).all(|s| g.at(s) == Thought { mood: Mood::Idle, strength: 0.6, line: None }), "not even on its face");
        g.planets = true;
        assert_eq!(g.said(100..1000), [], "what was passed over stays so");
        let mut g = explorer(CuppyTalk::WarningsOnly);
        g.happens("Scan", &planet(3, HEAVY));
        assert_eq!(g.said(0..6), []);
        assert_eq!(g.at(6), Thought { mood: Mood::Worried, strength: 0.6, line: None }, "on its face only");
        assert_eq!(g.said(7..2000), []);
    }

    /// A game whose commander has seen ordinary planets and water worlds before, elsewhere.
    fn voyager(talk: CuppyTalk) -> Game {
        let mut g = Game::new(talk);
        g.past = vec![world(90, &[NEW, ("SystemAddress", "41")]), world(91, &[WATER, ("SystemAddress", "41")])];
        g
    }

    fn all_found(system: u32, count: u32) -> String {
        ev(0, "FSSAllBodiesFound", &format!(r#""SystemName":"X", "SystemAddress":{system}, "Count":{count}"#))
    }

    fn life(id: u32, kinds: u32) -> String {
        ev(0, "FSSBodySignals", &format!(r#""BodyName":"X {id}", "BodyID":{id}, "SystemAddress":42, "Signals":[ {{ "Type":"$SAA_SignalType_Biological;", "Count":{kinds} }} ]"#))
    }

    const NEW_CODEX: &str = r#""Name":"$Codex_Ent_Bacterial_01_L_Name;", "IsNewEntry":true"#;

    #[test]
    fn of_a_system_scanned_body_by_body_the_best_find_speaks_for_all() {
        let mut g = voyager(CuppyTalk::Often);
        let mut said = Vec::new();
        for s in 0..1000 {
            match s {
                0 => {
                    g.live.push(world(1, &[NEW]));
                    g.live.push(life(1, 3));
                }
                4 => g.live.push(world(2, &[NEW, TERRAFORMABLE])),
                8 => g.live.push(world(3, &[NEW, WATER])),
                12 => g.live.push(world(4, &[NEW])),
                13 => g.live.push(all_found(42, 4)),
                _ => {}
            }
            said.extend(g.at(s).line.map(|l| (s, l)));
        }
        assert_eq!(said.len(), 1, "{said:?}");
        let (second, line) = &said[0];
        assert_eq!(topic_of(line), Topic::NewWorld);
        assert!(*second == 18 && line.to_lowercase().contains("planet 3") && line.contains("ater"), "once the scans stopped, the water world: {line}");
    }

    #[test]
    fn a_find_waits_for_the_gap_and_finished_work_half_a_gap_more() {
        for (what, fields, when) in [("Scan", world(3, &[NEW, WATER]), 120), ("CodexEntry", ev(0, "CodexEntry", NEW_CODEX), 180)] {
            let mut g = voyager(CuppyTalk::Often);
            g.happens("Touchdown", LAND);
            assert_eq!(g.said(0..10), [(0, Topic::Landing)]);
            g.live.push(fields);
            assert_eq!(g.said(10..2000).first().map(|s| s.0), Some(when), "{what}");
        }
    }

    #[test]
    fn finds_and_finished_work_outlive_a_jump_and_special_planets_do_not() {
        let mut g = voyager(CuppyTalk::Often);
        g.happens("Touchdown", LAND);
        g.said(0..10);
        g.live.push(world(3, &[NEW, WATER]));
        g.said(10..20);
        g.flight.jumping = true;
        g.said(20..30);
        g.flight.jumping = false;
        let said = g.said(30..1000);
        assert_eq!(said, [(120, Topic::NewWorld)], "said of that system");
    }

    #[test]
    fn routine_work_shows_on_the_face_only() {
        // A star alone, a system of known bodies, one partly scanned on another visit.
        for (scans, count) in [(vec![world(1, &[NEW])], 1), (vec![world(1, &[]), world(2, &[]), world(3, &[])], 3), (vec![world(1, &[NEW]), world(2, &[NEW]), world(3, &[NEW])], 4)] {
            let mut g = voyager(CuppyTalk::Often);
            g.live.extend(scans);
            g.live.push(all_found(42, count));
            assert_eq!(g.said(0..300), [], "{count}");
        }
        // Systems all new are news the first three times on a leg; a big one always.
        let mut g = voyager(CuppyTalk::Often);
        let mut told = Vec::new();
        for (n, bodies) in [3, 3, 3, 3, 20].into_iter().enumerate() {
            let system = 50 + n as u32;
            for id in 0..bodies {
                g.live.push(world(id, &[NEW, ("SystemAddress", &system.to_string())]));
            }
            g.live.push(all_found(system, bodies));
            let start = 300 * n as u64;
            told.push(g.said(start..start + 300).len());
        }
        assert_eq!(told, [1, 1, 1, 0, 1]);
    }

    #[test]
    fn the_numbers_of_a_system_are_true() {
        let mut g = voyager(CuppyTalk::Often);
        g.live.extend([world(1, &[NEW]), world(2, &[NEW]), world(3, &[])]);
        g.live.push(all_found(42, 3));
        let line = (0..100).find_map(|s| g.at(s).line).unwrap();
        assert!(topic_of(&line) == Topic::SystemDone && line.contains("2 of 3"), "{line}");
    }

    #[test]
    fn a_long_silence_on_a_growing_leg_brings_a_count_of_it_before_a_remark() {
        use super::super::chronicle::tests::jump;
        let mut g = voyager(CuppyTalk::Sometimes);
        g.live.extend((0..12).map(|s| jump(s, 1.0, 9.0)));
        let said = g.said(0..4300);
        assert_eq!(said, [(1500, Topic::Trip), (4200, Topic::Remark)], "the leg has not grown since");
        let mut g = voyager(CuppyTalk::Sometimes);
        g.live.extend((0..12).map(|s| jump(s, 1.0, 9.0)));
        g.said(0..1500);
        let t = g.at(1500);
        assert_eq!(t.line.as_deref(), Some(lines::line(Topic::Trip, 0, "12 jumps", "").as_str()));
        assert_eq!(t.mood, Mood::Happy);
        // An idle evening gets its remark.
        let mut g = voyager(CuppyTalk::Sometimes);
        assert_eq!(g.said(0..2800), [(2700, Topic::Remark)]);
    }

    fn sale(profit: u32) -> String {
        ev(0, "MarketSell", &format!(r#""Type":"gold", "Count":100, "SellPrice":9000, "TotalSale":{}, "AvgPricePaid":1000"#, 100_000 + profit))
    }

    #[test]
    fn what_is_sold_is_told_as_one_sum_once_the_selling_stops() {
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Docked", r#""StationName":"X""#);
        let mut said = Vec::new();
        for s in 0..300 {
            if s < 20 && s % 4 == 0 {
                g.live.push(sale(1_000_000));
            }
            said.extend(g.at(s).line.map(|l| (s, l)));
        }
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].0 == 22 && topic_of(&said[0].1) == Topic::Sold && said[0].1.contains("5 million"), "{said:?}");
    }

    #[test]
    fn a_long_silence_brings_the_sessions_work_before_the_leg_and_a_habit_once() {
        use super::super::chronicle::tests::jump;
        use super::super::who::Habit;
        let kill = ev(0, "Bounty", r#""TotalReward":150000, "VictimFaction":"X""#);
        let mut g = voyager(CuppyTalk::Sometimes);
        g.who.habits.add(Habit::Tinkerer);
        g.live.extend(vec![kill.clone(); 14]);
        g.live.extend((0..12).map(|s| jump(s, 1.0, 9.0)));
        let line = |g: &mut Game, from: u64| (from..from + 3000).find_map(|s| g.at(s).line.map(|l| (s, l))).unwrap();
        let (at, first) = line(&mut g, 0);
        assert_eq!((at, first), (1500, lines::line(Topic::Tally, 0, "14 kills, worth 2.1 million", "")));
        let (at, second) = line(&mut g, 1501);
        assert_eq!((at, topic_of(&second)), (3000, Topic::Trip), "the leg has its turn");
        let (at, third) = line(&mut g, 3001);
        assert_eq!((at, topic_of(&third)), (5700, Topic::Habit));
        let (at, fourth) = line(&mut g, 5701);
        assert_eq!((at, topic_of(&fourth)), (8400, Topic::Remark), "a habit once a session");
    }

    #[test]
    fn what_only_shows_on_the_face_takes_no_waiting_lines_place() {
        let mut g = Game::new(CuppyTalk::Often);
        g.live = vec![ev(0, "AsteroidCracked", ""); 3];
        g.happens("Touchdown", LAND);
        assert_eq!(g.said(0..30), [(0, Topic::Landing)]);
        g.live.push(ev(0, "MissionCompleted", r#""Name":"Mission_OnFoot_Salvage_name", "Reward":90000"#));
        g.at(30);
        // The fourth asteroid of the session: ordinary by now.
        g.happens("AsteroidCracked", "");
        assert_eq!(g.at(31).mood, Mood::Happy);
        assert_eq!(g.said(32..600), [(180, Topic::FootMission)], "half a gap longer than a find");
    }

    #[test]
    fn commentary_does_not_wait_for_the_gap() {
        let mut g = Game::new(CuppyTalk::Often);
        g.happens("Touchdown", LAND);
        g.said(0..20);
        g.happens("JetConeBoost", "\"BoostValue\":4.0");
        assert_eq!(g.at(20), Thought { mood: Mood::Thinking, strength: 0.6, line: None }, "on its face only");
        assert_eq!(g.said(21..400), []);
    }

    #[test]
    fn each_mood_goes_back_to_idle_after_its_moment() {
        // The second each mood is last seen, with the cause over at second 1.
        type Cause = fn(&mut Game, bool);
        let cases: [(Cause, Mood, u64); 6] = [
            (|g, on| g.flight.interdicted = on, Mood::Alert, 3),
            (|g, on| g.flight.overheating = on, Mood::Alert, 5),
            (|g, on| if on { g.happens("HullDamage", r#""Health":0.4, "PlayerPilot":true"#) }, Mood::Worried, 30),
            (|g, on| if on { g.flight.fuel = Some(0.2) }, Mood::Alert, 20),
            (|g, on| if on { g.happens("Touchdown", LAND) }, Mood::Happy, 12),
            (|g, on| if on { g.happens("JetConeBoost", "\"BoostValue\":4.0") }, Mood::Thinking, 10),
        ];
        for (n, (cause, mood, hold)) in cases.into_iter().enumerate() {
            let mut g = Game::new(CuppyTalk::Often);
            cause(&mut g, true);
            assert_eq!(g.at(0).mood, mood, "case {n}");
            cause(&mut g, false);
            assert_eq!(g.at(hold - 1).mood, mood, "case {n}");
            assert_eq!(g.at(hold + 1).mood, Mood::Idle, "case {n}");
        }
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.interdicted = true;
        for s in 0..40 {
            assert_eq!(g.at(s).mood, Mood::Alert, "as long as it pulls");
        }
    }

    #[test]
    fn a_long_quiet_supercruise_puts_it_to_sleep_until_something_happens() {
        let mut g = Game::new(CuppyTalk::WarningsOnly);
        g.flight.supercruise = true;
        assert_eq!(g.at(0).mood, Mood::Idle);
        assert_eq!(g.at(599).mood, Mood::Idle);
        assert_eq!(g.at(600).mood, Mood::Asleep);
        g.happens("ShipyardBuy", "\"ShipType\":\"python_nx\"");
        assert_eq!(g.at(601).mood, Mood::Thinking, "woken");
        assert_eq!(g.at(700).mood, Mood::Idle);
        assert_eq!(g.at(1201).mood, Mood::Asleep, "ten quiet minutes later");
        g.flight.supercruise = false;
        assert_eq!(g.at(1202).mood, Mood::Idle);
    }

    #[test]
    fn flavour_comes_only_after_a_long_silence() {
        for (talk, minutes) in [(CuppyTalk::Often, 20), (CuppyTalk::Sometimes, 45), (CuppyTalk::Rarely, 90)] {
            let mut g = Game::new(talk);
            assert_eq!(g.said(0..minutes * 60 + 60), [(minutes * 60, Topic::Remark)], "{talk:?}");
        }
        // A line of any kind starts the silence anew.
        let mut g = Game::new(CuppyTalk::Often);
        g.said(0..600);
        g.flight.overheating = true;
        g.said(600..601);
        g.flight.overheating = false;
        assert_eq!(g.said(601..1900), [(1800, Topic::Remark)]);
        // Falling asleep has its ten quiet minutes behind it: the usual pause and a half is enough,
        // so with Rarely it needs a longer silence. Once a cruise.
        for (talk, said) in [(CuppyTalk::Often, vec![(600, Topic::Asleep)]), (CuppyTalk::Sometimes, vec![(600, Topic::Asleep)]), (CuppyTalk::Rarely, vec![])] {
            let mut g = Game::new(talk);
            g.flight.supercruise = true;
            assert_eq!(g.said(0..3000), said, "{talk:?}");
        }
    }

    #[test]
    fn nothing_is_said_without_a_game_to_say_it_in() {
        // A Status.json of the last session, or the main menu: no warning, and none used up.
        let mut g = Game::new(CuppyTalk::Often);
        g.flight.live = false;
        g.flight.fuel = Some(0.1);
        g.flight.overheating = true;
        assert_eq!(g.said(0..3000), []);
        g.flight.live = true;
        g.flight.overheating = false;
        assert_eq!(g.said(3000..3001), [(3000, Topic::Fuel)]);
        // The game was closed or paused: its Status.json no longer changes.
        let mut g = Game::new(CuppyTalk::Often);
        g.at(0);
        let chronicle = after(&[], &[]);
        for s in 1..3000 {
            assert_eq!(g.brain.step(g.start + secs(s), g.wishes(), &g.flight, &chronicle, &g.who, &g.told).line, None);
        }
    }

    #[test]
    fn a_warnings_jokes_give_way_to_its_plain_form() {
        let mut g = Game::new(CuppyTalk::WarningsOnly);
        let mut said = Vec::new();
        for s in 0..700 {
            g.flight.interdicted = s % 130 < 5;
            said.extend(g.at(s).line);
        }
        let jokes = (0..3).map(|n| lines::line(Topic::Interdiction, n, "", ""));
        // Within the hour not the same word again.
        let more = (3..5).map(|n| lines::line(Topic::Interdiction, n, "", ""));
        assert_eq!(said, jokes.chain(["Interdiction.".to_string()]).chain(more).collect::<Vec<_>>());
        for w in Warning::ALL {
            assert!(lines::PLAIN.iter().any(|(t, _)| *t == w.topic()), "{w:?} has a plain form");
        }
    }

    #[test]
    fn commentary_fades_with_the_times_a_thing_has_happened_but_the_face_stays() {
        let told: Vec<u32> = (1..=100).filter(|n| worth_a_word(*n)).collect();
        assert_eq!(told, [1, 2, 3, 5, 10, 15, 20, 25, 30, 50, 75, 100]);
        // Counted on the leg: a veteran's boosts of other evenings count for nothing.
        for (before, speaks) in [(0, true), (2, true), (3, false), (4, true), (40, false), (49, true)] {
            let mut g = Game::new(CuppyTalk::Often);
            g.past = vec![ev(0, "JetConeBoost", "\"BoostValue\":4.0"); 100];
            g.live = vec![ev(0, "JetConeBoost", "\"BoostValue\":4.0"); before];
            g.at(0);
            g.happens("JetConeBoost", "\"BoostValue\":4.0");
            // Past the gap the earlier ones' line set.
            let t = g.at(200);
            assert_eq!((t.mood, t.line.is_some()), (Mood::Thinking, speaks), "after {before} boosts");
        }
        // A station begins a new leg.
        let mut g = Game::new(CuppyTalk::Often);
        g.live = vec![ev(0, "JetConeBoost", "\"BoostValue\":4.0"); 3];
        g.at(0);
        g.happens("Docked", r#""StationName":"X""#);
        g.happens("JetConeBoost", "\"BoostValue\":4.0");
        assert!(g.at(200).line.is_some());
        // Milestones don't fade: the twentieth rank is as good as the first.
        let mut g = Game::new(CuppyTalk::Often);
        g.past = vec![ev(0, "Promotion", "\"Explore\":3"); 6];
        g.happens("Promotion", "\"Explore\":4");
        assert_eq!(g.said(0..1), [(0, Topic::Rank)]);
    }

    /// What was said between two seconds, by what the brain says it was about.
    fn about(g: &mut Game, seconds: std::ops::Range<u64>) -> Vec<(u64, Topic)> {
        seconds.filter_map(|s| g.at(s).line.map(|_| (s, g.brain.topic().unwrap()))).collect()
    }

    fn pledged(talk: CuppyTalk) -> Game {
        let mut g = Game::new(talk);
        g.past = vec![ev(0, "Powerplay", PLEDGED)];
        let mut knows = Knows::default();
        knows.set(Family::Power, Level::Familiar);
        g.who = Who { side: Some(Side::Empire), power: Some("Aisling Duval"), knows, ..Who::default() };
        g.at(0);
        g
    }

    #[test]
    fn whose_ground_it_is_is_said_once_and_then_rarely() {
        let mut g = pledged(CuppyTalk::Often);
        let mut said = Vec::new();
        // In and out of rival ground, for a hundred jumps.
        for n in 0..50 {
            for (at, holder) in [(0, "Jerome Archer"), (150, "")] {
                let from = 1 + n * 300 + at;
                g.live.push(into(100 + n as i64 * 2 + i64::from(at > 0), holder, "Exploited", 0, 0));
                said.extend(about(&mut g, from..from + 30).into_iter().filter(|(_, t)| t.is_of_side()).map(|_| n + 1));
            }
        }
        assert_eq!(said, [1, 10, 20, 30, 40, 50]);
    }

    #[test]
    fn a_system_slipping_is_a_worry_while_the_ship_is_there() {
        let slips = || into(5, "Aisling Duval", "Exploited", 100, 9_000);
        let mut g = pledged(CuppyTalk::Sometimes);
        g.live.push(slips());
        let t = g.at(1);
        assert_eq!((t.mood, t.line.is_some(), g.brain.topic()), (Mood::Worried, true, Some(Topic::Slipping)), "before the word on coming home");
        // It waits for the gap, but not into the next system.
        for (jumps, said) in [(false, vec![(361, Topic::Slipping)]), (true, vec![])] {
            let mut g = pledged(CuppyTalk::Sometimes);
            g.flight.overheating = true;
            g.at(1);
            g.flight.overheating = false;
            g.live.push(slips());
            assert_eq!(about(&mut g, 2..100), []);
            g.flight.jumping = jumps;
            assert_eq!(about(&mut g, 100..400), said, "jumping: {jumps}");
        }
        // The flight's data may still have the ship in witch space when the arrival is read.
        let mut g = pledged(CuppyTalk::Sometimes);
        g.flight.jumping = true;
        g.live.push(slips());
        g.brain.last_line = Some(g.start);
        assert_eq!(about(&mut g, 1..4), []);
        g.flight.jumping = false;
        assert_eq!(about(&mut g, 4..400), [(360, Topic::Slipping)]);
    }

    #[test]
    fn a_rank_in_a_navy_is_said_as_the_side_sees_it() {
        let said = |side: Option<Side>, navy: &str| {
            let mut g = Game::new(CuppyTalk::Often);
            g.who.side = side;
            g.at(0);
            g.happens("Promotion", &format!("\"{navy}\":3"));
            about(&mut g, 1..2)[0].1
        };
        assert_eq!(said(Some(Side::Empire), "Empire"), Topic::OwnNavy);
        assert_eq!(said(Some(Side::Empire), "Federation"), Topic::OtherNavy);
        assert_eq!(said(Some(Side::Federation), "Federation"), Topic::OwnNavy);
        for (side, rank) in [(None, "Empire"), (Some(Side::Alliance), "Empire"), (Some(Side::Independent), "Federation"), (Some(Side::Empire), "Explore")] {
            assert_eq!(said(side, rank), Topic::Rank, "{side:?} {rank}");
        }
    }

    #[test]
    fn a_side_can_be_switched_off() {
        let mut g = pledged(CuppyTalk::Often);
        let chronicle = after(&g.past, &[into(5, "Aisling Duval", "Stronghold", 0, 9_000), ev(1, "PowerplayRank", r#""Power":"Aisling Duval", "Rank":5"#)]);
        for side in [false, true] {
            g.brain = Brain::new(0);
            let wishes = CuppySettings { side, ..g.wishes() };
            let who = chronicle.who(chrono::Utc::now(), &wishes);
            // The chronicle hands in what just happened: the first look hears it.
            let lines = (0..600).filter(|s| {
                g.flight.seq += 1;
                g.brain.step(g.start + secs(*s), wishes, &g.flight, &chronicle, &who, &g.told).line.is_some()
            });
            assert_eq!(lines.count() > 0, side);
        }
    }

    #[test]
    fn the_variants_take_turns() {
        let mut g = Game::new(CuppyTalk::Often);
        let all: Vec<_> = lines::variants(Topic::Remark).iter().filter(|v| v.when.is_empty()).collect();
        let said: Vec<String> = (0..(all.len() as u64 + 1) * 1200 + 1).filter_map(|s| g.at(s).line).collect();
        assert_eq!(said, all.iter().chain(&all[..1]).map(|v| v.text.to_string()).collect::<Vec<_>>());
    }

    #[test]
    fn the_flight_is_read_from_the_place() {
        use crate::journal_reader::{BodyScan, RouteStop, StatusData};
        let star = |t: &str| BodyScan { star_type: t.into(), ..Default::default() };
        let mut p = Place { fuel_capacity: 32.0, bodies: vec![star("N")], ..Default::default() };
        p.status = StatusData { status_seq: 3, flags: 1 << 24 | 1 << 20 | 1 << 23, fuel_main: 4.0, fuel_known: true, balance: Some(7), ..Default::default() };
        let f = Flight::of(&p);
        assert!(f.live && f.overheating && f.interdicted && !f.busy && !f.docked);
        assert_eq!((f.fuel, f.fuel_star, f.balance), (Some(0.125), Some(false), Some(7)));
        p.route_ahead = vec![RouteStop { star_class: "K".into(), ..Default::default() }];
        assert_eq!(Flight::of(&p).fuel_star, Some(true));
        p.route_ahead.clear();
        p.bodies.push(star("G"));
        assert_eq!(Flight::of(&p).fuel_star, Some(true), "a second star to scoop at");
        p.bodies.clear();
        assert_eq!(Flight::of(&p).fuel_star, None);
        let with = |flags: u32, gui_focus: u8| Flight::of(&Place { status: StatusData { status_seq: 1, flags, gui_focus, ..Default::default() }, ..Default::default() });
        assert!(with(1 << 4, 6).busy, "a map");
        assert!(with(1 << 22, 0).busy, "in danger");
        assert!(with(1 << 6, 0).busy && !with(1 << 6 | 1 << 27, 0).busy, "weapons out, but not the scanner");
        assert!(with(1 << 2, 0).busy && !with(1 << 2 | 1 << 1, 0).busy, "landing, then landed");
        let walks = |flags: u32, flags2: u32| Flight::of(&Place { status: StatusData { status_seq: 1, flags, flags2, ..Default::default() }, ..Default::default() }).away;
        assert_eq!([(1 << 24, 0), (1 << 26, 0), (0, 1), (0, 2)].map(|(a, b)| walks(a, b)), [false, true, true, true], "the ship, the SRV, on foot, a taxi");
        p.status.status_seq = 0;
        assert!(!Flight::of(&p).live, "what the file held before EDCAS started");
        p.status = StatusData { status_seq: 4, ..Default::default() };
        assert!(!Flight::of(&p).live, "the main menu");
    }
}
