//! The bar's keys that work anywhere on the desktop, which the compositor handles for the bar, and other keys
//! that are in their way.

use super::{App, write_whole};
use crate::window;
use gtk::{gio, glib};
use gtk4 as gtk;
use ostrobar_compositor::{self as compositor, Bind};
use ostrobar_core::{
    folders, keymap,
    keys::{self, Elsewhere, Key, Shortcut},
    problem::Problem,
    setup::Setup,
};
use serde_json::{Value as Json, json};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
};

/// The most characters that are shown of what another key does.
const LONGEST: usize = 60;

#[derive(Default)]
pub struct Shortcuts {
    desk: RefCell<Option<Desk>>,
    /// Whether the bar is working on the shortcuts. If they should change meanwhile, `more` is set and the
    /// work is done once again.
    busy: Cell<bool>,
    more: Cell<bool>,
}

/// What the bar knows about the compositor's keys.
#[derive(PartialEq)]
struct Desk {
    binds: Vec<Bind>,
    /// The compositor's config file, and the line it needs there to read the bar's shortcuts. None if the
    /// line is there already.
    needs: Option<(PathBuf, String)>,
}

impl App {
    /// Reads the compositor's keys, and gives it the bar's own. This happens at the start, and each time
    /// either of them has changed.
    pub(super) fn shortcuts_soon(self: &Rc<Self>) {
        if self.compositor.is_none() {
            return;
        }
        if self.shortcuts.busy.replace(true) {
            self.shortcuts.more.set(true);
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                let Some(this) = this.upgrade() else { return };
                this.shortcuts.more.set(false);
                this.give_shortcuts().await;
                if !this.shortcuts.more.get() {
                    this.shortcuts.busy.set(false);
                    return;
                }
            }
        });
    }

    async fn give_shortcuts(self: &Rc<Self>) {
        let (file, program, all) = {
            let setup = self.setup.borrow();
            let program = setup.folders.programs.join("ostrobar");
            (setup.folders.shortcuts(), program, setup.keys.shortcuts(&self.pills_there()))
        };
        // A guest bar doesn't give the compositor any keys, because they belong to the desktop's own bar.
        let gives = !window::guest();
        let desk = match gio::spawn_blocking(move || look(&file, &program, all, gives)).await {
            Ok(Ok(desk)) => desk,
            Ok(Err(e)) => return log::warn!("the compositor's keys can't be read: {e}"),
            Err(_) => return,
        };
        if self.shortcuts.desk.borrow().as_ref() == Some(&desk) {
            return;
        }
        self.shortcuts.desk.replace(Some(desk));
        if self.find_problems(&self.setup.borrow()) {
            self.rows_again();
        }
        self.tell_managers();
    }

    fn pills_there(&self) -> BTreeSet<String> {
        self.wanted.borrow().keys().cloned().collect()
    }

    /// Returns a problem for each of the bar's keys that something else uses too, with suggestions of keys
    /// that are free.
    pub(super) fn key_problems(&self, setup: &Setup) -> Vec<Problem> {
        let desk = self.shortcuts.desk.borrow();
        let (elsewhere, loaded) =
            desk.as_ref().map(|desk| (elsewhere(&desk.binds), desk.needs.is_none())).unwrap_or_default();
        let mut all = setup.keys.clashes(&self.pills_there(), &elsewhere, loaded);
        let known: Vec<_> = setup.keys.problems.iter().chain(&all).cloned().collect();
        all.extend(setup.keys.free(&known, &elsewhere));
        all
    }

    /// Returns all the keys, for the pills that manage the bar.
    pub(super) fn keys_for_managers(&self) -> Json {
        let (setup, desk) = (self.setup.borrow(), self.shortcuts.desk.borrow());
        let parts = keymap::parts(&setup, &self.pills_there(), &self.problems.borrow(), desk.is_some());
        let binds = desk.as_ref().map(|desk| compositor::runs(&desk.binds)).unwrap_or_default();
        let others: Vec<_> = binds.iter().filter(|one| !one.ours).map(|one| {
            let label = one.command.as_deref().map(|command| keymap::called(&setup, command)).unwrap_or_default();
            json!({ "keys": one.shown, "does": one.does, "label": label, "note": one.note, "digits": one.digits })
        }).collect();
        let needs = desk.as_ref().and_then(|desk| desk.needs.as_ref());
        let needs = needs.map(|(file, line)| json!({ "file": file, "line": line }));
        json!({ "parts": parts, "others": others, "needs": needs })
    }

    /// Writes the keys of an action into the user's file.
    pub(super) fn set_keys(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let (path, change) = {
            let setup = self.setup.borrow();
            (setup.folders.user_keys(), setup.keys.change(data)?)
        };
        self.change_file(&path, keys::NEW, |text| ostrobar_core::edit::members(text, &change.0, &change.1))?;
        Ok(Json::Null)
    }

    /// Adds vim's keys to the arrow keys in the user's file, or removes them. This is needed only if that
    /// file sets the arrow keys itself.
    pub(super) fn set_vim(self: &Rc<Self>, on: bool) -> Result<(), String> {
        let path = self.setup.borrow().folders.user_keys();
        let text = folders::read(&path).map_err(|e| format!("{}: {e}", path.display()))?.unwrap_or_default();
        match keys::with_vim(&text, on) {
            Some(_) => self.change_file(&path, keys::NEW, |text| keys::with_vim(text, on)),
            None => Ok(()),
        }
    }
}

fn elsewhere(binds: &[Bind]) -> Vec<Elsewhere> {
    let one = |bind: &Bind| {
        Some(Elsewhere {
            key: Key::written(bind.key.as_ref()?)?,
            shown: bind.shown.clone(),
            does: if bind.does.chars().count() > LONGEST {
                bind.does.chars().take(LONGEST).chain(['…']).collect()
            } else {
                bind.does.clone()
            },
            command: bind.command.clone(),
            ours: bind.ours,
        })
    };
    binds.iter().filter_map(one).collect()
}

/// Reads the compositor's keys, and writes the file from which it reads the bar's shortcuts. It can take a
/// while, so don't call it on the bar's main thread.
fn look(file: &Path, program: &Path, mut all: Vec<Shortcut>, gives: bool) -> std::io::Result<Desk> {
    let compositor = compositor::current().ok_or(std::io::ErrorKind::NotConnected)?;
    let binds = compositor.binds()?;
    let needs = compositor.needs_for(file);
    let others: Vec<_> =
        binds.iter().filter(|one| !one.ours).filter_map(|one| Key::written(one.key.as_ref()?)).collect();
    for one in &mut all {
        one.keys.retain(|key| Key::written(key).is_some_and(|key| !others.contains(&key)));
    }
    let text = compositor.shortcuts(program, &all);
    if gives && folders::read(file)?.as_deref() != Some(&text) {
        write_whole(file, &text)?;
        // The compositor then tells the bar that it has read its config, and all of this is done once more.
        if needs.is_none() {
            compositor.reload()?;
        }
    }
    Ok(Desk { binds, needs })
}
