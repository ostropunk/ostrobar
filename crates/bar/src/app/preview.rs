//! A theme on its way: its colours are worn while someone who manages the bar makes it, and then kept as one of the user's.

use super::{App, write_whole};
use crate::style;
use gtk::glib;
use gtk4 as gtk;
use ostrobar_core::{edit, own_theme};
use serde_json::{Value as Json, json};
use std::rc::Rc;

impl App {
    /// Colours over the theme's, or null: as it was. Nothing's written.
    pub(super) fn preview(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let worn = if data.is_null() { None } else { Some(own_theme::preview(data)?) };
        self.setup.borrow_mut().try_on(worn);
        self.look_soon();
        Ok(Json::Null)
    }

    /// Who was making one is gone.
    pub(super) fn no_preview(self: &Rc<Self>) {
        if self.setup.borrow().is_tried() {
            self.setup.borrow_mut().try_on(None);
            self.look_soon();
        }
    }

    /// Written as a theme of the user's, and that's the one that's on.
    pub(super) fn save_theme(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let (name, path, text) = own_theme::file(&self.setup.borrow().folders, data)?;
        write_whole(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        self.change_config(|config| edit::value(config, "theme", Some(&json!(name))))?;
        {
            // (its file has the same colours: nothing's drawn until that's read)
            let mut setup = self.setup.borrow_mut();
            setup.no_longer("theme");
            setup.try_on(None);
        }
        self.keep_now();
        self.read_soon();
        Ok(json!({ "theme": name }))
    }

    /// The bars in other colours, once for all that's changed now. (No file is another.)
    fn look_soon(self: &Rc<Self>) {
        if self.looking.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.looking.set(false);
                this.css.load_from_string(&style::css(&this.setup.borrow().theme));
                this.rebuild();
                this.theme_apps_soon();
            }
        });
    }
}
