//! Runs a program for as long as the pill needs it, and reads what it prints.

use std::{
    io,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

/// A program that is stopped when the pill ends.
#[derive(Debug, Default, Clone)]
pub struct ChildProgram(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    child: Option<Child>,
    was_stopped: bool,
}

impl ChildProgram {
    /// Starts a program, and stops the one before it. Returns the new one's stdout.
    pub fn start(&self, program: &str, args: &[&str]) -> io::Result<ChildStdout> {
        let mut child =
            Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?;
        let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let earlier_child = state.child.replace(child);
        state.was_stopped = false;
        end(earlier_child);
        Ok(stdout)
    }

    pub fn stop(&self) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // This is said before the program ends, because its output is read on another thread.
        state.was_stopped = true;
        end(state.child.take());
    }

    /// The result for a thread that has read all that `program` printed. If the pill stopped the program itself,
    /// nothing is wrong.
    pub fn end_result(&self, program: &str) -> io::Result<()> {
        if self.0.lock().unwrap_or_else(PoisonError::into_inner).was_stopped {
            return Ok(());
        }
        Err(io::Error::other(format!("{program} has ended")))
    }
}

fn end(child: Option<Child>) {
    if let Some(mut child) = child {
        // The program may already have ended by itself.
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_program_that_the_pill_stops_has_not_failed() {
        let program = ChildProgram::default();
        let mut output = program.start("sleep", &["60"]).unwrap();
        let program_clone = program.clone();
        let reader = std::thread::spawn(move || {
            output.read_to_end(&mut Vec::new()).unwrap();
            program_clone.end_result("sleep")
        });
        program.stop();
        assert!(reader.join().unwrap().is_ok());
    }

    #[test]
    fn a_program_that_ends_by_itself_has_failed_also_after_an_earlier_one_was_stopped() {
        let program = ChildProgram::default();
        program.start("sleep", &["60"]).unwrap();
        program.stop();
        program.start("true", &[]).unwrap().read_to_end(&mut Vec::new()).unwrap();
        assert_eq!(program.end_result("true").unwrap_err().to_string(), "true has ended");
    }
}
