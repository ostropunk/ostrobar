//! Shows how many package updates there are, and lists them in the card. The pill checks for them regularly.
//! The update itself runs in a terminal, when the user asks for it.

mod check;
mod view;

use check::{CheckResult, check_for_updates, find_helper};
use ostrobar_pill::{
    Bar, DateTimeFormat, Program, SentViews, Settings, Start, TerminalWindow, Texts, Work, file,
    first_settings, launch_in_terminal, load_texts, notification, now, run, text_setting,
};
use ostrobar_protocol::{
    message::{FromPill, Place, Surroundings, ToPill},
    view::Part,
};
use std::{collections::BTreeMap, io, mem, path::PathBuf, process::ExitCode};
use view::ViewData;

/// How long to wait before a check when the pill has just started or the computer has been asleep, so that
/// the network is up. In milliseconds, like the other times here.
const NETWORK_DELAY_MS: i64 = 60_000;
/// If a check is this late, the computer has been asleep.
const SLEEP_THRESHOLD_MS: i64 = 10_000;
const HOUR_MS: i64 = 3_600_000;
/// The shortest time between two checks that the pill makes by itself.
const MIN_CHECK_INTERVAL_MS: i64 = HOUR_MS;
/// The most names in a notification.
const MAX_NAMES: usize = 6;

/// A shell script that runs the update command, `$1`, and then makes the pill check again.
const UPDATE_SCRIPT: &str = r#"echo "$ $1"; $1
busctl --user call io.github.ostropunk.Ostrobar /io/github/ostropunk/Ostrobar/Bar io.github.ostropunk.Ostrobar.Bar Call as 2 updates check >/dev/null"#;

/// Finds the updates, as [`check_for_updates`] does.
type Check = fn(i64, Option<&str>, &CheckResult) -> (CheckResult, Vec<String>);

struct Updates {
    surroundings: Surroundings,
    texts: Texts,
    instances: BTreeMap<String, Settings>,
    notified_file: PathBuf,
    check_result: CheckResult,
    work: Work<(CheckResult, Vec<String>)>,
    is_checking: bool,
    /// An update ended during the check, which may have looked before that. So there is another check after it.
    must_check_again: bool,
    /// The tests have a stand-in here, so that they don't ask the package manager.
    check: Check,
    /// When the pill makes its next check by itself. None if it won't.
    next_check_at: Option<i64>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Updates>()
}

impl Program for Updates {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        bar.send_hello(&["check", "update", "count"], Vec::new())?;
        let notified_file = folder.join("updates.json");
        Ok(Self {
            texts: load_texts(&surroundings),
            surroundings,
            instances,
            check_result: CheckResult { notified: file::read(&notified_file), ..CheckResult::default() },
            notified_file,
            work: Work::new(waker),
            is_checking: false,
            must_check_again: false,
            check: check_for_updates,
            next_check_at: Some(now() + NETWORK_DELAY_MS),
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                let old_interval = self.check_interval_ms();
                self.sent_views.retain_instances(&instances);
                self.instances = instances;
                // The first check comes soon after the start, and keeps its time even if the setting changes.
                let has_started_first_check = self.is_checking || self.check_result.checked_at != 0;
                if self.check_interval_ms() != old_interval && has_started_first_check {
                    self.next_check_at = self.check_interval_ms().map(|interval| now() + interval);
                }
            }
            ToPill::Surroundings { surroundings } => {
                self.texts = load_texts(&surroundings);
                self.surroundings = surroundings;
            }
            ToPill::Action { action, .. } if action == "check" => self.start_check(),
            ToPill::Action { action, place, .. } if action == "update" => {
                self.install_updates();
                bar.close_card_for_window(&place)?;
            }
            ToPill::Call { request, command, .. } => {
                let mut answer = String::new();
                match command.as_str() {
                    "check" => {
                        self.must_check_again = self.is_checking;
                        self.start_check();
                    }
                    "update" => self.install_updates(),
                    "count" => answer = self.check_result.update_count().to_string(),
                    _ => return bar.reply(request, false, answer),
                }
                bar.reply(request, true, answer)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some((check_result, new_names)) = self.work.take_result() {
            self.is_checking = false;
            file::save(&self.notified_file, &check_result.notified);
            self.check_result = check_result;
            self.notify_new_updates(&new_names);
            if mem::take(&mut self.must_check_again) {
                self.start_check();
            }
        }
        let now = now();
        if let Some(check_at) = self.next_check_at.filter(|due| *due <= now) {
            if now - check_at > SLEEP_THRESHOLD_MS {
                self.next_check_at = Some(now + NETWORK_DELAY_MS);
            } else {
                self.next_check_at = self.check_interval_ms().map(|interval| now + interval);
                // If the last check seems to be in the future, the clock has been set back since. Then the
                // time of that check says nothing.
                if !(0..MIN_CHECK_INTERVAL_MS).contains(&(now - self.check_result.checked_at)) {
                    self.start_check();
                }
            }
        }
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.next_check_at
    }
}

impl Updates {
    /// Returns a setting from the first entry, because there is only one check for all the entries.
    fn setting(&self, key: &str) -> &str {
        text_setting(first_settings(&self.instances), key)
    }

    /// Returns the time between checks, in milliseconds. Returns None if the pill should only check after it
    /// starts.
    fn check_interval_ms(&self) -> Option<i64> {
        let hours = first_settings(&self.instances).get("updateEveryHours").and_then(|hours| hours.as_f64());
        hours.filter(|hours| *hours > 0.0).map(|hours| (hours.max(1.0) * HOUR_MS as f64) as i64)
    }

    fn start_check(&mut self) {
        if self.is_checking {
            return;
        }
        self.is_checking = true;
        let aur_helper = find_helper(self.setting("helper")).map(str::to_owned);
        let last_result = self.check_result.clone();
        let check = self.check;
        self.work.start(move || check(now(), aur_helper.as_deref(), &last_result));
    }

    fn notify_new_updates(&self, new_names: &[String]) {
        if new_names.is_empty() {
            return;
        }
        let count = [("count", (self.check_result.update_count() as f64).into())];
        let ending = if new_names.len() > MAX_NAMES { " …" } else { "" };
        let names = new_names.iter().take(MAX_NAMES).map(String::as_str).collect::<Vec<_>>().join(", ");
        let title = self.texts.t("notification.count", &count);
        notification::show("system-software-update", false, &title, &format!("{names}{ending}"));
    }

    fn install_updates(&self) {
        let command = find_helper(self.setting("helper"))
            .map_or_else(|| "sudo pacman -Syu".into(), |helper| format!("{helper} -Syu"));
        let title = self.texts.t("name", &[]);
        let end_text = self.texts.t("terminal.done", &[]);
        let terminal = self.setting("terminal");
        let window =
            TerminalWindow { terminal, class: "ostrobar-updates", title: &title, end_text: &end_text };
        launch_in_terminal(&["sh", "-c", UPDATE_SCRIPT, "sh", &command], &window);
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, settings) in &self.instances {
            let place = Place::for_instance(instance.clone());
            if self.check_result.update_count() == 0 && self.check_result.errors.is_empty() {
                // The card goes away with the pill, so nothing is left there to read. The bar only says this if
                // the card is open.
                if self.sent_views.has(&place, Part::Peek) {
                    let text = self.texts.t("up_to_date", &[]);
                    bar.send(&FromPill::Announce { place: place.clone(), text })?;
                }
                self.sent_views.hide(bar, &place)?;
                continue;
            }
            let date_time_format = DateTimeFormat::new(&self.surroundings, settings);
            let view_data = ViewData {
                texts: &self.texts,
                date_time_format: &date_time_format,
                check_result: &self.check_result,
                is_checking: self.is_checking,
            };
            self.sent_views.show(
                bar,
                &place,
                [(Part::Tab, view_data.tab()), (Part::Peek, view_data.card())],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::thread;

    /// Returns a pill whose checks find nothing. Each adds an error to those of the last check, so the number of errors
    /// is the number of checks.
    fn pill_with_interval(hours: u32) -> (Bar, Updates) {
        let mut bar = Bar::stand_in();
        let settings = json!({ "updateEveryHours": hours });
        let start = Start::for_test(&mut bar, "updates", settings).expect("a start");
        let mut pill = Updates::start(&bar, start).expect("a pill");
        pill.check = |checked_at, _, last_result| {
            let errors = [last_result.errors.as_slice(), &["no network".into()]].concat();
            (CheckResult { checked_at, errors, ..CheckResult::default() }, Vec::new())
        };
        (bar, pill)
    }

    #[test]
    fn an_update_that_ends_during_a_check_gives_another_check() {
        let (bar, mut pill) = pill_with_interval(0);
        pill.start_check();
        let command = ToPill::Call { request: 1, command: "check".into(), args: Vec::new() };
        pill.handle_message(&bar, command).expect("handled");
        while pill.is_checking {
            thread::yield_now();
            pill.update(&bar).expect("updated");
        }
        assert_eq!(pill.check_result.errors.len(), 2);
    }

    #[test]
    fn a_new_interval_counts_also_during_the_first_check() {
        let (bar, mut pill) = pill_with_interval(0);
        let settings_with_hours = |hours: u32| ToPill::Settings {
            instances: serde_json::from_value(json!({ "updates": { "updateEveryHours": hours } }))
                .expect("settings"),
        };
        let first_check_at = pill.next_wake();
        pill.handle_message(&bar, settings_with_hours(5)).expect("handled");
        assert_eq!(pill.next_wake(), first_check_at, "the first check keeps its time");
        pill.handle_message(&bar, settings_with_hours(0)).expect("handled");
        pill.next_check_at = Some(now());
        pill.update(&bar).expect("updated");
        assert_eq!((pill.is_checking, pill.next_wake()), (true, None), "the first check, and no more");
        pill.handle_message(&bar, settings_with_hours(5)).expect("handled");
        assert!(pill.next_wake().is_some_and(|check_at| check_at > now()));
    }
}
