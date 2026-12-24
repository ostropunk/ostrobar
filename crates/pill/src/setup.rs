//! A pill's own set-up, which asks questions in a terminal. A pill has one if its `<Name>Config.json` says
//! `"setup": true`. `ostrobar setup` then runs the pill's program with the argument `setup`, in the pill's
//! folder.

use crate::load_texts_in;
use ostrobar_core::{Object, config, folders::Folders, language::Language, pills, problem::Say, terminal};
use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
use std::{
    env, fs, io,
    path::PathBuf,
    process::{Command, ExitCode},
};

/// The parts of a set-up that each pill writes itself.
pub struct SetUp {
    /// Describes in one line what is set up. `None` means that nothing is.
    pub status: fn(&Terminal) -> Option<String>,
    pub choose: fn(&mut Terminal) -> Result<(), String>,
    /// Removes what `choose` changed outside the bar.
    pub undo: Option<fn(&Terminal)>,
}

pub struct Terminal {
    words: Language,
    bars: Language,
    /// Only show what would be done, without changing anything.
    pub dry: bool,
    /// The pill's settings, as they are now.
    pub settings: Object,
    pub folders: Folders,
    changes: Object,
}

/// Runs the set-up if the program was started for it. Otherwise returns `None`.
pub fn set_up(its: &SetUp) -> Option<ExitCode> {
    let given: Vec<_> = env::args().skip(1).collect();
    let given: Vec<_> = given.iter().map(String::as_str).collect();
    let ["setup", how @ ..] = &given[..] else { return None };
    let mut terminal = match Terminal::new(how == ["--dry-run"]) {
        Ok(terminal) => terminal,
        Err(why) => {
            eprintln!("{why}");
            return Some(ExitCode::FAILURE);
        }
    };
    Some(match (how, its.undo) {
        (["--status"], _) => match (its.status)(&terminal) {
            Some(line) => {
                println!("{line}");
                ExitCode::SUCCESS
            }
            None => ExitCode::FAILURE,
        },
        (["--undo"], Some(undo)) => {
            undo(&terminal);
            ExitCode::SUCCESS
        }
        ([] | ["--dry-run"], _) => match (its.choose)(&mut terminal).and_then(|()| terminal.hand_over()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                eprintln!("{why}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("setup [--status | --undo | --dry-run]");
            ExitCode::FAILURE
        }
    })
}

impl Terminal {
    fn new(dry: bool) -> Result<Self, String> {
        let language = env::var(pills::LANGUAGE).unwrap_or_default();
        let settings = env::var(pills::SETTINGS).unwrap_or_default();
        let folders = Folders::of_this_program()?;
        Ok(Self {
            words: load_texts_in("languages".as_ref(), &language),
            bars: load_texts_in(&folders.shipped.join("languages"), &language),
            dry,
            settings: config::object(&settings).unwrap_or_default(),
            folders,
            changes: Object::new(),
        })
    }

    pub fn t(&self, key: &str, values: &[(&str, Say)]) -> String {
        self.words.t(key, values)
    }

    /// Prints one of the pill's texts.
    pub fn say(&self, key: &str) {
        println!("{}", self.t(key, &[]));
    }

    pub fn ask(&self, question: &str) -> bool {
        terminal::yes(&self.bars, question, true)
    }

    /// Asks a question and returns what the user types. If the user only presses Enter, it returns
    /// `otherwise`.
    pub fn answer(&self, question: &str, otherwise: &str) -> String {
        let hint = if otherwise.is_empty() { String::new() } else { format!(" [{otherwise}]") };
        let said = terminal::line(&format!("{question}{hint}: "));
        if said.is_empty() { otherwise.into() } else { said }
    }

    /// Shows the lines with numbers and asks for one of them. Returns `None` if the user only presses Enter.
    pub fn one(&self, question: &str, lines: &[String]) -> Option<usize> {
        for (n, line) in lines.iter().enumerate() {
            println!("  {}  {line}", n + 1);
        }
        terminal::number(&format!("{question}: "), lines.len())
    }

    /// Asks for something that isn't shown while the user types it.
    pub fn secret(&self, question: &str) -> String {
        let input = io::stdin();
        let before = tcgetattr(&input).ok();
        if let Some(mut quiet) = before.clone() {
            quiet.local_modes.remove(LocalModes::ECHO);
            _ = tcsetattr(&input, OptionalActions::Flush, &quiet);
        }
        let said = terminal::line(question);
        if let Some(before) = before {
            _ = tcsetattr(&input, OptionalActions::Flush, &before);
            println!();
        }
        said
    }

    /// Shows a command and runs it. Returns whether it succeeded.
    pub fn run(&self, words: &[&str]) -> bool {
        println!("  $ {}", words.join(" "));
        self.dry || Command::new(words[0]).args(&words[1..]).status().is_ok_and(|done| done.success())
    }

    /// Changes one of the pill's settings. It is written to the user's config when they agree to it. With
    /// `None`, the setting goes back to its usual value.
    pub fn set(&mut self, key: &str, value: Option<serde_json::Value>) {
        self.changes.insert(key.into(), value.unwrap_or_default());
    }

    fn hand_over(&self) -> Result<(), String> {
        let Some(file) = env::var_os(pills::CHANGES).map(PathBuf::from) else { return Ok(()) };
        if self.changes.is_empty() {
            return Ok(());
        }
        let changes = serde_json::Value::Object(self.changes.clone()).to_string();
        fs::write(&file, changes).map_err(|e| format!("{}: {e}", file.display()))
    }
}
