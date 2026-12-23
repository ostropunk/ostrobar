//! Receives a picture from another pill and makes it the wallpaper of the current theme. If it is taken back,
//! the picture from before returns.

use crate::Got;
use ostrobar_pill::file;
use ostrobar_protocol::message::{ParcelState, Receiver};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{collections::BTreeMap, path::Path, path::PathBuf};

pub const RECEIVER: &str = "settings.wallpaper";
/// The file types that can be a wallpaper.
const KINDS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "jxl", "bmp", "avif"];

pub fn receiver(label: String) -> Receiver {
    Receiver {
        id: RECEIVER.into(),
        types: vec!["picture".into()],
        questions: Vec::new(),
        label,
        icon: "image".into(),
        shows: false,
    }
}

/// What another pill has sent, with one path per line. Only a single picture can be the wallpaper.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    One(String),
    Many,
    No,
}

impl Sent {
    pub fn read(data: &str) -> Self {
        let mut all = data.lines().map(str::trim).filter(|line| !line.is_empty());
        match (all.next(), all.next()) {
            (Some(path), None) if is_picture(Path::new(path)) => Self::One(path.into()),
            (Some(_), Some(_)) => Self::Many,
            _ => Self::No,
        }
    }
}

fn is_picture(path: &Path) -> bool {
    let kind = path.extension().and_then(|end| end.to_str()).unwrap_or_default().to_lowercase();
    path.is_absolute() && KINDS.contains(&kind.as_str()) && path.is_file()
}

/// A picture that was sent, the theme it is for, and in `before` the picture that it replaced.
/// That is the user's own, or one that was sent earlier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    theme: String,
    path: String,
    before: Option<String>,
}

/// The pictures that have been received, by the id they were sent with. They are saved in `file`.
#[derive(Debug, Default)]
pub struct Ledger {
    file: PathBuf,
    sent: BTreeMap<String, Shared>,
}

impl Ledger {
    pub fn read(file: PathBuf) -> Self {
        Self { sent: file::read(&file), file }
    }

    /// Returns the record of a new picture for the current theme. If the same id is sent again while its
    /// picture is shown, `before` is still the picture from before the first time.
    pub fn new_one(&self, id: &str, path: String, got: &Got) -> Shared {
        let theme = got.theme.name.clone();
        let before = match self.sent.get(id).filter(|sent| sent.theme == theme && sent.is_shown(got)) {
            Some(sent) => sent.before.clone(),
            None => got.picture_of(&theme),
        };
        Shared { theme, path, before }
    }

    /// Adds a picture. Forgets those that are neither shown nor come back when a newer one is taken back.
    pub fn put(&mut self, id: String, shared: Shared, got: &Got) {
        self.remove(&id);
        let mut all: Vec<_> = self.sent.values().cloned().collect();
        all.push(shared.clone());
        self.sent.retain(|_, sent| sent.is_shown(got) || all.iter().any(|newer| newer.replaced(sent)));
        self.sent.insert(id, shared);
        file::keep(&self.file, &self.sent);
    }

    pub fn state(&self, id: &str, got: &Got) -> ParcelState {
        match self.sent.get(id) {
            Some(sent) if sent.is_shown(got) => ParcelState::Active,
            Some(_) => ParcelState::Gone,
            None => ParcelState::Unknown,
        }
    }

    /// Removes a picture. Returns the pictures without it, for the config, or None if it is no longer in use.
    pub fn take_back(&mut self, id: &str, got: &Got) -> Option<Json> {
        let (sent, is_replaced) = self.remove(id)?;
        file::keep(&self.file, &self.sent);
        let ends = !is_replaced && sent.is_shown(got);
        ends.then(|| got.pictures_at(&sent.theme, sent.before.as_deref().unwrap_or_default()))
    }

    /// Removes a picture, and returns whether a newer one had replaced it. The newer one must not bring it
    /// back, so it gets the picture from before both.
    fn remove(&mut self, id: &str) -> Option<(Shared, bool)> {
        let gone = self.sent.remove(id)?;
        let mut is_replaced = false;
        for newer in self.sent.values_mut().filter(|sent| sent.replaced(&gone)) {
            newer.before.clone_from(&gone.before);
            is_replaced = true;
        }
        Some((gone, is_replaced))
    }
}

impl Shared {
    pub fn pictures(&self, got: &Got) -> Json {
        got.pictures_at(&self.theme, &self.path)
    }

    /// Whether the other picture was the wallpaper when this one came.
    fn replaced(&self, other: &Self) -> bool {
        self.theme == other.theme && self.before.as_ref() == Some(&other.path)
    }

    fn is_shown(&self, got: &Got) -> bool {
        got.picture_of(&self.theme).as_deref() == Some(&self.path)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    fn got(pictures: &Json) -> Got {
        let settings = json!({ "wallpaper": { "pictures": pictures } });
        serde_json::from_value(
            json!({ "settings": settings, "theme": { "name": "nord/dark", "light": false } }),
        )
        .unwrap()
    }

    #[test]
    fn the_one_before_comes_back() {
        let folder = std::env::temp_dir().join(format!("ostrobar-wallpaper-{}", std::process::id()));
        let mut ledger = Ledger::read(folder.join("shared.json"));
        let mut now = got(&json!({ "nord/dark": "old", "default": "d" }));
        for path in ["a", "b"] {
            let shared = ledger.new_one("x:1", path.into(), &now);
            let pictures = shared.pictures(&now);
            assert_eq!(pictures, json!({ "nord/dark": path, "default": "d" }));
            now = got(&pictures);
            ledger.put("x:1".into(), shared, &now);
        }
        assert_eq!(ledger.state("x:1", &now), ParcelState::Active);
        let mut kept = Ledger::read(folder.join("shared.json"));
        assert_eq!(kept.take_back("x:1", &now), Some(json!({ "nord/dark": "old", "default": "d" })));
        assert_eq!(kept.state("x:1", &now), ParcelState::Unknown);
        // The user has chosen another picture since.
        let other = got(&json!({ "nord/dark": "mine" }));
        assert_eq!(ledger.state("x:1", &other), ParcelState::Gone);
        assert_eq!(ledger.take_back("x:1", &other), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Sends the pictures one after the other, each with its name as the id, and returns the ledger and what
    /// is shown in the end.
    fn sent(file: &str, all: &[&str]) -> (Ledger, Got) {
        let mut ledger = Ledger::read(std::env::temp_dir().join(format!("{file}-{}", std::process::id())));
        let mut now = got(&json!({ "nord/dark": "mine" }));
        for id in all {
            let shared = ledger.new_one(id, format!("{id}.png"), &now);
            let next = got(&shared.pictures(&now));
            // The pill hears what is shown only after it has added the picture.
            ledger.put((*id).into(), shared, &now);
            now = next;
        }
        (ledger, now)
    }

    #[test]
    fn a_picture_that_was_taken_back_stays_away() {
        let mine = Some(json!({ "nord/dark": "mine" }));
        let (mut ledger, now) = sent("ostrobar-older-first", &["z", "k", "a"]);
        assert_eq!(ledger.take_back("k", &now), None, "the newest is still shown");
        assert_eq!(ledger.take_back("z", &now), None);
        assert_eq!(ledger.take_back("a", &now), mine);
        std::fs::remove_file(&ledger.file).unwrap();

        let (mut ledger, now) = sent("ostrobar-newer-first", &["z", "a"]);
        let first = ledger.take_back("a", &now).unwrap();
        assert_eq!(first, json!({ "nord/dark": "z.png" }), "the older one still holds");
        assert_eq!(ledger.take_back("z", &got(&first)), mine);
        std::fs::remove_file(&ledger.file).unwrap();
    }

    #[test]
    fn only_one_picture() {
        let file = std::env::temp_dir().join(format!("ostrobar-one-{}.PNG", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        assert_eq!(Sent::read(&format!("{path}\n")), Sent::One(path.into()));
        assert_eq!(Sent::read(&format!("{path}\n{path}")), Sent::Many);
        std::fs::remove_file(&file).unwrap();
        for no in [path, "", "a.png", "/etc/passwd"] {
            assert_eq!(Sent::read(no), Sent::No, "{no}");
        }
    }
}
