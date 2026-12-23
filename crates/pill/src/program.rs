//! The main loop, which is the same for every pill.

use crate::{Bar, Next, Settings, Waker, memory};
use ostrobar_protocol::message::{Surroundings, ToPill};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};

/// What a pill gets when it starts.
#[derive(Debug)]
pub struct Start {
    /// The pill's entries in config.json, with their settings.
    pub instances: BTreeMap<String, Settings>,
    pub surroundings: Surroundings,
    /// The pill's own folder, where it can save things.
    pub folder: PathBuf,
    /// Lets the pill's threads wake it. [`Program::follow`] is then called.
    pub waker: Waker,
}

/// What each pill has to do itself. [`run`] does the rest.
pub trait Program: Sized {
    /// The bar has said hello. The pill must answer with [`Bar::hello`].
    fn start(bar: &Bar, start: Start) -> io::Result<Self>;

    /// A message has come from the bar.
    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()>;

    /// Called after the start, after each message, when the time in `wakes` has come, and when a thread has
    /// woken the pill. Here the pill collects new results and shows what has changed, with
    /// [`Sent`](crate::Sent).
    fn follow(&mut self, bar: &Bar) -> io::Result<()>;

    /// When the pill next has something to do by itself, in milliseconds as from [`now`](crate::now).
    fn wakes(&self) -> Option<i64> {
        None
    }
}

/// Runs a pill until the bar asks it to end. It is all that a pill's `main` needs.
pub fn run<P: Program>() -> ExitCode {
    match until_the_end::<P>(&mut Bar::connect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn until_the_end<P: Program>(bar: &mut Bar) -> io::Result<()> {
    let mut pill: Option<P> = None;
    loop {
        let mut closed = false;
        match bar.next_by(pill.as_ref().and_then(P::wakes))? {
            Next::Message(message) => match (*message, &mut pill) {
                (ToPill::Hello { instances, surroundings, state_dir, .. }, _) => {
                    let start =
                        Start { instances, surroundings, folder: state_dir.into(), waker: bar.waker()? };
                    pill = Some(P::start(bar, start)?);
                }
                (message, Some(pill)) => {
                    closed = matches!(message, ToPill::Closed { .. });
                    pill.hear(bar, message)?;
                }
                (_, None) => {}
            },
            Next::Time => {}
            // The pill cleans up after itself when it is dropped.
            Next::End => return Ok(()),
        }
        if let Some(pill) = &mut pill {
            pill.follow(bar)?;
        }
        if closed {
            memory::give_back();
        }
    }
}
