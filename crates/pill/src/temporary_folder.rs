//! Pictures that a pill makes for the bar to show. They are kept in memory, in the session's runtime folder.

use std::{
    fs::{self, DirBuilder},
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

/// The pill's folder for its pictures, which only the user can read. It is emptied by `clear`, and also when
/// it is created, because a pill that crashed may have left pictures there.
#[derive(Debug, Clone)]
pub struct TemporaryFolder(Option<PathBuf>);

impl TemporaryFolder {
    pub fn new(pill: &str) -> Self {
        let session_folder = std::env::var_os("XDG_RUNTIME_DIR");
        let folder = Self(session_folder.map(|path| PathBuf::from(path).join("ostrobar").join(pill)));
        folder.clear();
        folder
    }

    /// Makes a folder for a test, which works without a session too. `name` must be the test's own.
    pub fn for_test(name: &str) -> Self {
        let folder = Self(Some(std::env::temp_dir().join(format!("ostrobar-{name}"))));
        folder.clear();
        folder
    }

    /// Saves a picture. `write` gets the path to write to, and `save` returns the same path when the picture is there.
    /// The bar doesn't read a path twice, so a new picture needs a new name.
    pub fn save(&self, name: &str, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
        let folder = self.0.as_ref().ok_or_else(|| io::Error::other("there's no XDG_RUNTIME_DIR"))?;
        DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        let path = folder.join(name);
        write(&path)?;
        Ok(path)
    }

    pub fn clear(&self) {
        let result = self.0.as_ref().map_or(Ok(()), fs::remove_dir_all);
        if let Err(e) = result.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
        {
            eprintln!("the pictures aren't removed: {e}");
        }
    }
}
