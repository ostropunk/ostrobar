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
//!         bar.hello(&[], Vec::new())?;
//!         Ok(Self)
//!     }
//!     fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
//!         Ok(()) // Handle changed settings, pressed buttons and so on.
//!     }
//!     fn follow(&mut self, bar: &Bar) -> io::Result<()> {
//!         Ok(()) // Show a tab for each entry in start.instances, with `Sent`.
//!     }
//! }
//!
//! fn main() -> ExitCode {
//!     run::<Pill>()
//! }
//! ```
//!
//! `pills/example` is a complete pill.

mod changer;
pub mod clipboard;
pub mod event;
pub mod file;
pub mod gpx;
mod held;
mod launch;
mod memory;
pub mod notice;
pub mod parts;
pub mod places;
pub mod polyline;
mod program;
pub mod provider;
mod running;
mod sent;
mod settings;
pub mod setup;
mod shelf;
mod steady;
mod tabs;
mod time;
mod units;
pub mod web;
mod work;

pub use changer::Changer;
pub use event::Event;
pub use held::Held;
pub use launch::{TerminalWindow, launch, launch_in_terminal, launch_with};
/// The compositor's screens, workspaces and windows. [`compositor::Watch`] tells when they change.
pub use ostrobar_compositor as compositor;
pub use ostrobar_core::programs::{asked, is_installed, succeeds};
pub use ostrobar_core::sun::Sun;
pub use ostrobar_core::{files, home, keep, keyring, texts};
pub use ostrobar_protocol::geo::Geo;
pub use program::{Program, Start, run};
pub use provider::Provider;
pub use running::Running;
pub use sent::Sent;
pub use settings::{Settings, first_of, is_on, list_of, number, text_of};
pub use shelf::Shelf;
pub use steady::steady;
pub use tabs::Tabs;
pub use time::{Clock, days_ahead, minutes, moment, next_at, now, read_time, stamp, today};
pub use units::Units;
pub use work::Work;

use ostrobar_core::{folders, language::Language, text};
use ostrobar_protocol::{
    API,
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
    io::{self, Write},
    os::fd::OwnedFd,
    path::Path,
    sync::Arc,
};

/// The texts in one language, which [`words`] reads, and the values that are put into them.
pub use ostrobar_core::{language::Language as Words, problem::Say};

/// The connection to the bar, over the pill's own stdin and stdout. The pill must not print anything else to
/// stdout. What it writes to stderr ends up in the bar's log.
#[derive(Debug, Default)]
pub struct Bar {
    /// Bytes that have arrived but haven't been read as messages yet.
    come: Vec<u8>,
    timer: Option<OwnedFd>,
    waker: Option<Arc<OwnedFd>>,
}

/// What a pill tells the bar about itself, with [`Bar::hello_with`].
#[derive(Debug, Default)]
pub struct Hello<'a> {
    /// The commands that can be run from outside, with `ostrobar <pill> <command>`.
    pub commands: &'a [&'a str],
    /// What the pill can receive from other pills, and which questions it answers.
    pub receivers: Vec<Receiver>,
    /// The pill manages the bar. It can then send [`FromPill::Manage`], and gets [`ToPill::Changed`].
    pub manages: bool,
    /// The pill needs to know where the bar is, and gets [`ToPill::Location`].
    pub location: bool,
}

/// Wakes the pill from another thread. [`Bar::waker`] creates it.
#[derive(Debug, Clone)]
pub struct Waker(Arc<OwnedFd>);

impl Waker {
    pub fn wake(&self) {
        if let Err(e) = retry(|| rustix::io::write(&*self.0, &1_u64.to_ne_bytes())) {
            eprintln!("the pill can't be woken: {e}");
        }
    }
}

/// What [`Bar::next_by`] returns.
#[derive(Debug)]
pub enum Next {
    Message(Box<ToPill>),
    /// There is no message, but the pill should check what it has to do. The time has come, the computer's
    /// clock was changed, the computer has been asleep, or a [`Waker`] was used.
    Time,
    /// The bar has closed, or has asked the pill to end.
    End,
}

/// Protects the memory of a pill that handles a password. Call it before the password is read. The user's
/// other programs then can't read the memory, and it isn't included in crash reports. Root can still read it,
/// and it can be written to swap.
///
/// The desktop's portals refuse to work with such a program. What needs them must be started as a program of
/// its own, as `ostrobar_bus::files::choose_apart` does.
pub fn private() {
    use rustix::process::{DumpableBehavior, set_dumpable_behavior};
    if let Err(e) = set_dumpable_behavior(DumpableBehavior::NotDumpable) {
        eprintln!("its memory can't be kept from other programs: {e}");
    }
}

impl Bar {
    pub fn connect() -> Self {
        Self::default()
    }

    /// Waits for the next message. Returns `None` when the bar has closed or has asked the pill to end. Pings
    /// are answered here. It isn't an iterator because it can fail.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> io::Result<Option<ToPill>> {
        loop {
            match self.next_by(None)? {
                Next::Message(message) => return Ok(Some(*message)),
                Next::Time => {}
                Next::End => return Ok(None),
            }
        }
    }

    /// Waits for the next message, but no longer than until `time`, in milliseconds as from [`now`]. Use it
    /// in a pill that also does things by itself. The time follows the computer's clock, so if it passes
    /// while the computer is asleep, the pill is told when the computer wakes.
    pub fn next_by(&mut self, time: Option<i64>) -> io::Result<Next> {
        loop {
            while let Some(end) = self.come.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.come.drain(..=end).collect();
                match serde_json::from_slice(&line) {
                    Ok(ToPill::Bye) => return Ok(Next::End),
                    Ok(ToPill::Ping { request }) => self.send(&FromPill::Pong { request })?,
                    Ok(ToPill::Unknown) => {}
                    Ok(message) => return Ok(Next::Message(Box::new(message))),
                    Err(e) => eprintln!("a message from the bar that can't be read: {e}"),
                }
            }
            if self.wait(time)? {
                return Ok(Next::Time);
            }
            let start = self.come.len();
            self.come.resize(start + 64 * 1024, 0);
            let read = retry(|| rustix::io::read(io::stdin(), &mut self.come[start..]))?;
            self.come.truncate(start + read);
            if read == 0 {
                return Ok(Next::End);
            }
        }
    }

    /// Waits until there is something to read, and then returns false, or until the time has come, and then
    /// returns true.
    fn wait(&mut self, time: Option<i64>) -> io::Result<bool> {
        let stdin = io::stdin();
        let mut all = vec![PollFd::new(&stdin, PollFlags::IN)];
        all.extend(self.waker.as_deref().map(|waker| PollFd::new(waker, PollFlags::IN)));
        let Some(time) = time else {
            retry(|| poll(&mut all, None))?;
            return Ok(all[0].revents().is_empty() && self.woken()?);
        };
        let timer = match &mut self.timer {
            Some(timer) => timer,
            none => none.insert(timerfd_create(TimerfdClockId::Realtime, TimerfdFlags::CLOEXEC)?),
        };
        // A timer set to 0 would be turned off.
        let time = time.max(1);
        let at = Timespec { tv_sec: time / 1000, tv_nsec: time % 1000 * 1_000_000 };
        let at = Itimerspec { it_interval: Timespec { tv_sec: 0, tv_nsec: 0 }, it_value: at };
        let flags = TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET;
        match timerfd_settime(&*timer, flags, &at) {
            // The clock has been changed since the timer was set.
            Err(rustix::io::Errno::CANCELED) => return Ok(true),
            other => other?,
        };
        all.push(PollFd::new(&*timer, PollFlags::IN));
        retry(|| poll(&mut all, None))?;
        // Messages come before the time. The time isn't lost, because it is found again on the next call.
        Ok(all[0].revents().is_empty() && self.woken()?)
    }

    /// Returns whether another thread has woken the pill, and resets it for the next time.
    fn woken(&self) -> io::Result<bool> {
        if let Some(waker) = &self.waker {
            match retry(|| rustix::io::read(&**waker, &mut [0; 8])) {
                Ok(_) | Err(rustix::io::Errno::AGAIN) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(true)
    }

    /// Creates a waker for a thread that will have something for the pill. When the thread uses it,
    /// [`Bar::next_by`] returns [`Next::Time`].
    pub fn waker(&mut self) -> io::Result<Waker> {
        let waker = match &self.waker {
            Some(waker) => waker.clone(),
            None => Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?),
        };
        self.waker = Some(waker.clone());
        Ok(Waker(waker))
    }

    /// Opens one of the pill's own cards.
    pub fn open(&self, place: Place, part: Part) -> io::Result<()> {
        self.send(&FromPill::Open { place, part })
    }

    /// Reports what is wrong with an entry's settings. The bar shows it under ⚠.
    pub fn wrong(&self, instance: &str, says: Vec<String>) -> io::Result<()> {
        self.send(&FromPill::Wrong { instance: instance.into(), says })
    }

    pub fn close(&self, place: &Place) -> io::Result<()> {
        self.send(&FromPill::Close { place: place.clone(), away: false })
    }

    /// Closes the card because a window is about to take over. The bar lets go of the keyboard too.
    pub fn close_for_window(&self, place: &Place) -> io::Result<()> {
        self.send(&FromPill::Close { place: place.clone(), away: true })
    }

    /// Opens or closes the card, for a command. `open` is the place whose card is open. If there is none, the
    /// card of the entry `first` opens on the screen that the user is on.
    pub fn toggle(&self, open: Option<&Place>, first: Option<&String>) -> io::Result<()> {
        match (open, first) {
            (Some(place), _) => self.close(place),
            (None, Some(instance)) => self.open(Place::of(instance.clone()), Part::Full),
            (None, None) => Ok(()),
        }
    }

    pub fn send(&self, message: &FromPill) -> io::Result<()> {
        let mut to = io::stdout().lock();
        serde_json::to_writer(&mut to, message)?;
        to.write_all(b"\n")?;
        to.flush()
    }

    /// Answers the bar's `hello`. `commands` can be run from outside with `ostrobar <pill> <command>`, and
    /// `receivers` are what the pill takes from other pills and the questions it answers.
    pub fn hello(&self, commands: &[&str], receivers: Vec<Receiver>) -> io::Result<()> {
        self.hello_with(Hello { commands, receivers, ..Hello::default() })
    }

    /// Answers the bar's `hello`, for a pill that also needs the other fields in [`Hello`].
    pub fn hello_with(&self, hello: Hello) -> io::Result<()> {
        let Hello { commands, receivers, manages, location } = hello;
        let commands = commands.iter().map(|c| (*c).to_owned()).collect();
        let needs = if location { vec!["location".to_owned()] } else { Vec::new() };
        self.send(&FromPill::Hello { api: API, commands, receivers, manages, needs })
    }

    /// Answers a command.
    pub fn reply(&self, request: u64, ok: bool, text: impl Into<String>) -> io::Result<()> {
        self.send(&FromPill::Reply { request, ok, text: text.into() })
    }
}

/// Runs a system call again if a signal interrupted it.
fn retry<T>(mut what: impl FnMut() -> rustix::io::Result<T>) -> rustix::io::Result<T> {
    loop {
        match what() {
            Err(rustix::io::Errno::INTR) => {}
            done => return done,
        }
    }
}

/// Reads the pill's texts in the user's language, from its `languages` folder. [`Language::t`] finds a text
/// by its key, and uses English if it isn't translated. The path is relative, since the bar starts each pill
/// in its own folder.
pub fn words(surroundings: &Surroundings) -> Language {
    words_in("languages".as_ref(), &surroundings.language).with_locale(&surroundings.locale)
}

fn words_in(folder: &Path, code: &str) -> Language {
    let file = |code: &str| {
        let path = folder.join(format!("{code}.json"));
        let text = folders::read(&path).ok().flatten()?;
        let file = text::read(&text).ok().and_then(|v| v.as_object().cloned());
        if file.is_none() {
            eprintln!("{}: can't be read", path.display());
        }
        file
    };
    let english = file("en").unwrap_or_default();
    Language::new(code, &file(code).unwrap_or_default(), &english)
}
