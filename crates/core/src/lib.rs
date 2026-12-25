//! What the bar works out before anything is drawn: the user's config, the theme and the language. Nothing
//! here depends on the GUI toolkit, and nothing here writes to a file.
//!
//! [`setup::LoadedSettings`] reads everything, and uses the other modules to do it.

pub mod about;
pub mod automations;
pub mod card;
pub mod catalogue;
pub mod changelog;
pub mod clock;
pub mod config;
pub mod dates;
pub mod edit;
pub mod entries;
pub mod files;
pub mod folders;
pub mod formats;
pub mod give_way;
pub mod home;
mod keep_running;
pub mod keymap;
pub mod keyring;
pub mod keys;
pub mod language;
pub mod layout;
pub mod limits;
pub mod location;
pub mod manage;
pub mod own_theme;
pub mod pairs;
pub mod pills;
pub mod place;
pub mod problem;
pub mod programs;
pub mod providers;
pub mod rows;
pub mod setup;
pub mod share;
pub mod side;
pub mod spoken;
pub mod steps;
pub mod sun;
pub mod terminal;
pub mod text;
pub mod texts;
pub mod theme;

pub use keep_running::keep_running;

/// A JSON object, such as the config, a theme or a language file.
pub type Object = serde_json::Map<String, serde_json::Value>;
