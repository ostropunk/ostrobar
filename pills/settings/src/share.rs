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

/// A picture that was sent, the theme it is for, and in `before` the user's own picture that it replaced.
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

    /// Returns the record of a new picture for the current theme. If the same id is sent again, `before` is
    /// still the picture from before the first time.
    pub fn new_one(&self, id: &str, path: String, got: &Got) -> Shared {
        let theme = got.theme.name.clone();
        let before = match self.sent.get(id).filter(|sent| sent.theme == theme) {
            Some(sent) => sent.before.clone(),
            None => got.picture_of(&theme),
        };
        Shared { theme, path, before }
    }

    /// Adds a picture, and forgets those that have been replaced since.
    pub fn put(&mut self, id: String, shared: Shared, got: &Got) {
        self.sent.retain(|_, sent| sent.is_shown(got));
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
        let sent = self.sent.remove(id)?;
        file::keep(&self.file, &self.sent);
        sent.is_shown(got).then(|| got.pictures_at(&sent.theme, sent.before.as_deref().unwrap_or_default()))
    }
}

impl Shared {
    pub fn pictures(&self, got: &Got) -> Json {
        got.pictures_at(&self.theme, &self.path)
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
