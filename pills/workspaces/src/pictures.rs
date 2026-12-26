//! Takes the pictures of windows for the card that stays open. They are kept in memory, in the session's
//! runtime folder, and removed when the card closes.

use ostrobar_pill::{TemporaryFolder, Waker, Work, compositor, now};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

/// The largest size of a picture, in pixels. It is twice the size of a tile, for screens that are scaled to
/// 200 %.
const MAX_PICTURE_SIZE: (u32, u32) = (512, 320);
/// How long a window that appears while the card is open gets to draw itself before its picture is taken, in
/// milliseconds.
const NEW_WINDOW_DELAY_MS: i64 = 500;

type TakenPictures = (u64, Vec<(String, PathBuf)>);

pub struct Pictures {
    folder: TemporaryFolder,
    work: Work<TakenPictures>,
    /// Goes up each time a card opens or closes. Pictures that were taken for an earlier card are thrown
    /// away.
    opening_number: u64,
    /// The id of the workspace whose card is open.
    open_workspace: Option<String>,
    picture_paths: BTreeMap<String, PathBuf>,
    /// The windows whose pictures have been asked for, so that none is asked for twice.
    requested_windows: Vec<String>,
    /// The windows that have appeared since the card opened, and whose pictures haven't been asked for yet.
    new_windows: Vec<String>,
    next_request_at: Option<i64>,
}

impl Pictures {
    pub fn new(folder: TemporaryFolder, waker: Waker) -> Self {
        Self {
            folder,
            work: Work::new(waker),
            opening_number: 0,
            open_workspace: None,
            picture_paths: BTreeMap::new(),
            requested_windows: Vec::new(),
            new_windows: Vec::new(),
            next_request_at: None,
        }
    }

    pub fn picture_of(&self, window: &str) -> Option<&PathBuf> {
        self.picture_paths.get(window)
    }

    pub fn open_workspace(&self) -> Option<&str> {
        self.open_workspace.as_deref()
    }

    /// Returns when to take pictures of windows that have appeared since the card opened.
    pub fn next_request_at(&self) -> Option<i64> {
        self.next_request_at
    }

    pub fn start_for_card(&mut self, workspace: &str, windows: Vec<String>) {
        self.stop_and_delete_pictures();
        self.open_workspace = Some(workspace.into());
        self.request(windows);
    }

    pub fn stop_and_delete_pictures(&mut self) {
        self.opening_number += 1;
        (self.open_workspace, self.next_request_at) = (None, None);
        self.requested_windows.clear();
        self.new_windows.clear();
        self.picture_paths.clear();
        self.folder.clear();
    }

    /// Handles a change of the windows on the workspace. Pictures of windows that are gone are removed.
    pub fn drop_closed_and_plan_new(&mut self, windows: &[String]) {
        self.requested_windows.retain(|window| windows.contains(window));
        self.picture_paths.retain(|window, path| {
            let is_left = windows.contains(window);
            if !is_left {
                remove_file(path);
            }
            is_left
        });
        let mut new_windows = windows.to_vec();
        new_windows.retain(|window| !self.requested_windows.contains(window));
        // The time is only moved on by another new window. A title that changes often would otherwise put it off for
        // as long as the card is open.
        if new_windows.iter().any(|window| !self.new_windows.contains(window)) {
            self.next_request_at = Some(now() + NEW_WINDOW_DELAY_MS);
        }
        self.new_windows = new_windows;
    }

    /// Takes the pictures that are missing, if it is time to do so.
    pub fn request_if_due(&mut self, windows: Vec<String>) {
        if self.next_request_at.is_some_and(|time| time <= now()) {
            self.next_request_at = None;
            self.request(windows);
        }
    }

    fn request(&mut self, mut windows: Vec<String>) {
        windows.retain(|window| !self.requested_windows.contains(window));
        if windows.is_empty() {
            return;
        }
        self.requested_windows.extend(windows.iter().cloned());
        let (opening_number, folder) = (self.opening_number, self.folder.clone());
        self.work.start(move || {
            let mut pictures = Vec::new();
            if let Err(e) = take_pictures(&folder, opening_number, &windows, &mut pictures) {
                eprintln!("the windows' pictures: {e}");
            }
            (opening_number, pictures)
        });
    }

    /// Collects the pictures that have been taken. Returns true if there are any new ones.
    pub fn collect_taken(&mut self) -> bool {
        let mut has_new = false;
        while let Some((opening_number, pictures)) = self.work.take_result() {
            for (window, path) in pictures {
                if opening_number == self.opening_number && self.requested_windows.contains(&window) {
                    self.picture_paths.insert(window, path);
                    has_new = true;
                } else {
                    remove_file(&path);
                }
            }
        }
        has_new
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.folder.clear();
    }
}

fn remove_file(path: &PathBuf) {
    // The file may already be gone, together with its folder.
    let _ = fs::remove_file(path);
}

fn take_pictures(
    folder: &TemporaryFolder,
    opening_number: u64,
    windows: &[String],
    pictures: &mut Vec<(String, PathBuf)>,
) -> io::Result<()> {
    let Some(compositor) = compositor::current() else { return Ok(()) };
    let mut result = Ok(());
    compositor::picture::capture_windows(
        compositor.as_ref(),
        windows,
        MAX_PICTURE_SIZE,
        |window, picture| match folder
            .save(&format!("{opening_number}-{window}.png"), |path| picture.save(path))
        {
            Ok(path) => pictures.push((window.into(), path)),
            Err(e) => result = Err(e),
        },
    )?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::Bar;
    use std::{process, thread, time::Duration};

    #[test]
    fn a_new_window_gets_its_picture_even_if_a_title_changes_all_the_time() {
        let folder = TemporaryFolder::new(&format!("workspaces-test-{}", process::id()));
        let mut pictures = Pictures::new(folder, Bar::stand_in().waker().expect("a waker"));
        pictures.start_for_card("1", Vec::new());
        let mut request_at_after_change = |windows: &[&str]| {
            thread::sleep(Duration::from_millis(2));
            let windows: Vec<String> = windows.iter().map(ToString::to_string).collect();
            pictures.drop_closed_and_plan_new(&windows);
            pictures.next_request_at()
        };
        let request_at = request_at_after_change(&["a"]);
        assert!(request_at.is_some());
        assert_eq!(request_at_after_change(&["a"]), request_at, "only a title has changed");
        let later_request_at = request_at_after_change(&["a", "b"]);
        assert!(later_request_at > request_at, "another new window also gets time to draw itself");
        assert_eq!(request_at_after_change(&["b"]), later_request_at, "the first has closed");
    }
}
