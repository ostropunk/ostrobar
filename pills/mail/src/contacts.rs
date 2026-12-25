//! The people in the user's mail, who are suggested in To and Cc. They are collected from the lists of mail
//! that the user has opened. People that the user writes to count for more.

use crate::model::Person;
use ostrobar_pill::file;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// The most people that are saved.
const MAX_CONTACTS: usize = 2_000;
/// How many are left when there were too many. It is less than [`MAX_CONTACTS`], so that it isn't done every time.
const CONTACTS_AFTER_CLEANUP: usize = MAX_CONTACTS * 9 / 10;
/// How much writing to somebody counts, compared to 1 for being named in a mail.
pub const WRITTEN_TO_WEIGHT: u32 = 3;
/// The most people that are suggested.
const MAX_SUGGESTIONS: usize = 6;
/// Addresses that contain these are skipped, because nobody reads what is sent to them.
const NO_REPLY_WORDS: [&str; 2] = ["noreply", "no-reply"];

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Contact {
    name: String,
    use_count: u32,
}

#[derive(Debug, Default)]
pub struct Contacts {
    file: PathBuf,
    own_address: String,
    by_address: HashMap<String, Contact>,
    has_changed: bool,
}

impl Contacts {
    /// Reads the saved people. `own_address` is the user's address, which is never added.
    pub fn read(folder: &Path, own_address: &str) -> Self {
        let file = folder.join("contacts.json");
        Self { by_address: file::read(&file), file, own_address: own_address.into(), has_changed: false }
    }

    pub fn add_people(&mut self, people: &[Person], weight: u32) {
        for person in people {
            let address = person.address.to_lowercase();
            if address == self.own_address || NO_REPLY_WORDS.iter().any(|word| address.contains(word)) {
                continue;
            }
            let contact = self.by_address.entry(address).or_default();
            contact.use_count = contact.use_count.saturating_add(weight);
            if !person.name.is_empty() {
                contact.name.clone_from(&person.name);
            }
            self.has_changed = true;
        }
    }

    pub fn save_if_changed(&mut self) {
        if !std::mem::take(&mut self.has_changed) {
            return;
        }
        self.remove_least_used();
        file::save(&self.file, &self.by_address);
    }

    /// If there are too many people, removes the least used until [`CONTACTS_AFTER_CLEANUP`] remain. Many may have been used equally
    /// little, so the people are counted, and not everyone below some limit is removed.
    fn remove_least_used(&mut self) {
        if self.by_address.len() <= MAX_CONTACTS {
            return;
        }
        let mut contacts: Vec<_> = self.by_address.drain().collect();
        contacts.sort_unstable_by(|(a, x), (b, y)| compare_by_use((a, x), (b, y)));
        contacts.truncate(CONTACTS_AFTER_CLEANUP);
        self.by_address = contacts.into_iter().collect();
    }

    pub fn forget_all(&mut self) {
        self.by_address.clear();
        if let Err(e) = fs::remove_file(&self.file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("{}: can't be removed: {e}", self.file.display());
        }
    }

    /// Returns the people whose name or address matches what the user has typed, with the most used first.
    pub fn suggest_people(&self, typed_text: &str) -> Vec<Person> {
        let typed_text = typed_text.trim().to_lowercase();
        if typed_text.chars().count() < 2 {
            return Vec::new();
        }
        let is_match = |address: &str, name: &str| {
            let name = name.to_lowercase();
            address.contains(&typed_text)
                || name.starts_with(&typed_text)
                || name.split_whitespace().any(|w| w.starts_with(&typed_text))
        };
        let mut matches: Vec<_> =
            self.by_address.iter().filter(|(address, contact)| is_match(address, &contact.name)).collect();
        matches.sort_by(|a, b| compare_by_use(*a, *b));
        let to_person = |(address, contact): (&String, &Contact)| Person {
            name: contact.name.clone(),
            address: address.clone(),
        };
        matches.into_iter().take(MAX_SUGGESTIONS).map(to_person).collect()
    }
}

/// Puts the most used people first, and those used equally much in the order of their addresses.
fn compare_by_use((a, x): (&String, &Contact), (b, y): (&String, &Contact)) -> Ordering {
    y.use_count.cmp(&x.use_count).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, addr: &str) -> Person {
        Person { name: name.into(), address: addr.into() }
    }

    #[test]
    fn some_stay_when_all_are_used_equally_little() {
        let mut contacts = Contacts::default();
        let people: Vec<_> = (0..MAX_CONTACTS).map(|i| person("", &format!("{i}@example.org"))).collect();
        contacts.add_people(&people, 1);
        contacts.remove_least_used();
        assert_eq!(contacts.by_address.len(), MAX_CONTACTS, "there is room for them all");
        contacts.add_people(&[person("", "zoe@example.org")], WRITTEN_TO_WEIGHT);
        contacts.remove_least_used();
        assert_eq!(contacts.by_address.len(), CONTACTS_AFTER_CLEANUP);
        assert!(contacts.by_address.contains_key("zoe@example.org"), "the most used stays");
    }

    #[test]
    fn those_used_most_come_first() {
        let mut contacts = Contacts { own_address: "me@example.org".into(), ..Contacts::default() };
        contacts.add_people(&[person("Ada Made-up", "ada@example.org"), person("", "ME@example.org")], 1);
        contacts.add_people(
            &[person("Adam", "Adam@example.org"), person("", "noreply@example.org")],
            WRITTEN_TO_WEIGHT,
        );
        let suggested_addresses = |typed_text: &str| {
            contacts.suggest_people(typed_text).iter().map(|p| p.address.clone()).collect::<Vec<_>>()
        };
        assert_eq!(suggested_addresses("ad"), ["adam@example.org", "ada@example.org"]);
        assert_eq!(suggested_addresses("made"), ["ada@example.org"]);
        assert!(
            suggested_addresses("a").is_empty()
                && suggested_addresses("me@").is_empty()
                && suggested_addresses("nore").is_empty()
        );
    }
}
