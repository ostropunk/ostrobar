//! A made-up program on a test's own bus.

use gio::{BusNameOwnerFlags, Cancellable, DBusConnection, DBusConnectionFlags, DBusNodeInfo, glib};
use glib::{Variant, prelude::*};
use std::{
    thread,
    time::{Duration, Instant},
};

const WAIT_TIME_LIMIT: Duration = Duration::from_secs(10);

pub fn connect_to(address: &str) -> Result<DBusConnection, glib::Error> {
    let flags = DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
    DBusConnection::for_address_sync(address, flags, None, Cancellable::NONE)
}

/// Waits until this is so. Returns false if it takes too long.
pub fn wait_for(mut is_so: impl FnMut() -> bool) -> bool {
    let started_at = Instant::now();
    while started_at.elapsed() < WAIT_TIME_LIMIT {
        if is_so() {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    false
}

pub struct Service {
    bus: DBusConnection,
    description: &'static str,
    read_property: fn(&str) -> Variant,
    /// Where the questions to the service are answered, on a thread of its own.
    context: glib::MainContext,
}

impl Service {
    /// `description` has the interfaces that each of its objects has, as XML.
    pub fn start(address: &str, description: &'static str, read_property: fn(&str) -> Variant) -> Self {
        let context = glib::MainContext::new();
        let context_of_thread = context.clone();
        thread::spawn(move || {
            let main_loop = glib::MainLoop::new(Some(&context_of_thread), false);
            context_of_thread.with_thread_default(|| main_loop.run())
        });
        Self { bus: connect_to(address).unwrap(), description, read_property, context }
    }

    /// Adds an object. Until then the service can't answer questions about it.
    pub fn add_object(&self, path: &'static str) {
        let (bus, description, read_property) = (self.bus.clone(), self.description, self.read_property);
        self.run(move || {
            let description = DBusNodeInfo::for_xml(description).unwrap();
            for interface in description.interfaces() {
                let object = bus.register_object(path, interface);
                object.property(move |_, _, _, _, property| read_property(property)).build().unwrap();
            }
        });
    }

    pub fn take_name(&self, name: &str) {
        self.ask_bus("RequestName", (name, BusNameOwnerFlags::NONE.bits()).to_variant());
    }

    pub fn give_up_name(&self, name: &str) {
        self.ask_bus("ReleaseName", (name,).to_variant());
    }

    fn ask_bus(&self, method: &str, parameters: Variant) {
        let (name, path) = ("org.freedesktop.DBus", "/org/freedesktop/DBus");
        let flags = gio::DBusCallFlags::NONE;
        let no_cancellable = Cancellable::NONE;
        self.bus
            .call_sync(Some(name), path, name, method, Some(&parameters), None, flags, -1, no_cancellable)
            .unwrap();
    }

    /// Runs something on the service's thread, and waits until it is done.
    fn run(&self, task: impl FnOnce() + Send + 'static) {
        let (sender, receiver) = std::sync::mpsc::channel();
        self.context.invoke(move || {
            task();
            sender.send(()).unwrap();
        });
        receiver.recv().unwrap();
    }
}
