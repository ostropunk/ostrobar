//! For pills in Rust: the connection to the bar, and the pill's words.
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
//!         Ok(()) // settings that changed, a button that's pressed …
//!     }
//!     fn follow(&mut self, bar: &Bar) -> io::Result<()> {
//!         Ok(()) // a tab for each of start.instances, by a `Sent`
//!     }
//! }
//!
//! fn main() -> ExitCode {
//!     run::<Pill>()
//! }
//! ```
//!
//! `pills/example` is a whole one.

mod changer;
pub mod event;
pub mod file;
pub mod gpx;
mod launch;
mod memory;
pub mod notice;
pub mod parts;
pub mod places;
mod program;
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
pub use launch::{TerminalWindow, launch, launch_in_terminal, launch_with};
/// The compositor's screens, workspaces and windows ([`compositor::Watch`] follows them).
pub use ostrobar_compositor as compositor;
pub use ostrobar_core::programs::{is_installed, succeeds};
pub use ostrobar_core::sun::Sun;
pub use ostrobar_core::{keep, keyring};
pub use ostrobar_protocol::geo::Geo;
pub use program::{Program, Start, run};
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

/// A language's words ([`words`]), and what's put into them.
pub use ostrobar_core::{language::Language as Words, problem::Say};

/// The bar, over this program's own input and output. So nothing else may be printed: say it on
/// stderr, and it's in the bar's log.
#[derive(Debug, Default)]
pub struct Bar {
    /// What has come and isn't read yet.
    come: Vec<u8>,
    timer: Option<OwnedFd>,
    waker: Option<Arc<OwnedFd>>,
}

/// What a pill says of itself ([`Bar::hello_with`]).
#[derive(Debug, Default)]
pub struct Hello<'a> {
    /// From outside: `ostrobar <pill> <command>`.
    pub commands: &'a [&'a str],
    /// What it takes from other pills and answers them.
    pub receivers: Vec<Receiver>,
    /// It manages the bar: it may [`FromPill::Manage`], and hears [`ToPill::Changed`].
    pub manages: bool,
    /// It has to know where the bar is: it's told with [`ToPill::Location`].
    pub location: bool,
}

/// Wakes the pill from another thread ([`Bar::waker`]).
#[derive(Debug, Clone)]
pub struct Waker(Arc<OwnedFd>);

impl Waker {
    pub fn wake(&self) {
        if let Err(e) = retry(|| rustix::io::write(&*self.0, &1_u64.to_ne_bytes())) {
            eprintln!("the pill can't be woken: {e}");
        }
    }
}

/// What [`Bar::next_by`] waited for.
#[derive(Debug)]
pub enum Next {
    Message(Box<ToPill>),
    /// It's time, or the computer's clock was set, or it has been asleep, or a [`Waker`] woke it: look around.
    Time,
    /// The bar has closed, or asks the pill to end.
    End,
}

/// For a pill that has a password in its memory, before it has one: other programs of the user's can't read what's in it,
/// and it's in no crash report. (Root still can, and it may be written to swap.) The desktop's portals refuse such a
/// program: what asks them is started on its own, as `ostrobar_bus::files::choose_apart`.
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

    /// The next message; none when the bar has closed, or asks the pill to end. A ping is answered here.
    /// (Not an iterator: it can fail.)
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

    /// The next message, or that it's `time` (in ms, as [`now`]): for a pill with something to do by itself.
    /// The time is the clock's, so one that passed while the computer slept comes as it wakes.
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

    /// Until something has come (false) or it's time (true).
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
        // (0 would turn it off)
        let time = time.max(1);
        let at = Timespec { tv_sec: time / 1000, tv_nsec: time % 1000 * 1_000_000 };
        let at = Itimerspec { it_interval: Timespec { tv_sec: 0, tv_nsec: 0 }, it_value: at };
        let flags = TimerfdTimerFlags::ABSTIME | TimerfdTimerFlags::CANCEL_ON_SET;
        match timerfd_settime(&*timer, flags, &at) {
            // (the clock was set since last time)
            Err(rustix::io::Errno::CANCELED) => return Ok(true),
            other => other?,
        };
        all.push(PollFd::new(&*timer, PollFlags::IN));
        retry(|| poll(&mut all, None))?;
        // (what has come goes first: the time is still there afterwards)
        Ok(all[0].revents().is_empty() && self.woken()?)
    }

    /// True, and ready to be woken again.
    fn woken(&self) -> io::Result<bool> {
        if let Some(waker) = &self.waker {
            match retry(|| rustix::io::read(&**waker, &mut [0; 8])) {
                Ok(_) | Err(rustix::io::Errno::AGAIN) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(true)
    }

    /// For a thread that has something for the pill: [`Bar::next_by`] gives [`Next::Time`] when it wakes it.
    pub fn waker(&mut self) -> io::Result<Waker> {
        let waker = match &self.waker {
            Some(waker) => waker.clone(),
            None => Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?),
        };
        self.waker = Some(waker.clone());
        Ok(Waker(waker))
    }

    /// Opens a card of the pill's own.
    pub fn open(&self, place: Place, part: Part) -> io::Result<()> {
        self.send(&FromPill::Open { place, part })
    }

    /// What's wrong with an entry's settings: it's said on the bar's ⚠.
    pub fn wrong(&self, instance: &str, says: Vec<String>) -> io::Result<()> {
        self.send(&FromPill::Wrong { instance: instance.into(), says })
    }

    pub fn close(&self, place: &Place) -> io::Result<()> {
        self.send(&FromPill::Close { place: place.clone(), away: false })
    }

    /// For a window that comes or is gone to: the keyboard isn't left on the bar.
    pub fn close_for_window(&self, place: &Place) -> io::Result<()> {
        self.send(&FromPill::Close { place: place.clone(), away: true })
    }

    /// For a command: the card that's open goes, or with none the first entry's comes, on the screen the user is on.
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

    /// The answer to the bar's own hello: the pill's commands from outside (`ostrobar <pill> <command>`), and
    /// what it takes from other pills and answers them.
    pub fn hello(&self, commands: &[&str], receivers: Vec<Receiver>) -> io::Result<()> {
        self.hello_with(Hello { commands, receivers, ..Hello::default() })
    }

    /// The same, with more to say.
    pub fn hello_with(&self, hello: Hello) -> io::Result<()> {
        let Hello { commands, receivers, manages, location } = hello;
        let commands = commands.iter().map(|c| (*c).to_owned()).collect();
        let needs = if location { vec!["location".to_owned()] } else { Vec::new() };
        self.send(&FromPill::Hello { api: API, commands, receivers, manages, needs })
    }

    /// The answer to a command.
    pub fn reply(&self, request: u64, ok: bool, text: impl Into<String>) -> io::Result<()> {
        self.send(&FromPill::Reply { request, ok, text: text.into() })
    }
}

/// Again when a signal came in between.
fn retry<T>(mut what: impl FnMut() -> rustix::io::Result<T>) -> rustix::io::Result<T> {
    loop {
        match what() {
            Err(rustix::io::Errno::INTR) => {}
            done => return done,
        }
    }
}

/// The pill's words in a language, from its `languages/`: [`Language::t`] by key, English for what's missing.
/// (The bar starts a pill in its own folder.)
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
