//! A program that runs as long as it's wanted, and says things all the while.

use std::{
    io,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
};

/// A program of ours, ended with us.
#[derive(Debug, Default, Clone)]
pub struct Running(Arc<Mutex<Option<Child>>>);

impl Running {
    /// Instead of the one before; what it says.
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
            // (it may have ended by itself)
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
