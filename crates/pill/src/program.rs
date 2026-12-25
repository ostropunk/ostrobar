//! The main loop, which is the same for every pill.

use crate::{Bar, NextEvent, Settings, Waker, memory};
use ostrobar_protocol::message::{Surroundings, ToPill};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};

/// What a pill gets when it starts.
#[derive(Debug)]
pub struct Start {
    /// The pill's entries in config.json, with their settings.
    pub instances: BTreeMap<String, Settings>,
    pub surroundings: Surroundings,
    /// The pill's own folder, where it can save things.
    pub state_folder: PathBuf,
    /// Lets the pill's threads wake it. [`Program::update`] is then called.
    pub waker: Waker,
}

impl Start {
    /// Returns what a pill's own tests can start it with: one entry, called like in config.json, with these
    /// settings. Nothing can be saved, because there is no folder for it.
    pub fn for_test(bar: &mut Bar, instance: &str, settings: serde_json::Value) -> io::Result<Self> {
        Ok(Self {
            instances: BTreeMap::from([(instance.into(), serde_json::from_value(settings)?)]),
            surroundings: Surroundings::default(),
            state_folder: "/nonexistent".into(),
            waker: bar.waker()?,
        })
    }
}

/// What each pill has to do itself. [`run`] does the rest.
pub trait Program: Sized {
    /// The bar has said hello. The pill must answer with [`Bar::send_hello`].
    fn start(bar: &Bar, start: Start) -> io::Result<Self>;

    /// A message has come from the bar.
    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()>;

    /// Called after the start, after each message, when the time in `next_wake` has come, and when a thread has
    /// woken the pill. Here the pill collects new results and shows what has changed, with
    /// [`SentViews`](crate::SentViews).
    fn update(&mut self, bar: &Bar) -> io::Result<()>;

    /// When the pill next has something to do by itself, in milliseconds as from [`now`](crate::now).
    fn next_wake(&self) -> Option<i64> {
        None
    }
}

/// Runs a pill until the bar asks it to end. It is all that a pill's `main` needs.
pub fn run<P: Program>() -> ExitCode {
    match run_until_end::<P>(&mut Bar::connect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run_until_end<P: Program>(bar: &mut Bar) -> io::Result<()> {
    let mut pill: Option<P> = None;
    loop {
        let mut is_card_closed = false;
        match bar.next_until(pill.as_ref().and_then(P::next_wake))? {
            NextEvent::Message(message) => match (*message, &mut pill) {
                (ToPill::Hello { instances, surroundings, state_dir, .. }, _) => {
                    let start = Start {
                        instances,
                        surroundings,
                        state_folder: state_dir.into(),
                        waker: bar.waker()?,
                    };
                    pill = Some(P::start(bar, start)?);
                }
                (message, Some(pill)) => {
                    is_card_closed = matches!(message, ToPill::Closed { .. });
                    pill.handle_message(bar, message)?;
                }
                (_, None) => {}
            },
            NextEvent::Wake => {}
            // The pill cleans up after itself when it is dropped.
            NextEvent::End => return Ok(()),
        }
        if let Some(pill) = &mut pill {
            pill.update(bar)?;
        }
        if is_card_closed {
            memory::free_unused_memory();
        }
    }
}
