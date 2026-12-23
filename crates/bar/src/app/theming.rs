//! Gives the other apps the bar's theme, with the program `ostrobar-theming`. It runs at the start and each
//! time the theme changes.

use super::{App, programs::run};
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
const RESTS: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Theming {
    /// What the apps were told last.
    told: RefCell<String>,
    /// Whether the apps are being given the theme, or are about to be. If something changes meanwhile, `more`
    /// is set and it is done once again.
    busy: Cell<bool>,
    more: Cell<bool>,
}

impl App {
    /// Gives the apps the theme in a moment. A guest bar doesn't do this, because the desktop's apps follow
    /// the theme of its own bar.
    pub(super) fn theme_apps_soon(self: &Rc<Self>) {
        if window::guest() {
            return;
        }
        if self.theming.busy.replace(true) {
            self.theming.more.set(true);
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(RESTS).await;
                let Some(this) = this.upgrade() else { return };
                // The theme is still changing, for example while the user picks a colour. Wait until that is
                // over.
                if this.theming.more.replace(false) {
                    continue;
                }
                this.theme_apps().await;
                if !this.theming.more.get() {
                    this.theming.busy.set(false);
                    return;
                }
            }
        });
    }

    async fn theme_apps(&self) {
        let order = {
            let wallpaper = self.automations.borrow().wallpaper();
            self.setup.borrow().for_apps(wallpaper.as_deref()).to_string()
        };
        if *self.theming.told.borrow() == order {
            return;
        }
        self.theming.told.borrow_mut().clone_from(&order);
        match self.run_theming(None, Some(order)).await {
            Ok(done) => done.lines().for_each(|line| log::info!("theme: {line}")),
            Err(e) => log::warn!("the other apps can't have the theme: {e}"),
        }
        // The wallpaper may have changed, and the pills that manage the bar show it.
        self.tell_managers();
    }

    /// Tells a pill that manages the bar which of the installed apps can have the theme.
    pub(super) fn tell_apps(self: &Rc<Self>, answer: impl FnOnce(Result<Json, String>) + 'static) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let said = this.run_theming(Some("--apps"), None).await;
            answer(said.and_then(|said| serde_json::from_str(&said).map_err(|e| e.to_string())));
        });
    }

    async fn run_theming(&self, how: Option<&str>, order: Option<String>) -> Result<String, String> {
        let command = {
            let folders = &self.setup.borrow().folders;
            let mut command = vec![folders.programs.join("ostrobar-theming").into_os_string()];
            command.extend(how.map(Into::into));
            command.extend([folders.theming().into(), folders.templates().into()]);
            command
        };
        run(&command, order).await
    }
}
