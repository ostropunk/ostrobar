//! Saves files so that nothing is lost if something goes wrong.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// Saves a file, and creates its folder if it isn't there. The text is first written to a file beside it, so
/// the old file is whole until the new one is ready. If the file is a link, the file that it leads to is
/// changed, and the link stays. The file keeps its permissions.
pub fn save(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary_file = unfinished_path(&path);
    let saved = write_and_rename(&temporary_file, &path, content.as_ref());
    if saved.is_err() {
        // It may not have been created, so this can fail too.
        let _ = fs::remove_file(&temporary_file);
    }
    saved
}

fn write_and_rename(temporary_file: &Path, path: &Path, content: &[u8]) -> io::Result<()> {
    let old_permissions = fs::metadata(path).ok().map(|old| old.permissions());
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    if old_permissions.is_some() {
        // The old file may be private, so nobody else may read the new one before it gets the same permissions.
        options.mode(0o600);
    }
    let mut file = options.open(temporary_file)?;
    file.write_all(content)?;
    if let Some(permissions) = old_permissions {
        file.set_permissions(permissions)?;
    }
    drop(file);
    fs::rename(temporary_file, path)
}

/// Returns the path of the file that is written before it takes the place of the real one.
fn unfinished_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".ostrobar-new");
    path.with_file_name(name)
}
