//! `docs/cuppy/LORE.md`, what Cuppy knows of the galaxy, for its owner to read: every subject with
//! its facts, their sources and its lines, made from [`super::lore`] as [`super::lines_doc`] makes
//! LINES.md. The test fails while the document is not what the table says; write it anew with
//! `EDCAS_CUPPY_LINES=write cargo test -p edcas-client --lib the_list_of_lore`.

use super::knows::Level;
use super::lines_doc::{letter, only};
use super::lore::{self, Fact, Key, Kin, Sort, Source, Subject};
use super::Mood;

/// The parts of the table, each with what a reader should know of it.
const PARTS: [(&[Subject], &str, &str); 8] = [
    (lore::KIN, "Cuppy at Guardian sites", "Cuppy is a piece of a Guardian machine. At their ruins and structures it goes quiet, says no small talk and thinks; near a Sentinel it is uneasy. \
        These lines are its own feelings: they claim nothing about the Guardians, so they have no source. At a site they are for whoever is no expert there; \
        an expert hears facts instead (\"The Guardians\", below). Each is said once, ever, and goes before other lines; there are at least 20 minutes between two, and the second of a kind comes in another session."),
    (lore::PLACES, "Places with a story", "Systems and stations: the game's history, and what players did."),
    (lore::SKY, "The real sky", "Stars that people on Earth know, and what is known of them."),
    (lore::SHIPS, "Ships and engineers", "Said after buying a ship, and at an engineer's workshop."),
    (lore::GUARDIANS, "The Guardians", "At their sites and with their codex entries."),
    (lore::THARGOIDS, "The Thargoids", "At their sites, at a non-human signal and with their codex entries."),
    (lore::CODEX, "Stars, planets and geology", "With the codex entry the game writes for them."),
    (lore::LIFE, "Life", "With the first sample of a plant and its codex entry. The numbers are EDCAS's own, from the finds players shared."),
];

/// When a subject speaks, by its keys.
fn when(s: &Subject) -> String {
    let mut out: Vec<&str> = Vec::new();
    for key in s.keys {
        let words = match key {
            Key::System(_) if s.great => "arriving in the system (a landmark: the first visit goes before other lines)",
            Key::System(_) if s.keys.iter().filter(|k| matches!(k, Key::System(_))).count() > 1 => "arriving in one of its systems",
            Key::System(_) => "arriving in the system",
            Key::Station(_) => "docking there",
            Key::Site(_) => "coming near the site",
            Key::Codex(_) => "a codex entry of it",
            Key::Genus(_) => "sampling it",
            Key::Signal(_) => "dropping in at it",
            Key::Ship(_) => "buying one",
            Key::Engineer(_) => "having something engineered there",
            Key::Kin(Kin::Sentinel) => "a Sentinel attacking",
            Key::Kin(Kin::Wreck) => "picking up the parts of a Sentinel",
            Key::Kin(Kin::Relic) => "taking a relic aboard",
            Key::Kin(Kin::Part) => "buying a Guardian module",
            Key::Kin(Kin::Leaving) => "leaving the site",
        };
        if !out.contains(&words) {
            out.push(words);
        }
    }
    out.join("; ")
}

fn sources(f: &Fact) -> String {
    f.sources().map(source).collect::<Vec<_>>().join("; ")
}

fn source(s: Source) -> String {
    match s {
        Source::Wikipedia(title) => format!("Wikipedia, [{title}](<https://en.wikipedia.org/wiki/{}>)", title.replace(' ', "_")),
        Source::GalNet(title, date) => format!("GalNet, \"{title}\", {date}"),
        Source::Catalog(n, name) => format!("Galactic Exploration Catalog, [{name}](https://edastro.com/gec/view/{n})"),
        Source::Wiki(title) => format!("Elite Dangerous Wiki, [{title}](<https://elite-dangerous.fandom.com/wiki/{}>)", title.replace(' ', "_")),
        Source::Page(title, address) => format!("[{title}](<{address}>)"),
        Source::Edcas(what) => format!("EDCAS: {what}"),
        Source::Own => String::new(),
    }
}

fn sort(s: Sort) -> &'static str {
    match s {
        Sort::Lore => "the game's story",
        Sort::Players => "what players did or found",
        Sort::Science => "the real sky",
        Sort::Measured => "measured",
        Sort::Own => "a feeling",
        Sort::Hint => "a hint",
    }
}

/// To whom a fact is told, by how well they know its family; nothing where nobody is asked.
fn told_to(s: &Subject, f: &Fact) -> &'static str {
    match (s.family, f.levels) {
        (None, _) => "",
        (_, (Level::New, Level::New)) => "[New] ",
        (_, (Level::New, Level::Familiar)) => "[New, Familiar] ",
        (_, (Level::New, _)) => "[all levels] ",
        (_, (Level::Familiar, Level::Familiar)) => "[Familiar] ",
        (_, (Level::Familiar, _)) => "[Familiar, Expert] ",
        (_, (Level::Expert, _)) => "[Expert] ",
    }
}

fn document() -> String {
    let facts: usize = lore::subjects().map(|s| s.facts.len()).sum();
    let lines: usize = lore::subjects().flat_map(|s| s.facts).map(|f| f.lines.len()).sum();
    let mut out = format!(
        "# What Cuppy knows of the galaxy\n\n\
        {} subjects, {facts} facts, {lines} lines. **Not agreed yet:** this is the list for the owner to read.\n\n\
        How to answer: by number and letter. \"2a out\", \"14b: shorter\", \"all of 20 fine\", \"3: that isn't true\".\n\n\
        - **Bold with a letter** is what Cuppy says. Under it, small: the fact it is made from, and where that was read.\n\
        - Each fact is told once, ever. A subject with three facts has something new on three visits and is silent after.\n\
        - **[New]**, **[Familiar]**, **[Expert]**: to whom a fact is told, at the Guardians, the Thargoids and life. New: hardly met it, and hears hints. \
          Familiar: met it a few times, and hears plain facts. Expert: knows it well, and hears what is less known, but no longer the basics. The limits stand in `DEEPER.md`.\n\
        - *(only to the Empire's side)*: said in place of the first line of that fact, to whom it fits.\n\
        - At most every third line is one of these, and only when nothing else waits; the first visit to a landmark and Cuppy's own feelings don't wait for that. Never during a jump, a fight, a docking or in a menu.\n\
        - The switch \"The Galaxy\" on Cuppy's page of the settings silences them. What was told stands in Cuppy's memory; Forget deletes it.\n\
        - A fact without a source that was read is not in here (the first part states none). Cuppy speaks of where you are and never says where else to go.\n\
        - Wikipedia's article on the game has mistakes, so whatever was read there has a second source.\n\
        - The voice is the one of `LINES.md`.\n\n\
        Made from `crates/client/src/cuppy/lore.rs` and `lore_doc.rs`; do not edit this file by hand. After a change there:\n\
        `EDCAS_CUPPY_LINES=write cargo test -p edcas-client --lib the_list_of_lore`\n",
        lore::subjects().count()
    );
    let mut n = 0;
    for (part, title, intro) in PARTS {
        out += &format!("\n## {title}\n\n{intro}\n");
        for s in part {
            n += 1;
            out += &format!("\n### {n}. {}\n\n", s.name);
            // The feelings say it with each line.
            if !s.is_own() {
                out += &format!("When: {}.\n\n", when(s));
            }
            let mut i = 0;
            for f in s.facts {
                for v in f.lines {
                    let mood = match f.mood {
                        Mood::Happy => " (glad)",
                        Mood::Worried => " (uneasy)",
                        _ => "",
                    };
                    out += &format!("- **{n}{}** {}{}{}{mood}\n", letter(i), told_to(s, f), only(v), v.text);
                    i += 1;
                }
                out += &match f.sort {
                    Sort::Own | Sort::Hint => format!("  <br><sub>{}</sub>\n", f.says),
                    _ => format!("  <br><sub>{} ({}; {}, read {})</sub>\n", f.says, sort(f.sort), sources(f), f.read),
                };
            }
        }
    }
    out
}

#[test]
fn the_list_of_lore_is_what_cuppy_knows() {
    assert_eq!(PARTS.iter().map(|(p, _, _)| p.len()).sum::<usize>(), lore::subjects().count(), "a part of the table is missing here");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/cuppy");
    if !dir.is_dir() {
        return; // The public source has no docs folder.
    }
    let file = dir.join("LORE.md");
    if std::env::var("EDCAS_CUPPY_LINES").is_ok_and(|v| v == "write") {
        std::fs::write(&file, document()).unwrap();
    }
    let on_disk = std::fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n");
    assert!(on_disk == document(), "docs/cuppy/LORE.md is stale: EDCAS_CUPPY_LINES=write cargo test -p edcas-client --lib the_list_of_lore");
}
