//! Saves a pill's data as JSON in its own folder.

use ostrobar_core::files;
use serde::{Serialize, de::DeserializeOwned};
use std::{fs, io, path::Path};

/// Reads what was saved. Without a file, the result is empty.
pub fn read<T: DeserializeOwned + Default>(file: &Path) -> T {
    let Ok(text) = fs::read(file) else { return T::default() };
    let data = serde_json::from_slice(&text);
    data.map_err(|e| eprintln!("{}: can't be read: {e}", file.display())).unwrap_or_default()
}

/// Saves the data. If something goes wrong on the way, the old file is left whole.
pub fn save(file: &Path, data: &impl Serialize) {
    let result = serde_json::to_vec(data).map_err(io::Error::from).and_then(|json| files::save(file, json));
    if let Err(e) = result {
        eprintln!("{}: can't be written: {e}", file.display());
    }
}
