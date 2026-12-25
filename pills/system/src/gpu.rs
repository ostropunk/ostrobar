//! Reads an NVIDIA GPU through `nvidia-smi`, which reports again and again by itself.

use ostrobar_pill::{ChildProgram, Waker};
use std::{
    io::{self, BufRead, BufReader},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gpu {
    pub name: String,
    /// In percent.
    pub load: Option<f64>,
    /// In °C.
    pub temperature: Option<f64>,
    /// The used and the total memory, in MiB.
    pub memory: Option<(f64, f64)>,
}

/// An `nvidia-smi` that is running. It is stopped when this is dropped.
#[derive(Debug)]
pub struct Nvidia {
    latest_gpu: Arc<Mutex<Option<Gpu>>>,
    program: ChildProgram,
}

impl Nvidia {
    /// Starts `nvidia-smi`. `interval_seconds` is the time between reports.
    pub fn start(interval_seconds: i64, waker: Waker) -> io::Result<Self> {
        let interval_ms = (interval_seconds * 1000).to_string();
        let query = "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total";
        let program = ChildProgram::default();
        let output =
            program.start("nvidia-smi", &[query, "--format=csv,noheader,nounits", "-lms", &interval_ms])?;
        let latest_gpu = Arc::new(Mutex::new(None));
        let shared_gpu = latest_gpu.clone();
        thread::spawn(move || {
            for gpu in
                BufReader::new(output).lines().map_while(Result::ok).filter_map(|line| parse_gpu(&line))
            {
                *shared_gpu.lock().unwrap_or_else(PoisonError::into_inner) = Some(gpu);
                waker.wake();
            }
            // Without a new report, the last one isn't true any more.
            *shared_gpu.lock().unwrap_or_else(PoisonError::into_inner) = None;
            waker.wake();
        });
        Ok(Self { latest_gpu, program })
    }

    pub fn latest_gpu(&self) -> Option<Gpu> {
        self.latest_gpu.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        self.program.stop();
    }
}

/// Reads a line such as "NVIDIA GeForce RTX 3080, 12, 45, 1804, 10240". A value that the GPU can't report is
/// "[N/A]", and becomes None.
fn parse_gpu(line: &str) -> Option<Gpu> {
    let parts: Vec<_> = line.split(',').map(str::trim).collect();
    let [name, load, temperature, used_memory, total_memory] = parts[..] else { return None };
    let name = name.strip_prefix("NVIDIA ").unwrap_or(name);
    Some(Gpu {
        name: name.strip_prefix("GeForce ").unwrap_or(name).into(),
        load: load.parse().ok(),
        temperature: temperature.parse().ok(),
        memory: used_memory.parse().ok().zip(total_memory.parse().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_smi_output_is_read() {
        let gpu = parse_gpu("NVIDIA GeForce RTX 3080, 12, 45, 1804, 10240");
        let expected = Gpu {
            name: "RTX 3080".into(),
            load: Some(12.0),
            temperature: Some(45.0),
            memory: Some((1804.0, 10240.0)),
        };
        assert_eq!(gpu, Some(expected));
        assert_eq!(
            parse_gpu("NVIDIA T4, [N/A], 45, [N/A], 1"),
            Some(Gpu { name: "T4".into(), temperature: Some(45.0), ..Gpu::default() })
        );
        assert_eq!(
            parse_gpu("NVIDIA-SMI has failed because it couldn't communicate with the NVIDIA driver."),
            None
        );
    }
}
