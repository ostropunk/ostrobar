//! The windows' pictures for the card that's kept open: in memory (the session's runtime folder), and gone with the card.

use ostrobar_pill::{Shelf, Waker, Work, compositor, now};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

/// What they're made to fit in: twice a tile's size, for a screen at 200 %.
const SIZE: (u32, u32) = (512, 320);
/// A window that comes while the card is open has drawn itself by then (ms).
const SETTLED: i64 = 500;

type Taken = (u64, Vec<(String, PathBuf)>);

pub struct Pictures {
    shelf: Shelf,
    work: Work<Taken>,
    /// Each time a card opens is another: what's taken for an earlier one is thrown away.
    opening: u64,
    /// The card they're for: its workspace.
    open: Option<String>,
    taken: BTreeMap<String, PathBuf>,
    /// Those asked for, so none is asked for twice.
    asked: Vec<String>,
    again: Option<i64>,
}

impl Pictures {
    pub fn new(waker: Waker) -> Self {
        Self {
            shelf: Shelf::new("workspaces"),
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

    /// When to look for windows that have come meanwhile.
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

    /// The windows may be others now.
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

    /// Takes those that are missing, if it's time.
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

    /// What has been taken since; true: something has.
    pub fn take(&mut self) -> bool {
        let mut some = false;
        while let Some((opening, all)) = self.work.take() {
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
    // (gone already, with the folder)
    let _ = fs::remove_file(path);
}

fn take(shelf: &Shelf, opening: u64, windows: &[String], all: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    let Some(compositor) = compositor::current() else { return Ok(()) };
    let mut failed = Ok(());
    compositor::picture::take(compositor.as_ref(), windows, SIZE, |window, picture| {
        match shelf.put(&format!("{opening}-{window}.png"), |path| picture.save(path)) {
            Ok(path) => all.push((window.into(), path)),
            Err(e) => failed = Err(e),
        }
    })?;
    failed
}
