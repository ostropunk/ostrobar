//! Asks questions in the terminal, in the user's language.

use crate::wide::{columns, fit, padded};
use ostrobar_core::{
    Object, config, folders,
    folders::Folders,
    language::{Language, is_code},
    problem::Say,
    terminal,
};
use serde_json::Value as Json;
use std::{
    collections::BTreeSet,
    io::{self, IsTerminal},
};

/// The most columns that a line in a list may take before it is cut.
const WIDTH: usize = 100;

pub struct Asker {
    pub words: Language,
    english: Object,
    folders: Folders,
    bold: bool,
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
fn told_apart(items: &[Item], chosen: &BTreeSet<String>) -> Vec<String> {
    let is_alone = |name: &str| items.iter().filter(|item| item.name == name).count() == 1;
    let numbered = (1..).zip(items).filter(|(_, item)| chosen.contains(&item.key));
    let name = |(n, item): (usize, &Item)| match is_alone(&item.name) {
        true => item.name.clone(),
        false => format!("{} ({n})", item.name),
    };
    numbered.map(name).collect()
}

impl Asker {
    pub fn new(folders: &Folders, language: &str) -> Self {
        let mut asker = Self {
            words: Language::default(),
            english: file(folders, "en"),
            folders: folders.clone(),
            bold: io::stdout().is_terminal(),
        };
        asker.speak(language);
        asker
    }

    /// Switches to another language. On a text console whose font doesn't have the letters of that language,
    /// it is English instead.
    pub fn speak(&mut self, code: &str) {
        let of_it = file(&self.folders, code);
        let console = std::env::var("TERM").is_ok_and(|term| term == "linux");
        let no_font = of_it.get("console") == Some(&Json::Bool(false));
        let (code, of_it) =
            if of_it.is_empty() || console && no_font { ("en", &self.english) } else { (code, &of_it) };
        self.words = Language::new(code, of_it, &self.english);
    }

    /// Returns the packages that a language needs, such as a font with its letters.
    pub fn packages_of(&self, code: &str) -> Vec<String> {
        let of_it = file(&self.folders, code);
        let all = of_it.get("packages").and_then(Json::as_array).into_iter().flatten();
        all.filter_map(|one| Some(one.as_str()?.into())).collect()
    }

    /// Returns a language's name in that language.
    pub fn name_of(&self, code: &str) -> String {
        file(&self.folders, code).get("name").and_then(Json::as_str).unwrap_or(code).into()
    }

    pub fn t(&self, key: &str, values: &[(&str, Say)]) -> String {
        self.words.t(key, values)
    }

    pub fn bold(&self, text: &str) -> String {
        if self.bold { format!("\x1b[1m{text}\x1b[0m") } else { text.into() }
    }

    pub fn heading(&self, number: usize, text: &str) {
        println!("\n{}", self.bold(&format!("{number}. {text}")));
    }

    pub fn line(&self, question: &str) -> String {
        terminal::line(question)
    }

    pub fn ask(&self, question: &str, otherwise: bool) -> bool {
        terminal::yes(&self.words, question, otherwise)
    }

    /// Asks a yes or no question. The answer "?" calls `more`, which shows more, and then the question comes
    /// again.
    pub fn ask_or_more(&self, question: &str, otherwise: bool, more: impl Fn()) -> bool {
        terminal::yes_or_more(&self.words, question, otherwise, more)
    }

    /// Lets the user choose any number of items, by typing the numbers to switch on or off. The chosen names
    /// are repeated on the question's own line, because that is the line a screen reader reads, and `[x]` is
    /// easy to miss by ear.
    pub fn many(&self, question: &str, items: &[Item], chosen: BTreeSet<String>) -> BTreeSet<String> {
        let mut chosen = chosen;
        let width = items.iter().map(|item| columns(&item.name)).max().unwrap_or(0);
        loop {
            for (n, item) in items.iter().enumerate() {
                let mark = if chosen.contains(&item.key) { "[x]" } else { "[ ]" };
                let line = format!("  {:2}  {mark} {}  {}", n + 1, padded(&item.name, width), item.note);
                println!("{}", fit(line.trim_end(), WIDTH));
            }
            let on = told_apart(items, &chosen);
            let on = match on.is_empty() {
                true => self.t("none_chosen", &[]),
                false => self.t("chosen", &[("names", on.join(", ").into())]),
            };
            let said = self.line(&format!("{question} {on} {}", self.t("numbers_to_switch_on_or_off", &[])));
            match said.to_lowercase().as_str() {
                "" => return chosen,
                "a" => chosen = items.iter().map(|item| item.key.clone()).collect(),
                "n" => chosen.clear(),
                said => {
                    for part in said.split([',', ' ']).filter(|part| !part.is_empty()) {
                        let item = part.parse::<usize>().ok().and_then(|n| items.get(n.checked_sub(1)?));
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

    /// Lets the user choose one item. Enter keeps the current one, `now`.
    pub fn one(&self, question: &str, items: &[Item], now: &str) -> String {
        for (n, item) in items.iter().enumerate() {
            let mark = if item.key == now { "→" } else { " " };
            println!("{}", format!("  {:2} {mark} {}  {}", n + 1, item.name, item.note).trim_end());
        }
        let name = items.iter().find(|item| item.key == now).map_or(now, |item| &item.name);
        let keep = self.t("a_number_enter_keep", &[("current", name.into())]);
        let chosen = terminal::number(&format!("{question} {keep}"), items.len());
        chosen.map_or_else(|| now.into(), |n| items[n].key.clone())
    }
}

fn file(folders: &Folders, code: &str) -> Object {
    let text = is_code(code).then(|| folders::read(&folders.language(code)).ok().flatten()).flatten();
    text.and_then(|text| config::object(&text).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_with_one_name_have_their_numbers() {
        let items = [("a", "Map"), ("b", "Map"), ("c", "Clock")].map(|(key, name)| Item::new(key, name, ""));
        let chosen = ["b", "c"].map(str::to_owned).into();
        assert_eq!(told_apart(&items, &chosen), ["Map (2)", "Clock"]);
    }
}
