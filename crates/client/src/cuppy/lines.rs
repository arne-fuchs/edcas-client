//! Every line Cuppy can say: one table, easy to edit. The owner reads and settles them in
//! `docs/cuppy/LINES.md`, which is made from this table (`lines_doc.rs`: a test fails while the
//! two differ).
//!
//! **Before adding or changing a line, read "Voice" in `docs/cuppy/LINES.md`** (its text is
//! `VOICE` in `lines_doc.rs`). In short: Cuppy says the thing first, in a few everyday words with
//! contractions; most variants of a topic only say it, at most one in four carries a joke, and no
//! two variants of a topic are built alike. No praise off the shelf ("Well done."), no feeling
//! named instead of shown ("I am pleased."), no one-word verdict at the end as a habit ("Rude."),
//! no joke about its own notebook. The tests below hold what a test can hold (`NEVER`,
//! `UNCONTRACTED`, the shapes within a topic); the rest is the writer's ear.
//!
//! How to edit: a topic has the more variants the more often it comes round (a first landing two,
//! an interdiction eight; the tests hold the bounds), said in turn. `{}` stands for the one
//! fact the topic has, given in the comment beside it, `{body}` for the planet it is about. A line
//! fits the bubble with up to about 200 letters; shorter is better. The tests check both. Write no
//! "a" before a fact: it may be an "icy body", an "Anaconda" or "80". A fact is given in small
//! letters ("one million", "a month"); [`fill`] makes the capital where it begins the line.
//!
//! **Names.** Each variant has a name of its own ("landing-2") that never changes: what was said
//! is remembered by it, so lines can be edited and moved. A new variant takes the next number its
//! topic never had; the number of one that is gone is not given again.
//!
//! **Conditions.** `v(..).to(&[..])` says a variant only where all its conditions hold ([`Cond`]):
//! to a trader, to the Empire's side, on rival ground. [`Turns`] chooses: of three times two go
//! to a variant with conditions where one fits and wasn't said within eight hours, and in each
//! group the variants go round in turn. A topic needs no such variant, but one without; only what
//! Cuppy noticed about somebody ([`Topic::Habit`]) has none for everybody.
//!
//! **What else is known.** A moment may bring more than its one fact ([`More`]): `{far}`, `{gravity}`, `{heat}` of a
//! planet, `{spare}`, `{target}`, `{maps}` of a map. A line that names one is said only where it is known. And
//! `v(..).of("water world")` says a variant only of a fact that has these words. What comes round every few minutes
//! needs that: eight ways to say "nobody had found it" are one line heard eight times (the owner, 2026-12-23).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::knows::{Family, Level};
use super::special::Kind;
use super::who::{Cond, Ground, Habit, Side, Trade, Who};

/// What a line is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Topic {
    // Warnings.
    Interdiction,
    Heat,
    Hull,
    Fuel,
    // Milestones.
    Landing,
    Footfall,
    Discovery,
    Mapping,
    Credits,
    Rank,
    /// One of the first ranks of a career: no feat, and "Mostly Harmless" is no compliment.
    FirstRung,
    FarFromSol,
    NeutronStar,
    BlackHole,
    Star,
    EarthLike,
    Planet,
    JumpRecord,
    /// A planet with something rare about it.
    Special(Kind),
    // Exploration: finds, finished work, the leg so far.
    NewWorld,
    Life,
    SystemAllNew,
    SystemDone,
    Mapped,
    Sampled,
    Codex,
    /// A planet with several kinds of life, left behind: all that was done there.
    Visit,
    Trip,
    // Commentary.
    StarExit,
    NeutronBoost,
    Rebuy,
    ShipBought,
    LongTrip,
    /// Something about the galaxy: its lines stand with the facts ([`super::lore`]).
    Lore,
    // Flavour.
    Asleep,
    Remark,
    // Milestones of the time together.
    JumpsTogether,
    LandingsTogether,
    ScansTogether,
    HoursTogether,
    TimeTogether,
    // The work of the other trades ([`super::work`]): finds, finished work, the session so far.
    BestSale,
    Sold,
    OreSold,
    Delivered,
    Motherlode,
    RichRock,
    Cracked,
    BigBounty,
    BigThargoid,
    Vouchers,
    Target,
    Massacre,
    FootMission,
    DataSold,
    SamplesSold,
    Tally,
    /// They do something they hardly do.
    NewFor(Trade),
    /// Something Cuppy noticed about them.
    Habit,
    // The side of a pledged commander ([`super::side`]).
    HomeGround,
    RivalGround,
    Stronghold,
    Slipping,
    PowerRank,
    Pledged,
    LeftPower,
    /// A rank in the navy of their own superpower, and in that of the other one.
    OwnNavy,
    OtherNavy,
    // At the engineers' ([`super::workshop`]).
    EngineerUnlocked,
    EngineerBest,
    UpgradeFinished,
    EffectApplied,
    // The Todo list.
    MaterialsReady,
}

impl Topic {
    /// A round number of the time together ([`super::memory`]).
    pub fn is_together(self) -> bool {
        matches!(self, Topic::JumpsTogether | Topic::LandingsTogether | Topic::ScansTogether | Topic::HoursTogether | Topic::TimeTogether)
    }

    /// What an explorer does: a find, finished work, the leg so far.
    pub fn is_exploration(self) -> bool {
        matches!(self, Topic::NewWorld | Topic::Life | Topic::SystemAllNew | Topic::SystemDone | Topic::Mapped | Topic::Sampled | Topic::Codex | Topic::Visit | Topic::Trip)
    }

    /// A find or finished work of a trade that isn't the explorer's.
    pub fn is_trade_work(self) -> bool {
        matches!(
            self,
            Topic::BestSale | Topic::Sold | Topic::OreSold | Topic::Delivered | Topic::Motherlode | Topic::RichRock | Topic::Cracked | Topic::BigBounty | Topic::BigThargoid | Topic::Vouchers | Topic::Target | Topic::Massacre | Topic::FootMission | Topic::DataSold | Topic::SamplesSold
        )
    }

    /// Of the commander's side.
    pub fn is_of_side(self) -> bool {
        matches!(self, Topic::HomeGround | Topic::RivalGround | Topic::Stronghold | Topic::Slipping | Topic::PowerRank | Topic::Pledged | Topic::LeftPower | Topic::OwnNavy | Topic::OtherNavy)
    }

    /// Of what is done at an engineer's workshop.
    pub fn is_of_workshop(self) -> bool {
        matches!(self, Topic::EngineerUnlocked | Topic::EngineerBest | Topic::UpgradeFinished | Topic::EffectApplied)
    }

    /// True of the system the ship is in, and only while it is there.
    pub fn is_of_this_system(self) -> bool {
        matches!(self, Topic::HomeGround | Topic::RivalGround | Topic::Stronghold | Topic::Slipping)
    }

    /// Its lines name a planet (`{body}`).
    pub fn names_body(self) -> bool {
        matches!(self, Topic::Special(_) | Topic::NewWorld | Topic::Life | Topic::Mapped | Topic::Visit)
    }
}

/// One way to say a topic.
#[derive(Debug, PartialEq)]
pub struct Variant {
    /// Never changes (see the module's text).
    pub name: &'static str,
    pub text: &'static str,
    /// Said only where all of these hold; none: to everybody.
    pub when: &'static [Cond],
    /// Said only of a fact with these words in it, "water world"; "": of every one.
    pub of: &'static str,
    /// Needs this to be known though it doesn't name it: "{target}"; "": nothing.
    pub knowing: &'static str,
}

/// What is known of a moment beside its fact, for the lines that name it: "{far}" and its words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct More(Vec<(&'static str, String)>);

impl More {
    /// Every name a line may use, with an example for the list of lines.
    pub const NAMES: [(&'static str, &'static str); 6] =
        [("{far}", "1,240 light seconds"), ("{gravity}", "0.92 g"), ("{heat}", "297 K"), ("{spare}", "2"), ("{target}", "6"), ("{maps}", "12")];

    pub fn add(&mut self, name: &'static str, words: String) {
        debug_assert!(More::NAMES.iter().any(|(n, _)| *n == name), "{name}");
        self.0.push((name, words));
    }

    /// Whether all that `variant` needs is known.
    fn is_enough_for(&self, variant: &Variant) -> bool {
        let known = |name: &str| self.0.iter().any(|(n, _)| *n == name);
        More::NAMES.iter().all(|(name, _)| known(name) || !(variant.text.contains(name) || variant.knowing == *name))
    }

    #[cfg(test)]
    pub fn examples() -> More {
        More(More::NAMES.map(|(name, words)| (name, words.to_string())).to_vec())
    }
}

pub(super) const fn v(name: &'static str, text: &'static str) -> Variant {
    Variant { name, text, when: &[], of: "", knowing: "" }
}

impl Variant {
    /// Said only where all of `when` hold.
    pub(super) const fn to(self, when: &'static [Cond]) -> Variant {
        Variant { when, ..self }
    }

    /// Said only of a fact with these words in it.
    pub(super) const fn of(self, of: &'static str) -> Variant {
        Variant { of, ..self }
    }

    /// Said only where this is known, too.
    pub(super) const fn knowing(self, knowing: &'static str) -> Variant {
        Variant { knowing, ..self }
    }

    /// Not for every moment of its topic: to some, or of some.
    fn is_tinted(&self) -> bool {
        !self.when.is_empty() || !self.of.is_empty()
    }
}

/// For whoever has been with their Power for a while: a recruit hears fewer partisan lines.
const SETTLED: Cond = Cond::Knows(Family::Power, Level::Familiar);
/// High enough with their Power that its people know them.
const NOTED: Cond = Cond::PowerRank(10);

/// The table.
pub const LINES: &[(Topic, &[Variant])] = &[
    (Topic::Interdiction, &[
        v("interdiction-1", "Something's pulling us out of supercruise."),
        v("interdiction-2", "Interdiction. Someone's on our tail."),
        v("interdiction-3", "We're being interdicted."),
        v("interdiction-4", "Here it comes. We're being pulled out."),
        v("interdiction-5", "Someone's pulling us out. I doubt they want to chat."),
        v("interdiction-6", "Interdiction. They could have called first."),
        v("interdiction-7", "We've got company, and it's pulling."),
        v("interdiction-8", "An interdiction. I was enjoying the quiet."),
        v("interdiction-9", "We're being pulled out. They'll want to see our hold.").to(&[Cond::Lately(Trade::Trader)]),
        v("interdiction-10", "Someone's pulling us out. They picked the wrong ship.").to(&[Cond::Lately(Trade::Fighter)]),
        v("interdiction-11", "Something's pulling at us, and I hope it's only a pirate.").to(&[Cond::Lately(Trade::XenoHunter)]),
        v("interdiction-12", "They're pulling us out, and this isn't our space.").to(&[Cond::On(Ground::Rival)]),
        v("interdiction-13", "An interdiction, on our own ground. That takes nerve.").to(&[Cond::On(Ground::Home)]),
    ]),
    (Topic::Heat, &[
        v("heat-1", "Heat's over 100 %. The ship is taking damage."),
        v("heat-2", "We're over 100 % heat."),
        v("heat-3", "Too hot. We're past 100 %."),
        v("heat-5", "Heat over 100 %, and the ship doesn't like it."),
        v("heat-6", "Over 100 %. The ship can't take this for long."),
        v("heat-7", "It's getting very warm in here. Over 100 %."),
        v("heat-8", "Heat's past 100 % and something behind us is glowing."),
        v("heat-11", "Past 100 %. The cooling can't keep up."),
        v("heat-12", "The modules are paying for this heat. Over 100 %."),
        v("heat-13", "Heat's at more than 100 %. I've stopped touching the walls."),
        v("heat-14", "We're running hot. More than 100 %."),
        v("heat-15", "Now we're over 100 % heat."),
        v("heat-16", "100 % heat, and then some. The modules feel it."),
        v("heat-17", "This is more than the ship can take. Over 100 %."),
        v("heat-9", "It's past 100 % in here. I'm getting used to it.").to(&[Cond::Habit(Habit::Bold)]),
        v("heat-10", "Heat's over 100 %. That's not like you.").to(&[Cond::Habit(Habit::Careful)]),
    ]),
    (Topic::Hull, &[
        v("hull-1", "Hull's under half. I'd like to keep the rest."),
        v("hull-2", "We've lost half the hull."),
        v("hull-3", "Hull under 50 %. It's holding, for now."),
        v("hull-5", "That's more than half the hull gone."),
        v("hull-6", "There's less hull left than we've lost."),
        v("hull-7", "Under half the hull now."),
        v("hull-8", "Half the hull's gone, and a bit more."),
        v("hull-9", "Hull's below 50 %. It won't take many more like that."),
        v("hull-4", "We're under half the hull. That hardly ever happens to you.").to(&[Cond::Habit(Habit::Careful)]),
    ]),
    // Said only where the star here is known to give no fuel and the route has none that does.
    (Topic::Fuel, &[
        v("fuel-1", "Fuel's under a quarter, and we can't scoop this star."),
        v("fuel-2", "Under a quarter of fuel. Nothing to scoop here."),
        v("fuel-3", "We're low on fuel, and this star's the wrong kind."),
    ]),
    (Topic::Landing, &[
        v("landing-1", "First landing. We got down, and nothing broke."),
        v("landing-2", "Your first landing. I'll remember this one."),
    ]),
    (Topic::Footfall, &[
        v("footfall-1", "You've walked on another world now. That was your first."),
        v("footfall-2", "Your first footprints on another world. They'll be there a long time."),
    ]),
    (Topic::Discovery, &[
        v("discovery-1", "Nobody had found this one before you. Your first discovery."),
        v("discovery-2", "First discovery. You saw it before anyone else did."),
    ]),
    (Topic::Mapping, &[
        v("mapping-1", "Your first surface map. The whole planet, pole to pole."),
        v("mapping-2", "First planet mapped. All done from up here."),
    ]),
    // {}: "one million", "ten million", "one hundred million", "one billion".
    (Topic::Credits, &[
        v("credits-1", "{} credits. That's a lot of zeros."),
        v("credits-2", "You've passed {} credits. You earned every one of them."),
        v("credits-3", "Your balance just went over {} credits."),
        v("credits-4", "{} credits. That buys a lot of fuel."),
    ]),
    // {}: the new rank, "Surveyor".
    (Topic::Rank, &[
        v("rank-1", "{}. You earned that."),
        v("rank-2", "New rank: {}."),
        v("rank-3", "They've made you {}. About time."),
        v("rank-4", "You're {} now, and it suits you."),
        v("rank-5", "Promoted to {}. That took some doing."),
        v("rank-6", "A promotion: {}, from now on."),
        v("rank-7", "You made {}. I thought you would."),
        v("rank-8", "{} as of today. I'm glad I was here for it."),
    ]),
    // {}: the mark passed, "5,000".
    (Topic::FirstRung, &[
        v("first-rung-1", "They've put you down as {}."),
        v("first-rung-2", "{}, officially. It goes up from here."),
        v("first-rung-3", "The first ranks go quickly: {}."),
        v("first-rung-4", "You're {} now. Everybody starts somewhere near there."),
    ]),
    (Topic::FarFromSol, &[
        v("far-from-sol-1", "{} light years from Sol. You've never been this far out."),
        v("far-from-sol-2", "{} light years from Sol behind us, a new record for you."),
        v("far-from-sol-3", "We're past {} light years from Sol. I like it out here."),
        v("far-from-sol-4", "Farther out than ever: {} light years. Sol's somewhere behind us."),
    ]),
    (Topic::NeutronStar, &[
        v("neutron-star-1", "Your first neutron star. A whole sun, squeezed down to the size of a city."),
        v("neutron-star-2", "A neutron star, your first. They spin faster than you'd think."),
    ]),
    (Topic::BlackHole, &[
        v("black-hole-1", "Your first black hole. The stars bend around it."),
        v("black-hole-2", "First black hole. There's nothing to see, and I can't stop looking."),
    ]),
    // {}: the kind of star, "white dwarf", "class K star".
    (Topic::Star, &[
        v("star-1", "First {} you've scanned."),
        v("star-2", "{}. You hadn't seen one of these before."),
        v("star-3", "There it is, your first {}."),
        v("star-4", "A new kind of star for you: {}."),
        v("star-5", "Your first {}. Worth the trip."),
        v("star-6", "Your first {}. I'd stop to look, too."),
    ]),
    (Topic::EarthLike, &[
        v("earth-like-1", "An Earth-like world, your first. People fly a long way to find one of these."),
        v("earth-like-2", "Your first Earth-like world. It has clouds."),
    ]),
    // {}: the kind of planet, "water world", "icy body".
    (Topic::Planet, &[
        v("planet-1", "Your first {}."),
        v("planet-2", "New kind of planet for you. {}."),
        v("planet-3", "{}. First one you've seen."),
        v("planet-4", "First {} for you. I had a good look too."),
        v("planet-5", "That's your first {}. I hope there'll be more."),
        v("planet-6", "One more kind you know now: {}."),
    ]),
    // {}: the jump's length, "62".
    (Topic::JumpRecord, &[
        v("jump-record-1", "{} light years in one jump. Your longest yet."),
        v("jump-record-2", "New record: {} light years in a single jump."),
        v("jump-record-3", "That jump was {} light years. You've never gone farther in one."),
        v("jump-record-4", "{} light years at once. The drive's earning its keep."),
    ]),
    // Special planets (`special.rs`): `{body}` is the planet's short name, "A 3 b".
    // {}: the gravity, "4.7 g".
    (Topic::Special(Kind::HeavyLanding), &[
        v("special-heavy-landing-1", "{body} pulls with {}. You can land there, and it won't be gentle."),
        v("special-heavy-landing-2", "{} on {body}, and it's landable. Ships fall fast there."),
        v("special-heavy-landing-3", "{body}: {}. Landing is easy. Stopping first is the hard part."),
        v("special-heavy-landing-4", "{body} has ground to land on, at {}."),
        v("special-heavy-landing-5", "You can land on {body}, if {} doesn't put you off."),
        v("special-heavy-landing-6", "{} at the surface of {body}. A hard place to land."),
        v("special-heavy-landing-7", "{body} pulls with {}. I'd hold on to something."),
        v("special-heavy-landing-8", "{body} is landable. With {}, the last kilometre goes quickly."),
    ]),
    // {}: its year, "3.6 hours".
    (Topic::Special(Kind::StarSkimmer), &[
        v("special-star-skimmer-1", "{body} almost touches its star. Its year lasts {}."),
        v("special-star-skimmer-2", "A year on {body} is {}. The star must be huge in its sky."),
        v("special-star-skimmer-3", "{body} goes round its star in {}, very low. I'd call that falling."),
        v("special-star-skimmer-4", "{body}: a year of {}, right next to the star."),
        v("special-star-skimmer-5", "{body} orbits so low that its year takes {}."),
        v("special-star-skimmer-6", "{} for one orbit. {body} is nearly skimming its star."),
        v("special-star-skimmer-7", "Look how close {body} sits to its star. Its year is over in {}."),
        v("special-star-skimmer-8", "{body} has a year of {}. It can't get much closer than that."),
    ]),
    // {}: its year, "17 hours".
    (Topic::Special(Kind::ShortYear), &[
        v("special-short-year-1", "A year on {body} lasts {}."),
        v("special-short-year-2", "{body} is round its star in {}. That's quick."),
        v("special-short-year-3", "One year on {body}: {}. I've had longer naps."),
        v("special-short-year-4", "{body} has a new year every {}."),
        v("special-short-year-5", "{body}: {} to the year."),
        v("special-short-year-6", "{}, and {body} has been round its star once."),
        v("special-short-year-7", "A year is {} on {body}. You'd have a lot of birthdays."),
        v("special-short-year-8", "{body} goes once round its star in {}. Earth needs 365 days for that."),
    ]),
    // {}: how wide its star stands in its sky, "41 degrees".
    (Topic::Special(Kind::CloseToStar), &[
        v("special-close-to-star-1", "At its closest, {body} sees its star {} wide. From Earth, the Sun is half a degree."),
        v("special-close-to-star-2", "The star gets {} wide in the sky of {body}."),
        v("special-close-to-star-3", "{body} passes very close to its star. The star fills {} of its sky."),
        v("special-close-to-star-4", "Once a year, {body} has a star {} wide overhead. No shade anywhere."),
        v("special-close-to-star-5", "Seen from {body}, the star grows to {}."),
        v("special-close-to-star-6", "{body} gets very near its star, which then looks {} wide from the ground."),
        v("special-close-to-star-7", "Imagine a sun that swells to {}. That's the sky on {body}."),
        v("special-close-to-star-8", "{body} and its star get close: up to {} of its sky is star."),
    ]),
    // {}: its way round the planet, "4.2 hours".
    (Topic::Special(Kind::FastMoon), &[
        v("special-fast-moon-1", "{body} circles its planet in {}."),
        v("special-fast-moon-2", "{body}: once round the planet in {}. A fast moon."),
        v("special-fast-moon-3", "A month on {body} lasts {}."),
        v("special-fast-moon-4", "{body} laps its planet every {}."),
        v("special-fast-moon-5", "{body} needs {} to go round its planet. I got dizzy watching."),
        v("special-fast-moon-6", "Every {}, {body} is all the way round its planet again."),
        v("special-fast-moon-7", "{} for one orbit of its planet. {body} doesn't hang about."),
        v("special-fast-moon-8", "There goes {body}. Back in {}."),
    ]),
    // {}: one turn round each other, "6.1 hours".
    (Topic::Special(Kind::ClosePair), &[
        v("special-close-pair-1", "{body} and its twin circle each other in {}."),
        v("special-close-pair-2", "{body} has a twin, very close. Once round each other takes {}."),
        v("special-close-pair-3", "{body} is one of two. They go round each other in {} and never touch."),
        v("special-close-pair-4", "{body} and another world, side by side. One turn: {}."),
        v("special-close-pair-5", "{body} isn't alone: a twin swings round with it every {}."),
        v("special-close-pair-6", "Two worlds share an orbit here. {body} is one, and a turn takes {}."),
        v("special-close-pair-7", "A pair: {body} and its neighbour go round each other in {}. They must get on."),
        v("special-close-pair-8", "From {body}, the twin must look huge. They circle every {}."),
    ]),
    // {}: the far end of its orbit over the near one, "39 times".
    (Topic::Special(Kind::Eccentric), &[
        v("special-eccentric-1", "{body} swings out {} as far from its star as it comes in."),
        v("special-eccentric-2", "Summer on {body} is short. In winter the star is {} as far away."),
        v("special-eccentric-3", "{body} has a very stretched orbit. The far end is {} as far out as the near end."),
        v("special-eccentric-4", "{body} dives at its star and leaves again. At the far end it's {} as far away."),
        v("special-eccentric-5", "The orbit of {body} is a long oval. Far out is {} as far from the star as close in."),
        v("special-eccentric-6", "{body} comes close to its star, then goes {} as far out again."),
        v("special-eccentric-7", "Long winters on {body}. Its star is {} as far away then."),
        v("special-eccentric-8", "{} as far out as in: that's the orbit of {body}. Mostly it's far away and cold."),
    ]),
    // {}: one turn, "5.0 hours".
    (Topic::Special(Kind::ShortDay), &[
        v("special-short-day-1", "{body} turns once in {}."),
        v("special-short-day-2", "A day on {body} lasts {}. You'd never finish breakfast."),
        v("special-short-day-3", "{body} spins fast: once in {}."),
        v("special-short-day-4", "Morning comes every {} on {body}."),
        v("special-short-day-5", "{body}: one turn in {}."),
        v("special-short-day-6", "It takes {body} only {} to turn once."),
        v("special-short-day-7", "On {body}, tomorrow is never more than {} away."),
        v("special-short-day-8", "{body} gets a whole day done in {}. The sunsets must be quick."),
    ]),
    // {}: the gravity, "6.1 g"; nothing to land on, gas giants too.
    (Topic::Special(Kind::Heavy), &[
        v("special-heavy-1", "{body} pulls with {}. I'm happy to look from up here."),
        v("special-heavy-2", "{} at {body}. Your knees wouldn't thank you."),
        v("special-heavy-3", "{body}: {}. Heavy even for its kind."),
        v("special-heavy-4", "{body} has {}. Good thing there's nothing to land on."),
        v("special-heavy-5", "Gravity at {body}: {}."),
        v("special-heavy-6", "{body}: {}. Whatever falls in there stays."),
        v("special-heavy-7", "At {}, {body} pulls harder than nearly all of its kind."),
        v("special-heavy-8", "{body} pulls with {}. That's a lot of planet."),
    ]),
    // {}: the gravity, "0.026 g".
    (Topic::Special(Kind::Light), &[
        v("special-light-1", "{body} has {}. Jump, and you'll be up there a while."),
        v("special-light-2", "Only {} on {body}. One firm step is a small flight."),
        v("special-light-3", "{}. {body} barely holds on to its own dust."),
        v("special-light-4", "{body}: {}. Things fall very slowly there."),
        v("special-light-5", "{} on {body}. Landing feels more like docking there."),
        v("special-light-6", "{body} pulls with {}, which is hardly a pull at all."),
        v("special-light-7", "At {}, you'd weigh almost nothing on {body}."),
        v("special-light-8", "You can land on {body}, but it won't hold you down much: {}."),
    ]),
    // {}: the temperature, "1,700 K".
    (Topic::Special(Kind::HotIce), &[
        v("special-hot-ice-1", "{body} is icy, at {}. Nobody's told the ice."),
        v("special-hot-ice-2", "Ice at {}. That's {body}, and I don't understand it either."),
        v("special-hot-ice-3", "{body}: {}, still listed as icy."),
        v("special-hot-ice-4", "{body} is icy, at {}. That shouldn't work."),
        v("special-hot-ice-5", "{}, and {body} is still icy."),
        v("special-hot-ice-6", "The scan says {body} is icy. It also says {}."),
        v("special-hot-ice-7", "It's icy at {}: {body}. The ice should have boiled off long ago."),
        v("special-hot-ice-8", "Hot and icy at once: {body}, at {}."),
    ]),
    // {}: the temperature, "9,100 K".
    (Topic::Special(Kind::Hot), &[
        v("special-hot-1", "{body}: {}. Hot even for its kind."),
        v("special-hot-2", "{} on {body}. A lead brick wouldn't last."),
        v("special-hot-3", "It's {} down on {body}."),
        v("special-hot-4", "{body} is at {}. It must glow."),
        v("special-hot-5", "{} on {body}. You could read by it."),
        v("special-hot-6", "{body}: {}. Most of its kind are far cooler."),
        v("special-hot-7", "{body} is one of the hot ones, with {} at the surface."),
        v("special-hot-8", "Surface of {body}: {}. We'll look from here."),
    ]),
    // {}: its width over Earth's, "2.5 times".
    (Topic::Special(Kind::Huge), &[
        v("special-huge-1", "{body} is {} as wide as Earth, and it's not a gas giant."),
        v("special-huge-2", "{body}: {} as wide as Earth. A big one."),
        v("special-huge-3", "{} as wide as Earth: {body}."),
        v("special-huge-4", "{body} is {} as wide as Earth. It'd take a long while to walk round."),
        v("special-huge-5", "You could lose an Earth on {body}. It's {} as wide."),
        v("special-huge-6", "Look at the size of {body}. {} the width of Earth."),
        v("special-huge-7", "This is {body}, {} as wide as Earth. Big for its kind."),
        v("special-huge-8", "Among the biggest of its kind: {body}, {} as wide as Earth."),
    ]),
    // {}: its width, "300 km".
    (Topic::Special(Kind::Tiny), &[
        v("special-tiny-1", "{body} is only {} across."),
        v("special-tiny-2", "{} from one side to the other. That's all of {body}."),
        v("special-tiny-3", "{body}: {} wide, and still round."),
        v("special-tiny-4", "{body}: {} across. You could drive round it in a day or two."),
        v("special-tiny-5", "{body} measures {} across. A small world."),
        v("special-tiny-6", "All of {body} is {} wide. You could get to know every rock."),
        v("special-tiny-7", "{} across. {body} is one of the smallest you can land on."),
        v("special-tiny-8", "{body} is {} wide. There are countries bigger than that."),
    ]),
    (Topic::Special(Kind::RingedLanding), &[
        v("special-ringed-landing-1", "{body} has rings, and you can land on it."),
        v("special-ringed-landing-2", "Rings over {body}, with ground to land on below."),
        v("special-ringed-landing-3", "{body}: rings above, ground below. You don't often get both."),
        v("special-ringed-landing-4", "{body} has rings and it's landable. I'd like to see them from the ground."),
        v("special-ringed-landing-5", "You can land on {body} and look up at its rings."),
        v("special-ringed-landing-6", "Landable, with rings: {body}. Good place for a picture."),
        v("special-ringed-landing-7", "The rings of {body} can be seen from its ground. I think that's the better side."),
        v("special-ringed-landing-8", "Land on {body}, look up, and there are rings."),
    ]),
    (Topic::Special(Kind::EarthLike), &[
        v("special-earth-like-1", "{body} is an Earth-like world."),
        v("special-earth-like-2", "Another Earth-like: {body}. I don't get tired of them."),
        v("special-earth-like-3", "{body} is Earth-like. You'd feel at home. I'd feel damp."),
        v("special-earth-like-4", "{body}: an Earth-like world, with oceans and weather."),
        v("special-earth-like-5", "An Earth-like world, {body}. Those are rare."),
        v("special-earth-like-6", "There's an Earth-like world here: {body}."),
        v("special-earth-like-7", "{body} could pass for Earth from far enough away."),
        v("special-earth-like-8", "People could live on {body}. It's an Earth-like world."),
        v("special-earth-like-9", "There'll be a market on {body} one day, it's so Earth-like.").to(&[Cond::Lately(Trade::Trader)]),
    ]),
    // {}: the kind of planet, "ammonia world", "water giant".
    (Topic::Special(Kind::RareClass), &[
        v("special-rare-class-1", "{body}: {}. We don't see many of those."),
        v("special-rare-class-2", "{body} is a rare kind: {}."),
        v("special-rare-class-3", "{body}: {}. If you collect those, this is your day."),
        v("special-rare-class-4", "A rare one. {body}, {}."),
        v("special-rare-class-5", "{body} is listed as {}. Not many are."),
        v("special-rare-class-6", "Rare class on {body}: {}."),
        v("special-rare-class-7", "Not many of these around. {body}: {}."),
        v("special-rare-class-8", "That's {body}, {}. I do like an unusual one."),
    ]),
    // Exploration. A find is said of the best one of a burst of scans; finished work and the leg
    // may be said after a jump, so they speak of "that system" and in the past.
    // {}: the kind of planet, "water world", "terraformable high metal content body".
    (Topic::NewWorld, &[
        v("new-world-1", "{body}: {}, and nobody had found it before you."),
        v("new-world-2", "{body}, {}. Undiscovered until just now."),
        v("new-world-3", "Nobody had logged {body} before you. It goes down as {}."),
        v("new-world-4", "{body}: {}. Your name goes on it once the data's sold."),
        v("new-world-5", "A find: {body}, {}. Nobody had it before you."),
        v("new-world-6", "{body}, {}, first found by you."),
        v("new-world-7", "You're the first to find {body}: {}."),
        v("new-world-8", "{body} is new to everyone. {}, and you saw it first."),
        v("new-world-11", "The scanner says {} for {body}. There's no record of it anywhere."),
        v("new-world-12", "Now this is something: {body}, {}."),
        v("new-world-13", "{}, out at {body}. New to the charts."),
        v("new-world-14", "There was no record of {body} before today. {}."),
        v("new-world-15", "{body}, on the charts from now on: {}."),
        v("new-world-16", "Look what turned up: {body}, {}."),
        v("new-world-17", "{body} turned up in the scan. {}, and a first."),
        v("new-world-18", "{far} out, at {body}: {}."),
        v("new-world-19", "It's {far} to {body}. {}, and new."),
        v("new-world-20", "{body}, {}, with {gravity} at the surface."),
        v("new-world-21", "You'd feel {gravity} on {body}. {}, found by you."),
        v("new-world-22", "{heat} on {body}. {}, and nobody had measured it before."),
        v("new-world-23", "{}: that's {body}. The surface sits at {heat}."),
        v("new-world-24", "With some work, people could live on {body}. It's terraformable.").of("terraformable"),
        v("new-world-25", "{body} could be terraformed. It'd take longer than either of us has.").of("terraformable"),
        v("new-world-26", "Universal Cartographics pays well for {body}. It's terraformable.").of("terraformable"),
        v("new-world-27", "{body} could be another Earth one day. That takes patience.").of("terraformable"),
        v("new-world-28", "A home for someone, a few hundred years on: {body}.").of("terraformable"),
        v("new-world-29", "If they ever build this far out, they'll want {body}. It's terraformable.").of("terraformable"),
        v("new-world-30", "There's an ocean on {body} nobody had charted. It's a water world.").of("water world"),
        v("new-world-31", "No landing on {body}. It's a water world.").of("water world"),
        v("new-world-32", "More water on {body} than we could ever drink.").of("water world"),
        v("new-world-33", "There isn't one boat on {body}. It's a water world.").of("water world"),
        v("new-world-34", "{body} is an ammonia world. The Thargoids would like it there.").of("ammonia world"),
        v("new-world-35", "{body}: an ammonia world. I'm glad the windows don't open.").of("ammonia world"),
        v("new-world-36", "Where we'd have water, {body} has ammonia.").of("ammonia world"),
        v("new-world-37", "You could breathe on {body}. It's an Earth-like world.").of("Earth-like"),
        v("new-world-38", "You're the first to find an Earth-like world here: {body}.").of("Earth-like"),
        v("new-world-39", "An Earth-like world, {body}. Some people look for years and never find one.").of("Earth-like"),
        v("new-world-9", "{body}: {}, found by you. No market there yet.").to(&[Cond::Lately(Trade::Trader)]),
        v("new-world-10", "Nobody had found {body} before you. {}. No guns needed.").to(&[Cond::Lately(Trade::Fighter)]),
    ]),
    // {}: how much life, "2 kinds of life".
    (Topic::Life, &[
        v("life-1", "{body} shows {}."),
        v("life-2", "{body} has {} on it. Something grows down there."),
        v("life-3", "The scanner finds {} on {body}."),
        v("life-4", "{body}: {}. Small things, I expect."),
        v("life-5", "Signs of {} on {body}. I like the living ones."),
        v("life-6", "{body} isn't empty: {}."),
        v("life-7", "{} down on {body}. I'd like to see them up close."),
        v("life-8", "There's life on {body}. {}, the scanner says."),
        v("life-10", "I'm seeing {} on {body}."),
        v("life-11", "{body} comes with {}."),
        v("life-12", "{} on {body}, if you feel like a walk."),
        v("life-13", "{body} is alive. {}."),
        v("life-14", "More than rock on {body}: {}."),
        v("life-15", "The scan of {body} came back with {}."),
        v("life-16", "Something lives on {body}. {}, by the signals."),
        v("life-17", "{}, all of them on {body}."),
        v("life-18", "Vista Genomics would like to hear of {body}. {}."),
        v("life-9", "{} on {body}. That's our kind of planet.").to(&[Cond::Lately(Trade::Exobiologist)]),
    ]),
    // {}: how many bodies the system has, "12"; nobody had found any of them.
    (Topic::SystemAllNew, &[
        v("system-all-new-1", "All {} bodies scanned, and nobody had found any of them before."),
        v("system-all-new-2", "That system's done: {} bodies, none of them known before you."),
        v("system-all-new-3", "Every one of the {} bodies was undiscovered. That whole system is yours."),
        v("system-all-new-4", "{} bodies, all new, all scanned."),
        v("system-all-new-5", "The whole system, {} bodies, charted for the first time."),
        v("system-all-new-6", "You were the first to scan each of the {} bodies there."),
        v("system-all-new-7", "All {} scanned. Nobody had logged a single one."),
        v("system-all-new-8", "{} bodies in that system, every one a first."),
        v("system-all-new-9", "{} bodies, and you found every one."),
        v("system-all-new-10", "Nothing left to scan there. {} bodies, all firsts."),
        v("system-all-new-11", "Before you, that system was a blank. Now it has {} bodies."),
        v("system-all-new-12", "The last of the {} bodies is in, and they're all new."),
        v("system-all-new-13", "A full set: {} bodies nobody had logged before."),
        v("system-all-new-14", "That's all {} of them. Not one was on the charts."),
    ]),
    // {}: the new ones of all, "9 of 12".
    (Topic::SystemDone, &[
        v("system-done-1", "All bodies scanned there. Nobody had found {} before."),
        v("system-done-2", "That system's done. {} had never been logged."),
        v("system-done-3", "Every body scanned. First finds: {}."),
        v("system-done-4", "System complete, with {} new to everyone."),
        v("system-done-5", "The scan's complete, with {} undiscovered until now."),
        v("system-done-6", "All of them scanned. {} nobody had logged before."),
        v("system-done-7", "We've seen the whole system now, and you were first at {}."),
        v("system-done-8", "Done with that one. Yours first: {}."),
        v("system-done-9", "Nothing left to scan there. You were first at {}."),
        v("system-done-10", "Full scan. New to everyone: {}."),
        v("system-done-11", "That was the last body. Firsts among them: {}."),
        v("system-done-12", "We've scanned the lot. {} had no record."),
    ]),
    // {}: the probes it took, "4 probes"; nobody had mapped the planet before.
    (Topic::Mapped, &[
        v("mapped-1", "{body} mapped, with {}. Nobody had mapped it before."),
        v("mapped-2", "{}, and {body} is mapped. It's the first map it ever had."),
        v("mapped-3", "{body} has its first map, made with {}."),
        v("mapped-4", "Nobody had mapped {body}. You did it with {}."),
        v("mapped-5", "{} for {body}: its first surface map."),
        v("mapped-6", "First map of {body}, from {}. I watched it happen."),
        v("mapped-7", "{body}, mapped for the first time. It took {}."),
        v("mapped-8", "{body} is charted all over now, with {}. Nobody did that before you."),
        v("mapped-9", "{} did it. {body} is mapped."),
        v("mapped-10", "We can see all of {body} now. That took {}."),
        v("mapped-11", "The map of {body} is complete: {}."),
        v("mapped-12", "{body}, {}, full coverage."),
        v("mapped-13", "{}. That's all {body} needed."),
        v("mapped-14", "The map's in for {body}. {}."),
        v("mapped-15", "No blank spots left on {body}, after {}."),
        v("mapped-16", "Now we know {body} from every side. {}."),
        v("mapped-17", "{} went down to {body}, and a map came back."),
        v("mapped-18", "{body} took {}, with {spare} to spare."),
        v("mapped-19", "{}, {spare} under the target. {body} is mapped."),
        v("mapped-20", "{} for {body}. The target was {target}."),
        v("mapped-21", "{body} with {}. That's the efficiency bonus.").knowing("{target}"),
        v("mapped-22", "{body} makes {maps} maps on this leg. {} for this one."),
        v("mapped-23", "Map number {maps} on this leg: {body}, {}."),
        v("mapped-24", "{maps} planets mapped on this leg. {body} took {}."),
    ]),
    // {}: the species, "Tussock Propagito".
    (Topic::Sampled, &[
        v("sampled-1", "Third sample of {}. That one's done."),
        v("sampled-2", "{}: three samples, analysis complete."),
        v("sampled-3", "{} finished. Three samples, all good."),
        v("sampled-4", "{} is in the bag, all three samples."),
        v("sampled-5", "{} is complete. One more for Vista Genomics."),
        v("sampled-6", "{} sampled three times. That's all it takes."),
        v("sampled-7", "Done with {}. It was growing there long before we came."),
        v("sampled-8", "Three of three for {}."),
        v("sampled-9", "That's all three of {}."),
        v("sampled-10", "{}, sampled and done."),
        v("sampled-11", "The third one's in, and that's {}."),
        v("sampled-12", "We've got {}, start to finish."),
        v("sampled-13", "Analysis complete: {}."),
        v("sampled-14", "{} took three stops, and that was the last."),
        v("sampled-15", "Vista Genomics will want this one. {}, three samples."),
        v("sampled-16", "No more hunting for {}. That was number three."),
    ]),
    // {}: the species of the new entry, "Bacterium Aurasus".
    (Topic::Codex, &[
        v("codex-1", "New in your codex: {}."),
        v("codex-2", "{} goes into your codex. A new entry."),
        v("codex-3", "The codex has a new line: {}."),
        v("codex-4", "{}. The codex took it as new."),
        v("codex-5", "One more for your codex: {}."),
        v("codex-6", "{}, logged as a new entry."),
        v("codex-7", "New entry: {}."),
        v("codex-8", "{}. That's one more entry for you."),
        v("codex-9", "{}. That entry was still empty."),
        v("codex-10", "The codex didn't have {} from around here. It does now."),
        v("codex-11", "Another page for the codex: {}."),
        v("codex-12", "{} is in your codex now."),
        v("codex-13", "That fills a gap in your codex: {}."),
        v("codex-14", "Something new for the codex: {}."),
        v("codex-15", "{}, written down for good."),
        v("codex-16", "Your codex just grew by one. {}."),
    ]),
    // {}: what was done there, "a first map, 4 of 5 kinds of life sampled, 2 new codex entries".
    (Topic::Visit, &[
        v("visit-1", "Done on {body}: {}."),
        v("visit-2", "Leaving {body} with this: {}."),
        v("visit-3", "That was {body}. {}."),
        v("visit-4", "{body}, all told: {}."),
        v("visit-5", "So much for {body}: {}."),
        v("visit-6", "What we did on {body}: {}."),
        v("visit-7", "{body} is behind us. {}."),
        v("visit-8", "{}. Not bad for one stop on {body}."),
        v("visit-9", "Back to the stars. The count for {body}: {}."),
        v("visit-10", "We were on {body} for this: {}."),
        v("visit-11", "Up and away from {body}. {}."),
        v("visit-12", "The dust of {body} is still on the floor. {}."),
    ]),
    // {}: the leg so far, "31 jumps, 280 bodies scanned, 190 of them new, 4 planets mapped".
    (Topic::Trip, &[
        v("trip-1", "This leg so far: {}."),
        v("trip-2", "Since I started counting: {}."),
        v("trip-3", "The count for this leg: {}."),
        v("trip-4", "So far on this leg: {}."),
        v("trip-5", "{}. That's this leg so far."),
        v("trip-6", "Where we stand: {}."),
        v("trip-7", "While it's quiet, the numbers: {}."),
        v("trip-8", "{} on this leg."),
        v("trip-9", "This leg, in numbers: {}."),
        v("trip-10", "We've been busy: {}."),
    ]),
    (Topic::StarExit, &[
        v("star-exit-1", "That was close to the star."),
        v("star-exit-2", "We dropped out right next to a star."),
        v("star-exit-3", "We're very near that star. It's warm in here."),
        v("star-exit-4", "Close one. The star's right there."),
        v("star-exit-5", "We came out in the warm part."),
        v("star-exit-6", "So that's what a star looks like from this close."),
    ]),
    (Topic::NeutronBoost, &[
        v("neutron-boost-1", "Drive supercharged."),
        v("neutron-boost-2", "We borrowed speed from a dead star. It won't ask for it back."),
        v("neutron-boost-3", "Boosted. The next jump goes a lot farther."),
        v("neutron-boost-4", "The drive's charged up for one long jump now."),
        v("neutron-boost-5", "That dead star just gave us a push."),
        v("neutron-boost-6", "Through the cone and out again."),
        v("neutron-boost-7", "The drive's full of star now. I try not to think about it."),
        v("neutron-boost-8", "Supercharged, and still in one piece."),
    ]),
    (Topic::Rebuy, &[
        v("rebuy-1", "New ship, same pilot. I'm glad about the second part."),
        v("rebuy-2", "The insurance paid, so we're flying again."),
        v("rebuy-3", "I was in that one too. We both came out of it fine."),
        v("rebuy-4", "That was loud. This one's quieter."),
        v("rebuy-5", "We're back, and so is the ship."),
        v("rebuy-6", "Same ship as before, without the holes."),
        v("rebuy-7", "That one hurt. Let's go again."),
        v("rebuy-8", "Rebuy done. Same seat, same switches."),
        v("rebuy-9", "A new ship. I won't unpack just yet.").to(&[Cond::Habit(Habit::Bold)]),
        v("rebuy-10", "That hurt. You don't lose many ships.").to(&[Cond::Habit(Habit::Careful)]),
    ]),
    // {}: the ship's name, "Python Mk II".
    (Topic::ShipBought, &[
        v("ship-bought-1", "{}. I'll learn where everything is."),
        v("ship-bought-2", "So this is the {}."),
        v("ship-bought-3", "{}. It still smells new, I'm told."),
        v("ship-bought-4", "The {} is yours. Take us out when you're ready."),
        v("ship-bought-5", "{}. New walls, new noises."),
        v("ship-bought-6", "A new ship: {}. I like the look of it."),
        v("ship-bought-7", "Let's see how much fits into the {}.").to(&[Cond::Lately(Trade::Trader)]),
        v("ship-bought-8", "{}. I wonder who we'll scare with it.").to(&[Cond::Lately(Trade::Fighter)]),
        v("ship-bought-9", "The {}. How far does it jump, I wonder.").to(&[Cond::Lately(Trade::Explorer)]),
        v("ship-bought-10", "The {} is still clean. That won't last, with all the rocks we break.").to(&[Cond::Lately(Trade::Miner)]),
    ]),
    // {}: the jumps since the last station, "34".
    (Topic::LongTrip, &[
        v("long-trip-1", "{} jumps since the last station. I'd forgotten what walls look like."),
        v("long-trip-2", "Docked, after {} jumps."),
        v("long-trip-3", "A station, after {} jumps out there."),
        v("long-trip-4", "{} jumps without a station, and you still know how to dock."),
        v("long-trip-5", "After {} jumps, people again."),
        v("long-trip-6", "That was {} jumps in a row. The ship's earned a rest."),
        v("long-trip-7", "Between two dockings, {} jumps. A good run."),
        v("long-trip-8", "First station in {} jumps. Nice to hear the clamps."),
        v("long-trip-9", "Docked, {} jumps later. For you that's a normal trip.").to(&[Cond::Lately(Trade::Explorer)]),
    ]),
    (Topic::Asleep, &[
        v("asleep-1", "Zzz."),
        v("asleep-2", "Zzz. You have the ship."),
        v("asleep-3", "I'll rest my eyes for a bit."),
        v("asleep-4", "Zzz. Wake me if something happens."),
        v("asleep-5", "Long way to go. I'll nap."),
        v("asleep-6", "It's all very calm. Zzz."),
        v("asleep-7", "It's quiet. Good time for a nap."),
        v("asleep-8", "Zzz. You fly, I'll dream."),
        v("asleep-9", "Nap time. The market won't run off.").to(&[Cond::Lately(Trade::Trader)]),
        v("asleep-10", "Zzz. Wake me when we get to the rocks.").to(&[Cond::Lately(Trade::Miner)]),
        v("asleep-11", "I'll nap until someone shoots at us.").to(&[Cond::Lately(Trade::Fighter)]),
        v("asleep-12", "Eyes shut for a bit. The stars will still be there.").to(&[Cond::Lately(Trade::Explorer)]),
    ]),
    (Topic::Remark, &[
        v("remark-1", "Still here."),
        v("remark-2", "Nothing to report."),
        v("remark-3", "It's quiet. I've had a lot of quiet, and I still like it."),
        v("remark-4", "Just looking out the window."),
        v("remark-5", "The ship sounds fine. I've been listening to it for a while."),
        v("remark-6", "Good view from here."),
        v("remark-7", "I tried counting to a million. Got bored at four."),
        v("remark-8", "Space is mostly nothing, and I don't mind."),
        v("remark-10", "I like watching you fly."),
        v("remark-32", "Quiet out there."),
        v("remark-33", "No news."),
        v("remark-34", "Still flying."),
        v("remark-35", "I've been watching the stars go by. They take their time."),
        v("remark-36", "I could do this for years."),
        v("remark-37", "Every light out there's a place. I think about that."),
        v("remark-38", "Somewhere behind us there's a station with the lights on."),
        v("remark-39", "If it stays this calm, I'll start humming."),
        v("remark-40", "Steady as she goes. I've always wanted to say that."),
        v("remark-41", "I like this part, when nothing needs doing."),
        v("remark-42", "It's a big place, this."),
        v("remark-11", "I wonder where all those boxes go after us.").to(&[Cond::Lately(Trade::Trader)]),
        v("remark-12", "Everything has a price somewhere, and you seem to know where.").to(&[Cond::Lately(Trade::Trader)]),
        v("remark-13", "There's rock dust in everything here. I don't mind dust.").to(&[Cond::Lately(Trade::Miner)]),
        v("remark-14", "Rocks are good company. They don't say much.").to(&[Cond::Lately(Trade::Miner)]),
        v("remark-15", "Nobody's shooting at us. It makes a change.").to(&[Cond::Lately(Trade::Fighter)]),
        v("remark-16", "I've got used to the noise. This is almost too quiet.").to(&[Cond::Lately(Trade::Fighter)]),
        v("remark-17", "I keep an ear open for Thargoids now. That's your doing.").to(&[Cond::Lately(Trade::XenoHunter)]),
        v("remark-18", "So many stars, and we've only been to a few.").to(&[Cond::Lately(Trade::Explorer)]),
        v("remark-19", "I wonder what the next star looks like. I always do.").to(&[Cond::Lately(Trade::Explorer)]),
        v("remark-20", "Plants don't hurry either. I see why you like them.").to(&[Cond::Lately(Trade::Exobiologist)]),
        v("remark-21", "You do a lot of walking lately. I mostly float.").to(&[Cond::Lately(Trade::Mercenary)]),
        v("remark-22", "A duke still needs air like the rest. I find titles hard.").to(&[Cond::Side(Side::Empire), SETTLED]),
        v("remark-23", "The Empire has a great many manners. I've learned about half.").to(&[Cond::Side(Side::Empire), SETTLED]),
        v("remark-24", "Somewhere in the Federation there's a form for all this.").to(&[Cond::Side(Side::Federation), SETTLED]),
        v("remark-25", "Everyone in the Federation gets a vote. Nobody's asked me yet.").to(&[Cond::Side(Side::Federation), SETTLED]),
        v("remark-26", "Two big neighbours, and our side in between. I try not to lean.").to(&[Cond::Side(Side::Alliance), SETTLED]),
        v("remark-27", "Our side likes to talk things over first. I've come to like that.").to(&[Cond::Side(Side::Alliance), SETTLED]),
        v("remark-28", "I used to worry about pirates. Now we fly with them.").to(&[Cond::Power("Archon Delaine"), SETTLED]),
        v("remark-29", "We fly for a whole corporation. I still haven't seen a payslip.").to(&[Cond::Power("Li Yong-Rui"), SETTLED]),
        v("remark-30", "Utopia's a nice word. I keep looking for it on the map.").to(&[Cond::Power("Pranav Antal"), SETTLED]),
        v("remark-31", "People lower their voices when Grom comes up. I do too.").to(&[Cond::Power("Yuri Grom"), SETTLED]),
    ]),
    // The time together. Said up to 20 minutes after the mark, so no line says "this is number
    // 1,000"; and none may speak of time apart.
    (Topic::JumpsTogether, &[
        v("jumps-together-1", "{} jumps together."),
        v("jumps-together-2", "{} jumps now, you and me."),
        v("jumps-together-3", "We've made {} jumps together. I like the company."),
        v("jumps-together-4", "You did the flying for {} jumps. I did the counting."),
    ]),
    (Topic::LandingsTogether, &[
        v("landings-together-1", "{} landings together, all of them on the ground."),
        v("landings-together-2", "We've landed {} times, you and I."),
        v("landings-together-3", "That makes {} landings with me on board."),
        v("landings-together-4", "{} landings. I still like the part where the dust settles."),
    ]),
    (Topic::ScansTogether, &[
        v("scans-together-1", "We've scanned {} things together."),
        v("scans-together-2", "{} scans. I remember a few favourites."),
        v("scans-together-3", "That's {} scans since I came along."),
        v("scans-together-4", "{} scans so far, and the galaxy hasn't run out."),
    ]),
    (Topic::HoursTogether, &[
        v("hours-together-1", "{} of flying together."),
        v("hours-together-2", "We've flown {} together, and it went quickly."),
        v("hours-together-3", "{} in this cockpit, you and me. You've got the seat, I float."),
        v("hours-together-4", "That's {} of flying with you. I've enjoyed it."),
    ]),
    // {}: "a month", "half a year", "a year", "3 years".
    (Topic::TimeTogether, &[
        v("time-together-1", "{} since you first switched me on."),
        v("time-together-2", "It's been {} since we met. I didn't bring cake."),
        v("time-together-3", "{} ago you found my switch. I'm glad you did."),
        v("time-together-4", "You switched me on {} ago. I've liked it here since."),
    ]),
    // The work of the other trades (`work.rs`). A sum is of the whole stop and said up to ten minutes
    // later: "that stop", "there".
    // {}: the profit, "14.2 million".
    (Topic::BestSale, &[
        v("best-sale-1", "{} profit at one stop. Your best yet."),
        v("best-sale-2", "That's the most you've ever made at one stop: {}."),
        v("best-sale-3", "{} in profit, a new record for you."),
        v("best-sale-4", "You've never done better at a market: {}."),
        v("best-sale-5", "A record at the market: {} profit."),
    ]),
    // {}: the profit, "2.1 million".
    (Topic::Sold, &[
        v("sold-1", "Sold, with {} profit."),
        v("sold-2", "{} profit at that stop."),
        v("sold-3", "That cargo made {}."),
        v("sold-4", "We came out {} ahead there."),
        v("sold-5", "We're {} up on that cargo."),
        v("sold-6", "Sold, and we're richer by {}."),
        v("sold-7", "That cargo was worth more there, by {}."),
        v("sold-8", "{} for carrying boxes from one place to another."),
        v("sold-9", "The market was worth the stop: {}."),
        v("sold-12", "Good stop. {} more than we paid."),
        v("sold-13", "Bought low, sold high: {}."),
        v("sold-14", "{} better off after that sale."),
        v("sold-15", "The books say {} profit."),
        v("sold-10", "{} profit. That's quieter than a bounty.").to(&[Cond::Lately(Trade::Fighter)]),
        v("sold-11", "{} profit. The carrier can have some of it.").to(&[Cond::Habit(Habit::CarrierOwner)]),
    ]),
    // {}: what it brought, "8.4 million".
    (Topic::OreSold, &[
        v("ore-sold-1", "{} for what we dug up."),
        v("ore-sold-2", "Ore sold, {} in all."),
        v("ore-sold-3", "Those rocks paid {}."),
        v("ore-sold-4", "What we mined brought {}."),
        v("ore-sold-5", "{} for things that were just drifting around before."),
    ]),
    // {}: "784 tonnes", "one tonne".
    (Topic::Delivered, &[
        v("delivered-1", "{} delivered. Something's going to stand there one day."),
        v("delivered-2", "The construction site has {} more to build with."),
        v("delivered-3", "{} for the construction site."),
        v("delivered-4", "We've brought them {}, and they'll build with it."),
        v("delivered-5", "{} dropped off. I'd like to see it finished."),
        v("delivered-6", "That's {} unloaded at the site."),
        v("delivered-7", "Another {} for the builders."),
        v("delivered-8", "The builders can get on with it now. They have {} more."),
        v("delivered-9", "The site just took {} from us."),
        v("delivered-10", "We leave {} lighter, and the site's that much closer to done."),
        v("delivered-11", "{} off our hands and onto the site."),
    ]),
    // {}: what the core is of, "Void Opal".
    (Topic::Motherlode, &[
        v("motherlode-1", "There's a core in this one: {}."),
        v("motherlode-2", "{} at the core, and nobody's touched it yet."),
        v("motherlode-3", "This asteroid has a core. {}."),
        v("motherlode-4", "Core found, and it's {}."),
        v("motherlode-5", "{} inside. You'd never know from out here."),
        v("motherlode-6", "The prospector found a core: {}."),
        v("motherlode-7", "There's something in the middle of this one. It's {}.").to(&[Cond::NewTo(Family::Mining)]),
        v("motherlode-8", "{}, right at the core. You know what comes next.").to(&[Cond::Knows(Family::Mining, Level::Familiar)]),
    ]),
    // {}: the share of one thing, "44 % Painite". Half of all asteroids have under 19 % of anything.
    (Topic::RichRock, &[
        v("rich-rock-1", "{} in this rock."),
        v("rich-rock-2", "A rich one: {}."),
        v("rich-rock-3", "{}. Most rocks don't have half of that."),
        v("rich-rock-4", "This one's good: {}."),
        v("rich-rock-5", "The prospector says {}. That's a lot for one rock."),
        v("rich-rock-6", "{}. I think we'll stay a while."),
    ]),
    (Topic::Cracked, &[
        v("cracked-1", "It's open."),
        v("cracked-2", "Asteroid cracked."),
        v("cracked-3", "The rock's in pieces, and so far we aren't."),
        v("cracked-4", "That went off well. Bits everywhere."),
        v("cracked-5", "One asteroid fewer."),
        v("cracked-6", "I like the moment just before the bang."),
        v("cracked-7", "So that's what they look like inside.").to(&[Cond::NewTo(Family::Mining)]),
        v("cracked-8", "Open, and nobody in here even blinked.").to(&[Cond::Knows(Family::Mining, Level::Familiar)]),
    ]),
    // {}: the bounty, "1.4 million".
    (Topic::BigBounty, &[
        v("big-bounty-1", "{} for that one."),
        v("big-bounty-2", "That ship had {} on its head."),
        v("big-bounty-3", "That bounty was {}. They must have made some enemies."),
        v("big-bounty-4", "{}, for one ship."),
        v("big-bounty-5", "A big one: {} in bounty."),
        v("big-bounty-6", "Down, and worth {}."),
        v("big-bounty-13", "There goes {} worth of trouble."),
        v("big-bounty-14", "They were paying {} for that ship."),
        v("big-bounty-15", "{}, and that ship's in pieces."),
        v("big-bounty-16", "Got it. {} in bounty."),
        v("big-bounty-17", "Worth every shot: {}."),
        v("big-bounty-18", "That was {} flying around."),
        v("big-bounty-7", "That ship was worth {}. A hold full of gold takes longer.").to(&[Cond::Lately(Trade::Trader)]),
        v("big-bounty-8", "{} for one ship. We'd have to find a very good planet for that.").to(&[Cond::Lately(Trade::Explorer)]),
        v("big-bounty-9", "That was right under the Federation's nose, and worth {}.").to(&[Cond::Side(Side::Empire), Cond::HeldBy(Side::Federation)]),
        v("big-bounty-10", "Their space is tidier now, by {}. They could at least say thank you.").to(&[Cond::Side(Side::Federation), Cond::HeldBy(Side::Empire)]),
        v("big-bounty-11", "Worth {}. The neighbours won't miss that one.").to(&[Cond::Side(Side::Alliance), Cond::On(Ground::Rival)]),
        v("big-bounty-12", "{}. That pilot picked our ground to be wanted on.").to(&[Cond::On(Ground::Home)]),
    ]),
    // {}: what it paid, "6.5 million". Scouts pay a tenth of a million at most.
    (Topic::BigThargoid, &[
        v("big-thargoid-1", "The Thargoid's down. {} for it."),
        v("big-thargoid-2", "That was a big one. {}."),
        v("big-thargoid-3", "One Thargoid fewer, and {} for it."),
        v("big-thargoid-4", "{}. They don't pay that for the small ones."),
        v("big-thargoid-5", "{} for the Thargoid. I held very still."),
        v("big-thargoid-6", "That Thargoid won't be back. {}."),
        v("big-thargoid-7", "{} for one Thargoid."),
        v("big-thargoid-8", "The big one's gone, and we got {}."),
    ]),
    // {}: bounties and bonds paid out, "3.2 million".
    (Topic::Vouchers, &[
        v("vouchers-1", "{} paid out."),
        v("vouchers-2", "They paid {} for the lot."),
        v("vouchers-3", "Handed in: {}."),
        v("vouchers-4", "{} for all that shooting."),
        v("vouchers-5", "That's {} on the account."),
        v("vouchers-6", "The vouchers came to {}."),
        v("vouchers-7", "That shooting was worth {}."),
        v("vouchers-8", "We've turned the vouchers into {}."),
        v("vouchers-9", "It's {} for this round."),
        v("vouchers-10", "And that makes {} in vouchers."),
        v("vouchers-11", "{} for the vouchers."),
        v("vouchers-12", "All cashed in: {}."),
        v("vouchers-13", "They didn't argue. {}, paid in full."),
    ]),
    // {}: the reward, "2.3 million".
    (Topic::Target, &[
        v("target-1", "Target down, and {} for it."),
        v("target-2", "They paid {} for that one pilot."),
        v("target-3", "{} for the contract."),
        v("target-4", "That contract's closed: {}."),
        v("target-5", "One target fewer out there. {}."),
        v("target-6", "{} paid for that target."),
        v("target-7", "That one won't fly again. {}."),
        v("target-8", "The target's gone, and we're {} richer."),
    ]),
    // {}: the kills it asked for, "45".
    (Topic::Massacre, &[
        v("massacre-1", "The contract's done, all {} of them."),
        v("massacre-2", "{} kills, as ordered."),
        v("massacre-3", "They wanted {} down, and they got them."),
        v("massacre-4", "{} for one contract. That took some shooting."),
        v("massacre-5", "That contract wanted {} kills. Done."),
    ]),
    (Topic::FootMission, &[
        v("foot-mission-1", "Job done, and you walked out again."),
        v("foot-mission-2", "That job's done."),
        v("foot-mission-3", "Mission done, on your own two feet."),
        v("foot-mission-4", "They paid for the job. You did the walking."),
        v("foot-mission-5", "Done on foot. I kept the ship warm."),
        v("foot-mission-6", "A job on foot, finished."),
        v("foot-mission-7", "Back from the job in one piece."),
        v("foot-mission-8", "All done on the ground."),
        v("foot-mission-9", "The job's finished. Your legs did the hard part."),
    ]),
    // {}: what it brought, "12.7 million".
    (Topic::DataSold, &[
        v("data-sold-1", "The data sold for {}."),
        v("data-sold-2", "{} for the scans."),
        v("data-sold-3", "They paid {} for what we saw."),
        v("data-sold-4", "{} for looking at planets. I'd have done it for free."),
        v("data-sold-5", "Our scans are on the charts now, for {}."),
        v("data-sold-6", "All that looking around came to {}."),
    ]),
    // {}: what they brought, "137 million".
    (Topic::SamplesSold, &[
        v("samples-sold-1", "The samples brought {}."),
        v("samples-sold-2", "{} from Vista Genomics."),
        v("samples-sold-3", "{}, for things that grow on rocks."),
        v("samples-sold-4", "{} for the samples. That was worth the walk."),
        v("samples-sold-5", "They paid {} for what you picked up out there."),
        v("samples-sold-6", "Samples sold: {}."),
    ]),
    // {}: the session so far, "14 kills, worth 2.1 million, 3 missions done".
    (Topic::Tally, &[
        v("tally-1", "The session so far: {}."),
        v("tally-2", "So far: {}."),
        v("tally-3", "{}. That's us so far."),
        v("tally-4", "We've done this much: {}."),
        v("tally-5", "{} up to now."),
        v("tally-6", "Here's what we've got done: {}."),
        v("tally-7", "It adds up: {}."),
        v("tally-8", "Since we set out: {}."),
        v("tally-9", "I've been keeping count: {}."),
        v("tally-10", "If anyone asks what we've been up to: {}."),
        v("tally-11", "All told, {}."),
        v("tally-12", "Quick count: {}."),
        v("tally-13", "Adding it all up: {}."),
        v("tally-14", "The work so far: {}."),
        v("tally-15", "{}, and we're still flying."),
    ]),
    // Something they hardly do lately, once a session.
    (Topic::NewFor(Trade::Explorer), &[
        v("new-for-explorer-1", "Scanning systems for a change. I like this."),
        v("new-for-explorer-2", "So we're exploring. Let's see what's out here."),
        v("new-for-explorer-3", "We don't do this often, just looking around."),
    ]),
    (Topic::NewFor(Trade::Exobiologist), &[
        v("new-for-exobiologist-1", "Plants today. We don't do this often."),
        v("new-for-exobiologist-2", "You're sampling life now. I kept the engines warm."),
        v("new-for-exobiologist-3", "So it's biology today."),
    ]),
    (Topic::NewFor(Trade::Trader), &[
        v("new-for-trader-1", "We're hauling cargo for once."),
        v("new-for-trader-2", "Boxes in the hold. That's a change."),
        v("new-for-trader-3", "Trading's not our usual work. I could get used to it."),
    ]),
    (Topic::NewFor(Trade::Miner), &[
        v("new-for-miner-1", "We're mining. I don't see you do that much."),
        v("new-for-miner-2", "Rocks, for once."),
        v("new-for-miner-3", "Out among the asteroids. We don't get many days like this."),
    ]),
    (Topic::NewFor(Trade::Fighter), &[
        v("new-for-fighter-1", "That's a kill. We don't get into many fights."),
        v("new-for-fighter-2", "So the guns do work."),
        v("new-for-fighter-3", "You don't fight much. It didn't show."),
    ]),
    (Topic::NewFor(Trade::XenoHunter), &[
        v("new-for-xeno-hunter-1", "So it's Thargoids. You don't go after those often."),
        v("new-for-xeno-hunter-2", "Thargoids, for a change. I'd have been fine with a quiet day."),
        v("new-for-xeno-hunter-3", "We don't usually hunt Thargoids. I did notice."),
    ]),
    (Topic::NewFor(Trade::Mercenary), &[
        v("new-for-mercenary-1", "You were out on foot today. I watched the ship."),
        v("new-for-mercenary-2", "Boots today, not engines."),
        v("new-for-mercenary-3", "Work on foot. We don't do much of that."),
    ]),
    // What Cuppy noticed about them, once a session in place of a remark about nothing. Of what they
    // do, never of what they are, and nothing that scolds. No line for everybody: without a habit
    // there is nothing to say.
    (Topic::Habit, &[
        v("habit-1", "It gets rough when we fly. I've started to find it normal.").to(&[Cond::Habit(Habit::Bold)]),
        v("habit-2", "This ship's had a busy life lately. So have I.").to(&[Cond::Habit(Habit::Bold)]),
        v("habit-3", "You bring the ship home in one piece, and I appreciate that.").to(&[Cond::Habit(Habit::Careful)]),
        v("habit-4", "We've had very little smoke in here lately.").to(&[Cond::Habit(Habit::Careful)]),
        v("habit-5", "I've stopped asking why security looks at us like that.").to(&[Cond::Habit(Habit::Outlaw)]),
        v("habit-6", "There's usually a fine or a bounty with us. I'm used to it.").to(&[Cond::Habit(Habit::Outlaw)]),
        v("habit-7", "We keep to the rules, you and me. It's restful.").to(&[Cond::Habit(Habit::ByTheBook)]),
        v("habit-8", "We hardly ever get in trouble with the law.").to(&[Cond::Habit(Habit::ByTheBook)]),
        v("habit-9", "You rarely go to the same star twice. I like that.").to(&[Cond::Habit(Habit::Wanderer)]),
        v("habit-10", "With you, most systems are new ones.").to(&[Cond::Habit(Habit::Wanderer)]),
        v("habit-11", "You keep to the systems you know. They're good ones.").to(&[Cond::Habit(Habit::Local)]),
        v("habit-12", "By now there must be stations that know our paint.").to(&[Cond::Habit(Habit::Local)]),
        v("habit-13", "There's often a wing around us. I sleep better.").to(&[Cond::Habit(Habit::InAWing)]),
        v("habit-14", "We fly in company a lot. I like seeing other lights out there.").to(&[Cond::Habit(Habit::InAWing)]),
        v("habit-15", "A lot of what we carry ends up in a wall somewhere.").to(&[Cond::Habit(Habit::Builder)]),
        v("habit-16", "Somewhere out there, people are building with what we brought.").to(&[Cond::Habit(Habit::Builder)]),
        v("habit-17", "You've got a whole carrier, and you still sit in here with me.").to(&[Cond::Habit(Habit::CarrierOwner)]),
        v("habit-18", "A carrier's a big thing to park. I'm glad I'm small.").to(&[Cond::Habit(Habit::CarrierOwner)]),
        v("habit-19", "The engineers must know you by name.").to(&[Cond::Habit(Habit::Tinkerer)]),
        v("habit-20", "There's always something new bolted on. I keep finding it.").to(&[Cond::Habit(Habit::Tinkerer)]),
    ]),
    // The side of a pledged commander. Loyal and dry: Cuppy is on their side and still finds human
    // politics odd. Powers and superpowers may be teased, never other commanders, and nothing here
    // grades what the commander did. The Empire's lines are formal, the Federation's brisk, the
    // Alliance's plain; an independent Power has its own. What a line says of a Power stands in
    // the source that `side.rs` names. A recruit of under four weeks hears none that is [`SETTLED`].
    (Topic::HomeGround, &[
        v("home-ground-1", "We're on home ground."),
        v("home-ground-2", "This system's one of ours."),
        v("home-ground-3", "Friendly space. That's one thing less to watch."),
        v("home-ground-4", "Our Power holds this system."),
        v("home-ground-5", "Home ground. I'm a little less nervous here."),
        v("home-ground-6", "Our side runs this one."),
        v("home-ground-7", "Our colours fly here. It's customary to nod on the way in.").to(&[Cond::Side(Side::Empire)]),
        v("home-ground-8", "One of ours. Sit up straight.").to(&[Cond::Side(Side::Empire), SETTLED]),
        v("home-ground-9", "One of ours, all signed and stamped.").to(&[Cond::Side(Side::Federation)]),
        v("home-ground-10", "Ours. We can skip the small talk.").to(&[Cond::Side(Side::Federation), SETTLED]),
        v("home-ground-11", "We're among friends here, and not between the big two.").to(&[Cond::Side(Side::Alliance)]),
        v("home-ground-12", "This one's ours. The big two can go around it.").to(&[Cond::Side(Side::Alliance), SETTLED]),
        v("home-ground-13", "Delaine holds this one. The pirates here should be ours.").to(&[Cond::Power("Archon Delaine")]),
        v("home-ground-14", "This is company ground. I half expect a logo on the star.").to(&[Cond::Power("Li Yong-Rui")]),
        v("home-ground-15", "Utopia holds this one. Everyone means well here, I'm told.").to(&[Cond::Power("Pranav Antal")]),
        v("home-ground-16", "Grom's ground. I'll mind my manners.").to(&[Cond::Power("Yuri Grom")]),
    ]),
    // {}: the Power that holds it, "Jerome Archer".
    (Topic::RivalGround, &[
        v("rival-ground-1", "This is {}'s space."),
        v("rival-ground-2", "We're on {}'s ground now."),
        v("rival-ground-3", "Not one of ours. {} holds it."),
        v("rival-ground-4", "{} runs this system."),
        v("rival-ground-5", "It's {}'s system. I'll keep an eye on the scanner."),
        v("rival-ground-6", "The colours here are {}'s."),
        v("rival-ground-7", "This one's {}'s. The same Empire, and not at all the same court.").to(&[Cond::Side(Side::Empire), Cond::HeldBy(Side::Empire)]),
        v("rival-ground-8", "{}'s system. It's all one Empire, so we'll be polite about it.").to(&[Cond::Side(Side::Empire), Cond::HeldBy(Side::Empire), SETTLED]),
        v("rival-ground-9", "We're guests of {} here. Let's show the Federation some manners.").to(&[Cond::Side(Side::Empire), Cond::HeldBy(Side::Federation), SETTLED]),
        v("rival-ground-10", "{} has this one. I expect a lot of titles in here.").to(&[Cond::Side(Side::Federation), Cond::HeldBy(Side::Empire)]),
        v("rival-ground-11", "That's {}'s. Same Federation, different office.").to(&[Cond::Side(Side::Federation), Cond::HeldBy(Side::Federation)]),
        v("rival-ground-12", "{} means the Empire. We'll keep this visit short.").to(&[Cond::Side(Side::Alliance), Cond::HeldBy(Side::Empire)]),
        v("rival-ground-13", "One of {}'s. The Federation does like to spread out.").to(&[Cond::Side(Side::Alliance), Cond::HeldBy(Side::Federation)]),
        v("rival-ground-14", "{} holds this one. We're cousins, more or less.").to(&[Cond::Side(Side::Alliance), Cond::HeldBy(Side::Alliance)]),
        v("rival-ground-15", "On paper it's {}'s. That has never stopped Delaine.").to(&[Cond::Power("Archon Delaine")]),
        v("rival-ground-16", "{} has this market, for now.").to(&[Cond::Power("Li Yong-Rui")]),
        v("rival-ground-17", "They follow {} here. Utopia would call that a start.").to(&[Cond::Power("Pranav Antal")]),
        v("rival-ground-18", "{} holds it today. Grom takes the long view.").to(&[Cond::Power("Yuri Grom")]),
    ]),
    // A stronghold of theirs they had never been to.
    (Topic::Stronghold, &[
        v("stronghold-1", "This one's a stronghold of ours."),
        v("stronghold-2", "Our side's strong here. It's a stronghold."),
        v("stronghold-3", "You haven't seen this one yet: one of our strongholds."),
        v("stronghold-4", "Our Power holds this one with both hands."),
        v("stronghold-5", "A stronghold, and it's ours."),
        v("stronghold-6", "One of our strongholds. I'd say a bow is in order.").to(&[Cond::Side(Side::Empire)]),
        v("stronghold-7", "A stronghold of ours. It'll have a budget.").to(&[Cond::Side(Side::Federation)]),
        v("stronghold-8", "We've got a stronghold here. It helps to have a few, between those two.").to(&[Cond::Side(Side::Alliance)]),
        v("stronghold-9", "Stronghold. Delaine's people don't let go of things easily.").to(&[Cond::Power("Archon Delaine")]),
        v("stronghold-10", "We're strong here. Sirius would call it a good quarter.").to(&[Cond::Power("Li Yong-Rui")]),
        v("stronghold-11", "It's a stronghold of Utopia. Those two words look odd together.").to(&[Cond::Power("Pranav Antal")]),
        v("stronghold-12", "Grom has a stronghold here. I'd have been surprised if he didn't.").to(&[Cond::Power("Yuri Grom")]),
    ]),
    // This week at least twice as much was done against their Power here as for it.
    (Topic::Slipping, &[
        v("slipping-1", "This system's had a bad week for us."),
        v("slipping-2", "This one's slipping. Someone's been busy against us here."),
        v("slipping-3", "It isn't going well for our side here."),
        v("slipping-4", "Our side's behind in this system, by a lot."),
        v("slipping-5", "This is one of ours, and it may not stay that way."),
        v("slipping-6", "There's more being done against us here than for us."),
        v("slipping-7", "We're losing ground here. It won't go down well at court.").to(&[Cond::Side(Side::Empire)]),
        v("slipping-11", "The Empire's colours look a bit loose on this one.").to(&[Cond::Side(Side::Empire)]),
        v("slipping-12", "The vote's going against us here this week.").to(&[Cond::Side(Side::Federation)]),
        v("slipping-13", "Our side needs more friends in this system than it has.").to(&[Cond::Side(Side::Alliance)]),
        v("slipping-8", "Behind on this one. Someone will have to explain those numbers.").to(&[Cond::Side(Side::Federation)]),
        v("slipping-9", "There's no shortage of takers for this one, and they've been busy.").to(&[Cond::Side(Side::Alliance)]),
        v("slipping-10", "Someone's stealing this system from Delaine. That takes nerve, too.").to(&[Cond::Power("Archon Delaine")]),
    ]),
    // {}: "rank 12".
    (Topic::PowerRank, &[
        v("power-rank-1", "That's {} with our Power."),
        v("power-rank-2", "{} now."),
        v("power-rank-3", "They've moved you up to {}."),
        v("power-rank-4", "You're at {}. Our side's noticed you."),
        v("power-rank-5", "All those merits came to {}."),
        v("power-rank-6", "Up to {}. It does add up."),
        v("power-rank-7", "{}. You'll be hard to overlook at court.").to(&[Cond::Side(Side::Empire), NOTED]),
        v("power-rank-8", "{}. I believe that comes with more paperwork.").to(&[Cond::Side(Side::Federation)]),
        v("power-rank-9", "You've reached {}. Nobody here bows, but they did nod.").to(&[Cond::Side(Side::Alliance)]),
        v("power-rank-14", "The court's raised you to {}. There must have been a ceremony.").to(&[Cond::Side(Side::Empire), NOTED]),
        v("power-rank-15", "They'll have to find you a better chair at court. It's {}.").to(&[Cond::Side(Side::Empire), NOTED]),
        v("power-rank-16", "Approved: {}.").to(&[Cond::Side(Side::Federation)]),
        v("power-rank-17", "The Federation has you at {}. Your folder's getting thick.").to(&[Cond::Side(Side::Federation), NOTED]),
        v("power-rank-18", "It's {}, and nobody made a speech about it.").to(&[Cond::Side(Side::Alliance)]),
        v("power-rank-19", "Our side's agreed on {} for you.").to(&[Cond::Side(Side::Alliance)]),
        v("power-rank-10", "The company's moved you up: {}.").to(&[Cond::Power("Li Yong-Rui")]),
        v("power-rank-11", "It's {} for you. Delaine's people trust you now, whatever that's worth.").to(&[Cond::Power("Archon Delaine"), NOTED]),
        v("power-rank-12", "Up a step, to {}. Utopia must be up there somewhere.").to(&[Cond::Power("Pranav Antal")]),
        v("power-rank-13", "Grom gave you {}. I doubt he gives them out for smiling.").to(&[Cond::Power("Yuri Grom")]),
    ]),
    // {}: the Power, "Aisling Duval".
    (Topic::Pledged, &[
        v("pledged-1", "So we're with {} now."),
        v("pledged-2", "You've pledged to {}. I'm with you."),
        v("pledged-3", "We fly for {} from here on."),
        v("pledged-4", "{}, then. I'll try to be formal about it.").to(&[Cond::Side(Side::Empire)]),
        v("pledged-5", "{}, signed and sealed. I hope one of us read the contract.").to(&[Cond::Side(Side::Federation)]),
        v("pledged-6", "Pledged to {}. That keeps us clear of the big two.").to(&[Cond::Side(Side::Alliance)]),
        v("pledged-7", "We're with {} now, so I suppose I'm a pirate.").to(&[Cond::Power("Archon Delaine")]),
        v("pledged-8", "We work for {} now. I've never had an employer.").to(&[Cond::Power("Li Yong-Rui")]),
        v("pledged-9", "You've joined {}. I've always wanted to see a Utopia.").to(&[Cond::Power("Pranav Antal")]),
        v("pledged-10", "{} is our side now. I'll watch what I say.").to(&[Cond::Power("Yuri Grom")]),
    ]),
    (Topic::LeftPower, &[
        v("left-power-1", "No Power any more. It's you and me."),
        v("left-power-2", "We're on nobody's side now. That's fine too."),
        v("left-power-3", "We fly for ourselves from here on."),
    ]),
    // {}: the rank, "Squire", "Ensign".
    (Topic::OwnNavy, &[
        v("own-navy-1", "{}, in our own navy."),
        v("own-navy-2", "Our navy's made you {}."),
        v("own-navy-3", "Our side calls you {} now. They've been watching."),
        v("own-navy-4", "{} of the Empire. I'll say it in full when we have guests.").to(&[Cond::Side(Side::Empire)]),
        v("own-navy-5", "The Empire's made you {}.").to(&[Cond::Side(Side::Empire)]),
        v("own-navy-6", "In the Federal Navy you're {} now.").to(&[Cond::Side(Side::Federation)]),
        v("own-navy-7", "The Federation's promoted you to {}. That was quick, for them.").to(&[Cond::Side(Side::Federation)]),
    ]),
    (Topic::OtherNavy, &[
        v("other-navy-1", "{}, in the other side's navy."),
        v("other-navy-2", "You've got a rank with the other side too: {}."),
        v("other-navy-3", "So you're {} over there."),
        v("other-navy-4", "The Federation calls you {} now. We needn't bring it up at court.").to(&[Cond::Side(Side::Empire)]),
        v("other-navy-5", "{}, says the Empire. It does sound grand.").to(&[Cond::Side(Side::Federation)]),
    ]),
    // The engineers. What is said of a module must fit "the power plant", "the thrusters" and "life
    // support" (no "is", no "has"), and must stay true when an effect is put on later.
    // {}: the engineer, "Felicity Farseer", "The Dweller".
    (Topic::EngineerUnlocked, &[
        v("engineer-unlocked-1", "{} works for us now."),
        v("engineer-unlocked-2", "We're in with {}."),
        v("engineer-unlocked-3", "The workshop's open to us. {} let us in."),
        v("engineer-unlocked-4", "So that's what it took to win {} over."),
    ]),
    (Topic::EngineerBest, &[
        v("engineer-best-1", "{} does their best work for us now."),
        v("engineer-best-2", "That's grade five with {}."),
        v("engineer-best-3", "There's nothing {} keeps from us any more."),
        v("engineer-best-4", "{} has run out of grades to give us."),
    ]),
    // {}: the module, "the power plant", "the thrusters", "life support", "this module".
    (Topic::UpgradeFinished, &[
        v("upgrade-finished-1", "{}: grade five, and finished."),
        v("upgrade-finished-2", "We've got {} at full grade five now."),
        v("upgrade-finished-3", "The engineers have taken {} as far as grade five goes."),
        v("upgrade-finished-4", "Grade five on {}. I don't think there's a six."),
        v("upgrade-finished-5", "It took a lot of materials to get {} to grade five."),
        v("upgrade-finished-6", "That's everything grade five can do for {}."),
    ]),
    (Topic::EffectApplied, &[
        v("effect-applied-1", "There's an experimental effect on {} now."),
        v("effect-applied-2", "They've added an experimental effect to {}."),
        v("effect-applied-3", "The engineers tried something experimental on {}."),
        v("effect-applied-4", "An experimental effect for {}. I'd like to know how the experiment ended."),
        v("effect-applied-5", "That's the experimental effect on {} done."),
    ]),
    // {}: the upgrade on the Todo list, "Increased Range G5", "Mass Manager".
    (Topic::MaterialsReady, &[
        v("materials-ready-1", "That was the last material for {}."),
        v("materials-ready-2", "We've got everything for {}."),
        v("materials-ready-3", "{}: all the materials are on board."),
        v("materials-ready-4", "Nothing's missing for {} now."),
        v("materials-ready-5", "The materials for {} are complete."),
        v("materials-ready-6", "You can have {} done. The materials are all here."),
    ]),
];

/// How a warning is said once its jokes have been heard ([`super::brain`] knows when): short,
/// and only the fact.
pub const PLAIN: [(Topic, &[Variant]); 4] = [
    (Topic::Interdiction, &[v("interdiction-plain", "Interdiction."), v("interdiction-plain-2", "Another interdiction."), v("interdiction-plain-3", "Interdicted again.")]),
    (Topic::Heat, &[v("heat-plain", "Heat over 100 %."), v("heat-plain-2", "Over 100 % again."), v("heat-plain-3", "Heat's past 100 %."), v("heat-plain-4", "Too hot again.")]),
    (Topic::Hull, &[v("hull-plain", "Hull under half."), v("hull-plain-2", "Under half the hull again.")]),
    (Topic::Fuel, &[v("fuel-plain", "Low fuel. No star to scoop."), v("fuel-plain-2", "Fuel's low, and this star won't help.")]),
];

/// The variants of a topic.
pub fn variants(topic: Topic) -> &'static [Variant] {
    LINES.iter().find(|(t, _)| *t == topic).map_or(&[], |(_, lines)| lines)
}

/// Which variant comes next.
#[derive(Default)]
pub struct Turns {
    /// Where the round of each topic begins, so a restart doesn't begin with the same words.
    seed: usize,
    clock: u64,
    /// When each variant was last said, by its name: its turn, and the time if it was since the start.
    said: HashMap<&'static str, (u64, Option<Instant>)>,
    /// How often a topic had the choice between its two groups, by its first variant's name.
    choices: HashMap<&'static str, usize>,
}

/// Where variants with conditions fit, they are said so often: one of them one time in three, two
/// every other time, four or more (this many count) two times in three. Said two times in three
/// whatever their number, the same two "home ground" lines alternated for years.
const TINTED: usize = 4;
/// A variant with conditions is said once an evening: a topic often has only one that fits, and
/// the second "they picked the wrong ship" of an evening is one too many.
pub const TINT_RESTS: Duration = Duration::from_secs(8 * 3600);

impl Turns {
    pub fn new(seed: usize) -> Turns {
        Turns { seed, ..Turns::default() }
    }

    /// What was said before EDCAS started, the names of the variants from the oldest to the newest: they have their
    /// turn again after all others, so an evening doesn't begin with the words of the last one.
    pub fn remember(&mut self, said: &[String]) {
        for name in said {
            if let Some(v) = LINES.iter().chain(&PLAIN).flat_map(|(_, all)| all.iter()).find(|v| v.name == name) {
                self.clock += 1;
                self.said.insert(v.name, (self.clock, None));
            }
        }
    }

    /// The variant of `all` to say to `who` now; `None` when none fits. The one not heard for
    /// longest has its turn; those never heard come in the table's order, from the seed on.
    /// `fact` and `more`: what the moment is about.
    pub fn next(&mut self, now: Instant, all: &'static [Variant], who: &Who, fact: &str, more: &More) -> Option<&'static Variant> {
        let group = |tinted: bool| all.iter().filter(|v| v.is_tinted() == tinted && who.fits(v.when) && fact.contains(v.of) && more.is_enough_for(v)).collect::<Vec<_>>();
        let (plain, mut tinted) = (group(false), group(true));
        let fit = tinted.len().min(TINTED);
        if !plain.is_empty() {
            tinted.retain(|v| self.said.get(v.name).is_none_or(|(_, at)| at.is_none_or(|at| now.duration_since(at) >= TINT_RESTS)));
        }
        let group = if plain.is_empty() || tinted.is_empty() {
            if plain.is_empty() { tinted } else { plain }
        } else {
            let choices = self.choices.entry(all[0].name).or_default();
            *choices += 1;
            // The seed, so not every start of EDCAS begins with a tinted one. (Divided: its last digits
            // choose the variant below.)
            if (self.seed / 7 + *choices - 1) % (fit + 2) < fit { tinted } else { plain }
        };
        let count = group.len();
        let place = |i: usize| (i + count - self.seed % count) % count;
        let turn = |v: &Variant| self.said.get(v.name).map_or(0, |(turn, _)| *turn);
        let (_, next) = group.into_iter().enumerate().min_by_key(|(i, v)| (turn(v), place(*i)))?;
        self.clock += 1;
        self.said.insert(next.name, (self.clock, Some(now)));
        Some(next)
    }
}

/// The `n`th line of a topic (round and round), filled in ([`fill`]).
#[cfg(test)]
pub fn line(topic: Topic, n: usize, fact: &str, body: &str) -> String {
    let all = variants(topic);
    all.get(n % all.len().max(1)).map(|v| fill(v.text, fact, body, &More::examples())).unwrap_or_default()
}

/// A line with its fact, its planet's name and what else it names filled in; a name or a fact that
/// begins a sentence begins with a capital ("Planet 8", "One hour").
pub fn fill(text: &str, fact: &str, body: &str, more: &More) -> String {
    let mut text = text.replace("{}", fact).replace("{body}", body);
    for (name, words) in &more.0 {
        text = text.replace(name, words);
    }
    let capital = |sentence: &str| {
        let mut letters = sentence.chars();
        letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default()
    };
    text.split(". ").map(capital).collect::<Vec<_>>().join(". ")
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// How many variants a topic needs: what is met once in a life is heard once, what is met
    /// every week wears out (`docs/cuppy/BONDING-RESEARCH.md`, theme 12).
    fn variants_wanted(topic: Topic) -> std::ops::RangeInclusive<usize> {
        match topic {
            Topic::Landing | Topic::Footfall | Topic::Discovery | Topic::Mapping | Topic::NeutronStar | Topic::BlackHole | Topic::EarthLike => 1..=2,
            Topic::Interdiction | Topic::NeutronBoost | Topic::Rebuy | Topic::Rank | Topic::LongTrip | Topic::Asleep | Topic::Special(_) => 8..=12,
            Topic::Heat => 12..=16,
            // An explorer meets these every few minutes; up to 35 maps an evening, and with 8 lines the same one was
            // back within a day (16 months of journals, 2026-12-23).
            Topic::NewWorld | Topic::Mapped => 20..=28,
            Topic::Life | Topic::Sampled | Topic::Codex | Topic::Remark => 16..=24,
            Topic::SystemAllNew | Topic::SystemDone => 12..=16,
            Topic::Trip | Topic::Visit => 8..=12,
            Topic::Hull | Topic::Fuel | Topic::Credits | Topic::FarFromSol | Topic::Star | Topic::Planet | Topic::JumpRecord | Topic::StarExit | Topic::ShipBought | Topic::MaterialsReady => 3..=8,
            Topic::JumpsTogether | Topic::LandingsTogether | Topic::ScansTogether | Topic::HoursTogether | Topic::TimeTogether => 3..=8,
            // At every station of a trader or a fighter; in every long silence of an evening's work.
            Topic::Sold | Topic::Tally | Topic::Vouchers | Topic::Delivered | Topic::BigBounty => 11..=16,
            Topic::FootMission | Topic::Target | Topic::BigThargoid => 8..=12,
            t if t.is_trade_work() => 5..=8,
            Topic::NewFor(_) => 3..=3,
            Topic::HomeGround | Topic::RivalGround | Topic::Slipping | Topic::PowerRank | Topic::Stronghold => 5..=8,
            t if t.is_of_side() => 3..=4,
            // An engineer is met once in a life, and there are some forty; a workshop every few weeks.
            Topic::EngineerUnlocked | Topic::EngineerBest | Topic::FirstRung => 3..=4,
            Topic::UpgradeFinished | Topic::EffectApplied => 5..=8,
            // Two for each habit.
            _ => 0..=0,
        }
    }

    #[test]
    fn every_topic_stands_once_with_enough_different_lines_that_fit() {
        let mut seen = std::collections::HashSet::new();
        for (topic, lines) in LINES {
            assert!(seen.insert(*topic), "{topic:?} stands twice");
            let (plain, tinted): (Vec<_>, Vec<_>) = lines.iter().partition(|v| !v.is_tinted());
            assert!(variants_wanted(*topic).contains(&plain.len()), "{topic:?}: {} lines for everybody", plain.len());
            // Of a remark nobody can ever hear all: their Power is one of four, their trade one of seven.
            assert!(tinted.len() <= 12 || matches!(topic, Topic::Habit | Topic::Remark | Topic::PowerRank | Topic::NewWorld), "{topic:?}: {} lines for some", tinted.len());
            // (A line of one kind of planet has its fact in its own words.)
            let of_all: Vec<_> = lines.iter().filter(|v| v.of.is_empty()).collect();
            let facts = of_all.iter().filter(|v| v.text.contains("{}")).count();
            assert!(facts == 0 || facts == of_all.len(), "{topic:?}: all its lines name the fact, or none");
            for (i, Variant { text: l, .. }) in lines.iter().enumerate() {
                let longest = line(*topic, i, "Herbig Ae/Be star with a long name", "ABCDE 12 c a in Prua Phoe AB-C d12-3456");
                assert!(longest.chars().count() <= 200, "too long for the bubble: {longest}");
                assert!(!longest.contains('{'), "{longest}");
                assert_eq!(l.contains("{body}"), topic.names_body(), "{topic:?} names its planet, the others have none: {l}");
            }
        }
    }

    #[test]
    fn no_article_stands_before_a_fact_and_no_line_stands_twice() {
        let mut seen = std::collections::HashSet::new();
        for (topic, l) in LINES.iter().flat_map(|(t, all)| all.iter().map(move |v| (t, v.text))) {
            assert!(!format!(" {}", l.to_lowercase()).contains(" a {}"), "{topic:?}: {l}");
            assert!(seen.insert(l), "said of two topics: {l}");
        }
    }

    #[test]
    fn the_time_together_is_never_held_against_the_player() {
        for l in LINES.iter().filter(|(t, _)| t.is_together()).flat_map(|(_, all)| all.iter().map(|v| v.text)) {
            for word in ["away", "gone", "back", "miss", "wait", "long time", "without", "alone", "lonely", "again soon", "tomorrow", "every day", "in a row"] {
                assert!(!l.to_lowercase().contains(word), "\"{word}\" in: {l}");
            }
        }
    }

    #[test]
    fn every_habit_and_every_trade_new_for_somebody_has_its_lines() {
        for habit in Habit::ALL {
            assert_eq!(variants(Topic::Habit).iter().filter(|v| v.when == [Cond::Habit(habit)]).count(), 2, "{habit:?}");
        }
        for trade in Trade::ALL {
            assert_eq!(variants(Topic::NewFor(trade)).len(), 3, "{trade:?}");
        }
    }

    /// Cuppy speaks of what somebody does, never of what they are, and never of when or how long
    /// they play (`docs/cuppy/DEEPER.md`).
    #[test]
    fn nothing_is_said_of_who_somebody_is_or_when_they_play() {
        for l in LINES.iter().filter(|(t, _)| matches!(t, Topic::Habit | Topic::NewFor(_) | Topic::Tally)).flat_map(|(_, all)| all.iter().map(|v| v.text)) {
            for word in ["you're a ", "you are", "trader", "miner", "pirate", "fighter", "explorer", "tonight", "evening", "hour", "every day", "weeks", "again soon", "missed"] {
                assert!(!l.to_lowercase().contains(word), "\"{word}\" in: {l}");
            }
        }
    }

    /// Of the commander's side only Powers are spoken of, by the names the game gives them, and
    /// nothing grades what the commander did or asks more of them.
    #[test]
    fn a_side_is_a_voice_not_a_score() {
        for (topic, all) in LINES.iter().filter(|(t, _)| t.is_of_side()) {
            for v in all.iter() {
                for word in ["loyal", "traitor", "betray", "enem", "should do", "we need you", "more merits", "not enough", "disappoint", "always been", "we have always", "commander"] {
                    assert!(!v.text.to_lowercase().contains(word), "\"{word}\" in: {}", v.text);
                }
                let power = v.when.iter().find_map(|c| if let Cond::Power(p) = c { Some(*p) } else { None });
                assert!(power.is_none_or(|p| super::super::side::power(p).is_some_and(|(_, side)| side == Side::Independent)), "{topic:?}: a Power of a superpower speaks as that does: {}", v.text);
            }
        }
    }

    #[test]
    fn every_kind_of_special_planet_has_its_lines() {
        for kind in Kind::ALL {
            assert!(!variants(Topic::Special(kind)).is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn a_line_begins_with_a_capital_whatever_fills_it() {
        let hours: Vec<String> = (0..2).map(|n| line(Topic::HoursTogether, n, "one hour", "")).collect();
        assert_eq!(hours[0], "One hour of flying together.");
        assert_eq!(hours[1], "We've flown one hour together, and it went quickly.");
        assert!(line(Topic::Life, 0, "2 kinds of life", "planet 8").starts_with("Planet 8 shows"));
        assert_eq!(line(Topic::Planet, 1, "water world", ""), "New kind of planet for you. Water world.");
        assert_eq!(line(Topic::Special(Kind::Light), 2, "0.026 g", "planet 8"), "0.026 g. Planet 8 barely holds on to its own dust.");
    }

    #[test]
    fn the_variants_go_round_from_the_seed_on() {
        let all = variants(Topic::Star);
        for seed in [0, 4, 1_766_000_003] {
            let (mut turns, now) = (Turns::new(seed), Instant::now());
            for n in 0..2 * all.len() + 1 {
                // As it was before lines had conditions: one after another, whoever listens.
                let who = Who { side: Some(Side::Empire), ..Who::default() };
                assert_eq!(turns.next(now, all, &who, "", &More::default()), Some(&all[(seed + n) % all.len()]), "seed {seed}, the {n}th");
            }
        }
    }

    /// One moment, with a word of its own for a trader, for the Empire's side and for rival ground.
    const PULLED: &[Variant] = &[
        v("test-1", "Plain one."),
        v("test-2", "Plain two."),
        v("test-3", "To a trader.").to(&[Cond::Lately(Trade::Trader)]),
        v("test-4", "To the Empire's side.").to(&[Cond::Side(Side::Empire)]),
        v("test-5", "On rival ground.").to(&[Cond::On(Ground::Rival)]),
        v("test-6", "To an Imperial trader.").to(&[Cond::Lately(Trade::Trader), Cond::Side(Side::Empire)]),
    ];

    /// What is said to `who` of [`PULLED`], `minutes` apart.
    fn said_to(who: &Who, minutes: u64, times: u64) -> Vec<&'static str> {
        let (mut turns, start) = (Turns::new(0), Instant::now());
        (0..times).map(|n| turns.next(start + Duration::from_secs(60 * minutes * n), PULLED, who, "", &More::default()).unwrap().name).collect()
    }

    #[test]
    fn a_line_is_tinted_for_whoever_listens() {
        let trader = Who { lately: Some(Trade::Trader), ..Who::default() };
        let imperial = Who { side: Some(Side::Empire), ..Who::default() };
        let rival = Who { side: Some(Side::Federation), ground: Ground::Rival, ..Who::default() };
        let nobody = Who::default();
        assert_eq!(said_to(&nobody, 500, 4), ["test-1", "test-2", "test-1", "test-2"]);
        assert_eq!(said_to(&trader, 500, 6), ["test-3", "test-1", "test-2", "test-3", "test-1", "test-2"], "one that fits: one time in three");
        assert_eq!(said_to(&imperial, 500, 3), ["test-4", "test-1", "test-2"]);
        assert_eq!(said_to(&rival, 500, 3), ["test-5", "test-1", "test-2"]);
        // Several fit: they take turns, and come oftener.
        let both = Who { lately: Some(Trade::Trader), ..imperial };
        assert_eq!(said_to(&both, 500, 6), ["test-3", "test-4", "test-6", "test-1", "test-2", "test-3"]);
        // Another start of EDCAS begins elsewhere.
        let first = |seed: usize| Turns::new(seed).next(Instant::now(), PULLED, &trader, "", &More::default()).unwrap().name;
        assert_eq!((0..210).filter(|s| first(*s) == "test-3").count(), 70, "one start in three");
        // Moments that come thick: the one that fits rests eight hours.
        assert_eq!(said_to(&trader, 80, 8), ["test-3", "test-1", "test-2", "test-1", "test-2", "test-1", "test-2", "test-1"]);
        // Nothing for everybody, and nothing that fits: silence.
        assert_eq!(Turns::new(0).next(Instant::now(), &PULLED[2..], &nobody, "", &More::default()), None);
    }

    #[test]
    fn a_line_names_only_what_is_known_and_speaks_of_its_own_kind() {
        let said = |fact: &str, more: &More| {
            let (mut turns, start) = (Turns::new(0), Instant::now());
            let all = variants(Topic::NewWorld);
            // Far apart, so none rests: every variant that can come does.
            (0..4 * all.len() as u32).map(|n| turns.next(start + n * TINT_RESTS, all, &Who::default(), fact, more).unwrap()).collect::<Vec<_>>()
        };
        let bare = said("high metal content body", &More::default());
        assert!(bare.iter().all(|v| v.of.is_empty() && !["{far}", "{gravity}", "{heat}"].iter().any(|n| v.text.contains(n))));
        let water = said("terraformable water world", &More::examples());
        for of in ["terraformable", "water world"] {
            assert!(water.iter().any(|v| v.of == of), "{of}");
        }
        assert!(!water.iter().any(|v| v.of == "ammonia world" || v.of == "Earth-like"));
        assert!(water.iter().any(|v| v.text.contains("{far}")));
        for v in water.iter().chain(&bare) {
            assert!(!fill(v.text, "ice", "8 a", &More::examples()).contains('{'), "{}", v.text);
        }
    }

    #[test]
    fn an_evening_does_not_begin_with_the_words_of_the_last_one() {
        let (now, all, who, more) = (Instant::now(), variants(Topic::Codex), Who::default(), More::default());
        for seed in 0..all.len() {
            let mut turns = Turns::new(seed);
            let yesterday: Vec<String> = (0..5).map(|_| turns.next(now, all, &who, "", &more).unwrap().name.to_string()).collect();
            // Another start, at the same place of the round, and a name no line has any more.
            let mut turns = Turns::new(seed);
            turns.remember(&[&["gone-1".to_string()], &yesterday[..]].concat());
            let today: Vec<&str> = (0..all.len()).map(|_| turns.next(now, all, &who, "", &more).unwrap().name).collect();
            assert_eq!(today[all.len() - 5..], yesterday, "after all the others, the oldest first");
        }
    }

    /// Facts and numbers as they come: "one probe", "1 of 12".
    #[test]
    fn a_kind_of_planet_is_one_the_chronicle_names() {
        for v in LINES.iter().flat_map(|(_, all)| all.iter()).filter(|v| !v.of.is_empty()) {
            assert!(["terraformable", "water world", "ammonia world", "Earth-like"].contains(&v.of), "{}", v.name);
        }
    }

    #[test]
    fn each_variant_has_a_name_of_its_own() {
        let mut seen = std::collections::HashSet::new();
        for v in LINES.iter().flat_map(|(_, all)| all.iter()).chain(PLAIN.iter().flat_map(|(_, all)| all.iter())) {
            assert!(seen.insert(v.name), "two variants are called {}", v.name);
            assert!(v.name.split('-').count() > 1 && v.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{}", v.name);
        }
        for (topic, all) in LINES {
            let family = |v: &Variant| v.name.rsplit_once('-').map(|(f, _)| f);
            assert!(all.iter().all(|v| family(v) == family(&all[0])), "{topic:?}: its variants share the name before the number");
        }
    }

    // The voice (`docs/cuppy/LINES.md`, "Voice"). What follows holds the part of it a test can hold.

    /// What Cuppy never says: praise off the shelf, a feeling named instead of shown, the jokes
    /// about its own notebook, the nameless "somebody" who did it, the aside that corrects the
    /// sentence before it, and the marks of written copy.
    const NEVER: &[&str] = &[
        "well done", "congratulations", "well found", "well flown", "well deserved", "nicely done", "good work", "good job", "splendid", "magnificent", "wonderful",
        "impressive", "pleased", "satisfied", "impressed", "proud", "delighted", "i approve",
        "the list", "lists", "a note", "on file", "written it down", "wrote it", "checked twice", "looked it up",
        "somebody", "i mean", "honestly", "indeed", "not that i", "less a ", "not just", "more than just", "as planned",
        "!", ";", "\u{2014}", "\u{2013}", "\u{2026}",
    ];

    /// Cuppy talks, so it contracts: "I'm", "it's", "don't". The full forms read as a manual.
    const UNCONTRACTED: &[&str] = &[
        " do not ", " does not ", " did not ", " is not ", " are not ", " was not ", " were not ", " has not ", " have not ", " had not ", " will not ", " would not ",
        " could not ", " cannot ", " i am ", " i will ", " i would ", " it is ", " that is ", " we are ", " you are ", " there is ", " they are ",
    ];

    pub fn sentences(l: &str) -> Vec<&str> {
        l.split(". ").flat_map(|s| s.split("? ")).filter(|s| !s.is_empty()).collect()
    }

    #[test]
    fn no_line_uses_what_cuppy_never_says() {
        for (topic, l) in LINES.iter().flat_map(|(t, all)| all.iter().map(move |v| (t, v.text))).chain(PLAIN.iter().flat_map(|(t, all)| all.iter().map(move |v| (t, v.text)))) {
            holds_the_voice(&format!("{topic:?}"), l);
        }
    }

    /// The part of the voice a single line can break; `of`: what the line is about.
    pub fn holds_the_voice(of: &str, l: &str) {
        let spoken = format!(" {} ", l.to_lowercase().replace('.', " "));
        for never in NEVER {
            assert!(!l.to_lowercase().contains(never), "{of} says \"{never}\" (docs/cuppy/LINES.md, Voice): {l}");
        }
        for full in UNCONTRACTED {
            assert!(!spoken.contains(full), "{of}: \"{}\" is contracted when spoken (docs/cuppy/LINES.md, Voice): {l}", full.trim());
        }
        assert!(sentences(l).len() <= 3, "{of}: a line of more than three sentences: {l}");
        assert!(l.chars().count() <= 200, "{of}: too long for the bubble: {l}");
    }

    /// No one way to build a line may rule a topic: the short verdict at the end ("Rude."), the
    /// line of three sentences (fact, praise, twist), the same first words. And where there are
    /// four variants or more, at least a quarter of them say the thing in one sentence.
    #[test]
    fn no_shape_rules_a_topic() {
        for (topic, all) in LINES {
            let lines: Vec<&str> = all.iter().map(|v| v.text).collect();
            let some = (lines.len() / 4).max(1);
            let count = |what: &dyn Fn(&[&str]) -> bool| lines.iter().filter(|l| what(&sentences(l))).count();
            let verdicts = count(&|s| s.len() > 1 && !s[s.len() - 1].contains('{') && s[s.len() - 1].split(' ').count() <= 3);
            assert!(verdicts <= some, "{topic:?}: {verdicts} of {} lines end in a sentence of three words or fewer, {some} may", lines.len());
            let long = count(&|s| s.len() >= 3);
            assert!(long <= some, "{topic:?}: {long} of {} lines have three sentences or more, {some} may", lines.len());
            assert_eq!(count(&|s| s.len() > 3), 0, "{topic:?}: a line of more than three sentences");
            let plain = count(&|s| s.len() == 1);
            assert!(lines.len() < 4 || plain >= lines.len() / 4, "{topic:?}: only {plain} of {} lines are one sentence", lines.len());
            for l in lines.iter() {
                let alike = lines.iter().filter(|other| other.split(' ').take(2).eq(l.split(' ').take(2))).count();
                assert!(alike <= 2, "{topic:?}: {alike} lines begin like: {l}");
            }
        }
    }
}
