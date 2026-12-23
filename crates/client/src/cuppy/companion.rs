//! Cuppy at work: the [`Brain`], the [`Chronicle`]'s journal scan and the [`BubbleWriter`]
//! together, owned by the values file's writer ([`crate::ground_tint`]) and run on its thread,
//! so Cuppy lives on while EDCAS's window isn't drawn. The [`Keeper`] counts along. While Cuppy
//! is off none of it exists: no journal is read, nothing is painted, nothing is written.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use chrono::Utc;
use tracing::info;

use super::brain::{bubble_time, Brain, Flight};
use super::chronicle::Chronicle;
use super::memory::{self, Keeper};
use super::sight::{self, Sight};
use super::{BubbleWriter, CuppyLook};
use crate::journal_follow::JournalFollower;
use crate::settings::game_graphics::CuppySettings;

/// After a bubble has closed its line's number stays this much longer.
const AFTER_BUBBLE: Duration = Duration::from_secs(4);

/// How often the settings hear what Cuppy knows.
const READOUT_EVERY: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Companion {
    mind: Option<Mind>,
    /// Outlives a switching off: a line's number must differ from the last one the game saw.
    bubble: BubbleWriter,
    /// The line in the values file, and until when. It goes back to 0 after its bubble, else a
    /// game started an hour later would find a new number and type an old line.
    said: Option<(u8, Instant)>,
    /// Whether the DLL of a game folder can show the bubble, when that was looked at, and whether it tells if Cuppy
    /// is on the screen.
    ready: Option<(PathBuf, Instant, bool)>,
    tells_sight: bool,
    sight: Sight,
}

struct Mind {
    brain: Brain,
    chronicle: JournalFollower<Chronicle>,
    /// The memory of the time together, saved when this goes.
    keeper: Option<Keeper>,
    /// When the settings were last told what Cuppy knows.
    told_settings: Option<Instant>,
}

impl Companion {
    /// Cuppy switched off, or nowhere to draw it.
    pub fn rest(&mut self) {
        if self.mind.take().is_some() {
            super::set_readout(None);
        }
        self.said = None;
    }

    /// Whether EDCAS's DLL with live textures is in `dir`; looked at again after 5 s, as it
    /// reads the DLL (megabytes) and this runs four times a second.
    pub fn can_show(&mut self, dir: &Path, now: Instant) -> bool {
        match &self.ready {
            Some((d, at, ready)) if d == dir && now.duration_since(*at) < Duration::from_secs(5) => *ready,
            _ => {
                let ready = crate::shader_mods::live_textures(dir);
                self.tells_sight = crate::shader_mods::tells_sight(dir);
                self.ready = Some((dir.to_path_buf(), now, ready));
                ready
            }
        }
    }

    /// Lets Cuppy look at `flight` and puts its mood and what it says into `look`. A line's
    /// picture is written to the game folder `dir` here, before the caller writes its number.
    pub fn step(&mut self, now: Instant, dir: &Path, journals: &Path, wishes: CuppySettings, flight: &Flight, look: &mut CuppyLook) {
        if self.mind.as_ref().is_none_or(|m| m.chronicle.dir != journals) {
            // The old one's memory is saved before the new one reads it.
            self.mind = None;
            let seed = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs() as usize);
            let keeper = memory::file().map(|path| Keeper::open(path, Utc::now()));
            let mut brain = Brain::new(seed);
            brain.remember(keeper.as_ref().map_or(&[], Keeper::said));
            self.mind = Some(Mind { brain, chronicle: JournalFollower::start(journals.to_path_buf()), keeper, told_settings: None });
        }
        let Some(mind) = &mut self.mind else { return };
        let flight = &Flight { drawn: self.sight.judge(self.tells_sight.then(|| sight::look(dir, SystemTime::now())).flatten(), now), ..flight.clone() };
        let past = mind.chronicle.snapshot();
        if let Some(keeper) = &mut mind.keeper {
            let (date, flying) = (Utc::now(), flight.live && mind.brain.alive(now));
            keeper.step(now, date, past.counts(), flying);
            if let Some(mark) = keeper.due(date).filter(|_| flying) {
                if mind.brain.offer(now, &mark) {
                    keeper.told(&mark, date);
                }
            }
        }
        if mind.told_settings.is_none_or(|t| now.duration_since(t) >= READOUT_EVERY) {
            mind.told_settings = Some(now);
            super::set_readout(Some(past.readout(Utc::now(), mind.keeper.as_ref().map_or(&BTreeSet::new(), Keeper::lore))));
        }
        let thought = mind.brain.step(now, wishes, flight, &past, &past.who(Utc::now(), &wishes), mind.keeper.as_ref().map_or(&BTreeSet::new(), Keeper::lore));
        if let Some(line) = thought.line {
            if let Some(serial) = self.bubble.say(dir, &line) {
                // Not the text: it tells where the commander was and what they did, and the log goes into the diagnostics.
                info!("Cuppy says {} ({:?}, {:?})", mind.brain.variant().map_or("", |v| v.name), thought.mood, mind.brain.topic());
                self.said = Some((serial, now + bubble_time(&line, wishes.reading) + AFTER_BUBBLE));
                if let Some((keeper, variant)) = mind.keeper.as_mut().zip(mind.brain.variant()) {
                    keeper.heard(variant.name);
                }
                if let Some((keeper, fact)) = mind.keeper.as_mut().zip(mind.brain.fact()) {
                    keeper.told_of(fact.id(), Utc::now());
                }
            }
        }
        self.said = self.said.filter(|(_, until)| *until > now && !mind.brain.was_cut_short());
        look.mood = thought.mood;
        look.strength = thought.strength;
        look.said = self.said.map_or(0, |(serial, _)| serial);
    }
}

#[cfg(test)]
mod tests {
    use super::super::chronicle::tests::ev;
    use super::super::memory::tests::Scratch;
    use super::*;

    /// Steps until `done`, at most ten seconds.
    fn until(c: &mut Companion, dir: &Path, flight: &mut Flight, what: &str, done: impl Fn(&Companion) -> bool) -> Vec<String> {
        let wishes = CuppySettings { enabled: true, ..CuppySettings::default() };
        let mut moods = Vec::new();
        let end = Instant::now() + Duration::from_secs(10);
        while !done(c) {
            assert!(Instant::now() < end, "{what}");
            let mut look = CuppyLook::NONE;
            flight.seq += 1;
            c.step(Instant::now(), dir, &dir.join("journals"), wishes, flight, &mut look);
            if look.said > 0 {
                moods.push(format!("{:?}", look.mood));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        moods
    }

    #[test]
    fn it_counts_only_while_cuppy_is_on_and_writes_nothing_while_it_is_off() {
        let scratch = Scratch::new("companion");
        let dir = scratch.0.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(dir.join("journals")).unwrap();
        std::fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
        let journal = dir.join("journals/Journal.2026-12-20T120000.01.log");
        let jumps = |n: usize| ev(0, "FSDJump", r#""StarPos":[1.0,2.0,3.0], "JumpDist":10.0"#).repeat(n);
        let write = |text: &str| {
            use std::io::Write;
            std::fs::OpenOptions::new().create(true).append(true).open(&journal).unwrap().write_all(text.as_bytes()).unwrap();
        };
        write(&(ev(0, "Commander", r#""Name":"Test""#) + &jumps(50)));
        let mut flight = Flight { live: true, commander: "Test".into(), ..Flight::default() };
        let mut c = Companion::default();
        let loaded = |c: &Companion| c.mind.as_ref().is_some_and(|m| m.chronicle.snapshot().loaded);
        let live = |n: u64| move |c: &Companion| c.mind.as_ref().is_some_and(|m| m.chronicle.snapshot().counts().jumps == n);

        // Off: not even a file.
        c.rest();
        assert_eq!(scratch.read(), None);

        until(&mut c, &dir, &mut flight, "the old journals", loaded);
        write(&jumps(9));
        until(&mut c, &dir, &mut flight, "9 jumps", live(9));
        until(&mut c, &dir, &mut flight, "one more look", |_| true);
        let mut look = CuppyLook::NONE;
        c.step(Instant::now(), &dir, &dir.join("journals"), CuppySettings::default(), &flight, &mut look);
        assert_eq!(look.said, 0);
        c.rest();
        let first = scratch.read().unwrap();
        assert_eq!(first.counts.jumps, 9, "not the 50 from before");

        // Jumps with Cuppy off don't count, and the file stays as it was.
        write(&jumps(500));
        let before = std::fs::read(&scratch.0).unwrap();
        c.rest();
        assert_eq!(std::fs::read(&scratch.0).unwrap(), before);

        until(&mut c, &dir, &mut flight, "the journals again", loaded);
        write(&jumps(1));
        until(&mut c, &dir, &mut flight, "the line at 10 jumps", |c| c.said.is_some());
        c.rest();
        let second = scratch.read().unwrap();
        assert_eq!((second.since, second.counts.jumps), (first.since, 10));
    }
}
