//! Notices when the network comes back and when the computer wakes up, so that the pill doesn't have to wait until its
//! next try to connect.

use gio::{BusType, Cancellable, DBusSignalFlags, NetworkMonitor, SignalSubscription, glib, prelude::*};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    thread,
    time::Duration,
};

/// How long to wait after a change. One change of network is often reported many times.
const CHANGE_DELAY: Duration = Duration::from_secs(2);

/// Calls `on_change` from another thread, a moment after the network has come back or the computer has woken up. The
/// returned receiver gets a message when it has started. Nothing may connect to a server with GLib before that. The first
/// use of a proxy and the first look at the network each wait for the other in GLib, so at the same time they never end.
pub fn watch(on_change: impl Fn() + Send + Sync + 'static) -> Receiver<()> {
    let (started_sender, started_receiver) = channel();
    thread::spawn(move || {
        let context = glib::MainContext::new();
        let result = context.with_thread_default(|| {
            let changes = once_after_changes(context.clone(), CHANGE_DELAY, on_change);
            let report_change = changes.clone();
            NetworkMonitor::default().connect_network_changed(move |_, is_available| {
                if is_available {
                    report_change();
                }
            });
            // Nobody may be waiting for it.
            let _ = started_sender.send(());
            let _subscription = watch_wake_up(changes);
            glib::MainLoop::new(Some(&context), false).run();
        });
        if let Err(e) = result {
            eprintln!("it isn't noticed when the network comes back: {e}");
        }
    });
    started_receiver
}

/// Returns a function to call for each change. A moment after the last of several, `on_change` is called once.
fn once_after_changes(
    context: glib::MainContext,
    delay: Duration,
    on_change: impl Fn() + Send + Sync + 'static,
) -> impl Fn() + Clone + 'static {
    let (on_change, timer) = (Arc::new(on_change), Rc::new(RefCell::new(None::<glib::Source>)));
    move || {
        let on_change = on_change.clone();
        let new_timer = glib::timeout_source_new(delay, None, glib::Priority::DEFAULT, move || {
            on_change();
            glib::ControlFlow::Break
        });
        new_timer.attach(Some(&context));
        if let Some(old_timer) = timer.replace(Some(new_timer)) {
            old_timer.destroy();
        }
    }
}

/// Calls `on_wake` when the computer wakes up, for as long as the returned subscription lives.
fn watch_wake_up(on_wake: impl Fn() + 'static) -> Option<SignalSubscription> {
    let bus = gio::bus_get_sync(BusType::System, Cancellable::NONE)
        .inspect_err(|e| eprintln!("it isn't noticed when the computer wakes up: {e}"))
        .ok()?;
    // The pill can live without the system bus, so it must not end with it.
    bus.set_exit_on_close(false);
    Some(bus.subscribe_to_signal(
        Some("org.freedesktop.login1"),
        Some("org.freedesktop.login1.Manager"),
        Some("PrepareForSleep"),
        Some("/org/freedesktop/login1"),
        None,
        DBusSignalFlags::NONE,
        move |signal| {
            // It comes with true before the sleep and with false after it.
            if signal.parameters.get::<(bool,)>() == Some((false,)) {
                on_wake();
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The other tests connect to servers meanwhile, so this one needs a process of its own.
    #[test]
    fn connecting_works_after_the_start() {
        let mut command = std::process::Command::new(std::env::current_exe().expect("the tests"));
        command.args(["--exact", "connectivity::tests::start_and_connect", "--ignored"]);
        let output = command.output().expect("it runs");
        let printed_text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && printed_text.contains("1 passed"), "{printed_text}");
    }

    #[test]
    #[ignore = "it is run by the test above"]
    fn start_and_connect() {
        assert_eq!(watch(|| {}).recv(), Ok(()));
        drop(crate::test_server::start(&[]));
    }

    #[test]
    fn many_changes_at_once_are_told_once() {
        let (context, count) = (glib::MainContext::new(), Arc::new(AtomicU32::new(0)));
        let report_change = once_after_changes(context.clone(), Duration::from_millis(20), {
            let count = count.clone();
            move || _ = count.fetch_add(1, Ordering::Relaxed)
        });
        for expected_count in [1, 2] {
            (0..5).for_each(|_| report_change());
            while count.load(Ordering::Relaxed) < expected_count {
                context.iteration(true);
            }
            assert!(!context.iteration(false), "nothing more comes");
        }
        assert_eq!(count.load(Ordering::Relaxed), 2);
    }
}
