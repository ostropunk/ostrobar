//! Runs programs that change something, as often as a slider moves.

use std::{
    collections::BTreeMap,
    process::{Command, Stdio},
    sync::mpsc::{Sender, channel},
    thread,
};

/// Runs the programs on another thread, one at a time. If several are waiting for the same thing (`K`), only
/// the newest is run, because a moving slider asks for more changes than there is time for.
#[derive(Debug)]
pub struct LatestCommandRunner<K>(Sender<(K, Vec<String>)>);

impl<K: Ord + Send + 'static> LatestCommandRunner<K> {
    pub fn start() -> Self {
        let (sender, receiver) = channel::<(K, Vec<String>)>();
        thread::spawn(move || {
            while let Ok(first) = receiver.recv() {
                let latest: BTreeMap<_, _> = std::iter::once(first).chain(receiver.try_iter()).collect();
                for program in latest.into_values() {
                    run(&program);
                }
            }
        });
        Self(sender)
    }

    /// Runs `program`, which is the name of the program followed by its arguments.
    pub fn run(&self, target: K, program: Vec<String>) {
        let _ = self.0.send((target, program));
    }
}

fn run(program: &[String]) {
    let Some((name, args)) = program.split_first() else { return };
    match Command::new(name).args(args).stdin(Stdio::null()).stdout(Stdio::null()).status() {
        Ok(status) if !status.success() => eprintln!("{name} {}: {status}", args.join(" ")),
        Ok(_) => {}
        Err(e) => eprintln!("{name}: {e}"),
    }
}
