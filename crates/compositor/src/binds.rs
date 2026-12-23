//! Hyprland's shortcuts. This reads what each key does, and writes the bar's own shortcuts to a file that
//! Hyprland's config loads. Hyprland's list of shortcuts only has the keys and the kind of action. The
//! command that a key runs can only be found in `hyprland.lua`.

use crate::{Bind, Shortcut};
use ostrobar_core::keys::{Held, Key};
use serde_json::Value as Json;
use std::{collections::HashMap, path::Path};

/// The start of the description of the bar's own shortcuts. The name of the action comes after it.
const OURS: &str = "ostrobar ";
/// The bits for the modifier keys in Hyprland's list.
const HELD: [(u64, &str); 4] = [(64, "Super"), (4, "Ctrl"), (8, "Alt"), (1, "Shift")];
/// The bar's names for keys, and xkb's names where they are different. Of the signs, only those that have a
/// key of their own on some keyboards are here.
const XKB: [(&str, &str); 17] = [
    ("Space", "space"),
    ("Enter", "KP_Enter"),
    ("PageUp", "Prior"),
    ("PageDown", "Next"),
    ("+", "plus"),
    ("-", "minus"),
    ("=", "equal"),
    (",", "comma"),
    (".", "period"),
    ("/", "slash"),
    ("\\", "backslash"),
    (";", "semicolon"),
    ("'", "apostrophe"),
    ("[", "bracketleft"),
    ("]", "bracketright"),
    ("`", "grave"),
    ("<", "less"),
];
/// How many digits must have the same action for them to be shown on one line.
const RUN: usize = 3;

/// Returns all shortcuts in Hyprland. `list` is the answer to `binds`, and `lua` is the text of the user's
/// `hyprland.lua`.
pub fn read(list: &Json, lua: &str) -> Vec<Bind> {
    let written: HashMap<_, _> =
        written(lua).into_iter().map(|one| ((one.held, one.key.to_lowercase()), one)).collect();
    let text = |one: &Json, key: &str| one[key].as_str().unwrap_or_default().to_owned();
    let mut all = Vec::new();
    for one in list.as_array().into_iter().flatten() {
        let name = text(one, "key");
        if one["mouse"] == Json::Bool(true) || name.is_empty() || name.starts_with("mouse") {
            continue;
        }
        let held = one["modmask"].as_u64().unwrap_or_default();
        let description = text(one, "description");
        let its = written.get(&(held, name.to_lowercase()));
        let kind = text(one, "dispatcher");
        let kind =
            kind.strip_prefix("HL.Dispatcher(").and_then(|rest| rest.strip_suffix(')')).unwrap_or(&kind);
        let does = its.map_or(kind, |its| its.does.as_str()).to_owned();
        all.push(Bind {
            key: spelt(held, &name).filter(|_| text(one, "submap").is_empty()),
            shown: shown(held, &name),
            command: command(&does),
            ours: description.starts_with(OURS),
            note: if description.is_empty() {
                its.map(|i| i.note.clone()).unwrap_or_default()
            } else {
                description
            },
            does,
            digits: None,
        });
    }
    all
}

/// A shortcut in `hyprland.lua` itself, for a program that changes that file.
pub struct InFile {
    /// The key in the bar's spelling.
    pub key: String,
    /// The key in a form for people to read.
    pub shown: String,
    /// The line number, counted from 0.
    pub line: usize,
    pub does: String,
    pub command: Option<String>,
}

/// Returns the shortcuts in `hyprland.lua` with keys that the bar knows. Shortcuts from other files, or made
/// in a loop, aren't included.
pub fn in_file(lua: &str) -> Vec<InFile> {
    let one = |Written { held, key, line, does, .. }| {
        Some(InFile {
            key: spelt(held, &key)?,
            shown: shown(held, &key),
            line,
            command: command(&does),
            does,
        })
    };
    written(lua).into_iter().filter_map(one).collect()
}

/// Returns the key in the bar's spelling, or None if the bar doesn't know it.
fn spelt(held: u64, name: &str) -> Option<String> {
    let name = &own_name(name);
    let is = |bit: u64| held & bit != 0;
    Key::spelling(name, None, Held { logo: is(64), control: is(4), alt: is(8), shift: is(1) })
}

fn shown(held: u64, name: &str) -> String {
    let name = match name.to_lowercase().as_str() {
        "return" => "Enter".into(),
        "escape" => "Esc".into(),
        "left" => "←".into(),
        "right" => "→".into(),
        "up" => "↑".into(),
        "down" => "↓".into(),
        lower if lower.chars().count() == 1 => lower.to_uppercase(),
        _ => name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect(),
    };
    let held = HELD.iter().filter(|(bit, _)| held & bit != 0).map(|(_, name)| *name);
    held.chain([name.as_str()]).collect::<Vec<_>>().join("+")
}

/// Returns the bar's command that the shortcut runs, such as "music toggle", or None if it runs something
/// else.
fn command(does: &str) -> Option<String> {
    let after =
        |sign: &str| does.split_once(sign).map(|(_, rest)| rest.trim_matches(['"', '\'', ' ']).to_owned());
    after("ostrobar ").filter(|command| !command.is_empty())
}

/// Returns the shortcuts in a form for people to read. Shortcuts that only differ in their digit, such as one
/// for each workspace, are combined into one where the first of them was.
pub fn runs(binds: &[Bind]) -> Vec<Bind> {
    let digit = |one: &Bind| {
        let (before, last) = one.shown.rsplit_once('+').unwrap_or(("", &one.shown));
        // On the keyboard, 0 comes after 9, and it means 10.
        let digit = last.parse::<u8>().ok().filter(|_| last.len() == 1).map(|n| if n == 0 { 10 } else { n });
        digit.map(|n| (before.to_owned(), one.does.clone(), n))
    };
    let mut out: Vec<Bind> = Vec::new();
    let mut done = Vec::new();
    for one in binds {
        let Some((before, does, _)) = digit(one) else {
            out.push(one.clone());
            continue;
        };
        let same = |d: &(String, String, u8)| (&d.0, &d.1) == (&before, &does);
        let mut all: Vec<_> = binds.iter().filter_map(digit).filter(same).map(|(.., n)| n).collect();
        if all.len() < RUN {
            out.push(one.clone());
        } else if !done.contains(&(before.clone(), does.clone())) {
            all.sort_unstable();
            let (first, last) = (all[0], all[all.len() - 1]);
            let plus = if before.is_empty() { "" } else { "+" };
            let shown = format!("{before}{plus}{first}…{}", last % 10);
            out.push(Bind { shown, digits: Some((first, last)), key: None, ..one.clone() });
            done.push((before, does));
        }
    }
    out
}

/// Returns a key from the bar's spelling, such as "Super+Alt+=", in the spelling of Hyprland's config: "SUPER
/// + ALT + equal".
pub fn in_lua(key: &str) -> String {
    let (held, name) = match key.strip_suffix('+') {
        Some(before) => (before.trim_end_matches('+'), "+"),
        None => key.rsplit_once('+').unwrap_or(("", key)),
    };
    let held = held.split('+').filter(|h| !h.is_empty()).map(str::to_uppercase);
    held.chain([xkb_name(name)]).collect::<Vec<_>>().join(" + ")
}

/// Returns xkb's name for a key. Hyprland doesn't accept signs, or letters other than a–z, as they are. Those
/// that have no name in the list are given by their Unicode number.
fn xkb_name(own: &str) -> String {
    if let Some((_, xkb)) = XKB.iter().find(|(name, _)| *name == own) {
        return (*xkb).into();
    }
    let mut letters = own.chars();
    match (letters.next(), letters.next()) {
        (Some(one), None) if one.is_ascii_alphanumeric() => one.to_uppercase().collect(),
        (Some(one), None) => format!("U{:04X}", u32::from(one)),
        _ => own.into(),
    }
}

/// Returns the bar's name for a key from xkb's name.
fn own_name(xkb: &str) -> String {
    if let Some((own, _)) = XKB.iter().find(|(_, name)| name.eq_ignore_ascii_case(xkb)) {
        return (*own).into();
    }
    let number = xkb.strip_prefix('U').filter(|number| number.len() >= 4);
    let sign = number.and_then(|number| char::from_u32(u32::from_str_radix(number, 16).ok()?));
    sign.map_or_else(|| xkb.into(), Into::into)
}

/// Returns the text of the file with the bar's own shortcuts, which Hyprland's config loads.
pub fn file(program: &Path, all: &[Shortcut]) -> String {
    let quoted = |text: &str| Json::from(text).to_string();
    let program = format!("'{}'", program.display().to_string().replace('\'', r"'\''"));
    let mut out = String::from(
        "-- The bar's shortcuts, written by it from your keys.json (\"hyprland\"): change them there or in ⚙, not here.\n\
         -- A key that Hyprland has for something else is left out.\n",
    );
    for one in all {
        for key in &one.keys {
            let keys = in_lua(key);
            let mut how = format!("description = {}", quoted(&format!("{OURS}{}", one.action)));
            for (on, flag) in [(one.locked, "locked"), (one.repeating, "repeating")] {
                if on {
                    how += &format!(", {flag} = true");
                }
            }
            let run = quoted(&format!("{program} {}", one.command));
            out += &format!("hl.bind({}, hl.dsp.exec_cmd({run}), {{ {how} }})\n", quoted(&keys));
        }
    }
    out
}

/// Returns a path as it is written in Hyprland's config. A path in the home folder is written so that it
/// works for any user.
pub fn path_in_lua(file: &Path, home: &Path) -> String {
    match file.strip_prefix(home) {
        Ok(under) => format!("os.getenv(\"HOME\") .. \"/{}\"", under.display()),
        Err(_) => format!("\"{}\"", file.display()),
    }
}

/// Returns the line that Hyprland's config needs to load the file, or None if it already has one.
pub fn line(lua: &str, file: &Path, home: &Path) -> Option<String> {
    let written = path_in_lua(file, home);
    let end: std::path::PathBuf =
        file.components().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
    let end = end.display().to_string();
    let is_there = lua.lines().any(|line| line.contains(&end) && !line.trim_start().starts_with("--"));
    (!is_there).then(|| format!("pcall(dofile, {written})"))
}

// ── hyprland.lua ──

/// A shortcut as it is written in `hyprland.lua`.
struct Written {
    held: u64,
    key: String,
    /// The line number, counted from 0.
    line: usize,
    does: String,
    note: String,
}

/// Returns every `hl.bind(keys, action)` in the file. Shortcuts that are made in a loop are skipped, because
/// their keys can't be known here.
fn written(src: &str) -> Vec<Written> {
    let mut strings = HashMap::new();
    for line in src.lines() {
        let Some((name, value)) = line.trim_start().strip_prefix("local ").and_then(|l| l.split_once('='))
        else {
            continue;
        };
        let value = value.trim_start().strip_prefix('"').and_then(|rest| rest.split_once('"'));
        if let Some((value, _)) = value {
            strings.insert(name.trim(), value);
        }
    }
    let lines: Vec<_> = src.lines().collect();
    let mut out = Vec::new();
    for (at, _) in src.match_indices("hl.bind") {
        let number = src[..at].matches('\n').count();
        let begins = src[..at].rfind('\n').map_or(0, |n| n + 1);
        let after = src[at + "hl.bind".len()..].trim_start();
        if src[begins..at].contains("--") || !after.starts_with('(') {
            continue;
        }
        let args = split(inside(after), ',');
        let [keys, action, ..] = args.as_slice() else { continue };
        let Some(keys) = value(keys, &strings) else { continue };
        let mut held = 0;
        let mut all: Vec<_> = keys.split('+').map(str::trim).filter(|key| !key.is_empty()).collect();
        let Some(key) = all.pop() else { continue };
        for one in all {
            held |= match one.to_uppercase().as_str() {
                "SUPER" | "WIN" | "LOGO" => 64,
                "CTRL" | "CONTROL" => 4,
                "ALT" => 8,
                "SHIFT" => 1,
                _ => 0,
            };
        }
        let does = match action.strip_prefix("hl.dsp.exec_cmd") {
            Some(run) => {
                let run = split(inside(run.trim_start()), ',').first().copied().unwrap_or_default();
                value(run, &strings).unwrap_or_else(|| run.into())
            }
            None => action.strip_prefix("hl.dsp.").unwrap_or(action).into(),
        };
        let own = split_comment(lines[number]);
        let over = number.checked_sub(1).and_then(|n| lines[n].trim_start().strip_prefix("--"));
        let note = own.or(over).unwrap_or_default().trim().trim_start_matches('-').trim();
        // A comment with code that is commented out, or a heading with a link, doesn't describe the shortcut.
        let is_code = ["://", "=", "hl."].iter().any(|sign| note.contains(sign)) || note.ends_with(')');
        let note = if is_code { String::new() } else { note.into() };
        out.push(Written { held, key: key.into(), line: number, does, note });
    }
    out
}

/// Returns the comment after the code on a line.
fn split_comment(line: &str) -> Option<&str> {
    let mut quote = None;
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '-') if line[i..].starts_with("--") => return Some(&line[i + 2..]),
            _ => {}
        }
    }
    None
}

/// Returns what is between the bracket at the start and the one that closes it.
fn inside(src: &str) -> &str {
    let (mut depth, mut quote, mut escaped) = (0_usize, None, false);
    for (i, c) in src.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') if depth <= 1 => return src.get(1..i).unwrap_or_default(),
            (None, ')') => depth -= 1,
            _ => {}
        }
    }
    src.get(1..).unwrap_or_default()
}

/// Splits a text at every `sign` that isn't inside brackets or a string.
fn split(src: &str, sign: char) -> Vec<&str> {
    let (mut depth, mut quote, mut from, mut out) = (0_i32, None, 0, Vec::new());
    for (i, c) in src.char_indices() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '{' | '[') => depth += 1,
            (None, ')' | '}' | ']') => depth -= 1,
            (None, c) if c == sign && depth == 0 => {
                out.push(src[from..i].trim());
                from = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(src[from..].trim());
    out.retain(|part| !part.is_empty());
    out
}

/// Returns the text that an expression results in. The expression can join strings and the file's own
/// variables with `..`. Returns None if there is anything else in it.
fn value(expression: &str, strings: &HashMap<&str, &str>) -> Option<String> {
    let parts = split(expression, '.');
    if parts.is_empty() {
        return None;
    }
    let one = |part: &str| -> Option<String> {
        let text = ['"', '\''].iter().find_map(|q| part.strip_prefix(*q)?.strip_suffix(*q));
        text.or_else(|| strings.get(part).copied()).map(Into::into)
    };
    parts.into_iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    #[test]
    fn signs_have_names_there() {
        let lua = "hl.bind(\"SUPER + ALT + equal\", f)\nhl.bind(\"SUPER + plus\", f)\nhl.bind(\"SUPER + minus\", f)\n";
        let lua = &format!("{lua}hl.bind(\"SUPER + U00F6\", f)\n");
        let keys: Vec<_> = in_file(lua).into_iter().map(|bind| bind.key).collect();
        assert_eq!(keys, ["Super+Alt+=", "Super++", "Super+-", "Super+ö"]);
        for (key, there) in [
            ("Super++", "SUPER + plus"),
            ("Super+Alt+-", "SUPER + ALT + minus"),
            ("Ctrl+,", "CTRL + comma"),
            ("Ctrl+å", "CTRL + U00E5"),
            ("ö", "U00F6"),
            ("Super+b", "SUPER + B"),
            ("Shift+PageUp", "SHIFT + Prior"),
        ] {
            assert_eq!(in_lua(key), there);
        }
    }

    const LUA: &str = r#"
local mainMod = "SUPER" -- the key
local terminal = "kitty"
hl.bind(mainMod .. " + Q", hl.dsp.exec_cmd(terminal))
-- hl.bind(mainMod .. " + W", hl.dsp.exec_cmd("gone"))
hl.bind(mainMod .. " + J", hl.dsp.layout("togglesplit"))    -- dwindle only
for i = 1, 10 do
    hl.bind(mainMod .. " + " .. key, hl.dsp.focus({ workspace = i }))
end
-- the player
hl.bind("XF86AudioPlay", hl.dsp.exec_cmd("ostrobar music playPause"), { locked = true })
hl.bind(mainMod .. " + SHIFT + space", hl.dsp.exec_cmd("ostrobar launcher toggle"))
"#;

    fn bind(held: u64, key: &str, kind: &str, description: &str) -> Json {
        json!({ "mouse": false, "modmask": held, "submap": "", "key": key, "description": description,
                "dispatcher": format!("HL.Dispatcher({kind})") })
    }

    #[test]
    fn what_each_key_does() {
        let mut list = vec![
            bind(64, "Q", "exec_cmd", ""),
            bind(64, "J", "layout", ""),
            bind(0, "XF86AudioPlay", "exec_cmd", ""),
            bind(65, "space", "exec_cmd", ""),
            bind(64, "B", "exec_cmd", "ostrobar bar.nav"),
            bind(64, "mouse_down", "focus", ""),
            bind(64, "left", "focus", ""),
        ];
        list.extend((0..10).map(|n| bind(64, &n.to_string(), "focus", "")));
        let all = read(&json!(list), LUA);
        let of = |shown: &str| all.iter().find(|one| one.shown == shown).unwrap();
        assert_eq!((of("Super+Q").does.as_str(), of("Super+Q").key.as_deref()), ("kitty", Some("Super+q")));
        assert_eq!(
            (of("Super+J").does.as_str(), of("Super+J").note.as_str()),
            (r#"layout("togglesplit")"#, "dwindle only")
        );
        let play = of("XF86AudioPlay");
        assert_eq!((play.command.as_deref(), play.note.as_str()), (Some("music playPause"), "the player"));
        let space = of("Super+Shift+Space");
        assert_eq!(
            (space.command.as_deref(), space.key.as_deref()),
            (Some("launcher toggle"), Some("Super+Shift+Space"))
        );
        assert!(of("Super+B").ours && !of("Super+←").ours);
        let runs = runs(&all);
        let digits = runs.iter().find(|one| one.digits.is_some()).unwrap();
        assert_eq!(
            (digits.shown.as_str(), digits.digits, digits.does.as_str()),
            ("Super+1…0", Some((1, 10)), "focus")
        );
        assert_eq!(runs.len(), all.len() - 9);
    }

    #[test]
    fn what_the_file_binds() {
        let all = in_file(LUA);
        let of = |key: &str| all.iter().find(|one| one.key == key).unwrap();
        assert_eq!((of("Super+q").line, of("Super+q").does.as_str()), (3, "kitty"));
        assert_eq!(of("XF86AudioPlay").command.as_deref(), Some("music playPause"));
        assert_eq!(of("Super+Shift+Space").command.as_deref(), Some("launcher toggle"));
        assert_eq!(all.len(), 4, "not a comment's, or a loop's");
    }

    #[test]
    fn the_bars_own_file() {
        let one = |action: &str, keys: &[&str], command: &str, locked| Shortcut {
            action: action.into(),
            pill: String::new(),
            keys: keys.iter().map(|key| (*key).into()).collect(),
            command: command.into(),
            locked,
            repeating: false,
            menu: false,
        };
        let all = [
            one("bar.nav", &["Super+b"], "bar nav", false),
            one("x.y", &["Shift+PageUp", "Ctrl++"], "x y", true),
        ];
        let file = file(Path::new("/opt/o's/ostrobar"), &all);
        let lines: Vec<_> = file.lines().skip(2).collect();
        assert_eq!(
            lines[0],
            r#"hl.bind("SUPER + B", hl.dsp.exec_cmd("'/opt/o'\\''s/ostrobar' bar nav"), { description = "ostrobar bar.nav" })"#
        );
        assert!(
            lines[1].starts_with(r#"hl.bind("SHIFT + Prior""#) && lines[1].ends_with("locked = true })"),
            "{}",
            lines[1]
        );
        assert!(lines[2].starts_with(r#"hl.bind("CTRL + plus""#), "{}", lines[2]);

        let (home, path) =
            (Path::new("/home/x"), Path::new("/home/x/.local/state/ostrobar/keys/hyprland.lua"));
        let needed = line("", path, home).unwrap();
        assert_eq!(
            needed,
            r#"pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")"#
        );
        assert_eq!(line(&needed, path, home), None);
        assert!(line(&format!("-- {needed}"), path, home).is_some());
    }
}
