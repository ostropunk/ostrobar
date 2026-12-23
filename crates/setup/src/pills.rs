//! Adds one pill to the bar, keeps it only for its services, or removes it. The settings (⚙) use this, each
//! time as a run of its own.

use crate::{
    packages::{self, Needed},
    run::{Run, changed},
};
use ostrobar_core::{
    Object,
    catalogue::Kind,
    config, edit, entries, folders, layout,
    pills::{self, Found},
    rows::{self, Names},
};
use serde_json::{Value as Json, json};
use std::{
    fs,
    process::{Command, Stdio},
};

/// Adds a pill at the end of a row, and installs its package. `row` is the path to the row in the config,
/// such as "bar/right" or "monitors/DP-1/left".
pub fn add(run: &mut Run, name: &str, row: Option<&str>) -> Result<(), String> {
    let Some(kind) = ready(run, name)? else { return Ok(()) };
    let row = row.map_or_else(|| rows::usual(run.now()), str::to_owned);
    let row: Vec<_> = row.split('/').collect();
    let (_, bar) = row.split_last().ok_or("no row")?;
    if rows::is_on(run.now(), bar, name) {
        println!("{}", run.t("is_on_that_bar_already", &[("n", kind.title.as_str().into())]));
        return Ok(());
    }
    let defaults = run.defaults();
    // A pill that can be on the bar several times gets an id of its own from the start.
    let entry = kind.several.as_ref();
    let entry = entry
        .map_or_else(|| json!(name), |key| json!({ name: { key: entries::free(run.now(), name, key) } }));
    let new = edit::add_entry(&run.begun(), &defaults, run.now(), &row, &entry);
    let new = new.ok_or_else(|| run.t("isn_t_a_list", &[("name", row.join(".").into())]))?;
    get(run, &kind, &new)
}

/// Adds a pill only for the services it gives without being on the bar.
pub fn add_services(run: &mut Run, name: &str) -> Result<(), String> {
    let Some(kind) = ready(run, name)? else { return Ok(()) };
    if kind.gives.is_none() {
        return Err(run.t("has_no_background_services", &[("pills", kind.title.as_str().into())]));
    }
    // What the pill can give to other pills is on from the start, just as when the settings (⚙) turn its
    // services on.
    let is_new = !run.now_kept(name);
    let kept = layout::with_service(run.now(), name, Some(name.into()));
    let mut new = changed(edit::value(&run.begun(), "services", kept.as_ref()))?;
    let extras: Object = kind.extras.iter().map(|(id, _)| (id.clone(), true.into())).collect();
    if is_new && !extras.is_empty() {
        new = changed(edit::members(&new, "extras", &extras))?;
    }
    get(run, &kind, &new)
}

/// Removes a pill from the bar and from the services. Its package is removed too, with what only that package
/// needed.
pub fn remove(run: &mut Run, name: &str) -> Result<(), String> {
    let Some(kind) = ready(run, name)? else { return Ok(()) };
    let new = changed(edit::remove(&run.begun(), run.now(), name))?;
    run.heading(1, "the_pills_on_the_bar");
    run.write_config(&new)?;
    let Some(package) = pills::package(&run.folders, name).filter(|_| kind.package.is_none()) else {
        return Ok(());
    };
    run.heading(2, "packages");
    packages::remove(run, &package);
    Ok(())
}

/// Returns the pill, or None if the config can't be changed. It is an error if there is no such pill.
fn ready(run: &mut Run, name: &str) -> Result<Option<Kind>, String> {
    let kind = run.kinds().into_iter().find(|kind| kind.name == name);
    let kind = kind.ok_or_else(|| run.t("there_s_no_pill", &[("pills", name.into())]))?;
    println!("{}: {}", run.bold_text(&kind.title), kind.about);
    Ok(run.config_is_right()?.then_some(kind))
}

/// Installs the pill's package and then writes the config. The package comes first, because the bar looks for
/// the pill as soon as the config names it.
fn get(run: &mut Run, kind: &Kind, new: &str) -> Result<(), String> {
    run.heading(1, "packages");
    let mut needed = Needed::new();
    run.needed_by(kind, &mut needed);
    packages::install(run, needed);
    let is_there = run.kinds().iter().any(|one| one.name == kind.name && one.package.is_none());
    if !run.dry && !is_there {
        return Ok(());
    }
    run.heading(2, "the_pills_on_the_bar");
    run.write_config(new)?;
    run.offer_their_own(&Names::from([kind.name.clone()]))
}

/// Runs only a pill's own set-up. With `back`, undoes what that set-up did.
pub fn set_up_alone(run: &mut Run, name: &str, back: bool) -> Result<(), String> {
    let Some(kind) = ready(run, name)? else { return Ok(()) };
    if !kind.setup {
        println!("{}", run.t("nothing_to_change", &[]));
        return Ok(());
    }
    if back {
        return its_program(run, name)?.arg("--undo").status().map(drop).map_err(|e| e.to_string());
    }
    run_its(run, &kind)
}

/// Offers a pill's own set-up. If it has been done already, the usual answer is "no".
pub fn set_up(run: &mut Run, kind: &Kind) -> Result<(), String> {
    let said = its_program(run, &kind.name)?.arg("--status").stdin(Stdio::null()).output();
    let said = said.ok().filter(|said| said.status.success()).map(|said| said.stdout).unwrap_or_default();
    let said = String::from_utf8_lossy(&said).trim().to_owned();
    let name = run.bold_text(&kind.title);
    let question = if said.is_empty() {
        println!();
        run.t("set_up_now", &[("bold", name.into())])
    } else {
        println!(
            "\n  ✓ {}",
            run.t("is_set_up", &[("bold", name.into()), ("splitlines", said.as_str().into())])
        );
        run.t("set_it_up_again", &[])
    };
    if run.ask(&question, said.is_empty()) {
        return run_its(run, kind);
    }
    if said.is_empty() {
        println!("  ostrobar setup --pill {}", kind.name);
    }
    Ok(())
}

fn run_its(run: &mut Run, kind: &Kind) -> Result<(), String> {
    let file = run.folders.state.join("setup-changes.json");
    fs::create_dir_all(&run.folders.state).map_err(|e| format!("{}: {e}", file.display()))?;
    // A file that is left from an interrupted run has nothing to do with this one.
    _ = fs::remove_file(&file);
    let mut program = its_program(run, &kind.name)?;
    program.env(pills::CHANGES, &file);
    if run.dry {
        program.arg("--dry-run");
    }
    let done = program.status();
    let changes = folders::read(&file).ok().flatten();
    _ = fs::remove_file(&file);
    let done = done.map_err(|e| format!("{}: {e}", kind.name))?;
    // If the program failed, it has already told the user why.
    let changes = changes.filter(|_| done.success()).and_then(|text| config::object(&text).ok());
    let Some(changes) = changes.filter(|changes| !changes.is_empty()) else { return Ok(()) };
    let defaults = run.defaults();
    // A pill that isn't anywhere in the config has no settings to change.
    match edit::pill(&run.begun(), &defaults, &kind.name, None, &changes) {
        Some(new) => run.write_config(&new),
        None => Ok(()),
    }
}

/// Returns the command that runs the pill's own set-up. It runs in the pill's folder and is started the way
/// the bar starts it.
fn its_program(run: &Run, name: &str) -> Result<Command, String> {
    let there = || run.t("there_s_no_pill", &[("pills", name.into())]);
    let found = Found::new(&run.folders, name).map_err(|_| there())?;
    let mut program = found.command(&run.folders.shipped, |program| Command::new(program));
    program.arg("setup").current_dir(&found.folder);
    program.env("OSTROBAR_SHIPPED", &run.folders.shipped).env(pills::LANGUAGE, run.spoken());
    program.env(pills::SETTINGS, Json::from(run.now_of(name)).to_string());
    Ok(program)
}
