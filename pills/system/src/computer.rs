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
    pub fn percent(&self) -> f64 {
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
    gpu_load: Option<PathBuf>,
    /// The counters from the last reading: the busy time and the total time, for the whole CPU and then for
    /// each core.
    counted: Vec<(f64, f64)>,
    /// In percent, for the whole CPU and for each core.
    pub cpu: f64,
    pub cores: Vec<f64>,
    pub memory: Memory,
    /// In °C, like the temperatures of the disks.
    pub cpu_temperature: Option<f64>,
    pub disks: Vec<Option<f64>>,
    /// The last readings in percent, with the newest last. The graphs show them.
    pub cpu_before: VecDeque<f64>,
    pub memory_before: VecDeque<f64>,
}

impl Computer {
    pub fn new(root: &Path) -> Self {
        let mut new = Self { root: root.into(), ..Self::default() };
        for at in numbered(&root.join("sys/class/hwmon"), "hwmon") {
            let name = fs::read_to_string(at.join("name")).unwrap_or_default();
            let sensor = at.join("temp1_input");
            match name.trim() {
                DISK_SENSOR => new.disk_sensors.push(sensor),
                name if CPU_SENSORS.contains(&name) => new.cpu_sensor = Some(sensor),
                _ => {}
            }
        }
        let cards = numbered(&root.join("sys/class/drm"), "card");
        new.gpu_load = cards.iter().map(|at| at.join("device/gpu_busy_percent")).find(|at| at.exists());
        new
    }

    /// Reads the CPU and the memory. `keeps` is how many readings the graphs show.
    pub fn read(&mut self, keeps: usize) {
        let counted = counts(&self.text("proc/stat"));
        if counted.len() == self.counted.len() {
            let mut busy = self.counted.iter().zip(&counted).map(|(before, now)| {
                let all = now.1 - before.1;
                if all > 0.0 { ((now.0 - before.0) / all * 100.0).clamp(0.0, 100.0) } else { 0.0 }
            });
            self.cpu = busy.next().unwrap_or_default();
            self.cores = busy.collect();
            add(&mut self.cpu_before, self.cpu, keeps);
        }
        self.counted = counted;
        self.memory = memory(&self.text("proc/meminfo"));
        add(&mut self.memory_before, self.memory.percent(), keeps);
        self.cpu_temperature = self.cpu_sensor.as_deref().and_then(degrees);
    }

    pub fn read_disks(&mut self) {
        self.disks = self.disk_sensors.iter().map(|at| degrees(at)).collect();
    }

    /// Returns the GPU's load in percent, if the kernel reports it.
    pub fn gpu_load(&self) -> Option<f64> {
        number(self.gpu_load.as_ref()?)
    }

    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap_or_default()
    }
}

/// Returns the entries "hwmon0", "hwmon1" and so on, sorted by number. A name such as "card0-DP-1" is left
/// out.
fn numbered(folder: &Path, name: &str) -> Vec<PathBuf> {
    let number = |path: &Path| path.file_name()?.to_str()?.strip_prefix(name)?.parse::<u32>().ok();
    let there = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<_> = there.filter_map(|one| Some((number(&one.path())?, one.path()))).collect();
    all.sort();
    all.into_iter().map(|(_, path)| path).collect()
}

fn add(to: &mut VecDeque<f64>, one: f64, keeps: usize) {
    to.push_back(one);
    to.drain(..to.len().saturating_sub(keeps));
}

fn number(file: &Path) -> Option<f64> {
    fs::read_to_string(file).ok()?.trim().parse().ok()
}

fn degrees(file: &Path) -> Option<f64> {
    number(file).map(|thousandths| thousandths / 1000.0)
}

/// Reads the lines "cpu", "cpu0" and so on in `/proc/stat`. Returns the busy time and the total time for
/// each.
fn counts(stat: &str) -> Vec<(f64, f64)> {
    let lines = stat.lines().take_while(|line| line.starts_with("cpu"));
    let count = |line: &str| {
        // The columns are user, nice, system, idle, iowait, irq, softirq and steal. The time of virtual
        // machines comes after them, but it is already included in user and nice.
        let times: Vec<f64> =
            line.split_whitespace().skip(1).take(8).filter_map(|n| n.parse().ok()).collect();
        let all: f64 = times.iter().sum();
        let idle: f64 = times.iter().skip(3).take(2).sum();
        (all - idle, all)
    };
    lines.map(count).collect()
}

fn memory(meminfo: &str) -> Memory {
    let of = |name: &str| {
        let line = meminfo.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':'));
        let kib = line.and_then(|line| line.split_whitespace().next()?.parse::<f64>().ok());
        kib.unwrap_or_default() * 1024.0
    };
    let (total, swap_total) = (of("MemTotal"), of("SwapTotal"));
    // MemAvailable includes the memory that is free once the caches are given up.
    Memory { total, used: total - of("MemAvailable"), swap_total, swap_used: swap_total - of("SwapFree") }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_is_read() {
        let root = std::env::temp_dir().join(format!("ostrobar-system-{}", std::process::id()));
        let put = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        for (at, name, degrees) in
            [(10, "nvme", "41850"), (2, "nvme", "38850"), (3, "k10temp", "54500"), (0, "asus", "1000")]
        {
            put(&format!("sys/class/hwmon/hwmon{at}/name"), &format!("{name}\n"));
            put(&format!("sys/class/hwmon/hwmon{at}/temp1_input"), &format!("{degrees}\n"));
        }
        put("sys/class/drm/card1/device/gpu_busy_percent", "37\n");
        put("sys/class/drm/card1-DP-1/status", "connected\n");
        put("proc/meminfo", "MemTotal: 1000 kB\nMemAvailable: 250 kB\nSwapTotal: 100 kB\nSwapFree: 90 kB\n");
        put("proc/stat", "cpu 10 0 10 70 10 0 0 0 5 0\ncpu0 10 0 10 70 10 0 0 0 5 0\nintr 5\n");
        let mut computer = Computer::new(&root);
        computer.read(3);
        assert!(computer.cpu_before.is_empty(), "there's nothing to compare with yet");
        put("proc/stat", "cpu 40 0 30 110 20 0 0 0 5 0\ncpu0 20 0 10 70 10 0 0 0 5 0\nintr 5\n");
        computer.read(3);
        computer.read_disks();
        assert_eq!((computer.cpu, computer.cores.as_slice()), (50.0, [100.0].as_slice()));
        assert_eq!((computer.memory.percent(), computer.memory.swap_used), (75.0, 10240.0));
        assert_eq!(computer.cpu_temperature, Some(54.5));
        assert_eq!(computer.disks, [Some(38.85), Some(41.85)], "in the order of their numbers");
        assert_eq!(computer.gpu_load(), Some(37.0));
        (0..5).for_each(|_| computer.read(3));
        assert_eq!((computer.cpu_before.len(), computer.memory_before.len()), (3, 3));
        fs::remove_dir_all(root).unwrap();
    }
}
