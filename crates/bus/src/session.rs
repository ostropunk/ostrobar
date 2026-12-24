//! Calls to other programs on the session bus, and listening to their signals for a while. Everything here
//! waits for an answer, so don't use it on the pill's main thread.

use crate::{ACTION_TIME_LIMIT_MS, PROPERTIES_INTERFACE};
use gio::{BusType, Cancellable, DBusCallFlags, DBusConnection, DBusError, DBusSignalFlags, glib};
use glib::{ControlFlow, Variant, prelude::*};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

/// An object of a program, and one of its interfaces.
#[derive(Debug, Clone, Copy)]
pub struct RemoteObject<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

impl RemoteObject<'_> {
    /// Calls a method, and returns the answer as a tuple. If the program isn't running, it is started if
    /// possible.
    pub fn call(&self, method: &str, parameters: Option<&Variant>) -> Result<Variant, String> {
        self.call_on(&session_bus()?, method, parameters)
    }

    pub fn call_on(
        &self,
        bus: &DBusConnection,
        method: &str,
        parameters: Option<&Variant>,
    ) -> Result<Variant, String> {
        let Self { service, path, interface } = *self;
        let flags = DBusCallFlags::NONE;
        let result = bus.call_sync(
            Some(service),
            path,
            interface,
            method,
            parameters,
            None,
            flags,
            ACTION_TIME_LIMIT_MS,
            Cancellable::NONE,
        );
        result.map_err(|mut e| {
            // Removes the prefix "GDBus.Error:org.example.Failed: " from the message.
            DBusError::strip_remote_error(&mut e);
            e.message().to_owned()
        })
    }

    pub fn read_property(&self, property: &str) -> Result<Variant, String> {
        let properties = RemoteObject { interface: PROPERTIES_INTERFACE, ..*self };
        let answer = properties.call("Get", Some(&(self.interface, property).to_variant()))?;
        answer.try_child_value(0).and_then(|value| value.as_variant()).ok_or_else(|| "no value".into())
    }

    /// Calls a method, and then listens to signals in the same way as [`Self::listen_while`].
    pub fn call_and_listen(
        &self,
        method: &str,
        parameters: Option<&Variant>,
        time_limit: Duration,
        on_signal: impl FnMut(&str, &Variant) -> Option<Duration>,
    ) -> Result<Variant, String> {
        self.listen_while(|bus| self.call_on(bus, method, parameters), time_limit, on_signal)
    }

    /// Listens to the object's signals while and after `action` runs. `on_signal` gets the name and the contents of
    /// each signal. It returns how much longer to wait at most, or None to leave the time as it is. The total
    /// time is never longer than `time_limit`.
    ///
    /// Signals from any sender are heard, because a program may send them from another name than the one it
    /// is called by.
    pub fn listen_while(
        &self,
        action: impl FnOnce(&DBusConnection) -> Result<Variant, String>,
        time_limit: Duration,
        mut on_signal: impl FnMut(&str, &Variant) -> Option<Duration>,
    ) -> Result<Variant, String> {
        let bus = session_bus()?;
        let context = glib::MainContext::new();
        let listen = || {
            let signals = Rc::new(RefCell::new(VecDeque::new()));
            let signals_clone = signals.clone();
            let subscription = bus.subscribe_to_signal(
                None,
                Some(self.interface),
                None,
                Some(self.path),
                None,
                DBusSignalFlags::NONE,
                move |signal| {
                    signals_clone
                        .borrow_mut()
                        .push_back((signal.signal_name.to_owned(), signal.parameters.clone()));
                },
            );
            let answer = action(&bus)?;
            let mut deadline = Instant::now() + time_limit;
            loop {
                let next_signal = signals.borrow_mut().pop_front();
                if let Some((signal_name, parameters)) = next_signal {
                    if let Some(longest_wait) = on_signal(&signal_name, &parameters) {
                        deadline = deadline.min(Instant::now() + longest_wait);
                    }
                    continue;
                }
                let time_left = deadline.saturating_duration_since(Instant::now());
                if time_left.is_zero() {
                    break;
                }
                // This waits until the next signal comes or the time is up.
                let timer =
                    glib::timeout_source_new(time_left, None, glib::Priority::DEFAULT, || ControlFlow::Break);
                timer.attach(Some(&context));
                context.iteration(true);
                timer.destroy();
            }
            drop(subscription);
            Ok(answer)
        };
        context.with_thread_default(listen).map_err(|e| e.to_string())?
    }
}

pub fn session_bus() -> Result<DBusConnection, String> {
    gio::bus_get_sync(BusType::Session, Cancellable::NONE).map_err(|e| e.message().to_owned())
}
