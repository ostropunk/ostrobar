//! Asks questions in the terminal, in the user's language.

use crate::wide::{column_count, cut_to_width, pad_to_width};
use ostrobar_core::{
    Object, config, folders,
    folders::Folders,
    language::{Language, is_code},
    problem::TextValue,
    terminal,
};
use serde_json::Value as Json;
use std::{
    collections::BTreeSet,
    io::{self, IsTerminal},
};

/// The most columns that a line in a list may take before it is cut.
const MAX_LINE_COLUMNS: usize = 100;

pub struct Asker {
    pub language: Language,
    english: Object,
    folders: Folders,
    can_show_bold: bool,
}

/// Something to choose in a list. `key` identifies it, and `note` is shown after its name.
pub struct Item {
    pub key: String,
    pub name: String,
    pub note: String,
}

impl Item {
    pub fn new(key: &str, name: &str, note: &str) -> Self {
        Self { key: key.into(), name: name.into(), note: note.into() }
    }
}

/// Returns the names of the chosen items. If several items have the same name, the item's number in the list
/// is added.
fn distinct_names(items: &[Item], chosen: &BTreeSet<String>) -> Vec<String> {
    let is_unique = |name: &str| items.iter().filter(|item| item.name == name).count() == 1;
    let numbered = (1..).zip(items).filter(|(_, item)| chosen.contains(&item.key));
    let item_name = |(number, item): (usize, &Item)| match is_unique(&item.name) {
        true => item.name.clone(),
        false => format!("{} ({number})", item.name),
    };
    numbered.map(item_name).collect()
}

impl Asker {
    pub fn new(folders: &Folders, language: &str) -> Self {
        let mut asker = Self {
            language: Language::default(),
            english: read_language(folders, "en"),
            folders: folders.clone(),
            can_show_bold: io::stdout().is_terminal(),
        };
        asker.set_language(language);
        asker
    }

    /// Switches to another language. On a text console whose font doesn't have the letters of that language,
    /// it is English instead.
    pub fn set_language(&mut self, code: &str) {
        let language_texts = read_language(&self.folders, code);
        let is_console = std::env::var("TERM").is_ok_and(|term| term == "linux");
        let lacks_font = language_texts.get("console") == Some(&Json::Bool(false));
        let (code, language_texts) = if language_texts.is_empty() || is_console && lacks_font {
            ("en", &self.english)
        } else {
            (code, &language_texts)
        };
        self.language = Language::new(code, language_texts, &self.english);
    }

    /// Returns the packages that a language needs, such as a font with its letters.
    pub fn language_packages(&self, code: &str) -> Vec<String> {
        let language_texts = read_language(&self.folders, code);
        let packages = language_texts.get("packages").and_then(Json::as_array).into_iter().flatten();
        packages.filter_map(|package| Some(package.as_str()?.into())).collect()
    }

    /// Returns a language's name in that language.
    pub fn language_name(&self, code: &str) -> String {
        read_language(&self.folders, code).get("name").and_then(Json::as_str).unwrap_or(code).into()
    }

    pub fn t(&self, key: &str, values: &[(&str, TextValue)]) -> String {
        self.language.t(key, values)
    }

    pub fn bold(&self, text: &str) -> String {
        if self.can_show_bold { format!("\x1b[1m{text}\x1b[0m") } else { text.into() }
    }

    pub fn print_heading(&self, number: usize, text: &str) {
        println!("\n{}", self.bold(&format!("{number}. {text}")));
    }

    pub fn ask_for_text(&self, question: &str) -> String {
        terminal::ask_line(question)
    }

    pub fn ask_yes_no(&self, question: &str, default_answer: bool) -> bool {
        terminal::ask_yes_or_no(&self.language, question, default_answer)
    }

    /// Asks a yes or no question. The answer "?" calls `show_more`, which shows more, and then the question comes
    /// again.
    pub fn ask_yes_no_with_help(&self, question: &str, default_answer: bool, show_more: impl Fn()) -> bool {
        terminal::ask_yes_or_no_with_help(&self.language, question, default_answer, show_more)
    }

    /// Lets the user choose any number of items, by typing the numbers to switch on or off. The chosen names
    /// are repeated on the question's own line, because that is the line a screen reader reads, and `[x]` is
    /// easy to miss by ear.
    pub fn choose_many(&self, question: &str, items: &[Item], chosen: BTreeSet<String>) -> BTreeSet<String> {
        let mut chosen = chosen;
        let width = items.iter().map(|item| column_count(&item.name)).max().unwrap_or(0);
        loop {
            for (index, item) in items.iter().enumerate() {
                let mark = if chosen.contains(&item.key) { "[x]" } else { "[ ]" };
                let line =
                    format!("  {:2}  {mark} {}  {}", index + 1, pad_to_width(&item.name, width), item.note);
                println!("{}", cut_to_width(line.trim_end(), MAX_LINE_COLUMNS));
            }
            let chosen_names = distinct_names(items, &chosen);
            let chosen_text = match chosen_names.is_empty() {
                true => self.t("none_chosen", &[]),
                false => self.t("chosen", &[("names", chosen_names.join(", ").into())]),
            };
            let answer = self.ask_for_text(&format!(
                "{question} {chosen_text} {}",
                self.t("numbers_to_switch_on_or_off", &[])
            ));
            match answer.to_lowercase().as_str() {
                "" => return chosen,
                "a" => chosen = items.iter().map(|item| item.key.clone()).collect(),
                "n" => chosen.clear(),
                answer => {
                    for part in answer.split([',', ' ']).filter(|part| !part.is_empty()) {
                        let item =
                            part.parse::<usize>().ok().and_then(|number| items.get(number.checked_sub(1)?));
                        match item {
                            Some(item) if !chosen.remove(&item.key) => _ = chosen.insert(item.key.clone()),
                            Some(_) => {}
                            None => {
                                println!("  {}", self.t("not_a_number_in_the_list", &[("part", part.into())]))
                            }
                        }
                    }
                }
            }
            println!();
        }
    }

    /// Lets the user choose one item. Enter keeps the current one, `current_key`.
    pub fn choose_one(&self, question: &str, items: &[Item], current_key: &str) -> String {
        for (index, item) in items.iter().enumerate() {
            let mark = if item.key == current_key { "→" } else { " " };
            println!("{}", format!("  {:2} {mark} {}  {}", index + 1, item.name, item.note).trim_end());
        }
        let name = items.iter().find(|item| item.key == current_key).map_or(current_key, |item| &item.name);
        let hint = self.t("a_number_enter_keep", &[("current", name.into())]);
        let chosen_index = terminal::ask_number(&format!("{question} {hint}"), items.len());
        chosen_index.map_or_else(|| current_key.into(), |index| items[index].key.clone())
    }
}

fn read_language(folders: &Folders, code: &str) -> Object {
    let text =
        is_code(code).then(|| folders::read_file(&folders.language_file(code)).ok().flatten()).flatten();
    text.and_then(|text| config::read_object(&text).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_names_get_numbers() {
        let items = [("a", "Map"), ("b", "Map"), ("c", "Clock")].map(|(key, name)| Item::new(key, name, ""));
        let chosen = ["b", "c"].map(str::to_owned).into();
        assert_eq!(distinct_names(&items, &chosen), ["Map (2)", "Clock"]);
    }
}
