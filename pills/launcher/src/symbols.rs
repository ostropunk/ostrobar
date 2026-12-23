//! The emoji, symbols, kaomoji and characters from the icon font, about 18 000 in all. They come from the
//! files of the program rofimoji. If GTK 3 has the emoji names in the bar's language, those are used too.

use crate::Tab;
use gio::glib;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

/// The most symbols that are shown at once.
const MOST: usize = 1500;
const SYMBOLS: [&str; 16] = [
    "arrows",
    "currency_symbols",
    "general_punctuation",
    "latin-1_supplement",
    "letterlike_symbols",
    "superscripts_and_subscripts",
    "number_forms",
    "math",
    "greek_and_coptic",
    "geometric_shapes",
    "miscellaneous_symbols",
    "miscellaneous_technical",
    "dingbats",
    "enclosed_alphanumerics",
    "box_drawing",
    "block_elements",
];
const EMOJI_NAMES: &str = "/usr/share/gtk-3.0/emoji";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Emoji,
    Kaomoji,
    Symbol,
    /// A character from the icon font.
    Nerd,
}

impl Group {
    fn is_on(self, tab: Tab) -> bool {
        matches!(
            (self, tab),
            (Self::Emoji, Tab::Emoji)
                | (Self::Kaomoji, Tab::Kaomoji)
                | (Self::Symbol | Self::Nerd, Tab::Symbols)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub text: String,
    pub name: String,
    /// All the names and words that the symbol can be found by, in small letters.
    words: String,
    group: Group,
}

#[derive(Debug, Default)]
pub struct Symbols(Vec<Symbol>);

impl Symbols {
    pub fn load(language: &str) -> Self {
        let Some(folder) = folder() else {
            eprintln!("rofimoji's files aren't there: no emoji and symbols");
            return Self::default();
        };
        let names = if language.starts_with("en") { HashMap::new() } else { local_names(language) };
        Self::read(&folder, &names)
    }

    fn read(folder: &Path, names: &HashMap<String, (String, String)>) -> Self {
        let mut all = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |text: &str, name: &str, words: &str, group| {
            if text.trim().is_empty() || !seen.insert(text.to_owned()) {
                return;
            }
            let local = names.get(&text.replace('\u{fe0f}', "")).filter(|_| group == Group::Emoji);
            let (shown, more) = local.map_or((name, ""), |(name, words)| (name, words));
            let words = format!("{shown} {more} {name} {words}").to_lowercase();
            all.push(Symbol { text: text.into(), name: shown.into(), words, group });
        };
        let file = |name: &str| {
            let path = folder.join(format!("{name}.csv"));
            fs::read_to_string(&path)
                .inspect_err(|e| eprintln!("{}: {e}", path.display()))
                .unwrap_or_default()
        };
        let files = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut emoji: Vec<String> = files
            .filter_map(|file| file.file_name().to_str()?.strip_suffix(".csv").map(ToOwned::to_owned))
            .filter(|name| name.starts_with("emojis_") && name != "emojis_component")
            .collect();
        emoji.sort();
        for name in emoji {
            // A line looks like this: 😀 grinning face <small>(face, grin, …)</small>
            for line in file(&name).lines() {
                let (text, rest) = line.split_once(' ').unwrap_or((line, ""));
                let (name, words) = rest.split_once(" <small>(").unwrap_or((rest, ""));
                add(text, name.trim(), words.trim_end_matches(")</small>").trim(), Group::Emoji);
            }
        }
        for line in file("kaomoji").lines() {
            if let Some((face, name)) = kaomoji(line) {
                add(face, name, "", Group::Kaomoji);
            }
        }
        for (name, group) in
            SYMBOLS.iter().map(|name| (*name, Group::Symbol)).chain([("nerd_font", Group::Nerd)])
        {
            let words = name.replace(['_', '-'], " ");
            for line in file(name).lines() {
                let (text, name) = line.split_once(' ').unwrap_or((line, ""));
                add(text, name.trim(), &words, group);
            }
        }
        Self(all)
    }

    /// Returns the symbols that match, with the best match first. If nothing is typed, it returns all of
    /// them, with the last copied first.
    pub fn find(&self, tab: Tab, typed: &str, recent: &[String]) -> Vec<&Symbol> {
        let words: Vec<String> = typed.to_lowercase().split_whitespace().map(Into::into).collect();
        let here = self.0.iter().filter(|one| one.group.is_on(tab));
        let mut found: Vec<(u32, &Symbol)>;
        if words.is_empty() {
            let place = |one: &Symbol| recent.iter().position(|text| *text == one.text);
            let before = |place: usize| (recent.len() - place) as u32;
            found = here.map(|one| (place(one).map_or(0, before), one)).collect();
        } else {
            let phrase = words.join(" ");
            let score = |one: &Symbol| {
                let name = one.name.to_lowercase();
                let whole = words.iter().all(|word| starts_a_word(&name, word));
                u32::from(name == phrase) * 8
                    + u32::from(recent.contains(&one.text)) * 4
                    + u32::from(whole) * 2
                    + u32::from(one.group != Group::Nerd)
            };
            let fits = here.filter(|one| words.iter().all(|word| one.words.contains(word.as_str())));
            found = fits.map(|one| (score(one), one)).collect();
        }
        found.sort_by_key(|(score, _)| Reverse(*score));
        found.truncate(MOST);
        found.into_iter().map(|(_, one)| one).collect()
    }

    pub fn get(&self, text: &str) -> Option<&Symbol> {
        self.0.iter().find(|one| one.text == text)
    }
}

fn starts_a_word(name: &str, word: &str) -> bool {
    let between = |c: char| c.is_whitespace() || c == '_' || c == '-';
    name.match_indices(word).any(|(at, _)| name[..at].chars().next_back().is_none_or(between))
}

/// Splits a line into the face and its name. The face may contain spaces. The name is the words in small
/// letters at the end of the line.
fn kaomoji(line: &str) -> Option<(&str, &str)> {
    let of_name = |c: char| c.is_ascii_lowercase() || " '-".contains(c);
    let start =
        line.rfind(|c| !of_name(c)).map_or(0, |at| at + line[at..].chars().next().map_or(0, char::len_utf8));
    // The name begins after a space. Anything before that space belongs to the face.
    let tail = &line[start..];
    let letters = tail
        .char_indices()
        .find(|(at, c)| c.is_ascii_lowercase() && tail[..*at].ends_with(' '))
        .map(|(at, _)| start + at)?;
    let face = line[..letters].trim_end();
    (!face.is_empty()).then(|| (face, line[letters..].trim_end()))
}

/// Finds rofimoji's data folder, whichever version of Python it is installed for.
fn folder() -> Option<PathBuf> {
    let found = ["/usr/lib", "/usr/local/lib"].iter().flat_map(|lib| fs::read_dir(lib).into_iter().flatten());
    let pythons = found.flatten().filter(|one| one.file_name().to_string_lossy().starts_with("python3"));
    pythons
        .flat_map(|python| {
            ["site-packages", "dist-packages"].map(|all| python.path().join(all).join("picker/data"))
        })
        .find(|folder| folder.is_dir())
}

/// Reads each emoji's name and search words from GTK 3's file for the language. Returns nothing if there is
/// no such file.
fn local_names(language: &str) -> HashMap<String, (String, String)> {
    let short = language.split(['_', '-']).next().unwrap_or(language);
    let read = |code: &str| {
        let file = gio::Resource::load(format!("{EMOJI_NAMES}/{code}.gresource")).ok()?;
        let path = format!("/org/gtk/libgtk/emoji/{code}.data");
        let data = file.lookup_data(&path, gio::ResourceLookupFlags::NONE).ok()?;
        let kind = glib::VariantTy::new("a(ausasu)").ok()?;
        glib::Variant::from_bytes_with_type(&data, kind).get::<Vec<(Vec<u32>, String, Vec<String>, u32)>>()
    };
    let rows = [language, short].into_iter().filter(|code| !code.is_empty()).find_map(read);
    let rows = rows.into_iter().flatten().filter(|(_, name, ..)| !name.is_empty());
    rows.map(|(text, name, words, _)| {
        let text: String = text.into_iter().filter_map(char::from_u32).filter(|c| *c != '\u{fe0f}').collect();
        (text, (name, words.join(" ")))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_and_their_names() {
        assert_eq!(kaomoji("(o_o) surprised cat"), Some(("(o_o)", "surprised cat")));
        assert_eq!(kaomoji("¯\\_(ツ)_/¯ shrug"), Some(("¯\\_(ツ)_/¯", "shrug")));
        assert_eq!(kaomoji("( ^ o ^ )  don't care"), Some(("( ^ o ^ )", "don't care")));
        assert_eq!(kaomoji("(o_o)"), None);
    }

    #[test]
    fn found_by_name_and_those_copied_last_first() {
        let one = |text: &str, name: &str, words: &str, group| Symbol {
            text: text.into(),
            name: name.into(),
            words: format!("{name} {words}"),
            group,
        };
        let all = Symbols(vec![
            one("💔", "broken heart", "break", Group::Emoji),
            one("❤", "heart", "love", Group::Emoji),
            one("😍", "smiling face with heart-eyes", "", Group::Emoji),
            one("", "fa-heart", "nerd font", Group::Nerd),
            one("♥", "black heart suit", "", Group::Symbol),
            one("☙", "sweetheart", "", Group::Symbol),
        ]);
        let find = |tab, typed: &str, recent: &[&str]| {
            let recent: Vec<String> = recent.iter().map(|text| (*text).into()).collect();
            all.find(tab, typed, &recent).iter().map(|one| one.text.as_str()).collect::<String>()
        };
        assert_eq!(find(Tab::Emoji, "heart", &[]), "❤💔😍");
        assert_eq!(find(Tab::Emoji, "love", &[]), "❤");
        assert_eq!(find(Tab::Emoji, "", &["😍", "❤"]), "😍❤💔");
        assert_eq!(find(Tab::Symbols, "heart", &[]), "♥☙");
        assert_eq!(find(Tab::Kaomoji, "", &[]), "");
    }
}
