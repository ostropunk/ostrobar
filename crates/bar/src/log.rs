//! What the bar and its pills say about themselves: on stderr, a line each. Whoever starts a bar at login throws that away, so
//! stderr is the system's journal then: for panics, GTK and the programs the bar starts too.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::{
    fs,
    io::{self, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
};

/// What the journal has it under (`ostrobar-rs log`).
pub const NAME: &str = "ostrobar-rs";
const JOURNAL: &str = "/run/systemd/journal/stdout";

struct Stderr {
    /// The journal reads it: each line begins with its level, as the journal has them.
    journal: bool,
}

impl Log for Stderr {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        if !self.journal {
            return eprintln!("{}: {}", record.level().as_str().to_lowercase(), record.args());
        }
        let level = match record.level() {
            Level::Error => 3,
            Level::Warn => 4,
            Level::Info => 6,
            Level::Debug | Level::Trace => 7,
        };
        record.args().to_string().lines().for_each(|line| eprintln!("<{level}>{line}"));
    }

    fn flush(&self) {}
}

pub fn start() {
    let journal = goes_to_the_journal().unwrap_or(false);
    if log::set_boxed_logger(Box::new(Stderr { journal })).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

fn goes_to_the_journal() -> io::Result<bool> {
    let now = fs::metadata("/proc/self/fd/2")?;
    if now.file_type().is_socket() {
        // (systemd started it, or a bar that was like this and has been replaced)
        return Ok(true);
    }
    if now.rdev() != fs::metadata("/dev/null")?.rdev() {
        return Ok(false);
    }
    let mut journal = UnixStream::connect(JOURNAL)?;
    // its name, no unit, warnings (what has no level: a panic, GTK), levels are read, and nowhere else with it
    write!(journal, "{NAME}\n\n4\n1\n0\n0\n0\n")?;
    rustix::stdio::dup2_stderr(journal)?;
    Ok(true)
}
