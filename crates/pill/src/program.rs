//! A pill's program: its main loop, the same for every pill.

use crate::{Bar, Next, Settings, Waker, memory};
use ostrobar_protocol::message::{Surroundings, ToPill};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};

/// What a pill has to begin with.
#[derive(Debug)]
pub struct Start {
    /// Each entry in config.json, with its settings.
    pub instances: BTreeMap<String, Settings>,
    pub surroundings: Surroundings,
    /// The pill's own folder, for what it keeps.
    pub folder: PathBuf,
    /// For its threads: [`Program::follow`] is called when one wakes it.
    pub waker: Waker,
}

/// What a pill does, and [`run`] does the rest.
pub trait Program: Sized {
    /// The bar has said hello: the pill answers it ([`Bar::hello`]).
    fn start(bar: &Bar, start: Start) -> io::Result<Self>;

    /// The bar tells something.
    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()>;

    /// After the start and each message, when it's time, and when a thread has woken it: takes what has come, and
    /// shows what's another now ([`Sent`](crate::Sent)).
    fn follow(&mut self, bar: &Bar) -> io::Result<()>;

    /// When it has something to do by itself, in ms as [`now`](crate::now).
    fn wakes(&self) -> Option<i64> {
        None
    }
}

/// Runs a pill until the bar asks it to end: all there is to its `main`.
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
            // (what the pill has to tidy it does when it's dropped)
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
