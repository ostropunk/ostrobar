//! `ostrobar setup`: asks in the terminal what the bar should be like, and sets it up. Nothing is changed
//! before it has been shown and the user has agreed, and `--undo` undoes a run. It doesn't need a desktop. It
//! also works well with a screen reader on the console, because each question repeats what it is about.

mod accessibility;
mod apps;
mod ask;
mod changes;
mod diff;
mod example;
mod hyprland;
mod keyboard;
mod login;
mod lua;
mod mac;
mod manual_editing;
mod other_bars;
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

const USAGE: &str = "ostrobar setup [--accessibility | --capture | --lens] [--dry-run]
ostrobar setup --add PILL [ROW] | --add-services PILL | --remove PILL [--dry-run]
ostrobar setup --pill PILL [--dry-run | --undo]
ostrobar setup --undo | --status | --report
  --accessibility
              only the accessibility aids
  --capture   only the plugin for captures without the bar
  --lens      only the magnifying glass around the cursor
  --add       a pill last in a row: bar/right, bar/side/left/top, monitors/DP-1/left, modes/game/bar/right
              (none given: the last row of the bar, or of its first edge)
  --add-services
              run a pill in the background only, not on the bar
  --remove    a pill off the bar, and its package
  --pill      a pill's own set-up: the calendar's, the map's, the phone's
  --dry-run   show what would be changed, but change nothing
  --undo      take back what a run changed in your files
  --status    which of the accessibility aids, captures and the lens are set up, as JSON
  --report    what a report of a fault needs (ostrobar report)";

type RunStep<'a> = Box<dyn FnOnce(&mut Run) -> Result<(), String> + 'a>;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    // `--undo` and `--status` don't accept `--dry-run`. Undoing has no dry run, and showing the status
    // changes nothing anyway.
    let (is_dry_run, other_arguments) = match &arguments[..] {
        [other_arguments @ .., "--dry-run"] if !matches!(other_arguments, [.., "--undo"] | ["--status"]) => {
            (true, other_arguments)
        }
        arguments => (false, arguments),
    };
    let step: RunStep = match *other_arguments {
        [] => Box::new(Run::run_all_steps),
        ["--accessibility"] => Box::new(Run::set_up_access),
        ["--capture"] => Box::new(|run| plugins::offer_capture(run, true)),
        ["--lens"] => Box::new(|run| plugins::offer_lens(run, true)),
        ["--add", pill] => Box::new(move |run| pills::add_pill(run, pill, None)),
        ["--add", pill, row] => Box::new(move |run| pills::add_pill(run, pill, Some(row))),
        ["--add-services", pill] => Box::new(move |run| pills::add_services(run, pill)),
        ["--remove", pill] => Box::new(move |run| pills::remove_pill(run, pill)),
        ["--pill", pill] => Box::new(move |run| pills::run_pill_set_up(run, pill, false)),
        ["--pill", pill, "--undo"] => Box::new(move |run| pills::run_pill_set_up(run, pill, true)),
        ["--undo"] => Box::new(Run::undo_run),
        ["--status"] => Box::new(Run::print_status),
        ["--report"] => Box::new(report::print_report),
        ["--help" | "-h"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    let result = Folders::of_this_program().and_then(|folders| {
        let mut run = Run::new(folders, is_dry_run);
        if rustix::process::geteuid().is_root() {
            return Err(run.t("setup.not_as_root", &[]));
        }
        step(&mut run)
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}
