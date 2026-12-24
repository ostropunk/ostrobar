//! A task that runs after a while, unless it is stopped or started again before that.

use gtk::glib;
use gtk4 as gtk;
use std::{cell::RefCell, rc::Rc, time::Duration};

/// Runs one task at a time. A copy is the same timer.
///
/// The task still runs if the timer is dropped, so a task that belongs to a widget should hold the widget
/// weakly.
#[derive(Debug, Clone, Default)]
pub struct Timer {
    waiting: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Timer {
    /// Runs the task after this time, instead of the one that is waiting.
    pub fn start(&self, delay: Duration, task: impl FnOnce() + 'static) {
        self.stop();
        let waiting = Rc::downgrade(&self.waiting);
        let source = glib::timeout_add_local_once(delay, move || {
            // GLib removes a source that has run, and it must not be removed twice. This comes before the
            // task, which may start the timer again.
            if let Some(waiting) = waiting.upgrade() {
                waiting.take();
            }
            task();
        });
        self.waiting.replace(Some(source));
    }

    /// Stops the task that is waiting, if there is one.
    pub fn stop(&self) {
        if let Some(source) = self.waiting.take() {
            source.remove();
        }
    }

    /// Whether a task is waiting.
    pub fn is_running(&self) -> bool {
        self.waiting.borrow().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Runs GLib's loop until nothing is waiting in `timer`.
    fn run_out(context: &glib::MainContext, timer: &Timer) {
        while timer.is_running() {
            context.iteration(true);
        }
    }

    #[test]
    fn only_the_last_task_runs() {
        // The timers of GLib run in this loop.
        let context = glib::MainContext::default();
        let _owner = context.acquire().unwrap();
        let (timer, sum) = (Timer::default(), Rc::new(Cell::new(0)));
        let add = |number: i32| {
            let sum = sum.clone();
            move || sum.set(sum.get() + number)
        };
        let soon = Duration::from_millis(1);
        timer.start(soon, add(1));
        timer.start(soon, add(10));
        run_out(&context, &timer);
        assert_eq!(sum.get(), 10);

        timer.start(soon, add(100));
        timer.stop();
        assert!(!timer.is_running());

        // A task can start its own timer again.
        let (again, last) = (timer.clone(), add(1000));
        timer.start(soon, move || again.start(soon, last));
        run_out(&context, &timer);
        assert_eq!(sum.get(), 1010);
        timer.stop();
    }
}
