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
pub struct Changer<K>(Sender<(K, Vec<String>)>);

impl<K: Ord + Send + 'static> Changer<K> {
    pub fn start() -> Self {
        let (ask, asked) = channel::<(K, Vec<String>)>();
        thread::spawn(move || {
            while let Ok(first) = asked.recv() {
                let all: BTreeMap<_, _> = std::iter::once(first).chain(asked.try_iter()).collect();
                for program in all.into_values() {
                    run(&program);
                }
            }
        });
        Self(ask)
    }

    /// Runs `program`, which is the name of the program followed by its arguments.
    pub fn run(&self, what: K, program: Vec<String>) {
        let _ = self.0.send((what, program));
    }
}

fn run(program: &[String]) {
    let Some((name, args)) = program.split_first() else { return };
    match Command::new(name).args(args).stdin(Stdio::null()).stdout(Stdio::null()).status() {
        Ok(how) if !how.success() => eprintln!("{name} {}: {how}", args.join(" ")),
        Ok(_) => {}
        Err(e) => eprintln!("{name}: {e}"),
    }
}
