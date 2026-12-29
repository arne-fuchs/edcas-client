//! Whether Cuppy is on the screen, as the game tells it. Only the shader that draws Cuppy knows whether the cockpit's
//! HUD is in the picture: Elite's `Status.json` reads the same in the cockpit and in the camera suite, and says
//! nothing of a HUD switched off, of Elite's own menu or of a pilot looking over the shoulder. So `edcas_cuppy.hlsl`
//! marks a pixel, EDCAS's 3DMigoto writes it into [`SEEN_FILE`] a few times a second (`params-file.patch`,
//! ReportTexture.cpp), and this reads it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// In the game folder: four numbers, the first 255 while Cuppy is in the picture, all 0 while it isn't.
pub const SEEN_FILE: &str = "ShaderFixes/edcas_cuppy_seen.txt";

/// The DLL writes a pixel that isn't zero again every second: an older "yes" is of a game that crashed or stands still.
const HOLDS: Duration = Duration::from_secs(4);

/// Whether the game in `dir` drew Cuppy just now; `None`: it hasn't told since it started. Only for a game whose DLL
/// can tell it ([`crate::shader_mods::tells_sight`]): with another one the file is a leftover.
pub fn look(dir: &Path, now: SystemTime) -> Option<bool> {
    let path: PathBuf = dir.join(SEEN_FILE);
    let text = std::fs::read_to_string(&path).ok()?;
    let seen = text.split_whitespace().next()?.parse::<u8>().ok()? > 0;
    // (A clock set back while the game runs makes the file one of the future: that is no old one.)
    let old = || std::fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > HOLDS));
    Some(seen && !old())
}

/// A frame or two without the HUD (a panel painted anew) isn't Cuppy gone: a no comes this late.
pub const BLINK: Duration = Duration::from_secs(1);

/// When the game last said yes.
#[derive(Default)]
pub struct Sight(Option<Instant>);

impl Sight {
    /// What to make of the game's `word`. A no counts only from a game that has said yes: where the pixel never
    /// arrives, for whatever reason, Cuppy goes by `Status.json` instead of being silent for good.
    pub fn judge(&mut self, word: Option<bool>, now: Instant) -> Option<bool> {
        if word? {
            self.0 = Some(now);
        }
        self.0.map(|yes| now.duration_since(yes) < BLINK)
    }
}

#[cfg(test)]
mod tests {
    use super::super::memory::tests::Scratch;
    use super::*;

    #[test]
    fn the_games_word_counts_while_it_is_fresh() {
        let scratch = Scratch::new("sight");
        let dir = scratch.0.parent().unwrap().to_path_buf();
        let now = SystemTime::now();
        assert_eq!(look(&dir, now), None, "the game hasn't said anything");
        std::fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
        let says = |text: &str| std::fs::write(dir.join(SEEN_FILE), text).unwrap();
        says("255 255 255 255\n");
        assert_eq!(look(&dir, SystemTime::now()), Some(true));
        assert_eq!(look(&dir, SystemTime::now() + Duration::from_secs(10)), Some(false), "it crashed with Cuppy on the screen");
        says("0 0 0 0\n");
        assert_eq!(look(&dir, SystemTime::now() + Duration::from_secs(10)), Some(false), "said once and still true");
        says("");
        assert_eq!(look(&dir, SystemTime::now()), None);
    }

    #[test]
    fn a_no_counts_only_from_a_game_that_has_said_yes() {
        let (mut sight, start) = (Sight::default(), Instant::now());
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert_eq!(sight.judge(Some(false), at(0)), None);
        assert_eq!(sight.judge(Some(false), at(60_000)), None, "the pixel never arrives");
        assert_eq!(sight.judge(Some(true), at(61_000)), Some(true));
        assert_eq!(sight.judge(Some(false), at(61_250)), Some(true), "a blink");
        assert_eq!(sight.judge(Some(false), at(62_000)), Some(false));
        assert_eq!(sight.judge(None, at(63_000)), None);
        assert_eq!(sight.judge(Some(true), at(64_000)), Some(true));
    }
}
