//! Gets the sound as numbers from `cava`, which can print the bars instead of drawing them.

use ostrobar_pill::{ChildProgram, Waker};
use std::{
    fs,
    io::{self, BufRead, BufReader},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

/// The value of a bar at its highest, as `cava` prints it.
const FULL: u32 = 100;

/// How `cava` should run: the number of bars, and how many times a second they
/// change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manner {
    pub bars: usize,
    pub framerate: i64,
}

#[derive(Debug, Default)]
struct Heard {
    values: Vec<f32>,
    ended: bool,
}

/// A `cava` that is running. It is stopped when this is dropped.
#[derive(Debug)]
pub struct Sound {
    heard: Arc<Mutex<Heard>>,
    running: ChildProgram,
}

impl Sound {
    /// Starts `cava`. Its config is written to `file`.
    pub fn start(manner: Manner, file: &Path, waker: Waker) -> io::Result<Self> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, config(manner))?;
        let running = ChildProgram::default();
        let says = running.start("cava", &["-p", &file.to_string_lossy()])?;
        let heard = Arc::new(Mutex::new(Heard::default()));
        let its = heard.clone();
        thread::spawn(move || {
            let set =
                |what: &dyn Fn(&mut Heard)| what(&mut its.lock().unwrap_or_else(PoisonError::into_inner));
            for line in BufReader::new(says).lines().map_while(Result::ok) {
                let values = read(&line, manner.bars);
                set(&|heard| heard.values.clone_from(&values));
                waker.wake();
            }
            set(&|heard| heard.ended = true);
            waker.wake();
        });
        Ok(Self { heard, running })
    }

    /// Returns the height of each bar, from 0 to 1. Returns None if `cava` has ended by itself.
    pub fn now(&self) -> Option<Vec<f32>> {
        let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        (!heard.ended).then(|| heard.values.clone())
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.running.stop();
    }
}

fn config(Manner { bars, framerate }: Manner) -> String {
    format!(
        "[general]\nbars = {bars}\nframerate = {framerate}\nautosens = 1\n\
         [input]\nmethod = pipewire\nsource = auto\n\
         [output]\nmethod = raw\nraw_target = /dev/stdout\ndata_format = ascii\nascii_max_range = {FULL}\n\
         bar_delimiter = 59\nframe_delimiter = 10\nchannels = mono\n\
         [smoothing]\nnoise_reduction = 77\n"
    )
}

/// Reads a line such as "12;0;100;". The result always has as many values as there are bars.
fn read(line: &str, bars: usize) -> Vec<f32> {
    let value = |text: &str| text.trim().parse::<u32>().unwrap_or(0).min(FULL) as f32 / FULL as f32;
    line.split(';').map(value).chain(std::iter::repeat(0.0)).take(bars).collect()
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn always_as_many_as_asked_for() {
        assert_eq!(read("12;0;100;", 3), [0.12, 0.0, 1.0]);
        assert_eq!(read("50;nonsense;900", 4), [0.5, 0.0, 1.0, 0.0]);
        assert_eq!(read("", 2), [0.0, 0.0]);
    }
}
