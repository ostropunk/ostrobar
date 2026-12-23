//! Calls to other programs on the session bus, and listening to their signals for a while. Everything here
//! waits for an answer, so don't use it on the pill's main thread.

use crate::{LONG, PROPERTIES};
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
pub struct Object<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

impl Object<'_> {
    /// Calls a method, and returns the answer as a tuple. If the program isn't running, it is started if
    /// possible.
    pub fn call(&self, method: &str, about: Option<&Variant>) -> Result<Variant, String> {
        self.call_on(&bus()?, method, about)
    }

    pub fn call_on(
        &self,
        bus: &DBusConnection,
        method: &str,
        about: Option<&Variant>,
    ) -> Result<Variant, String> {
        let Self { service, path, interface } = *self;
        let flags = DBusCallFlags::NONE;
        let done = bus.call_sync(
            Some(service),
            path,
            interface,
            method,
            about,
            None,
            flags,
            LONG,
            Cancellable::NONE,
        );
        done.map_err(|mut e| {
            // Removes the prefix "GDBus.Error:org.example.Failed: " from the message.
            DBusError::strip_remote_error(&mut e);
            e.message().to_owned()
        })
    }

    pub fn get(&self, property: &str) -> Result<Variant, String> {
        let properties = Object { interface: PROPERTIES, ..*self };
        let answer = properties.call("Get", Some(&(self.interface, property).to_variant()))?;
        answer.try_child_value(0).and_then(|one| one.as_variant()).ok_or_else(|| "no value".into())
    }

    /// Calls a method, and then listens to signals in the same way as [`Self::hear_while`].
    pub fn call_and_hear(
        &self,
        method: &str,
        about: Option<&Variant>,
        longest: Duration,
        hear: impl FnMut(&str, &Variant) -> Option<Duration>,
    ) -> Result<Variant, String> {
        self.hear_while(|bus| self.call_on(bus, method, about), longest, hear)
    }

    /// Listens to the object's signals while and after `begin` runs. `hear` gets the name and the contents of
    /// each signal. It returns how much longer to wait at most, or None to leave the time as it is. The total
    /// time is never longer than `longest`.
    ///
    /// Signals from any sender are heard, because a program may send them from another name than the one it
    /// is called by.
    pub fn hear_while(
        &self,
        begin: impl FnOnce(&DBusConnection) -> Result<Variant, String>,
        longest: Duration,
        mut hear: impl FnMut(&str, &Variant) -> Option<Duration>,
    ) -> Result<Variant, String> {
        let bus = bus()?;
        let context = glib::MainContext::new();
        let run = || {
            let come = Rc::new(RefCell::new(VecDeque::new()));
            let its = come.clone();
            let told = bus.subscribe_to_signal(
                None,
                Some(self.interface),
                None,
                Some(self.path),
                None,
                DBusSignalFlags::NONE,
                move |signal| {
                    its.borrow_mut().push_back((signal.signal_name.to_owned(), signal.parameters.clone()));
                },
            );
            let answer = begin(&bus)?;
            let mut end = Instant::now() + longest;
            loop {
                let next = come.borrow_mut().pop_front();
                if let Some((name, what)) = next {
                    if let Some(more) = hear(&name, &what) {
                        end = end.min(Instant::now() + more);
                    }
                    continue;
                }
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                // This waits until the next signal comes or the time is up.
                let time =
                    glib::timeout_source_new(left, None, glib::Priority::DEFAULT, || ControlFlow::Break);
                time.attach(Some(&context));
                context.iteration(true);
                time.destroy();
            }
            drop(told);
            Ok(answer)
        };
        context.with_thread_default(run).map_err(|e| e.to_string())?
    }
}

pub fn bus() -> Result<DBusConnection, String> {
    gio::bus_get_sync(BusType::Session, Cancellable::NONE).map_err(|e| e.message().to_owned())
}
