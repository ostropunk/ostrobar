//! The other apps in the bar's theme: `ostrobar-theming` is told of it, at the start and whenever it's another.

use super::App;
use crate::window;
use gtk::{gio, glib};
use gtk4 as gtk;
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
                this.theming.more.set(false);
                this.theme_apps().await;
                if !this.theming.more.get() {
                    this.theming.busy.set(false);
                    return;
                }
            }
        });
    }

    async fn theme_apps(&self) {
        let (order, command) = {
            let setup = self.setup.borrow();
            let folders = &setup.folders;
            let command = [folders.programs.join("ostrobar-theming"), folders.theming(), folders.templates()];
            let wallpaper = self.automations.borrow().wallpaper();
            (
                setup.for_apps(wallpaper.as_deref()).to_string(),
                command.map(std::path::PathBuf::into_os_string),
            )
        };
        if *self.theming.told.borrow() == order {
            return;
        }
        self.theming.told.borrow_mut().clone_from(&order);
        let flags = gio::SubprocessFlags::STDIN_PIPE
            | gio::SubprocessFlags::STDOUT_PIPE
            | gio::SubprocessFlags::STDERR_PIPE;
        let program = gio::Subprocess::newv(&command.each_ref().map(std::ffi::OsString::as_os_str), flags);
        let said = match program {
            Ok(program) => program.communicate_utf8_future(Some(order)).await,
            Err(e) => Err(e),
        };
        match said {
            Ok((done, wrong)) => {
                done.iter().flat_map(|all| all.lines()).for_each(|line| log::info!("theme: {line}"));
                wrong.iter().flat_map(|all| all.lines()).for_each(|line| log::warn!("theme: {line}"));
            }
            Err(e) => log::warn!("the other apps can't have the theme: {}", e.message()),
        }
        // (the wallpaper is another)
        self.tell_managers();
    }
}
