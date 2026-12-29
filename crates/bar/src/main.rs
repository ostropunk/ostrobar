//! The bar: one window for each screen and edge, and one program for each pill.

mod app;
mod apps;
mod ask;
mod bar_copy;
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
mod lens;
mod listening;
mod log;
mod modes;
mod nav;
mod nodes;
mod own_cards;
mod pane;
mod playhead;
mod popups;
mod scope;
mod screen_bar;
mod screen_power;
mod screen_reader;
mod sheet;
mod style;
mod surface;
mod tab;
mod text_area;
mod timer;
mod watch;
mod window;

use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{folders::Folders, restarter::RESTARTER_VARIABLE};
use std::{os::unix::process::CommandExt, process::Command};

const APP_ID: &str = "io.github.ostropunk.Ostrobar";

fn main() -> glib::ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("setup") => return replace_with("ostrobar-setup", &arguments[1..]),
        Some("report") => return replace_with("ostrobar-setup", &["--report".into()]),
        Some("log") => return show_log(&arguments[1..]),
        Some("restart") => return commands::send_command(&["bar".into(), "restart".into()]),
        Some("prompter") => return replace_with("ostrobar-prompter", &arguments[1..]),
        Some("fetch") => return replace_with("ostrobar-theming", &arguments),
        _ => {}
    }
    if !arguments.is_empty() {
        return commands::send_command(&arguments);
    }
    log::start();
    let folders = match Folders::of_this_program() {
        Ok(folders) => folders,
        Err(error) => {
            ::log::error!("{error}");
            return glib::ExitCode::FAILURE;
        }
    };
    if !window::is_secondary_bar() && !follow_restarter() {
        if app::updated::has_handover() {
            // The bar before this one had no restarter. What it left can only be read by this process.
            ::log::info!(
                "the bar won't start again if it crashes, until `ostrobar restart` has been run once"
            );
        } else {
            let program = folders.programs.join("ostrobar");
            let error = Command::new(folders.programs.join("ostrobar-restarter")).arg(program).exec();
            ::log::warn!("the bar won't start again if it crashes: {error}");
        }
    }
    // There is only one bar. If the bar is started a second time, the first one only logs that it is already
    // running.
    let app = gtk::Application::new(Some(APP_ID), gio::ApplicationFlags::default());
    let running_bar = std::cell::OnceCell::new();
    app.connect_activate(move |app| {
        if running_bar.get().is_some() {
            ::log::info!("already running");
            return;
        }
        match app::App::start(app, folders.clone()) {
            Some(bar) => _ = running_bar.set(bar),
            None => ::log::error!("no display"),
        }
    });
    for signal in [SIGINT, SIGTERM] {
        let app = app.clone();
        glib_unix::unix_signal_add_local(signal, move || {
            app.quit();
            // Without this, a second signal would end the bar at once, before it has stopped its pills. There is
            // often a second one, because the bar also gets a signal when ostrobar-restarter ends.
            glib::ControlFlow::Continue
        });
    }
    let exit_code = app.run_with_args::<&str>(&[]);
    if let Some(error) = app::updated::start_replacement_bar() {
        ::log::error!("the new bar can't be started: {error}");
        return glib::ExitCode::FAILURE;
    }
    exit_code
}

/// Makes this bar end when ostrobar-restarter does. Returns false if that program didn't start this bar.
fn follow_restarter() -> bool {
    // A program that the bar starts gets the variable too, but has another parent.
    let parent = rustix::process::getppid().map(|parent| parent.to_string());
    if parent.is_none() || parent != std::env::var(RESTARTER_VARIABLE).ok() {
        return false;
    }
    if let Err(e) = rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::TERM)) {
        ::log::warn!("the bar won't end together with ostrobar-restarter: {e}");
    }
    true
}

/// Replaces this program with another of the bar's programs, which doesn't need a desktop.
fn replace_with(name: &str, arguments: &[String]) -> glib::ExitCode {
    let program = std::env::current_exe().unwrap_or_default().with_file_name(name);
    replace_process(Command::new(program).args(arguments))
}

/// Shows the log since the computer started. `extra_arguments` are extra arguments for journalctl, such as "-f" to
/// follow it.
fn show_log(extra_arguments: &[String]) -> glib::ExitCode {
    replace_process(
        Command::new("journalctl").args(["--user", "-b", "-t", log::LOG_NAME]).args(extra_arguments),
    )
}

fn replace_process(program: &mut Command) -> glib::ExitCode {
    // The code after `exec` runs only if the program couldn't be started.
    let error = program.exec();
    eprintln!("ostrobar: {} can't be started: {error}", program.get_program().display());
    glib::ExitCode::FAILURE
}

const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
