//! What the bar works out before anything is drawn: the user's config, the theme and the language.
//! Nothing here knows the toolkit, and nothing here writes a file.
//!
//! [`setup::Setup`] reads it all; the rest is its parts.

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
pub mod folders;
pub mod formats;
pub mod give;
mod keep;
pub mod keymap;
pub mod keyring;
pub mod keys;
pub mod language;
pub mod layout;
pub mod location;
pub mod manage;
pub mod own_theme;
pub mod pills;
pub mod place;
pub mod problem;
pub mod programs;
pub mod rows;
pub mod setup;
pub mod share;
pub mod side;
pub mod spoken;
pub mod steady;
pub mod steps;
pub mod sun;
pub mod terminal;
pub mod text;
pub mod theme;

pub use keep::keep;

/// A JSON object, as the config, the themes and the languages are.
pub type Object = serde_json::Map<String, serde_json::Value>;
