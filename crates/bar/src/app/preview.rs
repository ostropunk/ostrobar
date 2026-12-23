//! Shows the colours of a theme while the user is making it, and saves it as one of the user's own themes.

use super::{App, write_whole};
use crate::style;
use gtk::glib;
use gtk4 as gtk;
use ostrobar_core::{edit, own_theme};
use serde_json::{Value as Json, json};
use std::rc::Rc;

impl App {
    /// Shows these colours over the current theme's, or the theme's own again if `data` is null. Nothing is
    /// written.
    pub(super) fn preview(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let worn = if data.is_null() { None } else { Some(own_theme::preview(data)?) };
        self.setup.borrow_mut().try_on(worn);
        self.look_soon();
        Ok(Json::Null)
    }

    /// Ends the preview, because the pill in which the theme was being made is gone.
    pub(super) fn no_preview(self: &Rc<Self>) {
        if self.setup.borrow().is_tried() {
            self.setup.borrow_mut().try_on(None);
            self.look_soon();
        }
    }

    /// Saves the colours as one of the user's themes, and makes that the current theme.
    pub(super) fn save_theme(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let (name, path, text) = own_theme::file(&self.setup.borrow().folders, data)?;
        write_whole(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        self.change_config(|config| edit::value(config, "theme", Some(&json!(name))))?;
        {
            // The file has the same colours as the preview, so nothing is drawn until the file has been read.
            let mut setup = self.setup.borrow_mut();
            setup.no_longer("theme");
            setup.try_on(None);
        }
        self.keep_now();
        self.read_soon();
        Ok(json!({ "theme": name }))
    }

    /// Draws the bars again in the new colours, once for several changes in a row. No files are read, because
    /// none have changed.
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
