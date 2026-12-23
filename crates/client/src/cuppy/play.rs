//! How the commander plays, from the journals (`docs/cuppy/DEEPER.md`, "How you play"): which of
//! the seven trades their time goes to, over the years, lately and right now, and a few habits.
//!
//! **Time, not events.** One sale and one scan are not the same amount of playing, so the time in
//! the game is cut into slices of five minutes ([`SLICE`]) and a slice belongs to the trade whose
//! events it holds ([`trade_of`]); one that holds two (6 in 100 do) is halved. A slice with only
//! jumps is travel: it counts as played, for no trade.
//!
//! - Over the years every slice weighs the same. Where the game's own count of hours
//!   (`Statistics`) is higher than the journals', its ranks fill the gap ([`Play::years`]).
//! - Lately an older slice weighs less: half after [`HALF_LIFE`] slices *played*. Weeks without
//!   playing change nothing.
//! - Right now is the last twenty minutes of this session ([`Play::now`]).
//!
//! A trade is theirs from [`YOURS`] of the counted time on and until it falls under [`NOT_YOURS`],
//! and under [`LEAST`] slices none is. **Shares, not a label**: Cuppy speaks of what somebody
//! does, never of what they are, and never of when, how long or how often they play. All of it is
//! rebuilt from the journals at each start; nothing is saved.

use edcas_common::names::commodity_key;
use serde_json::Value;

use super::who::{Habit, Habits, Trade};

/// A slice of time, in seconds.
const SLICE: i64 = 300;
/// The slices of an hour, for the numbers below.
const HOUR: f32 = 3600.0 / SLICE as f32;
/// Lately: a slice weighs half after so many slices played.
const HALF_LIFE: f32 = 15.0 * HOUR;
/// A trade is theirs from this share of the counted time on ...
const YOURS: f32 = 0.45;
/// ... and until it is under this one.
const NOT_YOURS: f32 = 0.35;
/// Under so many counted slices nothing is said to be theirs.
const LEAST: f32 = 3.0 * HOUR;
/// Another trade is named from this share on.
const SECOND: f32 = 0.20;
/// "Right now" is this slice and so many before it.
const NOW: i64 = 3;
/// A habit is told of only after so many slices played.
const HABIT_LEAST: f32 = 10.0 * HOUR;

/// The counted time by trade, in [`Trade::ALL`]'s order.
pub type Slices = [f32; Trade::ALL.len()];

/// What a habit is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Heat,
    LowHull,
    Rebuy,
    /// A crime that is no accident.
    Crime,
    BlackMarket,
    Wing,
    Colony,
    CarrierJump,
    Craft,
}

const DIDS: usize = Did::Craft as usize + 1;

/// One slice of time and what it held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Slice {
    /// Its number since 1970.
    at: i64,
    /// Its trades, a bit for each.
    trades: u8,
    dids: u16,
}

/// One commander's picture. Small: it is copied with each new snapshot of the chronicle.
#[derive(Clone, Debug, Default)]
pub struct Play {
    /// The slice being filled, and the ones before it, newest last.
    slices: [Slice; NOW as usize + 1],
    years: Slices,
    lately: Slices,
    /// The slices played, all alike and with the older ones weighing less.
    played: f32,
    played_lately: f32,
    /// How many slices held each [`Did`], the older ones weighing less.
    dids: [f32; DIDS],
    /// The jumps lately, and how many of them went to a system never visited before.
    jumps: f32,
    new_systems: f32,
    /// The trade that is theirs, with the memory that keeps it from flipping.
    mine_lately: Option<Trade>,
    mine_years: Option<Trade>,
    /// The game's own count of the hours played, and its ranks by trade.
    game_hours: f32,
    ranks: Slices,
    in_wing: bool,
}

fn share(slices: &Slices, trade: Trade) -> f32 {
    let all: f32 = slices.iter().sum();
    if all > 0.0 { slices[trade as usize] / all } else { 0.0 }
}

/// Which trade is theirs, given the one that was.
fn mine(slices: &Slices, before: Option<Trade>) -> Option<Trade> {
    if slices.iter().sum::<f32>() <= 0.0 {
        return None;
    }
    let most = Trade::ALL.into_iter().max_by(|a, b| slices[*a as usize].total_cmp(&slices[*b as usize]))?;
    if share(slices, most) >= YOURS { Some(most) } else { before.filter(|t| share(slices, *t) >= NOT_YOURS) }
}

impl Play {
    /// Something happened at `time` (seconds since 1970): what trade it tells of, if any.
    pub fn at(&mut self, time: i64, trade: Option<Trade>) {
        self.turn_to(time.div_euclid(SLICE));
        if let Some(trade) = trade {
            self.slices[NOW as usize].trades |= 1 << trade as u8;
        }
        if self.in_wing {
            self.did(Did::Wing);
        }
    }

    /// In the slice of the last [`Self::at`].
    pub fn did(&mut self, what: Did) {
        self.slices[NOW as usize].dids |= 1 << what as u16;
    }

    pub fn jumped(&mut self, to_a_new_system: bool) {
        self.jumps += 1.0;
        self.new_systems += f32::from(u8::from(to_a_new_system));
    }

    pub fn wing(&mut self, joined: bool) {
        self.in_wing = joined;
        if joined {
            self.did(Did::Wing);
        }
    }

    /// A new session: "right now" is this one's.
    pub fn new_session(&mut self) {
        self.in_wing = false;
        self.close();
        self.slices = Default::default();
    }

    /// The game's `Statistics`: its own count of the time played.
    pub fn statistics(&mut self, v: &Value) {
        if let Some(seconds) = v["Exploration"]["Time_Played"].as_f64() {
            self.game_hours = (seconds / 3600.0) as f32;
        }
        self.judge();
    }

    /// The game's `Rank`. Each step up takes much longer than the last, so its square stands for
    /// the time it took.
    pub fn rank(&mut self, v: &Value) {
        for (field, trade) in [("Combat", Trade::Fighter), ("Trade", Trade::Trader), ("Explore", Trade::Explorer), ("Soldier", Trade::Mercenary), ("Exobiologist", Trade::Exobiologist)] {
            let rank = v[field].as_f64().unwrap_or(0.0) as f32;
            self.ranks[trade as usize] = rank * rank;
        }
        self.judge();
    }

    fn turn_to(&mut self, slice: i64) {
        let filled = self.slices[NOW as usize].at;
        if slice == filled {
            return;
        }
        self.close();
        self.slices.rotate_left(1);
        self.slices[NOW as usize] = Slice { at: slice, ..Slice::default() };
    }

    /// Counts the slice that was being filled.
    fn close(&mut self) {
        let s = self.slices[NOW as usize];
        if s.at == 0 {
            return;
        }
        let older = 0.5f32.powf(1.0 / HALF_LIFE);
        for weight in self.lately.iter_mut().chain(&mut self.dids).chain([&mut self.played_lately, &mut self.jumps, &mut self.new_systems]) {
            *weight *= older;
        }
        self.played += 1.0;
        self.played_lately += 1.0;
        for did in 0..DIDS {
            self.dids[did] += f32::from(s.dids >> did & 1);
        }
        let part = 1.0 / s.trades.count_ones().max(1) as f32;
        for trade in Trade::ALL.into_iter().filter(|t| s.trades >> *t as u8 & 1 == 1) {
            self.years[trade as usize] += part;
            self.lately[trade as usize] += part;
        }
        self.judge();
    }

    /// Which trade is theirs now, given the one that was.
    fn judge(&mut self) {
        let enough = self.years.iter().sum::<f32>() >= LEAST;
        self.mine_lately = mine(&self.lately, self.mine_lately).filter(|_| enough);
        let years = self.years();
        self.mine_years = mine(&years, self.mine_years).filter(|_| years.iter().sum::<f32>() >= LEAST);
    }

    /// The counted time over the years. What the game counts beyond the journals is shared out by
    /// its ranks, at the journals' own rate of counted to played time.
    pub fn years(&self) -> Slices {
        let mut all = self.years;
        let ranks: f32 = self.ranks.iter().sum();
        let missing = self.game_hours * HOUR - self.played;
        if missing > 0.0 && ranks > 0.0 {
            // Half the time, where the journals can't say how much of it goes into a trade.
            let counted = if self.played >= LEAST { self.years.iter().sum::<f32>() / self.played } else { 0.5 };
            for (slices, rank) in all.iter_mut().zip(self.ranks) {
                *slices += missing * counted * rank / ranks;
            }
        }
        all
    }

    pub fn lately(&self) -> Slices {
        self.lately
    }

    /// The trade that is theirs lately, and over the years; `None`: not clear.
    pub fn mine(&self) -> (Option<Trade>, Option<Trade>) {
        (self.mine_lately, self.mine_years)
    }

    /// The trade of the last twenty minutes before `time`, this session's.
    pub fn now(&self, time: i64) -> Option<Trade> {
        let mut recent: Slices = Default::default();
        let since = time.div_euclid(SLICE) - NOW;
        for s in self.slices.iter().filter(|s| s.at >= since && s.trades != 0) {
            for trade in Trade::ALL.into_iter().filter(|t| s.trades >> *t as u8 & 1 == 1) {
                recent[trade as usize] += 1.0 / s.trades.count_ones() as f32;
            }
        }
        // Of two alike the newer one.
        let newest = self.slices.iter().rev().find(|s| s.trades != 0).map_or(0, |s| s.trades);
        Trade::ALL.into_iter().filter(|t| recent[*t as usize] > 0.0).max_by(|a, b| {
            let key = |t: &Trade| recent[*t as usize] + 0.1 * f32::from(newest >> *t as u8 & 1);
            key(a).total_cmp(&key(b))
        })
    }

    /// Whether they are at something they hardly do lately, while something else is clearly
    /// theirs. One kill is enough to say so; exploring and trading need a few slices of the last
    /// twenty minutes, as a scan and a sale happen on the way.
    pub fn is_new_ground(&self, trade: Trade) -> bool {
        let slices = self.slices.iter().filter(|s| s.trades >> trade as u8 & 1 == 1).count();
        let enough = match trade {
            Trade::Explorer => 3,
            Trade::Trader => 2,
            _ => 1,
        };
        slices >= enough && self.mine_lately.is_some_and(|mine| mine != trade) && share(&self.lately, trade) < NEW_GROUND
    }

    /// In how many of ten hours' slices something happened lately.
    fn rate(&self, what: Did) -> f32 {
        if self.played_lately > 0.0 { self.dids[what as usize] / self.played_lately * 10.0 * HOUR } else { 0.0 }
    }

    /// What the habits are made from: danger, crimes, the share of jumps to new systems, and the
    /// slices in a wing, with a colony delivery, a carrier jump, an engineer's work.
    pub fn rates(&self) -> [f32; 7] {
        use Did::*;
        let new = if self.jumps >= 20.0 { self.new_systems / self.jumps } else { f32::NAN };
        let danger = self.rate(Heat) + 3.0 * self.rate(LowHull) + 5.0 * self.rate(Rebuy);
        [danger, self.rate(Crime) + self.rate(BlackMarket), new, self.rate(Wing), self.rate(Colony), self.rate(CarrierJump), self.rate(Craft)]
    }

    /// The habits lately. The limits are set so that each holds in a tenth to a fifth of one
    /// veteran's 1,532 hours; only a carrier that jumps at all says whose it is.
    pub fn habits(&self) -> Habits {
        let mut habits = Habits::default();
        if self.played < HABIT_LEAST {
            return habits;
        }
        let [danger, crimes, new, wing, colony, carrier, craft] = self.rates();
        for (habit, has) in [
            (Habit::Bold, danger >= 30.0),
            (Habit::Careful, danger < 7.0),
            (Habit::Outlaw, crimes >= 15.0),
            (Habit::ByTheBook, crimes < 0.2),
            (Habit::Wanderer, new >= 0.75),
            (Habit::Local, new <= 0.2),
            (Habit::InAWing, wing >= 30.0),
            (Habit::Builder, colony >= 5.0),
            (Habit::CarrierOwner, carrier >= 2.0),
            (Habit::Tinkerer, craft >= 3.0),
        ] {
            if has {
                habits.add(habit);
            }
        }
        habits
    }

    #[cfg(test)]
    pub fn played(&self) -> f32 {
        self.played
    }

    /// The shares, for the replay: lately, over the years, right now.
    #[cfg(test)]
    pub fn report(&self) -> String {
        let shares = |s: &Slices| {
            let mut by_share = Trade::ALL.map(|t| (t, 100.0 * share(s, t)));
            by_share.sort_by(|a, b| b.1.total_cmp(&a.1));
            by_share.iter().filter(|(_, p)| *p >= 1.0).map(|(t, p)| format!("{t:?} {p:.0} %")).collect::<Vec<_>>().join(", ")
        };
        format!("lately {} ({:?}); over the years {} ({:?}), {:?}", shares(&self.lately), self.mine_lately, shares(&self.years()), self.mine_years, self.habits())
    }

    /// What Cuppy makes of it, for the settings: "Lately: mostly fighting, some trading. Over the
    /// years: a mix, exploring the most."
    pub fn in_words(&self) -> String {
        let years = self.years();
        if years.iter().sum::<f32>() < LEAST {
            return "Too little in your journals yet to tell what you do most".to_string();
        }
        let lately = if self.years.iter().sum::<f32>() < LEAST { "too little to tell yet".to_string() } else { in_words(&self.lately, self.mine_lately) };
        format!("Lately: {lately}. Over the years: {}", in_words(&years, self.mine_years))
    }
}

/// Under this share of the time lately a trade is new ground.
const NEW_GROUND: f32 = 0.05;

fn in_words(slices: &Slices, mine: Option<Trade>) -> String {
    let mut by_share: Vec<Trade> = Trade::ALL.into_iter().filter(|t| share(slices, *t) >= SECOND && Some(*t) != mine).collect();
    by_share.sort_by(|a, b| slices[*b as usize].total_cmp(&slices[*a as usize]));
    let names: Vec<&str> = by_share.iter().map(|t| t.doing()).collect();
    match (mine, names.as_slice()) {
        (Some(mine), []) => format!("mostly {}", mine.doing()),
        (Some(mine), some) => format!("mostly {}, some {}", mine.doing(), some.join(" and ")),
        (None, []) => "a bit of everything".to_string(),
        (None, [one]) => format!("a mix, {one} the most"),
        (None, [some @ .., last]) => format!("a mix of {} and {last}", some.join(", ")),
    }
}

/// What the trade of an event depends on besides itself.
#[derive(Clone, Debug, Default)]
pub struct Around {
    /// The system is inhabited.
    pub populated: bool,
    pub on_foot: bool,
    /// What was mined this session, by its [`commodity_key`].
    pub mined: Vec<String>,
}

/// The Thargoids, as the journal names them as a victim or a target.
pub fn is_thargoid(faction: &str) -> bool {
    faction.to_lowercase().contains("thargoid")
}

/// Whether a mapped body is a planet's ring ("X 3 A Ring"): the surface scanner maps those too.
pub fn is_ring(body_name: &str) -> bool {
    body_name.ends_with(" Ring")
}

/// Which trade an event tells of; `None` for travel and everything that tells of none.
pub fn trade_of(v: &Value, around: &Around) -> Option<Trade> {
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    let in_space = |trade: Trade| Some(if around.on_foot { Trade::Mercenary } else { trade });
    match text("event") {
        // Everybody honks on the way through the bubble; where nobody lives it is exploring.
        "FSSDiscoveryScan" => (!around.populated).then_some(Trade::Explorer),
        "Scan" => (v["WasDiscovered"].as_bool() == Some(false) && !around.populated && text("ScanType") != "NavBeaconDetail" && (v["PlanetClass"].is_string() || v["StarType"].is_string())).then_some(Trade::Explorer),
        "FSSAllBodiesFound" | "MultiSellExplorationData" | "SellExplorationData" => Some(Trade::Explorer),
        // A miner probes the rings, an explorer the planets.
        "SAAScanComplete" => Some(if is_ring(text("BodyName")) { Trade::Miner } else { Trade::Explorer }),
        "ScanOrganic" | "SellOrganicData" => Some(Trade::Exobiologist),
        "MarketSell" if around.mined.contains(&commodity_key(text("Type"))) => Some(Trade::Miner),
        "CarrierTradeOrder" if v["CancelTrade"].as_bool() == Some(true) => None,
        "MarketBuy" | "MarketSell" | "CarrierTradeOrder" | "ColonisationContribution" => Some(Trade::Trader),
        "ProspectedAsteroid" | "MiningRefined" | "AsteroidCracked" => Some(Trade::Miner),
        "FactionKillBond" if is_thargoid(text("VictimFaction")) => Some(Trade::XenoHunter),
        "Bounty" | "FactionKillBond" | "CapShipBond" => in_space(Trade::Fighter),
        "USSDrop" if text("USSType") == "$USS_Type_NonHuman;" => Some(Trade::XenoHunter),
        "BookDropship" | "DropshipDeploy" | "CollectItems" => Some(Trade::Mercenary),
        "MissionCompleted" => trade_of_mission(text("Name"), text("TargetFaction")),
        _ => None,
    }
}

/// Which trade a mission is, by the journal's name for it ("Mission_Massacre_Conflict_name").
/// Donations (`Mission_AltruismCredits`) are none: they are a click at a desk.
pub fn trade_of_mission(name: &str, target: &str) -> Option<Trade> {
    let name = name.to_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if is(&["onfoot"]) {
        Some(Trade::Mercenary)
    } else if is(&["massacre", "assassinat"]) {
        Some(if is_thargoid(target) || is(&["thargoid"]) { Trade::XenoHunter } else { Trade::Fighter })
    } else if is(&["mining"]) {
        Some(Trade::Miner)
    } else if is(&["mission_delivery", "mission_collect", "mission_altruism_", "mission_rescue", "mission_smuggle"]) {
        Some(Trade::Trader)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So many five-minute slices of `trade` from slice `from` on; returns the next one.
    fn play(p: &mut Play, from: i64, slices: i64, trade: Option<Trade>) -> i64 {
        for s in from..from + slices {
            p.at(s * SLICE, None);
            p.at(s * SLICE + 60, trade);
            p.at(s * SLICE + 200, trade);
        }
        from + slices
    }

    fn hours(n: i64) -> i64 {
        n * 3600 / SLICE
    }

    #[test]
    fn time_counts_and_not_events() {
        let mut p = Play::default();
        // A hundred kills in one slice, and one sale in each of three.
        for second in 0..100 {
            p.at(1000 * SLICE + second, Some(Trade::Fighter));
        }
        play(&mut p, 1001, 3, Some(Trade::Trader));
        play(&mut p, 1004, 5, None);
        p.new_session();
        assert_eq!(p.years()[Trade::Fighter as usize], 1.0);
        assert_eq!(p.years()[Trade::Trader as usize], 3.0);
        assert_eq!(p.played, 9.0, "travel is played too");
        // One with two trades is halved.
        p.at(2000 * SLICE, Some(Trade::Miner));
        p.at(2000 * SLICE, Some(Trade::Fighter));
        p.new_session();
        assert_eq!((p.years()[Trade::Miner as usize], p.years()[Trade::Fighter as usize]), (0.5, 1.5));
    }

    #[test]
    fn a_trade_is_theirs_from_45_percent_until_under_35_and_not_before_three_hours() {
        let shares = |mine: f32| -> Slices {
            let mut s = Slices::default();
            (s[Trade::Miner as usize], s[Trade::Trader as usize], s[Trade::Fighter as usize]) = (mine, (100.0 - mine) / 2.0, (100.0 - mine) / 2.0);
            s
        };
        assert_eq!(super::mine(&shares(44.0), None), None);
        assert_eq!(super::mine(&shares(46.0), None), Some(Trade::Miner));
        assert_eq!(super::mine(&shares(36.0), Some(Trade::Miner)), Some(Trade::Miner), "it holds on");
        assert_eq!(super::mine(&shares(34.0), Some(Trade::Miner)), None);

        let mut p = Play::default();
        let next = play(&mut p, 1000, hours(3), Some(Trade::Miner));
        assert_eq!(p.mine(), (None, None), "the last slice is still being filled");
        play(&mut p, next, 2, Some(Trade::Miner));
        assert_eq!(p.mine(), (Some(Trade::Miner), Some(Trade::Miner)));
    }

    #[test]
    fn lately_follows_the_play_and_a_break_changes_nothing() {
        let mut p = Play::default();
        let next = play(&mut p, 1000, hours(100), Some(Trade::Trader));
        // Half a year without playing.
        let next = play(&mut p, next + hours(4000), 2, Some(Trade::Trader));
        assert_eq!(p.mine().0, Some(Trade::Trader));
        let next = play(&mut p, next, hours(10), Some(Trade::Explorer));
        assert_eq!(p.mine().0, Some(Trade::Trader), "ten hours are not enough");
        assert!(!p.is_new_ground(Trade::Explorer), "not that little");
        assert!(!p.is_new_ground(Trade::Miner), "nothing mined");
        p.at(next * SLICE, Some(Trade::Miner));
        assert!(p.is_new_ground(Trade::Miner));
        play(&mut p, next, hours(8), Some(Trade::Explorer));
        assert_eq!(p.mine(), (Some(Trade::Explorer), Some(Trade::Trader)));
        assert_eq!(p.in_words(), "Lately: mostly exploring, some trading. Over the years: mostly trading");
    }

    #[test]
    fn right_now_is_the_last_twenty_minutes_of_this_session() {
        let mut p = Play::default();
        let next = play(&mut p, 1000, 6, Some(Trade::Trader));
        let now = |p: &Play, slice: i64| p.now(slice * SLICE + 100);
        assert_eq!(now(&p, next), Some(Trade::Trader));
        let next = play(&mut p, next, 2, Some(Trade::Fighter));
        assert_eq!(now(&p, next - 1), Some(Trade::Fighter), "of two alike the newer one");
        assert_eq!(now(&p, next + 1), Some(Trade::Fighter));
        assert_eq!(now(&p, next + 4), None, "half an hour of nothing");
        p.new_session();
        assert_eq!(now(&p, next), None, "another session");
    }

    #[test]
    fn the_games_own_count_and_ranks_fill_what_the_journals_miss() {
        let mut p = Play::default();
        play(&mut p, 1000, hours(10) + 1, Some(Trade::Miner));
        p.statistics(&serde_json::json!({ "Exploration": { "Time_Played": 200 * 3600 } }));
        p.rank(&serde_json::json!({ "Combat": 3, "Trade": 8, "Explore": 2, "Soldier": 0, "Exobiologist": 0, "Empire": 12 }));
        assert_eq!(p.mine(), (Some(Trade::Miner), Some(Trade::Trader)));
        // Nothing but the game's count: a second computer.
        let mut new = Play::default();
        new.statistics(&serde_json::json!({ "Exploration": { "Time_Played": 200 * 3600 } }));
        new.rank(&serde_json::json!({ "Combat": 8, "Trade": 1 }));
        assert_eq!(new.mine(), (None, Some(Trade::Fighter)));
        assert_eq!(new.in_words(), "Lately: too little to tell yet. Over the years: mostly fighting");
        assert!(Play::default().in_words().starts_with("Too little"));
    }

    #[test]
    fn the_picture_in_words() {
        let words = |parts: &[(Trade, f32)], mine: Option<Trade>| {
            let mut s = Slices::default();
            parts.iter().for_each(|(t, n)| s[*t as usize] = *n);
            super::in_words(&s, mine)
        };
        use Trade::*;
        assert_eq!(words(&[(Fighter, 60.0), (Miner, 25.0), (Trader, 15.0)], Some(Fighter)), "mostly fighting, some mining");
        assert_eq!(words(&[(Fighter, 40.0), (Miner, 38.0), (Trader, 22.0)], None), "a mix of fighting, mining and trading");
        assert_eq!(words(&[(Fighter, 28.0), (Miner, 18.0), (Trader, 18.0), (Explorer, 18.0), (Mercenary, 18.0)], None), "a mix, fighting the most");
        assert_eq!(words(&[(Fighter, 19.0), (Miner, 18.0), (Trader, 18.0), (Explorer, 18.0), (Mercenary, 18.0), (XenoHunter, 9.0)], None), "a bit of everything");
    }

    #[test]
    fn a_habit_needs_ten_hours_and_its_limit() {
        let mut p = Play::default();
        let hot = |p: &mut Play, from: i64, slices: i64| {
            for s in from..from + slices {
                p.at(s * SLICE, None);
                if s % 3 == 0 {
                    p.did(Did::Heat);
                    p.did(Did::Heat);
                }
            }
        };
        hot(&mut p, 0, hours(9));
        assert!(p.habits().is_empty());
        hot(&mut p, hours(9), hours(4));
        assert!(p.habits().has(Habit::Bold) && !p.habits().has(Habit::Careful) && p.habits().has(Habit::ByTheBook));
        assert!(!p.habits().has(Habit::Local) && !p.habits().has(Habit::Wanderer), "no jumps, so nobody knows");
        // A wing holds until it is left.
        let mut p = Play::default();
        p.at(SLICE, None);
        p.wing(true);
        play(&mut p, 2, hours(11), None);
        assert!(p.habits().has(Habit::InAWing));
    }

    #[test]
    fn events_tell_their_trade() {
        let space = Around::default();
        let trade = |event: &str, fields: serde_json::Value, around: &Around| {
            let mut v = fields;
            v["event"] = event.into();
            trade_of(&v, around)
        };
        let none = || serde_json::json!({});
        let (town, foot) = (Around { populated: true, ..Around::default() }, Around { on_foot: true, ..Around::default() });
        assert_eq!(trade("FSSDiscoveryScan", none(), &space), Some(Trade::Explorer));
        assert_eq!(trade("FSSDiscoveryScan", none(), &town), None, "everybody honks on the way through");
        assert_eq!(trade("SAAScanComplete", serde_json::json!({ "BodyName": "X 3 A Ring" }), &space), Some(Trade::Miner));
        assert_eq!(trade("SAAScanComplete", serde_json::json!({ "BodyName": "X 3" }), &space), Some(Trade::Explorer));
        assert_eq!(trade("Bounty", none(), &space), Some(Trade::Fighter));
        assert_eq!(trade("Bounty", none(), &foot), Some(Trade::Mercenary));
        assert_eq!(trade("FactionKillBond", serde_json::json!({ "VictimFaction": "$faction_Thargoid;" }), &space), Some(Trade::XenoHunter));
        assert_eq!(trade("FSDJump", none(), &space), None);
        // What was mined is the miner's sale, whatever wrapping its name has.
        let mined = Around { mined: vec![commodity_key("$platinum_name;")], ..Around::default() };
        assert_eq!(trade("MarketSell", serde_json::json!({ "Type": "platinum" }), &mined), Some(Trade::Miner));
        assert_eq!(trade("MarketSell", serde_json::json!({ "Type": "gold" }), &mined), Some(Trade::Trader));
        for (name, target, trade) in [
            ("Mission_AltruismCredits_name", "", None),
            ("Mission_Altruism_name", "", Some(Trade::Trader)),
            ("Mission_Massacre_Conflict_name", "", Some(Trade::Fighter)),
            ("Mission_MassacreThargoid_name", "", Some(Trade::XenoHunter)),
            ("Mission_OnFoot_Assassination_MB_name", "", Some(Trade::Mercenary)),
            ("Mission_Mining_name", "", Some(Trade::Miner)),
            ("Mission_Courier_name", "", None),
        ] {
            assert_eq!(trade_of_mission(name, target), trade, "{name}");
        }
    }
}
