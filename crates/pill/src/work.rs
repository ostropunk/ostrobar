//! Runs slow work on other threads.

use crate::Waker;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

/// Runs work on threads and collects the results. The pill is woken each time one is ready.
#[derive(Debug)]
pub struct Work<T> {
    done: (Sender<T>, Receiver<T>),
    waker: Waker,
}

impl<T: Send + 'static> Work<T> {
    pub fn new(waker: Waker) -> Self {
        Self { done: channel(), waker }
    }

    pub fn start(&self, what: impl FnOnce() -> T + Send + 'static) {
        let (done, waker) = (self.done.0.clone(), self.waker.clone());
        thread::spawn(move || {
            // If nobody receives the result, it is no longer wanted.
            let _ = done.send(what());
            waker.wake();
        });
    }

    /// Starts work that may end without a result.
    pub fn start_maybe(&self, what: impl FnOnce() -> Option<T> + Send + 'static) {
        let (done, waker) = (self.done.0.clone(), self.waker.clone());
        thread::spawn(move || {
            if let Some(came) = what()
                && done.send(came).is_ok()
            {
                waker.wake();
            }
        });
    }

    pub fn take(&self) -> Option<T> {
        self.done.1.try_recv().ok()
    }
}
