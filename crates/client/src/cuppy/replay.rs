//! Cuppy over real journals, on the journals' own clock: what it would have said on a flight
//! that is over. Everything before `from` is the commander's history (read as the client reads
//! it at start), everything from `from` to `until` is flown again second by second.
//!
//! The journals hold no `Status.json`, so the ship's state is rebuilt from their events
//! ([`Ship`]): supercruise, witch space, docked, the tank, and "busy" where the client would see a
//! menu or a fight: the system scanner (from a honk or a scan in it until its events stop), the
//! surface scanner (a minute before its map is done), docking and landing, the market and the
//! counters of a station, an engineer's workshop (from the first roll to the last, with up to two
//! minutes between), and half a minute around every shot and kill. The galaxy and system maps
//! leave no trace in the journal and count as flying. The plotted route isn't in the journal
//! either, so low fuel is never warned of. A new session after half an hour is a new start of
//! EDCAS.
//!
//! Run by hand (`--ignored`), the folder and the time given in the environment:
//!
//! ```text
//! EDCAS_CUPPY_REPLAY=<journal folder> EDCAS_CUPPY_FROM=2026-12-20T00:00:00Z EDCAS_CUPPY_UNTIL=2026-12-22T00:00:00Z \
//! EDCAS_CUPPY_TALK=sometimes [EDCAS_CUPPY_MEMORY=<cuppy_memory.json to start from>] [EDCAS_CUPPY_ONLY=<commander>] \
//!   cargo test -p edcas-client --lib replay_a_journal_folder -- --ignored --nocapture
//! ```
//!
//! `EDCAS_CUPPY_TALK=all` runs Rarely, Sometimes and Often one after another;
//! `EDCAS_CUPPY_FRESH=1` reads no history, as for a new commander. The firsts that came and
//! were not said are counted at the end. `EDCAS_CUPPY_FREE=1`: Cuppy stands on its own, not in the ship's HUD.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::brain::{Brain, Flight};
use super::chronicle::{Chronicle, Moment};
use super::knows::{Family, Knows, Level};
use super::lines::{Topic, Variant};
use super::memory::Keeper;
use super::Mood;
use crate::info_panel::scoopable;
use crate::journal_follow::{feed, JournalLog};
use crate::settings::game_graphics::{CuppySettings, CuppyTalk};

/// One line said.
#[derive(Clone, Debug)]
pub struct Said {
    pub at: DateTime<Utc>,
    pub topic: Topic,
    pub mood: Mood,
    pub line: String,
    /// Which variant it was.
    pub variant: &'static Variant,
}

/// The events [`Ship`] reads that hold for longer than a moment.
const SHIP_EVENTS: [&str; 19] = [
    "LoadGame", "Location", "Loadout", "StartJump", "FSDJump", "CarrierJump", "SupercruiseEntry", "SupercruiseExit", "Docked", "Undocked", "Shutdown", "Embark", "Disembark", "Touchdown", "Liftoff", "LaunchSRV", "LaunchVessel",
    "DockSRV", "SRVDestroyed",
];

/// The ship as the journal tells it.
#[derive(Default)]
struct Ship {
    flight: Flight,
    capacity: f32,
    fuel: f32,
    landed: bool,
    on_foot: bool,
    in_srv: bool,
    /// The vessel that is out is the Nomad: it has a HUD with Cuppy in it, unlike an SRV.
    lander: bool,
    in_taxi: bool,
    /// Until when a short state holds: the heat, an interdiction.
    hot_until: Option<DateTime<Utc>>,
    pulled_until: Option<DateTime<Utc>>,
    attacked_until: Option<DateTime<Utc>>,
}

impl Ship {
    fn apply(&mut self, v: &Value, at: DateTime<Utc>) {
        let f = &mut self.flight;
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        let yes = |k: &str| v[k].as_bool() == Some(true);
        match text("event") {
            "LoadGame" => {
                f.live = true;
                f.commander = text("Commander").to_string();
                self.fuel = v["FuelLevel"].as_f64().unwrap_or(0.0) as f32;
                self.capacity = v["FuelCapacity"].as_f64().unwrap_or(0.0) as f32;
                (self.on_foot, self.in_srv, self.in_taxi) = (false, false, false);
            }
            "Shutdown" => f.live = false,
            "Music" if text("MusicTrack") == "MainMenu" => f.live = false,
            "Location" => {
                f.docked = v["Docked"].as_bool() == Some(true);
                (self.on_foot, self.in_srv, self.in_taxi) = (yes("OnFoot"), yes("InSRV"), yes("Taxi"));
            }
            "Loadout" => self.capacity = v["FuelCapacity"]["Main"].as_f64().unwrap_or(f64::from(self.capacity)) as f32,
            "StartJump" if text("JumpType") == "Hyperspace" => {
                f.jumping = true;
                // The client also counts the plotted route's stars (`NavRoute.json`, not in the
                // journal): a star that gives no fuel leaves it unknown, and Cuppy silent.
                f.fuel_star = scoopable(text("StarClass")).then_some(true);
            }
            "FSDJump" | "CarrierJump" => {
                f.jumping = false;
                f.supercruise = text("event") == "FSDJump";
                self.fuel = v["FuelLevel"].as_f64().map_or(self.fuel, |l| l as f32);
            }
            "UnderAttack" => self.attacked_until = Some(at + chrono::Duration::seconds(20)),
            "SupercruiseEntry" => f.supercruise = true,
            "SupercruiseExit" => f.supercruise = false,
            "FuelScoop" => self.fuel = v["Total"].as_f64().map_or(self.fuel, |l| l as f32),
            "RefuelAll" | "RefuelPartial" => self.fuel = self.capacity,
            "Docked" => f.docked = true,
            "Undocked" => f.docked = false,
            "Touchdown" => self.landed = true,
            "Liftoff" => self.landed = false,
            "Disembark" => (self.on_foot, self.in_srv, self.in_taxi) = (true, false, false),
            "Embark" => (self.on_foot, self.in_srv, self.in_taxi) = (false, yes("SRV"), yes("Taxi")),
            "LaunchSRV" => (self.in_srv, self.lander) = (true, false),
            "LaunchVessel" => (self.in_srv, self.lander) = (true, true),
            "DockSRV" | "SRVDestroyed" => (self.in_srv, self.lander) = (false, false),
            "HeatWarning" => self.hot_until = Some(at + chrono::Duration::seconds(4)),
            "Interdicted" | "EscapeInterdiction" => self.pulled_until = Some(at + chrono::Duration::seconds(8)),
            _ => {}
        }
        if !f.live {
            f.supercruise = false;
            f.jumping = false;
        }
    }

    fn at(&mut self, now: DateTime<Utc>, [busy, screen]: [bool; 2]) -> Flight {
        let f = &mut self.flight;
        f.seq += 1;
        (f.busy, f.screen) = (busy, screen);
        f.overheating = self.hot_until.is_some_and(|t| t > now);
        f.interdicted = self.pulled_until.is_some_and(|t| t > now);
        (f.landed, f.on_foot) = (self.landed && !self.on_foot, self.on_foot);
        f.away = self.on_foot || (self.in_srv && !self.lander) || self.in_taxi;
        f.danger = self.attacked_until.is_some_and(|t| t > now);
        f.fuel = (!self.on_foot && self.capacity > 0.0).then(|| (self.fuel / self.capacity).clamp(0.0, 1.0));
        f.clone()
    }
}

type Stretch = (DateTime<Utc>, DateTime<Utc>);

/// The stretches of time in which the client would see a menu or a manoeuvre, and those of them in which a scanner or
/// a station's screens hide Cuppy.
fn busy_times(events: &[(DateTime<Utc>, Value)]) -> [Vec<Stretch>; 2] {
    let s = chrono::Duration::seconds;
    let (mut screens, mut out): (Vec<Stretch>, Vec<Stretch>) = Default::default();
    let mut fss: Option<(DateTime<Utc>, DateTime<Utc>)> = None;
    let mut granted: Option<DateTime<Utc>> = None;
    let mut rolled: Option<DateTime<Utc>> = None;
    for (at, v) in events {
        let event = v["event"].as_str().unwrap_or_default();
        let in_fss = matches!(event, "FSSDiscoveryScan" | "FSSBodySignals" | "FSSAllBodiesFound" | "FSSSignalDiscovered" | "ScanBaryCentre")
            || (event == "Scan" && v["ScanType"].as_str() == Some("Detailed"));
        let ends_fss = matches!(event, "StartJump" | "SupercruiseExit" | "Docked" | "Shutdown");
        if in_fss {
            fss = Some(match fss {
                // The scanner stays open while the player tunes from one body to the next.
                Some((from, last)) if *at - last <= s(90) => (from, *at),
                Some(done) => {
                    screens.push((done.0 - s(3), done.1 + s(3)));
                    (*at, *at)
                }
                None => (*at, *at),
            });
        } else if ends_fss {
            if let Some(done) = fss.take() {
                screens.push((done.0 - s(3), done.1 + s(3)));
            }
        }
        match event {
            "SAAScanComplete" => screens.push((*at - s(60), *at + s(2))),
            "Touchdown" => out.push((*at - s(30), *at)),
            "DockingGranted" => granted = Some(*at),
            "Docked" => out.push((granted.take().unwrap_or(*at - s(60)), *at)),
            "MarketBuy" | "MarketSell" | "ColonisationContribution" | "MissionAccepted" | "MissionCompleted" | "RedeemVoucher" | "MultiSellExplorationData" | "SellExplorationData" | "SellOrganicData" | "ModuleBuy" | "ModuleSell"
            | "ShipyardBuy" => screens.push((*at - s(20), *at + s(8))),
            // The menu stays open while the player chooses the next one.
            "EngineerCraft" | "EngineerContribution" | "EngineerProgress" if !v["Engineers"].is_array() => {
                let from = rolled.replace(*at).filter(|last| *at - *last <= s(120)).unwrap_or(*at - s(20));
                screens.push((from, *at + s(8)));
            }
            "UnderAttack" | "ShieldState" | "HullDamage" | "Bounty" | "FactionKillBond" | "CapShipBond" => out.push((*at - s(20), *at + s(20))),
            _ => {}
        }
    }
    if let Some(done) = fss {
        screens.push((done.0 - s(3), done.1 + s(3)));
    }
    out.extend(&screens);
    // One after another without an overlap, so a moment is looked up quickly.
    [out, screens].map(|mut list| {
        list.sort();
        list.dedup_by(|next, last| {
            let joins = next.0 <= last.1;
            if joins {
                last.1 = last.1.max(next.1);
            }
            joins
        });
        list
    })
}

/// The time of a journal line, read without parsing the whole line.
fn time_of_line(line: &[u8]) -> Option<DateTime<Utc>> {
    let head = std::str::from_utf8(&line[..line.len().min(60)]).ok()?;
    let at = head.find("\"timestamp\":\"")? + 13;
    DateTime::parse_from_rfc3339(head.get(at..at + 20)?).ok().map(|t| t.with_timezone(&Utc))
}

/// A journal line's event, read without parsing it.
fn event_of_line(line: &[u8]) -> &str {
    let name = line.get(EVENT_AT..).and_then(|rest| rest.strip_prefix(b"\"event\":\"")).unwrap_or_default();
    let end = name.iter().position(|&b| b == b'"').unwrap_or(0);
    std::str::from_utf8(&name[..end]).unwrap_or_default()
}

/// Where a journal line names its event, after the timestamp of fixed width.
const EVENT_AT: usize = r#"{ "timestamp":"2026-12-20T07:27:15Z", "#.len();

/// What is replayed and how.
pub struct Run<'a> {
    pub dir: &'a Path,
    pub from: DateTime<Utc>,
    pub until: DateTime<Utc>,
    pub talk: CuppyTalk,
    /// A `cuppy_memory.json` to begin with; `None`: Cuppy is switched on at `from`.
    pub memory: Option<String>,
    /// Only this commander's sessions are flown (a folder may hold several accounts).
    pub only: Option<String>,
    /// No history: the commander is new, everything is a first.
    pub fresh: bool,
    /// Cuppy stands on its own and not in the ship's HUD: it talks on foot too.
    pub free: bool,
}

/// The firsts of a life: what a new commander must not miss.
fn is_first(m: &Moment) -> bool {
    matches!(m, Moment::FirstStar(_) | Moment::FirstPlanet(_) | Moment::FirstLanding | Moment::FirstFootfall | Moment::FirstDiscovery | Moment::FirstMapping | Moment::FarFromSol(_) | Moment::JumpRecord(_) | Moment::Rank(..) | Moment::FirstRung(_))
}

/// What a replay gives: the lines, how many hours the game ran, and the firsts that happened.
pub struct Replayed {
    pub said: Vec<Said>,
    pub hours: f64,
    /// Lines said while the commander was out of the ship.
    pub away: usize,
    pub firsts: Vec<(DateTime<Utc>, String)>,
    /// How the commander plays, as shares, at the start and at the end.
    pub pictures: [String; 2],
    /// Since when they know a family how well.
    pub levels: Vec<(DateTime<Utc>, Family, Level)>,
}

/// Every line Cuppy says from `from` to `until`.
pub fn replay(run: &Run) -> Replayed {
    let mut files = crate::journal_reader::find_all_journal_files(run.dir);
    files.reverse();
    let mut chronicle = Chronicle::default();
    let mut live: Vec<(DateTime<Utc>, Vec<u8>, Value)> = Vec::new();
    // The session `from` falls into: what the ship was doing when Cuppy was switched on.
    let mut session: Vec<Value> = Vec::new();
    for file in &files {
        let bytes = std::fs::read(file).unwrap_or_default();
        for line in bytes.split_inclusive(|&b| b == b'\n') {
            let at = time_of_line(line);
            if at.is_some_and(|at| at < run.from) {
                let event = event_of_line(line);
                if event == "LoadGame" {
                    session.clear();
                }
                if SHIP_EVENTS.contains(&event) {
                    session.extend(serde_json::from_slice::<Value>(line).ok());
                }
            }
            match at {
                Some(at) if at >= run.from && at < run.until => {
                    if let Ok(v) = serde_json::from_slice::<Value>(line) {
                        let mut owned = line.to_vec();
                        if !owned.ends_with(b"\n") {
                            owned.push(b'\n');
                        }
                        live.push((at, owned, v));
                    }
                }
                Some(at) if at >= run.until => {}
                _ if run.fresh => {}
                _ if line.ends_with(b"\n") => {
                    feed(&mut chronicle, line);
                }
                _ => {
                    feed(&mut chronicle, &[line, b"\n"].concat());
                }
            }
        }
    }
    chronicle.set_loaded();
    live.sort_by_key(|(at, _, _)| *at);
    let events: Vec<(DateTime<Utc>, Value)> = live.iter().map(|(at, _, v)| (*at, v.clone())).collect();
    let busy = busy_times(&events);

    let scratch = std::env::temp_dir().join(format!("edcas-cuppy-replay-{}-{:?}", std::process::id(), run.talk));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let memory_file = scratch.join("cuppy_memory.json");
    if let Some(seed) = &run.memory {
        std::fs::write(&memory_file, seed).unwrap();
    }
    let mut keeper = Keeper::open(memory_file, run.from);

    let wishes = CuppySettings { enabled: true, talk: run.talk, special_planets: true, in_hud: !run.free, ..CuppySettings::default() };
    let base = Instant::now();
    let Some(&(start, _, _)) = live.first() else { return Replayed { said: Vec::new(), hours: 0.0, away: 0, firsts: Vec::new(), pictures: Default::default(), levels: Vec::new() } };
    let before = picture(&chronicle);
    let (mut levels, mut knew) = (Vec::new(), Knows::default());
    let mut firsts = Vec::new();
    let mut away = 0;
    let clock = |t: DateTime<Utc>| base + Duration::from_secs((t - start).num_seconds().max(0) as u64);
    let mut ship = Ship::default();
    for v in &session {
        ship.apply(v, run.from);
    }
    let mut brain = Brain::new(start.timestamp() as usize);
    brain.remember(keeper.said());
    let mut said = Vec::new();
    let mut next = 0;
    let mut t = start;
    let mut hours = 0.0;
    let mut last_live: Option<DateTime<Utc>> = None;
    let end = live.last().map_or(start, |l| l.0) + chrono::Duration::seconds(60);
    while t <= end {
        while next < live.len() && live[next].0 <= t {
            let (at, line, v) = &live[next];
            // A new session after a long break: EDCAS was started anew too.
            if v["event"].as_str() == Some("LoadGame") && last_live.is_some_and(|l| *at - l > chrono::Duration::minutes(30)) {
                // Seeded by the clock, as the client does.
                brain = Brain::new(at.timestamp() as usize);
                brain.remember(keeper.said());
                // The past is read anew: none of it is news.
                chronicle.set_loaded();
            }
            let seen = chronicle.count();
            feed(&mut chronicle, line);
            firsts.extend(chronicle.since(seen).filter(|m| is_first(m)).map(|m| (*at, format!("{m:?}"))));
            ship.apply(v, *at);
            next += 1;
        }
        let mine = run.only.as_ref().is_none_or(|c| *c == ship.flight.commander);
        let flight = ship.at(t, busy.each_ref().map(|list| list.get(list.partition_point(|(_, end)| *end < t)).is_some_and(|(begin, _)| *begin <= t)));
        let flight = Flight { live: flight.live && mine, ..flight };
        let now = clock(t);
        if flight.live {
            hours += 1.0 / 3600.0;
            last_live = Some(t);
            let flying = brain.alive(now);
            keeper.step(now, t, chronicle.counts(), flying);
            if let Some(mark) = keeper.due(t).filter(|_| flying) {
                if brain.offer(now, &mark) {
                    keeper.told(&mark, t);
                }
            }
        }
        let who = chronicle.who(t, &wishes);
        if who.knows != knew {
            let changed = Family::ALL.into_iter().filter(|f| who.knows.of(*f) != knew.of(*f));
            levels.extend(changed.filter_map(|f| Some((t, f, who.knows.of(f)?))));
            knew = who.knows;
        }
        let thought = brain.step(now, wishes, &flight, &chronicle, &who, keeper.lore());
        if let Some((line, variant)) = thought.line.zip(brain.variant()) {
            keeper.heard(variant.name);
            if let Some(fact) = brain.fact() {
                keeper.told_of(fact.id(), t);
            }
            away += usize::from(flight.away);
            said.push(Said { at: t, topic: brain.topic().unwrap_or(Topic::Remark), mood: thought.mood, line, variant });
        }
        // Between sessions nothing happens: on to the next event.
        t = if !flight.live && next < live.len() && live[next].0 > t + chrono::Duration::seconds(120) { live[next].0 } else { t + chrono::Duration::seconds(1) };
    }
    drop(keeper);
    let _ = std::fs::remove_dir_all(&scratch);
    Replayed { said, hours, away, firsts, pictures: [before, picture(&chronicle)], levels }
}

/// How the last commander plays, as shares and never with a name.
fn picture(chronicle: &Chronicle) -> String {
    chronicle.play().map_or_else(|| "nothing known".to_string(), |p| p.report())
}

/// The lines as a transcript, with the time of day (UTC), their topic, which variant it was and
/// the conditions that chose it.
pub fn transcript(said: &[Said]) -> String {
    said.iter()
        .map(|s| {
            let why = s.variant.when.iter().map(|c| c.in_words()).collect::<Vec<_>>().join(", ");
            let why = if why.is_empty() { s.variant.name.to_string() } else { format!("{}: {why}", s.variant.name) };
            format!("{}  {:<28} {:<8} {}  [{why}]\n", s.at.format("%Y-%m-%d %H:%M:%S"), format!("{:?}", s.topic), format!("{:?}", s.mood), s.line)
        })
        .collect()
}

fn talk_of(name: &str) -> CuppyTalk {
    match name.to_lowercase().as_str() {
        "rarely" => CuppyTalk::Rarely,
        "often" => CuppyTalk::Often,
        "warnings" | "warningsonly" => CuppyTalk::WarningsOnly,
        _ => CuppyTalk::Sometimes,
    }
}

#[test]
#[ignore = "needs a journal folder"]
fn replay_a_journal_folder() {
    let Ok(dir) = std::env::var("EDCAS_CUPPY_REPLAY") else { return };
    let time = |k: &str, or: &str| std::env::var(k).unwrap_or(or.to_string()).parse::<DateTime<Utc>>().expect(k);
    let (from, until) = (time("EDCAS_CUPPY_FROM", "1970-01-01T00:00:00Z"), time("EDCAS_CUPPY_UNTIL", "2100-01-01T00:00:00Z"));
    let memory = std::env::var("EDCAS_CUPPY_MEMORY").ok().map(|p| std::fs::read_to_string(PathBuf::from(p)).expect("the memory file"));
    let talks = match std::env::var("EDCAS_CUPPY_TALK").unwrap_or_default().as_str() {
        "all" => vec![CuppyTalk::Rarely, CuppyTalk::Sometimes, CuppyTalk::Often],
        one => vec![talk_of(one)],
    };
    for talk in talks {
        let started = Instant::now();
        let run = Run { dir: Path::new(&dir), from, until, talk, memory: memory.clone(), only: std::env::var("EDCAS_CUPPY_ONLY").ok(), fresh: std::env::var("EDCAS_CUPPY_FRESH").is_ok(), free: std::env::var("EDCAS_CUPPY_FREE").is_ok() };
        let Replayed { said, hours, away, firsts, pictures, levels } = replay(&run);
        println!("== {talk:?}: {} lines in {hours:.2} hours in the game, {:.1} an hour (replayed in {:.1} s)", said.len(), said.len() as f64 / hours.max(0.01), started.elapsed().as_secs_f32());
        println!("{away} of them out of the ship");
        println!("the play before: {}\nthe play after:  {}", pictures[0], pictures[1]);
        for (at, family, level) in &levels {
            println!("level: {} {level:?} in {}", at.format("%Y-%m-%d"), family.in_words());
        }
        print!("{}", transcript(&said));
        let gaps: Vec<i64> = said.windows(2).map(|w| (w[1].at - w[0].at).num_minutes()).collect();
        println!("minutes between lines: {gaps:?}");
        let milestones = [Topic::Landing, Topic::Footfall, Topic::Discovery, Topic::Mapping, Topic::Rank, Topic::FarFromSol, Topic::NeutronStar, Topic::BlackHole, Topic::Star, Topic::EarthLike, Topic::Planet, Topic::JumpRecord];
        let told = said.iter().filter(|s| milestones.contains(&s.topic)).count();
        let mut times: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
        for s in &said {
            *times.entry(s.variant.name).or_default() += 1;
        }
        println!("each line's times: {times:?}");
        println!("firsts: {} happened, {told} said", firsts.len());
        for (at, m) in &firsts {
            println!("  {}  {m}", at.format("%Y-%m-%d %H:%M:%S"));
        }
        println!();
    }
}
