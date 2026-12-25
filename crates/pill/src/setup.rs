//! A pill's own set-up, which asks questions in a terminal. A pill has one if its `<Name>Config.json` says
//! `"setup": true`. `ostrobar setup` then runs the pill's program with the argument `setup`, in the pill's
//! folder.

use crate::load_texts_in;
use ostrobar_core::{
    Object, config, folders::Folders, language::Language, pills, problem::TextValue, terminal,
};
use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
use std::{
    env, fs, io,
    path::PathBuf,
    process::{Command, ExitCode},
};

/// The parts of a set-up that each pill writes itself.
pub struct SetupSteps {
    /// Describes in one line what is set up. `None` means that nothing is.
    pub status: fn(&SetupSession) -> Option<String>,
    pub run: fn(&mut SetupSession) -> Result<(), String>,
    /// Removes what `run` changed outside the bar.
    pub undo: Option<fn(&SetupSession)>,
}

pub struct SetupSession {
    texts: Language,
    bar_texts: Language,
    /// Only show what would be done, without changing anything.
    pub is_dry_run: bool,
    /// The pill's settings, as they are now.
    pub settings: Object,
    pub folders: Folders,
    changes: Object,
}

/// Runs the set-up if the program was started for it. Otherwise returns `None`.
pub fn run_setup_if_asked(steps: &SetupSteps) -> Option<ExitCode> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let ["setup", options @ ..] = &arguments[..] else { return None };
    let mut session = match SetupSession::new(options == ["--dry-run"]) {
        Ok(session) => session,
        Err(reason) => {
            eprintln!("{reason}");
            return Some(ExitCode::FAILURE);
        }
    };
    Some(match (options, steps.undo) {
        (["--status"], _) => match (steps.status)(&session) {
            Some(status) => {
                println!("{status}");
                ExitCode::SUCCESS
            }
            None => ExitCode::FAILURE,
        },
        (["--undo"], Some(undo)) => {
            undo(&session);
            ExitCode::SUCCESS
        }
        ([] | ["--dry-run"], _) => match (steps.run)(&mut session).and_then(|()| session.save_changes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(reason) => {
                eprintln!("{reason}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("setup [--status | --undo | --dry-run]");
            ExitCode::FAILURE
        }
    })
}

impl SetupSession {
    fn new(is_dry_run: bool) -> Result<Self, String> {
        let language = env::var(pills::LANGUAGE_VARIABLE).unwrap_or_default();
        let settings = env::var(pills::SETTINGS_VARIABLE).unwrap_or_default();
        let folders = Folders::of_this_program()?;
        Ok(Self {
            texts: load_texts_in("languages".as_ref(), &language),
            bar_texts: load_texts_in(&folders.shipped.join("languages"), &language),
            is_dry_run,
            settings: config::read_object(&settings).unwrap_or_default(),
            folders,
            changes: Object::new(),
        })
    }

    pub fn t(&self, key: &str, values: &[(&str, TextValue)]) -> String {
        self.texts.t(key, values)
    }

    /// Prints one of the pill's texts.
    pub fn print_text(&self, key: &str) {
        println!("{}", self.t(key, &[]));
    }

    pub fn ask_yes_no(&self, question: &str) -> bool {
        terminal::ask_yes_or_no(&self.bar_texts, question, true)
    }

    /// Asks a question and returns what the user types. If the user only presses Enter, it returns
    /// `default`.
    pub fn ask_text(&self, question: &str, default: &str) -> String {
        let hint = if default.is_empty() { String::new() } else { format!(" [{default}]") };
        let answer = terminal::ask_line(&format!("{question}{hint}: "));
        if answer.is_empty() { default.into() } else { answer }
    }

    /// Shows the lines with numbers and asks for one of them. Returns `None` if the user only presses Enter.
    pub fn ask_choice(&self, question: &str, lines: &[String]) -> Option<usize> {
        for (index, line) in lines.iter().enumerate() {
            println!("  {}  {line}", index + 1);
        }
        terminal::ask_number(&format!("{question}: "), lines.len())
    }

    /// Asks for something that isn't shown while the user types it.
    pub fn ask_secret(&self, question: &str) -> String {
        let input = io::stdin();
        let old_mode = tcgetattr(&input).ok();
        if let Some(mut hidden_mode) = old_mode.clone() {
            hidden_mode.local_modes.remove(LocalModes::ECHO);
            _ = tcsetattr(&input, OptionalActions::Flush, &hidden_mode);
        }
        let answer = terminal::ask_line(question);
        if let Some(old_mode) = old_mode {
            _ = tcsetattr(&input, OptionalActions::Flush, &old_mode);
            println!();
        }
        answer
    }

    /// Shows a command and runs it. Returns whether it succeeded.
    pub fn run(&self, command: &[&str]) -> bool {
        println!("  $ {}", command.join(" "));
        self.is_dry_run
            || Command::new(command[0]).args(&command[1..]).status().is_ok_and(|status| status.success())
    }

    /// Changes one of the pill's settings. It is written to the user's config when they agree to it. With
    /// `None`, the setting goes back to its usual value.
    pub fn change_setting(&mut self, key: &str, value: Option<serde_json::Value>) {
        self.changes.insert(key.into(), value.unwrap_or_default());
    }

    fn save_changes(&self) -> Result<(), String> {
        let Some(file) = env::var_os(pills::CHANGES_VARIABLE).map(PathBuf::from) else { return Ok(()) };
        if self.changes.is_empty() {
            return Ok(());
        }
        let changes = serde_json::Value::Object(self.changes.clone()).to_string();
        fs::write(&file, changes).map_err(|e| format!("{}: {e}", file.display()))
    }
}
