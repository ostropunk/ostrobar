//! Writes what the bar and its pills say about themselves to stderr, one line each.
//!
//! A bar that is started at login often has its stderr thrown away. Then stderr is connected to the system's
//! journal instead, which also gets panics and what GTK and the programs that the bar starts write.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::{
    fs,
    io::{self, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
};

/// The name of the bar's lines in the journal. `ostrobar log` finds them by it.
pub const LOG_NAME: &str = "ostrobar";
const JOURNAL_SOCKET: &str = "/run/systemd/journal/stdout";

struct StderrLog {
    /// Whether the journal reads stderr. Then each line begins with its level, in the way the journal
    /// expects.
    is_journal: bool,
}

impl Log for StderrLog {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        if !self.is_journal {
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
    let is_journal = connect_to_journal().unwrap_or(false);
    if log::set_boxed_logger(Box::new(StderrLog { is_journal })).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

fn connect_to_journal() -> io::Result<bool> {
    let stderr = fs::metadata("/proc/self/fd/2")?;
    if stderr.file_type().is_socket() {
        // Either systemd started the bar, or this bar replaced one whose stderr was already connected to the
        // journal.
        return Ok(true);
    }
    if stderr.rdev() != fs::metadata("/dev/null")?.rdev() {
        return Ok(false);
    }
    let mut journal = UnixStream::connect(JOURNAL_SOCKET)?;
    // What the journal wants to know first: the name, no unit, the level "warning" for lines without one,
    // such as those from a panic or GTK, that levels are read, and that the lines go nowhere else.
    write!(journal, "{LOG_NAME}\n\n4\n1\n0\n0\n0\n")?;
    rustix::stdio::dup2_stderr(journal)?;
    Ok(true)
}
