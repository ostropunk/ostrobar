//! Runs a mode's commands when it turns on, `"onStart"`, and off, `"onEnd"`.
//!
//! Each command runs once for each time, and not again if the bar restarts while the mode is on. If a mode
//! was on when the bar ended and isn't any more, its `"onEnd"` runs at the next start.

use super::{App, read_json, shell_command};
use crate::window;
use gtk::{gio, glib};
use gtk4 as gtk;
use ostrobar_core::{Object, files};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{
    cell::Cell,
    ffi::OsStr,
    rc::Rc,
    time::{Duration, Instant},
};

/// How long a mode must stay the same before its commands run. A game's launcher closes before the game
/// itself has opened, and that must not count as the end of the mode.
const MODE_SETTLE_TIME: Duration = Duration::from_secs(2);
/// How long to wait for a command to finish before the next one runs, so that "on" can't overtake "off". A
/// command that takes longer keeps running.
const COMMAND_TIME_LIMIT: Duration = Duration::from_secs(30);

/// How long after the bar's start it can still be unsure that no mode is on. An automation may not know
/// enough yet, for example whether the sun is up.
const UNCERTAIN_START_TIME: Duration = Duration::from_secs(30);

/// The mode whose commands ran last. It is saved in a file.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct LastMode {
    mode: Option<String>,
    /// The mode's `"onEnd"`, in case the config no longer has the mode when it ends.
    on_end: Option<String>,
}

/// When the mode last changed. `changed_at` is None once the commands for the change have run.
#[derive(Debug)]
pub(super) struct ModeChange {
    changed_at: Cell<Option<Instant>>,
    bar_started_at: Instant,
}

impl Default for ModeChange {
    fn default() -> Self {
        Self { changed_at: Cell::default(), bar_started_at: Instant::now() }
    }
}

impl App {
    /// Runs the commands for a change of mode, once the mode has settled.
    pub(super) fn schedule_mode_commands(self: &Rc<Self>) {
        if window::is_secondary_bar() || self.mode_change.changed_at.replace(Some(Instant::now())).is_some() {
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Some(this) = this.upgrade() {
                let Some(changed_at) = this.mode_change.changed_at.get() else { return };
                let mut delay = MODE_SETTLE_TIME.saturating_sub(changed_at.elapsed());
                if delay.is_zero() {
                    match this.take_next_command() {
                        NextStep::RunCommand(line) => run_and_wait(&line).await,
                        NextStep::NoCommand => {}
                        NextStep::Wait => delay = MODE_SETTLE_TIME,
                        NextStep::UpToDate => this.mode_change.changed_at.set(None),
                    }
                }
                drop(this);
                glib::timeout_future(delay).await;
            }
        });
    }

    /// Returns the next command to run, one at a time. What it is for is written to the file before it runs,
    /// so a bar that restarts in the meantime goes on with the next one.
    fn take_next_command(&self) -> NextStep {
        let modes = self.modes.borrow();
        if self.follows_windows.get() && modes.windows().is_none() {
            return NextStep::Wait;
        }
        let loaded_settings = self.loaded_settings.borrow();
        let path = loaded_settings.folders.last_mode_file();
        let last_mode: LastMode = read_json(&path).unwrap_or_default();
        if modes.current_name() == last_mode.mode.as_deref() {
            return NextStep::UpToDate;
        }
        if modes.current_name().is_none() && self.mode_change.bar_started_at.elapsed() < UNCERTAIN_START_TIME
        {
            return NextStep::Wait;
        }
        let command_line = |mode: &Object, key: &str| {
            let line = mode.get(key).and_then(Json::as_str).unwrap_or_default().trim();
            (!line.is_empty()).then(|| line.to_owned())
        };
        let (new_mode, command) = if let Some(ended_mode) = &last_mode.mode {
            (
                LastMode::default(),
                modes.settings_of(ended_mode).map_or(last_mode.on_end, |mode| command_line(mode, "onEnd")),
            )
        } else {
            let current_mode = modes.current_settings();
            let new_mode = LastMode {
                mode: modes.current_name().map(Into::into),
                on_end: current_mode.and_then(|mode| command_line(mode, "onEnd")),
            };
            (new_mode, current_mode.and_then(|mode| command_line(mode, "onStart")))
        };
        if let Err(e) = files::save(&path, json!(new_mode).to_string()) {
            log::warn!("{}: can't be written, so the mode's commands aren't run: {e}", path.display());
            return NextStep::UpToDate;
        }
        command.map_or(NextStep::NoCommand, NextStep::RunCommand)
    }
}

enum NextStep {
    RunCommand(String),
    /// The mode has no command for this.
    NoCommand,
    /// It isn't certain yet which mode is on.
    Wait,
    /// The mode is the same as the last time, so there is nothing left to do.
    UpToDate,
}

/// Runs a command and waits until it has finished. The command goes on even if the bar stops.
async fn run_and_wait(line: &str) {
    log::info!("the mode runs: {line}");
    let process =
        gio::Subprocess::newv(&shell_command(line).map(OsStr::new), gio::SubprocessFlags::STDOUT_SILENCE);
    let process = match process {
        Ok(process) => process,
        Err(e) => return log::warn!("{line}: can't be started: {}", e.message()),
    };
    if let Ok(Ok(())) = glib::future_with_timeout(COMMAND_TIME_LIMIT, process.wait_future()).await
        && !process.is_successful()
    {
        log::warn!("the mode's command failed: {line}");
    }
}
