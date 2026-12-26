//! Measures how loud the microphone is, with PipeWire's program `pw-record`.

use crate::pipewire::OWN_APP_NAME;
use ostrobar_pill::{ChildProgram, Waker, now};
use std::{
    io::{self, Read},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
};

/// How long to wait before the program is started again if it has ended by itself, or can't be started. In milliseconds.
const RESTART_DELAY_MS: i64 = 5_000;

/// The meter on the card. It only listens to the microphone while a card shows it.
#[derive(Debug)]
pub struct MicrophoneMeter {
    program_name: &'static str,
    waker: Waker,
    level: Option<MicrophoneLevel>,
    /// When the program may be started again if it ends. None while no card is open.
    start_at: Option<i64>,
}

impl MicrophoneMeter {
    pub fn new(waker: Waker) -> Self {
        Self { program_name: "pw-record", waker, level: None, start_at: None }
    }

    /// Starts or stops listening.
    pub fn update(&mut self, is_shown: bool) {
        self.level.take_if(|level| !is_shown || level.has_ended());
        if !is_shown {
            self.start_at = None;
        } else if self.level.is_none() && self.start_at.is_none_or(|start_at| start_at <= now()) {
            self.start_at = Some(now() + RESTART_DELAY_MS);
            self.level = MicrophoneLevel::start(self.program_name, self.waker.clone())
                .inspect_err(|e| eprintln!("the microphone's level: {}: {e}", self.program_name))
                .ok();
        }
    }

    /// Returns when the program is to be started again. None if it runs, or isn't needed.
    pub fn next_start_at(&self) -> Option<i64> {
        self.start_at.filter(|_| self.level.is_none())
    }

    /// Returns the level from 0 to 1, as the ear hears it.
    pub fn level(&self) -> f64 {
        self.level.as_ref().map_or(0.0, MicrophoneLevel::current)
    }
}

/// Measures how loud the microphone is, ten times a second, for as long as this exists. The sound itself is
/// never saved.
#[derive(Debug)]
struct MicrophoneLevel {
    peak: Arc<AtomicU32>,
    has_ended: Arc<AtomicBool>,
    program: ChildProgram,
}

const SAMPLE_RATE: usize = 8000;
const LEVELS_PER_SECOND: usize = 10;

impl MicrophoneLevel {
    fn start(program_name: &str, waker: Waker) -> io::Result<Self> {
        let (rate, properties) = (
            SAMPLE_RATE.to_string(),
            format!("{{ application.name={OWN_APP_NAME} node.name={OWN_APP_NAME}-level }}"),
        );
        let program = ChildProgram::default();
        let mut output = program.start(
            program_name,
            &[
                "--raw",
                "--rate",
                &rate,
                "--channels",
                "1",
                "--format",
                "s16",
                "--latency",
                "100ms",
                "-P",
                &properties,
                "-",
            ],
        )?;
        let (peak, has_ended) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (shared_peak, shared_has_ended) = (peak.clone(), has_ended.clone());
        thread::spawn(move || {
            let mut bytes = [0; SAMPLE_RATE / LEVELS_PER_SECOND * 2];
            while output.read_exact(&mut bytes).is_ok() {
                shared_peak.store(loudest_sample(&bytes).into(), Ordering::Relaxed);
                waker.wake();
            }
            shared_has_ended.store(true, Ordering::Relaxed);
            waker.wake();
        });
        Ok(Self { peak, has_ended, program })
    }

    fn has_ended(&self) -> bool {
        self.has_ended.load(Ordering::Relaxed)
    }

    /// Returns the level from 0 to 1, as the ear hears it, in whole hundredths.
    fn current(&self) -> f64 {
        let peak = f64::from(self.peak.load(Ordering::Relaxed)) / f64::from(i16::MAX);
        (peak.cbrt() * 100.0).round().min(100.0) / 100.0
    }
}

impl Drop for MicrophoneLevel {
    fn drop(&mut self) {
        self.program.stop();
    }
}

fn loudest_sample(bytes: &[u8]) -> u16 {
    let samples =
        bytes.as_chunks().0.iter().map(|sample_bytes| i16::from_ne_bytes(*sample_bytes).unsigned_abs());
    samples.max().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::Bar;
    use std::time::Duration;

    #[test]
    fn the_program_is_started_again_if_it_ends() {
        // `true` ends at once, and the other one isn't installed.
        for program_name in ["true", "/nonexistent"] {
            let mut meter = MicrophoneMeter::new(Bar::stand_in().waker().expect("a waker"));
            meter.program_name = program_name;
            for _ in 0..1000 {
                meter.update(true);
                if meter.next_start_at().is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
            assert!(meter.next_start_at().is_some_and(|start_at| start_at > now()), "{program_name}");
            meter.update(false);
            assert_eq!(meter.next_start_at(), None, "nobody sees it");
        }
    }

    #[test]
    fn the_loudest_sample_is_found() {
        assert_eq!(loudest_sample(&[0, 0, 5, 0, 0, 0x80]), 0x8000);
    }
}
