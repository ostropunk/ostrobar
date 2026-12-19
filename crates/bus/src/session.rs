//! Other programs on the session's bus: what they're asked, and what they tell of for a while. All of it waits: not on the pill's
//! own thread.

use crate::{LONG, PROPERTIES};
use gio::{BusType, Cancellable, DBusCallFlags, DBusConnection, DBusError, DBusSignalFlags, glib};
use glib::{ControlFlow, Variant, prelude::*};
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

/// An object of a program, and which of its interfaces.
#[derive(Debug, Clone, Copy)]
pub struct Object<'a> {
    pub service: &'a str,
    pub path: &'a str,
    pub interface: &'a str,
}

impl Object<'_> {
    /// Its answer, a tuple. It's started if it isn't running and can be.
    pub fn call(&self, method: &str, about: Option<&Variant>) -> Result<Variant, String> {
        self.call_on(&bus()?, method, about)
    }

    pub(crate) fn call_on(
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
            // (without "GDBus.Error:org.example.Failed: " before what it says)
            DBusError::strip_remote_error(&mut e);
            e.message().to_owned()
        })
    }

    pub fn get(&self, property: &str) -> Result<Variant, String> {
        let properties = Object { interface: PROPERTIES, ..*self };
        let answer = properties.call("Get", Some(&(self.interface, property).to_variant()))?;
        answer.try_child_value(0).and_then(|one| one.as_variant()).ok_or_else(|| "no value".into())
    }

    /// Calls it, and hears what it tells from then on, as [`Self::hear_while`] does.
    pub fn call_and_hear(
        &self,
        method: &str,
        about: Option<&Variant>,
        longest: Duration,
        hear: impl FnMut(&str, &Variant) -> Option<Duration>,
    ) -> Result<Variant, String> {
        self.hear_while(|bus| self.call_on(bus, method, about), longest, hear)
    }

    /// Hears what it tells once something is begun: `hear` gets each signal's name and what's in it, and says how much longer
    /// to wait at most; nothing: as long as before. Never longer than `longest`. (Whoever tells: a program's signals may come
    /// from another name than the one it's asked by.)
    pub(crate) fn hear_while(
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
                // (woken by the next signal, or when it's been long enough)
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
