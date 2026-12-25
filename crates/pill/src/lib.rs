//! The kit for writing pills in Rust. It handles the connection to the bar, the translated texts and what
//! many pills have in common.
//!
//! ```no_run
//! use ostrobar_pill::{Bar, Program, Start, run};
//! use ostrobar_protocol::message::ToPill;
//! use std::{io, process::ExitCode};
//!
//! struct Pill;
//!
//! impl Program for Pill {
//!     fn start(bar: &Bar, start: Start) -> io::Result<Self> {
//!         bar.send_hello(&[], Vec::new())?;
//!         Ok(Self)
//!     }
//!     fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
//!         Ok(()) // Handle changed settings, pressed buttons and so on.
//!     }
//!     fn update(&mut self, bar: &Bar) -> io::Result<()> {
//!         Ok(()) // Show a tab for each entry in start.instances, with `SentViews`.
//!     }
//! }
//!
//! fn main() -> ExitCode {
//!     run::<Pill>()
//! }
//! ```
//!
//! `pills/example` is a complete pill.

pub mod calendar_event;
mod child_program;
pub mod clipboard;
pub mod elements;
pub mod file;
pub mod gpx;
mod keep_order;
mod latest_command;
mod launch;
mod memory;
pub mod notification;
pub mod places;
pub mod polyline;
mod program;
pub mod provider;
mod retry_pause;
mod sent_tabs;
mod sent_views;
mod settings;
pub mod setup;
mod temporary_folder;
mod temporary_values;
mod time;
mod units;
mod wake_limit;
pub mod web;
mod work;

pub use calendar_event::CalendarEvent;
pub use child_program::ChildProgram;
pub use keep_order::keep_order;
pub use latest_command::LatestCommandRunner;
pub use launch::{TerminalWindow, launch, launch_in_terminal, launch_with_input};
/// The compositor's screens, workspaces and windows. [`compositor::StateWatch`] tells when they change.
pub use ostrobar_compositor as compositor;
pub use ostrobar_core::programs::{is_installed, output_of, run_succeeds};
pub use ostrobar_core::sun::SunTimes;
pub use ostrobar_core::{files, home_folder, keep_running, keyring, texts};
pub use ostrobar_protocol::geo::GeoUri;
pub use program::{Program, Start, run};
pub use provider::Provider;
pub use retry_pause::retry_pause_ms;
pub use sent_tabs::SentTabs;
pub use sent_views::SentViews;
pub use settings::{Settings, first_settings, is_not_turned_off, list_setting, number_setting, text_setting};
pub use temporary_folder::TemporaryFolder;
pub use temporary_values::TemporaryValues;
pub use time::{
    DateTimeFormat, date_of, days_ahead, minutes_of_day, next_time_of_day, now, read_time,
    time_for_file_name, time_on_date,
};
pub use units::Units;
pub use work::Work;

use ostrobar_core::{folders, json_text, language::Language};
use ostrobar_protocol::{
    API_VERSION,
    message::{FromPill, Place, Receiver, Surroundings, ToPill},
    view::Part,
};
use rustix::{
    event::{EventfdFlags, PollFd, PollFlags, eventfd, poll},
    time::{
        Itimerspec, TimerfdClockId, TimerfdFlags, TimerfdTimerFlags, Timespec, timerfd_create,
        timerfd_settime,
    },
};
use std::{
    cell::RefCell,
    io::{self, Write},
    os::fd::OwnedFd,
    path::Path,
    sync::Arc,
};
use wake_limit::WakeLimit;

/// The texts in one language, which [`load_texts`] reads, and the values that are put into them.
pub use ostrobar_core::{language::Language as Texts, problem::TextValue};

/// The connection to the bar, over the pill's own stdin and stdout. The pill must not print anything else to
/// stdout. What it writes to stderr ends up in the bar's log.
#[derive(Debug, Default)]
pub struct Bar {
    /// Bytes that have arrived but haven't been read as messages yet.
    unread: Vec<u8>,
    timer: Option<OwnedFd>,
    waker: Option<Arc<OwnedFd>>,
    wake_limit: WakeLimit,
    /// In a pill's own tests: what the pill has sent, instead of sending it.
    sent_in_test: Option<RefCell<Vec<FromPill>>>,
}

/// What a pill tells the bar about itself, with [`Bar::send_hello_with`].
#[derive(Debug, Default)]
pub struct Hello<'a> {
    /// The commands that can be run from outside, with `ostrobar <pill> <command>`.
    pub commands: &'a [&'a str],
    /// What the pill can receive from other pills, and which questions it answers.
    pub receivers: Vec<Receiver>,
    /// The pill manages the bar. It can then send [`FromPill::Manage`], and gets [`ToPill::BarChanged`].
    pub manages_bar: bool,
    /// The pill needs to know where the bar is, and gets [`ToPill::Location`].
    pub needs_location: bool,
}

/// Wakes the pill from another thread. [`Bar::waker`] creates it.
#[derive(Debug, Clone)]
pub struct Waker(Arc<OwnedFd>);

impl Waker {
    pub fn wake(&self) {
        if let Err(e) = retry_if_interrupted(|| rustix::io::write(&*self.0, &1_u64.to_ne_bytes())) {
            eprintln!("the pill can't be woken: {e}");
        }
    }
}

/// What [`Bar::next_until`] returns.
#[derive(Debug)]
pub enum NextEvent {
    Message(Box<ToPill>),
    /// There is no message, but the pill should check what it has to do. The time has come, the computer's
    /// clock was changed, the computer has been asleep, or a [`Waker`] was used.
    Wake,
    /// The bar has closed, or has asked the pill to end.
    End,
}

/// Protects the memory of a pill that handles a password. Call it before the password is read. The user's
/// other programs then can't read the memory, and it isn't included in crash reports. Root can still read it,
/// and it can be written to swap.
///
/// The desktop's portals refuse to work with such a program. What needs them must be started as a program of
/// its own, as `ostrobar_bus::files::choose_in_own_process` does.
pub fn protect_memory() {
    use rustix::process::{DumpableBehavior, set_dumpable_behavior};
    if let Err(e) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("its memory can't be kept from other programs: {e}");
    }
}

impl Bar {
    pub fn connect() -> Self {
        Self::default()
    }

    /// Returns a stand-in for the bar, for a pill's own tests. It keeps what the pill sends, for
    /// [`Bar::take_sent`].
    pub fn stand_in() -> Self {
        Self { sent_in_test: Some(RefCell::default()), ..Self::default() }
    }

    /// Returns what a pill has sent to a stand-in since the last call.
    pub fn take_sent(&self) -> Vec<FromPill> {
        self.sent_in_test.as_ref().map(RefCell::take).unwrap_or_default()
    }

    /// Waits for the next message. Returns `None` when the bar has closed or has asked the pill to end. Pings
    /// are answered here. It isn't an iterator because it can fail.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> io::Result<Option<ToPill>> {
        loop {
            match self.next_until(None)? {
                NextEvent::Message(message) => return Ok(Some(*message)),
                NextEvent::Wake => {}
                NextEvent::End => return Ok(None),
            }
        }
    }

    /// Waits for the next message, but no longer than until `time`, in milliseconds as from [`now`]. Use it
    /// in a pill that also does things by itself. The time follows the computer's clock, so if it passes
    /// while the computer is asleep, the pill is told when the computer wakes. If the time has already passed each
    /// time that this is called, the pill is only woken once a second.
    pub fn next_until(&mut self, time: Option<i64>) -> io::Result<NextEvent> {
        let time = time.map(|time| self.wake_limit.limit(time, now()));
        loop {
            while let Some(line_end) = self.unread.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.unread.drain(..=line_end).collect();
                match serde_json::from_slice(&line) {
                    Ok(ToPill::Bye) => return Ok(NextEvent::End),
                    Ok(ToPill::Ping { request }) => self.send(&FromPill::Pong { request })?,
                    Ok(ToPill::Unknown) => {}
                    Ok(message) => return Ok(NextEvent::Message(Box::new(message))),
                    Err(e) => eprintln!("a message from the bar that can't be read: {e}"),
                }
            }
            if self.wait_for_wake(time)? {
                return Ok(NextEvent::Wake);
            }
            let unread_length = self.unread.len();
            self.unread.resize(unread_length + 64 * 1024, 0);
            let read_count =
                retry_if_interrupted(|| rustix::io::read(io::stdin(), &mut self.unread[unread_length..]))?;
            self.unread.truncate(unread_length + read_count);
            if read_count == 0 {
                return Ok(NextEvent::End);
            }
        }
    }

    /// Waits until there is something to read, and then returns false, or until the time has come, and then
    /// returns true.
    fn wait_for_wake(&mut self, time: Option<i64>) -> io::Result<bool> {
        let stdin = io::stdin();
        let mut poll_sources = vec![PollFd::new(&stdin, PollFlags::IN)];
        poll_sources.extend(self.waker.as_deref().map(|waker| PollFd::new(waker, PollFlags::IN)));
        let Some(time) = time else {
            retry_if_interrupted(|| poll(&mut poll_sources, None))?;
            let has_message = !poll_sources[0].revents().is_empty();
            return self.finish_wait(has_message);
        };
        let timer = match &mut self.timer {
            Some(timer) => timer,
            empty_timer => {
                empty_timer.insert(timerfd_create(TimerfdClockId::Realtime, TimerfdFlags::CLOEXEC)?)
            }
        };
        // A timer set to 0 would be turned off.
        let time = time.max(1);
        let wake_time = Timespec { tv_sec: time / 1000, tv_nsec: time % 1000 * 1_000_000 };
        let timer_setting =
            Itimerspec { it_interval: Timespec { tv_sec: 0, tv_nsec: 0 }, it_value: wake_time };
        let flags = TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET;
        match timerfd_settime(&*timer, flags, &timer_setting) {
            // The clock has been changed since the timer was set.
            Err(rustix::io::Errno::CANCELED) => return Ok(true),
            result => result?,
        };
        poll_sources.push(PollFd::new(&*timer, PollFlags::IN));
        retry_if_interrupted(|| poll(&mut poll_sources, None))?;
        // Messages come before the time. The time isn't lost, because it is found again on the next call.
        let has_message = !poll_sources[0].revents().is_empty();
        self.finish_wait(has_message)
    }

    /// Returns whether it was the time or another thread that ended the wait, and not a message. A message comes first,
    /// and the waker is then left as it is, so that the next wait ends at once.
    fn finish_wait(&self, has_message: bool) -> io::Result<bool> {
        if !has_message {
            self.reset_waker()?;
        }
        Ok(!has_message)
    }

    /// Resets the waker after another thread has used it.
    fn reset_waker(&self) -> io::Result<()> {
        if let Some(waker) = &self.waker {
            match retry_if_interrupted(|| rustix::io::read(&**waker, &mut [0; 8])) {
                Ok(_) | Err(rustix::io::Errno::AGAIN) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// Creates a waker for a thread that will have something for the pill. When the thread uses it,
    /// [`Bar::next_until`] returns [`NextEvent::Wake`].
    pub fn waker(&mut self) -> io::Result<Waker> {
        let waker = match &self.waker {
            Some(waker) => waker.clone(),
            None => Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?),
        };
        self.waker = Some(waker.clone());
        Ok(Waker(waker))
    }

    /// Opens one of the pill's own cards.
    pub fn open_card(&self, place: Place, part: Part) -> io::Result<()> {
        self.send(&FromPill::Open { place, part })
    }

    /// Reports what is wrong with an entry's settings. The bar shows it under ⚠.
    pub fn report_problems(&self, instance: &str, problems: Vec<String>) -> io::Result<()> {
        self.send(&FromPill::SettingsProblems { instance: instance.into(), problems })
    }

    pub fn close_card(&self, place: &Place) -> io::Result<()> {
        self.send(&FromPill::Close { place: place.clone(), away: false })
    }

    /// Closes the card because a window is about to take over. The bar lets go of the keyboard too.
    pub fn close_card_for_window(&self, place: &Place) -> io::Result<()> {
        self.send(&FromPill::Close { place: place.clone(), away: true })
    }

    /// Opens or closes the card, for a command. `open_place` is the place whose card is open. If there is none, the
    /// card of `first_instance` opens on the screen that the user is on.
    pub fn toggle_card(&self, open_place: Option<&Place>, first_instance: Option<&String>) -> io::Result<()> {
        match (open_place, first_instance) {
            (Some(place), _) => self.close_card(place),
            (None, Some(instance)) => self.open_card(Place::for_instance(instance.clone()), Part::Full),
            (None, None) => Ok(()),
        }
    }

    pub fn send(&self, message: &FromPill) -> io::Result<()> {
        if let Some(sent_messages) = &self.sent_in_test {
            sent_messages.borrow_mut().push(message.clone());
            return Ok(());
        }
        let mut stdout = io::stdout().lock();
        serde_json::to_writer(&mut stdout, message)?;
        stdout.write_all(b"\n")?;
        stdout.flush()
    }

    /// Answers the bar's `hello`. `commands` can be run from outside with `ostrobar <pill> <command>`, and
    /// `receivers` are what the pill takes from other pills and the questions it answers.
    pub fn send_hello(&self, commands: &[&str], receivers: Vec<Receiver>) -> io::Result<()> {
        self.send_hello_with(Hello { commands, receivers, ..Hello::default() })
    }

    /// Answers the bar's `hello`, for a pill that also needs the other fields in [`Hello`].
    pub fn send_hello_with(&self, hello: Hello) -> io::Result<()> {
        let Hello { commands, receivers, manages_bar: manages, needs_location: location } = hello;
        let commands = commands.iter().map(|c| (*c).to_owned()).collect();
        let needs = if location { vec!["location".to_owned()] } else { Vec::new() };
        self.send(&FromPill::Hello { api: API_VERSION, commands, receivers, manages, needs })
    }

    /// Answers a command.
    pub fn reply(&self, request: u64, ok: bool, text: impl Into<String>) -> io::Result<()> {
        self.send(&FromPill::Reply { request, ok, text: text.into() })
    }
}

/// Runs a system call again if a signal interrupted it.
fn retry_if_interrupted<T>(mut call: impl FnMut() -> rustix::io::Result<T>) -> rustix::io::Result<T> {
    loop {
        match call() {
            Err(rustix::io::Errno::INTR) => {}
            result => return result,
        }
    }
}

/// Reads the pill's texts in the user's language, from its `languages` folder. [`Language::t`] finds a text
/// by its key, and uses English if it isn't translated. The path is relative, since the bar starts each pill
/// in its own folder.
pub fn load_texts(surroundings: &Surroundings) -> Language {
    load_texts_in("languages".as_ref(), &surroundings.language).with_locale(&surroundings.locale)
}

fn load_texts_in(folder: &Path, code: &str) -> Language {
    let read_texts = |code: &str| {
        let path = folder.join(format!("{code}.json"));
        let text = folders::read_file(&path).ok().flatten()?;
        let texts = json_text::read_json(&text).ok().and_then(|v| v.as_object().cloned());
        if texts.is_none() {
            eprintln!("{}: can't be read", path.display());
        }
        texts
    };
    let english = read_texts("en").unwrap_or_default();
    Language::new(code, &read_texts(code).unwrap_or_default(), &english)
}
