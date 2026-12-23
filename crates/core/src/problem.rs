//! What is wrong with the user's files, to show in ⚠. The texts are in the language files, under "problem.…".

use crate::entries::Fix;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// The key of the text that describes the problem.
    pub key: &'static str,
    pub values: Vec<(&'static str, Say)>,
    pub file: PathBuf,
    pub line: Option<usize>,
    /// What the user can do about it. Each fix gets a button.
    pub fixes: Vec<Fix>,
}

impl Problem {
    /// Whether this is the same problem, even if it has moved to another line of the file.
    pub fn is_same(&self, other: &Self) -> bool {
        (self.key, &self.values, &self.file) == (other.key, &other.values, &other.file)
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.iter().find(|(key, _)| *key == name).and_then(|(_, said)| match said {
            Say::Text(text) => Some(text.as_str()),
            _ => None,
        })
    }
}

/// A value that is put into a text.
#[derive(Debug, Clone, PartialEq)]
pub enum Say {
    Text(String),
    Number(f64),
    /// Another text, given by its key, with values of its own.
    Key(String, Vec<(&'static str, Say)>),
}

impl Say {
    pub fn key(key: &str) -> Self {
        Self::Key(key.into(), Vec::new())
    }
}

impl From<&str> for Say {
    fn from(s: &str) -> Self {
        Self::Text(s.into())
    }
}

impl From<String> for Say {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<usize> for Say {
    fn from(n: usize) -> Self {
        Self::Number(n as f64)
    }
}

impl From<f64> for Say {
    fn from(n: f64) -> Self {
        Self::Number(n)
    }
}
