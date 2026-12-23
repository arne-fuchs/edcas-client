//! Who Cuppy is talking to: a small record the brain gets beside the ship's state, and the
//! conditions a line may carry ([`Cond`]), so that the same moment is said differently to a
//! trader, to the Empire's side or on a rival Power's ground (`docs/cuppy/DEEPER.md`).
//!
//! **Unknown stays unknown.** Where the trade isn't clear or nobody is pledged, a field is
//! `None` (or [`Ground::Open`]) and no condition on it holds: Cuppy then speaks as it does to
//! everybody. A wrong guess is worse than none.

use serde::{Deserialize, Serialize};

use super::knows::{Family, Knows, Level};

/// What a commander does for a living. Working for a Power is none: merits come from all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trade {
    Explorer,
    Exobiologist,
    Trader,
    Miner,
    Fighter,
    XenoHunter,
    /// On foot.
    Mercenary,
}

impl Trade {
    pub const ALL: [Trade; 7] = [Trade::Explorer, Trade::Exobiologist, Trade::Trader, Trade::Miner, Trade::Fighter, Trade::XenoHunter, Trade::Mercenary];

    /// What somebody of this trade does. Cuppy speaks of that, not of what somebody is.
    pub fn doing(self) -> &'static str {
        match self {
            Trade::Explorer => "exploring",
            Trade::Exobiologist => "exobiology",
            Trade::Trader => "trading",
            Trade::Miner => "mining",
            Trade::Fighter => "fighting",
            Trade::XenoHunter => "hunting Thargoids",
            Trade::Mercenary => "work on foot",
        }
    }
}

/// What somebody does often lately, by a fixed limit each ([`super::play::Play::habits`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Habit {
    /// Heat, a broken hull, lost ships.
    Bold,
    Careful,
    Outlaw,
    ByTheBook,
    /// Most jumps go to systems never visited before.
    Wanderer,
    /// Nearly none do.
    Local,
    InAWing,
    /// Delivers to construction sites.
    Builder,
    CarrierOwner,
    /// Is at the engineers' a lot.
    Tinkerer,
}

impl Habit {
    pub const ALL: [Habit; 10] = [Habit::Bold, Habit::Careful, Habit::Outlaw, Habit::ByTheBook, Habit::Wanderer, Habit::Local, Habit::InAWing, Habit::Builder, Habit::CarrierOwner, Habit::Tinkerer];
}

/// A set of them.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Habits(u16);

impl std::fmt::Debug for Habits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(Habit::ALL.into_iter().filter(|h| self.has(*h))).finish()
    }
}

impl Habits {
    pub fn add(&mut self, habit: Habit) {
        self.0 |= 1 << habit as u16;
    }

    pub fn without(self, habit: Habit) -> Habits {
        Habits(self.0 & !(1 << habit as u16))
    }

    pub fn has(self, habit: Habit) -> bool {
        self.0 >> habit as u16 & 1 == 1
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// The superpower whose side a pledged commander is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Empire,
    Federation,
    Alliance,
    /// A Power of its own, with no superpower behind it.
    Independent,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Empire => "Empire",
            Side::Federation => "Federation",
            Side::Alliance => "Alliance",
            Side::Independent => "independent",
        }
    }
}

/// Whose system this is, for a pledged commander.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ground {
    /// Their Power holds it.
    Home,
    /// Another Power holds it.
    Rival,
    /// Nobody holds it, or the commander isn't pledged.
    #[default]
    Open,
}

/// Who the commander is, as far as the journals tell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    /// Their trade lately, over the years, and in the last minutes of this session.
    pub lately: Option<Trade>,
    pub years: Option<Trade>,
    pub now: Option<Trade>,
    pub habits: Habits,
    /// How well they know the Guardians, life, their own Power ...
    pub knows: Knows,
    /// The Power they pledged to, as [`super::side::POWERS`] has it, and its side.
    pub power: Option<&'static str>,
    pub side: Option<Side>,
    /// Their rank with it.
    pub power_rank: u32,
    pub ground: Ground,
    /// The side of the Power that holds the system.
    pub holder: Option<Side>,
}

/// What must hold for a variant of a line to be said; of several all must.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    /// Their trade lately.
    Lately(Trade),
    /// Their trade over the years.
    Years(Trade),
    /// What they do right now.
    Now(Trade),
    Habit(Habit),
    Side(Side),
    /// The Power they pledged to.
    Power(&'static str),
    /// Their rank with it is this high: the first ones come within days.
    PowerRank(u32),
    /// They know a family of subjects at least so well.
    Knows(Family, Level),
    /// They have hardly met it.
    NewTo(Family),
    On(Ground),
    /// The Power that holds the system belongs to this superpower.
    HeldBy(Side),
}

impl Who {
    /// Whether all of `conditions` hold.
    pub fn fits(&self, conditions: &[Cond]) -> bool {
        conditions.iter().all(|c| match *c {
            Cond::Lately(t) => self.lately == Some(t),
            Cond::Years(t) => self.years == Some(t),
            Cond::Now(t) => self.now == Some(t),
            Cond::Habit(h) => self.habits.has(h),
            Cond::Side(s) => self.side == Some(s),
            Cond::Power(p) => self.power == Some(p),
            Cond::PowerRank(n) => self.power_rank >= n,
            Cond::Knows(f, l) => self.knows.of(f).is_some_and(|known| known >= l),
            Cond::NewTo(f) => self.knows.of(f) == Some(Level::New),
            Cond::On(g) => self.ground == g,
            Cond::HeldBy(s) => self.holder == Some(s),
        })
    }
}

#[cfg(test)]
impl Trade {
    /// As the list of lines names somebody of this trade.
    pub fn person(self) -> &'static str {
        match self {
            Trade::Explorer => "an explorer",
            Trade::Exobiologist => "an exobiologist",
            Trade::Trader => "a trader",
            Trade::Miner => "a miner",
            Trade::Fighter => "a fighter",
            Trade::XenoHunter => "a xeno hunter",
            Trade::Mercenary => "a mercenary",
        }
    }
}

#[cfg(test)]
impl Cond {
    /// The condition in words, for the owner's list: "to a trader", "on rival ground".
    pub fn in_words(self) -> String {
        match self {
            Cond::Lately(t) => format!("to {}", t.person()),
            Cond::Years(t) => format!("to {} over the years", t.person()),
            Cond::Now(t) => format!("to {} at work", t.person()),
            Cond::Habit(h) => match h {
                Habit::Bold => "to somebody who runs hot and gets shot",
                Habit::Careful => "to somebody whose ship stays cool and whole",
                Habit::Outlaw => "to somebody with crimes on most evenings",
                Habit::ByTheBook => "to somebody without a crime",
                Habit::Wanderer => "to somebody who mostly jumps to new systems",
                Habit::Local => "to somebody who stays where they know the way",
                Habit::InAWing => "to somebody often in a wing",
                Habit::Builder => "to somebody who delivers to construction sites",
                Habit::CarrierOwner => "to somebody whose carrier jumps",
                Habit::Tinkerer => "to somebody often at the engineers'",
            }
            .to_string(),
            Cond::Side(Side::Empire) => "to the Empire's side".to_string(),
            Cond::Side(Side::Federation) => "to the Federation's side".to_string(),
            Cond::Side(Side::Alliance) => "to the Alliance's side".to_string(),
            Cond::Side(Side::Independent) => "to an independent Power's side".to_string(),
            Cond::Power(p) => format!("to a pilot of {p}"),
            Cond::PowerRank(n) => format!("from rank {n} on"),
            Cond::Knows(Family::Power, _) => "pledged for four weeks or more".to_string(),
            Cond::Knows(f, Level::Expert) => format!("to an expert in {}", f.in_words()),
            Cond::Knows(f, _) => format!("to somebody who knows {}", f.in_words()),
            Cond::NewTo(f) => format!("to somebody new to {}", f.in_words()),
            Cond::HeldBy(Side::Independent) => "where an independent Power rules".to_string(),
            Cond::HeldBy(s) => format!("where a Power of the {} rules", s.name()),
            Cond::On(Ground::Home) => "on home ground".to_string(),
            Cond::On(Ground::Rival) => "on rival ground".to_string(),
            Cond::On(Ground::Open) => "where no Power rules".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_of_habits_holds_what_was_added() {
        let mut habits = Habits::default();
        assert!(habits.is_empty() && !habits.has(Habit::Bold));
        habits.add(Habit::Tinkerer);
        habits.add(Habit::Bold);
        assert!(habits.has(Habit::Bold) && habits.has(Habit::Tinkerer) && !habits.has(Habit::Careful));
        assert!(Who { habits, ..Who::default() }.fits(&[Cond::Habit(Habit::Bold)]));
    }

    #[test]
    fn who_knows_more_also_knows_the_lesser_and_is_new_to_nothing() {
        let mut knows = Knows::default();
        knows.set(Family::Guardians, Level::Expert);
        knows.set(Family::Mining, Level::New);
        let who = Who { knows, ..Who::default() };
        assert!(who.fits(&[Cond::Knows(Family::Guardians, Level::Familiar), Cond::Knows(Family::Guardians, Level::Expert), Cond::NewTo(Family::Mining)]));
        assert!(!who.fits(&[Cond::NewTo(Family::Guardians)]) && !who.fits(&[Cond::Knows(Family::Mining, Level::Familiar)]));
        assert!(!who.fits(&[Cond::Knows(Family::Thargoids, Level::New)]), "nobody said");
    }

    #[test]
    fn all_conditions_must_hold_and_the_unknown_fits_none() {
        let who = Who { lately: Some(Trade::Trader), side: Some(Side::Empire), ground: Ground::Rival, ..Who::default() };
        assert!(who.fits(&[]));
        assert!(who.fits(&[Cond::Lately(Trade::Trader), Cond::Side(Side::Empire), Cond::On(Ground::Rival)]));
        assert!(!who.fits(&[Cond::Lately(Trade::Trader), Cond::Side(Side::Federation)]));
        assert!(!who.fits(&[Cond::Now(Trade::Trader)]), "a trader who does something else now");
        for c in [Cond::Lately(Trade::Trader), Cond::Years(Trade::Trader), Cond::Now(Trade::Trader), Cond::Side(Side::Independent), Cond::On(Ground::Home), Cond::On(Ground::Rival), Cond::Power("Yuri Grom"), Cond::Knows(Family::Power, Level::New), Cond::NewTo(Family::Mining), Cond::HeldBy(Side::Empire)] {
            assert!(!Who::default().fits(&[c]), "{c:?} of somebody nobody knows");
        }
    }
}
