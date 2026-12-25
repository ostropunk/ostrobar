//! The bar's keys that work anywhere on the desktop, which the compositor handles for the bar, and other keys
//! that are in their way.

use super::App;
use crate::window;
use gtk::{gio, glib};
use gtk4 as gtk;
use ostrobar_compositor::{self as compositor, Bind};
use ostrobar_core::{
    files, folders, keymap,
    keys::{self, CompositorKey, Key, Shortcut},
    loaded_settings::LoadedSettings,
    problem::Problem,
};
use serde_json::{Value as Json, json};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
};

/// The most characters that are shown of what another key does.
const MAX_DESCRIPTION_CHARS: usize = 60;

#[derive(Default)]
pub struct Shortcuts {
    compositor_keys: RefCell<Option<CompositorKeys>>,
    /// Whether the bar is working on the shortcuts. If they should change meanwhile, `needs_update` is set and the
    /// work is done once again.
    is_updating: Cell<bool>,
    needs_update: Cell<bool>,
}

/// What the bar knows about the compositor's keys.
#[derive(PartialEq)]
struct CompositorKeys {
    binds: Vec<Bind>,
    /// The compositor's config file, and the line it needs there to read the bar's shortcuts. None if the
    /// line is there already.
    missing_line: Option<(PathBuf, String)>,
}

impl App {
    /// Reads the compositor's keys, and gives it the bar's own. This happens at the start, and each time
    /// either of them has changed.
    pub(super) fn schedule_shortcuts(self: &Rc<Self>) {
        if self.compositor.is_none() {
            return;
        }
        if self.shortcuts.is_updating.replace(true) {
            self.shortcuts.needs_update.set(true);
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                let Some(this) = this.upgrade() else { return };
                this.shortcuts.needs_update.set(false);
                this.update_shortcuts().await;
                if !this.shortcuts.needs_update.get() {
                    this.shortcuts.is_updating.set(false);
                    return;
                }
            }
        });
    }

    async fn update_shortcuts(self: &Rc<Self>) {
        let (file, rules_file, program, shortcuts) = {
            let loaded_settings = self.loaded_settings.borrow();
            let program = loaded_settings.folders.programs.join("ostrobar");
            (
                loaded_settings.folders.shortcuts_file(),
                loaded_settings.folders.capture_rules_file(),
                program,
                loaded_settings.keys.shortcuts(&self.wanted_pill_names()),
            )
        };
        // A guest bar doesn't give the compositor any keys, because they belong to the desktop's own bar.
        let writes_file = !window::is_secondary_bar();
        let compositor_keys = match gio::spawn_blocking(move || {
            sync_shortcuts((&file, &rules_file), &program, shortcuts, writes_file)
        })
        .await
        {
            Ok(Ok(compositor_keys)) => compositor_keys,
            Ok(Err(e)) => return log::warn!("the compositor's keys can't be read: {e}"),
            Err(_) => return,
        };
        if self.shortcuts.compositor_keys.borrow().as_ref() == Some(&compositor_keys) {
            return;
        }
        self.shortcuts.compositor_keys.replace(Some(compositor_keys));
        if self.update_problems(&self.loaded_settings.borrow()) {
            self.refill_bars();
        }
        self.tell_managers_of_change();
    }

    fn wanted_pill_names(&self) -> BTreeSet<String> {
        self.wanted_pills.borrow().keys().cloned().collect()
    }

    /// Returns a problem for each of the bar's keys that something else uses too, with suggestions of keys
    /// that are free.
    pub(super) fn key_problems(&self, loaded_settings: &LoadedSettings) -> Vec<Problem> {
        let compositor_keys = self.shortcuts.compositor_keys.borrow();
        let (other_keys, is_loaded) = compositor_keys
            .as_ref()
            .map(|compositor_keys| {
                (to_compositor_keys(&compositor_keys.binds), compositor_keys.missing_line.is_none())
            })
            .unwrap_or_default();
        let mut problems =
            loaded_settings.keys.find_clashes(&self.wanted_pill_names(), &other_keys, is_loaded);
        let known_problems: Vec<_> = loaded_settings.keys.problems.iter().chain(&problems).cloned().collect();
        problems.extend(loaded_settings.keys.suggest_free_keys(&known_problems, &other_keys));
        problems
    }

    /// Returns all the keys, for the pills that manage the bar.
    pub(super) fn keys_as_json(&self) -> Json {
        let (loaded_settings, compositor_keys) =
            (self.loaded_settings.borrow(), self.shortcuts.compositor_keys.borrow());
        let parts = keymap::describe_parts(
            &loaded_settings,
            &self.wanted_pill_names(),
            &self.problems.borrow(),
            compositor_keys.is_some(),
        );
        let binds = compositor_keys
            .as_ref()
            .map(|compositor_keys| compositor::combine_digits(&compositor_keys.binds))
            .unwrap_or_default();
        let others: Vec<_> = binds.iter().filter(|bind| !bind.is_ours).map(|bind| {
            let label = bind.command.as_deref().map(|command| keymap::command_name(&loaded_settings, command)).unwrap_or_default();
            json!({ "keys": bind.key_label, "does": bind.action, "label": label, "note": bind.description, "digits": bind.digit_range })
        }).collect();
        let missing_line =
            compositor_keys.as_ref().and_then(|compositor_keys| compositor_keys.missing_line.as_ref());
        let missing_line = missing_line.map(|(file, line)| json!({ "file": file, "line": line }));
        json!({ "parts": parts, "others": others, "needs": missing_line })
    }

    /// Writes the keys of an action into the user's file.
    pub(super) fn set_keys(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let (path, change) = {
            let loaded_settings = self.loaded_settings.borrow();
            (loaded_settings.folders.user_keys(), loaded_settings.keys.read_change(data)?)
        };
        self.change_file(&path, keys::NEW_KEYS_TEXT, |text| {
            ostrobar_core::edit::change_object(text, &change.0, &change.1)
        })?;
        Ok(Json::Null)
    }

    /// Adds vim's keys to the arrow keys in the user's file, or removes them. This is needed only if that
    /// file sets the arrow keys itself.
    pub(super) fn set_vim_keys(self: &Rc<Self>, is_on: bool) -> Result<(), String> {
        let path = self.loaded_settings.borrow().folders.user_keys();
        let text =
            folders::read_file(&path).map_err(|e| format!("{}: {e}", path.display()))?.unwrap_or_default();
        match keys::with_vim_keys(&text, is_on) {
            Some(_) => self.change_file(&path, keys::NEW_KEYS_TEXT, |text| keys::with_vim_keys(text, is_on)),
            None => Ok(()),
        }
    }
}

fn to_compositor_keys(binds: &[Bind]) -> Vec<CompositorKey> {
    let describe_bind = |bind: &Bind| {
        Some(CompositorKey {
            key: Key::from_text(bind.key.as_ref()?)?,
            shown_key: bind.key_label.clone(),
            description: if bind.action.chars().count() > MAX_DESCRIPTION_CHARS {
                bind.action.chars().take(MAX_DESCRIPTION_CHARS).chain(['…']).collect()
            } else {
                bind.action.clone()
            },
            command: bind.command.clone(),
            is_from_bar: bind.is_ours,
        })
    };
    binds.iter().filter_map(describe_bind).collect()
}

/// Reads the compositor's keys, and writes the file from which it reads the bar's shortcuts. It can take a
/// while, so don't call it on the bar's main thread. The file loads `rules_file`, with what captures hide.
fn sync_shortcuts(
    (file, rules_file): (&Path, &Path),
    program: &Path,
    mut shortcuts: Vec<Shortcut>,
    writes_file: bool,
) -> std::io::Result<CompositorKeys> {
    let compositor = compositor::current().ok_or(std::io::ErrorKind::NotConnected)?;
    let binds = compositor.binds()?;
    let missing_line = compositor.missing_config_line(file);
    let others: Vec<_> = binds
        .iter()
        .filter(|bind| !bind.is_ours)
        .filter_map(|bind| Key::from_text(bind.key.as_ref()?))
        .collect();
    for shortcut in &mut shortcuts {
        shortcut.keys.retain(|key| Key::from_text(key).is_some_and(|key| !others.contains(&key)));
    }
    let text = compositor.shortcuts_file_text(program, &shortcuts, rules_file);
    if writes_file && folders::read_file(file)?.as_deref() != Some(&text) {
        files::save(file, &text)?;
        // The compositor then tells the bar that it has read its config, and all of this is done once more.
        if missing_line.is_none() {
            compositor.reload()?;
        }
    }
    Ok(CompositorKeys { binds, missing_line })
}
