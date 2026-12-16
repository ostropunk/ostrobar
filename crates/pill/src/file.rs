//! What a pill keeps, as JSON in its own folder.

use serde::{Serialize, de::DeserializeOwned};
use std::{fs, io, path::Path};

/// What was kept, or nothing yet.
pub fn read<T: DeserializeOwned + Default>(file: &Path) -> T {
    let Ok(text) = fs::read(file) else { return T::default() };
    let read = serde_json::from_slice(&text);
    read.map_err(|e| eprintln!("{}: can't be read: {e}", file.display())).unwrap_or_default()
}

/// Whole or not at all.
pub fn keep(file: &Path, what: &impl Serialize) {
    let write = || -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = file.with_extension("new");
        fs::write(&new, serde_json::to_vec(what)?)?;
        fs::rename(new, file)
    };
    if let Err(e) = write() {
        eprintln!("{}: can't be written: {e}", file.display());
    }
}
