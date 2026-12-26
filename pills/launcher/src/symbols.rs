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
const MAX_SHOWN: usize = 1500;
const SYMBOL_FILES: [&str; 16] = [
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
const EMOJI_NAMES_FOLDER: &str = "/usr/share/gtk-3.0/emoji";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Emoji,
    Kaomoji,
    Symbol,
    /// A character from the icon font.
    IconFont,
}

impl Group {
    fn is_in_tab(self, tab: Tab) -> bool {
        matches!(
            (self, tab),
            (Self::Emoji, Tab::Emoji)
                | (Self::Kaomoji, Tab::Kaomoji)
                | (Self::Symbol | Self::IconFont, Tab::Symbols)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub text: String,
    pub name: String,
    /// All the names and words that the symbol can be found by, in small letters.
    search_words: String,
    group: Group,
}

#[derive(Debug, Default)]
pub struct Symbols(Vec<Symbol>);

impl Symbols {
    pub fn load(language: &str) -> Self {
        let Some(data_folder) = find_data_folder() else {
            eprintln!("rofimoji's files aren't there: no emoji and symbols");
            return Self::default();
        };
        let local_names =
            if language.starts_with("en") { HashMap::new() } else { read_local_names(language) };
        Self::read(&data_folder, &local_names)
    }

    /// For tests: one symbol with this name.
    #[cfg(test)]
    pub fn with_name(name: &str) -> Self {
        let (text, name) = ("♪".to_owned(), name.to_owned());
        Self(vec![Symbol { text, search_words: name.clone(), name, group: Group::Emoji }])
    }

    #[cfg(test)]
    pub fn first_name(&self) -> Option<&str> {
        self.0.first().map(|symbol| symbol.name.as_str())
    }

    fn read(data_folder: &Path, local_names: &HashMap<String, (String, String)>) -> Self {
        let mut symbols = Vec::new();
        let mut seen_texts = HashSet::new();
        let mut add_symbol = |text: &str, name: &str, search_words: &str, group| {
            if text.trim().is_empty() || !seen_texts.insert(text.to_owned()) {
                return;
            }
            let local_name = local_names.get(&text.replace('\u{fe0f}', "")).filter(|_| group == Group::Emoji);
            let (shown_name, local_words) =
                local_name.map_or((name, ""), |(name, local_words)| (name, local_words));
            let search_words = format!("{shown_name} {local_words} {name} {search_words}").to_lowercase();
            symbols.push(Symbol { text: text.into(), name: shown_name.into(), search_words, group });
        };
        let read_file = |file_name: &str| {
            let path = data_folder.join(format!("{file_name}.csv"));
            fs::read_to_string(&path)
                .inspect_err(|e| eprintln!("{}: {e}", path.display()))
                .unwrap_or_default()
        };
        let files = fs::read_dir(data_folder).into_iter().flatten().flatten();
        let mut emoji_files: Vec<String> = files
            .filter_map(|file| file.file_name().to_str()?.strip_suffix(".csv").map(ToOwned::to_owned))
            .filter(|file_name| file_name.starts_with("emojis_") && file_name != "emojis_component")
            .collect();
        emoji_files.sort();
        for file_name in emoji_files {
            // A line looks like this: 😀 grinning face <small>(face, grin, …)</small>
            for line in read_file(&file_name).lines() {
                let (text, rest) = line.split_once(' ').unwrap_or((line, ""));
                let (name, words) = rest.split_once(" <small>(").unwrap_or((rest, ""));
                add_symbol(text, name.trim(), words.trim_end_matches(")</small>").trim(), Group::Emoji);
            }
        }
        for line in read_file("kaomoji").lines() {
            if let Some((face, name)) = split_kaomoji(line) {
                add_symbol(face, name, "", Group::Kaomoji);
            }
        }
        for (file_name, group) in SYMBOL_FILES
            .iter()
            .map(|file_name| (*file_name, Group::Symbol))
            .chain([("nerd_font", Group::IconFont)])
        {
            let file_words = file_name.replace(['_', '-'], " ");
            for line in read_file(file_name).lines() {
                let (text, name) = line.split_once(' ').unwrap_or((line, ""));
                add_symbol(text, name.trim(), &file_words, group);
            }
        }
        Self(symbols)
    }

    /// Returns the symbols that match, with the best match first. If nothing is typed, it returns all of
    /// them, with the last copied first.
    pub fn find_matches(&self, tab: Tab, typed_text: &str, recent: &[String]) -> Vec<&Symbol> {
        let words: Vec<String> = typed_text.to_lowercase().split_whitespace().map(Into::into).collect();
        let tab_symbols = self.0.iter().filter(|symbol| symbol.group.is_in_tab(tab));
        let mut scored_symbols: Vec<(u32, &Symbol)>;
        if words.is_empty() {
            let recent_index = |symbol: &Symbol| recent.iter().position(|text| *text == symbol.text);
            let recent_score = |index: usize| (recent.len() - index) as u32;
            scored_symbols =
                tab_symbols.map(|symbol| (recent_index(symbol).map_or(0, recent_score), symbol)).collect();
        } else {
            let typed_phrase = words.join(" ");
            let match_score = |symbol: &Symbol| {
                let name = symbol.name.to_lowercase();
                let has_word_starts = words.iter().all(|word| has_word_start(&name, word));
                u32::from(name == typed_phrase) * 8
                    + u32::from(recent.contains(&symbol.text)) * 4
                    + u32::from(has_word_starts) * 2
                    + u32::from(symbol.group != Group::IconFont)
            };
            let matches = tab_symbols
                .filter(|symbol| words.iter().all(|word| symbol.search_words.contains(word.as_str())));
            scored_symbols = matches.map(|symbol| (match_score(symbol), symbol)).collect();
        }
        scored_symbols.sort_by_key(|(score, _)| Reverse(*score));
        scored_symbols.truncate(MAX_SHOWN);
        scored_symbols.into_iter().map(|(_, symbol)| symbol).collect()
    }

    pub fn get(&self, text: &str) -> Option<&Symbol> {
        self.0.iter().find(|symbol| symbol.text == text)
    }
}

fn has_word_start(name: &str, word: &str) -> bool {
    let is_separator = |c: char| c.is_whitespace() || c == '_' || c == '-';
    name.match_indices(word).any(|(index, _)| name[..index].chars().next_back().is_none_or(is_separator))
}

/// Splits a line into the face and its name. The face may contain spaces. The name is the words in small
/// letters at the end of the line.
fn split_kaomoji(line: &str) -> Option<(&str, &str)> {
    let is_name_character = |c: char| c.is_ascii_lowercase() || " '-".contains(c);
    let tail_start = line
        .rfind(|c| !is_name_character(c))
        .map_or(0, |index| index + line[index..].chars().next().map_or(0, char::len_utf8));
    // The name begins after a space. Anything before that space belongs to the face.
    let tail = &line[tail_start..];
    let name_start = tail
        .char_indices()
        .find(|(index, c)| c.is_ascii_lowercase() && tail[..*index].ends_with(' '))
        .map(|(index, _)| tail_start + index)?;
    let face = line[..name_start].trim_end();
    (!face.is_empty()).then(|| (face, line[name_start..].trim_end()))
}

/// Finds rofimoji's data folder, whichever version of Python it is installed for.
fn find_data_folder() -> Option<PathBuf> {
    let library_entries = ["/usr/lib", "/usr/local/lib"]
        .iter()
        .flat_map(|library_folder| fs::read_dir(library_folder).into_iter().flatten());
    let python_folders =
        library_entries.flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with("python3"));
    python_folders
        .flat_map(|python_folder| {
            ["site-packages", "dist-packages"]
                .map(|packages_folder| python_folder.path().join(packages_folder).join("picker/data"))
        })
        .find(|folder| folder.is_dir())
}

/// Reads each emoji's name and search words from GTK 3's file for the language. Returns nothing if there is
/// no such file.
fn read_local_names(language: &str) -> HashMap<String, (String, String)> {
    let short_code = language.split(['_', '-']).next().unwrap_or(language);
    let read_rows = |code: &str| {
        let resource = gio::Resource::load(format!("{EMOJI_NAMES_FOLDER}/{code}.gresource")).ok()?;
        let path = format!("/org/gtk/libgtk/emoji/{code}.data");
        let data = resource.lookup_data(&path, gio::ResourceLookupFlags::NONE).ok()?;
        let row_type = glib::VariantTy::new("a(ausasu)").ok()?;
        glib::Variant::from_bytes_with_type(&data, row_type)
            .get::<Vec<(Vec<u32>, String, Vec<String>, u32)>>()
    };
    let rows = [language, short_code].into_iter().filter(|code| !code.is_empty()).find_map(read_rows);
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
        assert_eq!(split_kaomoji("(o_o) surprised cat"), Some(("(o_o)", "surprised cat")));
        assert_eq!(split_kaomoji("¯\\_(ツ)_/¯ shrug"), Some(("¯\\_(ツ)_/¯", "shrug")));
        assert_eq!(split_kaomoji("( ^ o ^ )  don't care"), Some(("( ^ o ^ )", "don't care")));
        assert_eq!(split_kaomoji("(o_o)"), None);
    }

    #[test]
    fn symbols_are_found_by_name_with_recent_ones_first() {
        let new_symbol = |text: &str, name: &str, words: &str, group| Symbol {
            text: text.into(),
            name: name.into(),
            search_words: format!("{name} {words}"),
            group,
        };
        let symbols = Symbols(vec![
            new_symbol("💔", "broken heart", "break", Group::Emoji),
            new_symbol("❤", "heart", "love", Group::Emoji),
            new_symbol("😍", "smiling face with heart-eyes", "", Group::Emoji),
            new_symbol("", "fa-heart", "nerd font", Group::IconFont),
            new_symbol("♥", "black heart suit", "", Group::Symbol),
            new_symbol("☙", "sweetheart", "", Group::Symbol),
        ]);
        let find_texts = |tab, typed_text: &str, recent: &[&str]| {
            let recent: Vec<String> = recent.iter().map(|text| (*text).into()).collect();
            symbols
                .find_matches(tab, typed_text, &recent)
                .iter()
                .map(|symbol| symbol.text.as_str())
                .collect::<String>()
        };
        assert_eq!(find_texts(Tab::Emoji, "heart", &[]), "❤💔😍");
        assert_eq!(find_texts(Tab::Emoji, "love", &[]), "❤");
        assert_eq!(find_texts(Tab::Emoji, "", &["😍", "❤"]), "😍❤💔");
        assert_eq!(find_texts(Tab::Symbols, "heart", &[]), "♥☙");
        assert_eq!(find_texts(Tab::Kaomoji, "", &[]), "");
    }
}
