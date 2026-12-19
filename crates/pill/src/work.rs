//! What takes a while, done beside the pill's own thread.

use crate::Waker;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

/// The pill is woken as each is done, and takes what came of it.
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
            // (nobody's there to take it: it isn't wanted any more)
            let _ = done.send(what());
            waker.wake();
        });
    }

    /// One that may have nothing to say in the end.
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
