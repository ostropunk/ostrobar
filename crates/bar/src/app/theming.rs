//! Gives the other apps the bar's theme, with the program `ostrobar-theming`. It runs at the start and each
//! time the theme changes.

use super::{App, programs::run_program};
use crate::window;
use gtk::glib;
use gtk4 as gtk;
use serde_json::Value as Json;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// How long to wait for more changes first. A config and a theme are often written in more than one step.
const CHANGE_SETTLE_TIME: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Theming {
    /// What the apps were told last.
    last_sent: RefCell<String>,
    /// Whether the apps are being given the theme, or are about to be. If something changes meanwhile, `needs_update`
    /// is set and it is done once again.
    is_updating: Cell<bool>,
    needs_update: Cell<bool>,
}

impl App {
    /// Gives the apps the theme in a moment. A guest bar doesn't do this, because the desktop's apps follow
    /// the theme of its own bar.
    pub(super) fn schedule_app_theming(self: &Rc<Self>) {
        if window::is_secondary_bar() {
            return;
        }
        if self.theming.is_updating.replace(true) {
            self.theming.needs_update.set(true);
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(CHANGE_SETTLE_TIME).await;
                let Some(this) = this.upgrade() else { return };
                // The theme is still changing, for example while the user picks a colour. Wait until that is
                // over.
                if this.theming.needs_update.replace(false) {
                    continue;
                }
                this.theme_apps().await;
                if !this.theming.needs_update.get() {
                    this.theming.is_updating.set(false);
                    return;
                }
            }
        });
    }

    async fn theme_apps(&self) {
        let theme_data = {
            let wallpaper = self.automations.borrow().wallpaper();
            self.loaded_settings.borrow().theme_for_apps(wallpaper.as_deref()).to_string()
        };
        if *self.theming.last_sent.borrow() == theme_data {
            return;
        }
        self.theming.last_sent.borrow_mut().clone_from(&theme_data);
        match self.run_theming(None, Some(theme_data)).await {
            Ok(output) => output.lines().for_each(|line| log::info!("theme: {line}")),
            Err(e) => log::warn!("the other apps can't have the theme: {e}"),
        }
        // The wallpaper may have changed, and the pills that manage the bar show it.
        self.tell_managers_of_change();
    }

    /// Tells a pill that manages the bar which of the installed apps can have the theme.
    pub(super) fn send_themable_apps(self: &Rc<Self>, answer: impl FnOnce(Result<Json, String>) + 'static) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let output = this.run_theming(Some("--apps"), None).await;
            answer(output.and_then(|output| serde_json::from_str(&output).map_err(|e| e.to_string())));
        });
    }

    async fn run_theming(&self, option: Option<&str>, theme_data: Option<String>) -> Result<String, String> {
        let command = {
            let folders = &self.loaded_settings.borrow().folders;
            let mut command = vec![folders.programs.join("ostrobar-theming").into_os_string()];
            command.extend(option.map(Into::into));
            command.extend([folders.app_themes_folder().into(), folders.theme_templates_folder().into()]);
            command
        };
        run_program(&command, theme_data).await
    }
}
