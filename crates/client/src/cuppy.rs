//! Cuppy, the flight companion (`docs/cuppy/README.md`): a small character the game's HUD
//! shader draws from formulas (`edcas_cuppy.hlsl`). This module sends it what it needs through
//! the values file: the switch, the mood, the strength of the feeling, the place and the size.
//!
//! - this file: what goes into the values file, and the bubble's picture;
//! - `cuppy/chronicle.rs`: what the commander did before, from every journal, and what just happened;
//! - `cuppy/brain.rs`: the rules: the mood, and whether a line is due;
//! - `cuppy/who.rs`: whom it talks to, and the conditions a line may carry;
//! - `cuppy/knows.rs`: how well they know the Guardians, the Thargoids, life, mining and their Power;
//! - `cuppy/play.rs`: how the commander plays, from the time their trades take;
//! - `cuppy/work.rs`: the finds and the finished work of every trade, and the session so far;
//! - `cuppy/workshop.rs`: what is done at an engineer's, and the engineers who work for the commander;
//! - `cuppy/side.rs`: the Power they pledged to, its superpower, and whose space a system is;
//! - `cuppy/lore.rs`: what it knows of the galaxy, each fact with its source and its line;
//! - `cuppy/special.rs`: which scanned planets are special, from a table measured on EDCAS's data;
//! - `cuppy/lines.rs`: the lines themselves, one table;
//! - `cuppy/memory.rs`: the time together and what it told of the galaxy, all that Cuppy keeps in a file;
//! - `cuppy/companion.rs`: all of it at work on the values file's thread.
//!
//! **The bubble.** The line's text is a picture this module paints with the info panel's
//! painter ([`paint_bubble`]) and writes beside the panel's ([`BUBBLE_FILE`], a live texture
//! of the DLL). It holds no colour: a pixel's alpha is how much of a letter covers it and its
//! red is that letter's number in the line, so the shader can type the line in letter by
//! letter by itself. The picture's last pixel holds what the shader needs to know of it: the
//! line's serial number, its letters, its width and height. The shader draws the bubble's
//! frame, and shows the text only while the picture's serial is the one `$cuppy_say` names,
//! so a picture that arrives after its number shows nothing wrong in between.

/// What Cuppy makes of the commander, in words for the settings ([`chronicle::Chronicle::readout`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readout {
    pub play: String,
    pub side: String,
    pub lore: String,
}

static READOUT: Mutex<Option<Readout>> = Mutex::new(None);

/// What Cuppy makes of the commander; `None` while it isn't at work.
pub fn readout() -> Option<Readout> {
    READOUT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn set_readout(readout: Option<Readout>) {
    *READOUT.lock().unwrap_or_else(PoisonError::into_inner) = readout;
}

pub mod brain;
pub mod chronicle;
pub mod companion;
pub mod knows;
pub mod lines;
#[cfg(test)]
mod lines_doc;
pub mod lore;
#[cfg(test)]
mod lore_doc;
pub mod memory;
pub mod play;
#[cfg(test)]
mod replay;
pub mod side;
pub mod sight;
pub mod special;
pub mod who;
pub mod work;
pub mod workshop;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use eframe::egui::{self, Color32, Pos2};
use tracing::warn;

use crate::info_panel::{self, Painter};
use crate::settings::game_graphics::{GameGraphicsSettings, CUPPY_SIZE_RANGE};
use crate::gui::theme;

/// The switch as the values file names it (a variable of `edcas.ini`: it must not fade).
pub const SWITCH: &str = "$\\ShaderFixes\\edcas.ini\\cuppy";
/// The mood's number as the values file names it.
pub const MOOD: &str = "$\\ShaderFixes\\edcas.ini\\cuppy_mood";

/// The serial number of the line Cuppy says, as the values file names it (0: nothing said).
pub const SAY: &str = "$\\ShaderFixes\\edcas.ini\\cuppy_say";
/// The bubble's picture in the game folder: raw RGBA8, [`BUBBLE_SIZE`], row by row from the top.
pub const BUBBLE_FILE: &str = "ShaderFixes/edcas_cuppy_bubble.rgba";
/// The bubble's picture in pixels, as `edcas.ini`'s `[ResourceEdcasCuppyBubble]` has it.
pub const BUBBLE_SIZE: [usize; 2] = [512, 128];
/// The text's widest line in pixels and its font's size (`docs/cuppy/preview.html`: 19 times
/// the font's size, 15 pixels at Cuppy's planned size).
const WRAP: f32 = 285.0;
const FONT: f32 = 15.0;
/// More rows do not fit the picture's height; a longer line ends in an ellipsis.
const MAX_ROWS: usize = 6;

/// How Cuppy feels: each mood is a row of numbers in the shader (the plates' shape, the eyes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    #[default]
    Idle,
    Happy,
    Alert,
    Thinking,
    Worried,
    Asleep,
}

impl Mood {
    /// The mood's number in `edcas_cuppy.hlsl`'s tables and `edcas.ini`'s ring speeds.
    pub fn number(self) -> u8 {
        match self {
            Mood::Idle => 0,
            Mood::Happy => 1,
            Mood::Alert => 2,
            Mood::Thinking => 3,
            Mood::Worried => 4,
            Mood::Asleep => 5,
        }
    }
}

/// Cuppy as the values file takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CuppyLook {
    pub shown: bool,
    pub mood: Mood,
    /// How strong the feeling is, 0 to 1: the height of the plates' waves and spikes.
    pub strength: f32,
    /// Across and down, 0 to 1 over the room Cuppy has in the picture.
    pub place: [f32; 2],
    /// 1 is a core of 25 pixels' radius at a picture height of 1080.
    pub size: f32,
    /// The serial number of the line it says ([`BubbleWriter::say`]); 0 while it said nothing.
    pub said: u8,
    /// The seconds the bubble stays longer per letter of its line, by the player's reading time
    /// ([`crate::settings::game_graphics::CuppyReading::per_letter`]).
    pub reading: f32,
    /// In the ship's HUD beside the scanner, where the game draws a compass (`y624`; edcas_cuppy_anchor.hlsl).
    pub in_hud: bool,
}

impl CuppyLook {
    pub const NONE: CuppyLook = CuppyLook { shown: false, mood: Mood::Idle, strength: 0.6, place: [0.3, 0.62], size: 1.0, said: 0, reading: 0.0, in_hud: true };

    /// By the settings: shown or not, idle, at the player's place and size. Its mood and what
    /// it says come from [`companion::Companion`].
    pub fn of(g: &GameGraphicsSettings) -> CuppyLook {
        let c = &g.cuppy;
        CuppyLook {
            shown: c.enabled,
            place: [c.x, c.y].map(|percent| f32::from(percent.min(100)) / 100.0),
            size: f32::from(c.size.clamp(*CUPPY_SIZE_RANGE.start(), *CUPPY_SIZE_RANGE.end())) / 100.0,
            reading: c.reading.per_letter(),
            in_hud: c.in_hud,
            ..CuppyLook::NONE
        }
    }

    /// The values file's lines: the switch always, the rest only while shown (they then stay
    /// as they were in the file).
    pub fn assignments(&self) -> Vec<(&'static str, String)> {
        let mut ours = vec![(SWITCH, u8::from(self.shown).to_string())];
        if self.shown {
            ours.push((MOOD, self.mood.number().to_string()));
            ours.push((SAY, self.said.to_string()));
            ours.extend([("x621", format!("{:.3}", self.place[0])), ("y621", format!("{:.3}", self.place[1]))]);
            ours.extend([("z621", format!("{:.2}", self.size)), ("w621", format!("{:.2}", self.strength.clamp(0.0, 1.0)))]);
            ours.push(("x624", format!("{:.4}", self.reading.max(0.0))));
            ours.push(("y624", u8::from(self.in_hud).to_string()));
        }
        ours
    }
}

/// The picture of a line for the bubble (see the module's text): [`BUBBLE_SIZE`] pixels of
/// RGBA8. Alpha is the letters' cover, red the letter's number in the line (its place among
/// the line's characters, spaces counted, 255 at most); the last pixel is (`serial`, the
/// number of characters, half the text's width, the text's height).
pub fn paint_bubble(painter: &mut Painter, text: &str, serial: u8) -> Vec<u8> {
    let [width, height] = BUBBLE_SIZE;
    let size = std::cell::Cell::new(egui::Vec2::ZERO);
    let canvas = painter.canvas(BUBBLE_SIZE, |ctx| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = WRAP;
        job.wrap.max_rows = MAX_ROWS;
        for (i, c) in text.chars().enumerate() {
            let number = Color32::from_rgb(i.min(255) as u8, 0, 0);
            job.append(c.encode_utf8(&mut [0; 4]), 0.0, egui::TextFormat { font_id: theme::body(FONT), color: number, ..Default::default() });
        }
        let draw = ctx.layer_painter(egui::LayerId::background());
        let galley = draw.layout_job(job);
        size.set(galley.size());
        draw.galley(Pos2::ZERO, galley, Color32::WHITE);
    });
    let mut pixels: Vec<u8> = canvas
        .iter()
        .flat_map(|&[number, _, _, cover]| {
            let letter = if cover > 0.0 { (number / cover * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 };
            [letter, 0, 0, (cover * 255.0).round().clamp(0.0, 255.0) as u8]
        })
        .collect();
    let size = size.get();
    let letters = text.chars().count().min(255) as u8;
    let last = (width * height - 1) * 4;
    pixels[last..].copy_from_slice(&[serial, letters, (size.x / 2.0).ceil().min(255.0) as u8, size.y.ceil().min(height as f32) as u8]);
    pixels
}

/// Keeps the bubble's picture file in step with what Cuppy says, and numbers the lines.
#[derive(Default)]
pub struct BubbleWriter {
    painter: Option<Painter>,
    /// The last line's serial number: 1 to 255, then 1 again (0 means nothing was said).
    serial: u8,
    /// The file and the line last written to it.
    written: Option<(PathBuf, String)>,
    failing: bool,
}

impl BubbleWriter {
    /// Writes the picture for `line` into the game folder `dir` and returns the line's serial
    /// number for [`CuppyLook::said`]; `None` when the file could not be written. The picture
    /// goes first and the number after it, so the game never types an older line again. The
    /// same line twice is a new line: Cuppy says it again.
    pub fn say(&mut self, dir: &Path, line: &str) -> Option<u8> {
        let serial = if self.serial == 255 { 1 } else { self.serial + 1 };
        let path = dir.join(BUBBLE_FILE);
        let pixels = paint_bubble(self.painter.get_or_insert_with(Painter::default), line, serial);
        match info_panel::write_atomically(&path, &pixels) {
            Ok(()) => {
                self.failing = false;
                self.serial = serial;
                self.written = Some((path, line.to_string()));
                Some(serial)
            }
            Err(e) => {
                if !self.failing {
                    warn!("Cuppy: can't write {}: {e}", path.display());
                }
                self.failing = true;
                None
            }
        }
    }

    /// The line last written, with its serial number.
    pub fn last(&self) -> Option<(u8, &str)> {
        self.written.as_ref().map(|(_, line)| (self.serial, line.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bubbles_picture_holds_the_letters_in_order_and_its_own_facts() {
        let line = "Fuel under a quarter, and that star will not feed us.";
        let pixels = paint_bubble(&mut Painter::default(), line, 7);
        let [width, height] = BUBBLE_SIZE;
        assert_eq!(pixels.len(), width * height * 4);
        let last = &pixels[pixels.len() - 4..];
        assert_eq!(last[0], 7, "the serial");
        assert_eq!(usize::from(last[1]), line.chars().count());
        let (text_w, text_h) = (usize::from(last[2]) * 2, usize::from(last[3]));
        assert!(text_w > 200 && text_w <= 286, "two rows of text, the widest near the wrap: {text_w}");
        assert!((30..=50).contains(&text_h), "two rows of text: {text_h}");
        // Every covered pixel lies within the text's size, and the letters' numbers grow down the picture.
        let pixel = |x: usize, y: usize| &pixels[(y * width + x) * 4..][..4];
        let mut covered = 0;
        let (mut first_row_most, mut second_row_least) = (0u8, 255u8);
        for y in 0..height {
            for x in 0..width {
                let p = pixel(x, y);
                if p[3] > 128 && (x, y) != (width - 1, height - 1) {
                    covered += 1;
                    assert!(x <= text_w + 1 && y <= text_h + 1, "a letter's pixel outside the text at {x}, {y}");
                    if y < text_h / 2 - 3 { first_row_most = first_row_most.max(p[0]) } else if y > text_h / 2 + 3 { second_row_least = second_row_least.min(p[0]) }
                }
            }
        }
        assert!(covered > 500, "the text is painted: {covered} pixels");
        assert!(first_row_most < second_row_least, "the first row's letters come before the second's: {first_row_most} / {second_row_least}");
        // Written where a test of the shader can take it (scripts/ed-shader/cuppy_run.py --bubble).
        if let Ok(out) = std::env::var("EDCAS_CUPPY_BUBBLE_OUT") {
            let text = std::env::var("EDCAS_CUPPY_BUBBLE_TEXT").unwrap_or_else(|_| line.to_string());
            std::fs::write(out, paint_bubble(&mut Painter::default(), &text, 1)).unwrap();
        }
    }

    #[test]
    fn a_line_too_long_for_the_picture_is_cut() {
        let line = "word ".repeat(120);
        let pixels = paint_bubble(&mut Painter::default(), &line, 1);
        let last = &pixels[pixels.len() - 4..];
        assert_eq!(last[1], 255, "no more letters than a byte counts");
        assert!(usize::from(last[3]) <= BUBBLE_SIZE[1], "the text stays within the picture");
    }

    #[test]
    fn each_line_gets_the_next_number_and_its_picture() {
        let dir = std::env::temp_dir().join(format!("edcas-cuppy-bubble-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ShaderFixes")).unwrap();
        let mut writer = BubbleWriter::default();
        assert_eq!(writer.say(&dir, "One."), Some(1));
        assert_eq!(writer.say(&dir, "One."), Some(2), "the same line again is said again");
        let file = std::fs::read(dir.join(BUBBLE_FILE)).unwrap();
        assert_eq!(file.len(), BUBBLE_SIZE[0] * BUBBLE_SIZE[1] * 4);
        assert_eq!(file[file.len() - 4], 2, "the picture carries its line's number");
        assert_eq!(writer.last(), Some((2, "One.")));
        writer.serial = 255;
        assert_eq!(writer.say(&dir, "Round."), Some(1), "after 255 comes 1: 0 means nothing said");
        assert_eq!(BubbleWriter::default().say(&dir.join("missing"), "x"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn off_writes_the_switch_alone() {
        assert_eq!(CuppyLook::NONE.assignments(), [(SWITCH, "0".to_string())]);
        assert!(!CuppyLook::of(&GameGraphicsSettings::default()).shown, "Cuppy is off unless the player asks");
    }

    #[test]
    fn shown_writes_mood_place_size_and_strength() {
        let look = CuppyLook { shown: true, mood: Mood::Alert, strength: 1.4, place: [0.25, 0.5], size: 1.5, said: 3, reading: 2.0 / 15.0, in_hud: false };
        let lines = look.assignments();
        assert_eq!(lines[0], (SWITCH, "1".to_string()));
        assert_eq!(lines[1], (MOOD, "2".to_string()));
        assert_eq!(lines[2], (SAY, "3".to_string()));
        assert_eq!(lines[3..], [("x621", "0.250".to_string()), ("y621", "0.500".to_string()), ("z621", "1.50".to_string()), ("w621", "1.00".to_string()), ("x624", "0.1333".to_string()), ("y624", "0".to_string())]);
    }

    #[test]
    fn the_moods_numbers_are_the_shaders() {
        // edcas_cuppy.hlsl's tables and edcas.ini's ring speeds are in this order.
        let all = [Mood::Idle, Mood::Happy, Mood::Alert, Mood::Thinking, Mood::Worried, Mood::Asleep];
        assert_eq!(all.map(Mood::number), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn the_settings_place_and_size_are_bounded() {
        let mut g = GameGraphicsSettings::default();
        g.cuppy.enabled = true;
        g.cuppy.x = 250;
        g.cuppy.size = 10;
        let look = CuppyLook::of(&g);
        assert!(look.shown);
        assert_eq!(look.place[0], 1.0);
        assert_eq!(look.size, 0.5);
    }
}
