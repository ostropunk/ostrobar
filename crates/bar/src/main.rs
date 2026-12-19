//! The bar: a window per screen and edge, and a program per pill.

mod app;
mod apps;
mod area;
mod ask;
mod bars;
mod canvas;
mod captures;
mod centred;
mod choices;
mod commands;
mod cover;
mod elements;
mod hub;
mod idle;
mod indicator;
mod large;
mod listening;
mod log;
mod modes;
mod nav;
mod nodes;
mod own;
mod pane;
mod playhead;
mod popups;
mod rail;
mod reader;
mod scope;
mod sheet;
mod style;
mod surface;
mod tab;
mod watch;
mod window;

use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::folders::Folders;
use std::path::{Path, PathBuf};

const ID: &str = "io.github.ostropunk.OstrobarRs";

fn main() -> glib::ExitCode {
    log::start();
    let words: Vec<_> = std::env::args().skip(1).collect();
    if !words.is_empty() {
        return commands::give(&words);
    }
    let Some((shipped, programs)) = own_folders() else {
        ::log::error!(
            "config.default.json, themes/ and languages/ aren't found: set OSTROBAR_SHIPPED to their folder"
        );
        return glib::ExitCode::FAILURE;
    };
    let Some(folders) = Folders::new(shipped, programs, |name| std::env::var(name).ok()) else {
        ::log::error!("no home folder: HOME isn't set");
        return glib::ExitCode::FAILURE;
    };
    // (one bar: started again, it only says it's there)
    let app = gtk::Application::new(Some(ID), gio::ApplicationFlags::default());
    let running = std::cell::OnceCell::new();
    app.connect_activate(move |app| {
        if running.get().is_some() {
            ::log::info!("already running");
            return;
        }
        match app::App::start(app, folders.clone()) {
            Some(bar) => _ = running.set(bar),
            None => ::log::error!("no display"),
        }
    });
    for signal in [SIGINT, SIGTERM] {
        let app = app.clone();
        glib_unix::unix_signal_add_local(signal, move || {
            app.quit();
            glib::ControlFlow::Break
        });
    }
    app.run_with_args::<&str>(&[])
}

const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

/// Where the files that come with the bar are, and where its pills' programs are: beside this one.
fn own_folders() -> Option<(PathBuf, PathBuf)> {
    let programs = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let is_it = |folder: &Path| folder.join("config.default.json").is_file();
    let shipped = match std::env::var_os("OSTROBAR_SHIPPED") {
        Some(folder) => Some(PathBuf::from(folder)),
        // installed: <prefix>/bin and <prefix>/share; being developed: somewhere over target/
        None => programs
            .ancestors()
            .flat_map(|folder| [folder.join("share/ostrobar-rs"), folder.to_path_buf()])
            .find(|folder| is_it(folder)),
    };
    Some((shipped.filter(|folder| is_it(folder))?, programs))
}
