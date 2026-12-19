//! The other apps in the bar's theme: `ostrobar-theming` is told of it, at the start and whenever it's another.

use super::App;
use crate::window;
use gtk::{gio, glib};
use gtk4 as gtk;
use serde_json::Value as Json;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// A config and a theme are often written in more than one go.
const RESTS: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Theming {
    /// What the apps were told last.
    told: RefCell<String>,
    /// It's about to, or at it: what comes now is for after that.
    busy: Cell<bool>,
    more: Cell<bool>,
}

impl App {
    /// Not a guest: the desktop's apps have the theme of the bar that's there.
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
                // (a colour on its way: once it's there)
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
        // (the wallpaper is another)
        self.tell_managers();
    }

    /// The installed apps that can have the theme, for who manages the bar.
    pub(super) fn tell_apps(self: &Rc<Self>, answer: impl FnOnce(Result<Json, String>) + 'static) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let said = this.run_theming(Some("--apps"), None).await;
            answer(said.and_then(|said| serde_json::from_str(&said).map_err(|e| e.to_string())));
        });
    }

    /// What it answers; what went wrong in it is in the log.
    async fn run_theming(&self, how: Option<&str>, order: Option<String>) -> Result<String, String> {
        let command = {
            let folders = &self.setup.borrow().folders;
            let mut command = vec![folders.programs.join("ostrobar-theming").into_os_string()];
            command.extend(how.map(Into::into));
            command.extend([folders.theming().into(), folders.templates().into()]);
            command
        };
        let command: Vec<_> = command.iter().map(std::ffi::OsString::as_os_str).collect();
        let mut flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE;
        flags.set(gio::SubprocessFlags::STDIN_PIPE, order.is_some());
        let said = match gio::Subprocess::newv(&command, flags) {
            Ok(program) => program.communicate_utf8_future(order).await,
            Err(e) => Err(e),
        };
        let (done, wrong) = said.map_err(|e| e.message().to_owned())?;
        wrong.iter().flat_map(|all| all.lines()).for_each(|line| log::warn!("theme: {line}"));
        Ok(done.map(Into::into).unwrap_or_default())
    }
}
