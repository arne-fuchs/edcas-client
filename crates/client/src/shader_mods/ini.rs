//! Edits of 3DMigoto's `d3dx.ini` in the game folder: set, read and comment out keys, unbind
//! plain keys, and add or remove EDCAS's include of `ShaderFixes\edcas.ini`.

use super::*;

/// Sets `key = value` in `[section]`, replacing the key's line there (an active one before a
/// commented-out one) or adding it under the header; adds the section when it is missing.
/// Works on text with `\n` line ends.
pub fn set_option(ini: &str, section: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = ini.split('\n').map(str::to_string).collect();
    let Some(head) = lines.iter().position(|l| is_header(l, section)) else {
        return format!("{}\n\n[{section}]\n{key} = {value}\n", ini.trim_end_matches('\n'));
    };
    let end = lines[head + 1..].iter().position(|l| l.starts_with('[')).map_or(lines.len(), |i| head + 1 + i);
    let body = &lines[head + 1..end];
    let at = body.iter().position(|l| is_assignment(l, key, false)).or_else(|| body.iter().position(|l| is_assignment(l, key, true)));
    let new = format!("{key} = {value}");
    match at {
        Some(i) => lines[head + 1 + i] = new,
        None => lines.insert(head + 1, new),
    }
    lines.join("\n")
}

/// The value of `key` in `[section]` when an active (not commented-out) line sets it.
pub fn get_option(ini: &str, section: &str, key: &str) -> Option<String> {
    let mut lines = ini.split('\n');
    lines.find(|l| is_header(l, section))?;
    lines
        .take_while(|l| !l.starts_with('['))
        .find(|l| is_assignment(l, key, false))
        .and_then(|l| l.split_once('=').map(|(_, v)| v.trim().to_string()))
}

/// Comments out the lines that set `key` (`;key = …`).
pub fn comment_out(ini: &str, key: &str) -> String {
    ini.split('\n').map(|l| if is_assignment(l, key, false) { format!(";{l}") } else { l.to_string() }).collect::<Vec<_>>().join("\n")
}

/// Comments out the lines that bind `key` to a key press without Ctrl, Alt or Shift (`reload_config = no_modifiers
/// VK_F10`); a binding with a modifier stays. The release's `d3dx.ini` binds plain F10 to `reload_fixes` and
/// `reload_config`, and 3DMigoto registers `reload_config` with hunting off too: F10 is Elite's screenshot key, so
/// every screenshot compiled all of EDCAS's shaders again and froze the game for some 30 s (a player's report,
/// 2026-11-26).
///
/// `wipe_user_config` (Ctrl+Alt+F10 in the release) goes out whole with [`comment_out`]: AltGr is Ctrl+Alt to
/// Windows, so AltGr+F10 (Elite's large screenshot, Alt+F10, with the other Alt key) reloaded the config in the
/// middle of the picture (a player's report, 2026-11-27).
pub fn unbind_plain(ini: &str, key: &str) -> String {
    let plain = |l: &str| {
        is_assignment(l, key, false)
            && l.split_once('=').is_some_and(|(_, v)| !v.split_whitespace().any(|t| ["ctrl", "alt", "shift"].iter().any(|m| t.eq_ignore_ascii_case(m))))
    };
    ini.split('\n').map(|l| if plain(l) { format!(";{l}") } else { l.to_string() }).collect::<Vec<_>>().join("\n")
}

/// Makes `d3dx.ini` include `ShaderFixes\edcas.ini`, once.
pub fn add_include(ini: &str) -> String {
    if ini.split('\n').any(is_include) {
        return ini.to_string();
    }
    let mut lines: Vec<String> = ini.split('\n').map(str::to_string).collect();
    match lines.iter().position(|l| is_header(l, "Include")) {
        Some(head) => {
            lines.insert(head + 1, format!("include = {INCLUDE}"));
            lines.join("\n")
        }
        None => format!("{}\n\n[Include]\ninclude = {INCLUDE}\n", ini.trim_end_matches('\n')),
    }
}

/// Takes the include of `ShaderFixes\edcas.ini` out again.
pub fn remove_include(ini: &str) -> String {
    ini.split('\n').filter(|l| !is_include(l)).collect::<Vec<_>>().join("\n")
}

pub(super) fn is_header(line: &str, section: &str) -> bool {
    line.trim_end().eq_ignore_ascii_case(&format!("[{section}]"))
}

/// Whether `line` sets `key` (case-insensitive); with `commented`, also as `;key = …`.
pub(super) fn is_assignment(line: &str, key: &str, commented: bool) -> bool {
    let line = if commented { line.strip_prefix(';').unwrap_or(line) } else { line };
    let line = line.trim_start_matches([' ', '\t']);
    line.len() >= key.len()
        && line.is_char_boundary(key.len())
        && line[..key.len()].eq_ignore_ascii_case(key)
        && line[key.len()..].trim_start_matches([' ', '\t']).starts_with('=')
}

pub(super) fn is_include(line: &str) -> bool {
    let t = line.trim();
    t.len() > 7 && t.is_char_boundary(7) && t[..7].eq_ignore_ascii_case("include") && {
        let rest = t[7..].trim_start();
        rest.strip_prefix('=').is_some_and(|v| v.trim().eq_ignore_ascii_case(INCLUDE))
    }
}

/// Reads an ini as text with `\n` line ends (byte for byte, so non-UTF-8 comments survive),
/// lets `edit` change it and writes it back with the line ends it had.
pub(super) fn edit_ini(path: &Path, edit: impl FnOnce(String) -> String) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| io_error("read", path, &e))?;
    let crlf = bytes.windows(2).any(|w| w == b"\r\n");
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let edited = edit(text.replace("\r\n", "\n"));
    let edited = if crlf { edited.replace('\n', "\r\n") } else { edited };
    // Every char is one the file had, or ASCII we added.
    let out: Vec<u8> = edited.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect();
    if out != bytes {
        fs::write(path, out).map_err(|e| io_error("write", path, &e))?;
    }
    Ok(())
}
