//! Remembers what other pills and automations have set in a pill, and what comes back when they withdraw it.

use crate::file;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::BTreeMap, path::PathBuf};

/// The values that are held by what others have sent, with the newest last. They are saved in a file, because
/// they still hold after a restart.
#[derive(Debug)]
pub struct SharedValues<T> {
    file: PathBuf,
    values: Vec<SharedValue<T>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SharedValue<T> {
    /// The id of the parcel that set the value.
    id: String,
    before: T,
    set: T,
}

/// What the file can look like.
#[derive(Deserialize)]
#[serde(untagged)]
enum Saved<T> {
    List(Vec<SharedValue<T>>),
    /// An older form: by the id, the value from before and the one that was set.
    Pairs(BTreeMap<String, (T, T)>),
    /// The same, but without the value that was set.
    Before(BTreeMap<String, T>),
}

impl<T> Default for Saved<T> {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl<T: Clone + Serialize + DeserializeOwned> SharedValues<T> {
    pub fn read(file: PathBuf) -> Self {
        let shared_value = |(id, (before, set)): (String, (T, T))| SharedValue { id, before, set };
        let values = match file::read(&file) {
            Saved::List(all) => all,
            Saved::Pairs(all) => all.into_iter().map(shared_value).collect(),
            // The value that was set isn't known. The pill that saved this doesn't ask for it.
            Saved::Before(all) => {
                all.into_iter().map(|(id, before)| shared_value((id, (before.clone(), before)))).collect()
            }
        };
        Self { file, values }
    }

    /// Adds a value that a parcel sets. `now` is the value until then.
    pub fn set(&mut self, id: String, current: T, set: T) {
        // A parcel can be sent again with a new value. What was there before its first value still comes back.
        let before = self.remove(&id).unwrap_or(current);
        self.values.push(SharedValue { id, before, set });
        self.save();
    }

    /// Removes the value of a parcel. Returns the value that should be used instead, or None if nothing
    /// changes, because a newer parcel has set another value since.
    pub fn withdraw(&mut self, id: &str) -> Option<T> {
        if !self.contains(id) {
            return None;
        }
        let before = self.remove(id);
        self.save();
        before
    }

    pub fn contains(&self, id: &str) -> bool {
        self.values.iter().any(|one| one.id == id)
    }

    /// The value that was set last.
    pub fn latest(&self) -> Option<&T> {
        self.values.last().map(|one| &one.set)
    }

    fn remove(&mut self, id: &str) -> Option<T> {
        let index = self.values.iter().position(|one| one.id == id)?;
        let removed = self.values.remove(index);
        match self.values.get_mut(index) {
            // The newer one must not bring back a value that no longer holds.
            Some(newer) => {
                newer.before = removed.before;
                None
            }
            None => Some(removed.before),
        }
    }

    fn save(&self) {
        file::save(&self.file, &self.values);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_one_comes_back() {
        let folder = std::env::temp_dir().join(format!("ostrobar-held-{}", std::process::id()));
        let file = folder.join("held.json");
        let mut held = SharedValues::read(file.clone());
        held.set("z".into(), 50, 30);
        held.set("a".into(), 30, 80);
        let mut held = SharedValues::<i32>::read(file);
        assert_eq!(held.latest(), Some(&80), "the newest, whatever the ids are");
        assert_eq!(held.withdraw("z"), None, "the newer one still holds");
        assert!(!held.contains("z"));
        assert_eq!(held.withdraw("a"), Some(50), "not 30, which was withdrawn");
        assert_eq!(held.withdraw("a"), None);

        held.set("a".into(), 50, 30);
        held.set("a".into(), 30, 20);
        assert_eq!(held.withdraw("a"), Some(50), "sent twice");
        _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn files_from_before() {
        let folder = std::env::temp_dir().join(format!("ostrobar-held-before-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("held.json");
        std::fs::write(&file, r#"{ "a": ["", "dark"] }"#).expect("a file");
        let mut held = SharedValues::<String>::read(file.clone());
        assert_eq!(held.latest().map(String::as_str), Some("dark"));
        assert_eq!(held.withdraw("a").as_deref(), Some(""));
        std::fs::write(&file, r#"{ "a": 55.0 }"#).expect("a file");
        assert_eq!(SharedValues::<f64>::read(file).withdraw("a"), Some(55.0));
        _ = std::fs::remove_dir_all(folder);
    }
}
