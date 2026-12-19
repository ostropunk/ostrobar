//! An NVIDIA GPU, by its own tool, which tells it time after time.

use ostrobar_pill::{Running, Waker};
use std::{
    io::{self, BufRead, BufReader},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gpu {
    pub name: String,
    /// In %.
    pub load: Option<f64>,
    /// In °C.
    pub temperature: Option<f64>,
    /// Used and in all, in MiB.
    pub memory: Option<(f64, f64)>,
}

/// Told as long as this is there.
#[derive(Debug)]
pub struct Nvidia {
    latest: Arc<Mutex<Option<Gpu>>>,
    running: Running,
}

impl Nvidia {
    /// `every`: in seconds.
    pub fn start(every: i64, waker: Waker) -> io::Result<Self> {
        let every = (every * 1000).to_string();
        let wanted = "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total";
        let running = Running::default();
        let says = running.start("nvidia-smi", &[wanted, "--format=csv,noheader,nounits", "-lms", &every])?;
        let latest = Arc::new(Mutex::new(None));
        let its = latest.clone();
        thread::spawn(move || {
            for gpu in BufReader::new(says).lines().map_while(Result::ok).filter_map(|line| read(&line)) {
                *its.lock().unwrap_or_else(PoisonError::into_inner) = Some(gpu);
                waker.wake();
            }
        });
        Ok(Self { latest, running })
    }

    pub fn now(&self) -> Option<Gpu> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        self.running.end();
    }
}

/// "NVIDIA GeForce RTX 3080, 12, 45, 1804, 10240"; what it can't tell is "[N/A]".
fn read(line: &str) -> Option<Gpu> {
    let parts: Vec<_> = line.split(',').map(str::trim).collect();
    let [name, load, temperature, used, total] = parts[..] else { return None };
    let name = name.strip_prefix("NVIDIA ").unwrap_or(name);
    Some(Gpu {
        name: name.strip_prefix("GeForce ").unwrap_or(name).into(),
        load: load.parse().ok(),
        temperature: temperature.parse().ok(),
        memory: used.parse().ok().zip(total.parse().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_says() {
        let gpu = read("NVIDIA GeForce RTX 3080, 12, 45, 1804, 10240");
        let is = Gpu {
            name: "RTX 3080".into(),
            load: Some(12.0),
            temperature: Some(45.0),
            memory: Some((1804.0, 10240.0)),
        };
        assert_eq!(gpu, Some(is));
        assert_eq!(
            read("NVIDIA T4, [N/A], 45, [N/A], 1"),
            Some(Gpu { name: "T4".into(), temperature: Some(45.0), ..Gpu::default() })
        );
        assert_eq!(
            read("NVIDIA-SMI has failed because it couldn't communicate with the NVIDIA driver."),
            None
        );
    }
}
