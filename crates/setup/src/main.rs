//! `ostrobar setup`: asks in the terminal what the bar should be like, and sets it up. Nothing is changed
//! before it has been shown and the user has agreed, and `--undo` undoes a run. It doesn't need a desktop. It
//! also works well with a screen reader on the console, because each question repeats what it is about.

mod access;
mod apps;
mod ask;
mod bars;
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
mod pills;
mod plugins;
mod report;
mod run;
mod screens;
mod session;
mod summary;
mod system;
mod wide;

use ostrobar_core::folders::Folders;
use run::Run;
use std::process::ExitCode;

const HOW: &str = "ostrobar setup [--access | --capture | --lens] [--dry-run]
ostrobar setup --add PILL [ROW] | --add-services PILL | --remove PILL [--dry-run]
ostrobar setup --pill PILL [--dry-run | --undo]
ostrobar setup --undo | --status
  --access    only the accessibility aids
  --capture   only the plugin for captures without the bar
  --lens      only the magnifying glass around the cursor
  --add       a pill last in a row: bar/right, bar/side/left/top, monitors/DP-1/left, modes/game/bar/right
              (none given: the last row of the bar, or of its first edge)
  --add-services
              only for what it gives without being on the bar
  --remove    a pill off the bar, and its package
  --pill      a pill's own set-up: the calendar's, the map's, the phone's
  --dry-run   ask everything, change nothing
  --undo      take back what a run changed in your files
  --status    which of those three are set up, as JSON
  --report    what a report of a fault needs (ostrobar report)";

type Step<'a> = Box<dyn FnOnce(&mut Run) -> Result<(), String> + 'a>;

fn main() -> ExitCode {
    let given: Vec<_> = std::env::args().skip(1).collect();
    let given: Vec<_> = given.iter().map(String::as_str).collect();
    // `--undo` and `--status` don't accept `--dry-run`. Undoing has no dry run, and showing the status
    // changes nothing anyway.
    let (dry, rest) = match &given[..] {
        [rest @ .., "--dry-run"] if !matches!(rest, [.., "--undo"] | ["--status"]) => (true, rest),
        all => (false, all),
    };
    let step: Step = match *rest {
        [] => Box::new(Run::all),
        ["--access"] => Box::new(Run::access_alone),
        ["--capture"] => Box::new(|run| plugins::capture(run, true)),
        ["--lens"] => Box::new(|run| plugins::lens(run, true)),
        ["--add", pill] => Box::new(move |run| pills::add(run, pill, None)),
        ["--add", pill, row] => Box::new(move |run| pills::add(run, pill, Some(row))),
        ["--add-services", pill] => Box::new(move |run| pills::add_services(run, pill)),
        ["--remove", pill] => Box::new(move |run| pills::remove(run, pill)),
        ["--pill", pill] => Box::new(move |run| pills::set_up_alone(run, pill, false)),
        ["--pill", pill, "--undo"] => Box::new(move |run| pills::set_up_alone(run, pill, true)),
        ["--undo"] => Box::new(Run::undo),
        ["--status"] => Box::new(Run::status),
        ["--report"] => Box::new(report::print),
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
        step(&mut run)
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
