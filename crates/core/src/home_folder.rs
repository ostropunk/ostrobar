//! Paths in the user's home folder, which are written with "~/" in settings and shown so to the user.

use std::path::{Path, PathBuf};

/// Reads a path that may start with "~/", which stands for the home folder.
pub fn expand(path: &str, home: &Path) -> PathBuf {
    path.strip_prefix("~/").map_or_else(|| path.into(), |rest| home.join(rest))
}

/// Writes a path with "~/" if it is in the home folder.
pub fn shorten(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}
