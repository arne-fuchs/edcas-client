//! What of a journal entry may leave the player's computer for edcas.de.
//!
//! The desktop client sends journal entries to the EDCAS API, and the server keeps
//! them as the source the public data is derived from. Nothing EDCAS derives needs
//! the player's identity or other players' names and words, so both sides run the
//! same [`scrub`] on every entry: the client before it uploads, the server before it
//! stores (whatever client version sent it).
//!
//! - **Dropped entirely** ([`DROPPED`]): chat, friends lists, wing and multicrew
//!   events (they name other players), PvP kills, and the `Commander` event (only the
//!   commander name and FID).
//! - **Fields removed** ([`blank`]): the commander name and FID in `LoadGame` and the
//!   new/cleared-commander events; names of other players in interdictions, deaths,
//!   targeting, bounties and crimes. NPC names are removed with them where one field
//!   holds both: nothing uses them either.
//!
//! The EDDN uploader (`crates/client/src/eddn.rs`) works the other way round: an
//! allow-list of the few event types EDDN accepts, then per-event removals. Its list
//! cannot be shared here, because EDCAS derives data from many more event types
//! than EDDN accepts.

use serde_json::{Map, Value};

/// Event types never uploaded or stored: other players' names or words, or only the
/// player's identity.
pub const DROPPED: &[&str] = &[
    // Chat, with sender/recipient names and free text (includes private messages).
    "ReceiveText",
    "SendText",
    // Friends list: other players' names and online status.
    "Friends",
    // Wings: other players' names.
    "WingAdd",
    "WingInvite",
    "WingJoin",
    "WingLeave",
    // Multicrew: the captain's or crew's commander names.
    "CrewMemberJoins",
    "CrewMemberQuits",
    "CrewMemberRoleChange",
    "CrewLaunchFighter",
    "JoinACrew",
    "QuitACrew",
    "KickCrewMember",
    "EndCrewSession",
    // Player-versus-player kill: the victim's commander name.
    "PVPKill",
    // Only the player's commander name and Frontier ID.
    "Commander",
];

/// Fields removed from the top level of the named events.
const BLANKED: &[(&str, &[&str])] = &[
    // The player's own identity.
    ("LoadGame", &["Commander", "FID"]),
    ("NewCommander", &["Name", "FID"]),
    ("ClearSavedGame", &["Name", "FID"]),
    // Who killed the player (a commander's name when it was a player).
    ("Died", &["KillerName", "KillerName_Localised"]),
    // The other ship's pilot (a commander's name when it is a player).
    ("ShipTargeted", &["PilotName", "PilotName_Localised"]),
    ("Bounty", &["PilotName", "PilotName_Localised"]),
    // The victim of a crime (a commander's name when it was a player).
    ("CommitCrime", &["Victim", "Victim_Localised"]),
];

/// Fields removed from the named events only when the other side is a player
/// (`"IsPlayer": true`); NPC interdictors stay, they are game data.
const BLANKED_IF_PLAYER: &[(&str, &[&str])] = &[
    ("Interdicted", &["Interdictor", "Interdictor_Localised"]),
    ("EscapeInterdiction", &["Interdictor", "Interdictor_Localised"]),
    ("Interdiction", &["Interdicted", "Interdicted_Localised"]),
];

/// Whether an entry of this type is dropped before upload and storage.
pub fn is_dropped(event: &str) -> bool {
    DROPPED.contains(&event)
}

/// Removes personal fields from `msg` (an entry of type `event`) in place.
pub fn blank(event: &str, msg: &mut Map<String, Value>) {
    for (name, keys) in BLANKED {
        if *name == event {
            for k in *keys {
                msg.remove(*k);
            }
        }
    }
    for (name, keys) in BLANKED_IF_PLAYER {
        if *name == event && msg.get("IsPlayer").and_then(Value::as_bool) == Some(true) {
            for k in *keys {
                msg.remove(*k);
            }
        }
    }
    // `Died` with several attackers ("Killers": [{"Name":..,"Ship":..,"Rank":..}]).
    if event == "Died" {
        if let Some(Value::Array(killers)) = msg.get_mut("Killers") {
            for k in killers.iter_mut().filter_map(Value::as_object_mut) {
                k.remove("Name");
                k.remove("Name_Localised");
            }
        }
    }
}

/// Makes a journal entry fit to leave the player's computer: `false` means drop it,
/// `true` means send/store `entry` as it now is (personal fields removed). Entries
/// without an `event` field (companion files) pass unchanged.
pub fn scrub(entry: &mut Value) -> bool {
    let Some(map) = entry.as_object_mut() else { return true };
    let Some(event) = map.get("event").and_then(Value::as_str).map(str::to_owned) else {
        return true;
    };
    if is_dropped(&event) {
        return false;
    }
    blank(&event, map);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrubbed(line: &str) -> Option<Value> {
        let mut v: Value = serde_json::from_str(line).unwrap();
        scrub(&mut v).then_some(v)
    }

    // Real-shaped lines (Frontier journal manual, names invented).
    const DROPPED_LINES: &[&str] = &[
        r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"ReceiveText", "From":"Cmdr Someone", "Message":"meet at Jameson?", "Channel":"player" }"#,
        r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"ReceiveText", "From":"$npc_name_decorate:#name=Ana;", "Message":"$Pirate_OnStartScanCargo07;", "Channel":"npc" }"#,
        r#"{ "timestamp":"2026-12-07T10:00:01Z", "event":"SendText", "To":"Someone", "Message":"on my way", "Sent":true }"#,
        r#"{ "timestamp":"2026-12-07T10:00:02Z", "event":"Friends", "Status":"Online", "Name":"Someone" }"#,
        r#"{ "timestamp":"2026-12-07T10:00:03Z", "event":"WingJoin", "Others":[ "Someone", "Other" ] }"#,
        r#"{ "timestamp":"2026-12-07T10:00:04Z", "event":"WingAdd", "Name":"Someone" }"#,
        r#"{ "timestamp":"2026-12-07T10:00:05Z", "event":"WingInvite", "Name":"Someone" }"#,
        r#"{ "timestamp":"2026-12-07T10:00:06Z", "event":"WingLeave" }"#,
        r#"{ "timestamp":"2026-12-07T10:00:07Z", "event":"CrewMemberJoins", "Crew":"Someone", "Telepresence":true }"#,
        r#"{ "timestamp":"2026-12-07T10:00:08Z", "event":"CrewMemberQuits", "Crew":"Someone", "Telepresence":true }"#,
        r#"{ "timestamp":"2026-12-07T10:00:09Z", "event":"CrewMemberRoleChange", "Crew":"Someone", "Role":"Gunner" }"#,
        r#"{ "timestamp":"2026-12-07T10:00:10Z", "event":"CrewLaunchFighter", "Crew":"Someone", "Telepresence":true }"#,
        r#"{ "timestamp":"2026-12-07T10:00:11Z", "event":"JoinACrew", "Captain":"Someone", "Telepresence":true }"#,
        r#"{ "timestamp":"2026-12-07T10:00:12Z", "event":"QuitACrew", "Captain":"Someone", "Telepresence":true }"#,
        r#"{ "timestamp":"2026-12-07T10:00:13Z", "event":"KickCrewMember", "Crew":"Someone", "OnCrime":false }"#,
        r#"{ "timestamp":"2026-12-07T10:00:14Z", "event":"EndCrewSession", "OnCrime":false, "Telepresence":true }"#,
        r#"{ "timestamp":"2026-12-07T10:00:15Z", "event":"PVPKill", "Victim":"Someone", "CombatRank":3 }"#,
        r#"{ "timestamp":"2026-12-07T10:00:16Z", "event":"Commander", "FID":"F1234567", "Name":"Me" }"#,
    ];

    #[test]
    fn every_dropped_event_is_dropped() {
        for line in DROPPED_LINES {
            assert_eq!(scrubbed(line), None, "should be dropped: {line}");
        }
        assert_eq!(DROPPED_LINES.len(), DROPPED.len() + 1, "one test line per dropped type (two for ReceiveText)");
    }

    #[test]
    fn load_game_loses_name_and_fid_only() {
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"LoadGame", "FID":"F1234567", "Commander":"Me", "Horizons":true, "Odyssey":true, "Ship":"Python", "ShipID":3, "GameMode":"Open", "Credits":123, "Loan":0, "language":"English/UK", "gameversion":"4.3.0.1", "build":"r1 " }"#).unwrap();
        assert!(v.get("Commander").is_none() && v.get("FID").is_none());
        assert_eq!(v["Ship"], "Python");
        assert_eq!(v["gameversion"], "4.3.0.1");
        assert_eq!(v["Odyssey"], true);
    }

    #[test]
    fn new_and_cleared_commanders_lose_name_and_fid() {
        for line in [
            r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"NewCommander", "FID":"F1234567", "Name":"Me", "Package":"ImperialBountyHunter" }"#,
            r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"ClearSavedGame", "FID":"F1234567", "Name":"Me" }"#,
        ] {
            let v = scrubbed(line).unwrap();
            assert!(v.get("Name").is_none() && v.get("FID").is_none(), "{line}");
        }
    }

    #[test]
    fn deaths_lose_killer_names() {
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"Died", "KillerName":"Cmdr Someone", "KillerShip":"anaconda", "KillerRank":"Elite" }"#).unwrap();
        assert!(v.get("KillerName").is_none());
        assert_eq!(v["KillerShip"], "anaconda");
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"Died", "Killers":[ { "Name":"Cmdr A", "Ship":"fdl", "Rank":"Elite" }, { "Name":"Cmdr B", "Ship":"vulture", "Rank":"Dangerous" } ] }"#).unwrap();
        for k in v["Killers"].as_array().unwrap() {
            assert!(k.get("Name").is_none());
            assert!(k.get("Ship").is_some());
        }
    }

    #[test]
    fn targets_bounties_and_crimes_lose_names() {
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"ShipTargeted", "TargetLocked":true, "Ship":"python", "ScanStage":3, "PilotName":"$cmdr_decorate:#name=Someone;", "PilotName_Localised":"CMDR Someone", "PilotRank":"Elite", "ShieldHealth":100.0, "HullHealth":100.0, "LegalStatus":"Clean" }"#).unwrap();
        assert!(v.get("PilotName").is_none() && v.get("PilotName_Localised").is_none());
        assert_eq!(v["LegalStatus"], "Clean");
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"Bounty", "Target":"python", "PilotName":"$npc_name_decorate:#name=Ana;", "VictimFaction":"Pirates", "TotalReward":1000 }"#).unwrap();
        assert!(v.get("PilotName").is_none());
        assert_eq!(v["TotalReward"], 1000);
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"CommitCrime", "CrimeType":"murder", "Faction":"Pirates", "Victim":"Someone", "Bounty":5000 }"#).unwrap();
        assert!(v.get("Victim").is_none());
        assert_eq!(v["CrimeType"], "murder");
    }

    #[test]
    fn interdictions_lose_player_names_but_keep_npcs() {
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"Interdicted", "Submitted":false, "Interdictor":"Someone", "IsPlayer":true, "CombatRank":5 }"#).unwrap();
        assert!(v.get("Interdictor").is_none());
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"EscapeInterdiction", "Interdictor":"Someone", "IsPlayer":true }"#).unwrap();
        assert!(v.get("Interdictor").is_none());
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"Interdiction", "Success":true, "Interdicted":"Someone", "IsPlayer":true, "CombatRank":3 }"#).unwrap();
        assert!(v.get("Interdicted").is_none());
        let v = scrubbed(r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"Interdicted", "Submitted":true, "Interdictor":"Ana Pirate", "IsPlayer":false, "Faction":"Pirates" }"#).unwrap();
        assert_eq!(v["Interdictor"], "Ana Pirate");
    }

    #[test]
    fn normal_events_pass_untouched() {
        for line in [
            r#"{ "timestamp":"2022-06-28T15:16:44Z", "event":"FSDJump", "StarSystem":"Baminyi", "SystemAddress":7269097612681, "StarPos":[91.90625,-110.34375,-75.125], "Factions":[ { "Name":"Baminyi Defence Force", "Influence":0.109533, "MyReputation":0.0 } ] }"#,
            r#"{ "timestamp":"2022-07-07T22:11:38Z", "event":"ScanOrganic", "ScanType":"Log", "Genus":"$Codex_Ent_Brancae_Name;", "Species":"$Codex_Ent_Seed_Name;", "SystemAddress":2879909340529, "Body":37 }"#,
            r#"{ "timestamp":"2022-08-13T12:55:49Z", "event":"CarrierStats", "CarrierID":3704402432, "Callsign":"Q2K-BHB", "Name":"FUXBAU" }"#,
            r#"{ "timestamp":"2026-12-07T10:00:00Z", "event":"Fileheader", "part":1, "language":"English/UK", "Odyssey":true, "gameversion":"4.3.0.1", "build":"r1 " }"#,
            r#"{ "timestamp":"2026-12-07T10:00:00Z", "MarketID":128666762, "StationName":"Jameson Memorial", "Items":[] }"#,
        ] {
            let before: Value = serde_json::from_str(line).unwrap();
            assert_eq!(scrubbed(line), Some(before), "{line}");
        }
    }
}
