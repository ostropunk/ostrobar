//! Finds the cover of the playing track as a file. Many players give the address of a file, and others an
//! address on the web, which is downloaded.

use ostrobar_pill::{TemporaryFolder, Waker, Work, web};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// How long to wait before a cover that couldn't be downloaded is tried again.
const RETRY_DELAY: Duration = Duration::from_secs(30);

pub struct Covers {
    runtime_folder: TemporaryFolder,
    work: Work<(String, Option<PathBuf>)>,
    /// The web address that was last asked for.
    requested_address: String,
    cover_file: Option<PathBuf>,
    /// When to try the last address again, if its download failed.
    retry_at: Option<Instant>,
}

impl Covers {
    pub fn new(waker: Waker) -> Self {
        Self {
            runtime_folder: TemporaryFolder::new("music"),
            work: Work::new(waker),
            requested_address: String::new(),
            cover_file: None,
            retry_at: None,
        }
    }

    /// Returns the path of the cover at this address, or an empty text while there is none.
    pub fn find_or_download(&mut self, address: &str) -> String {
        if let Some(path) = local_path(address) {
            return path;
        }
        if !address.starts_with("https://") {
            return String::new();
        }
        if self.requested_address != address || self.retry_at.is_some_and(|due_at| due_at <= Instant::now()) {
            self.retry_at = None;
            self.requested_address = address.into();
            self.runtime_folder.clear();
            self.cover_file = None;
            let (runtime_folder, address) = (self.runtime_folder.clone(), self.requested_address.clone());
            self.work.start(move || {
                let download = |path: &Path| {
                    web::download(&address, &web::user_agent("music"), path)
                        .map_err(|e| io::Error::other(e.to_string()))
                };
                let saved_file = runtime_folder.save(&file_name(&address), download);
                let saved_file = saved_file.inspect_err(|e| eprintln!("the cover: {e}")).ok();
                (address, saved_file)
            });
        }
        self.cover_file.as_ref().map(|file| file.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Returns true if a download has finished since the last call.
    pub fn take_downloads(&mut self) -> bool {
        let mut has_new_cover = false;
        while let Some((address, cover_file)) = self.work.take_result() {
            if address == self.requested_address {
                self.retry_at = cover_file.is_none().then(|| Instant::now() + RETRY_DELAY);
                self.cover_file = cover_file;
                has_new_cover = true;
            }
        }
        has_new_cover
    }
}

/// Returns a file name of its own for each address, because the bar remembers a picture by its file name.
fn file_name(address: &str) -> String {
    let mut hasher = DefaultHasher::new();
    address.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Turns the address of a file into its path: "file:///a%20b.jpg" becomes "/a b.jpg".
fn local_path(address: &str) -> Option<String> {
    let path = address.strip_prefix("file://")?;
    let bytes = &path.as_bytes()[path.find('/')?..];
    let hex_digit = |index: usize| char::from(*bytes.get(index)?).to_digit(16);
    let (mut decoded, mut index) = (Vec::new(), 0);
    while let Some(byte) = bytes.get(index) {
        let escaped_byte =
            (*byte == b'%').then(|| Some(hex_digit(index + 1)? * 16 + hex_digit(index + 2)?)).flatten();
        decoded.push(escaped_byte.map_or(*byte, |escaped| escaped as u8));
        index += if escaped_byte.is_some() { 3 } else { 1 };
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::local_path;

    #[test]
    fn a_file_address_becomes_a_path() {
        assert_eq!(local_path("file:///a%20b/%C3%A5.jpg").as_deref(), Some("/a b/å.jpg"));
        assert_eq!(local_path("file://here/100%.png").as_deref(), Some("/100%.png"));
        assert_eq!(local_path("https://x/a.jpg"), None);
    }
}
