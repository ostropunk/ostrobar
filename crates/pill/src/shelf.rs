//! Pictures a pill has for the bar to show, in memory (the session's runtime folder).

use std::{
    fs::{self, DirBuilder},
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

/// A pill's folder for them, only the user's own to read. It's emptied by `clear`, and when it's made: one that crashed
/// left its own.
#[derive(Debug, Clone)]
pub struct Shelf(Option<PathBuf>);

impl Shelf {
    pub fn new(pill: &str) -> Self {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR");
        let new = Self(runtime.map(|runtime| PathBuf::from(runtime).join("ostrobar-rs").join(pill)));
        new.clear();
        new
    }

    /// `write` gets the path, and that's given when it's there. The bar keeps what it has read: another picture needs
    /// another name.
    pub fn put(&self, name: &str, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
        let folder = self.0.as_ref().ok_or_else(|| io::Error::other("there's no XDG_RUNTIME_DIR"))?;
        DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        let path = folder.join(name);
        write(&path)?;
        Ok(path)
    }

    pub fn clear(&self) {
        let gone = self.0.as_ref().map_or(Ok(()), fs::remove_dir_all);
        if let Err(e) = gone.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) {
            eprintln!("the pictures aren't removed: {e}");
        }
    }
}
