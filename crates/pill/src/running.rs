//! Runs a program for as long as the pill needs it, and reads what it prints.

use std::{
    io,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

/// A program that is stopped when the pill ends.
#[derive(Debug, Default, Clone)]
pub struct Running(Arc<Mutex<Option<Child>>>);

impl Running {
    /// Starts a program, and stops the one before it. Returns the new one's stdout.
    pub fn start(&self, program: &str, args: &[&str]) -> io::Result<ChildStdout> {
        let mut child =
            Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?;
        let says = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        self.end();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
        Ok(says)
    }

    pub fn end(&self) {
        if let Some(mut child) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
            // The program may already have ended by itself.
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
