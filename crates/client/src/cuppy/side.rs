//! Whose side the commander is on: the Power they pledged to, the superpower behind it, and whose
//! space each system is (`docs/cuppy/DEEPER.md`, "Your side").
//!
//! **A voice, not a score.** Nothing here counts how loyal somebody is, and no line grades what they
//! do. Without a pledge there is no side, and a Power this table doesn't know gives none: ranks in a
//! navy and a good name with a superpower are no pledge.
//!
//! The game writes the pledge at each login (`Powerplay`, some seconds after the login itself), and
//! `PowerplayJoin`, `PowerplayLeave` and `PowerplayDefect` when it changes. Every jump tells who holds
//! the system, and how much was done this week to hold it and to take it.

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::who::{Ground, Side};

/// The Powers as the journal spells them, and the superpower each belongs to. Checked 2026-12-22: the
/// spelling with the `controlling_power` of EDCAS's own systems, the side with the "Factions" of
/// <https://en.wikipedia.org/wiki/Elite_Dangerous>.
pub const POWERS: [(&str, Side); 12] = [
    ("A. Lavigny-Duval", Side::Empire),
    ("Aisling Duval", Side::Empire),
    ("Denton Patreus", Side::Empire),
    ("Zemina Torval", Side::Empire),
    ("Felicia Winters", Side::Federation),
    ("Jerome Archer", Side::Federation),
    ("Edmund Mahon", Side::Alliance),
    ("Nakato Kaine", Side::Alliance),
    ("Li Yong-Rui", Side::Independent),
    ("Pranav Antal", Side::Independent),
    ("Yuri Grom", Side::Independent),
    ("Archon Delaine", Side::Independent),
];

/// A Power of the table by its name in the journal.
pub fn power(name: &str) -> Option<(&'static str, Side)> {
    POWERS.into_iter().find(|(known, _)| *known == name)
}

/// A system of the commander's Power is slipping when this week's work against it is so many points
/// ahead, and at least twice the work for it: 1 arrival in 15 on home ground. (Merely behind is 1 in 3.)
const SLIPS_BY: i64 = 5_000;
/// Pledged for a shorter time, a commander is a recruit.
const RECRUIT_DAYS: i64 = 28;

/// The Power the commander pledged to, as the journal names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pledge {
    pub power: String,
    pub since: DateTime<Utc>,
    /// Their rank with it, as of the last login or promotion.
    pub rank: u32,
}

/// The rank a `Powerplay` or `PowerplayRank` event tells.
pub fn rank_of(v: &Value) -> u32 {
    v["Rank"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

impl Pledge {
    /// Of a `Powerplay` event at `time`.
    pub fn of(v: &Value, time: DateTime<Utc>) -> Option<Pledge> {
        let pledged = chrono::Duration::try_seconds(v["TimePledged"].as_i64().unwrap_or(0)).unwrap_or_default();
        Some(Pledge { power: v["Power"].as_str()?.to_string(), since: time.checked_sub_signed(pledged)?, rank: rank_of(v) })
    }

    pub fn is_recruit(&self, now: DateTime<Utc>) -> bool {
        (now - self.since).num_days() < RECRUIT_DAYS
    }

    /// "Pledged to Aisling Duval (Empire) for 5 months".
    pub fn in_words(&self, now: DateTime<Utc>) -> String {
        let Some((_, side)) = power(&self.power) else {
            return format!("Pledged to {}, a Power EDCAS doesn't know yet: no side", self.power);
        };
        let days = (now - self.since).num_days().max(0);
        let (n, unit) = match days {
            0..=20 => (days, "day"),
            21..=62 => (days / 7, "week"),
            63..=729 => (days / 30, "month"),
            _ => (days / 365, "year"),
        };
        format!("Pledged to {} ({}) for {n} {unit}{}", self.power, side.name(), if n == 1 { "" } else { "s" })
    }
}

/// Whose a system is, of the event of the arrival.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Land {
    /// The Power that holds it.
    pub holder: Option<String>,
    pub stronghold: bool,
    /// This week far more was done against its holder than for them.
    pub slipping: bool,
}

impl Land {
    pub fn of(v: &Value) -> Land {
        let points = |k: &str| v[k].as_i64().unwrap_or(0);
        let (against, with) = (points("PowerplayStateUndermining"), points("PowerplayStateReinforcement"));
        Land {
            holder: v["ControllingPower"].as_str().filter(|p| !p.is_empty()).map(str::to_string),
            stronghold: v["PowerplayState"].as_str() == Some("Stronghold"),
            slipping: against - with >= SLIPS_BY && against >= 2 * with,
        }
    }

    /// What it is to somebody of this pledge.
    pub fn ground(&self, pledge: Option<&Pledge>) -> Ground {
        match (pledge, &self.holder) {
            (Some(p), Some(holder)) if p.power == *holder => Ground::Home,
            (Some(_), Some(_)) => Ground::Rival,
            _ => Ground::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(time: &str) -> DateTime<Utc> {
        time.parse().unwrap()
    }

    #[test]
    fn every_power_has_its_superpower_and_a_new_one_has_none() {
        let of = |side| POWERS.iter().filter(|(_, s)| *s == side).count();
        assert_eq!([Side::Empire, Side::Federation, Side::Alliance, Side::Independent].map(of), [4, 2, 2, 4]);
        assert_eq!(power("Aisling Duval"), Some(("Aisling Duval", Side::Empire)));
        assert_eq!(power("Somebody New"), None);
    }

    #[test]
    fn the_pledge_reads_as_in_the_settings() {
        let pledged = |power: &str, days: i64| Pledge::of(&json!({ "Power": power, "Rank": 3, "TimePledged": days * 86_400 }), at("2026-12-22T12:00:00Z")).unwrap();
        let now = at("2026-12-22T12:00:00Z");
        for (days, words) in [(1, "1 day"), (20, "20 days"), (28, "4 weeks"), (165, "5 months"), (740, "2 years"), (400, "13 months")] {
            assert_eq!(pledged("Aisling Duval", days).in_words(now), format!("Pledged to Aisling Duval (Empire) for {words}"));
        }
        assert!(pledged("Somebody New", 40).in_words(now).ends_with("no side"));
        assert!(pledged("Yuri Grom", 27).is_recruit(now) && !pledged("Yuri Grom", 28).is_recruit(now));
    }

    #[test]
    fn a_system_is_home_a_rivals_or_open() {
        let land = |holder: &str, state: &str, with: i64, against: i64| Land::of(&json!({ "ControllingPower": holder, "PowerplayState": state, "PowerplayStateReinforcement": with, "PowerplayStateUndermining": against }));
        let mine = Pledge { power: "Edmund Mahon".into(), since: at("2026-01-01T00:00:00Z"), rank: 1 };
        assert_eq!(land("Edmund Mahon", "Exploited", 0, 0).ground(Some(&mine)), Ground::Home);
        assert_eq!(land("Nakato Kaine", "Exploited", 0, 0).ground(Some(&mine)), Ground::Rival, "of the same superpower too");
        assert_eq!(land("Nakato Kaine", "Exploited", 0, 0).ground(None), Ground::Open, "nobody is a rival to somebody without a pledge");
        assert_eq!(Land::of(&json!({})).ground(Some(&mine)), Ground::Open);
        assert!(land("Edmund Mahon", "Stronghold", 0, 0).stronghold);
        for (with, against, slips) in [(1_000, 6_000, true), (1_000, 5_900, false), (9_000, 15_000, false), (0, 4_000, false)] {
            assert_eq!(land("Edmund Mahon", "Exploited", with, against).slipping, slips, "{against} against {with}");
        }
    }
}
