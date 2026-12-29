//! `docs/cuppy/LINES.md`, the list of Cuppy's lines for its owner to read, made from
//! [`LINES`]. The test fails while the document is not what the table says; write it anew with
//! `EDCAS_CUPPY_LINES=write cargo test -p edcas-client --lib the_list_of_lines`.

use super::brain::mood_of;
use super::lines::{fill, v, More, Topic, Variant, LINES, PLAIN};
use super::special::Kind;
use super::who::{Cond, Trade};

/// The groups, in the order of [`LINES`]: where each begins, its title, what holds for all of it.
const GROUPS: [(Topic, &str, &str); 13] = [
    (Topic::Interdiction, "Warnings", "Said at once, whatever was said before, and once for each incident. The only lines with \"Warnings Only\". After three times in one evening (until EDCAS is closed) only the short plain form is said, once an hour; in between it is one of these again."),
    (
        Topic::Landing,
        "Milestones",
        "Once in a commander's life (ranks, marks and records: each time there is a new one). What is in the old journals is never said. They wait for their turn in the talk budget, and some are let go.",
    ),
    (
        Topic::Special(Kind::HeavyLanding),
        "Special planets",
        "Said of a planet or moon the commander scans, once for each body, ever. After a burst of scans only the rarest one is told of. \"One in\" says how many scanned bodies it takes to meet one. The switch \"Special Planets\" in the settings silences them.",
    ),
    (
        Topic::NewWorld,
        "Exploration",
        "What an explorer does, as it happens: a find, finished work, and now and then the leg so far (since EDCAS started or since the last station). They wait for their turn like the milestones, under the special planets: a find before finished work. Of a burst of scans (a system honked, or scanned body by body) one line speaks for all, the one worth most, once the scans have stopped. They are true a few systems later too, so they speak of \"that system\".",
    ),
    (Topic::StarExit, "Commentary", "About this very moment: if Cuppy may not talk now, it only shows on its face (a rebuy waits up to 10 minutes). A thing that has become ordinary gets fewer words: the first three times on a leg (since EDCAS started or since the last station) get a line, then every fifth, after thirty every twenty-fifth. The face always reacts."),
    (Topic::Asleep, "Asleep and idle", "Remarks come only after a long silence: 20 minutes with Often, 45 with Sometimes, 90 with Rarely."),
    (Topic::JumpsTogether, "The time together", "Round numbers of what happened while Cuppy was on, each told once. They wait for their turn like the other milestones. Time away is never spoken of."),
    (
        Topic::BestSale,
        "The other trades",
        "What a trader, a miner, a fighter, a Thargoid hunter and somebody on foot do, as the explorer has it under \"Exploration\": finds, finished work, and now and then the session so far. A sum is of the whole stop, told once the selling is over. Routine fades: the first three times in a session get a line, then every fifth, after thirty every twenty-fifth; the face always reacts. The limits come from one veteran's journals.",
    ),
    (
        Topic::NewFor(Trade::Explorer),
        "New for you",
        "When the commander does something that was under 5 % of their time lately while another trade is clearly theirs. Once a session for each trade. Never with a new commander, whose trade isn't clear yet. The switch \"How You Play\" in the settings silences them.",
    ),
    (Topic::Habit, "Habits", "Once a session, in place of a remark about nothing. Each needs a habit that is plain from the last evenings; with none, Cuppy says nothing of the kind. The same switch silences them."),
    (
        Topic::HomeGround,
        "Your side",
        "Only for a commander who pledged to a Power; without a pledge none of these is ever said. Cuppy is on their Power's side and stays dry about it. The Empire's lines are formal, the Federation's brisk, the Alliance's plain, and each independent Power has its own. Somebody pledged for under four weeks hears fewer of them. The switch \"Your Power\" in the settings silences them.",
    ),
    (
        Topic::EngineerUnlocked,
        "The engineers",
        "At an engineer's workshop, once the menu is closed. One line for each visit, though a visit brings dozens of single steps: news of the engineer goes before a finished upgrade, that before an experimental effect. What Cuppy knows about an engineer (LORE.md) and the two lines for somebody often at the engineers' count as that line too; only news of the engineer may still follow them. Upgrades and effects fade together: the first three visits of a session get a line, then every fifth; the face always reacts. Which upgrade to choose is never said.",
    ),
    (Topic::MaterialsReady, "The Todo list", "Of what the commander put on the Todo list. It waits for its turn like finished work."),
];

/// Lines from here on, and every line with a condition, came after the rewrite of 2026-12-21 and
/// have not been read by the owner.
const NEW_FROM: Topic = Topic::BestSale;

/// A topic for a reader: its title, when it is said, and an example of its fact.
fn about(topic: Topic) -> (&'static str, &'static str, &'static str) {
    match topic {
        Topic::Interdiction => ("Interdiction", "Someone pulls the ship out of supercruise. At most once a minute.", ""),
        Topic::Heat => ("Heat", "The ship's heat is over 100 %. At most every 15, 6 or 2 minutes (Rarely, Sometimes, Often; 2 with Warnings Only); after the third time in an evening at most once an hour.", ""),
        Topic::Hull => ("Hull", "The hull is under 50 %. Again only after it was repaired above 60 %.", ""),
        Topic::Fuel => ("Fuel", "The main tank is under a quarter, the star here gives no fuel and none on the route does. Again only after refuelling, at most every 10 minutes.", ""),
        Topic::Landing => ("First landing", "The first landing on a planet.", ""),
        Topic::Footfall => ("First footfall", "The first steps on a planet. Told back in the ship.", ""),
        Topic::Discovery => ("First discovery", "The first scan of a body nobody had reported before.", ""),
        Topic::Mapping => ("First surface map", "The first planet mapped with probes.", ""),
        Topic::Credits => ("Credits", "1 million, 10 million, 100 million or 1 billion credits for the first time.", "one million"),
        Topic::Rank => ("New rank", "Any promotion but the very first ones.", "Surveyor"),
        Topic::FirstRung => ("One of the first ranks", "The first promotion in combat, trade, exploration and so on, and the first two in a navy. The other lines on ranks would tease or flatter.", "Mostly Harmless"),
        Topic::FarFromSol => ("Far from Sol", "Farther from Sol than ever: at 500, 1,000, 2,000, 5,000, 10,000 light years and on.", "5,000"),
        Topic::NeutronStar => ("First neutron star", "The first one scanned.", ""),
        Topic::BlackHole => ("First black hole", "The first one scanned.", ""),
        Topic::Star => ("First of another kind of star", "The first white dwarf, class K star, carbon star and so on.", "white dwarf"),
        Topic::EarthLike => ("First Earth-like world", "The first one scanned.", ""),
        Topic::Planet => ("First of another kind of planet", "The first water world, icy body, class I gas giant and so on.", "water world"),
        Topic::JumpRecord => ("Longest jump", "A jump at least 5 light years longer than the last record.", "62"),
        Topic::Special(kind) => match kind {
            Kind::HeavyLanding => ("Dangerous gravity to land in", "Landable with 2.8 g or more. Goes before the other special planets. One in 1,650.", "4.7 g"),
            Kind::StarSkimmer => ("Close to its star and quick", "A year of 18 hours or less, and 3.3 star radii or less from the star. One in 3,200.", "3.6 hours"),
            Kind::ShortYear => ("Short year", "Round its star in 18 hours or less. One in 7,400.", "17 hours"),
            Kind::CloseToStar => ("Close to its star", "At its closest 3.3 star radii or less from the star's middle; the line says how wide the star looks. One in 8,100.", "41 degrees"),
            Kind::FastMoon => ("Fast moon", "Round its planet in 5 hours or less. One in 2,800.", "4.2 hours"),
            Kind::ClosePair => ("Close twins", "Two planets that circle each other in 6.8 hours or less. One in 5,000.", "6.1 hours"),
            Kind::Eccentric => ("Stretched orbit", "The far end of its orbit is 14 or more times as far from the star as the near end. One in 2,300.", "39 times"),
            Kind::ShortDay => ("Short day", "Turns once in 5.6 hours or less. One in 2,000.", "5.0 hours"),
            Kind::Heavy => ("Heavy, nothing to land on", "Among the heaviest thousandth of its class, gas giants too. One in 1,200.", "6.1 g"),
            Kind::Light => ("Hardly any gravity", "Landable with 0.027 g or less. One in 1,800.", "0.026 g"),
            Kind::HotIce => ("Hot ice", "An icy body of 1,580 K or more, or a rocky ice body of 2,180 K or more. One in 2,050.", "1,700 K"),
            Kind::Hot => ("Very hot for its class", "Rocky from 1,090 K, high metal content from 8,970 K, metal rich from 12,600 K. One in 2,400.", "9,100 K"),
            Kind::Huge => ("Huge", "No gas giant, yet at least twice as wide as Earth and among the largest thousandth of its class. One in 1,400.", "2.5 times"),
            Kind::Tiny => ("Tiny", "Landable and 526 km wide or less. One in 1,700.", "300 km"),
            Kind::RingedLanding => ("Rings over ground to land on", "Landable, with rings. One in 330.", ""),
            Kind::EarthLike => ("Another Earth-like world", "Every one after the first. One in 930.", ""),
            Kind::RareClass => ("A rare class", "Ammonia world, water giant, helium gas giant. One in 290.", "ammonia world"),
        },
        Topic::NewWorld => ("A world nobody had found", "A planet nobody had found before, and worth something: terraformable, a water world, an ammonia world, an Earth-like world.", "terraformable water world"),
        Topic::Life => ("Life", "The system scanner finds two kinds of life or more on a body (one kind is all there is on about half of the bodies that have any).", "3 kinds of life"),
        Topic::SystemAllNew => ("A whole system, all new", "Every body of a system scanned (at least 3), and nobody had found any of them before.", "12"),
        Topic::SystemDone => ("A whole system", "Every body of a system scanned (at least 3), some of them found before. Where none was new, or some were scanned on an earlier visit, only the face shows it.", "9 of 12"),
        Topic::Mapped => ("A first map", "A planet nobody had mapped, mapped with probes.", "4 probes"),
        Topic::Sampled => ("A species sampled", "The third sample of a species: its analysis is complete.", "Tussock Propagito"),
        Topic::Codex => ("A new codex entry", "Something new to the commander's codex: life, a kind of star or planet, geology, something of the Thargoids or Guardians.", "Bacterium Aurasus"),
        Topic::Visit => ("A planet with life, left", "The commander takes off for supercruise or another system after work on a planet with two kinds of life or more. While they are down there, its map, its samples and its codex entries only show on Cuppy's face: this one line tells of all of them.", "a first map, 4 of 5 kinds of life sampled, 2 new codex entries"),
        Topic::Trip => ("The leg so far", "Nothing said for 10 minutes with Often, 25 with Sometimes, 50 with Rarely, and the leg has grown by 10 jumps or 50 bodies since the last count. Then it comes before a remark about nothing.", "31 jumps, 280 bodies scanned, 190 of them new, 4 planets mapped"),
        Topic::MaterialsReady => ("Materials complete", "The last material for a ship upgrade on the Todo list came in (picked up, traded, a reward). Trades still to make don't count.", "Increased Range G5"),
        Topic::StarExit => ("Dropped out at a star", "Left supercruise beside a star, too hot, with nothing there to drop at.", ""),
        Topic::NeutronBoost => ("Neutron boost", "The drive supercharged in a neutron star's cone.", ""),
        Topic::Rebuy => ("Rebuy", "The ship was lost and bought back.", ""),
        Topic::ShipBought => ("New ship", "A ship bought at a shipyard.", "Python Mk II"),
        // Its lines stand with the facts, in LORE.md.
        Topic::Lore => ("The galaxy", "Something about where the commander is.", ""),
        Topic::LongTrip => ("Back at a station", "Docked after 20 jumps or more.", "34"),
        Topic::Asleep => ("Falls asleep", "Ten quiet minutes in supercruise, and one and a half pauses since the last line.", ""),
        Topic::Remark => ("A remark about nothing", "Nothing happened and nothing was said for that long.", ""),
        Topic::JumpsTogether => ("Jumps together", "10, 25, 50, 100, 500, 1,000, 2,500, 5,000, 10,000 jumps and on.", "1,000"),
        Topic::LandingsTogether => ("Landings together", "25, 100, 250, 500, 1,000 landings and on.", "100"),
        Topic::ScansTogether => ("Scans together", "1,000, 5,000, 10,000, 25,000 scans and on.", "5,000"),
        Topic::HoursTogether => ("Hours together", "The first hour, then 10, 50, 100, 250, 500, 1,000 hours of flying and on.", "50 hours"),
        Topic::BestSale => ("The best sale yet", "What was bought before is sold at one stop with a million profit or more, and a tenth more than ever.", "14.2 million"),
        Topic::Sold => ("A hold sold", "What was bought before is sold with 50,000 profit or more.", "2.1 million"),
        Topic::OreSold => ("Ore sold", "What was mined this session is sold.", "8.4 million"),
        Topic::Delivered => ("Delivered to a construction site", "Cargo handed over at a construction site.", "784 tonnes"),
        Topic::Motherlode => ("An asteroid with a core", "The prospector finds one. Said within two minutes or not at all.", "Void Opal"),
        Topic::RichRock => ("A rich asteroid", "40 % or more of one thing; 1 in 20 has that. Said within two minutes or not at all.", "44 % Painite"),
        Topic::Cracked => ("An asteroid cracked", "The charges went off. Said within two minutes or not at all.", ""),
        Topic::BigBounty => ("A big bounty", "One million or more for one ship; 1 in 20.", "1.4 million"),
        Topic::BigThargoid => ("A big Thargoid", "A bond of 4 million or more for one Thargoid; scouts pay a tenth of a million at most.", "6.5 million"),
        Topic::Vouchers => ("Bounties and bonds paid out", "Handed in at a station.", "3.2 million"),
        Topic::Target => ("An assassination mission done", "Handed in at a station.", "2.3 million"),
        Topic::Massacre => ("A massacre mission done", "Handed in at a station.", "45"),
        Topic::FootMission => ("A mission on foot done", "Handed in at a station or a settlement.", ""),
        Topic::DataSold => ("Exploration data sold", "For 50,000 or more.", "12.7 million"),
        Topic::SamplesSold => ("Samples sold", "Sold to Vista Genomics.", "137 million"),
        Topic::Tally => ("The session so far", "Nothing said for 10 minutes with Often, 25 with Sometimes, 50 with Rarely, and enough was done since the last count (ten kills, a thousand tonnes, four missions, and half as much again as last time). A session ends with a break of half an hour. Then it comes before the leg so far.", "14 kills, worth 2.1 million, 3 missions done"),
        Topic::NewFor(trade) => match trade {
            Trade::Explorer => ("Exploring", "After about a quarter of an hour of it.", ""),
            Trade::Exobiologist => ("Exobiology", "With the first sample.", ""),
            Trade::Trader => ("Trading", "After about ten minutes of it.", ""),
            Trade::Miner => ("Mining", "With the first asteroid prospected.", ""),
            Trade::Fighter => ("Fighting", "With the first kill.", ""),
            Trade::XenoHunter => ("Hunting Thargoids", "With the first Thargoid, or the first drop at a non-human signal.", ""),
            Trade::Mercenary => ("Work on foot", "With the first dropship, kill or item picked up on foot, or a mission on foot done.", ""),
        },
        Topic::Habit => ("What Cuppy noticed", "Two lines for each habit; what counts as one is in DEEPER.md, \"Habits\".", ""),
        Topic::HomeGround => ("Home ground", "Into a system their Power holds, from one it doesn't. The first time in a session, then every tenth time.", ""),
        Topic::RivalGround => ("Rival ground", "Into a system another Power holds, from one that is their own or nobody's. The first time in a session, then every tenth time.", "Jerome Archer"),
        Topic::Stronghold => ("A stronghold of theirs", "One they were never in before.", ""),
        Topic::Slipping => ("Home ground slipping", "This week the work against their Power in this system is at least twice the work for it, and 5,000 points ahead (1 arrival on home ground in 15). Once a session for each system, only while the ship is there; the fourth system of a session shows on the face only.", ""),
        Topic::PowerRank => ("A new rank with their Power", "The first three of a session, then every fifth.", "rank 12"),
        Topic::Pledged => ("Pledged", "To their first Power, or to another one.", "Aisling Duval"),
        Topic::LeftPower => ("Left their Power", "No word of it afterwards.", ""),
        Topic::OwnNavy => ("A rank in their own navy", "In the navy of the superpower their Power belongs to. Everybody else hears \"New rank\".", "Knight"),
        Topic::OtherNavy => ("A rank in the other navy", "An Imperial rank for the Federation's side, a Federal one for the Empire's.", "Ensign"),
        Topic::EngineerUnlocked => ("An engineer unlocked", "Once for each engineer, when they begin to work for the commander.", "Felicity Farseer"),
        Topic::EngineerBest => ("An engineer's grade five", "Once for each engineer, when they give the commander their highest grade. It often comes minutes after the engineer was unlocked; then only this is said.", "The Dweller"),
        Topic::UpgradeFinished => ("An upgrade finished", "Grade five of a blueprint, and full: the last step of many. Of several modules the last one is named.", "the power plant"),
        Topic::EffectApplied => ("An experimental effect", "Put on a module of any grade, in a visit without a finished upgrade.", "the thrusters"),
        Topic::TimeTogether => ("Dates", "A month, half a year, a year and every further year since Cuppy was first switched on. Only within a week of the day; a date that passed unseen is not mentioned.", "a month"),
    }
}

/// The lines the editor is not sure of, and why.
const UNSURE: &[(&str, &str)] = &[
    ("Zzz.", "A bubble of one word. With \"Still here.\" and \"Your first water world.\" the barest lines in the table."),
];

/// The voice: who talks, the rules, what is out, the checklist. The header of `lines.rs` sends
/// every writer here; its tests hold the part a test can hold.
const VOICE: &str = r#"
## Voice

The owner, 2026-12-21: "I want Cuppy to speak more natural. It currently has typical AI language." Every line was
rewritten by the rules below (client 0.43.476). **Whoever adds or changes a line keeps to them.** The tests in
`lines.rs` hold the part a test can hold; the rest is the writer's ear and the checklist at the end.

### Who is talking

A small old machine that rides along in the cockpit. It has seen a great deal and still stops to look. It likes this
pilot and says so seldom. It watches more than it talks, and when it talks it says what it sees, in the words one
person uses to another across a cockpit. It takes things literally; its humour comes from that, and it is rare.

### The rules

1. **The thing first.** What happened, the number or the planet stands in the first few words. A warning has nothing
   before its fact, and at least a quarter of its variants are the fact alone.
   - Do: "Heat's over 100 %. The ship is taking damage."
   - Don't: "Heat is over 100 %. I was built to last. The ship was not."
2. **It talks, it does not write.** Contractions ("I'm", "it's", "don't"), everyday words, and a fragment where a
   person would use one. One or two sentences; three is the exception, four never.
   - Do: "We've lost half the hull."
   - Don't: "Hull under half. The hole is not a window."
3. **A plain line is a good line.** Most variants of a topic only say the thing, in Cuppy's way. At most one
   variant in four carries a joke. A line does not need a second sentence.
   - Do: "New rank: Surveyor."
   - Don't: "New rank: Surveyor. Well done. I have put it on the good list."
4. **A joke comes from the thing in front of us**: this planet, this number, this moment. Not from Cuppy's own
   notebook (lists, notes, counting, checking twice), its body (plates, no nose, no mirror) or a nameless
   "somebody" who did it.
   - Do: "A day on A 3 b lasts 5.0 hours. You'd never finish breakfast."
   - Don't: "A 3 b needs 4.2 hours round its planet. Somebody wound it up."
5. **Gladness shows, it is not announced.** No praise off the shelf ("Well done.", "Congratulations.",
   "Splendid.") and no feeling by its name ("I am pleased."). Cuppy is glad by noticing the particular thing, by
   "we", by remembering. "I'm glad" and "I like" may stand a few times in the whole table, not in every milestone.
   - Do: "Your first landing. I'll remember this one."
   - Don't: "Your first landing. Well done. The planet did not complain."
6. **Every variant of a topic is built its own way**: other first words, another length, the fact in another
   place, and never one joke told eight times (the eight interdiction lines were all "how rude of them").
7. **Only what is true.** A line says what the event proves, for every value its fact can take ("one hour" and
   "500 hours", "icy body" and "Anaconda"). A number in a line (half a degree, 365 days) is checked.
8. **No advice nobody asked for**, no question the pilot must answer, nothing about time apart.

### What is out, and how often it stood in the table before (344 lines)

| Pattern | Before | Example before | The same line now |
|---|---|---|---|
| A second or third sentence that is only the wink | 303 lines (88 %) had two sentences or more, nearly all ending on the wink; 41 were one sentence. After the rewrite 134 were one sentence | "Nothing to report. I checked twice." | "Nothing to report." |
| Fact, praise, twist: three sentences | 85 lines (25 %); every "time together" line and nearly every milestone. After it 2 | "10 jumps, you and I. I would do them all again. Most of them." | "10 jumps now, you and me." |
| The short verdict at the end | 61 lines (18 %): "Rude.", "Bold.", "Generous.", "Efficient.", "Show-off.", "Stubborn.", "Lovely." | "A 3 b gets through a whole day in 5.0 hours. Efficient." | "A 3 b gets a whole day done in 5.0 hours. The sunsets must be quick." |
| Praise off the shelf | 30 lines: "Well done" 12, "Congratulations" 8, "Well found", "Splendid", "Magnificent" | "Your first discovery. Well done. Nobody has found this one before. Now two of us have." | "Nobody had found this one before you. Your first discovery." |
| A feeling by its name | 28 lines: pleased 5, glad 5, happy, proud, impressed, satisfied, "I approve" | "Tussock Propagito, complete. The scanner is satisfied, and so am I." | "Tussock Propagito is complete. One more for Vista Genomics." |
| The notebook joke | 25 lines: list 8, counted, made a note, on file, wrote it down, checked twice, looked it up | "First white dwarf on your list. The list is getting longer. I like lists." | "First white dwarf you've scanned." |
| A thing given a mind, as the punchline | 21 lines: "did not notice", "has no idea", "must be proud", "has no opinion" | "A 3 b: 300 km wide, and still round. It must be proud." | "A 3 b: 300 km wide, and still round." |
| The aside that corrects the sentence before | 16 lines: "There is no air.", "On the list, I mean.", "Not that I had to walk.", "X, not Y", "less a sun than a ceiling" | "We have one hour in the air together. There is no air. I am pleased anyway." | "That's one hour of flying with you. I've enjoyed it." |
| A nameless somebody | 14 lines: "Somebody wound it up.", "Someone should leave a light on." | "Ground on A 3 b, rings above it. Somebody thought about the view." | "Rings over A 3 b, with ground to land on below." |
| Its own body, or what it lacks | 12 lines: plates 6, no nose, no mirror, no vote | "Promoted: Surveyor. I would clap, but I have plates." | "They've made you Surveyor. About time." |
| No contraction at all | 97 lines (28 %) with "do not", "I am", "it is"; no line with a contraction | "Fuel under a quarter, and that star will not feed us." | "Fuel's under a quarter, and we can't scoop this star." |
| One joke for a whole topic | Interdiction (8 of 8: they are rude), heat (8 of 8: cooking), most special planets | "Interdiction. This is not how one says hello." | "Interdiction. Someone's on our tail." |

A habit grows back under another name. While rewriting, two new ones came up and were cut down: "That's ..." as
the second sentence (21 lines, cut to 12) and ", and ..." in the middle (39, cut to 29). Count your own.

### Before a line goes in

1. Say it aloud. Would one person say it to another across a cockpit?
2. Is the fact in the first few words, and is the line true for every value the fact can take?
3. Cover the last sentence. If the line still works, cut that sentence, unless it is the topic's one joke.
4. Read the topic's variants in a row. Same first words, same length or same joke as another: change it.
5. Search the table for the word your joke turns on. If it stands three times already, find another joke or none.
6. `cargo test -p edcas-client --lib cuppy::lines` and write this file anew (the command at the top).

### What the tests hold, and what they cannot

Held: the words and marks of `NEVER` (praise off the shelf, feelings by name, the notebook, "somebody", "I mean",
"!", ";", dashes); the full forms of `UNCONTRACTED`; and for each topic at most a quarter of its variants ending in a
sentence of three words or fewer, at most a quarter with three sentences, none with four, at least a quarter that are
one sentence, and no more than two that begin with the same two words.

Not held: whether a line is funny, whether a topic tells one joke several ways in other words, whether a thing is
given a mind, whether a line is true, and how it sounds. A line can pass every test and still read as written copy.

The lines are English only, as the client is.
"#;

/// A variant's letter: a, b, ... z, then aa, ab.
pub(super) fn letter(n: usize) -> String {
    let one = |n: usize| char::from(b'a' + (n % 26) as u8);
    if n < 26 { one(n).to_string() } else { format!("{}{}", one(n / 26 - 1), one(n)) }
}

/// What a variant is said under: "*(only to a trader, on rival ground)* ", "*(only of a water world)* ".
pub(super) fn only(v: &Variant) -> String {
    let mut when: Vec<String> = v.when.iter().map(|c| c.in_words().to_string()).collect();
    if !v.of.is_empty() {
        when.push(format!("of \"{}\"", v.of));
    }
    if when.is_empty() {
        return String::new();
    }
    format!("*(only {})* ", when.join(", "))
}

/// The lines written on 2026-12-23 against repetition (the owner: "cuppy says often the same line"), by each family's
/// first number.
const SECOND_ROUND: &[(&str, u32)] = &[
    ("new-world", 11), ("life", 12), ("system-all-new", 9), ("system-done", 9), ("mapped", 9), ("sampled", 9), ("codex", 9), ("remark", 32), ("heat", 15),
    ("hull", 7), ("sold", 12), ("delivered", 9), ("big-bounty", 15), ("big-thargoid", 6), ("vouchers", 11), ("target", 6), ("foot-mission", 7), ("tally", 13),
];

fn is_of_the_second_round(name: &str) -> bool {
    name.rsplit_once('-').is_some_and(|(family, n)| SECOND_ROUND.iter().any(|(f, first)| *f == family && n.parse::<u32>().is_ok_and(|n| n >= *first)))
}

/// The document.
fn document() -> String {
    let count: usize = LINES.iter().map(|(_, all)| all.len()).sum();
    let mut unread = 0;
    let first_new = LINES.iter().position(|(t, _)| *t == NEW_FROM).unwrap_or(LINES.len());
    let mut out = format!(
        "# What Cuppy says\n\n\
        Every line Cuppy can say: {count} lines for {} occasions. **Not agreed yet:** this is the list for the owner to read.\n\n\
        How to answer: by number and letter. \"2a out\", \"14b: shorter\", \"all of 20 fine\".\n\n\
        - All lines were rewritten on 2026-12-21 for the voice (below); the marks of earlier rounds are gone.\n\
        - `new`: UNREAD lines that came after that, for how the commander plays, their Power, the engineers and the Todo list. Search for the mark to read only those.\n\
        - **Unsure**: the editor is not certain, and why.\n\
        - Numbers and names in the lines are examples; the real ones come from the game. \"A 3 b\" is a planet's short name.\n\
        - The lines of one occasion take turns.\n\
        - Nothing is said while you can't see Cuppy: on foot, in the SRV, in a map or a station's screens, in the camera suite, with the HUD off. What happens meanwhile is saved, up to five things, and told one after another when Cuppy is back; a line that went off the screen before you could read it is said again.\n\
        - *(only to a trader)*: said only then, and there oftener than the others (one time in three where one such line fits, up to two in three where four do).\n\n\
        Made from `crates/client/src/cuppy/lines.rs` and `lines_doc.rs`; do not edit this file by hand. After a change there:\n\
        `EDCAS_CUPPY_LINES=write cargo test -p edcas-client --lib the_list_of_lines`\n",
        LINES.len()
    );
    out += VOICE;
    for (n, (topic, all)) in LINES.iter().enumerate() {
        if let Some((_, title, intro)) = GROUPS.iter().find(|(first, _, _)| first == topic) {
            out += &format!("\n## {title}\n\n{intro}\n");
        }
        let (title, when, fact) = about(*topic);
        out += &format!("\n### {}. {title}\n\n{when} Mood: {:?}.\n\n", n + 1, mood_of(*topic));
        for (i, v) in all.iter().enumerate() {
            let unsure = UNSURE.iter().find(|(l, _)| *l == v.text).map_or(String::new(), |(_, why)| format!("<br>**Unsure:** {why}"));
            let is_new = n >= first_new || !v.when.is_empty() || is_of_the_second_round(v.name);
            unread += usize::from(is_new);
            out += &format!("- **{}{}** {}{}{}{unsure}\n", n + 1, letter(i), if is_new { "`new` " } else { "" }, only(v), fill(v.text, if v.of.is_empty() { fact } else { v.of }, "A 3 b", &More::examples()));
        }
        if let Some((_, plain)) = PLAIN.iter().find(|(t, _)| t == topic) {
            out += &format!("- **{} plain** {}\n", n + 1, plain.iter().map(|v| v.text).collect::<Vec<_>>().join(" / "));
        }
    }
    out.replace("UNREAD", &unread.to_string())
}

#[test]
fn a_variants_conditions_stand_before_it() {
    use super::who::{Ground, Side};
    assert_eq!(only(&v("a-1", "")), "");
    assert_eq!(only(&v("a-1", "").to(&[Cond::Lately(Trade::Trader), Cond::On(Ground::Rival)])), "*(only to a trader, on rival ground)* ");
    assert_eq!(only(&v("a-1", "").to(&[Cond::Side(Side::Empire)])), "*(only to the Empire's side)* ");
    assert_eq!(only(&v("a-1", "").of("water world")), "*(only of \"water world\")* ");
    assert_eq!([0, 25, 26, 27, 52].map(letter), ["a", "z", "aa", "ab", "ba"]);
}

#[test]
fn the_list_of_lines_is_what_cuppy_says() {
    for (marked, _) in UNSURE {
        assert!(LINES.iter().any(|(_, all)| all.iter().any(|v| v.text == *marked)), "a mark in lines_doc.rs is for a line that is gone: {marked}");
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/cuppy");
    if !dir.is_dir() {
        return; // The public source has no docs folder.
    }
    let file = dir.join("LINES.md");
    if std::env::var("EDCAS_CUPPY_LINES").is_ok_and(|v| v == "write") {
        std::fs::write(&file, document()).unwrap();
    }
    // Not assert_eq!: it would print both documents.
    let on_disk = std::fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n");
    assert!(on_disk == document(), "docs/cuppy/LINES.md is stale: EDCAS_CUPPY_LINES=write cargo test -p edcas-client --lib the_list_of_lines");
}
