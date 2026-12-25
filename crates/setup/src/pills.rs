//! Adds one pill to the bar, keeps it only for its services, or removes it. The settings (⚙) use this, each
//! time as a run of its own.

use crate::{
    packages::{self, NeededPackages},
    run::{Run, edited_or_error},
};
use ostrobar_core::{
    Object,
    catalogue::AvailablePill,
    config, edit, entries, folders, layout,
    pills::{self, InstalledPill},
    rows::{self, PillNames},
};
use serde_json::{Value as Json, json};
use std::{
    fs,
    process::{Command, Stdio},
};

/// Adds a pill at the end of a row, and installs its package. `row_parts` is the path to the row in the config,
/// such as "bar/right" or "monitors/DP-1/left".
pub fn add_pill(run: &mut Run, name: &str, given_row_path: Option<&str>) -> Result<(), String> {
    let Some(kind) = find_pill(run, name)? else { return Ok(()) };
    let row_path =
        given_row_path.map_or_else(|| rows::default_row_path(run.effective_config()), str::to_owned);
    let row_parts: Vec<_> = row_path.split('/').collect();
    let (_, bar) = row_parts.split_last().ok_or("no row")?;
    if rows::is_pill_on_bar(run.effective_config(), bar, name) {
        println!("{}", run.t("is_on_that_bar_already", &[("n", kind.title.as_str().into())]));
        return Ok(());
    }
    let defaults = run.default_config_text();
    // A pill that can be on the bar several times gets an id of its own from the start.
    let settings_key = kind.id_setting.as_ref();
    let entry = settings_key.map_or_else(
        || json!(name),
        |key| json!({ name: { key: entries::unused_id(run.effective_config(), name, key) } }),
    );
    let new_text =
        edit::add_entry(&run.text_to_edit(), &defaults, run.effective_config(), &row_parts, &entry);
    let new_text = new_text.ok_or_else(|| run.t("isn_t_a_list", &[("name", row_parts.join(".").into())]))?;
    install_and_write(run, &kind, &new_text)
}

/// Adds a pill only for the services it gives without being on the bar.
pub fn add_services(run: &mut Run, name: &str) -> Result<(), String> {
    let Some(kind) = find_pill(run, name)? else { return Ok(()) };
    if kind.service_text.is_none() {
        return Err(run.t("has_no_background_services", &[("pills", kind.title.as_str().into())]));
    }
    // What the pill can give to other pills is on from the start, just as when the settings (⚙) turn its
    // services on.
    let is_new_service = !run.is_service(name);
    let new_services = layout::with_service(run.effective_config(), name, Some(name.into()));
    let mut new_text =
        edited_or_error(edit::set_value(&run.text_to_edit(), "services", new_services.as_ref()))?;
    let extras: Object = kind.extras.iter().map(|(id, _)| (id.clone(), true.into())).collect();
    if is_new_service && !extras.is_empty() {
        new_text = edited_or_error(edit::change_object(&new_text, "extras", &extras))?;
    }
    install_and_write(run, &kind, &new_text)
}

/// Removes a pill from the bar and from the services. Its package is removed too, with what only that package
/// needed.
pub fn remove_pill(run: &mut Run, name: &str) -> Result<(), String> {
    let Some(kind) = find_pill(run, name)? else { return Ok(()) };
    let new_text = edited_or_error(edit::remove_pill(&run.text_to_edit(), run.effective_config(), name))?;
    run.print_heading(1, "the_pills_on_the_bar");
    run.confirm_and_write_config(&new_text)?;
    let Some(package) = pills::package_name(&run.folders, name).filter(|_| kind.package.is_none()) else {
        return Ok(());
    };
    run.print_heading(2, "packages");
    packages::remove_package(run, &package);
    Ok(())
}

/// Returns the pill, or None if the config can't be changed. It is an error if there is no such pill.
fn find_pill(run: &mut Run, name: &str) -> Result<Option<AvailablePill>, String> {
    let kind = run.available_kinds().into_iter().find(|kind| kind.name == name);
    let kind = kind.ok_or_else(|| run.t("there_s_no_pill", &[("pills", name.into())]))?;
    println!("{}: {}", run.bold_text(&kind.title), kind.description);
    Ok(run.check_or_repair_config()?.then_some(kind))
}

/// Installs the pill's package and then writes the config. The package comes first, because the bar looks for
/// the pill as soon as the config names it.
fn install_and_write(run: &mut Run, kind: &AvailablePill, new_text: &str) -> Result<(), String> {
    run.print_heading(1, "packages");
    let mut needed = NeededPackages::new();
    run.add_needed_packages(kind, &mut needed);
    packages::install_packages(run, needed);
    let is_installed = run
        .available_kinds()
        .iter()
        .any(|available_kind| available_kind.name == kind.name && available_kind.package.is_none());
    if !run.is_dry_run && !is_installed {
        return Ok(());
    }
    run.print_heading(2, "the_pills_on_the_bar");
    run.confirm_and_write_config(new_text)?;
    run.offer_pill_set_ups(&PillNames::from([kind.name.clone()]))
}

/// Runs only a pill's own set-up. With `is_undo`, undoes what that set-up did.
pub fn run_pill_set_up(run: &mut Run, name: &str, is_undo: bool) -> Result<(), String> {
    let Some(kind) = find_pill(run, name)? else { return Ok(()) };
    if !kind.has_setup {
        println!("{}", run.t("nothing_to_change", &[]));
        return Ok(());
    }
    if is_undo {
        return set_up_command(run, name)?.arg("--undo").status().map(drop).map_err(|e| e.to_string());
    }
    run_and_apply_changes(run, &kind)
}

/// Offers a pill's own set-up. If it has been done already, the usual answer is "no".
pub fn offer_pill_set_up(run: &mut Run, kind: &AvailablePill) -> Result<(), String> {
    let result = set_up_command(run, &kind.name)?.arg("--status").stdin(Stdio::null()).output();
    let output =
        result.ok().filter(|output| output.status.success()).map(|output| output.stdout).unwrap_or_default();
    let status_text = String::from_utf8_lossy(&output).trim().to_owned();
    let name = run.bold_text(&kind.title);
    let question = if status_text.is_empty() {
        println!();
        run.t("set_up_now", &[("bold", name.into())])
    } else {
        println!(
            "\n  ✓ {}",
            run.t("is_set_up", &[("bold", name.into()), ("splitlines", status_text.as_str().into())])
        );
        run.t("set_it_up_again", &[])
    };
    if run.ask_yes_no(&question, status_text.is_empty()) {
        return run_and_apply_changes(run, kind);
    }
    if status_text.is_empty() {
        println!("  ostrobar setup --pill {}", kind.name);
    }
    Ok(())
}

fn run_and_apply_changes(run: &mut Run, kind: &AvailablePill) -> Result<(), String> {
    let changes_file = run.folders.state.join("setup-changes.json");
    fs::create_dir_all(&run.folders.state).map_err(|error| format!("{}: {error}", changes_file.display()))?;
    // A file that is left from an interrupted run has nothing to do with this one.
    _ = fs::remove_file(&changes_file);
    let mut program = set_up_command(run, &kind.name)?;
    program.env(pills::CHANGES_VARIABLE, &changes_file);
    if run.is_dry_run {
        program.arg("--dry-run");
    }
    let status = program.status();
    let changes_text = folders::read_file(&changes_file).ok().flatten();
    _ = fs::remove_file(&changes_file);
    let status = status.map_err(|error| format!("{}: {error}", kind.name))?;
    // If the program failed, it has already told the user why.
    let found_changes =
        changes_text.filter(|_| status.success()).and_then(|text| config::read_object(&text).ok());
    let Some(found_changes) = found_changes.filter(|changes| !changes.is_empty()) else { return Ok(()) };
    let defaults = run.default_config_text();
    // A pill that isn't anywhere in the config has no settings to change.
    match edit::change_pill(&run.text_to_edit(), &defaults, &kind.name, None, &found_changes) {
        Some(new_text) => run.confirm_and_write_config(&new_text),
        None => Ok(()),
    }
}

/// Returns the command that runs the pill's own set-up. It runs in the pill's folder and is started the way
/// the bar starts it.
fn set_up_command(run: &Run, name: &str) -> Result<Command, String> {
    let no_such_pill = || run.t("there_s_no_pill", &[("pills", name.into())]);
    let found_pill = InstalledPill::new(&run.folders, name).map_err(|_| no_such_pill())?;
    let mut command = found_pill.command_to_run(&run.folders.shipped, |program| Command::new(program));
    command.arg("setup").current_dir(&found_pill.folder);
    command.env("OSTROBAR_SHIPPED", &run.folders.shipped).env(pills::LANGUAGE_VARIABLE, run.language_code());
    command.env(pills::SETTINGS_VARIABLE, Json::from(run.pill_settings(name)).to_string());
    Ok(command)
}
