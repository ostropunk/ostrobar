//! Runs slow work on other threads.

use crate::Waker;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

/// Runs work on threads and collects the results. The pill is woken each time one is ready.
#[derive(Debug)]
pub struct Work<T> {
    results: (Sender<T>, Receiver<T>),
    waker: Waker,
}

impl<T: Send + 'static> Work<T> {
    pub fn new(waker: Waker) -> Self {
        Self { results: channel(), waker }
    }

    pub fn start(&self, task: impl FnOnce() -> T + Send + 'static) {
        let (sender, waker) = (self.results.0.clone(), self.waker.clone());
        thread::spawn(move || {
            // If nobody receives the result, it is no longer wanted.
            let _ = sender.send(task());
            waker.wake();
        });
    }

    /// Starts work that may end without a result.
    pub fn start_optional(&self, task: impl FnOnce() -> Option<T> + Send + 'static) {
        let (sender, waker) = (self.results.0.clone(), self.waker.clone());
        thread::spawn(move || {
            if let Some(result) = task()
                && sender.send(result).is_ok()
            {
                waker.wake();
            }
        });
    }

    pub fn take_result(&self) -> Option<T> {
        self.results.1.try_recv().ok()
    }
}
