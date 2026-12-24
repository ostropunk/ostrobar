//! Takes the pictures of windows for the card that stays open. They are kept in memory, in the session's
//! runtime folder, and removed when the card closes.

use ostrobar_pill::{RuntimeFolder, Waker, Work, compositor, now};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

/// The largest size of a picture, in pixels. It is twice the size of a tile, for screens that are scaled to
/// 200 %.
const SIZE: (u32, u32) = (512, 320);
/// How long a window that appears while the card is open gets to draw itself before its picture is taken, in
/// milliseconds.
const SETTLED: i64 = 500;

type Taken = (u64, Vec<(String, PathBuf)>);

pub struct Pictures {
    shelf: RuntimeFolder,
    work: Work<Taken>,
    /// Goes up each time a card opens or closes. Pictures that were taken for an earlier card are thrown
    /// away.
    opening: u64,
    /// The id of the workspace whose card is open.
    open: Option<String>,
    taken: BTreeMap<String, PathBuf>,
    /// The windows whose pictures have been asked for, so that none is asked for twice.
    asked: Vec<String>,
    again: Option<i64>,
}

impl Pictures {
    pub fn new(waker: Waker) -> Self {
        Self {
            shelf: RuntimeFolder::new("workspaces"),
            work: Work::new(waker),
            opening: 0,
            open: None,
            taken: BTreeMap::new(),
            asked: Vec::new(),
            again: None,
        }
    }

    pub fn of(&self, window: &str) -> Option<&PathBuf> {
        self.taken.get(window)
    }

    pub fn open(&self) -> Option<&str> {
        self.open.as_deref()
    }

    /// Returns when to take pictures of windows that have appeared since the card opened.
    pub fn again(&self) -> Option<i64> {
        self.again
    }

    pub fn opened(&mut self, workspace: &str, windows: Vec<String>) {
        self.closed();
        self.open = Some(workspace.into());
        self.ask(windows);
    }

    pub fn closed(&mut self) {
        self.opening += 1;
        (self.open, self.again) = (None, None);
        self.asked.clear();
        self.taken.clear();
        self.shelf.clear();
    }

    /// Handles a change of the windows on the workspace. Pictures of windows that are gone are removed.
    pub fn changed(&mut self, windows: &[String]) {
        self.asked.retain(|one| windows.contains(one));
        self.taken.retain(|one, path| {
            let stays = windows.contains(one);
            if !stays {
                remove(path);
            }
            stays
        });
        if windows.iter().any(|one| !self.asked.contains(one)) {
            self.again = Some(now() + SETTLED);
        }
    }

    /// Takes the pictures that are missing, if it is time to do so.
    pub fn look(&mut self, windows: Vec<String>) {
        if self.again.is_some_and(|at| at <= now()) {
            self.again = None;
            self.ask(windows);
        }
    }

    fn ask(&mut self, mut windows: Vec<String>) {
        windows.retain(|one| !self.asked.contains(one));
        if windows.is_empty() {
            return;
        }
        self.asked.extend(windows.iter().cloned());
        let (opening, shelf) = (self.opening, self.shelf.clone());
        self.work.start(move || {
            let mut all = Vec::new();
            if let Err(e) = take(&shelf, opening, &windows, &mut all) {
                eprintln!("the windows' pictures: {e}");
            }
            (opening, all)
        });
    }

    /// Collects the pictures that have been taken. Returns true if there are any new ones.
    pub fn take(&mut self) -> bool {
        let mut some = false;
        while let Some((opening, all)) = self.work.take_result() {
            for (window, path) in all {
                if opening == self.opening && self.asked.contains(&window) {
                    self.taken.insert(window, path);
                    some = true;
                } else {
                    remove(&path);
                }
            }
        }
        some
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.shelf.clear();
    }
}

fn remove(path: &PathBuf) {
    // The file may already be gone, together with its folder.
    let _ = fs::remove_file(path);
}

fn take(
    shelf: &RuntimeFolder,
    opening: u64,
    windows: &[String],
    all: &mut Vec<(String, PathBuf)>,
) -> io::Result<()> {
    let Some(compositor) = compositor::current() else { return Ok(()) };
    let mut failed = Ok(());
    compositor::picture::take(compositor.as_ref(), windows, SIZE, |window, picture| {
        match shelf.save(&format!("{opening}-{window}.png"), |path| picture.save(path)) {
            Ok(path) => all.push((window.into(), path)),
            Err(e) => failed = Err(e),
        }
    })?;
    failed
}
