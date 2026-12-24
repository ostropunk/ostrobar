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
const KEPT: usize = 2_000;
/// How many are left when there were too many. It is less than [`KEPT`], so that it isn't done every time.
const LEFT: usize = KEPT * 9 / 10;
/// How much writing to somebody counts, compared to 1 for being named in a mail.
pub const WRITTEN_TO: u32 = 3;
/// The most people that are suggested.
const SUGGESTED: usize = 6;
/// Addresses that contain these are skipped, because nobody reads what is sent to them.
const NOBODY: [&str; 2] = ["noreply", "no-reply"];

#[derive(Debug, Default, Serialize, Deserialize)]
struct One {
    name: String,
    n: u32,
}

#[derive(Debug, Default)]
pub struct Contacts {
    file: PathBuf,
    own: String,
    all: HashMap<String, One>,
    changed: bool,
}

impl Contacts {
    /// Reads the saved people. `own` is the user's address, which is never added.
    pub fn read(folder: &Path, own: &str) -> Self {
        let file = folder.join("contacts.json");
        Self { all: file::read(&file), file, own: own.into(), changed: false }
    }

    pub fn learn(&mut self, people: &[Person], weight: u32) {
        for one in people {
            let addr = one.addr.to_lowercase();
            if addr == self.own || NOBODY.iter().any(|nobody| addr.contains(nobody)) {
                continue;
            }
            let known = self.all.entry(addr).or_default();
            known.n = known.n.saturating_add(weight);
            if !one.name.is_empty() {
                known.name.clone_from(&one.name);
            }
            self.changed = true;
        }
    }

    pub fn keep(&mut self) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        self.make_room();
        file::save(&self.file, &self.all);
    }

    /// If there are too many people, removes the least used until [`LEFT`] remain. Many may have been used equally
    /// little, so the people are counted, and not everyone below some limit is removed.
    fn make_room(&mut self) {
        if self.all.len() <= KEPT {
            return;
        }
        let mut all: Vec<_> = self.all.drain().collect();
        all.sort_unstable_by(|(a, x), (b, y)| most_used((a, x), (b, y)));
        all.truncate(LEFT);
        self.all = all.into_iter().collect();
    }

    pub fn forget(&mut self) {
        self.all.clear();
        if let Err(e) = fs::remove_file(&self.file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("{}: can't be removed: {e}", self.file.display());
        }
    }

    /// Returns the people whose name or address matches what the user has typed, with the most used first.
    pub fn like(&self, typed: &str) -> Vec<Person> {
        let typed = typed.trim().to_lowercase();
        if typed.chars().count() < 2 {
            return Vec::new();
        }
        let fits = |addr: &str, name: &str| {
            let name = name.to_lowercase();
            addr.contains(&typed)
                || name.starts_with(&typed)
                || name.split_whitespace().any(|w| w.starts_with(&typed))
        };
        let mut all: Vec<_> = self.all.iter().filter(|(addr, one)| fits(addr, &one.name)).collect();
        all.sort_by(|a, b| most_used(*a, *b));
        let person = |(addr, one): (&String, &One)| Person { name: one.name.clone(), addr: addr.clone() };
        all.into_iter().take(SUGGESTED).map(person).collect()
    }
}

/// Puts the most used people first, and those used equally much in the order of their addresses.
fn most_used((a, x): (&String, &One), (b, y): (&String, &One)) -> Ordering {
    y.n.cmp(&x.n).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, addr: &str) -> Person {
        Person { name: name.into(), addr: addr.into() }
    }

    #[test]
    fn some_stay_when_all_are_used_equally_little() {
        let mut contacts = Contacts::default();
        let all: Vec<_> = (0..KEPT).map(|i| person("", &format!("{i}@example.org"))).collect();
        contacts.learn(&all, 1);
        contacts.make_room();
        assert_eq!(contacts.all.len(), KEPT, "there is room for them all");
        contacts.learn(&[person("", "zoe@example.org")], WRITTEN_TO);
        contacts.make_room();
        assert_eq!(contacts.all.len(), LEFT);
        assert!(contacts.all.contains_key("zoe@example.org"), "the most used stays");
    }

    #[test]
    fn those_used_most_come_first() {
        let mut contacts = Contacts { own: "me@example.org".into(), ..Contacts::default() };
        contacts.learn(&[person("Ada Made-up", "ada@example.org"), person("", "ME@example.org")], 1);
        contacts.learn(&[person("Adam", "Adam@example.org"), person("", "noreply@example.org")], WRITTEN_TO);
        let who = |typed: &str| contacts.like(typed).iter().map(|p| p.addr.clone()).collect::<Vec<_>>();
        assert_eq!(who("ad"), ["adam@example.org", "ada@example.org"]);
        assert_eq!(who("made"), ["ada@example.org"]);
        assert!(who("a").is_empty() && who("me@").is_empty() && who("nore").is_empty());
    }
}
