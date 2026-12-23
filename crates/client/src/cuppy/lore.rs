//! What Cuppy knows of the galaxy: a table of subjects, each with a few facts, each fact with its
//! source and the line Cuppy makes of it (`docs/cuppy/DEEPER.md`, "The galaxy"). The owner reads it
//! in `docs/cuppy/LORE.md`, which is made from this table (`lore_doc.rs`).
//!
//! **Before adding a fact:**
//! - **It needs a source that was opened and read for it.** What cannot be confirmed is left out,
//!   however well known it seems; a language model's memory is not a source.
//! - **Only what doesn't change**: history and nature. Who holds a system or what a station sells
//!   comes from the journal at that moment, or isn't said. A year is named, never "ten years ago".
//! - **The fact is taken, not the sentence.** The line is Cuppy's own, by the rules under "Voice" in
//!   `docs/cuppy/LINES.md`; the tests of [`super::lines`] run over these lines too.
//! - **No directions.** Cuppy speaks of where the commander is and what they found, never of where
//!   something else is to be found.
//!
//! **Each fact once.** What was told is kept in Cuppy's memory file by the fact's name
//! ([`Fact::id`]), so a name never changes and is never given again. A subject with three facts has
//! something new on three visits and is silent after. A fact therefore has one line for everybody,
//! and at most a few more for a side or a trade, of which one is said instead ([`Fact::line`]).
//!
//! **To whom.** In a [`Family`] of subjects a fact has the levels it is told at: hints to somebody new,
//! plain facts to somebody familiar, how things connect to an expert ([`super::knows`]). An expert no
//! longer hears the basics.
//!
//! **Keys** are what the game writes in every language: a system's address, a station's market
//! number, a codex entry's symbol. A subject may have several (the Pleiades are nine systems), and a
//! place several subjects (Sirius the star, Sirius the corporation's home).

use std::collections::BTreeSet;
use std::sync::OnceLock;

use super::knows::{Family, Level};
use super::lines::{v, Variant};
use super::who::{Cond, Side, Trade, Who};
use super::Mood;

/// By what the journal tells a subject.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A system's address.
    System(i64),
    /// A station's market number.
    Station(i64),
    /// How a settlement's symbol begins, without its `$`.
    Site(&'static str),
    /// A codex entry's symbol without `$Codex_Ent_` and `_Name;`; one that ends in `*` is how it begins.
    Codex(&'static str),
    /// A genus of life, as [`Key::Codex`]: `Bacterial_Genus`.
    Genus(&'static str),
    /// How the type of a signal the ship dropped at begins.
    Signal(&'static str),
    /// A ship's symbol; `*` as in [`Key::Codex`].
    Ship(&'static str),
    Engineer(i64),
    Kin(Kin),
}

/// What touches Cuppy itself at a Guardian site, beyond being there: it is a piece of a Guardian machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kin {
    /// A Sentinel attacked.
    Sentinel,
    /// The parts of a destroyed Sentinel were picked up.
    Wreck,
    /// A relic was taken into the hold.
    Relic,
    /// A Guardian module was bought for the ship.
    Part,
    /// They leave after a while.
    Leaving,
}

/// What the commander met, as the journal has it.
#[derive(Clone, Copy, Debug)]
pub enum Met<'a> {
    System(i64),
    Station(i64),
    Site(&'a str),
    Codex(&'a str),
    Genus(&'a str),
    Signal(&'a str),
    Ship(&'a str),
    Engineer(i64),
    Kin(Kin),
}

impl Key {
    fn is(&self, met: Met) -> bool {
        let like = |key: &str, text: &str| !text.is_empty() && key.strip_suffix('*').map_or(key == text, |begin| text.starts_with(begin));
        match (*self, met) {
            (Key::System(a), Met::System(b)) | (Key::Station(a), Met::Station(b)) | (Key::Engineer(a), Met::Engineer(b)) => a == b,
            // Without its `$` it is a name people gave.
            (Key::Site(k), Met::Site(t)) => t.strip_prefix('$').is_some_and(|t| t.starts_with(k)),
            (Key::Signal(k), Met::Signal(t)) => t.trim_start_matches('$').starts_with(k),
            (Key::Codex(k), Met::Codex(t)) | (Key::Genus(k), Met::Genus(t)) => like(k, stem(t)),
            (Key::Ship(k), Met::Ship(t)) => like(k, &t.to_lowercase()),
            (Key::Kin(a), Met::Kin(b)) => a == b,
            _ => false,
        }
    }
}

/// A codex symbol without what they all have: `Fumarole_WaterGeysers`.
fn stem(symbol: &str) -> &str {
    symbol.trim_start_matches("$Codex_Ent_").trim_end_matches("_Name;")
}

/// Where a fact comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum Source {
    /// An article of the English Wikipedia, by its title.
    Wikipedia(&'static str),
    /// A GalNet article: title and date, as Frontier's archive has them.
    GalNet(&'static str, &'static str),
    /// A place in the Galactic Exploration Catalog on edastro.com: number and name.
    Catalog(u32, &'static str),
    /// An article of the Elite Dangerous Wiki, by its title.
    Wiki(&'static str),
    /// Another page: whose it is and what of, and its address.
    Page(&'static str, &'static str),
    /// Measured by EDCAS itself.
    Edcas(&'static str),
    /// None, for it states nothing: a feeling of Cuppy's own, or a hint.
    Own,
}

/// What sort of fact it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub enum Sort {
    /// The game's own story.
    Lore,
    /// What players did.
    Players,
    /// True of the real sky or the real world.
    Science,
    /// From the finds and measurements players share.
    Measured,
    /// No fact at all but a feeling of Cuppy's, at a Guardian site. It hints and claims nothing.
    Own,
    /// No fact either: a hint or a mood for somebody new, which gives nothing away.
    Hint,
}

/// The day the first facts were read. Facts read later get a day of their own.
const READ: &str = "2026-12-22";
/// The day the whole table was read against other sources, and what didn't hold was corrected.
const REVIEWED: &str = "2026-12-23";

/// One thing Cuppy knows.
#[derive(Debug, PartialEq)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct Fact {
    pub sort: Sort,
    pub source: Source,
    /// Further sources that tell the same.
    pub also: &'static [Source],
    /// The day the sources were read.
    pub read: &'static str,
    /// The fact in plain words, for whoever checks it.
    pub says: &'static str,
    pub mood: Mood,
    /// The lowest and the highest level it is told at, in a subject of a family.
    pub levels: (Level, Level),
    /// The first is for everybody and gives the fact its name.
    pub lines: &'static [Variant],
}

impl Fact {
    const fn new(sort: Sort, source: Source, says: &'static str, lines: &'static [Variant]) -> Fact {
        Fact { sort, source, also: &[], read: READ, says, mood: Mood::Thinking, levels: (Level::New, Level::Expert), lines }
    }

    const fn also(self, also: &'static [Source]) -> Fact {
        Fact { also, ..self }
    }

    /// Corrected in the review, by the sources it names now.
    const fn reviewed(self) -> Fact {
        Fact { read: REVIEWED, ..self }
    }

    const fn glad(self) -> Fact {
        Fact { mood: Mood::Happy, ..self }
    }

    const fn uneasy(self) -> Fact {
        Fact { mood: Mood::Worried, ..self }
    }

    const fn told_at(self, lowest: Level, highest: Level) -> Fact {
        Fact { levels: (lowest, highest), ..self }
    }

    /// A feeling for whoever isn't at home here yet.
    const fn early(self) -> Fact {
        self.told_at(Level::New, Level::Familiar)
    }

    /// One of the basics: an expert knows it.
    const fn basic(self) -> Fact {
        self.told_at(Level::Familiar, Level::Familiar)
    }

    /// No basic, but too much for a newcomer.
    const fn known(self) -> Fact {
        self.told_at(Level::Familiar, Level::Expert)
    }

    /// Lesser known, or how things connect.
    const fn expert(self) -> Fact {
        self.told_at(Level::Expert, Level::Expert)
    }

    /// Whether it is for somebody of this level. Of whom nothing is known gets the plain facts.
    pub fn suits(&self, level: Option<Level>) -> bool {
        let level = level.unwrap_or(Level::Familiar);
        self.levels.0 <= level && level <= self.levels.1
    }

    /// Every source it has.
    #[cfg(test)]
    pub fn sources(&self) -> impl Iterator<Item = Source> {
        std::iter::once(self.source).chain(self.also.iter().copied())
    }

    /// Its name, by which it is remembered.
    pub fn id(&self) -> &'static str {
        self.lines[0].name
    }

    /// Its line for whoever listens: one meant for them where there is one.
    pub fn line(&'static self, who: &Who) -> &'static Variant {
        self.lines.iter().find(|v| !v.when.is_empty() && who.fits(v.when)).unwrap_or(&self.lines[0])
    }
}

#[derive(Debug, PartialEq)]
pub struct Subject {
    pub name: &'static str,
    pub keys: &'static [Key],
    /// A landmark: the first visit ranks with a special planet.
    pub great: bool,
    /// How well they know this family decides which facts are told; `None`: all, to everybody.
    pub family: Option<Family>,
    pub facts: &'static [Fact],
}

impl Subject {
    /// Cuppy's own feelings, not facts.
    pub fn is_of_an_engineer(&self) -> bool {
        self.keys.iter().any(|k| matches!(k, Key::Engineer(_)))
    }

    pub fn is_own(&self) -> bool {
        self.facts[0].sort == Sort::Own
    }

    const fn new(name: &'static str, keys: &'static [Key], facts: &'static [Fact]) -> Subject {
        Subject { name, keys, great: false, family: None, facts }
    }

    const fn great(self) -> Subject {
        Subject { great: true, ..self }
    }

    const fn of(self, family: Family) -> Subject {
        Subject { family: Some(family), ..self }
    }
}

/// All subjects.
pub fn subjects() -> impl Iterator<Item = &'static Subject> {
    [KIN, PLACES, SKY, SHIPS, GUARDIANS, THARGOIDS, CODEX, LIFE].into_iter().flatten()
}

/// The subjects of what was met, in the table's order.
pub fn of(met: Met) -> Vec<&'static Subject> {
    subjects().filter(|s| s.keys.iter().any(|k| k.is(met))).collect()
}

/// The next fact of these subjects for `who` that wasn't told yet: the first subject's before the
/// second's, and within a family what asks for the most knowledge.
pub fn untold<'a>(subjects: impl IntoIterator<Item = &'a &'static Subject>, told: &BTreeSet<String>, who: &Who) -> Option<&'static Fact> {
    let level = |s: &Subject| s.family.map_or(Some(Level::New), |f| who.knows.of(f));
    let facts = subjects.into_iter().flat_map(|s| s.facts.iter().map(move |f| (*s, f)));
    let open: Vec<_> = facts.filter(|(s, f)| f.suits(level(s)) && !told.contains(f.id())).collect();
    let family = open.first()?.0.family;
    // (The last of several equals is the greatest, and the first in the table goes first.)
    open.into_iter().rev().filter(|(s, _)| s.family == family).max_by_key(|(_, f)| f.levels.0).map(|(_, f)| f)
}

/// "41 of 180 things told".
pub fn in_words(told: &BTreeSet<String>) -> String {
    static ALL: OnceLock<BTreeSet<&'static str>> = OnceLock::new();
    let all = ALL.get_or_init(|| subjects().flat_map(|s| s.facts).map(Fact::id).collect());
    format!("{} of {} things told, each only once", told.iter().filter(|id| all.contains(id.as_str())).count(), all.len())
}

/// The English name of a codex entry that is no form of life, by its symbol: "sulphur dioxide
/// fumarole". `scripts/cuppy/codex.py` makes the table.
pub fn codex_name(symbol: &str) -> Option<&'static str> {
    #[derive(serde::Deserialize)]
    struct Names {
        names: std::collections::HashMap<String, String>,
    }
    static NAMES: OnceLock<Names> = OnceLock::new();
    let names = NAMES.get_or_init(|| serde_json::from_str(include_str!("../../data/codex_names.json")).expect("data/codex_names.json is valid"));
    names.names.get(stem(symbol)).map(String::as_str)
}

use Key::{Codex, Engineer, Genus, Ship, Signal, Site, Station, System};
use Source::{Catalog, Edcas, GalNet, Page, Wiki, Wikipedia};

const fn lore(source: Source, says: &'static str, lines: &'static [Variant]) -> Fact {
    Fact::new(Sort::Lore, source, says, lines)
}

const fn players(source: Source, says: &'static str, lines: &'static [Variant]) -> Fact {
    Fact::new(Sort::Players, source, says, lines)
}

const fn science(source: Source, says: &'static str, lines: &'static [Variant]) -> Fact {
    Fact::new(Sort::Science, source, says, lines)
}

/// Cuppy's own: `when` says at what.
const fn own(when: &'static str, lines: &'static [Variant]) -> Fact {
    Fact::new(Sort::Own, Source::Own, when, lines)
}

/// For somebody new: it gives nothing away.
const fn hint(when: &'static str, lines: &'static [Variant]) -> Fact {
    Fact::new(Sort::Hint, Source::Own, when, lines).told_at(Level::New, Level::New)
}

const fn measured(source: Source, says: &'static str, lines: &'static [Variant]) -> Fact {
    Fact::new(Sort::Measured, source, says, lines)
}

/// The article on the game: its superpowers, its wars, its history. It has mistakes (five of the
/// nineteen facts first taken from it, by GalNet), so a fact names a second source.
const GAME: Source = Wikipedia("Elite Dangerous");
/// GalNet's own history of the Federation.
const ACCORD: Source = GalNet("The Founding of the Federation", "05 JUL 3301");
/// The habitats of life, from 99,233 finds players shared.
const FINDS: Source = Edcas("the habitats of life from 99,233 shared finds, crates/common/data/exobiology.json");

const EMPIRE: &[Cond] = &[Cond::Side(Side::Empire)];
const FEDERATION: &[Cond] = &[Cond::Side(Side::Federation)];
const ALLIANCE: &[Cond] = &[Cond::Side(Side::Alliance)];
const TRADER: &[Cond] = &[Cond::Lately(Trade::Trader)];
const XENO: &[Cond] = &[Cond::Lately(Trade::XenoHunter)];
const EXPLORER: &[Cond] = &[Cond::Lately(Trade::Explorer)];

/// Systems and stations with a story.
pub const PLACES: &[Subject] = &[
    Subject::new("Sol", &[System(10_477_373_803)], &[
        lore(Catalog(254, "Sol"), "Humanity comes from here, and Sol is one of the five systems that founded the Federation.", &[
            v("sol-1", "Sol. Everyone you've ever met comes from here, if you go back far enough."),
            v("sol-1-federation", "Sol, one of the Federation's first five systems. And the place everyone comes from.").to(FEDERATION),
        ]).also(&[GAME, ACCORD, Wiki("Federation")]),
        lore(GalNet("President Winters Assumes Office", "31 OCT 3310"), "The Federation's capital is Olympus Village on Mars: the president's White House and the High Court are there.", &[
            v("sol-2", "The Federation's capital isn't on Earth. It's Olympus Village, on Mars."),
            v("sol-2-empire", "The Federation's capital is over there on Mars. Let's not mention who we fly for.").to(EMPIRE),
        ]).also(&[GalNet("Date Set for Trial of Fleet Admiral Vincent", "11 JAN 3307"), GAME]),
        lore(GalNet("Titan Cocijo Destroyed, Sol Liberated", "18 DEC 3310"), "Cocijo, the last Thargoid Titan, stood in orbit round Earth in December 3310. Pilots jammed its heat vents until it overheated and exploded.", &[
            v("sol-3", "In December 3310 the last Titan stood in orbit round Earth. Pilots jammed its vents until it blew up."),
            v("sol-3-xeno", "The last Titan blew up right here, in December 3310. Jammed vents, and its own heat did the rest.").to(XENO),
        ]).also(&[GalNet("Titan Cocijo Vulnerable in Sol system", "12 DEC 3310")]).reviewed(),
    ]).great(),
    Subject::new("Achenar", &[System(164_098_653)], &[
        lore(GalNet("The Birth of an Empire", "12 JUL 3301"), "The Empire began in Achenar and is ruled from Capitol, a moon in this system.", &[
            v("achenar-1", "Achenar. The Empire is ruled from here."),
            v("achenar-1-empire", "Achenar. For an Imperial pilot there's no higher address than this.").to(EMPIRE),
            v("achenar-1-federation", "Achenar, the middle of the Empire. An odd place to meet a Federal pilot.").to(FEDERATION),
        ]).also(&[GalNet("Arissa Retakes the Imperial Throne", "16 FEB 3308"), GAME]),
        lore(GalNet("The Birth of an Empire", "12 JUL 3301"), "Marlin Duval led the settlers here in the 23rd century. They lived in a republic with elected senators until she died in a crash; her brother Henson then made himself its ruler, and it became the Empire.", &[
            v("achenar-2", "This was a republic at first, with senators people voted for. Then its founder died, and her brother turned it into the Empire."),
        ]),
        lore(GalNet("The Birth of an Empire", "12 JUL 3301"), "The Mudlarks, a native species of Capitol, died out when it was settled. The Federation called it genocide, the Empire put it down to bacteria the settlers brought.", &[
            v("achenar-3", "Capitol had creatures of its own once, the Mudlarks. The Empire blames bacteria for their end. The Federation blames the Empire."),
        ]).also(&[GalNet("A Clash of Titans", "19 JUL 3301"), GAME, Wiki("Empire")]),
        lore(GalNet("A Clash of Titans", "19 JUL 3301"), "The Federation attacked Achenar in 2324. In 2325 the Empire struck back with every military and civilian ship, and the fleet withdrew to Beta Hydri.", &[
            v("achenar-4", "A Federal fleet attacked here in 2324. The Empire answered with every ship it had, civilian ones too, and the fleet went back to Beta Hydri."),
        ]).also(&[Catalog(384, "Beta Hydri"), GAME]),
    ]).great(),
    Subject::new("Alioth", &[System(1_109_989_017_963)], &[
        lore(GalNet("The Origin of the Alliance", "15 JUL 3302"), "An uprising in Alioth in 3228 drove off Federal and Imperial forces. In 3230 the Alliance of Independent Systems was founded.", &[
            v("alioth-1", "Alioth. People here rose up in 3228, and two years later they had an Alliance."),
            v("alioth-1-alliance", "Alioth. This is where the Alliance began, in 3230.").to(ALLIANCE),
        ]),
        lore(Wiki("Alliance Assembly"), "The Alliance Assembly has its seat in Garden City on Turner's World; its members mostly attend from afar.", &[
            v("alioth-2", "The Alliance's assembly has its seat down on Turner's World, in Garden City."),
        ]).also(&[GAME, GalNet("Theft Baffles Security Experts", "09 JUN 3304")]).reviewed(),
        lore(GalNet("Lakon Spaceways HQ Moves to Alioth System", "19 FEB 3307"), "Lakon Spaceways moved its main offices to Alioth in February 3307, after the Alliance had bought a majority of it.", &[
            v("alioth-3", "Lakon Spaceways moved its head office here in 3307, right after the Alliance bought into it."),
        ]),
    ]).great(),
    Subject::new("Shinrarta Dezhra", &[System(3_932_277_478_106)], &[
        lore(GalNet("Jameson Memorial Starport Operational", "02 OCT 3310"), "The Pilots' Federation has its headquarters on Founders World. (Every player is a member: Wikipedia, Elite Dangerous.)", &[
            v("shinrarta-1", "You belong to the Pilots' Federation, so this is your head office. It's down on Founders World."),
        ]),
        lore(GalNet("Jameson Memorial Starport Operational", "02 OCT 3310"), "A Thargoid fleet took the system by surprise in September 3310 and knocked most ports offline. Only Jameson Memorial resisted.", &[
            v("shinrarta-2", "The Thargoids took this system by surprise in September 3310. Of all its ports, only Jameson Memorial held out."),
        ]),
    ]).great(),
    Subject::new("Jameson Memorial", &[Station(128_666_762)], &[
        lore(GalNet("Jameson Memorial Starport Operational", "02 OCT 3310"), "The Pilots' Federation lost over 1,600 commanders and rescue rangers in the Thargoid attack on Shinrarta Dezhra.", &[
            v("jameson-1", "The Thargoids came for this port in 3310. Over 1,600 pilots and rescuers were lost, and it never fell."),
        ]),
    ]),
    Subject::new("Colonia", &[System(3_238_296_097_059)], &[
        lore(Catalog(34, "Colonia"), "Colonia is 22,000 light years from Sol.", &[
            v("colonia-1", "Colonia. Sol is 22,000 light years behind us."),
        ]),
        lore(GalNet("Jaques Station Celebrates Tenth Anniversary of Historic Jump", "19 MAY 3312"), "Jaques Station was bound for Beagle Point and came out in this system instead. That led to the founding of Colonia.", &[
            v("colonia-2", "Nobody planned a colony here. Jaques Station was on its way to Beagle Point and came out in this system instead."),
        ]).glad(),
        lore(GalNet("Xenological Samples Delivered to Colonia", "14 JAN 3307"), "The Holloway Bioscience Institute on Colonia 7 G studies organisms that live in open space.", &[
            v("colonia-3", "There's an institute on Colonia 7 G that studies the things living in open space."),
        ]),
    ]).great(),
    Subject::new("Jaques Station", &[Station(128_667_761)], &[
        lore(GalNet("Jaques Station Celebrates Tenth Anniversary of Historic Jump", "19 MAY 3312"), "Jaques, a cyborg, owns the station and tends its bar. (Centuries old: Galactic Exploration Catalog 34.)", &[
            v("jaques-1", "The owner of this place is a cyborg, centuries old, and still runs the bar."),
        ]).glad(),
        lore(Catalog(34, "Colonia"), "The station was fitted with engines and roamed for four decades.", &[
            v("jaques-2", "Jaques Station has engines. It wandered about for forty years before it ended up here."),
        ]),
        lore(Catalog(34, "Colonia"), "People who wanted the jump to fail smuggled Thargoid Sensors aboard, objects that disturb human technology; the station came out here instead of at Beagle Point.", &[
            v("jaques-3", "The jump that brought this station here was sabotaged. There were Thargoid Sensors hidden on board."),
        ]).also(&[GalNet("Jaques Station Celebrates Tenth Anniversary of Historic Jump", "19 MAY 3312")]).reviewed(),
    ]),
    Subject::new("Sagittarius A*", &[System(20_578_934)], &[
        science(Wikipedia("Sagittarius A*"), "The supermassive black hole at the centre of the Milky Way.", &[
            v("sagittarius-1", "Sagittarius A*. We're in the middle of the galaxy."),
        ]).glad(),
        science(Wikipedia("Sagittarius A*"), "It has about 4.3 million times the mass of the Sun.", &[
            v("sagittarius-2", "On Earth they worked out that this black hole weighs as much as four million suns."),
        ]),
        science(Page("ESO: first image of the black hole at the heart of our galaxy", "https://www.eso.org/public/news/eso2208-eht-mw/"), "The Event Horizon Telescope, radio telescopes all over the Earth, observed it in 2017; the first picture was shown in May 2022.", &[
            v("sagittarius-3", "People on Earth got their first picture of this in 2022. It took radio telescopes all over the planet."),
        ]).reviewed(),
        players(Catalog(32, "Sagittarius A*"), "The first commander to travel here and back did it near the end of 3300.", &[
            v("sagittarius-4", "The first pilot to get here and home again did it at the end of 3300."),
            v("sagittarius-4-explorer", "The first pilot to get here and home again did it at the end of 3300. The way home's the harder half.").to(EXPLORER),
        ]),
    ]).great(),
    Subject::new("Explorer's Anchorage", &[Station(128_927_917), System(259_804_475_954_059)], &[
        players(Catalog(33, "Explorer's Anchorage"), "Built in 3305 with the help of pilots, as part of the expedition Distant Worlds 2.", &[
            v("anchorage-1", "Pilots helped to build Explorer's Anchorage in 3305. It came out of an expedition called Distant Worlds 2."),
        ]).glad(),
    ]),
    Subject::new("Beagle Point", &[System(81_973_396_946)], &[
        players(Catalog(36, "Beagle Point"), "A commander ended an expedition across the galaxy here in 3301 and named the system after their beagle, which had died shortly before.", &[
            v("beagle-1", "Beagle Point is named after a dog. A pilot crossed the galaxy in 3301 and gave the place their beagle's name."),
        ]).glad(),
        players(Catalog(36, "Beagle Point"), "Over 500 pilots of the first Distant Worlds expedition arrived in April 3302.", &[
            v("beagle-2", "Over 500 pilots turned up here in April 3302. It was the end of one long expedition."),
        ]),
        players(Catalog(36, "Beagle Point"), "It was once the farthest system from Sol a ship could reach.", &[
            v("beagle-3", "For a while no ship could get farther from Sol than this."),
        ]),
    ]).great(),
    Subject::new("Semotus Beacon", &[System(10_175_390_475)], &[
        players(Catalog(102, "Semotus Beacon"), "The most distant system from Sol, at 65,647 light years.", &[
            v("semotus-1", "65,647 light years from Sol. No system is farther out than this one."),
        ]).glad(),
        players(Catalog(102, "Semotus Beacon"), "First reached in June 3302, once engineers had made the drives strong enough.", &[
            v("semotus-2", "The first pilot got here in June 3302, once the engineers had stretched the drives far enough."),
        ]),
    ]).great(),
    Subject::new("Great Annihilator", &[System(2_587_943)], &[
        science(Catalog(43, "Great Annihilator"), "Named for the radiation it gives off at 511 keV, the energy set free when positrons meet electrons.", &[
            v("annihilator-1", "The Great Annihilator. It's named after the flash you get when matter meets antimatter."),
        ]),
        players(Catalog(43, "Great Annihilator"), "It was thought to be a black hole with a companion star. The first commanders found a pair of black holes.", &[
            v("annihilator-2", "From Earth they expected one black hole here, with a star. The first pilots to look found two."),
        ]),
    ]),
    Subject::new("Rackham's Peak", &[System(10_461_677_819), Station(128_968_675)], &[
        players(Catalog(264, "Rackham's Peak"), "5,319 light years above the galactic plane.", &[
            v("rackham-1", "We're 5,300 light years above the galaxy. That's all of it down there."),
        ]).glad(),
        lore(GalNet("Rackham's Peak Outpost Marks Galactic Zenith", "17 DEC 3306"), "Rackham agreed to pay for the station's sensor controls, damaged by fluid at the opening party.", &[
            v("rackham-2", "They opened Rackham's Peak with a party, and a drink ended up in the sensor controls. Zachary Rackham paid for the repair."),
        ]).glad(),
    ]).great(),
    Subject::new("Jackson's Lighthouse", &[System(5_532_807_773)], &[
        players(Catalog(379, "Jackson's Lighthouse"), "The closest neutron star to Sol that is its system's main star.", &[
            v("lighthouse-1", "Jackson's Lighthouse is the closest neutron star to Sol that you arrive right beside."),
        ]).reviewed(),
    ]),
    Subject::new("The first Guardian ruins", &[System(3_515_254_557_027)], &[
        players(GalNet("Ancient Ruins Discovered", "31 OCT 3302"), "A commander found the first Guardian ruins in this system on 27 October 3302.", &[
            v("xenohenge-1", "The first Guardian ruins anyone found are in this system. That was in October 3302."),
        ]).also(&[GAME]),
        lore(Catalog(601, "Xenohenge"), "The first site people found. Professor Melville took it for the last colony the Guardians founded; that is his opinion.", &[
            v("xenohenge-2", "People found the site in here first. It may be the last one the Guardians ever built."),
        ]).also(&[Wiki("The Cete")]).reviewed(),
    ]).great(),
    Subject::new("Merope, Maia and Delphi", &[System(224_644_818_084), System(8_216_113_749), System(1_900_262_951_243)], &[
        lore(GalNet("Thargoids Repulsed from Three Systems", "14 DEC 3307"), "Salvation's superweapon cleared most Thargoid ships from Delphi, Maia and Merope in December 3307.", &[
            v("pleiades-war-1", "In December 3307 a superweapon drove most of the Thargoids out of this system."),
        ]).uneasy().reviewed(),
    ]),
    Subject::new("Canonn Crater", &[System(5_067_926_807_833)], &[
        players(Catalog(406, "Canonn Crater"), "An older count has 20 barnacle sites on one planet and 18 on another, five of them in one crater; later scans list more Thargoid sites on both.", &[
            v("canonn-1", "Two planets in this system are full of barnacles. Pilots have counted dozens of sites."),
        ]).reviewed(),
    ]),
    Subject::new("Witch Head Nebula", &[System(22_793_921_684)], &[
        players(Catalog(433, "Witch Head Nebula"), "In 3300 ships asked for a permit to jump to some systems of the nebula, until the Pilots' Federation sent out an update.", &[
            v("witch-head-1", "The first pilots out here couldn't jump to some of the stars. The ships kept asking for a permit until an update fixed it."),
        ]).reviewed(),
    ]),
    Subject::new("HIP 22460", &[System(319_715_002_691)], &[
        lore(GalNet("Contact Lost after Proteus Wave Fired", "09 AUG 3308"), "A superweapon disabled the Thargoids here. A second pulse answered it, they came back to life, and contact with the fleets was lost.", &[
            v("proteus-1", "A weapon fired here in August 3308 was meant to finish the Thargoids. They woke up again, and the fleets went silent."),
        ]).uneasy(),
    ]),
    Subject::new("Sirius", &[System(121_569_805_492)], &[
        lore(GalNet("Yong-Rui: ‘History Will Judge Sirius’", "19 APR 3308"), "Sirius Corporation developed the frame shift drive.", &[
            v("sirius-corporation-1", "The frame shift drive came from Sirius Corporation. We'd still be on our way without it."),
        ]).also(&[GAME]),
        lore(GalNet("Nine Starports Hit by Terrorist Bombings", "11 MAR 3307"), "The three superpowers met in Sirius for the Galactic Summit of 3307. It was suspended when nine starports were bombed.", &[
            v("sirius-corporation-2", "All three superpowers sat down together here in 3307. The talks stopped when nine starports were bombed."),
        ]),
    ]),
    Subject::new("The Federation's founders", &[System(10_477_373_803), System(3_107_509_506_770), System(633_608_344_274), System(306_253_399_220), System(10_494_151_019)], &[
        lore(ACCORD, "Sol, Tau Ceti, Delta Pavonis, Altair and Beta Hydri signed the Federal Accord of 2242.", &[
            v("founders-1", "Five systems founded the Federation in 2242. This is one of them."),
            v("founders-1-federation", "The Federation began in 2242 with five systems, and we're in one of them.").to(FEDERATION),
        ]).also(&[GalNet("Delta Pavonis Hosts Political Conference", "17 SEP 3307"), Catalog(384, "Beta Hydri"), GAME, Wiki("Federation")]),
    ]),
    Subject::new("Beta Hydri", &[System(10_494_151_019)], &[
        lore(Catalog(384, "Beta Hydri"), "The Federal fleet that attacked Achenar assembled here and was forced back here in 2325.", &[
            v("beta-hydri-1", "The fleet that attacked Achenar gathered here. In 2325 it came back beaten."),
        ]),
    ]),
    Subject::new("Hutton Orbital", &[Station(3_228_728_832)], &[
        measured(Edcas("the station's distance from the arrival star in EDCAS's database: 6.4 million light seconds"), "Hutton Orbital lies a fifth of a light year from the star ships arrive at.", &[
            v("hutton-1", "Hutton Orbital. The star we came in at is a fifth of a light year behind us."),
            v("hutton-1-trader", "Hutton Orbital, a fifth of a light year from the star. I'd charge extra for delivery.").to(TRADER),
        ]).glad(),
    ]),
    Subject::new("Mitterand Hollow", &[System(908_486_251_218)], &[
        players(Catalog(421, "Mitterand Hollow"), "The moon Mitterand Hollow goes round its planet, New Africa, in 1 minute and 26 seconds.", &[
            v("mitterand-1", "One moon in this system, Mitterand Hollow, gets round its planet in 86 seconds."),
        ]),
    ]),
    Subject::new("Cubeo", &[System(2_415_692_581_235)], &[
        lore(GalNet("Emperor Arissa Ambushed in Cubeo System", "02 AUG 3310"), "Emperor Arissa's convoy was attacked in Cubeo; her guard fought the attackers off.", &[
            v("cubeo-1", "Emperor Arissa was ambushed in this system in 3310. Her guard fought them off."),
        ]).uneasy(),
    ]),
    Subject::new("The nine bombed starports", &[
        Station(3_222_038_272), Station(128_141_048), Station(128_104_440), Station(3_228_793_344), Station(3_228_207_616), Station(128_106_744), Station(128_017_408), Station(3_223_732_480), Station(3_224_788_992),
    ], &[
        lore(GalNet("Nine Starports Hit by Terrorist Bombings", "11 MAR 3307"), "Dawes Hub, Donaldson, Dublin Citadel, Hahn Gateway, Ito Orbital, Lave Station, Li Qing Jao, Parkinson Dock and Shajn Market were bombed by the NMLA. Several hundred thousand people died.", &[
            v("martyrs-1", "This station was bombed in March 3307, and eight others with it. Hundreds of thousands died."),
        ]).uneasy(),
    ]),
    Subject::new("The Thetis", &[System(11_666_607_711_649)], &[
        lore(GalNet("Galactic Mysteries: Generation Ships", "02 APR 3307"), "The generation ship Thetis orbits Nefertem 6 a. Its logs tell of a whispered phrase after which over 17,000 people killed each other.", &[
            v("thetis-1", "The generation ship in this system is the Thetis. Its people heard a whisper, and 17,000 of them killed each other."),
        ]).uneasy(),
    ]),
    Subject::new("The Lazarus", &[System(2_557_753_823_938)], &[
        lore(GalNet("Galactic Mysteries: Generation Ships", "02 APR 3307"), "The generation ship Lazarus orbits Virudnir 6. It failed through mechanical breakdowns.", &[
            v("lazarus-1", "The Lazarus is in this system. It was a generation ship, and its machines gave out on the way."),
        ]),
    ]),
    Subject::new("The Pleione", &[System(4_614_715_869_539)], &[
        lore(GalNet("Galactic Mysteries: Generation Ships", "02 APR 3307"), "On the generation ship Pleione, in Hez Ur, only boys were born.", &[
            v("pleione-1", "On the generation ship in this system, the Pleione, only boys were born. You can work out the rest."),
        ]),
    ]),
    Subject::new("The Demeter", &[System(1_281_804_470_635)], &[
        lore(GalNet("Galactic Mysteries: Generation Ships", "02 APR 3307"), "The crew of the generation ship Demeter, in Mizuchi, descended into barbarism.", &[
            v("demeter-1", "The Demeter was a generation ship, and it's in this system. Somewhere on the way its crew went savage."),
        ]).uneasy(),
    ]),
    Subject::new("The Golconda", &[System(13_862_946_481_609)], &[
        lore(GalNet("A Renewed Journey for the Golconda", "17 JUN 3308"), "The people of the generation ship Golconda moved to the outpost Forester's Choice in 3305. In June 3308 about 60 % of the 70,000 went back aboard, and the ship left the system.", &[
            v("golconda-1", "The Golconda was a generation ship with people still on board. They moved out in 3305, and three years later most of them flew off in it again."),
        ]).also(&[GalNet("Mystery in Upaniklis", "20 MAY 3308")]).glad().reviewed(),
    ]),
    Subject::new("Generation ships", &[System(11_666_607_711_649), System(2_557_753_823_938), System(4_614_715_869_539), System(1_281_804_470_635), System(13_862_946_481_609)], &[
        lore(GalNet("Galactic Mysteries: Generation Ships", "02 APR 3307"), "Before hyperdrives people lived out their whole lives on ships, so that their descendants would reach new worlds.", &[
            v("generation-ships-1", "Before hyperdrives, people lived their whole lives on ships like the one in here, so that their great-grandchildren could arrive."),
        ]),
    ]),
    Subject::new("The Adamastor", &[System(5_856_557_077_210)], &[
        lore(GalNet("Azimuth: A Historical Perspective (Part One)", "23 JUN 3308"), "The abandoned megaship Adamastor arrived in Chukchan on 29 October 3306, after nearly 200 years below the speed of light.", &[
            v("adamastor-1", "A ghost ship turned up in this system in 3306. The Adamastor had been flying for almost 200 years."),
        ]).uneasy(),
    ]),
    Subject::new("The Hesperus", &[System(633_004_102_146)], &[
        lore(GalNet("Galactic Mysteries: The Hesperus", "27 APR 3307"), "The megaship Hesperus, missing since 3113, was found in this system in 3307. The Scriveners, a dredger clan, had claimed it as salvage and taken its data drives.", &[
            v("hesperus-1", "The Hesperus was missing for almost 200 years and turned up in this system. A dredger clan claimed it and took all its data."),
        ]).also(&[GalNet("Azimuth: A Historical Perspective (Part One)", "23 JUN 3308"), Wiki("Hesperus")]).reviewed(),
    ]),
    Subject::new("Musca Dark Region PJ-P b6-1", &[System(2_875_614_897_689)], &[
        lore(GalNet("Azimuth: A Historical Perspective (Part One)", "23 JUN 3308"), "In 3111 a survey team met the Thargoids here: the first recorded contact.", &[
            v("musca-1", "Geologists working in this system in 3111 met something nobody had a name for. It was a Thargoid."),
        ]).uneasy(),
    ]),
    Subject::new("Trapezium Sector YU-X c1-2", &[System(634_547_605_994)], &[
        lore(GalNet("Guardian-Thargoid Battlefield Discovered", "18 JUN 3307"), "On a moon here lie structures and wreckage of both Guardians and Thargoids, from a battle over a million years ago.", &[
            v("battlefield-1", "Guardians and Thargoids both left wreckage on a moon in this system. It looks like a battle, more than a million years old."),
        ]),
    ]),
    Subject::new("HIP 87621", &[System(147_882_789_259)], &[
        lore(GalNet("HIP 87621 At Centre of Major Military Conflict", "27 NOV 3311"), "The Powers sent fleets to fight over this system after the plant Radicoida unica was discovered in it.", &[
            v("radicoida-system-1", "All the big Powers sent fleets into this system in 3311. It was about a plant."),
        ]),
    ]),
    Subject::new("Collection of Wonders", &[System(2_468_576_471)], &[
        players(Catalog(303, "Collection of Wonders"), "Two black holes in a close orbit, a ringed white dwarf and other rarities in one system.", &[
            v("wonders-1", "Two black holes and a white dwarf with rings, all in one system. It's known as the Collection of Wonders."),
        ]).glad(),
    ]),
    Subject::new("Titan Taranis", &[System(13_866_167_510_393), Signal("Titan Taranis")], &[
        lore(GalNet("Xeno-Peace Supporters Killed by Thargoids", "25 NOV 3308"), "The megaship Kingfisher, with over 3,000 people on board (Kingfisher Megaship Vanishes, 24 NOV 3308), was to open talks with Taranis as it arrived. The Thargoids destroyed it.", &[
            v("taranis-1", "Over 3,000 people flew out to meet Taranis in 3308, to talk about peace. The Thargoids destroyed their ship."),
        ]).uneasy(),
    ]),
];

/// The real sky: stars, and what is known of them on Earth.
pub const SKY: &[Subject] = &[
    Subject::new("The Pleiades", &[System(224_644_818_084), System(8_216_113_749), System(216_054_883_492), System(259_004_556_452), System(254_709_589_156), System(203_169_981_604), System(198_875_014_308), System(7_679_242_837), System(8_752_984_661)], &[
        science(Wikipedia("Pleiades"), "The cluster is called the Seven Sisters and has over a thousand stars.", &[
            v("pleiades-1", "We're in the Pleiades. On Earth they're the Seven Sisters, and there are over a thousand of them."),
        ]),
        science(Wikipedia("Pleiades"), "Six or seven of its stars are visible to the naked eye.", &[
            v("pleiades-2", "From Earth you can pick out six or seven stars of the Pleiades with nothing but your eyes."),
        ]),
    ]),
    Subject::new("Alpha Centauri", &[System(1_178_708_478_315)], &[
        science(Wikipedia("Alpha Centauri"), "Three stars; Proxima is the nearest star to the Sun.", &[
            v("alpha-centauri-1", "Alpha Centauri has three stars, and the smallest is the closest one to Sol."),
        ]),
    ]),
    Subject::new("Sirius", &[System(121_569_805_492)], &[
        science(Wikipedia("Sirius"), "The brightest star in Earth's night sky.", &[
            v("sirius-1", "Sirius. No star is brighter in Earth's night sky."),
        ]),
        science(Wikipedia("White dwarf"), "Sirius B is the nearest known white dwarf.", &[
            v("sirius-2", "The small star here is a white dwarf, the closest one to Sol."),
        ]),
    ]),
    Subject::new("61 Cygni", &[System(5_856_288_576_210)], &[
        science(Wikipedia("61 Cygni"), "The first star other than the Sun whose distance was measured, in 1838.", &[
            v("cygni-1", "61 Cygni is the first star anyone measured the distance to. That was in 1838."),
        ]),
        science(Wikipedia("61 Cygni"), "Its two stars take about 700 years for one orbit (707 by the measurement of 2025, 659 by an older one).", &[
            v("cygni-2", "The two stars here need more than 600 years to get round each other once."),
        ]),
    ]),
    Subject::new("Altair", &[System(306_253_399_220)], &[
        science(Wikipedia("Altair"), "The real Altair spins so fast that it is flattened. (In the game it is a round ball that turns once in 18 hours.)", &[
            v("altair-1", "Astronomers say Altair turns so fast that the spin has squashed it."),
        ]).also(&[Page("arXiv: Altair's Oblateness and Rotation Velocity", "https://arxiv.org/abs/astro-ph/0106184")]).reviewed(),
    ]),
    Subject::new("V886 Centauri", &[System(2_931_071_912_299)], &[
        science(Wikipedia("BPM 37093"), "A white dwarf whose brightness pulses with a period of about 10 minutes.", &[
            v("v886-1", "The white dwarf here has a pulse. One beat takes it about ten minutes."),
        ]),
        science(Wikipedia("BPM 37093"), "Most of its core has crystallised. In 2004 it became known as the diamond star; since 2019 it is open whether the core is carbon at all.", &[
            v("v886-2", "The inside of that white dwarf has set solid. On Earth they called it the diamond star."),
        ]).also(&[Page("arXiv: asteroseismology of BPM 37093", "https://arxiv.org/abs/1910.07385")]).glad().reviewed(),
    ]),
    Subject::new("Barnard's Star", &[System(18_263_140_541_865)], &[
        science(Wikipedia("Barnard's Star"), "One of the nearest stars, yet invisible to the naked eye.", &[
            v("barnard-1", "Barnard's Star is a close neighbour of Sol's, and without a telescope nobody on Earth can see it."),
        ]),
    ]),
    Subject::new("Epsilon Eridani", &[System(3_657_265_320_658)], &[
        science(Wikipedia("Epsilon Eridani"), "Its stellar wind is 30 times as strong as the Sun's by a measurement of 2002, and 16 times (11 to 20) by one of 2024.", &[
            v("eridani-1", "There's a stiff wind off Epsilon Eridani. Astronomers put it at ten to thirty times what Sol gives off."),
        ]).also(&[Page("arXiv: X-rays from the astrospheres of three stars", "https://arxiv.org/abs/2404.14980")]).reviewed(),
    ]),
    Subject::new("Eta Carinae", &[System(11_304_103)], &[
        science(Wikipedia("Eta Carinae"), "In March 1843 it was the second-brightest star in the night sky; it faded from 1857 on, and by 1886 it was too faint for the eye.", &[
            v("carinae-1", "In March 1843 only one star in Earth's sky was brighter than Eta Carinae. By 1886 your eyes wouldn't have found it."),
        ]),
        science(Wikipedia("Eta Carinae"), "The Homunculus Nebula round it is material it threw off in the Great Eruption of the 19th century.", &[
            v("carinae-2", "The cloud round Eta Carinae used to be part of the star. It threw that off in the 19th century."),
        ]),
        science(Wikipedia("Eta Carinae"), "Its main star is expected to explode as a supernova in the astronomically near future.", &[
            v("carinae-3", "The big star here is going to blow up. Soon, by a star's clock."),
        ]).uneasy(),
    ]),
    Subject::new("Fomalhaut", &[System(95_800_001_716)], &[
        science(Wikipedia("Fomalhaut"), "The first planet candidate imaged in visible light, Fomalhaut b, is most likely a dispersing cloud of very fine dust from a collision.", &[
            v("fomalhaut-1", "People once took a picture of a planet here. It was most likely a cloud of dust, coming apart."),
        ]).also(&[Page("NASA: Exoplanet Apparently Disappears", "https://science.nasa.gov/missions/hubble/exoplanet-apparently-disappears-in-latest-hubble-observations/")]).reviewed(),
    ]),
    Subject::new("Kapteyn's Star", &[System(5_069_000_943_017)], &[
        science(Wikipedia("Kapteyn's Star"), "The closest star of the galaxy's halo to the Sun.", &[
            v("kapteyn-1", "Kapteyn's Star doesn't belong to these parts. It's from the halo round the galaxy, passing through."),
        ]),
        science(Wikipedia("Kapteyn's Star"), "It may once have been part of a dwarf galaxy the Milky Way swallowed.", &[
            v("kapteyn-2", "This star may have come from another galaxy, a small one that this galaxy swallowed."),
        ]),
    ]),
    Subject::new("Luhman 16", &[System(22_960_358_574_928)], &[
        science(Wikipedia("Luhman 16"), "Two brown dwarfs 6.5 light years from the Sun, the nearest system found since 1916.", &[
            v("luhman-1", "Two brown dwarfs, six and a half light years from Sol. Nobody has found a closer system since 1916."),
        ]),
    ]),
    Subject::new("Procyon", &[System(800_751_356_267)], &[
        science(Wikipedia("Procyon"), "Its companion is a white dwarf on an orbit of 41 years.", &[
            v("procyon-1", "Procyon has a white dwarf for company. Once round takes more than 40 years."),
        ]),
    ]),
    Subject::new("TRAPPIST-1", &[System(5_364_950_911_832)], &[
        science(Wikipedia("TRAPPIST-1"), "Seven planets with orbits of 1.5 to 19 days.", &[
            v("trappist-1", "Seven planets go round this star, and even the slowest needs less than three weeks."),
        ]),
        science(Wikipedia("TRAPPIST-1"), "The planets are probably tidally locked: one side always day, the other always night.", &[
            v("trappist-2", "Most of the planets here never turn away from their star. Day on one side, night on the other, for good."),
        ]),
    ]),
    Subject::new("Tau Ceti", &[System(3_107_509_506_770)], &[
        science(Wikipedia("Tau Ceti"), "A star like the Sun with more than ten times the dust around it.", &[
            v("tau-ceti-1", "Tau Ceti is a lot like Sol, only with ten times the dust."),
        ]),
    ]),
    Subject::new("Vega", &[System(301_958_431_924)], &[
        science(Wikipedia("Vega"), "Earth's northern pole star around 12,000 BCE, and again around the year 13,724.", &[
            v("vega-1", "Vega was Earth's north star around 12,000 BC. It gets another turn around the year 13,700."),
        ]),
        science(Wikipedia("Vega"), "The first star other than the Sun to be photographed.", &[
            v("vega-2", "After Sol, Vega was the first star anyone photographed."),
        ]),
    ]),
    Subject::new("Flare stars", &[System(24_860_210_308_521), System(5_368_172_661_576), System(22_661_186_987_433), System(7_267_755_828_641)], &[
        science(Wikipedia("Flare star"), "Wolf 359, AD Leonis, EZ Aquarii and Groombridge 34 are flare stars: they can brighten a lot for a few minutes, unpredictably.", &[
            v("flare-star-1", "This is a flare star. It can get a lot brighter for a few minutes, and nobody can say when."),
        ]).also(&[Wikipedia("AD Leonis"), Wikipedia("EZ Aquarii"), Wikipedia("Groombridge 34")]),
    ]),
    Subject::new("Wolf 359", &[System(24_860_210_308_521)], &[
        science(Wikipedia("Wolf 359"), "One of the nearest and faintest stars known: in the Sun's place it would look about ten times as bright as the full Moon.", &[
            v("wolf-359-1", "Put Wolf 359 where Sol is, and noon on Earth would be about as bright as ten full moons."),
        ]),
    ]),
    Subject::new("51 Pegasi", &[System(1_075_629_246_827)], &[
        science(Wikipedia("Hot Jupiter"), "51 Pegasi b, discovered in 1995, was the first planet found round a star like the Sun.", &[
            v("pegasi-1", "The first planet anyone found round a star like Sol is in this system. That was in 1995."),
        ]),
    ]),
    Subject::new("Aldebaran", &[System(3_657_265_320_650)], &[
        science(Wikipedia("Aldebaran"), "45 times the Sun's radius.", &[
            v("aldebaran-1", "Aldebaran is a giant. Measured from Earth, it's 45 times as wide as Sol."),
        ]),
    ]),
    Subject::new("Antares", &[System(671_760_262_777)], &[
        science(Wikipedia("Antares"), "Called the heart of the scorpion.", &[
            v("antares-1", "Antares. On Earth they call it the heart of the scorpion."),
        ]),
    ]),
    Subject::new("Arcturus", &[System(1_109_989_001_579)], &[
        science(Wikipedia("Arcturus"), "About the Sun's mass, 25 times its size, some 7 billion years old.", &[
            v("arcturus-1", "Arcturus weighs about as much as Sol and is 25 times as wide. That's what seven billion years do."),
        ]),
    ]),
    Subject::new("Betelgeuse", &[System(673_101_718_769)], &[
        science(Wikipedia("Betelgeuse"), "In the Sun's place it would reach beyond the orbit of Mars.", &[
            v("betelgeuse-1", "If Betelgeuse stood where Sol is, Mars would be inside it."),
        ]),
    ]),
    Subject::new("Canopus", &[System(702_018_141)], &[
        science(Wikipedia("Canopus"), "The second-brightest star of the night sky.", &[
            v("canopus-1", "Canopus. From Earth, only Sirius looks brighter."),
        ]),
    ]),
    Subject::new("Capella", &[System(4_481_899_041_482)], &[
        science(Wikipedia("Capella"), "The name means little goat; it is four stars in two pairs.", &[
            v("capella-1", "Capella means little goat. Astronomers found four stars in it, in two pairs."),
        ]),
    ]),
    Subject::new("Crab Pulsar", &[System(20_574_422)], &[
        science(Wikipedia("Crab Pulsar"), "What is left of a supernova people saw in 1054; the real one spins about 30 times a second. (The game's turns once in 2.9 seconds.)", &[
            v("crab-1", "People on Earth watched this star blow up in 1054. They clock what's left at 30 turns a second."),
        ]).reviewed(),
    ]),
    Subject::new("LGM-1", &[System(8_900_430_699)], &[
        science(Wikipedia("PSR B1919+21"), "Its signal was so regular that it was nicknamed LGM, for little green men. Its discoverers never really believed in them.", &[
            v("lgm-1", "This pulsar ticks so evenly that people wondered if it was a signal. LGM stands for little green men."),
        ]).also(&[Page("Cosmic Search: Little Green Men, White Dwarfs or Pulsars?, by Jocelyn Bell Burnell", "http://www.bigear.org/vol1no1/burnell.htm")]).glad().reviewed(),
        science(Wikipedia("PSR B1919+21"), "The first radio pulsar, discovered by Jocelyn Bell Burnell in 1967.", &[
            v("lgm-2", "This is the first pulsar anyone found. Jocelyn Bell Burnell spotted it in 1967."),
        ]),
    ]),
    Subject::new("Lich", &[System(10_561_636_747)], &[
        science(Catalog(666, "Lich Pulsar"), "The first planets outside the Sun's system, confirmed in 1992.", &[
            v("lich-1", "The first planets anyone found outside Sol's system are right here, round a dead star."),
        ]),
        science(Catalog(666, "Lich Pulsar"), "The pulsar is called Lich, its planets Draugr, Poltergeist and Phobetor.", &[
            v("lich-2", "The dead star here is called Lich. Its first three planets are Draugr, Poltergeist and Phobetor."),
        ]),
    ]),
    Subject::new("Lalande 21185", &[System(9_467_047_519_657)], &[
        science(Wikipedia("Lalande 21185"), "The brightest red dwarf of the northern sky, still too faint for the naked eye.", &[
            v("lalande-1", "Lalande 21185 is the brightest red dwarf in Earth's northern sky, and still too faint for your eyes."),
        ]),
    ]),
    Subject::new("Ross 248", &[System(5_366_025_046_864)], &[
        science(Wikipedia("Ross 248"), "The probe Voyager 2 will pass within 1.7 light years of it in about 40,000 years.", &[
            v("ross-248-1", "An old probe from Earth, Voyager 2, is due to pass near this star. In about 40,000 years."),
        ]),
    ]),
    Subject::new("Vela Pulsar", &[System(27_105_682_612)], &[
        science(Wikipedia("Vela Pulsar"), "Its star exploded more than 10,000 years ago; estimates differ.", &[
            v("vela-1", "This pulsar used to be a big star. It blew up more than 10,000 years ago."),
        ]).also(&[Page("Chandra: the Vela pulsar", "https://chandra.si.edu/photo/2013/vela/")]).reviewed(),
    ]),
    Subject::new("VY Canis Majoris", &[System(423_754_022)], &[
        science(Catalog(285, "VY Canis Majoris"), "1,420 times the Sun's radius, one of the largest known stars.", &[
            v("vy-1", "VY Canis Majoris is 1,420 times as wide as Sol. You won't meet many bigger."),
        ]),
    ]),
    Subject::new("T Tauri", &[System(182_276_016_435)], &[
        science(Wikipedia("T Tauri star"), "The star that gave a whole class of very young stars its name.", &[
            v("t-tauri-system-1", "This is T Tauri itself. All the other very young stars of its kind are named after it."),
        ]),
    ]),
    Subject::new("Algol", &[System(104_389_936_308)], &[
        science(Wikipedia("Algol"), "Known as the Demon Star; seen from Earth, every 2.87 days one of its stars dims another for about ten hours.", &[
            v("algol-1", "They called Algol the Demon Star. Seen from Earth, it goes dim about every three days, when one of its stars slips in front of another."),
        ]).also(&[Page("EarthSky: Algol the Demon Star", "https://earthsky.org/brightest-stars/algol-the-demon-star/")]).reviewed(),
    ]),
    Subject::new("Castor", &[System(151_634_576_564)], &[
        science(Wikipedia("Castor (star)"), "It looks like one star and is six.", &[
            v("castor-1", "Castor looks like one star from Earth. It's six."),
        ]),
    ]),
    Subject::new("Pollux", &[System(2_243_860_367_715)], &[
        science(Wikipedia("Pollux (star)"), "The closest giant star to the Sun.", &[
            v("pollux-1", "Pollux is the closest giant star to Sol."),
        ]),
    ]),
    Subject::new("Spica", &[System(3_385_328_221)], &[
        science(Wikipedia("Spica"), "Two of its stars are so close together that they are egg-shaped.", &[
            v("spica-1", "Astronomers say two of Spica's stars are so close that they've pulled each other into the shape of eggs."),
        ]),
    ]),
    Subject::new("Mizar", &[System(259_008_758_964)], &[
        science(Wikipedia("Mizar"), "A star in the handle of the Big Dipper, itself a system of four.", &[
            v("mizar-1", "Mizar is in the handle of the Big Dipper, seen from Earth. It's four stars pretending to be one."),
        ]),
    ]),
    Subject::new("Mira", &[System(670_148_011_345)], &[
        science(Wikipedia("Mira"), "A pulsating red giant, the prototype of the Mira variables.", &[
            v("mira-1", "Mira swells and fades and swells again. Every star that does it this way is called a Mira."),
        ]),
    ]),
    Subject::new("Alnitak", &[System(1_027_209_510)], &[
        science(Wikipedia("Alnitak"), "One of the three main stars of Orion's Belt.", &[
            v("alnitak-1", "That's one of the three stars in Orion's Belt."),
        ]),
    ]),
    Subject::new("Beta Pictoris", &[System(91_505_026_228)], &[
        science(Wikipedia("Beta Pictoris"), "Only about 23 million years old.", &[
            v("pictoris-1", "Beta Pictoris is 23 million years old, they say on Earth. For a star that's nothing."),
        ]),
    ]),
    Subject::new("HR 8799", &[System(2_037_685_143_915)], &[
        science(Wikipedia("HR 8799"), "Its planets were the first whose motion along their orbits was confirmed by direct imaging.", &[
            v("hr-8799-1", "These were the first planets of another star that people could watch moving, picture by picture."),
        ]),
    ]),
    Subject::new("Rho Cassiopeiae", &[System(16_117_998)], &[
        science(Wikipedia("Rho Cassiopeiae"), "Over 300,000 times as bright as the Sun.", &[
            v("rho-1", "Astronomers say Rho Cassiopeiae shines at least 300,000 times as bright as Sol."),
        ]),
    ]),
];

/// The yards that build the ships, and the engineers.
pub const SHIPS: &[Subject] = &[
    Subject::new("Anaconda", &[Ship("anaconda*")], &[
        lore(GalNet("Faulcon DeLacy Announces Anaconda Mk II", "20 OCT 3312"), "The Anaconda was introduced in 2856.", &[
            v("anaconda-1", "People have been flying Anacondas since 2856."),
        ]),
    ]),
    Subject::new("Python Mk II", &[Ship("python_nx")], &[
        lore(GalNet("Mandalay Released: Zorgon Peterson's SCO-Friendly Explorer Ships Out", "31 OCT 3310"), "The first ship optimised for the SCO frame shift drive; the Type-8 and the Mandalay followed.", &[
            v("python-mk2-1", "The Python Mk II was the first ship made for the SCO drive. The others came after it."),
        ]),
    ]),
    Subject::new("Mandalay", &[Ship("mandalay")], &[
        lore(GalNet("Mandalay Released: Zorgon Peterson's SCO-Friendly Explorer Ships Out", "31 OCT 3310"), "Zorgon Peterson built it for explorers.", &[
            v("mandalay-1", "Zorgon Peterson built the Mandalay for people who want to go a long way out."),
            v("mandalay-1-explorer", "Zorgon Peterson built the Mandalay for people who go a long way out. So, for you.").to(EXPLORER),
        ]),
    ]),
    Subject::new("Panther Clipper Mk II", &[Ship("panthermkii")], &[
        lore(GalNet("Zorgon Peterson Launches the Panther Clipper", "22 JUL 3311"), "At its release in 3311 the Mk II was described as the largest freighter licensed for civilians, with room for over 1,200 tonnes. (The first Panther Clipper is decades older.)", &[
            v("panther-1", "When the Panther Clipper Mk II came out in 3311, no freighter a civilian could buy was bigger."),
            v("panther-1-trader", "When the Panther Clipper Mk II came out in 3311, you couldn't buy a bigger freighter. You'll want to fill it, I suppose.").to(TRADER),
        ]).also(&[Wiki("Panther Clipper Mk II")]).reviewed(),
    ]),
    Subject::new("Lakon Spaceways", &[Ship("type7"), Ship("type8"), Ship("type9_military"), Ship("independant_trader"), Ship("asp_scout"), Ship("diamondback"), Ship("typex*")], &[
        lore(GalNet("Alliance Bales Out Lakon Spaceways", "16 FEB 3307"), "Core Dynamics' takeover of Lakon was revoked because of illegal practices; the Alliance bought a majority of it instead.", &[
            v("lakon-1", "Lakon built this ship. The Alliance bought most of the company in 3307, after Core Dynamics had tried it the illegal way."),
        ]),
    ]),
    Subject::new("Core Dynamics", &[Ship("eagle"), Ship("vulture"), Ship("federation_*"), Ship("smallcombat01_nx")], &[
        lore(Wiki("Core Dynamics"), "Core Dynamics is a private corporation and the Federal Navy's main supplier of ships.", &[
            v("core-dynamics-1", "Core Dynamics built this one. They build most of the Federal Navy's ships."),
            v("core-dynamics-1-empire", "Core Dynamics built this, the yard that builds for the Federal Navy. I won't tell anyone in Achenar.").to(EMPIRE),
        ]).also(&[GalNet("Investors Take Control of Lakon Spaceways", "22 DEC 3306"), GAME]).reviewed(),
    ]),
    Subject::new("Gutamaya", &[Ship("empire_*"), Ship("cutter")], &[
        lore(GalNet("Emperor Celebrates Imperial Strength", "17 OCT 3308"), "Gutamaya is the Empire's shipbuilder.", &[
            v("gutamaya-1", "Gutamaya built this one. They're the Empire's yard."),
            v("gutamaya-1-empire", "A Gutamaya. That's the Empire's own yard, and you can tell.").to(EMPIRE),
            v("gutamaya-1-federation", "This is a Gutamaya, from the Empire's own yard. They'll ask questions on Mars.").to(FEDERATION),
        ]).also(&[GalNet("Gutamaya Joins Peers in New Spacecraft Boom", "01 APR 3311"), GAME]),
    ]),
    Subject::new("Saud Kruger", &[Ship("dolphin"), Ship("orca"), Ship("belugaliner")], &[
        lore(GalNet("Saud Kruger Seeks New Holiday Worlds", "23 SEP 3307"), "Saud Kruger makes luxury passenger ships and has its own travel company, Astrogator Tours.", &[
            v("saud-kruger-1", "Saud Kruger built this. They make ships for people on holiday, and run the holidays too."),
        ]),
    ]),
    Subject::new("Professor Palin", &[Engineer(300_220), Station(128_679_559)], &[
        lore(GalNet("Mysteries of the Thargoids", "17 AUG 3308"), "One of the foremost authorities on the Thargoids wrote in 3308 that we have almost no true understanding of them.", &[
            v("palin-1", "Professor Palin knows as much about the Thargoids as anyone. In 3308 that was almost nothing, by the Professor's own word."),
        ]).reviewed(),
    ]),
    Subject::new("Ram Tah", &[Engineer(300_110), Station(128_676_743)], &[
        lore(GalNet("Harvest Thargoid Materials for Anti-Titan Project", "01 FEB 3310"), "The weapon against the Titans goes back to a theory of Ram Tah's.", &[
            v("ram-tah-1", "The idea for beating the Titans came from Ram Tah."),
        ]),
    ]),
    Subject::new("Liz Ryder", &[Engineer(300_080), Station(128_675_975)], &[
        lore(GalNet("Engineers Boost Ship Module Upgrading", "17 DEC 3306"), "The NMLA abused her knowledge of explosives; the other engineers offered her their support.", &[
            v("ryder-1", "Terrorists once used what Liz Ryder knows about explosives. The other engineers stood by her."),
        ]),
    ]),
    Subject::new("Zacariah Nemo and Liz Ryder", &[Engineer(300_050), Station(128_675_207), Engineer(300_080), Station(128_675_975)], &[
        lore(GalNet("Plans for Enhanced AX Weaponry Accelerate", "06 DEC 3308"), "They improved weapons against Thargoids together as a private project after work.", &[
            v("nemo-1", "Liz Ryder and Zacariah Nemo work on guns all week. To unwind, they work on guns against Thargoids."),
        ]).glad(),
    ]),
    Subject::new("Colonel Bris Dekker", &[Engineer(300_140), Station(128_677_511)], &[
        lore(GalNet("The Supercruise Factor", "19 DEC 3308"), "A specialist in frame shift drives, who told the press in 3308 that nobody knows precisely how Thargoids pull ships out of supercruise.", &[
            v("dekker-1", "When Thargoids began to pull ships out of supercruise, the papers asked Colonel Dekker. Even the Colonel couldn't say how they do it."),
        ]).reviewed(),
    ]),
    Subject::new("Elvira Martuuk", &[Engineer(300_160), Station(128_678_023)], &[
        lore(GalNet("Aegis Trials Tech to Explore Maelstroms", "24 APR 3309"), "She designed the shutdown field neutraliser in 3303.", &[
            v("martuuk-1", "Elvira Martuuk designed the thing that keeps a ship awake when the Thargoids try to switch it off."),
        ]),
    ]),
];

/// The Guardians' sites and machines.
pub const GUARDIANS: &[Subject] = &[
    Subject::new("Guardian ruins", &[Site("Ancient:")], &[
        players(Catalog(601, "Xenohenge"), "All ruins follow one of three layouts.", &[
            v("ruins-1", "There are hundreds of these ruins and only three plans. The Guardians built the same three places over and over."),
        ]).basic(),
        players(Catalog(601, "Xenohenge"), "The first ruins were found in 3302, by the stars in the background of a video.", &[
            v("ruins-2", "The first of these ruins was found in 3302, from the stars in the background of a video."),
        ]).expert(),
        lore(Wiki("The Cete"), "Professor Melville's claim: the system of the first ruins marks the Guardians' last colony.", &[
            v("ruins-3", "Professor Melville took the first ruins anyone found for the Guardians' last colony."),
        ]).also(&[Catalog(601, "Xenohenge")]).expert().reviewed(),
        lore(Catalog(593, "Research Vessel Cete"), "Professor Melville held that each of the three types of ruins served a function of its own.", &[
            v("ruins-4", "Three layouts, three jobs. That was Professor Melville's theory about these ruins."),
        ]).also(&[Wiki("The Cete")]).expert().reviewed(),
        lore(Catalog(51, "Guardian Ruins - Eta Carina nebula"), "There are clusters of ruins around distant nebulae; the obelisks' data only mentions them in passing.", &[
            v("ruins-5", "Some ruins lie far out, around distant nebulae. The obelisks only mention those in passing."),
        ]).expert(),
        lore(Wiki("Ancient Ruins"), "The ruins are what remains of a communications network between the stars.", &[
            v("ruins-6", "These ruins were part of a network once. The Guardians talked from star to star with it."),
        ]).also(&[GalNet("Guardian Nanite Torpedoes Enter Production", "15 FEB 3310"), GAME]).reviewed().basic(),
    ]).of(Family::Guardians),
    Subject::new("Guardian structures", &[Site("Ancient_")], &[
        lore(Wiki("Ancient Ruins"), "The Guardians had a communications network between the stars. The ruins belonged to it; nothing says that the structures did.", &[
            v("structures-1", "The Guardians talked from star to star. I don't know if this was part of it."),
        ]).also(&[GalNet("Guardian Nanite Torpedoes Enter Production", "15 FEB 3310")]).basic().reviewed(),
        lore(GalNet("Ram Tah Searching for New Guardian Sites", "28 FEB 3304"), "They have been known since February 3304, thanks to Ram Tah. (A crew of Azimuth had already come upon one in 3113.)", &[
            v("structures-2", "Places like this only became known in 3304. Ram Tah worked out where to look."),
        ]).also(&[GalNet("Ram Tah Announces New Discoveries", "07 MAR 3304"), GalNet("Guardian-Thargoid Battlefield Discovered", "18 JUN 3307"), GAME]).known().reviewed(),
        lore(GalNet("Ancient Alien Battleground Discovered", "17 AUG 3309"), "By 3309 two battlefields were known, with Thargoid wrecks beside Guardian structures; the first was found two centuries ago and again in 3307.", &[
            v("structures-3", "Thargoid wrecks lie next to Guardian structures in two places. One of those battlefields had been lost again for 200 years."),
        ]).expert(),
    ]).of(Family::Guardians),
    Subject::new("The Guardians", &[Site("Ancient"), Codex("Guardian_*"), Codex("Relic_Tower")], &[
        lore(GalNet("Aegis Appeals For Guardian Artefacts", "22 APR 3307"), "The Guardians' civilisation ended over a million years ago.", &[
            v("guardians-1", "The Guardians have been gone for more than a million years. Their lights are still on."),
        ]).basic(),
        lore(GalNet("Guardian-Thargoid Battlefield Discovered", "18 JUN 3307"), "The Guardians were at war with the Thargoids.", &[
            v("guardians-2", "The Guardians fought the Thargoids too. That was more than a million years ago."),
        ]).basic(),
        lore(Catalog(601, "Xenohenge"), "The Guardians were driven to extinction by their own artificial intelligence.", &[
            v("guardians-3", "The Guardians built machines that could think, and those machines finished them."),
        ]).uneasy().basic(),
        lore(GalNet("Peace with the Thargoids?", "02 NOV 3308"), "The Guardians learned enough of the Thargoids' language to offer peace, and were refused.", &[
            v("guardians-4", "It's coming back to me. The Guardians learned enough Thargoid to offer them peace, and the answer was no."),
        ]).expert(),
        lore(GalNet("Guardian Archive Hints at Ancient Radicoida Parallels", "28 MAY 3312"), "Guardian factions that rejected advanced technology strengthened their warriors with a compound from a plant's seed pods.", &[
            v("guardians-5", "Not every Guardian wanted machines. Some gave their warriors something from a plant before a battle, and fought the others."),
        ]).expert(),
        lore(GalNet("Seo Jin-ae: ‘I Believe Salvation Survived’", "30 MAR 3309"), "Seo Jin-ae says that Salvation tried to copy a Guardian artefact that could store a consciousness. Most scientists doubt it.", &[
            v("guardians-6", "They say there was a Guardian device that could hold a whole mind. I try not to think about that too long."),
        ]).also(&[GalNet("Nemesis Failsafe: Fact or Fiction?", "03 APR 3309")]).uneasy().expert().reviewed(),
    ]).of(Family::Guardians),
    Subject::new("Guardian relics", &[Codex("Relic_Tower"), Key::Kin(Kin::Relic)], &[
        lore(GalNet("Guardian Nanite Torpedoes Enter Production", "15 FEB 3310"), "The relics were crystalline supercomputers that passed data through the Guardians' networks.", &[
            v("relics-1", "A relic is a computer made of crystal. The Guardians sent their data round with these."),
        ]).known(),
        lore(GalNet("Guardian Nanite Torpedoes Enter Production", "15 FEB 3310"), "At certain frequencies a relic opens and releases nanites that break Thargoid technology up.", &[
            v("relics-2", "I didn't know I knew this: at the right frequency a relic opens up, and what comes out takes Thargoid ships apart."),
        ]).expert(),
        lore(GalNet("Palin and Ram Tah Seek Unclassified Relics", "19 AUG 3308"), "Put into a Thargoid surface site, a Guardian relic is changed and gives off both signatures.", &[
            v("relics-3", "Put a relic into a Thargoid site and it comes back changed. It has two signatures then, theirs and ours."),
        ]).expert(),
    ]).of(Family::Guardians),
    Subject::new("Guardian modules", &[Key::Kin(Kin::Part)], &[
        lore(GalNet("Anti-Guardian field project perfected", "06 JUL 3310"), "Ram Tah found a way to make Guardian modules immune to the Thargoids' anti-Guardian field, in 3310.", &[
            v("parts-1", "The Thargoids have a field that shuts Guardian parts down. In 3310 Ram Tah found a way round it."),
        ]).expert(),
    ]).of(Family::Guardians),
];

/// Cuppy among its own. It is a piece of a Guardian machine, and the sites seem to wake its memory: a
/// feeling for somebody new, facts later ([`GUARDIANS`]). These lines hint at a feeling and never say
/// anything of the Guardians that isn't in the table above. Few, once each. What touches Cuppy itself, a
/// Sentinel or a relic, has no family: that feeling comes first at every level.
pub const KIN: &[Subject] = &[
    Subject::new("Cuppy at the ruins", &[Site("Ancient:")], &[
        own("Near Guardian ruins, the first time.", &[
            v("kin-ruins-1", "It's quiet here. I'd like to stay a bit."),
        ]).early(),
        own("Near Guardian ruins, another time.", &[
            v("kin-ruins-2", "I know what's round the next corner here. I couldn't tell you why."),
        ]).early(),
    ]).of(Family::Guardians),
    Subject::new("Cuppy at the structures", &[Site("Ancient_")], &[
        own("Near a Guardian structure, the first time.", &[
            v("kin-structures-1", "This place is awake. I can feel it."),
        ]).early(),
        own("Near a Guardian structure, another time.", &[
            v("kin-structures-2", "I keep wanting to answer something here. Nobody's asked me anything."),
        ]).uneasy().early(),
    ]).of(Family::Guardians),
    Subject::new("Cuppy and the logs", &[Codex("Guardian_Data_Logs")], &[
        own("With the codex entry of an obelisk's log.", &[
            v("kin-logs-1", "I could nearly read that."),
        ]).early(),
    ]).of(Family::Guardians),
    Subject::new("Cuppy and the terminal", &[Codex("Guardian_Terminal")], &[
        own("With the codex entry of a Guardian terminal.", &[
            v("kin-terminal-1", "Something about that terminal bothered me. I don't know what."),
        ]).uneasy().early(),
    ]).of(Family::Guardians),
    Subject::new("Cuppy and the relic tower", &[Codex("Relic_Tower")], &[
        own("With the codex entry of a relic tower.", &[
            v("kin-tower-1", "I could look at that tower all day."),
        ]).early(),
    ]).of(Family::Guardians),
    Subject::new("Cuppy and the beacon", &[Codex("Guardian_Beacons")], &[
        own("With the codex entry of a Guardian beacon.", &[
            v("kin-beacon-1", "I'd like to know who that beacon is for."),
        ]).early(),
    ]).of(Family::Guardians),
    Subject::new("Cuppy and the Sentinels", &[Key::Kin(Kin::Sentinel)], &[
        own("After an attack at a Guardian site, once it's over.", &[
            v("kin-sentinel-1", "They were shooting at you. I had the feeling they were looking at me."),
        ]).uneasy(),
        own("After another attack.", &[
            v("kin-sentinel-2", "I asked them to stop, very quietly. I don't think they heard."),
        ]).uneasy(),
    ]),
    Subject::new("Cuppy and the wreck", &[Key::Kin(Kin::Wreck)], &[
        own("After picking up a Sentinel's parts.", &[
            v("kin-wreck-1", "You had to do it, I know. I'd rather not look at the pieces."),
        ]).uneasy(),
    ]),
    Subject::new("Cuppy and the relics", &[Key::Kin(Kin::Relic)], &[
        own("A Guardian relic is taken on board.", &[
            v("kin-relic-1", "So that's coming with us. I'll keep an eye on it."),
        ]),
        own("Another one, another time.", &[
            v("kin-relic-2", "I don't mind you collecting these. I'd just like to know where they end up."),
        ]),
    ]),
    Subject::new("Cuppy and the new part", &[Key::Kin(Kin::Part)], &[
        own("After buying a module of Guardian make.", &[
            v("kin-part-1", "That new part and I are getting on well."),
        ]).glad(),
    ]),
    Subject::new("Cuppy says goodbye", &[Key::Kin(Kin::Leaving)], &[
        own("In supercruise again after a quarter of an hour or more at a Guardian site.", &[
            v("kin-leaving-1", "Thanks for stopping there."),
        ]).glad(),
        own("The same, another time.", &[
            v("kin-leaving-2", "I'll be thinking about that place for a while."),
        ]),
    ]),
];

/// Whatever is of the Thargoids.
const THARGOID: &[Key] = &[Signal("USS_Type_NonHuman"), Codex("Cyclops"), Codex("Basilisk"), Codex("Medusa"), Codex("Hydra"), Codex("Orthrus"), Codex("Scythe"), Codex("Marauder"), Codex("Inciter"), Codex("Berserker"), Codex("Scavenger*"), Codex("Revenant"), Codex("TG_*"), Codex("Thargoid_*"), Codex("Wrecked_*"), Codex("Caustic_Generator"), Site("Settlement_Unflattened_TG")];

/// The Thargoids, their sites and their ships.
pub const THARGOIDS: &[Subject] = &[
    Subject::new("The first Thargoids", THARGOID, &[
        hint("One of the first Thargoid things somebody meets.", &[
            v("first-thargoids-1", "Nobody human made that."),
        ]),
        hint("Another one.", &[
            v("first-thargoids-2", "I know this from somewhere, and I don't think we were friends."),
        ]).uneasy(),
        hint("Another one.", &[
            v("first-thargoids-3", "It feels as if that had noticed us first."),
        ]).uneasy(),
        hint("Another one.", &[
            v("first-thargoids-4", "The closer we get to that, the less I want to talk."),
        ]).uneasy(),
    ]).of(Family::Thargoids),
    Subject::new("The Titans", &[Signal("Titan ")], &[
        lore(GalNet("Titan Cocijo Destroyed, Sol Liberated", "18 DEC 3310"), "Eight Titans came to human space; the last was destroyed in December 3310.", &[
            v("titans-1", "Eight Titans came. All eight were destroyed, the last one in December 3310."),
            v("titans-1-xeno", "Eight Titans came, and pilots like you burned all eight.").to(XENO),
        ]).also(&[GalNet("Guardian Nanite Torpedoes Enter Production", "15 FEB 3310")]).basic(),
        lore(GalNet("Destination: Humanity", "04 NOV 3308"), "Eight signals came towards human space faster than light; the first was detected on 31 August 3308.", &[
            v("titans-2", "Before anyone saw a Titan there were eight signals, coming this way faster than light. The first turned up in August 3308."),
        ]).expert(),
        lore(GalNet("Thargoid Motherships Discovered Within Maelstroms", "16 MAY 3309"), "Each Titan had an asteroid field gathered around it; Aegis had no theory why.", &[
            v("titans-3", "Every Titan had collected a field of asteroids around itself. Aegis couldn't say what for."),
        ]).expert(),
        lore(GalNet("Prototype Frame Shift Drive almost production ready, competitor sceptical", "04 APR 3310"), "Achilles Aerospace had worked on supercruise overcharge (SCO) for over a year; parts from the wreck of the Titan Taranis let it finish the drive in 3310.", &[
            v("titans-4", "Supercruise overcharge only worked once people had parts of a dead Titan. They did leave us something useful."),
        ]).also(&[GalNet("Achilles Aerospace releases full selection of Supercruise Overcharge modules", "09 MAY 3310")]).expert().reviewed(),
    ]).of(Family::Thargoids),
    Subject::new("Barnacles", &[Codex("Thargoid_Barnacle_01"), Codex("Thargoid_Barnacle_Spikes"), Site("Settlement_Unflattened_TGMegaBarnacle"), System(5_067_926_807_833)], &[
        lore(GalNet("Mysteries of the Thargoids", "17 AUG 3308"), "The Thargoids patrol and harvest the barnacles' meta-alloys.", &[
            v("barnacles-1", "Barnacles make meta-alloys. The Thargoids come round and harvest them."),
        ]).basic(),
        lore(GalNet("Thargoid Research Project Requires Meta-Alloys", "05 MAY 3308"), "The Thargoids seeded the barnacles; meta-alloys are what their ships are built of.", &[
            v("barnacles-2", "The Thargoids planted the barnacles themselves. Their ships are built of what grows inside."),
        ]).expert(),
    ]).of(Family::Thargoids),
    Subject::new("Thargoid spires", &[Codex("Thargoid_Tower*"), Codex("Thargoid_Coral*"), Codex("Thargoid_Large_Spike"), Codex("Thargoid_Barnacle_Matrix*")], &[
        lore(GalNet("Aegis Prioritises Research into Thargoid Spire Sites", "31 OCT 3309"), "Within weeks the barnacle matrix sites grew into colossal spires.", &[
            v("spires-1", "Spires like these came up in a few weeks, in 3309. They started out as something like barnacles."),
        ]).uneasy().basic(),
        lore(GalNet("Anti-Titan Project Boosted by Thargoid Spire Materials", "08 FEB 3310"), "Materials from spire sites went into the weapon against the Titans.", &[
            v("spires-2", "What people carried away from places like this went into the weapon that beat the Titans."),
        ]).known(),
    ]).of(Family::Thargoids),
    Subject::new("Scythe", &[Codex("Scythe")], &[
        lore(GalNet("Thargoid Scythes Undertake 'Human Harvest'", "09 AUG 3309"), "The Scythe is made to pull escape pods out of ships.", &[
            v("scythe-1", "The Scythe is built to pull escape pods out of ships, with the people still in them."),
        ]).uneasy().basic(),
    ]).of(Family::Thargoids),
    Subject::new("Orthrus", &[Codex("Orthrus")], &[
        lore(GalNet("Aegis Recommends Preventative Anti-Xeno Tactic", "16 MAR 3309"), "In the war the Orthrus prepared a system for invasion; where these ships met heavy resistance, no full force followed.", &[
            v("orthrus-1", "The Orthrus went in first. Where it met enough trouble, the big ships stayed away."),
        ]).expert().reviewed(),
    ]).of(Family::Thargoids),
    Subject::new("The Thargoids, up close", THARGOID, &[
        lore(GalNet("Mysteries of the Thargoids", "17 AUG 3308"), "It is uncertain where a single Thargoid ends and its vessel begins.", &[
            v("close-1", "Even Professor Palin can't say where a Thargoid ends and its ship begins."),
        ]).expert(),
        lore(GalNet("Understanding the ‘Thargoid Roar’", "10 NOV 3308"), "The sound heard at HIP 22460 came from a single Thargoid, with more power than anything before.", &[
            v("close-2", "The Thargoid roar of 3308 came from a single one of them. Nothing that loud had ever been picked up before."),
        ]).uneasy().expert(),
        lore(GalNet("Mysteries of the Thargoids", "17 AUG 3308"), "Their hostility to Guardian artefacts may be something like a genetic memory, built into their technology.", &[
            v("close-3", "Professor Palin says their ships may be born hating anything Guardian. It would explain a few looks I've had."),
        ]).expert(),
        lore(GalNet("Ancient Alien Battleground Discovered", "17 AUG 3309"), "Near an ancient battlefield the Thargoids do not attack at once; one theory is that they still follow orders against the Guardians.", &[
            v("close-4", "Near one old battlefield the Thargoids don't attack at once. They may still be under orders to fight the Guardians."),
        ]).expert(),
        lore(GalNet("Thargoids Pursue Aegis Megaship", "21 MAY 3307"), "The Alexandria, full of Guardian artefacts, stopped for fuel and was attacked within minutes.", &[
            v("close-5", "In 3307 a megaship full of Guardian artefacts stopped for fuel. It took the Thargoids minutes to get there."),
        ]).expert(),
    ]).of(Family::Thargoids),
    Subject::new("The Thargoids", THARGOID, &[
        lore(GalNet("Mysteries of the Thargoids", "17 AUG 3308"), "Thargoids pull ships out of hyperspace to scan them; not every time do they attack.", &[
            v("thargoids-1", "Thargoids pull ships out of witch space and look them over. They don't always shoot."),
        ]).uneasy().basic(),
        lore(GalNet("Explorers Needed for Ammonia World Survey", "02 MAR 3309"), "The biochemistry of the Thargoids is based on ammonia, as ours is on water.", &[
            v("thargoids-2", "You run on water. A Thargoid runs on ammonia."),
        ]).also(&[GAME, Wiki("Thargoid")]).known().reviewed(),
        lore(GalNet("The Thargoids", "12 AUG 3302"), "The First Thargoid War began in 3125. By leaked Federal reports, colonists in Veliaze had met Thargoids shortly before and attacked them.", &[
            v("thargoids-3", "The first war with the Thargoids began in 3125. The story is that colonists met a few of them and attacked."),
        ]).also(&[GAME]).known(),
        lore(GalNet("New Discovery Links Azimuth to INRA", "30 MAY 3308"), "INRA's mycoid bioweapon drove the Thargoids back in the first war.", &[
            v("thargoids-4", "People got rid of the Thargoids once before, with a disease. It took them a long time to come back."),
        ]).also(&[GalNet("Further INRA Bases Discovered", "19 OCT 3303"), GAME]).uneasy().known(),
        lore(GalNet("Mysteries of the Thargoids", "17 AUG 3308"), "They may perceive time differently: an ancient war may still be going on for them.", &[
            v("thargoids-5", "Thargoids may not feel time as we do. Professor Palin thinks a war from long ago could still be on for them."),
        ]).known(),
        lore(GalNet("The Supercruise Factor", "19 DEC 3308"), "Thargoids react to ships that carry Guardian or Thargoid artefacts.", &[
            v("thargoids-6", "Thargoids can't stand anything a Guardian made. I try not to take it personally."),
            v("thargoids-6-xeno", "Thargoids can't stand anything a Guardian made. In your trade that makes me useful.").to(XENO),
        ]).uneasy().basic(),
    ]).of(Family::Thargoids),
];

/// The codex: kinds of stars and planets, geology, life in open space.
pub const CODEX: &[Subject] = &[
    Subject::new("Class O stars", &[Codex("O_Type")], &[
        science(Wikipedia("O-type main-sequence star"), "Up to a million times as luminous as the Sun.", &[
            v("o-stars-1", "The brightest class O stars are a million times as bright as Sol."),
        ]),
    ]),
    Subject::new("Class B stars", &[Codex("B_Type")], &[
        science(Wikipedia("B-type main-sequence star"), "Blue-white, 2 to 18 times the Sun's mass.", &[
            v("b-stars-1", "A class B star can be 18 times as heavy as Sol, and it burns blue-white."),
        ]),
    ]),
    Subject::new("Class A stars", &[Codex("A_Type")], &[
        science(Wikipedia("A-type main-sequence star"), "The lightest live about a quarter as long as the Sun; at 1.5 suns it is about a fifth, at three suns a fiftieth.", &[
            v("a-stars-1", "Class A stars live fast. A quarter as long as Sol, at the very best."),
        ]).also(&[Page("CSIRO: main sequence stars", "https://www.atnf.csiro.au/outreach/education/senior/astrophysics/stellarevolution_mainsequence.html")]).reviewed(),
    ]),
    Subject::new("Class F stars", &[Codex("F_Type")], &[
        science(Wikipedia("F-type main-sequence star"), "Hotter than the Sun, so they look white.", &[
            v("f-stars-1", "A class F star is a bit heavier than Sol and a bit hotter. That's why it looks white."),
        ]),
    ]),
    Subject::new("Class G stars", &[Codex("G_Type")], &[
        science(Wikipedia("G-type main-sequence star"), "The Sun is one. It fuses about 600 million tons of hydrogen every second.", &[
            v("g-stars-1", "Class G, the same as Sol. Sol gets through 600 million tonnes of hydrogen a second."),
        ]),
    ]),
    Subject::new("Class K stars", &[Codex("K_Type")], &[
        science(Wikipedia("K-type main-sequence star"), "Between red and yellow dwarfs in size; also called orange dwarfs.", &[
            v("k-stars-1", "Class K stars are orange dwarfs, bigger than the red ones and smaller than Sol."),
        ]),
    ]),
    Subject::new("Red dwarfs", &[Codex("M_Type")], &[
        science(Wikipedia("Red dwarf"), "About 75 % of the Milky Way's stars, by astronomers' estimates (about 35 % of the stars in the game are of class M); none is visible to the naked eye from Earth.", &[
            v("red-dwarfs-1", "Astronomers say about three out of four stars are red dwarfs. From Earth you can't see a single one with your own eyes."),
        ]).also(&[Page("NASA: types of stars", "https://science.nasa.gov/universe/stars/types/")]).reviewed(),
        science(Wikipedia("Red dwarf"), "No red dwarf has ever left the main sequence.", &[
            v("red-dwarfs-2", "Red dwarfs burn so slowly that not one of them has ever grown old."),
        ]),
    ]),
    Subject::new("Brown dwarfs", &[Codex("L_Type"), Codex("T_Type"), Codex("Y_Type")], &[
        science(Wikipedia("Brown dwarf"), "Not massive enough to fuse hydrogen; they cool down over time.", &[
            v("brown-dwarfs-1", "A brown dwarf never got heavy enough to burn like a star. It just cools down."),
        ]),
        science(Wikipedia("Brown dwarf"), "To the eye a brown dwarf of class T would look magenta, not brown.", &[
            v("brown-dwarfs-2", "Brown dwarfs aren't brown. To your eyes a class T one would look magenta."),
        ]),
    ]),
    Subject::new("T Tauri stars", &[Codex("TTS_Type")], &[
        science(Wikipedia("T Tauri star"), "Less than about ten million years old and still contracting.", &[
            v("t-tauri-1", "A T Tauri star isn't finished yet. It's still shrinking into shape."),
        ]),
    ]),
    Subject::new("Herbig Ae/Be stars", &[Codex("AeBe_Type")], &[
        science(Wikipedia("Herbig Ae/Be star"), "Under 10 million years old and still wrapped in gas and dust.", &[
            v("herbig-1", "A Herbig star is so young that it still sits in the dust it's being made from."),
        ]),
    ]),
    Subject::new("Wolf-Rayet stars", &[Codex("W_Type"), Codex("WC_Type"), Codex("WN_Type"), Codex("WNC_Type"), Codex("WO_Type")], &[
        science(Wikipedia("Wolf–Rayet star"), "Most have lost their outer hydrogen; up to 210,000 K hot.", &[
            v("wolf-rayet-1", "Most Wolf-Rayet stars have lost their whole outer layer. What's left can be 200,000 K hot."),
        ]),
    ]),
    Subject::new("Carbon stars", &[Codex("C_Type*"), Codex("CJ_Type*"), Codex("CN_Type*")], &[
        science(Wikipedia("Carbon star"), "More carbon than oxygen in the atmosphere, which makes it sooty and ruby red.", &[
            v("carbon-stars-1", "That star has soot in its air. That's what makes it so red."),
        ]),
    ]),
    Subject::new("Class S stars", &[Codex("S_Type*")], &[
        science(Wikipedia("S-type star"), "Giants with about as much carbon as oxygen, between carbon stars and ordinary giants.", &[
            v("s-stars-1", "A class S star is halfway to a carbon star. It has about as much carbon as oxygen."),
        ]),
    ]),
    Subject::new("White dwarfs", &[Codex("D_Type"), Codex("DA_Type"), Codex("DAB_Type"), Codex("DAV_Type"), Codex("DAZ_Type"), Codex("DB_Type"), Codex("DBV_Type"), Codex("DBZ_Type"), Codex("DC_Type"), Codex("DCV_Type"), Codex("DQ_Type")], &[
        science(Page("NASA: white dwarfs", "https://imagine.gsfc.nasa.gov/science/objects/dwarfs2.html"), "A typical one has half the Sun's mass and is slightly bigger than the Earth. In the game the middle value is 0.48 suns.", &[
            v("white-dwarfs-1", "A white dwarf is only about as big as Earth, and it weighs about half as much as Sol."),
        ]).also(&[Edcas("1,312 white dwarfs players scanned, in our database")]).reviewed(),
        science(Wikipedia("White dwarf"), "It glows from the heat it has left and fuses nothing.", &[
            v("white-dwarfs-2", "A white dwarf doesn't burn anything any more. It only glows because it's still hot."),
        ]),
        science(Wikipedia("White dwarf"), "Stars like the Sun are expected to become white dwarfs.", &[
            v("white-dwarfs-3", "Sol will end up as a white dwarf too, one day."),
        ]),
    ]),
    Subject::new("Neutron stars", &[Codex("Neutron_Stars")], &[
        science(Wikipedia("Neutron star"), "The real ones have about 1.4 times the Sun's mass within a radius of about 10 kilometres. In the game 88 % weigh less than the Sun, so the line names no weight.", &[
            v("neutron-stars-1", "A neutron star has the weight of a whole star, and it's about as wide as a city."),
        ]).also(&[Edcas("24,904 neutron stars players scanned, in our database")]).reviewed(),
        science(Wikipedia("Neutron star"), "Estimates go from tens of millions to a billion neutron stars in the Milky Way.", &[
            v("neutron-stars-2", "There could be as many as a billion neutron stars in this galaxy."),
        ]).also(&[Page("STScI: Roman and the hidden neutron stars", "https://www.stsci.edu/contents/news-releases/2026/news-2026-202")]).reviewed(),
    ]),
    Subject::new("Black holes", &[Codex("Black_Holes")], &[
        science(Wikipedia("Black hole"), "Objects whose gravity lets no light escape were first considered in the 18th century.", &[
            v("black-holes-1", "People worked out on paper that things like this could exist, back in the 18th century."),
        ]),
    ]),
    Subject::new("Supermassive black holes", &[Codex("SupermassiveBlack_Holes")], &[
        science(Wikipedia("Supermassive black hole"), "Almost every large galaxy has one at its centre.", &[
            v("supermassive-1", "Nearly every big galaxy has one of these in the middle."),
        ]),
    ]),
    Subject::new("Giant stars", &[Codex("K_TypeGiant"), Codex("M_TypeGiant"), Codex("MS_TypeGiant"), Codex("G_TypeGiant")], &[
        science(Wikipedia("Red giant"), "Stars late in their lives, swollen and cooler at the surface.", &[
            v("giants-1", "This star's getting on. It has swollen up and cooled off."),
        ]),
    ]),
    Subject::new("Blue giants", &[Codex("O_TypeGiant"), Codex("B_TypeGiant")], &[
        science(Wikipedia("Giant star"), "Heavy stars become blue giants only briefly before they expand into supergiants.", &[
            v("blue-giants-1", "For a heavy star, being a blue giant is a short stage. It goes on growing from here."),
        ]),
    ]),
    Subject::new("Supergiants", &[Codex("A_TypeSuperGiant"), Codex("B_TypeSuperGiant"), Codex("F_TypeSuperGiant"), Codex("G_TypeSuperGiant"), Codex("K_TypeSuperGiant"), Codex("M_TypeSuperGiant"), Codex("O_TypeSuperGiant")], &[
        science(Wikipedia("Supergiant"), "Among the most massive and most luminous stars.", &[
            v("supergiants-1", "Supergiants are among the heaviest and brightest stars there are."),
        ]),
    ]),
    Subject::new("Earth-like worlds", &[Codex("Earth_Likes")], &[
        measured(Edcas("the scans players shared, crates/client/data/special_planets.json"), "One scanned body in about 930 is an Earth-like world.", &[
            v("earth-likes-1", "Pilots scan about 900 planets and moons for every one that's like Earth."),
            v("earth-likes-1-explorer", "One in 900 that people scan is like Earth. You've scanned enough of the other kind to know.").to(EXPLORER),
        ]).glad(),
    ]),
    Subject::new("Terraformable worlds", &[Codex("TRF_*")], &[
        science(Wikipedia("Terraforming"), "The word was coined by Jack Williamson in the short story Collision Orbit, in 1942.", &[
            v("terraforming-1", "The word terraforming comes from a short story, written in 1942."),
        ]),
        science(Wikipedia("Terraforming"), "One of the first scientific proposals was Carl Sagan's for Venus, in 1961.", &[
            v("terraforming-2", "One of the first serious plans to terraform a planet was for Venus, in 1961."),
        ]),
    ]),
    Subject::new("Water worlds", &[Codex("Standard_Water_Worlds"), Codex("TRF_Water_Worlds")], &[
        science(Wikipedia("Ocean world"), "An ocean world may have so much water that no dry land is left.", &[
            v("water-worlds-1", "Some water worlds have no land at all. Just one ocean, all the way round."),
        ]),
    ]),
    Subject::new("Ammonia worlds", &[Codex("Standard_Ammonia_Worlds")], &[
        science(Wikipedia("Hypothetical types of biochemistry"), "The idea that life could use ammonia in place of water goes back to 1954 at least.", &[
            v("ammonia-worlds-1", "People wondered back in 1954 whether something could live on ammonia the way they live on water."),
        ]),
    ]),
    Subject::new("Rocky and metal worlds", &[Codex("Standard_High_Metal_Content_*"), Codex("Standard_Ter_High_Metal_Content"), Codex("Standard_Rocky_No_Atmos"), Codex("Standard_Ter_Rocky")], &[
        science(Wikipedia("Terrestrial planet"), "All the rocky planets of the Sun have a core of mostly iron with rock around it.", &[
            v("rocky-worlds-1", "All the rocky planets in Sol are built the same way, iron in the middle and rock around it."),
        ]),
    ]),
    Subject::new("Metal-rich worlds", &[Codex("Standard_Metal_Rich_*"), Codex("Standard_Ter_Metal_Rich")], &[
        science(Wikipedia("Iron planet"), "Mercury is the Sun's planet of this kind: an iron-rich core with little mantle.", &[
            v("metal-rich-worlds-1", "Sol has a metal world too. Mercury is mostly iron core."),
        ]),
    ]),
    Subject::new("Icy worlds", &[Codex("Standard_Ice_No_Atmos"), Codex("Standard_Ter_Ice")], &[
        science(Wikipedia("Ice planet"), "The ice can be water, but also methane, ammonia, carbon dioxide or nitrogen.", &[
            v("icy-worlds-1", "The ice on a world like this doesn't have to be water. Methane and ammonia freeze as well."),
        ]),
    ]),
    Subject::new("Rocky ice worlds", &[Codex("Standard_Rocky_Ice_No_Atmos"), Codex("Standard_Ter_Rocky_Ice")], &[
        science(Wikipedia("Titan (moon)"), "Saturn's moon Titan is about half rock and half ice.", &[
            v("rocky-ice-worlds-1", "Saturn has a moon like this, Titan. It's about half rock and half ice."),
        ]),
    ]),
    Subject::new("Gas giants with life", &[Codex("Standard_Giant_With_*"), Codex("Green_Giant_With_*")], &[
        science(Wikipedia("Planetary habitability in the Solar System"), "In 1976 Carl Sagan and Edwin Salpeter worked out what could live in Jupiter's air; the idea is from the 1960s.", &[
            v("giants-with-life-1", "In the 1970s people worked out what could live in the air of Jupiter. Here something does."),
        ]).also(&[Page("Astrobiology: Particles, Environments and Possible Ecologies in the Jovian Atmosphere", "https://astrobiology.com/1976/05/01/particles-environments-and-possible-ecologies-in-the-jovian-atmosphere/")]).glad().reviewed(),
    ]),
    Subject::new("Class I gas giants", &[Codex("Standard_Sudarsky_Class_I"), Codex("Green_Sudarsky_Class_I")], &[
        science(Wikipedia("Sudarsky's gas giant classification"), "Clouds of ammonia; Jupiter and Saturn are of this class.", &[
            v("giants-class-1-1", "The clouds on a class I giant are ammonia. Jupiter's one of them."),
        ]),
    ]),
    Subject::new("Class II gas giants", &[Codex("Standard_Sudarsky_Class_II"), Codex("Green_Sudarsky_Class_II")], &[
        science(Wikipedia("Sudarsky's gas giant classification"), "Clouds of water ice.", &[
            v("giants-class-2-1", "A class II giant has clouds of water, like Earth. Under them it's hydrogen."),
        ]),
    ]),
    Subject::new("Class III gas giants", &[Codex("Standard_Sudarsky_Class_III"), Codex("Green_Sudarsky_Class_III")], &[
        science(Wikipedia("Sudarsky's gas giant classification"), "Their atmosphere has no distinct cloud layers, at most wisps, and scatters blue light.", &[
            v("giants-class-3-1", "Class III giants have next to no clouds, so they're plain blue."),
        ]).also(&[Wiki("Gas Giant")]).reviewed(),
    ]),
    Subject::new("Class IV gas giants", &[Codex("Standard_Sudarsky_Class_IV"), Codex("Green_Sudarsky_Class_IV")], &[
        science(Wikipedia("Sudarsky's gas giant classification"), "Alkali metals in the upper clouds, which are above 900 K. (By theory such a giant is dark; the game describes brighter colours.)", &[
            v("giants-class-4-1", "A class IV giant has sodium and potassium in its clouds. It's over 900 K up there."),
        ]).also(&[Wiki("Gas Giant")]).reviewed(),
    ]),
    Subject::new("Class V gas giants", &[Codex("Standard_Sudarsky_Class_V"), Codex("Green_Sudarsky_Class_V")], &[
        science(Wikipedia("Sudarsky's gas giant classification"), "Clouds of silicates and iron.", &[
            v("giants-class-5-1", "Those clouds are rock and iron. That's how hot a class V giant is."),
        ]),
    ]),
    Subject::new("Helium giants", &[Codex("Standard_Helium")], &[
        science(Wikipedia("Helium planet"), "Helium dominates where an ordinary gas giant is mostly hydrogen.", &[
            v("helium-1", "Ordinary gas giants are mostly hydrogen. This one's helium."),
        ]),
    ]),
    Subject::new("Fumaroles", &[Codex("Fumarole_*"), Codex("IceFumarole_SilicateVapourGeysers")], &[
        science(Wikipedia("Fumarole"), "A vent that lets out hot gas and vapour, without liquid or solids.", &[
            v("fumaroles-1", "A fumarole only lets out gas and vapour. No lava, no spray, just breath."),
        ]),
    ]),
    Subject::new("Gas vents", &[Codex("Gas_Vents_*")], &[
        science(Wikipedia("Volcanic gas"), "Volcanoes also give off gas when they don't erupt, sometimes for years.", &[
            v("gas-vents-1", "A volcano doesn't have to erupt to let off gas. Some just leak for years."),
        ]),
    ]),
    Subject::new("Sulphur dioxide volcanoes", &[Codex("Fumarole_SulphurDioxideMagma"), Codex("Gas_Vents_SulphurDioxideMagma"), Codex("IceFumarole_SulphurDioxideMagma")], &[
        science(Wikipedia("Io (moon)"), "Volcanoes on Jupiter's moon Io throw sulphur dioxide up to 500 kilometres high; most plumes are far lower.", &[
            v("sulphur-1", "Sulphur dioxide. There's a moon in Sol, Io, where volcanoes can throw it 500 kilometres up."),
        ]).reviewed(),
    ]),
    Subject::new("Geysers", &[Codex("Geysers_WaterGeysers")], &[
        science(Wikipedia("Geyser"), "Rare on Earth: they need particular conditions underground.", &[
            v("geysers-1", "Geysers are rare on Earth. The ground has to be just right for one."),
        ]),
    ]),
    Subject::new("Ice volcanoes", &[Codex("IceGeysers_*"), Codex("IceFumarole_AmmoniaGeysers"), Codex("IceFumarole_CarbonDioxideGeysers"), Codex("IceFumarole_MethaneGeysers"), Codex("IceFumarole_NitrogenGeysers"), Codex("IceFumarole_SulphurDioxideMagma"), Codex("IceFumarole_WaterGeysers")], &[
        science(Wikipedia("Cryovolcano"), "What an ice volcano throws out freezes on top soon and goes on boiling below, by a test in the lab.", &[
            v("ice-volcanoes-1", "An ice volcano, that one. What comes out of it doesn't stay liquid for long."),
        ]).also(&[Page("University of Sheffield: ice volcanoes in the lab", "https://sheffield.ac.uk/news/boil-freeze-bubble-crack-repeat-scientists-simulate-solar-systems-ice-volcanoes-lab")]).reviewed(),
    ]),
    Subject::new("Lava spouts", &[Codex("Lava_Spouts_*")], &[
        science(Wikipedia("Lava"), "Lava usually comes out at 800 to 1,200 °C. The runniest is about as thick as ketchup, basalt 10 to 1,000 times thicker.", &[
            v("lava-1", "The runniest lava is about as thick as ketchup. And a thousand degrees hot."),
        ]).also(&[Page("University of Rhode Island: how thick magma is", "https://volcano.uri.edu/lava/MagmaProperties/viscosity.html")]).glad().reviewed(),
    ]),
    Subject::new("Life in open space", &[Codex("Small_Org_*"), Codex("L_Org_*"), Codex("S_Seed_*"), Codex("L_Seed_*"), Codex("SPOI_Seed*")], &[
        lore(GalNet("Xenological Samples Delivered to Colonia", "14 JAN 3307"), "The Holloway Bioscience Institute in Colonia studies organisms that live in the void and collects samples of seed pods.", &[
            v("space-life-1", "There are people in Colonia who study the things that live in open space."),
        ]),
    ]),
    Subject::new("Lagrange clouds", &[Codex("Gas_Clds_*")], &[
        science(Wikipedia("Lagrange point"), "Near two large bodies there are five points where the forces on small things balance; only two of them are stable.", &[
            v("lagrange-1", "Round any two big bodies there are five spots where the pull evens out. This cloud is sitting in one."),
        ]).also(&[Page("NASA: What are Lagrange Points?", "https://science.nasa.gov/solar-system/resources/faq/what-are-lagrange-points/")]).reviewed(),
    ]),
];

/// The genera of life, from EDCAS's own table of finds.
pub const LIFE: &[Subject] = &[
    Subject::new("The first plants", &[Genus("*")], &[
        hint("One of the first forms of life somebody samples.", &[
            v("first-plants-1", "It picked this place out of all of them. There'll be a reason."),
        ]),
        hint("Another one.", &[
            v("first-plants-2", "Hardly any air out there, and it looks perfectly happy."),
        ]).glad(),
        hint("Another one.", &[
            v("first-plants-3", "You're getting to know the neighbours. They don't say much."),
        ]).glad(),
        hint("Another one.", &[
            v("first-plants-4", "I'm starting to see which worlds these like. Give me a few more."),
        ]),
    ]).of(Family::Exobiology),
    Subject::new("Bacterium", &[Genus("Bacterial_Genus")], &[
        measured(FINDS, "28,548 of 99,233 shared finds are Bacterium.", &[
            v("bacterium-1", "More than a quarter of all the life pilots log is Bacterium."),
        ]).basic(),
        measured(FINDS, "It grows from about 20 K to about 700 K.", &[
            v("bacterium-2", "Bacterium puts up with anything. It grows at 20 K, and at 700 K too."),
        ]).basic(),
        measured(FINDS, "All 4,140 finds of Bacterium Alcyoneum are under ammonia, all 2,072 of Acies under neon, all 1,637 of Bullaris under methane.", &[
            v("bacterium-3", "Most kinds of Bacterium have an air of their own. Acies takes neon, Bullaris methane, Alcyoneum ammonia."),
        ]).expert(),
        measured(FINDS, "Bacterium Vesicula is cyan where the ground holds antimony and gold where it holds technetium.", &[
            v("bacterium-4", "Bacterium Vesicula shows what's in the ground. It's cyan over antimony and gold over technetium."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Stratum", &[Genus("Stratum_Genus")], &[
        measured(FINDS, "All 13,391 finds are on rocky or high metal content worlds, none of them colder than 165 K.", &[
            v("stratum-1", "Stratum and ice don't go together. Out of 13,000 finds, not one was on any."),
        ]).basic(),
        measured(FINDS, "All 7,459 finds of Stratum Tectonicas are on high metal content worlds, all 5,932 finds of the other kinds on rocky ones.", &[
            v("stratum-2", "Stratum Tectonicas goes for high metal content worlds. All the other kinds of Stratum want plain rock."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Tussock", &[Genus("Tussocks_Genus")], &[
        measured(FINDS, "All 13,178 finds are at 0.28 g or less.", &[
            v("tussock-1", "In 13,000 finds, Tussock never stood in more than 0.28 g."),
        ]).basic(),
        measured(FINDS, "Under carbon dioxide seven kinds each have a range of temperature that begins where the last one ends: Pennata, Ventusa, Ignis, Serrati, Albata, Caputus, Triticum, from 147 K to 195 K.", &[
            v("tussock-2", "Seven kinds of Tussock share out the carbon dioxide worlds by temperature. Each has its own few degrees, and the next one starts there."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Frutexa", &[Genus("Shrubs_Genus")], &[
        measured(FINDS, "80 % of 6,476 finds are on rocky bodies.", &[
            v("frutexa-1", "Frutexa likes plain rock. Four finds in five are on it."),
        ]).basic(),
        measured(FINDS, "All 1,277 finds of Frutexa Metallicum are on high metal content worlds, 5,189 of 5,199 of the others on rocky ones.", &[
            v("frutexa-2", "One Frutexa doesn't care for plain rock. Metallicum only grows on high metal content worlds."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Fonticulua", &[Genus("Fonticulus_Genus")], &[
        measured(FINDS, "All 5,705 finds are on icy or rocky ice bodies.", &[
            v("fonticulua-1", "Fonticulua wants ice under it. That goes for every find I know of."),
        ]).basic(),
        measured(FINDS, "All 3,323 finds of Campestris are under argon, all 977 of Lapida under nitrogen, all 831 of Digitos under methane.", &[
            v("fonticulua-2", "You can tell the Fonticuluas by their air. Campestris is argon, Lapida nitrogen, Digitos methane."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Osseus", &[Genus("Osseus_Genus")], &[
        measured(FINDS, "It grows under ammonia, argon, carbon dioxide, methane, nitrogen and water vapour.", &[
            v("osseus-1", "Osseus isn't fussy about air. Ammonia, argon, methane, it takes them all."),
        ]).basic(),
        measured(FINDS, "687 of 935 finds of Osseus Pumice are on rocky ice; of the 4,662 others, 6.", &[
            v("osseus-2", "Only Osseus Pumice is at home on rocky ice. The other five kinds leave that alone."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Fungoida", &[Genus("Fungoids_Genus")], &[
        measured(FINDS, "It grows from about 50 K to about 450 K.", &[
            v("fungoida-1", "Fungoida grows at 50 K and at 450 K. That's quite a range for something with no legs."),
        ]).basic(),
        measured(FINDS, "Fungoida Setisis is white where the ground holds polonium and gold where it holds ruthenium.", &[
            v("fungoida-2", "The ground decides what colour a Fungoida is. Setisis is white over polonium and gold over ruthenium."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Tubus", &[Genus("Tubus_Genus")], &[
        measured(FINDS, "All 5,076 finds are at less than 0.16 g.", &[
            v("tubus-1", "Tubus needs low gravity. 0.16 g is about the most it takes."),
        ]).basic(),
        measured(FINDS, "All 463 finds of Tubus Sororibus are on high metal content worlds, all 4,613 of the other four kinds on rocky ones.", &[
            v("tubus-2", "Of the five kinds of Tubus, four never leave rocky worlds. Sororibus has never been found on one."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Concha", &[Genus("Conchas_Genus")], &[
        measured(FINDS, "94 % of 4,138 finds are on rocky bodies.", &[
            v("concha-1", "Nearly all Concha grows on rocky ground."),
        ]).basic(),
        measured(FINDS, "All 70 finds of Concha Biconcavis are under nitrogen, from 43 K to 50 K.", &[
            v("concha-2", "There's a Concha that lives at 50 K and less, under nitrogen. Biconcavis, with 70 finds out of 4,000."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Cactoida", &[Genus("Cactoid_Genus")], &[
        measured(FINDS, "All 3,415 finds are on rocky or high metal content worlds, none on ice.", &[
            v("cactoida-1", "I've never heard of a Cactoida on ice."),
        ]).basic(),
        measured(FINDS, "Lapis and Peperatis are found under ammonia, Cortexum and Pullulanta under carbon dioxide, Vermis under water vapour (571 of 575).", &[
            v("cactoida-2", "The five Cactoidas have settled who gets what. Ammonia for two of them, carbon dioxide for two, and water vapour for Vermis."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Aleoida", &[Genus("Aleoids_Genus")], &[
        measured(FINDS, "All 3,147 finds are between 152 K and 196 K.", &[
            v("aleoida-1", "Aleoida is particular. Between 150 K and 200 K, and nowhere else."),
        ]).basic(),
        measured(FINDS, "Under carbon dioxide Arcus is found from 175 K to 180 K, Coronamus from 180 K to 190 K, Gravis from 190 K to 195 K.", &[
            v("aleoida-2", "Three kinds of Aleoida take turns as carbon dioxide gets warmer. First Arcus, then Coronamus, then Gravis."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Clypeus", &[Genus("Clypeus_Genus")], &[
        measured(FINDS, "43 % of 1,597 finds are under water vapour, more than for any other genus.", &[
            v("clypeus-1", "Clypeus likes water vapour. Nothing else grows under it as often."),
        ]).basic(),
        measured(FINDS, "All three kinds of Clypeus are turquoise at a class M star, grey at K and amethyst at G.", &[
            v("clypeus-2", "A Clypeus takes its colour from the star. Turquoise for class M, grey for K, amethyst for G."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Electricae", &[Genus("Electricae_Genus")], &[
        measured(FINDS, "All 735 finds with a habitat are on icy bodies, 99 % under argon.", &[
            v("electricae-1", "Electricae wants ice below and argon above. Hardly anything else will do."),
        ]).basic(),
        measured(FINDS, "Both kinds of Electricae are blue where the ground holds ruthenium.", &[
            v("electricae-2", "There are two kinds of Electricae, and over ruthenium they're both blue."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Fumerola", &[Genus("Fumerolas_Genus")], &[
        measured(FINDS, "Every habitat of its 693 finds has volcanism.", &[
            v("fumerola-1", "Fumerola keeps close to volcanoes."),
        ]).basic(),
        measured(FINDS, "All finds of Fumerola Aquatis are near water volcanism, 205 of 210 of Nitris near nitrogen magma, 115 of 169 of Carbosis near methane magma and the other 54 near carbon dioxide geysers.", &[
            v("fumerola-2", "A Fumerola takes after its volcano. With Aquatis that's water, with Nitris nitrogen, with Carbosis methane or carbon dioxide."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Recepta", &[Genus("Recepta_Genus")], &[
        measured(FINDS, "88 % of 669 finds are under sulphur dioxide.", &[
            v("recepta-1", "Recepta grows in sulphur dioxide. I'd keep the window shut."),
        ]).basic(),
        measured(FINDS, "The colour of Recepta Umbrux follows the star, that of Conditivus and Deltahedronix an element in the ground.", &[
            v("recepta-2", "Recepta Umbrux gets its colour from the star. The other two kinds get theirs from the ground."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Brain Trees", &[Genus("Brancae"), Genus("Seed*")], &[
        measured(FINDS, "98 % of 592 finds are without an atmosphere, all of them near volcanism.", &[
            v("brain-trees-1", "Brain Trees do without air. What they want is a volcano."),
        ]).basic(),
        players(Catalog(51, "Guardian Ruins - Eta Carina nebula"), "Brain Trees have only been found around areas the Guardians once inhabited; that the two belong together is an assumption.", &[
            v("brain-trees-2", "Brain Trees seem to turn up only where the Guardians used to live. I noticed that before I was told."),
        ]).also(&[Wiki("Brain Tree")]).expert().reviewed(),
    ]).of(Family::Exobiology),
    Subject::new("Anemones", &[Genus("Sphere")], &[
        measured(FINDS, "One find is on a world of 3,722 K, the next hottest is on one of 2,513 K; 97 % of 399 finds are without an atmosphere.", &[
            v("anemones-1", "Anemones don't mind heat. One grows on a world of 3,700 K."),
        ]).basic(),
        measured(FINDS, "100 of 101 finds of the Roseum Bioluminescent Anemone are in systems with a class B main star; of the last one the star is not known.", &[
            v("anemones-2", "The Roseum Bioluminescent Anemone keeps to class B stars. That goes for every find whose star I know."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Sinuous Tubers", &[Genus("Tube")], &[
        measured(FINDS, "All 308 finds with a habitat are near volcanism, 92 % without an atmosphere.", &[
            v("tubers-1", "Sinuous Tubers grow near volcanoes, mostly with no air at all."),
        ]).basic(),
        players(Catalog(594, "Xerophyte Homestead"), "Sinuous Tubers are found on volcanic worlds within specific zones of the galaxy.", &[
            v("tubers-2", "A volcano isn't enough for Sinuous Tubers. They only grow in certain zones of the galaxy."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Bark Mounds", &[Genus("Cone")], &[
        measured(FINDS, "127 of 99,233 finds.", &[
            v("bark-mounds-1", "Bark Mounds are rare. Of 800 finds, about one is this."),
        ]).glad().known(),
        players(Catalog(188, "Blaa Hypai AA-A h68 Nebula"), "Bark Mounds are associated with nebulae.", &[
            v("bark-mounds-2", "Bark Mounds go with nebulae. There's usually one not far from them."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Crystalline Shards", &[Genus("Ground_Struct_Ice")], &[
        measured(FINDS, "All finds with a habitat are below 255 K.", &[
            v("shards-1", "Crystalline Shards like it well below freezing."),
        ]).basic(),
        players(Catalog(558, "Asterius"), "Crystalline Shards hold a rare raw material: antimony at Asterius, technetium at the Shards of Perdition (entry 163).", &[
            v("shards-2", "Every field of Crystalline Shards has its own element in it. In one it's antimony, in another technetium."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Amphora Plant", &[Genus("Vents")], &[
        measured(FINDS, "11 of 99,233 finds.", &[
            v("amphora-1", "An Amphora Plant. In nearly 100,000 finds there are 11 of these."),
        ]).glad().known(),
        measured(FINDS, "All 11 finds are on metal-rich worlds without an atmosphere, from 1,008 K to 1,379 K.", &[
            v("amphora-2", "All 11 Amphora Plants stood on metal-rich worlds, at 1,000 K or more. Hot, bare, and they like it."),
        ]).expert(),
    ]).of(Family::Exobiology),
    Subject::new("Radicoida", &[Genus("Ingensradices_Genus")], &[
        lore(GalNet("One Year Since Humanity's Victory in Xeno War", "18 DEC 3311"), "Its discovery in 3311 set all three superpowers and their Powers against each other.", &[
            v("radicoida-1", "Radicoida. The superpowers fought over this plant, in 3311."),
        ]).known(),
        lore(GalNet("Radicoida Unica ‘Cultivated, Not Created’ By Guardians", "10 JUN 3312"), "The Guardians cultivated Radicoida and likely crossed it with other plants for its medicinal effects.", &[
            v("radicoida-2", "The Guardians grew Radicoida themselves, as medicine."),
        ]).expert(),
    ]).of(Family::Exobiology),
];

#[cfg(test)]
mod tests {
    use super::super::lines::{tests::holds_the_voice, LINES};
    use super::*;

    fn facts() -> impl Iterator<Item = (&'static Subject, &'static Fact)> {
        subjects().flat_map(|s| s.facts.iter().map(move |f| (s, f)))
    }

    fn told(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn every_fact_has_a_source_a_name_and_a_line_for_everybody() {
        let mut names: std::collections::HashSet<&str> = LINES.iter().flat_map(|(_, all)| all.iter()).map(|v| v.name).collect();
        let mut lines: std::collections::HashSet<&str> = LINES.iter().flat_map(|(_, all)| all.iter()).map(|v| v.text).collect();
        for (s, f) in facts() {
            let filled = |source| match source {
                Wikipedia(title) | Wiki(title) | Edcas(title) => title.len(),
                Page(title, address) => title.len().min(address.strip_prefix("http").map_or(0, str::len)),
                GalNet(title, date) => title.len().min(date.split(' ').count() * 5),
                Catalog(n, name) => name.len().min(n as usize),
                Source::Own => usize::from(KIN.iter().any(|k| k.name == s.name) && f.sort == Sort::Own || f.sort == Sort::Hint),
            };
            let source = f.sources().map(filled).min().unwrap();
            assert_eq!(f.source == Source::Own, matches!(f.sort, Sort::Own | Sort::Hint), "{}: what states something has a source, and only that", f.id());
            assert!(source > 0 && !f.says.is_empty() && f.says.ends_with(['.', ')']), "{}: {}", s.name, f.says);
            assert!(chrono::NaiveDate::parse_from_str(f.read, "%Y-%m-%d").is_ok(), "{}", f.id());
            assert!(f.lines[0].when.is_empty() && f.lines[1..].iter().all(|v| !v.when.is_empty()), "{}: one line for everybody, the others for some", f.id());
            let (_, number) = f.id().rsplit_once('-').unwrap();
            assert!(number.parse::<u32>().is_ok(), "{}: a number at the end", f.id());
            for v in f.lines {
                assert!(v.name.starts_with(f.id()), "{} is of the fact {}", v.name, f.id());
                assert!(names.insert(v.name), "two lines are called {}", v.name);
                assert!(lines.insert(v.text), "said twice: {}", v.text);
            }
        }
        for s in subjects() {
            assert!(!s.keys.is_empty() && (1..=6).contains(&s.facts.len()), "{}", s.name);
        }
    }

    #[test]
    fn the_article_on_the_game_is_never_the_only_source() {
        for (_, f) in facts() {
            assert!(!f.sources().any(|s| s == GAME) || f.sources().any(|s| s != GAME), "{}: a second source", f.id());
            assert!(f.sources().enumerate().all(|(i, a)| f.sources().skip(i + 1).all(|b| a != b)), "{}: a source twice", f.id());
        }
    }

    #[test]
    fn the_lines_hold_the_voice_and_stay_true() {
        for (s, f) in facts() {
            for v in f.lines {
                holds_the_voice(s.name, v.text);
                let spoken = v.text.to_lowercase();
                // What is true today isn't in a year; and Cuppy sends nobody anywhere.
                for word in ["last year", "this year", "recent", "these days", "nowadays", "currently", "at the moment", "you should", "go and", "worth a visit", "have a look", "commander", "player"] {
                    assert!(!spoken.contains(word), "\"{word}\" in: {}", v.text);
                }
                assert!(!v.text.contains('{'), "it names its fact itself: {}", v.text);
            }
        }
    }

    #[test]
    fn a_subject_is_known_by_what_the_game_writes_in_every_language() {
        let names = |met: Met| of(met).iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(Met::System(10_477_373_803)), ["Sol", "The Federation's founders"], "the place's own story first");
        assert_eq!(names(Met::Station(128_666_762)), ["Jameson Memorial"]);
        assert_eq!(names(Met::System(128_666_762)), [""; 0], "a station's number is no system's");
        assert_eq!(names(Met::Site("$Ancient:#index=1;")), ["Cuppy at the ruins", "Guardian ruins", "The Guardians"]);
        assert_eq!(names(Met::Site("$Ancient_Medium_003:#index=1;")), ["Cuppy at the structures", "Guardian structures", "The Guardians"]);
        assert_eq!(names(Met::Site("Ancient Harbour")), ["The Guardians"; 0], "a settlement people named so");
        assert_eq!(names(Met::Codex("$Codex_Ent_K_Type_Name;")), ["Class K stars"]);
        assert_eq!(names(Met::Codex("$Codex_Ent_K_TypeGiant_Name;")), ["Giant stars"]);
        assert_eq!(names(Met::Codex("$Codex_Ent_Fumarole_SulphurDioxideMagma_Name;")), ["Fumaroles", "Sulphur dioxide volcanoes"]);
        assert_eq!(names(Met::Genus("$Codex_Ent_Tussocks_Genus_Name;")), ["The first plants", "Tussock"]);
        assert_eq!(names(Met::Signal("$USS_Type_NonHuman;")), ["The first Thargoids", "The Thargoids, up close", "The Thargoids"]);
        assert_eq!(names(Met::Signal("Titan Taranis")), ["Titan Taranis", "The Titans"]);
        assert_eq!(names(Met::Ship("Federation_Corvette")), ["Core Dynamics"]);
        assert_eq!(names(Met::Engineer(300_080)), ["Liz Ryder", "Zacariah Nemo and Liz Ryder"]);
        assert_eq!(names(Met::Signal("")), [""; 0]);
    }

    /// Every genus there is has something to it, and so has nearly every codex entry with a name.
    #[test]
    fn the_codex_is_covered() {
        for species in edcas_common::exobiology::all_species() {
            for level in [Level::New, Level::Familiar, Level::Expert] {
                let genus = of(Met::Genus(&species.genus));
                assert!(genus.iter().flat_map(|s| s.facts).any(|f| f.suits(Some(level))), "nothing on {} ({}) for {level:?}", species.name, species.genus);
            }
        }
        let names: serde_json::Value = serde_json::from_str(include_str!("../../data/codex_names.json")).unwrap();
        let unknown: Vec<&String> = names["names"].as_object().unwrap().keys().filter(|stem| of(Met::Codex(stem)).is_empty()).collect();
        assert!(unknown.len() <= 40, "{} entries without a subject: {unknown:?}", unknown.len());
    }

    #[test]
    fn a_codex_entry_has_its_english_name() {
        for (symbol, name) in [("$Codex_Ent_K_Type_Name;", "class K star"), ("$Codex_Ent_Earth_Likes_Name;", "Earth-like world"), ("$Codex_Ent_Fumarole_WaterGeysers_Name;", "water fumarole")] {
            assert_eq!(codex_name(symbol), Some(name));
        }
        assert_eq!(codex_name("$Codex_Ent_Nobody_Knows_Name;"), None);
    }

    #[test]
    fn a_subject_tells_one_thing_after_another_and_then_nothing() {
        let achenar = of(Met::System(164_098_653));
        let mut known = BTreeSet::new();
        let mut ids = Vec::new();
        while let Some(fact) = untold(&achenar, &known, &Who::default()) {
            ids.push(fact.id());
            known.insert(fact.id().to_string());
        }
        assert_eq!(ids, ["achenar-1", "achenar-2", "achenar-3", "achenar-4"]);
        // A fact shared by two subjects' places is told at the first of them only.
        let founders = told(&["sol-1", "sol-2", "sol-3", "founders-1"]);
        assert_eq!(untold(&of(Met::System(10_477_373_803)), &founders, &Who::default()), None);
    }

    /// All that is told of what was met, one after the other, to somebody of this level.
    fn told_to(level: Option<Level>, family: Family, met: Met) -> Vec<&'static Fact> {
        let mut who = Who::default();
        level.into_iter().for_each(|l| who.knows.set(family, l));
        let (subjects, mut known, mut facts) = (of(met), BTreeSet::new(), Vec::new());
        while let Some(fact) = untold(&subjects, &known, &who) {
            known.insert(fact.id().to_string());
            facts.push(fact);
        }
        facts
    }

    /// What the three families with an expert's facts have at the first thing one meets of them.
    const MEETINGS: [(Family, Met<'static>); 6] = [
        (Family::Guardians, Met::Site("$Ancient:#index=1;")),
        (Family::Guardians, Met::Site("$Ancient_Medium_003:#index=1;")),
        (Family::Thargoids, Met::Codex("$Codex_Ent_Orthrus_Name;")),
        (Family::Thargoids, Met::Codex("$Codex_Ent_Thargoid_Barnacle_01_Name;")),
        (Family::Exobiology, Met::Genus("$Codex_Ent_Bacterial_Genus_Name;")),
        (Family::Exobiology, Met::Genus("$Codex_Ent_Cone_Name;")),
    ];

    #[test]
    fn somebody_new_hears_hints_and_no_fact() {
        for (family, met) in MEETINGS {
            let facts = told_to(Some(Level::New), family, met);
            assert!(!facts.is_empty(), "{met:?}: silence");
            assert!(facts.iter().all(|f| f.source == Source::Own), "{met:?}: {:?}", facts.iter().map(|f| f.id()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn somebody_familiar_hears_the_plain_facts_first_and_no_experts() {
        for (family, met) in MEETINGS {
            let facts = told_to(Some(Level::Familiar), family, met);
            assert!(facts[0].source != Source::Own, "{met:?}: {} comes first", facts[0].id());
            assert!(facts.iter().all(|f| f.levels.0 < Level::Expert && f.sort != Sort::Hint), "{met:?}");
            // Nobody told Cuppy how they play: the plain facts.
            assert_eq!(told_to(None, family, met), facts);
        }
        let ids: Vec<_> = told_to(Some(Level::Familiar), Family::Guardians, MEETINGS[0].1).iter().map(|f| f.id()).collect();
        assert_eq!(ids, ["ruins-1", "ruins-6", "guardians-1", "guardians-2", "guardians-3", "kin-ruins-1", "kin-ruins-2"], "the facts, then the feelings");
    }

    #[test]
    fn an_expert_hears_how_things_connect_and_not_the_basics() {
        for (family, met) in MEETINGS {
            let facts = told_to(Some(Level::Expert), family, met);
            assert_eq!(facts[0].levels.0, Level::Expert, "{met:?}: {} comes first", facts[0].id());
            assert!(facts.iter().all(|f| f.source != Source::Own && f.levels.1 == Level::Expert), "{met:?}: {:?}", facts.iter().map(|f| f.id()).collect::<Vec<_>>());
        }
        // What touches Cuppy itself still does.
        assert_eq!(told_to(Some(Level::Expert), Family::Guardians, Met::Kin(Kin::Sentinel)).len(), 2);
    }

    #[test]
    fn levels_are_for_the_families_and_leave_every_place_its_own_story() {
        for (s, f) in facts() {
            match s.family {
                None => assert!(f.levels == (Level::New, Level::Expert) && f.sort != Sort::Hint, "{}: nobody's level is asked here", f.id()),
                Some(_) => assert!(f.source == Source::Own || f.levels.0 > Level::New, "{} would spoil something for a newcomer", f.id()),
            }
        }
        // An expert at the wreck of a Titan hears of this one first, and of all of them after.
        let ids: Vec<_> = told_to(Some(Level::Expert), Family::Thargoids, Met::Signal("Titan Taranis")).iter().map(|f| f.id()).collect();
        assert!(ids[0].starts_with("taranis") && ids[ids.len() - 1].starts_with("titans-"), "{ids:?}");
    }

    /// Cuppy may be switched on years after a visit: it never says it had been along.
    #[test]
    fn nothing_claims_an_earlier_visit() {
        for (s, f) in facts().filter(|(s, _)| s.family.is_some()) {
            for v in f.lines {
                let spoken = v.text.to_lowercase();
                for words in ["last time", "remember when", "we've been", "we were here", "been here before", "back here", "here again", "we saw", "we've seen", "you showed me", "as always"] {
                    assert!(!spoken.contains(words), "{}: \"{words}\" in: {}", s.name, v.text);
                }
            }
        }
    }

    #[test]
    fn a_fact_is_told_in_the_words_for_whoever_listens() {
        let fact = &of(Met::System(164_098_653))[0].facts[0];
        let name = |side| fact.line(&Who { side, ..Who::default() }).name;
        assert_eq!([None, Some(Side::Empire), Some(Side::Federation), Some(Side::Alliance)].map(name), ["achenar-1", "achenar-1-empire", "achenar-1-federation", "achenar-1"]);
    }

    #[test]
    fn the_settings_count_only_facts_there_are() {
        let all = facts().count();
        assert_eq!(in_words(&told(&["sol-1", "achenar-1", "a-fact-that-is-gone-1"])), format!("2 of {all} things told, each only once"));
    }
}
