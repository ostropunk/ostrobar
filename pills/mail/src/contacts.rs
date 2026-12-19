//! The people in the user's mail, for To and Cc: learned from the lists they've opened, those they write to first.

use crate::model::Person;
use ostrobar_pill::file;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// With more than this the least used go.
const KEPT: usize = 2_000;
/// Somebody the user writes to counts for so many they've got mail from.
pub const WRITTEN_TO: u32 = 3;
/// So many are suggested.
const SUGGESTED: usize = 6;
/// Nobody reads what's sent there.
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
    /// `own`: the user's address, which isn't one of them.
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
        if self.all.len() > KEPT {
            let mut used: Vec<_> = self.all.values().map(|one| one.n).collect();
            used.sort_unstable_by(|a, b| b.cmp(a));
            let least = used[KEPT * 9 / 10];
            self.all.retain(|_, one| one.n > least);
        }
        file::keep(&self.file, &self.all);
    }

    pub fn forget(&mut self) {
        self.all.clear();
        if let Err(e) = fs::remove_file(&self.file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("{}: can't be removed: {e}", self.file.display());
        }
    }

    /// Those that what's typed may be the start of, the most used first.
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
        all.sort_by(|(a, x), (b, y)| y.n.cmp(&x.n).then_with(|| a.cmp(b)));
        let person = |(addr, one): (&String, &One)| Person { name: one.name.clone(), addr: addr.clone() };
        all.into_iter().take(SUGGESTED).map(person).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, addr: &str) -> Person {
        Person { name: name.into(), addr: addr.into() }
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
