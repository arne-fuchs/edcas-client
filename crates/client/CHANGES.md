# What's new in EDCAS

The text of the client's "What's new" window. One section per release (a push), newest first,
headed by the client version that release ships and its date; under it one `- ` line per change.
Only what the public client does belongs here.

- A released section (one that `origin/main` has) never changes: a player who had that version
  would be shown it again.
- A commit with something a player notices adds its line to the one unreleased section on top
  (it starts that section if there is none). Before the push the section's heading is renamed to
  the client version being pushed. A commit with nothing a player notices adds nothing.
- How a line is written (agreed 2026-12-11, checked by the tests in `src/whats_new.rs`): what the
  player saw or gets comes first, then the cause if it helps; whole sentences in plain words; at
  most 8 lines of at most 220 characters; start a fix with `Fixed:` and a new thing with `New:`;
  no shader hashes, no measured figures of one machine, nothing too small to notice.
- Who helped with a change is named at the end of its line (`Thanks to CMDR Name, who ...!`), by the
  name they use in public, and in the release's announcement too (the owner, 2026-12-17).
- The owner agrees to the exact text before every push: `scripts/whats-new.sh agree` (the
  pre-push hook runs `scripts/whats-new.sh check`).

## 0.43.454 (2026-12-18)
- New: EDCAS's black holes are back since Elite 4.5 hid them, now with a turning disc, light bent round the hole and a stream of gas. Scan the hole and its stars; Elite then needs two starts until they show.
- New: three searches, with the Search buttons in a new order. Ships finds the nearest shipyards selling a ship, Services the nearest station with a service, Brokers what technology brokers sell and who sells it.
- New: your ship kit in the hologram of your ship on the dashboard. It needs one press of Update under Shader Mods in Settings, Game Graphics, with the game closed. The HUD settings there can switch it off.
- New: the in-game info panel says "Undiscovered system" where nobody has been before, and can show a life planet's value range instead of its distance. Choose both in Settings, Game Graphics, HUD.
- Fixed: a body scanned on an earlier visit had no clouds, haze or dust. EDCAS finds that scan in your older journals now, and the explorer says if it is missing. Thanks to CMDR Calibu, who found the cause!
- Fixed: ED-UP's FSR and anti-aliasing stopped near planets with EDCAS's clouds or wind-blown dust. EDCAS's help also names ED-UP's new settings file, edup.ini. Thanks to CMDR Rawnu, who tracked it down!
- Fixed: with Temporal Anti-Aliasing on, planets, turning stations and your ship's nose smeared in motion, and supercruise streaks were faint. The cockpit's edges are smoother while you turn, though not perfect yet.
- Fixed: on Windows, the restart after an update failed with "The request is not supported" when EDCAS was started by double click. The update to this build still needs one restart by hand.

## 0.43.383 (2026-12-11)
- Fixed: the hull bar of a targeted ship was half in the hull gauge's colour and half in the HUD's. It is one colour again, the HUD's.
- Fixed: the scanner was Elite's orange again since Elite 4.5.0.0, whatever colour was set. It takes the scanner's colour again. Elite may need two starts until it shows.

## 0.43.379 (2026-12-11)
- Anti-aliasing (beta) is sharper: a station that turns in front of you no longer smears, and fine detail stays crisp. It needs a little more GPU time than before.
- Fixed: the fuel text in the cockpit was partly red and partly white since Elite 4.5.0.0. The fuel gauge's colour is back on the fuel bars.
- New: this window. It opens once after each update and lists what changed since your version. Settings > Update has a "What's new" button to read it again.
