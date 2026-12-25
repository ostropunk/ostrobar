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
const MAX_BAR_VALUE: u32 = 100;

/// How `cava` should run: the number of bars, and how many times a second they
/// change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CavaConfig {
    pub bars: usize,
    pub framerate: i64,
}

#[derive(Debug, Default)]
struct SharedBars {
    heights: Vec<f32>,
    has_ended: bool,
}

/// A `cava` that is running. It is stopped when this is dropped.
#[derive(Debug)]
pub struct RunningCava {
    shared_bars: Arc<Mutex<SharedBars>>,
    program: ChildProgram,
}

impl RunningCava {
    /// Starts `cava`. Its config is written to `file`.
    pub fn start(config: CavaConfig, file: &Path, waker: Waker) -> io::Result<Self> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, config_file_text(config))?;
        let program = ChildProgram::default();
        let output = program.start("cava", &["-p", &file.to_string_lossy()])?;
        let shared_bars = Arc::new(Mutex::new(SharedBars::default()));
        let bars_clone = shared_bars.clone();
        thread::spawn(move || {
            let change_bars = |change: &dyn Fn(&mut SharedBars)| {
                change(&mut bars_clone.lock().unwrap_or_else(PoisonError::into_inner))
            };
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let heights = parse_heights(&line, config.bars);
                change_bars(&|bars| bars.heights.clone_from(&heights));
                waker.wake();
            }
            change_bars(&|bars| bars.has_ended = true);
            waker.wake();
        });
        Ok(Self { shared_bars, program })
    }

    /// Returns the height of each bar, from 0 to 1. Returns None if `cava` has ended by itself.
    pub fn latest_heights(&self) -> Option<Vec<f32>> {
        let bars = self.shared_bars.lock().unwrap_or_else(PoisonError::into_inner);
        (!bars.has_ended).then(|| bars.heights.clone())
    }
}

impl Drop for RunningCava {
    fn drop(&mut self) {
        self.program.stop();
    }
}

fn config_file_text(CavaConfig { bars, framerate }: CavaConfig) -> String {
    format!(
        "[general]\nbars = {bars}\nframerate = {framerate}\nautosens = 1\n\
         [input]\nmethod = pipewire\nsource = auto\n\
         [output]\nmethod = raw\nraw_target = /dev/stdout\ndata_format = ascii\nascii_max_range = {MAX_BAR_VALUE}\n\
         bar_delimiter = 59\nframe_delimiter = 10\nchannels = mono\n\
         [smoothing]\nnoise_reduction = 77\n"
    )
}

/// Reads a line such as "12;0;100;". The result always has as many values as there are bars.
fn parse_heights(line: &str, bars: usize) -> Vec<f32> {
    let parse_height =
        |text: &str| text.trim().parse::<u32>().unwrap_or(0).min(MAX_BAR_VALUE) as f32 / MAX_BAR_VALUE as f32;
    line.split(';').map(parse_height).chain(std::iter::repeat(0.0)).take(bars).collect()
}

#[cfg(test)]
mod tests {
    use super::parse_heights;

    #[test]
    fn always_as_many_as_asked_for() {
        assert_eq!(parse_heights("12;0;100;", 3), [0.12, 0.0, 1.0]);
        assert_eq!(parse_heights("50;nonsense;900", 4), [0.5, 0.0, 1.0, 0.0]);
        assert_eq!(parse_heights("", 2), [0.0, 0.0]);
    }
}
