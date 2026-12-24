//! Reads the computer's load from the kernel: from `/proc`, and from the sensors under `/sys`.

use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
};

/// The names of the drivers for the CPU's temperature sensor.
const CPU_SENSORS: [&str; 3] = ["k10temp", "coretemp", "zenpower"];
const DISK_SENSOR: &str = "nvme";

/// Sizes in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Memory {
    pub total: f64,
    pub used: f64,
    pub swap_total: f64,
    pub swap_used: f64,
}

impl Memory {
    pub fn used_percent(&self) -> f64 {
        if self.total > 0.0 { self.used / self.total * 100.0 } else { 0.0 }
    }
}

#[derive(Debug, Default)]
pub struct Computer {
    /// The root of the file system. It is "/", except in tests.
    root: PathBuf,
    cpu_sensor: Option<PathBuf>,
    disk_sensors: Vec<PathBuf>,
    /// The file with the load of a GPU that isn't from NVIDIA.
    gpu_load_file: Option<PathBuf>,
    /// The counters from the last reading: the busy time and the total time, for the whole CPU and then for
    /// each core.
    cpu_times: Vec<(f64, f64)>,
    /// In percent, for the whole CPU and for each core.
    pub cpu_percent: f64,
    pub core_percents: Vec<f64>,
    pub memory: Memory,
    /// In °C, like the temperatures of the disks.
    pub cpu_temperature: Option<f64>,
    pub disk_temperatures: Vec<Option<f64>>,
    /// The last readings in percent, with the newest last. The graphs show them.
    pub cpu_history: VecDeque<f64>,
    pub memory_history: VecDeque<f64>,
}

impl Computer {
    pub fn new(root: &Path) -> Self {
        let mut computer = Self { root: root.into(), ..Self::default() };
        for folder in numbered_entries(&root.join("sys/class/hwmon"), "hwmon") {
            let name = fs::read_to_string(folder.join("name")).unwrap_or_default();
            let sensor = folder.join("temp1_input");
            match name.trim() {
                DISK_SENSOR => computer.disk_sensors.push(sensor),
                name if CPU_SENSORS.contains(&name) => computer.cpu_sensor = Some(sensor),
                _ => {}
            }
        }
        let cards = numbered_entries(&root.join("sys/class/drm"), "card");
        computer.gpu_load_file =
            cards.iter().map(|card| card.join("device/gpu_busy_percent")).find(|file| file.exists());
        computer
    }

    /// Reads the CPU and the memory. `max_readings` is how many readings the graphs show.
    pub fn read(&mut self, max_readings: usize) {
        let cpu_times = parse_cpu_times(&self.read_file("proc/stat"));
        if cpu_times.len() == self.cpu_times.len() {
            let mut busy_percents = self.cpu_times.iter().zip(&cpu_times).map(|(before, now)| {
                let total = now.1 - before.1;
                if total > 0.0 { ((now.0 - before.0) / total * 100.0).clamp(0.0, 100.0) } else { 0.0 }
            });
            self.cpu_percent = busy_percents.next().unwrap_or_default();
            self.core_percents = busy_percents.collect();
            add_reading(&mut self.cpu_history, self.cpu_percent, max_readings);
        }
        self.cpu_times = cpu_times;
        self.memory = parse_memory(&self.read_file("proc/meminfo"));
        add_reading(&mut self.memory_history, self.memory.used_percent(), max_readings);
        self.cpu_temperature = self.cpu_sensor.as_deref().and_then(read_degrees);
    }

    pub fn read_disk_temperatures(&mut self) {
        self.disk_temperatures = self.disk_sensors.iter().map(|sensor| read_degrees(sensor)).collect();
    }

    /// Returns the GPU's load in percent, if the kernel reports it.
    pub fn gpu_load(&self) -> Option<f64> {
        read_number(self.gpu_load_file.as_ref()?)
    }

    fn read_file(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap_or_default()
    }
}

/// Returns the entries "hwmon0", "hwmon1" and so on, sorted by number. A name such as "card0-DP-1" is left
/// out.
fn numbered_entries(folder: &Path, prefix: &str) -> Vec<PathBuf> {
    let entry_number = |path: &Path| path.file_name()?.to_str()?.strip_prefix(prefix)?.parse::<u32>().ok();
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut numbered_paths: Vec<_> =
        entries.filter_map(|entry| Some((entry_number(&entry.path())?, entry.path()))).collect();
    numbered_paths.sort();
    numbered_paths.into_iter().map(|(_, path)| path).collect()
}

fn add_reading(readings: &mut VecDeque<f64>, percent: f64, max_readings: usize) {
    readings.push_back(percent);
    readings.drain(..readings.len().saturating_sub(max_readings));
}

fn read_number(file: &Path) -> Option<f64> {
    fs::read_to_string(file).ok()?.trim().parse().ok()
}

fn read_degrees(file: &Path) -> Option<f64> {
    read_number(file).map(|thousandths| thousandths / 1000.0)
}

/// Reads the lines "cpu", "cpu0" and so on in `/proc/stat`. Returns the busy time and the total time for
/// each.
fn parse_cpu_times(stat: &str) -> Vec<(f64, f64)> {
    let lines = stat.lines().take_while(|line| line.starts_with("cpu"));
    let line_times = |line: &str| {
        // The columns are user, nice, system, idle, iowait, irq, softirq and steal. The time of virtual
        // machines comes after them, but it is already included in user and nice.
        let times: Vec<f64> =
            line.split_whitespace().skip(1).take(8).filter_map(|n| n.parse().ok()).collect();
        let total: f64 = times.iter().sum();
        let idle: f64 = times.iter().skip(3).take(2).sum();
        (total - idle, total)
    };
    lines.map(line_times).collect()
}

fn parse_memory(meminfo: &str) -> Memory {
    let read_bytes = |name: &str| {
        let line = meminfo.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':'));
        let kib = line.and_then(|line| line.split_whitespace().next()?.parse::<f64>().ok());
        kib.unwrap_or_default() * 1024.0
    };
    let (total, swap_total) = (read_bytes("MemTotal"), read_bytes("SwapTotal"));
    // MemAvailable includes the memory that is free once the caches are given up.
    Memory {
        total,
        used: total - read_bytes("MemAvailable"),
        swap_total,
        swap_used: swap_total - read_bytes("SwapFree"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_is_read() {
        let root = std::env::temp_dir().join(format!("ostrobar-system-{}", std::process::id()));
        let write_file = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        for (number, name, degrees) in
            [(10, "nvme", "41850"), (2, "nvme", "38850"), (3, "k10temp", "54500"), (0, "asus", "1000")]
        {
            write_file(&format!("sys/class/hwmon/hwmon{number}/name"), &format!("{name}\n"));
            write_file(&format!("sys/class/hwmon/hwmon{number}/temp1_input"), &format!("{degrees}\n"));
        }
        write_file("sys/class/drm/card1/device/gpu_busy_percent", "37\n");
        write_file("sys/class/drm/card1-DP-1/status", "connected\n");
        write_file(
            "proc/meminfo",
            "MemTotal: 1000 kB\nMemAvailable: 250 kB\nSwapTotal: 100 kB\nSwapFree: 90 kB\n",
        );
        write_file("proc/stat", "cpu 10 0 10 70 10 0 0 0 5 0\ncpu0 10 0 10 70 10 0 0 0 5 0\nintr 5\n");
        let mut computer = Computer::new(&root);
        computer.read(3);
        assert!(computer.cpu_history.is_empty(), "there's nothing to compare with yet");
        write_file("proc/stat", "cpu 40 0 30 110 20 0 0 0 5 0\ncpu0 20 0 10 70 10 0 0 0 5 0\nintr 5\n");
        computer.read(3);
        computer.read_disk_temperatures();
        assert_eq!((computer.cpu_percent, computer.core_percents.as_slice()), (50.0, [100.0].as_slice()));
        assert_eq!((computer.memory.used_percent(), computer.memory.swap_used), (75.0, 10240.0));
        assert_eq!(computer.cpu_temperature, Some(54.5));
        assert_eq!(computer.disk_temperatures, [Some(38.85), Some(41.85)], "in the order of their numbers");
        assert_eq!(computer.gpu_load(), Some(37.0));
        (0..5).for_each(|_| computer.read(3));
        assert_eq!((computer.cpu_history.len(), computer.memory_history.len()), (3, 3));
        fs::remove_dir_all(root).unwrap();
    }
}
