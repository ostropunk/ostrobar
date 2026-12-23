//! Finds out where the computer is, with the system's location service, geoclue. It is only asked when the
//! user wants it.

use crate::chart::Point;
use gio::{
    BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, glib,
    glib::{ControlFlow, Variant, prelude::*},
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const SERVICE: &str = "org.freedesktop.GeoClue2";
const CLIENT: &str = "org.freedesktop.GeoClue2.Client";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The name that geoclue's own settings allow the map by.
pub const WHO: &str = "ostrobar";
/// geoclue's number for the most exact position it can give.
const EXACT: u32 = 8;
const PATIENCE: Duration = Duration::from_secs(20);

/// Returns where the computer is. An error says why it wasn't found, for the log. This can take a while, so
/// it must not run on the pill's main thread.
pub fn find() -> Result<Point, String> {
    let context = glib::MainContext::new();
    context.with_thread_default(|| ask(&context)).map_err(|e| e.to_string())?
}

fn ask(context: &glib::MainContext) -> Result<Point, String> {
    let why = |e: glib::Error| e.message().to_owned();
    let bus = gio::bus_get_sync(BusType::System, Cancellable::NONE).map_err(why)?;
    let manager = "/org/freedesktop/GeoClue2/Manager";
    let client = call(&bus, manager, "org.freedesktop.GeoClue2.Manager", "GetClient", None)?;
    let client: String = client.child_value(0).str().unwrap_or_default().into();
    for (name, value) in [("DesktopId", WHO.to_variant()), ("RequestedAccuracyLevel", EXACT.to_variant())] {
        let about =
            Variant::tuple_from_iter([CLIENT.to_variant(), name.to_variant(), Variant::from_variant(&value)]);
        call(&bus, &client, PROPERTIES, "Set", Some(&about))?;
    }
    let found = Rc::new(Cell::new(None));
    let its = found.clone();
    let heard = bus.subscribe_to_signal(
        Some(SERVICE),
        Some(CLIENT),
        Some("LocationUpdated"),
        Some(&client),
        None,
        DBusSignalFlags::NONE,
        move |signal| {
            its.set(signal.parameters.try_child_value(1).and_then(|at| at.str().map(str::to_owned)))
        },
    );
    call(&bus, &client, CLIENT, "Start", None)?;
    let over = Arc::new(AtomicBool::new(false));
    let late = over.clone();
    let end = glib::timeout_source_new(PATIENCE, None, glib::Priority::DEFAULT, move || {
        late.store(true, Ordering::Relaxed);
        ControlFlow::Break
    });
    end.attach(Some(context));
    let at = loop {
        match found.take() {
            Some(at) => break Ok(at),
            None if over.load(Ordering::Relaxed) => break Err("geoclue found nothing".to_owned()),
            None => context.iteration(true),
        };
    };
    end.destroy();
    drop(heard);
    let place = at.and_then(|at| {
        let one = |name: &str| {
            let about = ("org.freedesktop.GeoClue2.Location", name).to_variant();
            let answer = call(&bus, &at, PROPERTIES, "Get", Some(&about))?;
            let value = answer.try_child_value(0).and_then(|value| value.as_variant());
            value
                .and_then(|value| value.get::<f64>())
                .ok_or_else(|| "no place in geoclue's answer".to_owned())
        };
        Ok((one("Latitude")?, one("Longitude")?))
    });
    // An error doesn't matter, because geoclue also stops when the connection closes.
    let _ = call(&bus, &client, CLIENT, "Stop", None);
    place
}

fn call(
    bus: &DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    about: Option<&Variant>,
) -> Result<Variant, String> {
    let time = PATIENCE.as_millis() as i32;
    let flags = DBusCallFlags::NONE;
    bus.call_sync(Some(SERVICE), path, interface, method, about, None, flags, time, Cancellable::NONE)
        .map_err(|e| e.message().to_owned())
}
