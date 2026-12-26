//! Buttons that run the user's commands, and switches that change between two commands. A switch is bright
//! while it is on.
//!
//! A switch can have a check: a command that tells whether it is on. The check runs first after a click, so
//! that the right one of the two commands is run, and once more when that command has ended.

mod guard;

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts, Work,
    elements::{button_tab, glyph},
    load_texts, notification, now, number_setting, run, text_setting,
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

/// The longest time a check may take, in seconds. If it takes longer, the switch counts as off.
const CHECK_TIME_LIMIT_SECONDS: &str = "10";
/// How long to wait before a switch is checked while its command is still running, in milliseconds. The
/// command may need a while to have its effect.
const CHECK_DELAY_DURING_COMMAND_MS: i64 = 30_000;
/// How long a command counts as starting, in milliseconds.
///
/// If a command fails later than this, no error is shown, because it did start. It may be a program that the
/// user has closed. A switch can't be pressed again until its command has ended or this time has passed,
/// because otherwise both of its commands could run at once.
const STARTING_TIME_MS: i64 = 5_000;

/// The user's settings for one button or switch.
#[derive(Debug, Default, Clone, PartialEq)]
struct ButtonSettings {
    name: String,
    icon: String,
    on_command: String,
    off_command: String,
    check_command: String,
    /// The part of the check command that was refused as too dangerous. The switch then has no check.
    refused_check: Option<String>,
    /// The time between two checks, in milliseconds.
    check_interval_ms: i64,
}

impl ButtonSettings {
    fn new(settings: &Settings) -> Self {
        let read_text = |key| text_setting(settings, key).trim().to_owned();
        let name = Some(read_text("name")).filter(|name| !name.is_empty()).unwrap_or_else(|| read_text("id"));
        let refused_check = guard::find_refused_part(text_setting(settings, "check"));
        let check_command = if refused_check.is_some() { String::new() } else { read_text("check") };
        let check_interval_ms = number_setting(settings, "updateEverySeconds", 1..=3600) * 1000;
        Self {
            refused_check,
            name,
            icon: read_text("icon"),
            on_command: read_text("on"),
            off_command: read_text("off"),
            check_command,
            check_interval_ms,
        }
    }

    fn is_switch(&self) -> bool {
        !self.off_command.is_empty()
    }

    /// Whether this is a switch with a command that tells if it is on.
    fn is_checked(&self) -> bool {
        self.is_switch() && !self.check_command.is_empty()
    }

    /// Whether two entries do the same thing. Their names and icons don't matter.
    fn does_same_as(&self, other: &Self) -> bool {
        (&self.on_command, &self.off_command, &self.check_command, &self.refused_check)
            == (&other.on_command, &other.off_command, &other.check_command, &other.refused_check)
    }
}

/// A button and what is going on with it. Each command and check that is started gets a number of its own.
/// The number connects the result to the right button, or to none if the button has done something else
/// since.
#[derive(Debug, Default)]
struct Button {
    settings: ButtonSettings,
    is_on: bool,
    /// The switch was clicked, and its command will run when the check has told whether it is on.
    is_waiting_for_check: bool,
    /// The number of the command that is running, and when it started. None if no command is running.
    running_command: Option<(u64, i64)>,
    /// What the switch goes back to if the command fails: what it was before, or what a check has said since.
    is_on_after_failure: bool,
    /// The number of the check that is running.
    running_check: Option<u64>,
    /// When the next check is due.
    planned_check_at: i64,
}

impl Button {
    /// Handles a click. Returns true if the command should run now. A click is ignored if the switch is
    /// already waiting for its check, or if its command has just been started.
    fn handle_click(&mut self, now: i64) -> bool {
        let settings = &self.settings;
        let is_busy = settings.is_switch()
            && self.running_command.is_some_and(|(_, started_at)| now < started_at + STARTING_TIME_MS);
        if self.is_waiting_for_check || is_busy {
            return false;
        }
        self.is_waiting_for_check = settings.is_checked();
        !self.is_waiting_for_check
    }

    /// Returns the command to run. A switch shows its new state at once, before the command has ended. If there
    /// is nothing to run, nothing changes, and a command that is already running isn't forgotten.
    fn choose_command_and_switch(&mut self, task_number: u64, now: i64) -> Result<String, NothingToRun> {
        let settings = &self.settings;
        let command_line =
            if settings.is_switch() && self.is_on { &settings.off_command } else { &settings.on_command };
        if command_line.is_empty() {
            return Err(NothingToRun::NotWritten);
        }
        if let Some(refused_part) = guard::find_refused_part(command_line) {
            return Err(NothingToRun::Refused(refused_part));
        }
        let command_line = command_line.clone();
        self.is_on_after_failure = self.is_on;
        self.is_on = settings.is_switch() && !self.is_on;
        (self.running_command, self.running_check) = (Some((task_number, now)), None);
        Ok(command_line)
    }

    /// Handles the end of the command. If it failed, the switch isn't turned after all.
    fn handle_command_end(&mut self, has_succeeded: bool) {
        // A check that is still running may have looked before the command had its effect.
        (self.running_command, self.running_check, self.planned_check_at) = (None, None, 0);
        if !has_succeeded {
            self.is_on = self.is_on_after_failure;
        }
    }

    /// Stores the result of a check. Returns true if a click was waiting for it, so that the command should
    /// run now.
    fn handle_check_result(&mut self, is_on: bool, now: i64) -> bool {
        (self.running_check, self.is_on, self.planned_check_at) =
            (None, is_on, now + self.settings.check_interval_ms);
        self.is_on_after_failure = is_on;
        std::mem::take(&mut self.is_waiting_for_check)
    }

    /// Returns when the next check is due. Returns None if there is nothing to check, or if a check is
    /// already running.
    fn next_check_at(&self) -> Option<i64> {
        let can_check = self.settings.is_checked() && self.running_check.is_none();
        let planned_time = || {
            self.running_command.map_or(self.planned_check_at, |(_, started_at)| {
                self.planned_check_at.max(started_at + CHECK_DELAY_DURING_COMMAND_MS)
            })
        };
        can_check.then(|| if self.is_waiting_for_check { 0 } else { planned_time() })
    }
}

/// Why a click doesn't run a command.
#[derive(Debug, PartialEq)]
enum NothingToRun {
    /// The user hasn't written a command.
    NotWritten,
    /// The command has this part, which is too dangerous.
    Refused(String),
}

/// A command that was started by a click.
struct StartedCommand {
    task_number: u64,
    button_name: String,
    command_line: String,
    is_switch: bool,
}

enum WorkResult {
    CommandEnded { command: StartedCommand, has_succeeded: bool, has_ended_early: bool },
    CheckEnded { task_number: u64, is_on: bool },
}

struct Buttons {
    texts: Texts,
    buttons: BTreeMap<String, Button>,
    /// The number that was given to the latest command or check.
    last_task_number: u64,
    /// Whether somebody may be looking at the switches, so that they have to be right. Nobody knows what the user's own
    /// checks do, and they may use the network, so they rest while the user is away.
    is_watched: bool,
    work: Work<WorkResult>,
    sent_views: SentViews,
    /// The problems that the bar was last told about, by instance.
    reported_problems: BTreeMap<String, Vec<String>>,
}

fn main() -> ExitCode {
    run::<Buttons>()
}

impl Program for Buttons {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        let mut buttons = Self {
            texts: load_texts(&surroundings),
            buttons: BTreeMap::new(),
            last_task_number: 0,
            is_watched: true,
            work: Work::new(waker),
            sent_views: SentViews::default(),
            reported_problems: BTreeMap::new(),
        };
        buttons.read_settings(&instances);
        Ok(buttons)
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.read_settings(&instances);
                self.sent_views.retain_instances(&instances);
                // The bar also forgets the problems of entries that are gone.
                self.reported_problems.retain(|instance, _| instances.contains_key(instance));
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Visible { visible, user_away } => self.is_watched = visible && !user_away,
            ToPill::Action { place, .. } => self.handle_click(&place.instance),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        while let Some(result) = self.work.take_result() {
            self.handle_result(result);
        }
        self.start_due_checks();
        for (instance, button) in &self.buttons {
            let problems = self.settings_problems(&button.settings);
            if self
                .reported_problems
                .get(instance)
                .map_or(!problems.is_empty(), |reported| *reported != problems)
            {
                bar.report_problems(instance, problems.clone())?;
                self.reported_problems.insert(instance.clone(), problems);
            }
            let icon = glyph(&button.settings.icon, TextSize::Body, "buttonText");
            let tab = button_tab(icon, button.is_on, self.spoken_name(button));
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), [(Part::Tab, tab)])?;
        }
        Ok(())
    }

    fn next_wake(&self) -> Option<i64> {
        self.buttons.values().filter_map(Button::next_check_at).min().filter(|_| self.is_watched)
    }
}

impl Buttons {
    /// Reads the entries. An entry that does the same as one from before the change keeps that button's
    /// state, even if it has changed place.
    fn read_settings(&mut self, instances: &BTreeMap<String, Settings>) {
        let mut old_buttons: Vec<_> = std::mem::take(&mut self.buttons).into_values().collect();
        let read_button = |(instance, settings): (&String, &Settings)| {
            let button_settings = ButtonSettings::new(settings);
            let old_index =
                old_buttons.iter().position(|button| button.settings.does_same_as(&button_settings));
            let old_button = old_index.map(|index| old_buttons.remove(index)).unwrap_or_default();
            (instance.clone(), Button { settings: button_settings, ..old_button })
        };
        self.buttons = instances.iter().map(read_button).collect();
    }

    fn display_name(&self, settings: &ButtonSettings) -> String {
        if settings.name.is_empty() { self.texts.t("pill_name", &[]) } else { settings.name.clone() }
    }

    fn spoken_name(&self, button: &Button) -> String {
        let name = self.display_name(&button.settings);
        if !button.settings.is_switch() {
            return name;
        }
        let text_key = if button.is_on { "spoken.on" } else { "spoken.off" };
        self.texts.t(text_key, &[("name", name.as_str().into())])
    }

    /// Returns the problems with the user's settings.
    fn settings_problems(&self, settings: &ButtonSettings) -> Vec<String> {
        let name = self.display_name(settings);
        let refused_parts = [
            guard::find_refused_part(&settings.on_command),
            guard::find_refused_part(&settings.off_command),
            settings.refused_check.clone(),
        ];
        let describe_refusal = |refused_part| {
            format!("{}: {refused_part}", self.texts.t("it_isn_t_run", &[("name", name.as_str().into())]))
        };
        let mut problems: Vec<_> = refused_parts.into_iter().flatten().map(describe_refusal).collect();
        if settings.on_command.is_empty() && settings.is_switch() {
            problems.push(self.texts.t("off_but_not_on", &[("name", name.as_str().into())]));
        }
        problems.iter_mut().for_each(|problem| *problem = problem.chars().take(300).collect());
        problems
    }

    fn notify_refusal(&self, button_name: &str, refused_part: &str) {
        notification::show(
            "dialog-warning",
            false,
            &self.texts.t("it_isn_t_run", &[("name", button_name.into())]),
            refused_part,
        );
    }

    fn handle_click(&mut self, instance: &str) {
        if self.buttons.get_mut(instance).is_some_and(|button| button.handle_click(now())) {
            self.start_command(instance);
        }
    }

    fn start_command(&mut self, instance: &str) {
        let Some(settings) = self.buttons.get(instance).map(|button| &button.settings) else { return };
        let (name, is_switch) = (self.display_name(settings), settings.is_switch());
        let Some(button) = self.buttons.get_mut(instance) else { return };
        self.last_task_number += 1;
        let command_line = match button.choose_command_and_switch(self.last_task_number, now()) {
            Ok(command_line) => command_line,
            Err(NothingToRun::Refused(refused_part)) => return self.notify_refusal(&name, &refused_part),
            Err(NothingToRun::NotWritten) => {
                let text = self.texts.t("no_command_yet", &[]);
                return notification::show("dialog-information", false, &name, &text);
            }
        };
        let command =
            StartedCommand { task_number: self.last_task_number, button_name: name, command_line, is_switch };
        self.work.start(move || {
            let started_at = now();
            let has_succeeded = run_command(&command.command_line);
            WorkResult::CommandEnded {
                command,
                has_succeeded,
                has_ended_early: now() < started_at + STARTING_TIME_MS,
            }
        });
    }

    fn handle_result(&mut self, result: WorkResult) {
        match result {
            WorkResult::CheckEnded { task_number, is_on } => {
                let mut buttons = self.buttons.iter_mut();
                let checked_button = buttons.find(|(_, button)| button.running_check == Some(task_number));
                let clicked_instance = checked_button.and_then(|(instance, button)| {
                    button.handle_check_result(is_on, now()).then(|| instance.clone())
                });
                if let Some(instance) = clicked_instance {
                    self.start_command(&instance);
                }
            }
            WorkResult::CommandEnded { command, has_succeeded, has_ended_early } => {
                let mut buttons = self.buttons.values_mut();
                let button = buttons.find(|button| {
                    button.running_command.is_some_and(|(task_number, _)| task_number == command.task_number)
                });
                // If the button is no longer waiting for this command, the switch was turned the other way in
                // the meantime. That may be what ended the command, so it isn't reported as an error.
                let is_start_failure =
                    !has_succeeded && has_ended_early && (button.is_some() || !command.is_switch);
                if let Some(button) = button {
                    button.handle_command_end(has_succeeded);
                }
                if is_start_failure {
                    let title =
                        self.texts.t("it_didn_t_work", &[("name", command.button_name.as_str().into())]);
                    notification::show("dialog-error", false, &title, &command.command_line);
                }
            }
        }
    }

    /// Starts the checks that are due. While nobody can see them, only switches that were clicked are
    /// checked.
    fn start_due_checks(&mut self) {
        let (now, is_watched) = (now(), self.is_watched);
        for button in self.buttons.values_mut() {
            if button.next_check_at().is_none_or(|due_at| due_at > now)
                || !is_watched && !button.is_waiting_for_check
            {
                continue;
            }
            self.last_task_number += 1;
            button.running_check = Some(self.last_task_number);
            let (task_number, command_line) = (self.last_task_number, button.settings.check_command.clone());
            self.work.start(move || WorkResult::CheckEnded { task_number, is_on: run_check(&command_line) });
        }
    }
}

/// Runs a command in a way that keeps it from becoming root. The kernel makes sure that `sudo` and `pkexec`
/// have no effect for the command, nor for what it starts. The command can still ask a service to do
/// something, and the service may then ask the user for permission.
const SHELL_WITHOUT_ROOT: [&str; 4] = ["setpriv", "--no-new-privs", "sh", "-c"];

/// Runs a shell command and waits for it to end. Returns whether it succeeded. It runs in a systemd scope of
/// its own, so that what it starts lives on when the pill ends.
fn run_command(command_line: &str) -> bool {
    let mut command = Command::new("systemd-run");
    // Without `--expand-environment=no`, systemd would replace `${…}` and `$$`, which are meant for the
    // shell.
    command.args(["--user", "--scope", "--expand-environment=no", "--quiet", "--collect"]);
    command.args(["--description=button", "--"]).args(SHELL_WITHOUT_ROOT).arg(command_line);
    match command.stdin(Stdio::null()).stdout(Stdio::null()).status() {
        Ok(status) => status.success(),
        Err(e) => {
            eprintln!("systemd-run can't be started: {e}");
            false
        }
    }
}

fn run_check(command_line: &str) -> bool {
    let mut command = Command::new("timeout");
    command.args(["-k", "1", CHECK_TIME_LIMIT_SECONDS]).args(SHELL_WITHOUT_ROOT).arg(command_line);
    let status = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    status.is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Surroundings;

    fn new_button(off_command: &str, check_command: &str) -> Button {
        let settings = ButtonSettings {
            on_command: "on".into(),
            off_command: off_command.into(),
            check_command: check_command.into(),
            check_interval_ms: 1000,
            ..ButtonSettings::default()
        };
        Button { settings, ..Button::default() }
    }

    #[test]
    fn checks_rest_while_nobody_is_looking() {
        let mut bar = Bar::stand_in();
        let mut buttons = Buttons {
            texts: load_texts(&Surroundings::default()),
            buttons: BTreeMap::from([("lamp".into(), new_button("off", "check"))]),
            last_task_number: 0,
            is_watched: true,
            work: Work::new(bar.waker().expect("a waker")),
            sent_views: SentViews::default(),
            reported_problems: BTreeMap::new(),
        };
        let mut is_check_due = |visible, user_away| {
            buttons.handle_message(&bar, ToPill::Visible { visible, user_away }).expect("handled");
            buttons.next_wake().is_some()
        };
        assert!(is_check_due(true, false));
        assert!(!is_check_due(true, true) && !is_check_due(false, false));
        assert!(is_check_due(true, false), "at once when the user is back");
    }

    #[test]
    fn a_button_runs_the_same_each_time() {
        let mut button = new_button("", "check");
        for task_number in 1..3 {
            assert!(button.handle_click(0));
            assert_eq!(
                (button.choose_command_and_switch(task_number, 0).as_deref(), button.is_on),
                (Ok("on"), false)
            );
        }
        assert_eq!(button.next_check_at(), None, "only a switch is checked");
        assert_eq!(
            Button::default().choose_command_and_switch(1, 0),
            Err(NothingToRun::NotWritten),
            "no command"
        );
    }

    #[test]
    fn a_switch_alternates_between_its_commands() {
        let mut switch = new_button("off", "");
        assert!(switch.handle_click(0));
        assert_eq!((switch.choose_command_and_switch(1, 0).as_deref(), switch.is_on), (Ok("on"), true));
        assert!(!switch.handle_click(STARTING_TIME_MS - 1), "it's being turned on");
        assert!(switch.handle_click(STARTING_TIME_MS), "one that goes on can be turned off");
        switch.handle_command_end(true);
        assert!(switch.handle_click(0));
        assert_eq!((switch.choose_command_and_switch(2, 0).as_deref(), switch.is_on), (Ok("off"), false));
        switch.handle_command_end(false);
        assert!(switch.is_on, "it couldn't be turned off");
    }

    #[test]
    fn a_check_comes_first() {
        let mut switch = new_button("off", "check");
        assert_eq!(switch.next_check_at(), Some(0));
        assert!(!switch.handle_check_result(false, 0), "nobody clicked");
        assert_eq!(switch.next_check_at(), Some(1000));
        assert!(!switch.handle_click(500) && !switch.handle_click(500), "it waits for the check");
        assert_eq!(switch.next_check_at(), Some(0), "at once");
        switch.running_check = Some(1);
        assert_eq!(switch.next_check_at(), None, "one at a time");
        assert!(switch.handle_check_result(true, 500), "something else had turned it on");
        assert_eq!((switch.choose_command_and_switch(2, 500).as_deref(), switch.is_on), (Ok("off"), false));
        assert_eq!(
            switch.next_check_at(),
            Some(500 + CHECK_DELAY_DURING_COMMAND_MS),
            "not while its command runs"
        );
        switch.handle_command_end(true);
        assert_eq!(switch.next_check_at(), Some(0), "at once after it");
    }

    #[test]
    fn a_refused_command_does_not_make_the_running_one_forgotten() {
        let mut switch = new_button("sudo off", "");
        assert_eq!(switch.choose_command_and_switch(1, 0).as_deref(), Ok("on"));
        assert!(matches!(switch.choose_command_and_switch(2, 0), Err(NothingToRun::Refused(_))));
        assert_eq!((switch.running_command, switch.is_on), (Some((1, 0)), true));
        switch.handle_command_end(false);
        assert!(!switch.is_on, "it couldn't be turned on");
    }

    /// What can happen to a switch, to its commands and to what it turns on.
    #[derive(Debug, Clone, Copy)]
    enum Event {
        Click,
        CheckStarts,
        CheckEnds,
        /// What the command turns on or off has changed, and the command goes on.
        CommandTakesEffect,
        CommandSucceeds,
        CommandFails,
        TimePasses,
    }

    /// A switch together with what it turns on. No command is run.
    struct Lamp {
        switch: Button,
        now: i64,
        last_task_number: u64,
        is_lit: bool,
        /// The number of the latest command, and whether it turns the lamp on. None if it has ended.
        command: Option<(u64, bool)>,
        /// The number of the check that runs, and what it saw.
        check: Option<(u64, bool)>,
        /// The lamp is as the last check said, and no command has been started since.
        is_known: bool,
    }

    impl Lamp {
        fn start_command(&mut self) {
            self.last_task_number += 1;
            let command_line = self.switch.choose_command_and_switch(self.last_task_number, self.now);
            if let Ok(command_line) = command_line {
                (self.command, self.is_known) = (Some((self.last_task_number, command_line == "on")), false);
            }
        }

        fn handle_event(&mut self, event: Event) {
            match event {
                Event::Click if self.switch.handle_click(self.now) => self.start_command(),
                Event::CheckStarts
                    if self.switch.next_check_at().is_some_and(|due_at| due_at <= self.now) =>
                {
                    self.last_task_number += 1;
                    self.switch.running_check = Some(self.last_task_number);
                    self.check = Some((self.last_task_number, self.is_lit));
                }
                Event::CheckEnds => {
                    let Some((task_number, was_lit)) = self.check.take() else { return };
                    if self.switch.running_check == Some(task_number) {
                        self.is_known = was_lit == self.is_lit;
                        if self.switch.handle_check_result(was_lit, self.now) {
                            self.start_command();
                        }
                    }
                }
                Event::CommandTakesEffect => {
                    if let Some((_, turns_on)) = self.command {
                        self.is_known &= self.is_lit == turns_on;
                        self.is_lit = turns_on;
                    }
                }
                Event::CommandSucceeds
                    if self.command.is_some_and(|(_, turns_on)| turns_on != self.is_lit) => {}
                Event::CommandSucceeds | Event::CommandFails => {
                    let Some((task_number, turns_on)) = self.command.take() else { return };
                    assert_eq!(self.switch.running_command.map(|(number, _)| number), Some(task_number));
                    let has_succeeded = matches!(event, Event::CommandSucceeds);
                    self.switch.handle_command_end(has_succeeded);
                    // Without a check, only the commands say how it is.
                    let is_right =
                        self.switch.settings.is_checked() || self.switch.is_on == (turns_on == has_succeeded);
                    assert!(is_right, "turns on: {turns_on}, succeeded: {has_succeeded}");
                }
                Event::TimePasses => self.now += STARTING_TIME_MS,
                Event::Click | Event::CheckStarts => {}
            }
        }

        /// Returns everything that decides what happens next.
        fn state(&self) -> impl Ord + Clone + use<> {
            let Button {
                is_on, is_waiting_for_check, running_command, running_check, planned_check_at, ..
            } = self.switch;
            let command_age = running_command
                .map(|(_, started_at)| (self.now - started_at).min(CHECK_DELAY_DURING_COMMAND_MS));
            (
                (is_on, is_waiting_for_check, command_age, (planned_check_at - self.now).max(0)),
                (self.is_lit, self.command.map(|(_, turns_on)| turns_on), self.is_known),
                self.check.map(|(task_number, was_lit)| (was_lit, running_check == Some(task_number))),
            )
        }
    }

    #[test]
    fn a_switch_shows_what_is_true_whatever_happens() {
        let events = [
            Event::Click,
            Event::CheckStarts,
            Event::CheckEnds,
            Event::CommandTakesEffect,
            Event::CommandSucceeds,
            Event::CommandFails,
            Event::TimePasses,
        ];
        for check_command in ["check", ""] {
            ostrobar_fuzz::explore(&events, |events| {
                let mut switch = new_button("off", check_command);
                switch.settings.check_interval_ms = 2 * STARTING_TIME_MS;
                let mut lamp = Lamp {
                    switch,
                    now: 0,
                    last_task_number: 0,
                    is_lit: false,
                    command: None,
                    check: None,
                    is_known: false,
                };
                events.iter().for_each(|event| lamp.handle_event(*event));
                let (is_on, is_lit) = (lamp.switch.is_on, lamp.is_lit);
                assert!(!lamp.is_known || is_on == is_lit, "the last check was right: {events:?}");
                // While a command runs, the switch already shows what it is going to be.
                let is_at_rest = lamp.command.is_none() && lamp.switch.settings.is_checked();
                let is_checked_soon = lamp.switch.running_check.is_some()
                    || lamp.switch.next_check_at().is_some_and(|due_at| due_at <= lamp.now);
                assert!(!is_at_rest || is_checked_soon || is_on == is_lit, "nobody would notice: {events:?}");
                lamp.state()
            });
        }
    }

    #[test]
    fn names_and_intervals_do_not_matter() {
        let settings = new_button("off", "").settings;
        assert!(settings.does_same_as(&ButtonSettings {
            name: "Lamp".into(),
            check_interval_ms: 1,
            ..settings.clone()
        }));
        assert!(!settings.does_same_as(&ButtonSettings { off_command: "other".into(), ..settings.clone() }));
    }

    #[test]
    fn a_check_succeeds_or_not_and_is_never_root() {
        assert!(run_check("true") && !run_check("false"));
        assert!(run_check("grep -q 'NoNewPrivs:.1' /proc/self/status"));
    }
}
