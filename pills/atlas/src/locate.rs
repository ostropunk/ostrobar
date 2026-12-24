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
const CLIENT_INTERFACE: &str = "org.freedesktop.GeoClue2.Client";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
/// The name that geoclue's own settings allow the map by.
pub const DESKTOP_ID: &str = "ostrobar";
/// geoclue's number for the most exact position it can give.
const EXACT_ACCURACY: u32 = 8;
const TIME_LIMIT: Duration = Duration::from_secs(20);

/// Returns where the computer is. An error says why it wasn't found, for the log. This can take a while, so
/// it must not run on the pill's main thread.
pub fn find_computer() -> Result<Point, String> {
    let context = glib::MainContext::new();
    context.with_thread_default(|| ask_geoclue(&context)).map_err(|e| e.to_string())?
}

fn ask_geoclue(context: &glib::MainContext) -> Result<Point, String> {
    let error_text = |e: glib::Error| e.message().to_owned();
    let bus = gio::bus_get_sync(BusType::System, Cancellable::NONE).map_err(error_text)?;
    let manager = "/org/freedesktop/GeoClue2/Manager";
    let answer = call(&bus, manager, "org.freedesktop.GeoClue2.Manager", "GetClient", None)?;
    let client_path: String = answer.child_value(0).str().unwrap_or_default().into();
    for (name, value) in
        [("DesktopId", DESKTOP_ID.to_variant()), ("RequestedAccuracyLevel", EXACT_ACCURACY.to_variant())]
    {
        let arguments = Variant::tuple_from_iter([
            CLIENT_INTERFACE.to_variant(),
            name.to_variant(),
            Variant::from_variant(&value),
        ]);
        call(&bus, &client_path, PROPERTIES_INTERFACE, "Set", Some(&arguments))?;
    }
    let location_path = Rc::new(Cell::new(None));
    let location_path_clone = location_path.clone();
    let subscription = bus.subscribe_to_signal(
        Some(SERVICE),
        Some(CLIENT_INTERFACE),
        Some("LocationUpdated"),
        Some(&client_path),
        None,
        DBusSignalFlags::NONE,
        move |signal| {
            location_path_clone
                .set(signal.parameters.try_child_value(1).and_then(|path| path.str().map(str::to_owned)))
        },
    );
    call(&bus, &client_path, CLIENT_INTERFACE, "Start", None)?;
    let is_timed_out = Arc::new(AtomicBool::new(false));
    let is_timed_out_clone = is_timed_out.clone();
    let timeout = glib::timeout_source_new(TIME_LIMIT, None, glib::Priority::DEFAULT, move || {
        is_timed_out_clone.store(true, Ordering::Relaxed);
        ControlFlow::Break
    });
    timeout.attach(Some(context));
    let location = loop {
        match location_path.take() {
            Some(path) => break Ok(path),
            None if is_timed_out.load(Ordering::Relaxed) => break Err("geoclue found nothing".to_owned()),
            None => context.iteration(true),
        };
    };
    timeout.destroy();
    drop(subscription);
    let position = location.and_then(|path| {
        let coordinate = |name: &str| {
            let arguments = ("org.freedesktop.GeoClue2.Location", name).to_variant();
            let answer = call(&bus, &path, PROPERTIES_INTERFACE, "Get", Some(&arguments))?;
            let value = answer.try_child_value(0).and_then(|value| value.as_variant());
            value
                .and_then(|value| value.get::<f64>())
                .ok_or_else(|| "no place in geoclue's answer".to_owned())
        };
        Ok((coordinate("Latitude")?, coordinate("Longitude")?))
    });
    // An error doesn't matter, because geoclue also stops when the connection closes.
    let _ = call(&bus, &client_path, CLIENT_INTERFACE, "Stop", None);
    position
}

fn call(
    bus: &DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    arguments: Option<&Variant>,
) -> Result<Variant, String> {
    let time_limit_ms = TIME_LIMIT.as_millis() as i32;
    let flags = DBusCallFlags::NONE;
    bus.call_sync(
        Some(SERVICE),
        path,
        interface,
        method,
        arguments,
        None,
        flags,
        time_limit_ms,
        Cancellable::NONE,
    )
    .map_err(|e| e.message().to_owned())
}
