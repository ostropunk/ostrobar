//! Shows how many package updates there are, and lists them in the card. The pill checks for them regularly.
//! The update itself runs in a terminal, when the user asks for it.

mod check;
mod view;

use check::{Found, check, helper};
use ostrobar_pill::{
    Bar, Clock, Program, SentViews, Settings, Start, TerminalWindow, Texts, Work, file, first_settings,
    launch_in_terminal, load_texts, notice, now, run, text_setting,
};
use ostrobar_protocol::{
    message::{FromPill, Place, Surroundings, ToPill},
    view::Part,
};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};
use view::Shown;

/// How long to wait before a check when the pill has just started or the computer has been asleep, so that
/// the network is up. In milliseconds, like the other times here.
const SETTLED: i64 = 60_000;
/// If a check is this late, the computer has been asleep.
const LATE: i64 = 10_000;
const HOUR: i64 = 3_600_000;
/// The shortest time between two checks that the pill makes by itself.
const SOONEST: i64 = HOUR;
/// The most names in a notification.
const NAMED: usize = 6;

/// A shell script that runs the update command, `$1`, and then makes the pill check again.
const UPDATE: &str = r#"echo "$ $1"; $1
busctl --user call io.github.ostropunk.Ostrobar /io/github/ostropunk/Ostrobar/Bar io.github.ostropunk.Ostrobar.Bar Call as 2 updates check >/dev/null"#;

struct Updates {
    surroundings: Surroundings,
    words: Texts,
    instances: BTreeMap<String, Settings>,
    kept: PathBuf,
    found: Found,
    work: Work<(Found, Vec<String>)>,
    checking: bool,
    /// When the pill makes its next check by itself. None if it won't.
    next: Option<i64>,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Updates>()
}

impl Program for Updates {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        bar.hello(&["check", "update", "count"], Vec::new())?;
        let kept = folder.join("updates.json");
        Ok(Self {
            words: load_texts(&surroundings),
            surroundings,
            instances,
            found: Found { told: file::read(&kept), ..Found::default() },
            kept,
            work: Work::new(waker),
            checking: false,
            next: Some(now() + SETTLED),
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                let before = self.every();
                self.sent.retain_entries(&instances);
                self.instances = instances;
                // The first check comes soon after the start, and keeps its time even if the setting changes.
                if self.every() != before && self.found.checked != 0 {
                    self.next = self.every().map(|every| now() + every);
                }
            }
            ToPill::Surroundings { surroundings } => {
                self.words = load_texts(&surroundings);
                self.surroundings = surroundings;
            }
            ToPill::Action { action, .. } if action == "check" => self.check(),
            ToPill::Action { action, place, .. } if action == "update" => {
                self.install_updates();
                bar.close_for_window(&place)?;
            }
            ToPill::Call { request, command, .. } => {
                let mut said = String::new();
                match command.as_str() {
                    "check" => self.check(),
                    "update" => self.install_updates(),
                    "count" => said = self.found.count().to_string(),
                    _ => return bar.reply(request, false, said),
                }
                bar.reply(request, true, said)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some((found, new)) = self.work.take_result() {
            self.checking = false;
            file::save(&self.kept, &found.told);
            self.found = found;
            self.tell(&new);
        }
        let now = now();
        if let Some(due) = self.next.filter(|due| *due <= now) {
            if now - due > LATE {
                self.next = Some(now + SETTLED);
            } else {
                self.next = self.every().map(|every| now + every);
                // If the last check seems to be in the future, the clock has been set back since. Then the
                // time of that check says nothing.
                if !(0..SOONEST).contains(&(now - self.found.checked)) {
                    self.check();
                }
            }
        }
        self.show(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.next
    }
}

impl Updates {
    /// Returns a setting from the first entry, because there is only one check for all the entries.
    fn setting(&self, key: &str) -> &str {
        text_setting(first_settings(&self.instances), key)
    }

    /// Returns the time between checks, in milliseconds. Returns None if the pill should only check after it
    /// starts.
    fn every(&self) -> Option<i64> {
        let hours = first_settings(&self.instances).get("checkEvery").and_then(|hours| hours.as_f64());
        hours.filter(|hours| *hours > 0.0).map(|hours| (hours.max(1.0) * HOUR as f64) as i64)
    }

    fn check(&mut self) {
        if self.checking {
            return;
        }
        self.checking = true;
        let helper = helper(self.setting("helper")).map(str::to_owned);
        let before = self.found.clone();
        self.work.start(move || check(now(), helper.as_deref(), &before));
    }

    fn tell(&self, new: &[String]) {
        if new.is_empty() {
            return;
        }
        let count = [("count", (self.found.count() as f64).into())];
        let more = if new.len() > NAMED { " …" } else { "" };
        let names = new.iter().take(NAMED).map(String::as_str).collect::<Vec<_>>().join(", ");
        let title = self.words.t("notification.count", &count);
        notice::show("system-software-update", false, &title, &format!("{names}{more}"));
    }

    fn install_updates(&self) {
        let command = helper(self.setting("helper"))
            .map_or_else(|| "sudo pacman -Syu".into(), |helper| format!("{helper} -Syu"));
        let title = self.words.t("name", &[]);
        let done = self.words.t("terminal.done", &[]);
        let terminal = self.setting("terminal");
        let window = TerminalWindow { terminal, class: "ostrobar-updates", title: &title, end_text: &done };
        launch_in_terminal(&["sh", "-c", UPDATE, "sh", &command], &window);
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, settings) in &self.instances {
            let place = Place::of(instance.clone());
            if self.found.count() == 0 && self.found.errors.is_empty() {
                // The card goes away with the pill, so nothing is left there to read. The bar only says this if
                // the card is open.
                if self.sent.has(&place, Part::Peek) {
                    let text = self.words.t("up_to_date", &[]);
                    bar.send(&FromPill::Announce { place: place.clone(), text })?;
                }
                self.sent.hide(bar, &place)?;
                continue;
            }
            let clock = Clock::new(&self.surroundings, settings);
            let shown =
                Shown { words: &self.words, clock: &clock, found: &self.found, checking: self.checking };
            self.sent.show(bar, &place, [(Part::Tab, shown.tab()), (Part::Peek, shown.card())])?;
        }
        Ok(())
    }
}
