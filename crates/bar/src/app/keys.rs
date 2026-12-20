//! The user's keys: those the compositor has for the bar, anywhere on the desktop, and what's in the way of them.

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

/// More of what a key runs isn't said.
const LONGEST: usize = 60;

#[derive(Default)]
pub struct Shortcuts {
    desk: RefCell<Option<Desk>>,
    /// It's looking: what comes now is for after that.
    busy: Cell<bool>,
    more: Cell<bool>,
}

/// What the compositor has.
#[derive(PartialEq)]
struct Desk {
    binds: Vec<Bind>,
    /// Its config, and the line there that has the bar's own read.
    needs: Option<(PathBuf, String)>,
}

impl App {
    /// The compositor's keys, and the bar's own given to it: at the start, and when either has changed.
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
        // (a guest's are the other bar's)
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
        let before = self.problems.borrow().clone();
        self.find_problems(&self.setup.borrow());
        if *self.problems.borrow() != before {
            self.rows_again();
        }
        self.tell_managers();
    }

    fn pills_there(&self) -> BTreeSet<String> {
        self.wanted.borrow().keys().cloned().collect()
    }

    /// The keys that something else has too, and some that are free.
    pub(super) fn key_problems(&self, setup: &Setup) -> Vec<Problem> {
        let desk = self.shortcuts.desk.borrow();
        let (elsewhere, loaded) =
            desk.as_ref().map(|desk| (elsewhere(&desk.binds), desk.needs.is_none())).unwrap_or_default();
        let mut all = setup.keys.clashes(&self.pills_there(), &elsewhere, loaded);
        let known: Vec<_> = setup.keys.problems.iter().chain(&all).cloned().collect();
        all.extend(setup.keys.free(&known, &elsewhere));
        all
    }

    /// For who manages the bar.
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

    /// An action's keys, written into the user's file.
    pub(super) fn set_keys(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let (path, change) = {
            let setup = self.setup.borrow();
            (setup.folders.user_keys(), setup.keys.change(data)?)
        };
        self.change_file(&path, keys::NEW, |text| ostrobar_core::edit::members(text, &change.0, &change.1))?;
        Ok(Json::Null)
    }

    /// vim's keys, in a file of the user's that has the arrows itself.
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
            // (the QML bar's are called the same)
            command: bind.command.clone().filter(|_| !is_the_old_bars(bind)),
            ours: bind.ours,
        })
    };
    binds.iter().filter_map(one).collect()
}

/// The QML bar's, which this one took over from: it had its keys in the same file, and the compositor has read them from there.
fn is_the_old_bars(bind: &Bind) -> bool {
    bind.does.contains("quickshell/ostrobar ipc call ")
}

/// The bar may have its key.
fn is_free(bind: &Bind) -> bool {
    bind.ours || is_the_old_bars(bind)
}

/// Asks the compositor, and writes the file it reads the bar's own from. Not on the bar's thread.
fn look(file: &Path, program: &Path, mut all: Vec<Shortcut>, gives: bool) -> std::io::Result<Desk> {
    let compositor = compositor::current().ok_or(std::io::ErrorKind::NotConnected)?;
    let binds = compositor.binds()?;
    let needs = compositor.needs_for(file);
    let others: Vec<_> =
        binds.iter().filter(|one| !is_free(one)).filter_map(|one| Key::written(one.key.as_ref()?)).collect();
    for one in &mut all {
        one.keys.retain(|key| Key::written(key).is_some_and(|key| !others.contains(&key)));
    }
    let text = compositor.shortcuts(program, &all);
    if gives && folders::read(file)?.as_deref() != Some(&text) {
        write_whole(file, &text)?;
        // (then it says that it has read its config, and this is done again)
        if needs.is_none() {
            compositor.reload()?;
        }
    }
    Ok(Desk { binds, needs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_the_old_bar_left_are_free() {
        let bind = |does: &str, ours| Bind {
            key: Some("Super+b".into()),
            shown: "Super+B".into(),
            does: does.into(),
            command: Some("bar nav".into()),
            ours,
            note: String::new(),
            digits: None,
        };
        let old = bind("qs -p ~/.config/quickshell/ostrobar ipc call bar nav", false);
        assert!(is_free(&old) && elsewhere(&[old])[0].command.is_none());
        assert!(is_free(&bind("'/usr/lib/ostrobar/ostrobar' bar nav", true)));
        let own = bind("ostrobar bar nav", false);
        assert!(
            !is_free(&own) && elsewhere(&[own])[0].command.is_some(),
            "a line of the user's own for this bar"
        );
    }
}
