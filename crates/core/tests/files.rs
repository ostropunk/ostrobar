//! Saving a file: links, permissions and what is left when it fails.

#![allow(clippy::unwrap_used)]

use ostrobar_core::files;
use std::{
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    process,
};

/// Returns an empty folder of the test's own.
fn empty_folder(name: &str) -> PathBuf {
    let folder = env::temp_dir().join(format!("ostrobar-files-{}-{name}", process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_link_stays_a_link() {
    let folder = empty_folder("link");
    let (real, link) = (folder.join("real.json"), folder.join("link.json"));
    fs::write(&real, "old").unwrap();
    symlink(&real, &link).unwrap();
    files::save(&link, "new").unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&real).unwrap(), "new");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_private_file_stays_private() {
    let folder = empty_folder("private");
    let file = folder.join("private.ics");
    fs::write(&file, "old").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    files::save(&file, "new").unwrap();
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::read_to_string(&file).unwrap(), "new");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_folder_is_created_and_nothing_else_is_left() {
    let folder = empty_folder("folder");
    files::save(&folder.join("a/b/file"), "text").unwrap();
    // A folder can't be replaced by a file.
    assert!(files::save(&folder.join("a/b"), "text").is_err());
    let names = |path: &str| -> Vec<_> {
        fs::read_dir(folder.join(path)).unwrap().map(|entry| entry.unwrap().file_name()).collect()
    };
    assert_eq!((names("a"), names("a/b")), (vec!["b".into()], vec!["file".into()]));
    fs::remove_dir_all(folder).unwrap();
}
