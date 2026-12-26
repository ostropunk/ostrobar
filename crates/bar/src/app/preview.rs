//! Shows the colours of a theme while the user is making it, and saves it as one of the user's own themes.

use super::App;
use crate::style;
use gtk::glib;
use gtk4 as gtk;
use ostrobar_core::{edit, files, own_theme};
use serde_json::{Value as Json, json};
use std::rc::Rc;

impl App {
    /// Shows these colours over the current theme's, or the theme's own again if `data` is null. Nothing is
    /// written.
    pub(super) fn preview_theme(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let colors = if data.is_null() { None } else { Some(own_theme::read_preview(data)?) };
        self.loaded_settings.borrow_mut().set_theme_preview(colors);
        self.schedule_recolor();
        Ok(Json::Null)
    }

    /// Ends the preview, because the pill in which the theme was being made is gone.
    ///
    /// This is done a moment later, because the settings can't be changed while the bars are built from them.
    pub(super) fn end_preview(self: &Rc<Self>) {
        if !self.loaded_settings.borrow().has_theme_preview() {
            return;
        }
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.loaded_settings.borrow_mut().set_theme_preview(None);
                this.schedule_recolor();
            }
        });
    }

    /// Saves the colours as one of the user's themes, and makes that the current theme.
    pub(super) fn save_and_use_theme(self: &Rc<Self>, data: &Json) -> Result<Json, String> {
        let (name, path, text) = own_theme::build_theme_file(&self.loaded_settings.borrow().folders, data)?;
        files::save(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        self.change_config(|config| edit::set_value(config, "theme", Some(&json!(name))))?;
        {
            // The file has the same colours as the preview, so nothing is drawn until the file has been read.
            let mut loaded_settings = self.loaded_settings.borrow_mut();
            loaded_settings.drop_temporary_choice("theme");
            loaded_settings.set_theme_preview(None);
        }
        self.save_choices();
        self.schedule_settings_read();
        Ok(json!({ "theme": name }))
    }

    /// Draws the bars again in the new colours, once for several changes in a row. No files are read, because
    /// none have changed.
    fn schedule_recolor(self: &Rc<Self>) {
        if self.is_recolor_due.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.is_recolor_due.set(false);
                this.css.load_from_string(&style::css(&this.loaded_settings.borrow().theme));
                this.rebuild_bars();
                this.schedule_app_theming();
            }
        });
    }
}
