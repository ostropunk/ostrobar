//! Package updates that wait: how many on the bar, and in the card which. It checks now and then; the update itself is run by
//! the user, in a terminal.

mod check;
mod view;

use check::{Found, check, helper};
use ostrobar_pill::{
    Bar, Clock, Next, Settings, TerminalWindow, Words, Work, file, launch_in_terminal, notice, now, words,
};
use ostrobar_protocol::{
    message::{FromPill, Place, Surroundings, ToPill},
    view::Part,
};
use std::{collections::BTreeMap, io, path::PathBuf};
use view::Shown;

/// After it has started, and after the computer has slept: then there's a network. In ms, as the rest.
const SETTLED: i64 = 60_000;
/// It slept, if it's this late.
const LATE: i64 = 10_000;
const HOUR: i64 = 3_600_000;
/// By itself it doesn't check again sooner.
const SOONEST: i64 = HOUR;
/// A notification has so many names.
const NAMED: usize = 6;

/// Runs the update ($1), has the bar check again, and waits for Enter ($2 says so).
const UPDATE: &str = r#"echo "$ $1"; $1
busctl --user call io.github.ostropunk.OstrobarRs /io/github/ostropunk/OstrobarRs/Bar io.github.ostropunk.OstrobarRs.Bar Call as 2 updates check >/dev/null
printf "\n%s " "$2"; read -r _"#;

struct Updates {
    surroundings: Surroundings,
    words: Words,
    instances: BTreeMap<String, Settings>,
    kept: PathBuf,
    found: Found,
    work: Work<(Found, Vec<String>)>,
    checking: bool,
    /// When it checks by itself next.
    next: Option<i64>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let surroundings = Surroundings::default();
    let mut pill = Updates {
        words: words(&surroundings),
        surroundings,
        instances: BTreeMap::new(),
        kept: PathBuf::new(),
        found: Found::default(),
        work: Work::new(bar.waker()?),
        checking: false,
        next: None,
    };
    loop {
        let changed = match bar.next_by(pill.next)? {
            Next::End => return Ok(()),
            Next::Time => pill.look(),
            Next::Message(message) => pill.hear(&bar, *message)?,
        };
        if changed {
            pill.show(&bar)?;
        }
    }
}

impl Updates {
    /// Whether there's something else to show.
    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<bool> {
        match message {
            ToPill::Hello { instances, surroundings, state_dir, .. } => {
                bar.hello(&["check", "update", "count"], Vec::new())?;
                self.words = words(&surroundings);
                self.surroundings = surroundings;
                self.instances = instances;
                self.kept = PathBuf::from(state_dir).join("updates.json");
                self.found = file::read(&self.kept);
                self.next = Some(now() + SETTLED);
            }
            ToPill::Settings { instances } => {
                let before = self.every();
                self.instances = instances;
                if self.every() != before {
                    self.next = self.every().map(|every| now() + every);
                }
            }
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.words = words(&surroundings);
                self.surroundings = surroundings;
            }
            ToPill::Action { action, .. } if action == "check" => self.check(),
            ToPill::Action { action, place, .. } if action == "update" => {
                self.update();
                bar.send(&FromPill::Close { place })?;
                return Ok(false);
            }
            ToPill::Call { request, command, .. } => {
                let mut said = String::new();
                match command.as_str() {
                    "check" => self.check(),
                    "update" => self.update(),
                    "count" => said = self.found.count().to_string(),
                    _ => return bar.reply(request, false, said).map(|()| false),
                }
                bar.reply(request, true, said)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The first entry's: there's one check for them all.
    fn setting(&self, key: &str) -> &str {
        let first = self.instances.values().next();
        first.and_then(|settings| settings.get(key)?.as_str()).unwrap_or_default()
    }

    /// In ms; none: only at login.
    fn every(&self) -> Option<i64> {
        let hours = self.instances.values().next().and_then(|settings| settings.get("checkEvery")?.as_f64());
        hours.filter(|hours| *hours > 0.0).map(|hours| (hours.max(1.0) * HOUR as f64) as i64)
    }

    /// A check is done, or it's time for one.
    fn look(&mut self) -> bool {
        let mut changed = false;
        if let Some((found, new)) = self.work.take() {
            self.checking = false;
            file::keep(&self.kept, &found);
            self.found = found;
            self.tell(&new);
            changed = true;
        }
        let now = now();
        if let Some(due) = self.next.filter(|due| *due <= now) {
            if now - due > LATE {
                self.next = Some(now + SETTLED);
            } else {
                self.next = self.every().map(|every| now + every);
                // (one to come is from before the clock was set back)
                if !(0..SOONEST).contains(&(now - self.found.checked)) {
                    self.check();
                    changed = true;
                }
            }
        }
        changed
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
        notice::tell("system-software-update", false, &title, &format!("{names}{more}"));
    }

    fn update(&self) {
        let command = helper(self.setting("helper"))
            .map_or_else(|| "sudo pacman -Syu".into(), |helper| format!("{helper} -Syu"));
        let title = self.words.t("name", &[]);
        let window =
            TerminalWindow { terminal: self.setting("terminal"), class: "ostrobar-updates", title: &title };
        let done = self.words.t("terminal.done", &[]);
        launch_in_terminal(&["sh", "-c", UPDATE, "sh", &command, &done], &window);
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        for (instance, settings) in &self.instances {
            let place = Place::of(instance.clone());
            if self.found.count() == 0 && self.found.errors.is_empty() {
                bar.send(&FromPill::Hide { place })?;
                continue;
            }
            let clock = Clock::new(&self.surroundings, settings);
            let shown =
                Shown { words: &self.words, clock: &clock, found: &self.found, checking: self.checking };
            for (part, view) in [(Part::Tab, shown.tab()), (Part::Peek, shown.card())] {
                bar.send(&FromPill::Show { place: place.clone(), part, view })?;
            }
        }
        Ok(())
    }
}
