//! Buttons that run the user's commands, and switches between two: bright while they're on. A switch with a command that tells how it
//! is asks it first, then runs the one that's right, and asks again.

mod guard;

use ostrobar_pill::{
    Bar, Program, Sent, Settings, Start, Words, Work, notice, now, number,
    parts::{glyph, press_tab},
    run, text_of, words,
};
use ostrobar_protocol::{
    look::TextSize,
    message::{Place, ToPill},
    view::Part,
};
use std::{
    collections::BTreeMap,
    io,
    process::{Command, ExitCode, Stdio},
};

/// A check that takes longer says no, in seconds.
const CHECK: &str = "10";
/// While a command runs it isn't checked: what it does may take a while. After this long it is, in ms.
const RUNS: i64 = 30_000;
/// One that fails later than this did start: a program that was closed, say. A switch waits as long for its command to end before
/// it can be pressed again, or the two would run at once. In ms.
const STARTS: i64 = 5_000;

/// One of them, as the user has it.
#[derive(Debug, Default, Clone, PartialEq)]
struct Entry {
    name: String,
    icon: String,
    on: String,
    off: String,
    check: String,
    /// What its check would run that it mustn't: it has none then.
    refused: Option<String>,
    /// Between two checks, in ms.
    every: i64,
}

impl Entry {
    fn new(settings: &Settings) -> Self {
        let text = |key| text_of(settings, key).trim().to_owned();
        let name = Some(text("name")).filter(|name| !name.is_empty()).unwrap_or_else(|| text("id"));
        let refused = guard::refuses(text_of(settings, "check"));
        let check = if refused.is_some() { String::new() } else { text("check") };
        let every = number(settings, "checkEvery", 1..=3600) * 1000;
        Self { refused, name, icon: text("icon"), on: text("on"), off: text("off"), check, every }
    }

    fn is_switch(&self) -> bool {
        !self.off.is_empty()
    }

    /// Something tells how it is.
    fn is_checked(&self) -> bool {
        self.is_switch() && !self.check.is_empty()
    }

    /// It's for the same thing, whatever it's called and wherever it is.
    fn does_as(&self, other: &Self) -> bool {
        (&self.on, &self.off, &self.check, &self.refused)
            == (&other.on, &other.off, &other.check, &other.refused)
    }
}

/// What's started has a number of its own, so an answer finds its button, or none that has moved on since.
#[derive(Debug, Default)]
struct Button {
    entry: Entry,
    is_on: bool,
    /// It was clicked, and is to run once its check has said how it is.
    waits: bool,
    /// Its command that hasn't ended, and when it was started.
    runs: Option<(u64, i64)>,
    /// Its check on its way.
    checks: Option<u64>,
    /// When it's checked next.
    next: i64,
}

impl Button {
    /// A click. True: it's to run now. One whose command was just started, or that waits already, isn't clicked again.
    fn click(&mut self, now: i64) -> bool {
        let entry = &self.entry;
        let is_busy = entry.is_switch() && self.runs.is_some_and(|(_, since)| now < since + STARTS);
        if self.waits || is_busy {
            return false;
        }
        self.waits = entry.is_checked();
        !self.waits
    }

    /// The command to run, none if there isn't one. A switch shows at once what it's about to be.
    fn run(&mut self, number: u64, now: i64) -> Option<String> {
        let entry = &self.entry;
        let line = if entry.is_switch() && self.is_on { &entry.off } else { &entry.on };
        let line = Some(line.clone()).filter(|line| !line.is_empty())?;
        self.is_on = entry.is_switch() && !self.is_on;
        (self.runs, self.checks) = (Some((number, now)), None);
        Some(line)
    }

    /// Its command has ended.
    fn ended(&mut self, well: bool) {
        (self.runs, self.next) = (None, 0);
        if !well && self.entry.is_switch() {
            self.is_on = !self.is_on;
        }
    }

    /// True: it waited for this, and is to run now.
    fn checked(&mut self, is_on: bool, now: i64) -> bool {
        (self.checks, self.is_on, self.next) = (None, is_on, now + self.entry.every);
        std::mem::take(&mut self.waits)
    }

    /// When to check it; none: there's nothing to check, or a check is on its way.
    fn due(&self) -> Option<i64> {
        let checks = self.entry.is_checked() && self.checks.is_none();
        let usual = || self.runs.map_or(self.next, |(_, since)| self.next.max(since + RUNS));
        checks.then(|| if self.waits { 0 } else { usual() })
    }
}

/// A command that was started for a click.
struct Run {
    number: u64,
    name: String,
    line: String,
    is_switch: bool,
}

enum Done {
    Ended { run: Run, well: bool, soon: bool },
    Checked { number: u64, is_on: bool },
}

struct Buttons {
    words: Words,
    all: BTreeMap<String, Button>,
    /// The last number given.
    number: u64,
    seen: bool,
    work: Work<Done>,
    sent: Sent,
    /// What the bar was last told is wrong, by instance.
    told: BTreeMap<String, Vec<String>>,
}

fn main() -> ExitCode {
    run::<Buttons>()
}

impl Program for Buttons {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        let mut buttons = Self {
            words: words(&surroundings),
            all: BTreeMap::new(),
            number: 0,
            seen: true,
            work: Work::new(waker),
            sent: Sent::default(),
            told: BTreeMap::new(),
        };
        buttons.read(&instances);
        Ok(buttons)
    }

    fn hear(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.read(&instances);
                self.sent.retain_entries(&instances);
                // (the bar forgets those that are gone too)
                self.told.retain(|instance, _| instances.contains_key(instance));
            }
            ToPill::Surroundings { surroundings } => self.words = words(&surroundings),
            ToPill::Seen { seen } => self.seen = seen,
            ToPill::Action { place, .. } => self.click(&place.instance),
            _ => {}
        }
        Ok(())
    }

    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        while let Some(done) = self.work.take() {
            self.done(done);
        }
        self.check();
        for (instance, button) in &self.all {
            let wrong = self.wrong(&button.entry);
            if self.told.get(instance).map_or(!wrong.is_empty(), |told| *told != wrong) {
                bar.wrong(instance, wrong.clone())?;
                self.told.insert(instance.clone(), wrong);
            }
            let icon = glyph(&button.entry.icon, TextSize::Body, "buttonText");
            let tab = press_tab(icon, button.is_on, self.spoken(button));
            self.sent.show(bar, &Place::of(instance.clone()), [(Part::Tab, tab)])?;
        }
        Ok(())
    }

    fn wakes(&self) -> Option<i64> {
        self.all.values().filter_map(Button::due).min().filter(|_| self.seen)
    }
}

impl Buttons {
    /// One that's for the same as before goes on as it was, wherever it is now.
    fn read(&mut self, instances: &BTreeMap<String, Settings>) {
        let mut before: Vec<_> = std::mem::take(&mut self.all).into_values().collect();
        let one = |(instance, settings): (&String, &Settings)| {
            let entry = Entry::new(settings);
            let same = before.iter().position(|button| button.entry.does_as(&entry));
            let was = same.map(|at| before.remove(at)).unwrap_or_default();
            (instance.clone(), Button { entry, ..was })
        };
        self.all = instances.iter().map(one).collect();
    }

    fn name(&self, entry: &Entry) -> String {
        if entry.name.is_empty() { self.words.t("pill_name", &[]) } else { entry.name.clone() }
    }

    fn spoken(&self, button: &Button) -> String {
        let name = self.name(&button.entry);
        if !button.entry.is_switch() {
            return name;
        }
        let state = if button.is_on { "spoken.on" } else { "spoken.off" };
        self.words.t(state, &[("name", name.as_str().into())])
    }

    /// What can't be as the user has it.
    fn wrong(&self, entry: &Entry) -> Vec<String> {
        let name = self.name(entry);
        let refused = [guard::refuses(&entry.on), guard::refuses(&entry.off), entry.refused.clone()];
        let too_dangerous =
            |part| format!("{}: {part}", self.words.t("it_isn_t_run", &[("name", name.as_str().into())]));
        let mut all: Vec<_> = refused.into_iter().flatten().map(too_dangerous).collect();
        if entry.on.is_empty() && entry.is_switch() {
            all.push(self.words.t("off_but_not_on", &[("name", name.as_str().into())]));
        }
        all.iter_mut().for_each(|says| *says = says.chars().take(300).collect());
        all
    }

    fn refuse(&self, name: &str, part: &str) {
        notice::tell("dialog-warning", false, &self.words.t("it_isn_t_run", &[("name", name.into())]), part);
    }

    fn click(&mut self, instance: &str) {
        if self.all.get_mut(instance).is_some_and(|button| button.click(now())) {
            self.run(instance);
        }
    }

    fn run(&mut self, instance: &str) {
        let Some(entry) = self.all.get(instance).map(|button| &button.entry) else { return };
        let (name, is_switch) = (self.name(entry), entry.is_switch());
        let Some(button) = self.all.get_mut(instance) else { return };
        let was = button.is_on;
        self.number += 1;
        let Some(line) = button.run(self.number, now()) else {
            return notice::tell("dialog-information", false, &name, &self.words.t("no_command_yet", &[]));
        };
        if let Some(part) = guard::refuses(&line) {
            (button.runs, button.is_on) = (None, was);
            return self.refuse(&name, &part);
        }
        let run = Run { number: self.number, name, line, is_switch };
        self.work.start(move || {
            let began = now();
            let well = runs_well(&run.line);
            Done::Ended { run, well, soon: now() < began + STARTS }
        });
    }

    fn done(&mut self, done: Done) {
        match done {
            Done::Checked { number, is_on } => {
                let mut all = self.all.iter_mut();
                let its = all.find(|(_, button)| button.checks == Some(number));
                let clicked =
                    its.and_then(|(instance, button)| button.checked(is_on, now()).then(|| instance.clone()));
                if let Some(instance) = clicked {
                    self.run(&instance);
                }
            }
            Done::Ended { run, well, soon } => {
                let mut all = self.all.values_mut();
                let button = all.find(|button| button.runs.is_some_and(|(number, _)| number == run.number));
                // (a switch turned the other way since may have ended it itself)
                let tells = !well && soon && (button.is_some() || !run.is_switch);
                if let Some(button) = button {
                    button.ended(well);
                }
                if tells {
                    let title = self.words.t("it_didn_t_work", &[("name", run.name.as_str().into())]);
                    notice::tell("dialog-error", false, &title, &run.line);
                }
            }
        }
    }

    /// Those that are due, while the bar is seen; and those that were clicked.
    fn check(&mut self) {
        let (now, seen) = (now(), self.seen);
        for button in self.all.values_mut() {
            if button.due().is_none_or(|due| due > now) || !seen && !button.waits {
                continue;
            }
            self.number += 1;
            button.checks = Some(self.number);
            let (number, line) = (self.number, button.entry.check.clone());
            self.work.start(move || Done::Checked { number, is_on: says_yes(&line) });
        }
    }
}

/// Programs that make one root (`sudo`, `pkexec`) don't for it, nor for what it starts: the kernel sees to that. (What it asks a
/// service to do is up to that, which may ask the user.)
const NO_ROOT: [&str; 4] = ["setpriv", "--no-new-privs", "sh", "-c"];

/// A shell's command line, to its end. (In a scope of its own: what it starts lives on without the pill.)
fn runs_well(line: &str) -> bool {
    let mut command = Command::new("systemd-run");
    // (systemd would put in its own for a `${…}` or `$$` that's the shell's)
    command.args(["--user", "--scope", "--expand-environment=no", "--quiet", "--collect"]);
    command.args(["--description=button", "--"]).args(NO_ROOT).arg(line);
    match command.stdin(Stdio::null()).stdout(Stdio::null()).status() {
        Ok(status) => status.success(),
        Err(e) => {
            eprintln!("systemd-run can't be started: {e}");
            false
        }
    }
}

fn says_yes(line: &str) -> bool {
    let mut command = Command::new("timeout");
    command.args(["-k", "1", CHECK]).args(NO_ROOT).arg(line);
    let status = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    status.is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(off: &str, check: &str) -> Button {
        let entry =
            Entry { on: "on".into(), off: off.into(), check: check.into(), every: 1000, ..Entry::default() };
        Button { entry, ..Button::default() }
    }

    #[test]
    fn a_button_runs_the_same_each_time() {
        let mut button = button("", "check");
        for number in 1..3 {
            assert!(button.click(0));
            assert_eq!((button.run(number, 0).as_deref(), button.is_on), (Some("on"), false));
        }
        assert_eq!(button.due(), None, "only a switch is checked");
        assert_eq!(Button::default().run(1, 0), None, "no command");
    }

    #[test]
    fn a_switch_goes_between_two() {
        let mut switch = button("off", "");
        assert!(switch.click(0));
        assert_eq!((switch.run(1, 0).as_deref(), switch.is_on), (Some("on"), true));
        assert!(!switch.click(STARTS - 1), "it's being turned on");
        assert!(switch.click(STARTS), "one that goes on can be turned off");
        switch.ended(true);
        assert!(switch.click(0));
        assert_eq!((switch.run(2, 0).as_deref(), switch.is_on), (Some("off"), false));
        switch.ended(false);
        assert!(switch.is_on, "it couldn't be turned off");
    }

    #[test]
    fn a_check_comes_first() {
        let mut switch = button("off", "check");
        assert_eq!(switch.due(), Some(0));
        assert!(!switch.checked(false, 0), "nobody clicked");
        assert_eq!(switch.due(), Some(1000));
        assert!(!switch.click(500) && !switch.click(500), "it waits for the check");
        assert_eq!(switch.due(), Some(0), "at once");
        switch.checks = Some(1);
        assert_eq!(switch.due(), None, "one at a time");
        assert!(switch.checked(true, 500), "something else had turned it on");
        assert_eq!((switch.run(2, 500).as_deref(), switch.is_on), (Some("off"), false));
        assert_eq!(switch.due(), Some(500 + RUNS), "not while its command runs");
        switch.ended(true);
        assert_eq!(switch.due(), Some(0), "at once after it");
    }

    #[test]
    fn what_it_is_called_doesn_t_matter() {
        let one = button("off", "").entry;
        assert!(one.does_as(&Entry { name: "Lamp".into(), every: 1, ..one.clone() }));
        assert!(!one.does_as(&Entry { off: "other".into(), ..one.clone() }));
    }

    #[test]
    fn a_check_succeeds_or_not_and_is_never_root() {
        assert!(says_yes("true") && !says_yes("false"));
        assert!(says_yes("grep -q 'NoNewPrivs:.1' /proc/self/status"));
    }
}
