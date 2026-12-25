//! Paths with "~/" for the home folder.

use ostrobar_core::home_folder::{expand, shorten};
use std::path::Path;

#[test]
fn the_home_folder_is_a_tilde() {
    let home = Path::new("/home/a");
    assert_eq!(expand("~/b/c", home), Path::new("/home/a/b/c"));
    assert_eq!(expand("/b/~/c", home), Path::new("/b/~/c"));
    assert_eq!(shorten(Path::new("/home/a/b"), home), "~/b");
    assert_eq!(shorten(Path::new("/home/ab"), home), "/home/ab");
}
