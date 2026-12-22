//! What a mode runs when it turns on (`"onStart"`) and off (`"onEnd"`). Once for each time, not again when the bar starts
//! anew meanwhile; one that was on when the bar ended gets its end at the next start.

use super::{App, read_json, shell, write_whole};
use crate::window;
use gtk::{gio, glib};
use gtk4 as gtk;
use ostrobar_core::Object;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{
    cell::Cell,
    ffi::OsStr,
    rc::Rc,
    time::{Duration, Instant},
};

/// A game's launcher closes before the game itself is there: that's no end.
const SETTLES: Duration = Duration::from_secs(2);
/// One command waits for the one before, for this long: "on" may not overtake "off". One that never ends runs on.
const PATIENCE: Duration = Duration::from_secs(30);

/// So long after the bar's start none may be on because an automation doesn't know yet: whether the sun is up, say.
const STARTS: Duration = Duration::from_secs(30);

/// The mode whose start was run last.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Ran {
    mode: Option<String>,
    /// For when the config no longer has that mode.
    on_end: Option<String>,
}

/// When the mode was another last; none once its commands are run.
#[derive(Debug)]
pub(super) struct Changes {
    last: Cell<Option<Instant>>,
    bar_began: Instant,
}

impl Default for Changes {
    fn default() -> Self {
        Self { last: Cell::default(), bar_began: Instant::now() }
    }
}

impl App {
    /// The mode may be another one.
    pub(super) fn mode_commands_soon(self: &Rc<Self>) {
        if window::guest() || self.mode_changes.last.replace(Some(Instant::now())).is_some() {
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Some(this) = this.upgrade() {
                let Some(last) = this.mode_changes.last.get() else { return };
                let mut wait = SETTLES.saturating_sub(last.elapsed());
                if wait.is_zero() {
                    match this.next_command() {
                        Next::Run(line) => finish(&line).await,
                        Next::Nothing => {}
                        Next::Wait => wait = SETTLES,
                        Next::Done => this.mode_changes.last.set(None),
                    }
                }
                drop(this);
                glib::timeout_future(wait).await;
            }
        });
    }

    /// One at a time, and written down before it's run: a bar that starts anew meanwhile goes on with the next.
    fn next_command(&self) -> Next {
        let modes = self.modes.borrow();
        if self.follows.get() && modes.windows().is_none() {
            return Next::Wait;
        }
        let setup = self.setup.borrow();
        let path = setup.folders.mode();
        let before: Ran = read_json(&path).unwrap_or_default();
        if modes.name() == before.mode.as_deref() {
            return Next::Done;
        }
        if modes.name().is_none() && self.mode_changes.bar_began.elapsed() < STARTS {
            return Next::Wait;
        }
        let line = |mode: &Object, key: &str| {
            let line = mode.get(key).and_then(Json::as_str).unwrap_or_default().trim();
            (!line.is_empty()).then(|| line.to_owned())
        };
        let (now, run) = if let Some(ended) = &before.mode {
            (Ran::default(), modes.what(ended).map_or(before.on_end, |mode| line(mode, "onEnd")))
        } else {
            let on = modes.now();
            let now =
                Ran { mode: modes.name().map(Into::into), on_end: on.and_then(|mode| line(mode, "onEnd")) };
            (now, on.and_then(|mode| line(mode, "onStart")))
        };
        if let Err(e) = write_whole(&path, &json!(now).to_string()) {
            log::warn!("{}: can't be written, so the mode's commands aren't run: {e}", path.display());
            return Next::Done;
        }
        run.map_or(Next::Nothing, Next::Run)
    }
}

enum Next {
    Run(String),
    /// The mode has no command for it.
    Nothing,
    /// Which mode is on isn't sure yet.
    Wait,
    /// It's the same mode as last time.
    Done,
}

/// It's waited for, but goes on when the bar stops.
async fn finish(line: &str) {
    log::info!("the mode runs: {line}");
    let run = gio::Subprocess::newv(&shell(line).map(OsStr::new), gio::SubprocessFlags::STDOUT_SILENCE);
    let run = match run {
        Ok(run) => run,
        Err(e) => return log::warn!("{line}: can't be started: {}", e.message()),
    };
    if let Ok(Ok(())) = glib::future_with_timeout(PATIENCE, run.wait_future()).await
        && !run.is_successful()
    {
        log::warn!("the mode's command failed: {line}");
    }
}
