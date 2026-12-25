//! Remembers what other pills and automations have set in a pill, and what comes back when they withdraw it.

use crate::file;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::BTreeMap, path::PathBuf};

/// The values that are held by what others have sent, with the newest last. They are saved in a file, because
/// they still hold after a restart.
#[derive(Debug)]
pub struct TemporaryValues<T> {
    file: PathBuf,
    values: Vec<TemporaryValue<T>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TemporaryValue<T> {
    /// The id of the parcel that set the value.
    id: String,
    before: T,
    set: T,
}

/// What the file can look like.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedForm<T> {
    List(Vec<TemporaryValue<T>>),
    /// An older form: by the id, the value from before and the one that was set.
    Pairs(BTreeMap<String, (T, T)>),
    /// The same, but without the value that was set.
    Before(BTreeMap<String, T>),
}

impl<T> Default for SavedForm<T> {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl<T: Clone + Serialize + DeserializeOwned> TemporaryValues<T> {
    pub fn read(file: PathBuf) -> Self {
        let to_shared_value = |(id, (before, set)): (String, (T, T))| TemporaryValue { id, before, set };
        let values = match file::read(&file) {
            SavedForm::List(values) => values,
            SavedForm::Pairs(pairs) => pairs.into_iter().map(to_shared_value).collect(),
            // The value that was set isn't known. The pill that saved this doesn't ask for it.
            SavedForm::Before(values_before) => values_before
                .into_iter()
                .map(|(id, before)| to_shared_value((id, (before.clone(), before))))
                .collect(),
        };
        Self { file, values }
    }

    /// Adds a value that a parcel sets. `current_value` is the value until then.
    pub fn set(&mut self, id: String, current_value: T, new_value: T) {
        // A parcel can be sent again with a new value. What was there before its first value still comes back.
        let value_before = self.remove(&id).unwrap_or(current_value);
        self.values.push(TemporaryValue { id, before: value_before, set: new_value });
        self.save();
    }

    /// Removes the value of a parcel. Returns the value that should be used instead, or None if nothing
    /// changes, because a newer parcel has set another value since.
    pub fn withdraw(&mut self, id: &str) -> Option<T> {
        if !self.contains(id) {
            return None;
        }
        let value_before = self.remove(id);
        self.save();
        value_before
    }

    pub fn contains(&self, id: &str) -> bool {
        self.values.iter().any(|value| value.id == id)
    }

    /// The value that was set last.
    pub fn latest(&self) -> Option<&T> {
        self.values.last().map(|value| &value.set)
    }

    fn remove(&mut self, id: &str) -> Option<T> {
        let index = self.values.iter().position(|value| value.id == id)?;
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
        let mut temporary_values = TemporaryValues::read(file.clone());
        temporary_values.set("z".into(), 50, 30);
        temporary_values.set("a".into(), 30, 80);
        let mut temporary_values = TemporaryValues::<i32>::read(file);
        assert_eq!(temporary_values.latest(), Some(&80), "the newest, whatever the ids are");
        assert_eq!(temporary_values.withdraw("z"), None, "the newer one still holds");
        assert!(!temporary_values.contains("z"));
        assert_eq!(temporary_values.withdraw("a"), Some(50), "not 30, which was withdrawn");
        assert_eq!(temporary_values.withdraw("a"), None);

        temporary_values.set("a".into(), 50, 30);
        temporary_values.set("a".into(), 30, 20);
        assert_eq!(temporary_values.withdraw("a"), Some(50), "sent twice");
        _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn files_from_before() {
        let folder = std::env::temp_dir().join(format!("ostrobar-held-before-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("held.json");
        std::fs::write(&file, r#"{ "a": ["", "dark"] }"#).expect("a file");
        let mut temporary_values = TemporaryValues::<String>::read(file.clone());
        assert_eq!(temporary_values.latest().map(String::as_str), Some("dark"));
        assert_eq!(temporary_values.withdraw("a").as_deref(), Some(""));
        std::fs::write(&file, r#"{ "a": 55.0 }"#).expect("a file");
        assert_eq!(TemporaryValues::<f64>::read(file).withdraw("a"), Some(55.0));
        _ = std::fs::remove_dir_all(folder);
    }
}
