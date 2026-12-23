//! Reads the processes from `/proc`: those that use the CPU most, and how much the bar and its pills use
//! together.

use std::{collections::HashMap, fs, time::Instant};

/// How many processes are shown.
const MOST: usize = 5;
/// The kernel reports CPU time in ticks, and there are always a hundred in a second.
const TICKS: f64 = 100.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Used {
    pub name: String,
    /// In percent of one core.
    pub cpu: f64,
    /// In MiB.
    pub memory: f64,
}

#[derive(Debug)]
struct Process {
    id: u32,
    parent: u32,
    name: String,
    /// The CPU time that the process has used since it started, in ticks.
    ticks: u64,
    /// The memory it uses, in memory pages.
    resident: u64,
}

#[derive(Debug, Default)]
pub struct Processes {
    before: Option<(Instant, HashMap<u32, u64>)>,
    /// The processes that use the CPU most. None until the processes have been read twice.
    pub top: Option<Vec<Used>>,
    pub bar: Option<Used>,
}

impl Processes {
    pub fn read(&mut self) {
        let (now, all) = (Instant::now(), all());
        if let Some((then, ticks)) = &self.before {
            let took = now.duration_since(*then).as_secs_f64();
            // A process that is new since the last reading has used all its time in between.
            let cpu = |one: &Process| {
                let had = one.ticks.saturating_sub(ticks.get(&one.id).copied().unwrap_or_default());
                had as f64 / TICKS / took.max(0.01) * 100.0
            };
            let mut by_use: Vec<_> = all.iter().map(|one| (cpu(one), one)).collect();
            by_use.sort_by(|(a, one), (b, other)| b.total_cmp(a).then(other.resident.cmp(&one.resident)));
            let used = |(cpu, one): &(f64, &Process)| Used {
                name: one.name.clone(),
                cpu: *cpu,
                memory: kib(one.id, "status", "VmRSS:") / 1024.0,
            };
            self.top = Some(by_use.iter().take(MOST).map(used).collect());
            // The bar is the parent of this pill, and of the other pills too.
            let bar = std::os::unix::process::parent_id();
            let its = by_use.iter().filter(|(_, one)| one.id == bar || one.parent == bar);
            let sum = its.fold((0.0, 0.0), |(cpu, memory), (more, one)| {
                // `Pss` divides memory that several processes share among them, so that it isn't counted more
                // than once.
                (cpu + more, memory + kib(one.id, "smaps_rollup", "Pss:") / 1024.0)
            });
            self.bar = Some(Used { name: String::new(), cpu: sum.0, memory: sum.1 });
        }
        self.before = Some((now, all.into_iter().map(|one| (one.id, one.ticks)).collect()));
    }
}

fn all() -> Vec<Process> {
    let there = fs::read_dir("/proc").into_iter().flatten().flatten();
    let ids = there.filter_map(|one| one.file_name().to_str()?.parse::<u32>().ok());
    // The process may have ended since the list was read.
    ids.filter_map(|id| process(id, &fs::read_to_string(format!("/proc/{id}/stat")).ok()?)).collect()
}

/// Reads a line such as "12 (a (name)) S 1 …". The name can contain spaces and parentheses.
fn process(id: u32, stat: &str) -> Option<Process> {
    let (start, end) = (stat.find('(')?, stat.rfind(')')?);
    let rest: Vec<_> = stat.get(end + 1..)?.split_whitespace().collect();
    let number = |at: usize| rest.get(at)?.parse::<u64>().ok();
    Some(Process {
        id,
        parent: number(1)? as u32,
        name: stat.get(start + 1..end)?.into(),
        ticks: number(11)? + number(12)?,
        resident: number(21)?,
    })
}

/// Reads a value in KiB from one of the process's files. Returns 0 if it isn't there.
fn kib(id: u32, file: &str, line: &str) -> f64 {
    let text = fs::read_to_string(format!("/proc/{id}/{file}")).unwrap_or_default();
    let said = text.lines().find_map(|one| one.strip_prefix(line)?.split_whitespace().next()?.parse().ok());
    said.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_may_have_anything_in_it() {
        let stat = "12 (a (b) c) S 7 12 12 0 -1 4194560 1 0 0 0 30 12 0 0 20 0 4 0 99 1000 2048 18446744073709551615";
        let one = process(12, stat).map(|one| (one.name, one.parent, one.ticks, one.resident));
        assert_eq!(one, Some(("a (b) c".into(), 7, 42, 2048)));
        assert!(process(12, "12 (gone").is_none());
    }

    #[test]
    fn this_one_is_among_them() {
        let mut processes = Processes::default();
        processes.read();
        assert!(processes.top.is_none());
        processes.read();
        assert_eq!(processes.top.as_ref().map(Vec::len), Some(MOST));
        assert!(processes.bar.is_some_and(|bar| bar.memory > 0.0));
    }
}
