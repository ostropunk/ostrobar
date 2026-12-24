//! Receives a picture from another pill and makes it the wallpaper of the current theme. If it is taken back,
//! the picture from before returns.

use crate::BarState;
use ostrobar_pill::file;
use ostrobar_protocol::message::{ParcelState, Receiver};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{collections::BTreeMap, path::Path, path::PathBuf};

pub const RECEIVER_ID: &str = "settings.wallpaper";
/// The file types that can be a wallpaper.
const PICTURE_TYPES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "jxl", "bmp", "avif"];

pub fn wallpaper_receiver(label: String) -> Receiver {
    Receiver {
        id: RECEIVER_ID.into(),
        types: vec!["picture".into()],
        questions: Vec::new(),
        label,
        icon: "image".into(),
        shows: false,
    }
}

/// What another pill has sent, with one path per line. Only a single picture can be the wallpaper.
#[derive(Debug, PartialEq, Eq)]
pub enum SentPictures {
    One(String),
    Many,
    Invalid,
}

impl SentPictures {
    pub fn read(data: &str) -> Self {
        let mut paths = data.lines().map(str::trim).filter(|line| !line.is_empty());
        match (paths.next(), paths.next()) {
            (Some(path), None) if is_picture(Path::new(path)) => Self::One(path.into()),
            (Some(_), Some(_)) => Self::Many,
            _ => Self::Invalid,
        }
    }
}

fn is_picture(path: &Path) -> bool {
    let file_type =
        path.extension().and_then(|extension| extension.to_str()).unwrap_or_default().to_lowercase();
    path.is_absolute() && PICTURE_TYPES.contains(&file_type.as_str()) && path.is_file()
}

/// A picture that was sent, the theme it is for, and in `before` the picture that it replaced.
/// That is the user's own, or one that was sent earlier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceivedPicture {
    theme: String,
    path: String,
    before: Option<String>,
}

/// The pictures that have been received, by the id they were sent with. They are saved in `file`.
#[derive(Debug, Default)]
pub struct ReceivedPictures {
    file: PathBuf,
    pictures: BTreeMap<String, ReceivedPicture>,
}

impl ReceivedPictures {
    pub fn read(file: PathBuf) -> Self {
        Self { pictures: file::read(&file), file }
    }

    /// Returns the record of a new picture for the current theme. If the same id is sent again while its
    /// picture is shown, `before` is still the picture from before the first time.
    pub fn new_picture(&self, id: &str, path: String, bar_state: &BarState) -> ReceivedPicture {
        let theme = bar_state.theme.name.clone();
        let before = match self
            .pictures
            .get(id)
            .filter(|picture| picture.theme == theme && picture.is_shown(bar_state))
        {
            Some(picture) => picture.before.clone(),
            None => bar_state.picture_for_theme(&theme),
        };
        ReceivedPicture { theme, path, before }
    }

    /// Adds a picture. Forgets those that are neither shown nor come back when a newer one is taken back.
    pub fn add(&mut self, id: String, picture: ReceivedPicture, bar_state: &BarState) {
        self.remove(&id);
        let mut remaining_pictures: Vec<_> = self.pictures.values().cloned().collect();
        remaining_pictures.push(picture.clone());
        self.pictures.retain(|_, older| {
            older.is_shown(bar_state) || remaining_pictures.iter().any(|newer| newer.has_replaced(older))
        });
        self.pictures.insert(id, picture);
        file::save(&self.file, &self.pictures);
    }

    pub fn parcel_state(&self, id: &str, bar_state: &BarState) -> ParcelState {
        match self.pictures.get(id) {
            Some(picture) if picture.is_shown(bar_state) => ParcelState::Active,
            Some(_) => ParcelState::Gone,
            None => ParcelState::Unknown,
        }
    }

    /// Removes a picture. Returns the pictures without it, for the config, or None if it is no longer in use.
    pub fn take_back(&mut self, id: &str, bar_state: &BarState) -> Option<Json> {
        let (picture, is_replaced) = self.remove(id)?;
        file::save(&self.file, &self.pictures);
        let is_in_use = !is_replaced && picture.is_shown(bar_state);
        is_in_use.then(|| {
            bar_state.pictures_with_entry(&picture.theme, picture.before.as_deref().unwrap_or_default())
        })
    }

    /// Removes a picture, and returns whether a newer one had replaced it. The newer one must not bring it
    /// back, so it gets the picture from before both.
    fn remove(&mut self, id: &str) -> Option<(ReceivedPicture, bool)> {
        let removed_picture = self.pictures.remove(id)?;
        let mut is_replaced = false;
        for newer in self.pictures.values_mut().filter(|picture| picture.has_replaced(&removed_picture)) {
            newer.before.clone_from(&removed_picture.before);
            is_replaced = true;
        }
        Some((removed_picture, is_replaced))
    }
}

impl ReceivedPicture {
    pub fn theme_pictures(&self, bar_state: &BarState) -> Json {
        bar_state.pictures_with_entry(&self.theme, &self.path)
    }

    /// Whether the other picture was the wallpaper when this one came.
    fn has_replaced(&self, other: &Self) -> bool {
        self.theme == other.theme && self.before.as_ref() == Some(&other.path)
    }

    fn is_shown(&self, bar_state: &BarState) -> bool {
        bar_state.picture_for_theme(&self.theme).as_deref() == Some(&self.path)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    fn new_bar_state(pictures: &Json) -> BarState {
        let settings = json!({ "wallpaper": { "pictures": pictures } });
        serde_json::from_value(
            json!({ "settings": settings, "theme": { "name": "nord/dark", "light": false } }),
        )
        .unwrap()
    }

    #[test]
    fn the_previous_picture_comes_back() {
        let folder = std::env::temp_dir().join(format!("ostrobar-wallpaper-{}", std::process::id()));
        let mut received_pictures = ReceivedPictures::read(folder.join("shared.json"));
        let mut bar_state = new_bar_state(&json!({ "nord/dark": "old", "default": "d" }));
        for path in ["a", "b"] {
            let picture = received_pictures.new_picture("x:1", path.into(), &bar_state);
            let pictures = picture.theme_pictures(&bar_state);
            assert_eq!(pictures, json!({ "nord/dark": path, "default": "d" }));
            bar_state = new_bar_state(&pictures);
            received_pictures.add("x:1".into(), picture, &bar_state);
        }
        assert_eq!(received_pictures.parcel_state("x:1", &bar_state), ParcelState::Active);
        let mut saved_pictures = ReceivedPictures::read(folder.join("shared.json"));
        assert_eq!(
            saved_pictures.take_back("x:1", &bar_state),
            Some(json!({ "nord/dark": "old", "default": "d" }))
        );
        assert_eq!(saved_pictures.parcel_state("x:1", &bar_state), ParcelState::Unknown);
        // The user has chosen another picture since.
        let other_state = new_bar_state(&json!({ "nord/dark": "mine" }));
        assert_eq!(received_pictures.parcel_state("x:1", &other_state), ParcelState::Gone);
        assert_eq!(received_pictures.take_back("x:1", &other_state), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Sends the pictures one after the other, each with its name as the id, and returns the ledger and what
    /// is shown in the end.
    fn send_pictures(file: &str, ids: &[&str]) -> (ReceivedPictures, BarState) {
        let mut received_pictures =
            ReceivedPictures::read(std::env::temp_dir().join(format!("{file}-{}", std::process::id())));
        let mut bar_state = new_bar_state(&json!({ "nord/dark": "mine" }));
        for id in ids {
            let picture = received_pictures.new_picture(id, format!("{id}.png"), &bar_state);
            let next_state = new_bar_state(&picture.theme_pictures(&bar_state));
            // The pill hears what is shown only after it has added the picture.
            received_pictures.add((*id).into(), picture, &bar_state);
            bar_state = next_state;
        }
        (received_pictures, bar_state)
    }

    #[test]
    fn a_picture_that_was_taken_back_stays_away() {
        let own_pictures = Some(json!({ "nord/dark": "mine" }));
        let (mut received_pictures, bar_state) = send_pictures("ostrobar-older-first", &["z", "k", "a"]);
        assert_eq!(received_pictures.take_back("k", &bar_state), None, "the newest is still shown");
        assert_eq!(received_pictures.take_back("z", &bar_state), None);
        assert_eq!(received_pictures.take_back("a", &bar_state), own_pictures);
        std::fs::remove_file(&received_pictures.file).unwrap();

        let (mut received_pictures, bar_state) = send_pictures("ostrobar-newer-first", &["z", "a"]);
        let theme_pictures = received_pictures.take_back("a", &bar_state).unwrap();
        assert_eq!(theme_pictures, json!({ "nord/dark": "z.png" }), "the older one still holds");
        assert_eq!(received_pictures.take_back("z", &new_bar_state(&theme_pictures)), own_pictures);
        std::fs::remove_file(&received_pictures.file).unwrap();
    }

    #[test]
    fn only_a_single_picture_is_accepted() {
        let file = std::env::temp_dir().join(format!("ostrobar-one-{}.PNG", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        assert_eq!(SentPictures::read(&format!("{path}\n")), SentPictures::One(path.into()));
        assert_eq!(SentPictures::read(&format!("{path}\n{path}")), SentPictures::Many);
        std::fs::remove_file(&file).unwrap();
        for text in [path, "", "a.png", "/etc/passwd"] {
            assert_eq!(SentPictures::read(text), SentPictures::Invalid, "{text}");
        }
    }
}
