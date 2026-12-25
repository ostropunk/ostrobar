//! Hyprland's shortcuts. This reads what each key does, and writes the bar's own shortcuts to a file that
//! Hyprland's config loads. Hyprland's list of shortcuts only has the keys and the kind of action. The
//! command that a key runs can only be found in `hyprland.lua`.

use crate::{Bind, Shortcut};
use ostrobar_core::keys::{Key, Modifiers};
use serde_json::Value as Json;
use std::{collections::HashMap, path::Path};

/// The start of the description of the bar's own shortcuts. The name of the action comes after it.
const OUR_DESCRIPTION_PREFIX: &str = "ostrobar ";
/// The bits for the modifier keys in Hyprland's list.
const MODIFIER_BITS: [(u64, &str); 4] = [(64, "Super"), (4, "Ctrl"), (8, "Alt"), (1, "Shift")];
/// The bar's names for keys, and xkb's names where they are different. Of the signs, only those that have a
/// key of their own on some keyboards are here.
const XKB_KEY_NAMES: [(&str, &str); 17] = [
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
const MIN_RUN_LENGTH: usize = 3;

/// Returns all shortcuts in Hyprland. `listed_binds` is the answer to `binds`, and `lua` is the text of the user's
/// `hyprland.lua`.
pub fn read_binds(listed_binds: &Json, lua: &str) -> Vec<Bind> {
    let config_binds: HashMap<_, _> = written_binds(lua)
        .into_iter()
        .map(|bind| ((bind.modifiers, bind.key.to_lowercase()), bind))
        .collect();
    let text_field = |entry: &Json, key: &str| entry[key].as_str().unwrap_or_default().to_owned();
    let mut binds = Vec::new();
    for entry in listed_binds.as_array().into_iter().flatten() {
        let name = text_field(entry, "key");
        if entry["mouse"] == Json::Bool(true) || name.is_empty() || name.starts_with("mouse") {
            continue;
        }
        let modifiers = entry["modmask"].as_u64().unwrap_or_default();
        let description = text_field(entry, "description");
        let config_bind = config_binds.get(&(modifiers, name.to_lowercase()));
        let action_kind = text_field(entry, "dispatcher");
        let action_kind = action_kind
            .strip_prefix("HL.Dispatcher(")
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or(&action_kind);
        let action = config_bind.map_or(action_kind, |config_bind| config_bind.action.as_str()).to_owned();
        binds.push(Bind {
            key: bar_key(modifiers, &name).filter(|_| text_field(entry, "submap").is_empty()),
            key_label: key_label(modifiers, &name),
            command: bar_command(&action),
            is_ours: description.starts_with(OUR_DESCRIPTION_PREFIX),
            description: if description.is_empty() {
                config_bind.map(|config_bind| config_bind.description.clone()).unwrap_or_default()
            } else {
                description
            },
            action,
            digit_range: None,
        });
    }
    binds
}

/// A shortcut in `hyprland.lua` itself, for a program that changes that file.
pub struct FileBind {
    /// The key in the bar's spelling.
    pub key: String,
    /// The key in a form for people to read.
    pub key_label: String,
    /// The line number, counted from 0.
    pub line: usize,
    pub action: String,
    pub command: Option<String>,
}

/// Returns the shortcuts in `hyprland.lua` with keys that the bar knows. Shortcuts from other files, or made
/// in a loop, aren't included.
pub fn file_binds(lua: &str) -> Vec<FileBind> {
    let to_file_bind = |WrittenBind { modifiers, key, line, action, .. }| {
        Some(FileBind {
            key: bar_key(modifiers, &key)?,
            key_label: key_label(modifiers, &key),
            line,
            command: bar_command(&action),
            action,
        })
    };
    written_binds(lua).into_iter().filter_map(to_file_bind).collect()
}

/// Returns the key in the bar's spelling, or None if the bar doesn't know it.
fn bar_key(modifiers: u64, xkb_name: &str) -> Option<String> {
    let bar_name = &bar_key_name(xkb_name);
    let is_held = |bit: u64| modifiers & bit != 0;
    Key::text_of_press(
        bar_name,
        None,
        Modifiers { logo: is_held(64), control: is_held(4), alt: is_held(8), shift: is_held(1) },
    )
}

fn key_label(modifiers: u64, name: &str) -> String {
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
    let modifier_names = MODIFIER_BITS.iter().filter(|(bit, _)| modifiers & bit != 0).map(|(_, name)| *name);
    modifier_names.chain([name.as_str()]).collect::<Vec<_>>().join("+")
}

/// Returns the bar's command that the shortcut runs, such as "music toggle", or None if it runs something
/// else.
fn bar_command(action: &str) -> Option<String> {
    let text_after = |prefix: &str| {
        action.split_once(prefix).map(|(_, rest)| rest.trim_matches(['"', '\'', ' ']).to_owned())
    };
    text_after("ostrobar ").filter(|command| !command.is_empty())
}

/// Returns the shortcuts in a form for people to read. Shortcuts that only differ in their digit, such as one
/// for each workspace, are combined into one where the first of them was.
pub fn combine_digits(binds: &[Bind]) -> Vec<Bind> {
    let digit_of = |bind: &Bind| {
        let (before, last) = bind.key_label.rsplit_once('+').unwrap_or(("", &bind.key_label));
        // On the keyboard, 0 comes after 9, and it means 10.
        let digit = last.parse::<u8>().ok().filter(|_| last.len() == 1).map(|n| if n == 0 { 10 } else { n });
        digit.map(|n| (before.to_owned(), bind.action.clone(), n))
    };
    let mut combined: Vec<Bind> = Vec::new();
    let mut combined_groups = Vec::new();
    for bind in binds {
        let Some((before, action, _)) = digit_of(bind) else {
            combined.push(bind.clone());
            continue;
        };
        let is_same_group = |other: &(String, String, u8)| (&other.0, &other.1) == (&before, &action);
        let mut digits: Vec<_> =
            binds.iter().filter_map(digit_of).filter(is_same_group).map(|(.., n)| n).collect();
        if digits.len() < MIN_RUN_LENGTH {
            combined.push(bind.clone());
        } else if !combined_groups.contains(&(before.clone(), action.clone())) {
            digits.sort_unstable();
            let (first, last) = (digits[0], digits[digits.len() - 1]);
            let separator = if before.is_empty() { "" } else { "+" };
            let label = format!("{before}{separator}{first}…{}", last % 10);
            combined.push(Bind {
                key_label: label,
                digit_range: Some((first, last)),
                key: None,
                ..bind.clone()
            });
            combined_groups.push((before, action));
        }
    }
    combined
}

/// Returns a key from the bar's spelling, such as "Super+Alt+=", in the spelling of Hyprland's config: "SUPER
/// + ALT + equal".
pub fn key_in_lua(key: &str) -> String {
    let (modifiers, name) = match key.strip_suffix('+') {
        Some(before) => (before.trim_end_matches('+'), "+"),
        None => key.rsplit_once('+').unwrap_or(("", key)),
    };
    let modifiers = modifiers.split('+').filter(|modifier| !modifier.is_empty()).map(str::to_uppercase);
    modifiers.chain([xkb_name(name)]).collect::<Vec<_>>().join(" + ")
}

/// Returns xkb's name for a key. Hyprland doesn't accept signs, or letters other than a–z, as they are. Those
/// that have no name in the list are given by their Unicode number.
fn xkb_name(bar_name: &str) -> String {
    if let Some((_, key_name)) = XKB_KEY_NAMES.iter().find(|(name, _)| *name == bar_name) {
        return (*key_name).into();
    }
    let mut letters = bar_name.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) if letter.is_ascii_alphanumeric() => letter.to_uppercase().collect(),
        (Some(letter), None) => format!("U{:04X}", u32::from(letter)),
        _ => bar_name.into(),
    }
}

/// Returns the bar's name for a key from xkb's name.
fn bar_key_name(key_name: &str) -> String {
    if let Some((bar_name, _)) = XKB_KEY_NAMES.iter().find(|(_, name)| name.eq_ignore_ascii_case(key_name)) {
        return (*bar_name).into();
    }
    let number = key_name.strip_prefix('U').filter(|number| number.len() >= 4);
    let letter = number.and_then(|number| char::from_u32(u32::from_str_radix(number, 16).ok()?));
    letter.map_or_else(|| key_name.into(), Into::into)
}

/// Returns the text of the file with the bar's own shortcuts, which Hyprland's config loads. `first_line` comes before them.
pub fn shortcuts_file_text(program: &Path, shortcuts: &[Shortcut], first_line: &str) -> String {
    let quoted = |text: &str| Json::from(text).to_string();
    let program = format!("'{}'", program.display().to_string().replace('\'', r"'\''"));
    let mut file_text = format!(
        "{first_line}\n-- The bar's shortcuts, written by it from your keys.json (\"hyprland\"): change them there or in ⚙, not here.\n\
         -- A key that Hyprland has for something else is left out.\n",
    );
    for shortcut in shortcuts {
        for key in &shortcut.keys {
            let lua_key = key_in_lua(key);
            let mut options =
                format!("description = {}", quoted(&format!("{OUR_DESCRIPTION_PREFIX}{}", shortcut.action)));
            for (is_set, flag) in [(shortcut.locked, "locked"), (shortcut.repeating, "repeating")] {
                if is_set {
                    options += &format!(", {flag} = true");
                }
            }
            let quoted_command = quoted(&format!("{program} {}", shortcut.command));
            file_text += &format!(
                "hl.bind({}, hl.dsp.exec_cmd({quoted_command}), {{ {options} }})\n",
                quoted(&lua_key)
            );
        }
    }
    file_text
}

/// Returns a path as it is written in Hyprland's config. A path in the home folder is written so that it
/// works for any user.
pub fn path_in_lua(file: &Path, home: &Path) -> String {
    match file.strip_prefix(home) {
        Ok(relative_path) => format!("os.getenv(\"HOME\") .. \"/{}\"", relative_path.display()),
        Err(_) => format!("\"{}\"", file.display()),
    }
}

/// Returns the line that Hyprland's config needs to load the file, or None if it already has one.
pub fn missing_load_line(lua: &str, file: &Path, home: &Path) -> Option<String> {
    let path_end: std::path::PathBuf =
        file.components().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
    let path_end = path_end.display().to_string();
    let is_there = lua.lines().any(|line| line.contains(&path_end) && !line.trim_start().starts_with("--"));
    (!is_there).then(|| load_line(file, home))
}

/// Returns the line that loads a file. It does nothing if there is no such file.
pub fn load_line(file: &Path, home: &Path) -> String {
    format!("pcall(dofile, {})", path_in_lua(file, home))
}

// ── hyprland.lua ──

/// A shortcut as it is written in `hyprland.lua`.
struct WrittenBind {
    modifiers: u64,
    key: String,
    /// The line number, counted from 0.
    line: usize,
    action: String,
    description: String,
}

/// Returns every `hl.bind(keys, action)` in the file. Shortcuts that are made in a loop are skipped, because
/// their keys can't be known here.
fn written_binds(lua: &str) -> Vec<WrittenBind> {
    let mut strings = HashMap::new();
    for line in lua.lines() {
        let Some((name, value)) =
            line.trim_start().strip_prefix("local ").and_then(|declaration| declaration.split_once('='))
        else {
            continue;
        };
        let value = value.trim_start().strip_prefix('"').and_then(|rest| rest.split_once('"'));
        if let Some((value, _)) = value {
            strings.insert(name.trim(), value);
        }
    }
    let lines: Vec<_> = lua.lines().collect();
    let mut binds = Vec::new();
    for (index, _) in lua.match_indices("hl.bind") {
        let line_number = lua[..index].matches('\n').count();
        let line_start = lua[..index].rfind('\n').map_or(0, |n| n + 1);
        let after_name = lua[index + "hl.bind".len()..].trim_start();
        if lua[line_start..index].contains("--") || !after_name.starts_with('(') {
            continue;
        }
        let arguments = split_outside_brackets(bracket_contents(after_name), ',');
        let [keys, action, ..] = arguments.as_slice() else { continue };
        let Some(keys) = evaluate_text(keys, &strings) else { continue };
        let mut modifiers = 0;
        let mut key_parts: Vec<_> = keys.split('+').map(str::trim).filter(|key| !key.is_empty()).collect();
        let Some(key) = key_parts.pop() else { continue };
        for modifier in key_parts {
            modifiers |= match modifier.to_uppercase().as_str() {
                "SUPER" | "WIN" | "LOGO" => 64,
                "CTRL" | "CONTROL" => 4,
                "ALT" => 8,
                "SHIFT" => 1,
                _ => 0,
            };
        }
        let action_text = match action.strip_prefix("hl.dsp.exec_cmd") {
            Some(call_arguments) => {
                let command = split_outside_brackets(bracket_contents(call_arguments.trim_start()), ',')
                    .first()
                    .copied()
                    .unwrap_or_default();
                evaluate_text(command, &strings).unwrap_or_else(|| command.into())
            }
            None => action.strip_prefix("hl.dsp.").unwrap_or(action).into(),
        };
        let comment_on_line = comment_after_code(lines[line_number]);
        let comment_above = line_number.checked_sub(1).and_then(|n| lines[n].trim_start().strip_prefix("--"));
        let description =
            comment_on_line.or(comment_above).unwrap_or_default().trim().trim_start_matches('-').trim();
        // A comment with code that is commented out, or a heading with a link, doesn't describe the shortcut.
        let is_code =
            ["://", "=", "hl."].iter().any(|sign| description.contains(sign)) || description.ends_with(')');
        let description = if is_code { String::new() } else { description.into() };
        binds.push(WrittenBind {
            modifiers,
            key: key.into(),
            line: line_number,
            action: action_text,
            description,
        });
    }
    binds
}

/// Returns the comment after the code on a line.
fn comment_after_code(line: &str) -> Option<&str> {
    let mut quote = None;
    for (i, character) in line.char_indices() {
        match (quote, character) {
            (Some(open_quote), character) if open_quote == character => quote = None,
            (None, '"' | '\'') => quote = Some(character),
            (None, '-') if line[i..].starts_with("--") => return Some(&line[i + 2..]),
            _ => {}
        }
    }
    None
}

/// Returns what is between the bracket at the start and the one that closes it.
fn bracket_contents(code: &str) -> &str {
    let (mut depth, mut quote, mut escaped) = (0_usize, None, false);
    for (i, character) in code.char_indices() {
        match (quote, character) {
            _ if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(open_quote), character) if open_quote == character => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '(') => depth += 1,
            (None, ')') if depth <= 1 => return code.get(1..i).unwrap_or_default(),
            (None, ')') => depth -= 1,
            _ => {}
        }
    }
    code.get(1..).unwrap_or_default()
}

/// Splits a text at every `separator` that isn't inside brackets or a string.
fn split_outside_brackets(code: &str, separator: char) -> Vec<&str> {
    let (mut depth, mut quote, mut part_start, mut parts) = (0_i32, None, 0, Vec::new());
    for (i, character) in code.char_indices() {
        match (quote, character) {
            (Some(open_quote), character) if open_quote == character => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, '(' | '{' | '[') => depth += 1,
            (None, ')' | '}' | ']') => depth -= 1,
            (None, character) if character == separator && depth == 0 => {
                parts.push(code[part_start..i].trim());
                part_start = i + character.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(code[part_start..].trim());
    parts.retain(|part| !part.is_empty());
    parts
}

/// Returns the text that an expression results in. The expression can join strings and the file's own
/// variables with `..`. Returns None if there is anything else in it.
fn evaluate_text(expression: &str, strings: &HashMap<&str, &str>) -> Option<String> {
    let parts = split_outside_brackets(expression, '.');
    if parts.is_empty() {
        return None;
    }
    let evaluate_part = |part: &str| -> Option<String> {
        let text = ['"', '\''].iter().find_map(|quote| part.strip_prefix(*quote)?.strip_suffix(*quote));
        text.or_else(|| strings.get(part).copied()).map(Into::into)
    };
    parts.into_iter().map(evaluate_part).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    #[test]
    fn signs_have_names_in_lua() {
        let lua = "hl.bind(\"SUPER + ALT + equal\", f)\nhl.bind(\"SUPER + plus\", f)\nhl.bind(\"SUPER + minus\", f)\n";
        let lua = &format!("{lua}hl.bind(\"SUPER + U00F6\", f)\n");
        let keys: Vec<_> = file_binds(lua).into_iter().map(|bind| bind.key).collect();
        assert_eq!(keys, ["Super+Alt+=", "Super++", "Super+-", "Super+ö"]);
        for (key, lua_key) in [
            ("Super++", "SUPER + plus"),
            ("Super+Alt+-", "SUPER + ALT + minus"),
            ("Ctrl+,", "CTRL + comma"),
            ("Ctrl+å", "CTRL + U00E5"),
            ("ö", "U00F6"),
            ("Super+b", "SUPER + B"),
            ("Shift+PageUp", "SHIFT + Prior"),
        ] {
            assert_eq!(key_in_lua(key), lua_key);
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

    fn listed_bind(modifiers: u64, key: &str, kind: &str, description: &str) -> Json {
        json!({ "mouse": false, "modmask": modifiers, "submap": "", "key": key, "description": description,
                "dispatcher": format!("HL.Dispatcher({kind})") })
    }

    #[test]
    fn what_each_key_does() {
        let mut entries = vec![
            listed_bind(64, "Q", "exec_cmd", ""),
            listed_bind(64, "J", "layout", ""),
            listed_bind(0, "XF86AudioPlay", "exec_cmd", ""),
            listed_bind(65, "space", "exec_cmd", ""),
            listed_bind(64, "B", "exec_cmd", "ostrobar bar.toggleKeyboard"),
            listed_bind(64, "mouse_down", "focus", ""),
            listed_bind(64, "left", "focus", ""),
        ];
        entries.extend((0..10).map(|n| listed_bind(64, &n.to_string(), "focus", "")));
        let binds = read_binds(&json!(entries), LUA);
        let bind_labeled = |key_label: &str| binds.iter().find(|bind| bind.key_label == key_label).unwrap();
        assert_eq!(
            (bind_labeled("Super+Q").action.as_str(), bind_labeled("Super+Q").key.as_deref()),
            ("kitty", Some("Super+q"))
        );
        assert_eq!(
            (bind_labeled("Super+J").action.as_str(), bind_labeled("Super+J").description.as_str()),
            (r#"layout("togglesplit")"#, "dwindle only")
        );
        let play_bind = bind_labeled("XF86AudioPlay");
        assert_eq!(
            (play_bind.command.as_deref(), play_bind.description.as_str()),
            (Some("music playPause"), "the player")
        );
        let space_bind = bind_labeled("Super+Shift+Space");
        assert_eq!(
            (space_bind.command.as_deref(), space_bind.key.as_deref()),
            (Some("launcher toggle"), Some("Super+Shift+Space"))
        );
        assert!(bind_labeled("Super+B").is_ours && !bind_labeled("Super+←").is_ours);
        let combined = combine_digits(&binds);
        let digit_bind = combined.iter().find(|bind| bind.digit_range.is_some()).unwrap();
        assert_eq!(
            (digit_bind.key_label.as_str(), digit_bind.digit_range, digit_bind.action.as_str()),
            ("Super+1…0", Some((1, 10)), "focus")
        );
        assert_eq!(combined.len(), binds.len() - 9);
    }

    #[test]
    fn binds_in_the_file_are_found() {
        let binds = file_binds(LUA);
        let bind_with_key = |key: &str| binds.iter().find(|bind| bind.key == key).unwrap();
        assert_eq!((bind_with_key("Super+q").line, bind_with_key("Super+q").action.as_str()), (3, "kitty"));
        assert_eq!(bind_with_key("XF86AudioPlay").command.as_deref(), Some("music playPause"));
        assert_eq!(bind_with_key("Super+Shift+Space").command.as_deref(), Some("launcher toggle"));
        assert_eq!(binds.len(), 4, "not a comment's, or a loop's");
    }

    #[test]
    fn shortcuts_file_is_written() {
        let shortcut = |action: &str, keys: &[&str], command: &str, locked| Shortcut {
            action: action.into(),
            pill: String::new(),
            keys: keys.iter().map(|key| (*key).into()).collect(),
            command: command.into(),
            locked,
            repeating: false,
            opens_app_menu: false,
        };
        let shortcuts = [
            shortcut("bar.toggleKeyboard", &["Super+b"], "bar toggleKeyboard", false),
            shortcut("x.y", &["Shift+PageUp", "Ctrl++"], "x y", true),
        ];
        let file_text = shortcuts_file_text(Path::new("/opt/o's/ostrobar"), &shortcuts, "first()");
        let lines: Vec<_> = file_text.lines().skip(3).collect();
        assert!(file_text.starts_with("first()\n"));
        assert_eq!(
            lines[0],
            r#"hl.bind("SUPER + B", hl.dsp.exec_cmd("'/opt/o'\\''s/ostrobar' bar toggleKeyboard"), { description = "ostrobar bar.toggleKeyboard" })"#
        );
        assert!(
            lines[1].starts_with(r#"hl.bind("SHIFT + Prior""#) && lines[1].ends_with("locked = true })"),
            "{}",
            lines[1]
        );
        assert!(lines[2].starts_with(r#"hl.bind("CTRL + plus""#), "{}", lines[2]);

        let (home, path) =
            (Path::new("/home/x"), Path::new("/home/x/.local/state/ostrobar/keys/hyprland.lua"));
        let load_line = missing_load_line("", path, home).unwrap();
        assert_eq!(
            load_line,
            r#"pcall(dofile, os.getenv("HOME") .. "/.local/state/ostrobar/keys/hyprland.lua")"#
        );
        assert_eq!(missing_load_line(&load_line, path, home), None);
        assert!(missing_load_line(&format!("-- {load_line}"), path, home).is_some());
    }
}
