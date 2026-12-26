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
    waiting_source: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Timer {
    /// Runs the task after this time, instead of the one that is waiting.
    pub fn start(&self, delay: Duration, task: impl FnOnce() + 'static) {
        self.stop();
        let weak_source = Rc::downgrade(&self.waiting_source);
        let source = glib::timeout_add_local_once(delay, move || {
            // GLib removes a source that has run, and it must not be removed twice. This comes before the
            // task, which may start the timer again.
            if let Some(waiting_source) = weak_source.upgrade() {
                waiting_source.take();
            }
            task();
        });
        self.waiting_source.replace(Some(source));
    }

    /// Stops the task that is waiting, if there is one.
    pub fn stop(&self) {
        if let Some(source) = self.waiting_source.take() {
            source.remove();
        }
    }

    /// Whether a task is waiting.
    pub fn is_running(&self) -> bool {
        self.waiting_source.borrow().is_some()
    }
}

/// Runs a test that needs GLib's loop, where the timers run. Only one thread can have the loop, so the tests take turns.
#[cfg(test)]
pub fn with_main_loop(test: impl FnOnce(&glib::MainContext)) {
    use std::sync::{Mutex, PoisonError};
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let context = glib::MainContext::default();
    let _owner = context.acquire().expect("no other test has the loop");
    test(&context);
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
        with_main_loop(check_that_only_the_last_task_runs);
    }

    fn check_that_only_the_last_task_runs(context: &glib::MainContext) {
        let (timer, sum) = (Timer::default(), Rc::new(Cell::new(0)));
        let add = |number: i32| {
            let sum = sum.clone();
            move || sum.set(sum.get() + number)
        };
        let delay = Duration::from_millis(1);
        timer.start(delay, add(1));
        timer.start(delay, add(10));
        run_out(context, &timer);
        assert_eq!(sum.get(), 10);

        timer.start(delay, add(100));
        timer.stop();
        assert!(!timer.is_running());

        // A task can start its own timer again.
        let (timer_clone, last_task) = (timer.clone(), add(1000));
        timer.start(delay, move || timer_clone.start(delay, last_task));
        run_out(context, &timer);
        assert_eq!(sum.get(), 1010);
        timer.stop();
    }
}
