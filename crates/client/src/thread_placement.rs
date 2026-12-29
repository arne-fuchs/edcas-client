//! The switch "Place The Game's Threads" (Settings, Game Graphics; off unless the player turns it on).
//!
//! The work is done by EDCAS's 3DMigoto DLL inside the game (`scripts/ed-shader/3dmigoto/params-file.patch`,
//! `HackerDXGI.cpp`, `EdcasPlace`): on a processor with two or more third-level caches (a Ryzen with two halves,
//! such as a 5900X) the game's drawing thread and DXVK's worker are kept on the processors of one cache and every
//! other thread of the game on the rest, so the drawing thread shares its cache with one helper only. On a
//! processor with one such cache the DLL does nothing. The client only writes the switch into the values file
//! ([`crate::post_effects::PLACE_VARIABLE`]) and says here what this machine's processor has.
//!
//! Measured in the test game, 2026-12-29, Ryzen 5900X, settlement pad, 1920 x 1080
//! (`scripts/ed-shader/VULKAN-ROUTE-LOG.md`, `DXVK-ROUTE-LOG.md`): 115 frames a second in place of 104 on an
//! RX 6900 XT. Not tried on Windows, and the gain is gone while another program keeps several processors busy.

use std::collections::BTreeSet;

/// The settings group's header.
pub const GROUP: &str = "Processor";
/// What the settings call the switch.
pub const LABEL: &str = "Place The Game's Threads (beta)";
/// What to expect of it, under the switch.
pub const ABOUT: &str = "Keeps the game's drawing thread apart from its other threads. Helps only on processors with two or more \
     separate caches (Ryzen 5900X, 7950X and the like). Not tried on Windows yet.";

/// How many third-level caches the processors' cache lists name (`shared_cpu_list` of each processor's
/// `cache/index3`): processors that share one list share one cache.
fn caches(lists: impl IntoIterator<Item = String>) -> usize {
    lists.into_iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect::<BTreeSet<_>>().len()
}

/// This machine's third-level caches, as Linux lists them; `None` where it does not (Windows, or no such cache).
fn caches_here() -> Option<usize> {
    let cpus = std::fs::read_dir("/sys/devices/system/cpu").ok()?;
    let lists = cpus.filter_map(Result::ok).filter_map(|e| std::fs::read_to_string(e.path().join("cache/index3/shared_cpu_list")).ok());
    Some(caches(lists)).filter(|n| *n > 0)
}

/// The line under the switch for a number of caches.
fn status_for(caches: Option<usize>) -> String {
    match caches {
        Some(1) => "This processor has one cache: the switch does nothing here.".to_string(),
        Some(n) => format!("This processor has {n} separate caches: the switch can help here."),
        None => String::new(),
    }
}

/// The line under the switch: what this machine's processor has, empty where that is not known.
pub fn status() -> String {
    status_for(caches_here())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processors_that_share_a_list_share_a_cache() {
        let ryzen = (0..24).map(|c| if c % 12 < 6 { "0-5,12-17\n" } else { "6-11,18-23\n" }.to_string());
        assert_eq!(caches(ryzen), 2);
        assert_eq!(caches((0..8).map(|_| "0-7\n".to_string())), 1);
        assert_eq!(caches(Vec::new()), 0);
    }

    #[test]
    fn the_status_says_what_the_switch_can_do() {
        assert!(status_for(Some(1)).contains("does nothing"));
        assert!(status_for(Some(2)).contains("2 separate caches"));
        assert_eq!(status_for(None), "");
    }

    #[test]
    fn the_ini_copies_the_switch_where_the_dll_reads_it() {
        let ini = include_str!("../shader_mods/edcas.ini");
        assert!(ini.contains("\nglobal $place = 0\n"), "declared, off until the client writes it");
        assert!(ini.contains("\nx686 = 0\n") && ini.contains("\nx686 = $place\n"));
        assert_eq!(crate::post_effects::PLACE_VARIABLE, "$\\ShaderFixes\\edcas.ini\\place");
    }
}
