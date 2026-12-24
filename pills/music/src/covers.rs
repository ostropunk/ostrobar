//! Finds the cover of the playing track as a file. Many players give the address of a file, and others an
//! address on the web, which is downloaded.

use ostrobar_pill::{RuntimeFolder, Waker, Work, web};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
};

pub struct Covers {
    shelf: RuntimeFolder,
    work: Work<(String, Option<PathBuf>)>,
    /// The web address that was last asked for.
    asked: String,
    file: Option<PathBuf>,
}

impl Covers {
    pub fn new(waker: Waker) -> Self {
        Self { shelf: RuntimeFolder::new("music"), work: Work::new(waker), asked: String::new(), file: None }
    }

    /// Returns the path of the cover at this address, or an empty text while there is none.
    pub fn get(&mut self, address: &str) -> String {
        if let Some(path) = local(address) {
            return path;
        }
        if !address.starts_with("https://") {
            return String::new();
        }
        if self.asked != address {
            self.asked = address.into();
            self.shelf.clear();
            self.file = None;
            let (shelf, address) = (self.shelf.clone(), self.asked.clone());
            self.work.start(move || {
                let save = |path: &Path| {
                    web::download(&address, &web::user_agent("music"), path)
                        .map_err(|e| io::Error::other(e.to_string()))
                };
                let file = shelf.save(&name(&address), save);
                let file = file.inspect_err(|e| eprintln!("the cover: {e}")).ok();
                (address, file)
            });
        }
        self.file.as_ref().map(|file| file.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Returns true if a download has finished since the last call.
    pub fn take(&mut self) -> bool {
        let mut came = false;
        while let Some((address, file)) = self.work.take_result() {
            if address == self.asked {
                self.file = file;
                came = true;
            }
        }
        came
    }
}

/// Returns a file name of its own for each address, because the bar remembers a picture by its file name.
fn name(address: &str) -> String {
    let mut hash = DefaultHasher::new();
    address.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

/// Turns the address of a file into its path: "file:///a%20b.jpg" becomes "/a b.jpg".
fn local(address: &str) -> Option<String> {
    let path = address.strip_prefix("file://")?;
    let bytes = &path.as_bytes()[path.find('/')?..];
    let digit = |at: usize| char::from(*bytes.get(at)?).to_digit(16);
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(byte) = bytes.get(at) {
        let code = (*byte == b'%').then(|| Some(digit(at + 1)? * 16 + digit(at + 2)?)).flatten();
        out.push(code.map_or(*byte, |code| code as u8));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::local;

    #[test]
    fn files() {
        assert_eq!(local("file:///a%20b/%C3%A5.jpg").as_deref(), Some("/a b/å.jpg"));
        assert_eq!(local("file://here/100%.png").as_deref(), Some("/100%.png"));
        assert_eq!(local("https://x/a.jpg"), None);
    }
}
