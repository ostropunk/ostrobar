//! `ostrobar-rs setup`: asks what the bar is to be like, in the terminal, and sees to it. Nothing is changed before it's been shown
//! and agreed to, and `--undo` takes a run back. No desktop needed, and it reads well on a console with a screen reader: each
//! question says again what it's about.

mod access;
mod apps;
mod ask;
mod bars;
mod captures;
mod changes;
mod diff;
mod editor;
mod example;
mod hyprland;
mod keyboard;
mod login;
mod lua;
mod mac;
mod packages;
mod run;
mod screens;
mod session;
mod system;
mod wide;

use ostrobar_core::folders::Folders;
use run::Run;
use std::process::ExitCode;

const HOW: &str = "ostrobar-rs setup [--dry-run | --undo]
  --dry-run   ask everything, change nothing
  --undo      take back what a run changed in your files";

fn main() -> ExitCode {
    let given: Vec<_> = std::env::args().skip(1).collect();
    let given: Vec<_> = given.iter().map(String::as_str).collect();
    let (dry, undo) = match given[..] {
        [] => (false, false),
        ["--dry-run"] => (true, false),
        ["--undo"] => (false, true),
        ["--help" | "-h"] => {
            println!("{HOW}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{HOW}");
            return ExitCode::FAILURE;
        }
    };
    let done = Folders::of_this_program().and_then(|folders| {
        let mut run = Run::new(folders, dry);
        if rustix::process::geteuid().is_root() {
            return Err(run.t("setup.not_as_root", &[]));
        }
        if undo { run.undo() } else { run.all() }
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
