//! `ostrobar prompter`: a text that scrolls near the camera while the user presents or records. It is hidden in captures.
//! docs/developing/prompter.md tells why it is built like this.

mod reading;
mod settings;
mod style;
mod text;
mod window;

use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{folders::Folders, loaded_settings::LoadedSettings};
use settings::Action;
use std::{
    cell::{Cell, OnceCell, RefCell},
    fs::{self, File},
    io::Read,
    process::ExitCode,
    rc::Rc,
};
use text::{MAX_TEXT_BYTES, Text};
use window::Prompter;

const APP_ID: &str = "io.github.ostropunk.Ostrobar.Prompter";
/// What another run of the program asks the open prompter to do: read another text, or carry out an [`Action`].
const READ_ACTION: &str = "read";
const DO_ACTION: &str = "do";
const HELP: &str = "ostrobar prompter [--screen NAME] FILE   scrolls a text near the camera
ostrobar prompter [--screen NAME] -      the same, with the text from another program
ostrobar prompter ACTION                 steers the prompter that is open:
                                         toggle, forward, back, nextLine, previousLine,
                                         faster, slower, restart, paste or close";

/// What the user wants.
#[derive(Debug, PartialEq)]
enum Request {
    Read { screen: Option<String>, source: String },
    Do(Action),
}

fn read_arguments(arguments: &[String]) -> Option<Request> {
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let (screen, source) = match arguments[..] {
        [word] => match Action::from_name(word) {
            Some(action) => return Some(Request::Do(action)),
            None => (None, word),
        },
        ["--screen", screen, source] => (Some(screen.to_owned()), source),
        _ => return None,
    };
    let is_option = source.starts_with('-') && source != "-";
    (!is_option).then(|| Request::Read { screen, source: source.into() })
}

/// Reads the text from a file, or from the standard input if `source` is "-".
fn read_source(source: &str) -> Result<Text, String> {
    // Reading a named pipe that nobody writes to would wait for ever.
    if source != "-" && !fs::metadata(source).map_err(|e| e.to_string())?.is_file() {
        return Err("it isn't an ordinary file".into());
    }
    let mut bytes = Vec::new();
    // One byte more than the longest text shows that it is too long.
    let limit = MAX_TEXT_BYTES as u64 + 1;
    let result = if source == "-" {
        std::io::stdin().lock().take(limit).read_to_end(&mut bytes)
    } else {
        File::open(source).and_then(|file| file.take(limit).read_to_end(&mut bytes))
    };
    result.map_err(|e| e.to_string())?;
    Text::read(&bytes)
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let Some(request) = read_arguments(&arguments) else {
        println!("{HELP}");
        let is_help = matches!(arguments.first().map(String::as_str), None | Some("--help" | "-h"));
        return if is_help { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    };
    match run(request) {
        Ok(exit_code) => exit_code,
        Err(problem) => {
            eprintln!("ostrobar prompter: {problem}");
            ExitCode::FAILURE
        }
    }
}

fn run(request: Request) -> Result<ExitCode, String> {
    let app = gtk::Application::new(Some(APP_ID), gio::ApplicationFlags::default());
    app.register(gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    let is_open = app.is_remote();
    let (text, screen) = match request {
        Request::Do(_) if !is_open => return Err("no prompter is open".into()),
        Request::Do(action) => {
            let name = Action::ALL.iter().find(|(known_action, _)| *known_action == action);
            app.activate_action(DO_ACTION, name.map(|(_, name)| name.to_variant()).as_ref());
            return finish_sending(&app);
        }
        Request::Read { screen, source } => {
            let text = read_source(&source).map_err(|problem| format!("{source}: {problem}"))?;
            (text, screen)
        }
    };
    if is_open && screen.is_some() {
        return Err("a prompter is open already. Close it first, to open one on another screen".into());
    }
    if is_open {
        app.activate_action(READ_ACTION, Some(&text.shown_text.to_variant()));
        return finish_sending(&app);
    }
    let folders = Folders::of_this_program()?;
    let prompter: Rc<OnceCell<Rc<Prompter>>> = Rc::default();
    add_actions(&app, &prompter);
    let (first_text, has_failed) = (RefCell::new(Some(text)), Rc::new(Cell::new(false)));
    let has_failed_to_open = has_failed.clone();
    app.connect_activate(move |app| {
        let Some(text) = first_text.take() else { return };
        let loaded_settings = LoadedSettings::read(folders.clone());
        match Prompter::open(app, loaded_settings, screen.as_deref(), text) {
            Ok(new_prompter) => _ = prompter.set(new_prompter),
            Err(problem) => {
                eprintln!("ostrobar prompter: {problem}");
                has_failed_to_open.set(true);
            }
        }
    });
    let exit_code = app.run_with_args::<&str>(&[]);
    let is_success = exit_code == glib::ExitCode::SUCCESS && !has_failed.get();
    Ok(if is_success { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Waits until the open prompter has been sent everything.
fn finish_sending(app: &gtk::Application) -> Result<ExitCode, String> {
    let connection = app.dbus_connection().ok_or("the session bus isn't running")?;
    connection.flush_sync(gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

/// Lets another run of the program steer this one.
fn add_actions(app: &gtk::Application, prompter: &Rc<OnceCell<Rc<Prompter>>>) {
    let add_action = |name, run_action: fn(&Rc<Prompter>, &str)| {
        let action = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
        let prompter = prompter.clone();
        action.connect_activate(move |_, parameter| {
            if let (Some(prompter), Some(word)) = (prompter.get(), parameter.and_then(glib::Variant::str)) {
                run_action(prompter, word);
            }
        });
        app.add_action(&action);
    };
    add_action(READ_ACTION, |prompter, text| prompter.set_text(Text::new(text)));
    add_action(DO_ACTION, |prompter, name| {
        if let Some(action) = Action::from_name(name) {
            prompter.run_action(action);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_a_text_or_an_action() {
        let read =
            |line: &str| read_arguments(&line.split_whitespace().map(ToOwned::to_owned).collect::<Vec<_>>());
        let from = |screen: Option<&str>, source: &str| {
            Some(Request::Read { screen: screen.map(ToOwned::to_owned), source: source.into() })
        };
        assert_eq!(read("toggle"), Some(Request::Do(Action::Toggle)));
        assert_eq!(read("speech.txt"), from(None, "speech.txt"));
        assert_eq!(read("./toggle"), from(None, "./toggle"));
        assert_eq!(read("--screen DP-1 -"), from(Some("DP-1"), "-"));
        for wrong in ["", "--help", "--screen DP-1", "a b", "--screen DP-1 --fast"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_file_that_isnt_a_text_is_a_problem() {
        for not_a_file in ["/dev/zero", "/tmp"] {
            assert!(read_source(not_a_file).unwrap_err().contains("ordinary file"), "{not_a_file}");
        }
        assert!(read_source("/no/such/file").is_err());
    }
}
