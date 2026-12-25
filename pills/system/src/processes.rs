//! Reads the processes from `/proc`: those that use the CPU most, and how much the bar and its pills use
//! together.

use std::{collections::HashMap, fs, time::Instant};

/// How many processes are shown.
const MAX_PROCESSES: usize = 5;
/// The kernel reports CPU time in ticks, and there are always a hundred in a second.
const TICKS_PER_SECOND: f64 = 100.0;

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessUse {
    pub name: String,
    /// In percent of one core.
    pub cpu: f64,
    /// In MiB.
    pub memory: f64,
}

#[derive(Debug)]
struct Process {
    process_id: u32,
    parent_id: u32,
    name: String,
    /// The CPU time that the process has used since it started, in ticks.
    ticks: u64,
    /// The memory it uses, in memory pages.
    resident_pages: u64,
}

#[derive(Debug, Default)]
pub struct Processes {
    last_reading: Option<(Instant, HashMap<u32, u64>)>,
    /// The processes that use the CPU most. None until the processes have been read twice.
    pub busiest: Option<Vec<ProcessUse>>,
    pub bar_use: Option<ProcessUse>,
}

impl Processes {
    pub fn read(&mut self) {
        let (now, processes) = (Instant::now(), read_processes());
        if let Some((last_time, last_ticks)) = &self.last_reading {
            let elapsed_seconds = now.duration_since(*last_time).as_secs_f64();
            // A process that is new since the last reading has used all its time in between.
            let cpu_percent = |process: &Process| {
                let used_ticks = process
                    .ticks
                    .saturating_sub(last_ticks.get(&process.process_id).copied().unwrap_or_default());
                used_ticks as f64 / TICKS_PER_SECOND / elapsed_seconds.max(0.01) * 100.0
            };
            let mut sorted: Vec<_> =
                processes.iter().map(|process| (cpu_percent(process), process)).collect();
            sorted.sort_by(|(a, process), (b, other)| {
                b.total_cmp(a).then(other.resident_pages.cmp(&process.resident_pages))
            });
            let process_use = |(cpu, process): &(f64, &Process)| ProcessUse {
                name: process.name.clone(),
                cpu: *cpu,
                memory: read_kib(process.process_id, "status", "VmRSS:") / 1024.0,
            };
            self.busiest = Some(sorted.iter().take(MAX_PROCESSES).map(process_use).collect());
            // The bar is the parent of this pill, and of the other pills too.
            let bar_id = std::os::unix::process::parent_id();
            let bar_processes = sorted
                .iter()
                .filter(|(_, process)| process.process_id == bar_id || process.parent_id == bar_id);
            let bar_totals = bar_processes.fold((0.0, 0.0), |(cpu, memory), (process_cpu, process)| {
                // `Pss` divides memory that several processes share among them, so that it isn't counted more
                // than once.
                (cpu + process_cpu, memory + read_kib(process.process_id, "smaps_rollup", "Pss:") / 1024.0)
            });
            self.bar_use = Some(ProcessUse { name: String::new(), cpu: bar_totals.0, memory: bar_totals.1 });
        }
        self.last_reading =
            Some((now, processes.into_iter().map(|process| (process.process_id, process.ticks)).collect()));
    }
}

fn read_processes() -> Vec<Process> {
    let entries = fs::read_dir("/proc").into_iter().flatten().flatten();
    let ids = entries.filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok());
    // The process may have ended since the list was read.
    ids.filter_map(|id| parse_process(id, &fs::read_to_string(format!("/proc/{id}/stat")).ok()?)).collect()
}

/// Reads a line such as "12 (a (name)) S 1 …". The name can contain spaces and parentheses.
fn parse_process(id: u32, stat: &str) -> Option<Process> {
    let (start, end) = (stat.find('(')?, stat.rfind(')')?);
    let fields: Vec<_> = stat.get(end + 1..)?.split_whitespace().collect();
    let number = |index: usize| fields.get(index)?.parse::<u64>().ok();
    Some(Process {
        process_id: id,
        parent_id: number(1)? as u32,
        name: stat.get(start + 1..end)?.into(),
        ticks: number(11)? + number(12)?,
        resident_pages: number(21)?,
    })
}

/// Reads a value in KiB from one of the process's files. Returns 0 if it isn't there.
fn read_kib(id: u32, file: &str, label: &str) -> f64 {
    let text = fs::read_to_string(format!("/proc/{id}/{file}")).unwrap_or_default();
    let value =
        text.lines().find_map(|line| line.strip_prefix(label)?.split_whitespace().next()?.parse().ok());
    value.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_may_have_anything_in_it() {
        let stat = "12 (a (b) c) S 7 12 12 0 -1 4194560 1 0 0 0 30 12 0 0 20 0 4 0 99 1000 2048 18446744073709551615";
        let process = parse_process(12, stat)
            .map(|process| (process.name, process.parent_id, process.ticks, process.resident_pages));
        assert_eq!(process, Some(("a (b) c".into(), 7, 42, 2048)));
        assert!(parse_process(12, "12 (gone").is_none());
    }

    #[test]
    fn the_second_reading_has_the_busiest_and_the_bars_own_use() {
        let mut processes = Processes::default();
        processes.read();
        assert!(processes.busiest.is_none());
        processes.read();
        assert_eq!(processes.busiest.as_ref().map(Vec::len), Some(MAX_PROCESSES));
        assert!(processes.bar_use.is_some_and(|bar| bar.memory > 0.0));
    }
}
