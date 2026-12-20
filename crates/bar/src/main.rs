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
use std::{os::unix::process::CommandExt, process::Command};

const ID: &str = "io.github.ostropunk.OstrobarRs";

fn main() -> glib::ExitCode {
    let words: Vec<_> = std::env::args().skip(1).collect();
    match words.first().map(String::as_str) {
        Some("setup") => return instead("ostrobar-setup", &words[1..]),
        Some("report") => return instead("ostrobar-setup", &["--report".into()]),
        Some("log") => return its_log(&words[1..]),
        Some("restart") => return commands::give(&["bar".into(), "restart".into()]),
        Some("fetch") => return instead("ostrobar-theming", &words),
        _ => {}
    }
    if !words.is_empty() {
        return commands::give(&words);
    }
    log::start();
    let folders = match Folders::of_this_program() {
        Ok(folders) => folders,
        Err(why) => {
            ::log::error!("{why}");
            return glib::ExitCode::FAILURE;
        }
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
    let done = app.run_with_args::<&str>(&[]);
    if let Some(why) = app::updated::go_on() {
        ::log::error!("the new bar can't be started: {why}");
        return glib::ExitCode::FAILURE;
    }
    done
}

/// A program of its own, that needs no desktop, in this one's place.
fn instead(name: &str, words: &[String]) -> glib::ExitCode {
    let program = std::env::current_exe().unwrap_or_default().with_file_name(name);
    become_it(Command::new(program).args(words))
}

/// Since the computer's start. `more`: what journalctl is to have too, "-f" to follow it.
fn its_log(more: &[String]) -> glib::ExitCode {
    become_it(Command::new("journalctl").args(["--user", "-b", "-t", log::NAME]).args(more))
}

fn become_it(program: &mut Command) -> glib::ExitCode {
    // (only here if it couldn't be started)
    let why = program.exec();
    eprintln!("ostrobar-rs: {} can't be started: {why}", program.get_program().display());
    glib::ExitCode::FAILURE
}

const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
