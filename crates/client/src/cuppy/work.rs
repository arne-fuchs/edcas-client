//! The work of every trade: what a trader, a miner, a fighter ... would want a word about, as the
//! explorer has their finds and finished systems ([`super::chronicle`]). Three things:
//!
//! - **Finds and finished work** ([`Work::apply`] gives them as [`Moment`]s): a sale, a rich
//!   asteroid, a big bounty, a mission done. What is sold comes in many small events (one for each
//!   good), so everything sold since docking is added up and told of as one sum.
//! - **The session so far** ([`Session`]): what was done since EDCAS started or since the
//!   commander came back. Not since the last station, as the explorer's leg: a trader docks every
//!   ten minutes.
//! - **How often** a kind of work was done this session ([`Work::times`]), so routine fades.
//!
//! The limits below are set on one veteran's journals (2,003 files): each is told beside its number.

use std::collections::{HashMap, HashSet};
use std::mem::{discriminant, Discriminant};

use chrono::{DateTime, Utc};
use edcas_common::format::group_thousands;
use edcas_common::names;
use serde_json::Value;

use super::chronicle::Moment;
use super::play::{is_thargoid, trade_of_mission, Around};
use super::who::Trade;
use super::workshop::Workshop;

/// A sale, vouchers and data under this many credits show on Cuppy's face at most.
const WORTH: i64 = 50_000;
/// The best sale so far is told of when it beats the last one by a tenth, from a million on.
const BEST_SALE: i64 = 1_000_000;
/// An asteroid with so much of one thing is rich, in percent: 1 in 20 (half have under 19 %).
const RICH: f64 = 40.0;
/// A big bounty: 1 in 20.
const BIG_BOUNTY: i64 = 1_000_000;
/// The bond for a big Thargoid; the small scouts bring under a tenth of a million.
const BIG_THARGOID: i64 = 4_000_000;
/// So many merits are as much as a kill: a session with any brings 2,100 of them, 1 in 10 brings 12,000.
const MERITS: u32 = 300;
/// A break this long ends a session, in minutes.
const BREAK: i64 = 30;

/// What was done this session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Session {
    /// In space and on foot.
    pub kills: u32,
    /// Bounties and bonds for them.
    pub bounties: i64,
    pub thargoids: u32,
    pub missions: u32,
    /// Tonnes sold that were bought before, and what they brought on top.
    pub sold: u32,
    pub profit: i64,
    /// Tonnes mined.
    pub refined: u32,
    /// Tonnes for construction sites.
    pub delivered: u32,
    /// Credits for exploration data and samples.
    pub data: i64,
    /// Merits for the commander's Power.
    pub merits: u32,
}

impl Session {
    /// How much it is, to tell whether it has grown: about one for a kill or a hundred tonnes.
    pub fn size(&self) -> u32 {
        self.kills + 3 * (self.thargoids + self.missions) + (self.sold + self.delivered) / 100 + self.refined / 5 + 3 * u32::from(self.data > 0) + self.merits / MERITS
    }

    /// "14 kills, worth 2.1 million, 3 missions done": the four biggest pieces at most.
    pub fn in_words(&self) -> String {
        let n = |n: u32, one: &str, many: &str| format!("{} {}", group_thousands(i64::from(n)), if n == 1 { one } else { many });
        let with = |what: String, credits: i64, then: &dyn Fn(String) -> String| if credits >= WORTH { format!("{what}, {}", then(money(credits))) } else { what };
        let mut parts = [
            (self.kills, with(n(self.kills, "kill", "kills"), self.bounties, &|paid| format!("worth {paid}"))),
            (3 * self.thargoids, n(self.thargoids, "Thargoid down", "Thargoids down")),
            (3 * self.missions, n(self.missions, "mission done", "missions done")),
            (self.sold.div_ceil(100), with(n(self.sold, "tonne sold", "tonnes sold"), self.profit, &|made| format!("{made} profit"))),
            (self.refined.div_ceil(5), n(self.refined, "tonne mined", "tonnes mined")),
            (self.delivered.div_ceil(100), n(self.delivered, "tonne delivered to construction sites", "tonnes delivered to construction sites")),
            (self.merits / MERITS, n(self.merits, "merit", "merits")),
            (if self.data >= WORTH { 3 } else { 0 }, format!("{} credits for data", money(self.data))),
        ];
        parts.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
        parts.into_iter().filter(|(size, _)| *size > 0).take(4).map(|(_, words)| words).collect::<Vec<_>>().join(", ")
    }
}

/// What was handed in since docking.
#[derive(Clone, Default)]
struct Stop {
    profit: i64,
    ore: i64,
    delivered: u32,
    vouchers: i64,
    data: i64,
    samples: i64,
    /// The best sale before this stop.
    best: i64,
    workshop: Workshop,
    /// The kinds of work counted for this stop.
    counted: HashSet<Discriminant<Moment>>,
}

#[derive(Clone, Default)]
pub struct Work {
    pub session: Session,
    /// Which session it is, for whoever wants something once in each.
    pub number: u32,
    stop: Stop,
    times: HashMap<Discriminant<Moment>, u32>,
    /// The systems told of as slipping ([`Moment::Slipping`]).
    slipping: HashSet<i64>,
    /// The trades told of as new for the commander ([`Moment::NewFor`]).
    new_for: HashSet<Trade>,
    last: Option<DateTime<Utc>>,
}

/// Credits in words: "2.1 million", "640,000". Never more than it was.
pub fn money(credits: i64) -> String {
    let tenths = |unit: i64, word: &str| {
        let n = credits / (unit / 10);
        if n % 10 == 0 { format!("{} {word}", group_thousands(n / 10)) } else { format!("{}.{} {word}", group_thousands(n / 10), n % 10) }
    };
    match credits {
        1_000_000_000.. => tenths(1_000_000_000, "billion"),
        1_000_000.. => tenths(1_000_000, "million"),
        _ => group_thousands(credits / 1000 * 1000),
    }
}

/// What a kind of work is counted as. An effect and a finished upgrade are both a visit at a workshop.
fn kind(moment: &Moment) -> Discriminant<Moment> {
    match moment {
        Moment::EffectApplied(module) => discriminant(&Moment::UpgradeFinished(module.clone())),
        _ => discriminant(moment),
    }
}

fn count(v: &Value) -> u32 {
    u32::try_from(v.as_u64().unwrap_or(0)).unwrap_or(0)
}

impl Work {
    pub fn new_session(&mut self) {
        *self = Work { number: self.number + 1, last: self.last, ..Work::default() };
    }

    /// Whether the commander comes back at `time` after a break.
    pub fn is_back(&self, time: DateTime<Utc>) -> bool {
        self.last.is_some_and(|last| (time - last).num_minutes() >= BREAK)
    }

    pub fn seen(&mut self, time: DateTime<Utc>) {
        self.last = Some(time);
    }

    /// How often this kind of work was done this session, this time included; `None` where that
    /// isn't counted here. What is handed in counts once a stop.
    pub fn times(&self, moment: &Moment) -> Option<u32> {
        self.times.get(&kind(moment)).copied()
    }

    /// Counts something that isn't work by the session too.
    pub fn count(&mut self, moment: &Moment) {
        *self.times.entry(kind(moment)).or_default() += 1;
    }

    /// Whether this system was not told of yet as slipping, this session.
    pub fn first_slip(&mut self, system: i64) -> bool {
        self.slipping.insert(system)
    }

    /// Whether `trade` was not told of yet as new for the commander, this session.
    pub fn first_of(&mut self, trade: Trade) -> bool {
        self.new_for.insert(trade)
    }

    /// Takes in an event; gives what is worth telling of it. `best`: the commander's best sale.
    pub fn apply(&mut self, v: &Value, around: &Around, best: &mut i64) -> Option<Moment> {
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        let credits = |k: &str| v[k].as_i64().unwrap_or(0);
        let (moment, handed_in) = match text("event") {
            "Docked" => {
                self.stop = Stop { best: *best, ..Stop::default() };
                return None;
            }
            "MarketSell" => {
                let count = count(&v["Count"]);
                if around.mined.contains(&names::commodity_key(text("Type"))) {
                    self.stop.ore += credits("TotalSale");
                    ((self.stop.ore >= WORTH).then_some(Moment::OreSold(self.stop.ore)), true)
                } else {
                    let profit = credits("TotalSale") - credits("AvgPricePaid") * i64::from(count);
                    self.session.sold += count;
                    self.session.profit += profit;
                    self.stop.profit += profit;
                    *best = (*best).max(self.stop.profit);
                    let made = self.stop.profit;
                    let is_best = self.stop.best > 0 && made >= BEST_SALE && made / 11 >= self.stop.best / 10;
                    ((made >= WORTH).then_some(if is_best { Moment::BestSale(made) } else { Moment::Sold(made) }), true)
                }
            }
            "ColonisationContribution" => {
                let more: u32 = v["Contributions"].as_array().into_iter().flatten().map(|c| count(&c["Amount"])).sum();
                self.session.delivered += more;
                self.stop.delivered += more;
                ((self.stop.delivered > 0).then_some(Moment::Delivered(self.stop.delivered)), true)
            }
            "RedeemVoucher" if matches!(text("Type"), "bounty" | "CombatBond") => {
                self.stop.vouchers += credits("Amount");
                ((self.stop.vouchers >= WORTH).then_some(Moment::Vouchers(self.stop.vouchers)), true)
            }
            "MultiSellExplorationData" | "SellExplorationData" => {
                self.session.data += credits("TotalEarnings");
                self.stop.data += credits("TotalEarnings");
                ((self.stop.data >= WORTH).then_some(Moment::DataSold(self.stop.data)), true)
            }
            "SellOrganicData" => {
                let paid: i64 = v["BioData"].as_array().into_iter().flatten().map(|b| b["Value"].as_i64().unwrap_or(0) + b["Bonus"].as_i64().unwrap_or(0)).sum();
                self.session.data += paid;
                self.stop.samples += paid;
                ((self.stop.samples >= WORTH).then_some(Moment::SamplesSold(self.stop.samples)), true)
            }
            "MissionCompleted" => {
                self.session.missions += 1;
                let name = text("Name").to_lowercase();
                let moment = match trade_of_mission(&name, text("TargetFaction")) {
                    Some(Trade::Mercenary) => Some(Moment::FootMission),
                    Some(Trade::Fighter | Trade::XenoHunter) if name.contains("massacre") => match count(&v["KillCount"]) {
                        0 | 1 => None,
                        kills => Some(Moment::Massacre(kills)),
                    },
                    Some(Trade::Fighter | Trade::XenoHunter) => (credits("Reward") >= WORTH).then_some(Moment::Target(credits("Reward"))),
                    _ => None,
                };
                (moment, true)
            }
            "EngineerCraft" | "EngineerProgress" => (self.stop.workshop.apply(v), true),
            "Bounty" | "FactionKillBond" | "CapShipBond" => {
                let reward = v["TotalReward"].as_i64().or(v["Reward"].as_i64()).unwrap_or(0);
                if is_thargoid(text("VictimFaction")) {
                    self.session.thargoids += 1;
                    ((reward >= BIG_THARGOID).then_some(Moment::BigThargoid(reward)), false)
                } else {
                    self.session.kills += 1;
                    self.session.bounties += reward;
                    ((text("event") == "Bounty" && reward >= BIG_BOUNTY && !around.on_foot).then_some(Moment::BigBounty(reward)), false)
                }
            }
            "PowerplayMerits" => {
                self.session.merits += count(&v["MeritsGained"]);
                (None, false)
            }
            "MiningRefined" => {
                self.session.refined += 1;
                (None, false)
            }
            "ProspectedAsteroid" => {
                let share = |m: &Value| m["Proportion"].as_f64().unwrap_or(0.0);
                let rich = v["Materials"].as_array().into_iter().flatten().max_by(|a, b| share(a).total_cmp(&share(b))).filter(|m| share(m) >= RICH);
                let moment = match text("MotherlodeMaterial") {
                    "" => rich.map(|m| Moment::RichRock(format!("{:.0} % {}", share(m).floor(), names::commodity(m["Name"].as_str().unwrap_or_default())))),
                    core => Some(Moment::Motherlode(names::commodity(core))),
                };
                // One already dug at is prospected again to see what is left.
                (moment.filter(|_| v["Remaining"].as_f64().is_none_or(|left| left >= 100.0)), false)
            }
            "AsteroidCracked" => (Some(Moment::Cracked), false),
            _ => return None,
        };
        let moment = moment?;
        if !handed_in || self.stop.counted.insert(kind(&moment)) {
            *self.times.entry(kind(&moment)).or_default() += 1;
        }
        Some(moment)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// What `events` give, of a commander whose best sale was `best`.
    fn told(best: i64, events: &[Value]) -> (Vec<Moment>, Work) {
        let (mut work, mut best) = (Work::default(), best);
        let around = Around { mined: vec!["platinum".to_string()], ..Around::default() };
        let moments = events.iter().filter_map(|v| work.apply(v, &around, &mut best)).collect();
        (moments, work)
    }

    fn sale(what: &str, count: i64, price: i64, paid: i64) -> Value {
        json!({ "event": "MarketSell", "Type": what, "Count": count, "SellPrice": price, "TotalSale": count * price, "AvgPricePaid": paid })
    }

    #[test]
    fn credits_in_words_never_say_more_than_it_was() {
        for (credits, words) in [(640_999, "640,000"), (1_000_000, "1 million"), (2_190_000, "2.1 million"), (999_999_999, "999.9 million"), (1_250_000_000, "1.2 billion"), (50_000, "50,000")] {
            assert_eq!(money(credits), words);
        }
    }

    #[test]
    fn a_stop_is_told_of_as_one_sum() {
        let dock = json!({ "event": "Docked" });
        let (moments, work) = told(0, &[dock.clone(), sale("gold", 100, 9_000, 8_000), sale("silver", 200, 6_000, 5_500), dock, sale("gold", 100, 9_000, 8_000)]);
        assert_eq!(moments, [Moment::Sold(100_000), Moment::Sold(200_000), Moment::Sold(100_000)]);
        assert_eq!(work.times(&Moment::Sold(0)), Some(2), "two stops, not three goods");
        assert_eq!(work.session.in_words(), "400 tonnes sold, 300,000 profit");
        // At a loss, or hardly worth it: not a word.
        assert_eq!(told(0, &[sale("gold", 100, 8_000, 9_000), sale("gold", 1, 9_000, 8_000)]).0, []);
    }

    #[test]
    fn a_visit_at_a_workshop_counts_once_whatever_was_done_there() {
        use super::super::workshop::tests::{effect, roll};
        let dock = json!({ "event": "Docked" });
        let (engine, plant) = ("int_engine_size5_class5", "int_powerplant_size5_class5");
        let (moments, work) = told(0, &[dock.clone(), roll("MainEngines", engine, 5, 1.0), effect("MainEngines", engine, 5, 1.0), roll("PowerPlant", plant, 5, 1.0), dock, effect("PowerPlant", plant, 5, 1.0)]);
        assert_eq!(moments.len(), 4);
        assert_eq!([Moment::UpgradeFinished(String::new()), Moment::EffectApplied(String::new())].map(|m| work.times(&m)), [Some(2); 2]);
    }

    #[test]
    fn the_best_sale_beats_the_last_by_a_tenth() {
        let made = |best: i64, million: i64| told(best, &[json!({ "event": "Docked" }), sale("gold", 1000, 1000 * million + 1, 1)]).0;
        assert_eq!(made(10_000_000, 12), [Moment::BestSale(12_000_000)]);
        assert_eq!(made(10_000_000, 10), [Moment::Sold(10_000_000)]);
        assert_eq!(made(0, 12), [Moment::Sold(12_000_000)], "the first sale of all beats nothing");
    }

    #[test]
    fn what_was_mined_is_the_miners_sale() {
        let rock = |share: f64, left: f64| json!({ "event": "ProspectedAsteroid", "Materials": [{ "Name": "Painite", "Proportion": share }, { "Name": "Water", "Proportion": 3.0 }], "Remaining": left });
        let core = json!({ "event": "ProspectedAsteroid", "Materials": [], "MotherlodeMaterial": "Opal", "MotherlodeMaterial_Localised": "Leerenopal", "Remaining": 100.0 });
        let (moments, work) = told(0, &[rock(44.9, 100.0), rock(44.9, 60.0), rock(30.0, 100.0), core, json!({ "event": "AsteroidCracked" }), json!({ "event": "MiningRefined", "Type": "$platinum_name;" }), sale("platinum", 40, 200_000, 0)]);
        assert_eq!(moments, [Moment::RichRock("44 % Painite".into()), Moment::Motherlode("Void Opal".into()), Moment::Cracked, Moment::OreSold(8_000_000)]);
        assert_eq!(work.session.in_words(), "1 tonne mined");
    }

    #[test]
    fn kills_and_missions_make_an_evening() {
        let bounty = |n: i64| json!({ "event": "Bounty", "TotalReward": n, "VictimFaction": "X" });
        let mission = |name: &str, more: Value| {
            let mut v = json!({ "event": "MissionCompleted", "Name": name, "Reward": 2_300_000 });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            v
        };
        let thargoid = |n: i64| json!({ "event": "FactionKillBond", "Reward": n, "VictimFaction": "$faction_Thargoid;" });
        let events = [
            bounty(300_000),
            bounty(1_400_000),
            json!({ "event": "FactionKillBond", "Reward": 40_000, "VictimFaction": "X" }),
            thargoid(75_000),
            thargoid(6_500_000),
            mission("Mission_Massacre_Conflict_name", json!({ "KillCount": 45 })),
            mission("Mission_Assassinate_name", json!({})),
            mission("Mission_OnFoot_Salvage_name", json!({})),
            mission("Mission_AltruismCredits_name", json!({})),
        ];
        let (moments, work) = told(0, &events);
        assert_eq!(moments, [Moment::BigBounty(1_400_000), Moment::BigThargoid(6_500_000), Moment::Massacre(45), Moment::Target(2_300_000), Moment::FootMission]);
        assert_eq!(work.session.in_words(), "4 missions done, 2 Thargoids down, 3 kills, worth 1.7 million");
        assert_eq!(work.session.size(), 3 + 6 + 12);
    }

    #[test]
    fn a_break_begins_a_new_session() {
        let at = |t: &str| t.parse::<DateTime<Utc>>().unwrap();
        let mut work = Work::default();
        assert!(!work.is_back(at("2026-12-20T12:00:00Z")));
        work.seen(at("2026-12-20T12:00:00Z"));
        assert!(!work.is_back(at("2026-12-20T12:29:00Z")) && work.is_back(at("2026-12-20T12:31:00Z")));
        assert!(work.first_of(Trade::Miner) && !work.first_of(Trade::Miner));
        work.session.kills = 4;
        work.new_session();
        assert!(work.session == Session::default() && work.first_of(Trade::Miner) && work.number == 1);
    }
}
