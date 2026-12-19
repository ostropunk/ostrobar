//! Questions in the terminal, with the words in the user's language. Enter takes what's there; so does the end of the input.

use crate::wide::{columns, fit, padded};
use ostrobar_core::{
    Object, config, folders,
    folders::Folders,
    language::{Language, is_code},
    problem::Say,
};
use serde_json::Value as Json;
use std::{
    collections::BTreeSet,
    io::{self, BufRead, IsTerminal, Write},
};

/// Its line in a list, before it's cut.
const WIDTH: usize = 100;

pub struct Asker {
    pub words: Language,
    english: Object,
    folders: Folders,
    bold: bool,
}

/// One to choose, by its key.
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

    /// From now on in that language: English on a text console whose font hasn't its letters.
    pub fn speak(&mut self, code: &str) {
        let of_it = file(&self.folders, code);
        let console = std::env::var("TERM").is_ok_and(|term| term == "linux");
        let no_font = of_it.get("console") == Some(&Json::Bool(false));
        let (code, of_it) =
            if of_it.is_empty() || console && no_font { ("en", &self.english) } else { (code, &of_it) };
        self.words = Language::new(code, of_it, &self.english);
    }

    /// The packages a language needs (a font with its letters).
    pub fn packages_of(&self, code: &str) -> Vec<String> {
        let of_it = file(&self.folders, code);
        let all = of_it.get("packages").and_then(Json::as_array).into_iter().flatten();
        all.filter_map(|one| Some(one.as_str()?.into())).collect()
    }

    /// A language's own name.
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
        print!("{question}");
        // (a terminal that's gone: the question can't be answered either)
        _ = io::stdout().flush();
        let mut line = String::new();
        match io::stdin().lock().read_line(&mut line) {
            Ok(0) | Err(_) => println!(),
            Ok(_) => {}
        }
        line.trim().into()
    }

    /// Yes or no, as the language's hint has them ("[J/n]"); "y" does for yes too.
    pub fn ask(&self, question: &str, otherwise: bool) -> bool {
        let hint = self.t(if otherwise { "hint_yes" } else { "hint_no" }, &[]);
        let mut letters = hint.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase);
        let (yes, no) = (letters.next().unwrap_or('y'), letters.next().unwrap_or('n'));
        loop {
            let said = self.line(&format!("{question} {hint} ")).to_lowercase();
            match said.chars().next() {
                None => return otherwise,
                Some(c) if c == no => return false,
                Some(c) if c == yes || c == 'y' => return true,
                Some(_) => {}
            }
        }
    }

    /// Numbers switch them on and off. What's chosen is said in the question's own line, as that's what a screen reader
    /// reads: "[x]" is easily missed by ear.
    pub fn many(&self, question: &str, items: &[Item], chosen: BTreeSet<String>) -> BTreeSet<String> {
        let mut chosen = chosen;
        let width = items.iter().map(|item| columns(&item.name)).max().unwrap_or(0);
        loop {
            for (n, item) in items.iter().enumerate() {
                let mark = if chosen.contains(&item.key) { "[x]" } else { "[ ]" };
                let line = format!("  {:2}  {mark} {}  {}", n + 1, padded(&item.name, width), item.note);
                println!("{}", fit(line.trim_end(), WIDTH));
            }
            let on: Vec<_> =
                items.iter().filter(|i| chosen.contains(&i.key)).map(|i| i.name.as_str()).collect();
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

    /// One of them; Enter keeps the one there.
    pub fn one(&self, question: &str, items: &[Item], now: &str) -> String {
        for (n, item) in items.iter().enumerate() {
            let mark = if item.key == now { "→" } else { " " };
            println!("{}", format!("  {:2} {mark} {}  {}", n + 1, item.name, item.note).trim_end());
        }
        let name = items.iter().find(|item| item.key == now).map_or(now, |item| &item.name);
        let keep = self.t("a_number_enter_keep", &[("current", name.into())]);
        loop {
            let said = self.line(&format!("{question} {keep}"));
            if said.is_empty() {
                return now.into();
            }
            if let Some(item) = said.parse::<usize>().ok().and_then(|n| items.get(n.checked_sub(1)?)) {
                return item.key.clone();
            }
        }
    }
}

fn file(folders: &Folders, code: &str) -> Object {
    let text = is_code(code).then(|| folders::read(&folders.language(code)).ok().flatten()).flatten();
    text.and_then(|text| config::object(&text).ok()).unwrap_or_default()
}
