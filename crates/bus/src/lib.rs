//! The system's services on D-Bus, such as NetworkManager, BlueZ and UPower: their properties, and every
//! change to them. The modules are for the session bus: [`session`], [`players`], [`files`] and
//! [`notifications`].

pub mod files;
pub mod notifications;
pub mod players;
pub mod session;

use gio::{BusNameWatcherFlags, BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, glib};
use glib::{Variant, prelude::*};
use ostrobar_core::keep_running;
use serde_json::{Map, Value as Json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const MANAGER_INTERFACE: &str = "org.freedesktop.DBus.ObjectManager";
/// How long a service may take to answer a question, in ms.
const ANSWER_TIME_LIMIT_MS: i32 = 5_000;
/// How long to wait before asking again when a question has failed. A service may be on the bus before it can answer.
const RETRY_PAUSE: Duration = Duration::from_secs(2);
/// How many times a question that has failed is asked again.
const MAX_RETRIES: u32 = 10;
/// How long a service may take to do something, in ms. Connecting to a headset that is off takes a while, for
/// example.
const ACTION_TIME_LIMIT_MS: i32 = 60_000;

/// What a service tells about itself: the properties for each object and interface. It is empty if the
/// service isn't running.
pub type Objects = BTreeMap<(String, String), Map<String, Json>>;

/// Which parts of a service to follow.
#[derive(Debug, Clone, Copy)]
pub enum WatchedObjects {
    /// These objects, each with one interface.
    Listed(&'static [(&'static str, &'static str)]),
    /// These interfaces on all objects of the service, also when objects are added and removed. The first
    /// value is the path of the object that manages the others.
    Managed(&'static str, &'static [&'static str]),
}

/// A service that is followed on a thread of its own. `wake` is called each time something changes.
#[derive(Debug)]
pub struct ServiceWatch(Arc<Mutex<Option<Objects>>>);

impl ServiceWatch {
    /// Starts following a service. If the service isn't running, it is started if possible.
    pub fn start(
        service: &'static str,
        watched: WatchedObjects,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let latest_objects = Arc::new(Mutex::new(None));
        let (shared_objects, wake) = (latest_objects.clone(), Arc::new(wake));
        keep_running(service, move |on_started| {
            let (shared_objects, wake) = (shared_objects.clone(), wake.clone());
            let on_change = move |objects: &Objects| {
                *shared_objects.lock().unwrap_or_else(PoisonError::into_inner) = Some(objects.clone());
                wake();
            };
            let connect = || gio::bus_get_sync(BusType::System, Cancellable::NONE);
            follow_service(connect, service, watched, on_change, on_started).map_err(io::Error::other)
        });
        Self(latest_objects)
    }

    /// Returns the latest state, or None if it hasn't changed since the last call.
    pub fn take_latest(&self) -> Option<Objects> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Follows the service until the connection to the bus is lost.
fn follow_service(
    connect: impl FnOnce() -> Result<DBusConnection, glib::Error>,
    service: &'static str,
    watched: WatchedObjects,
    on_change: impl Fn(&Objects) + Clone + 'static,
    on_started: &mut dyn FnMut(),
) -> Result<(), glib::Error> {
    let context = glib::MainContext::new();
    let follow_until_closed = || {
        let bus = connect()?;
        bus.set_exit_on_close(false);
        on_started();
        let objects = Rc::new(RefCell::new(Objects::new()));
        let main_loop = glib::MainLoop::new(Some(&context), false);
        let name_watcher = Arc::new(Mutex::new(None));
        let closed_handler = bus.connect_closed({
            let (main_loop, name_watcher) = (main_loop.clone(), name_watcher.clone());
            move |_, _, _| {
                // The watcher can't handle that its bus is gone. It would end the whole program.
                let watcher = name_watcher.lock().unwrap_or_else(PoisonError::into_inner).take();
                watcher.into_iter().for_each(gio::bus_unwatch_name);
                main_loop.quit();
            }
        });
        let object_subscription = match watched {
            WatchedObjects::Listed(_) => None,
            WatchedObjects::Managed(manager, interfaces) => {
                let (objects, on_change) = (objects.clone(), on_change.clone());
                let handle_signal = move |signal: gio::DBusSignalRef| {
                    let mut objects = objects.borrow_mut();
                    if apply_object_signal(&mut objects, signal.signal_name, signal.parameters, interfaces) {
                        on_change(&objects);
                    }
                };
                let flags = DBusSignalFlags::NONE;
                Some(bus.subscribe_to_signal(
                    Some(service),
                    Some(MANAGER_INTERFACE),
                    None,
                    Some(manager),
                    None,
                    flags,
                    handle_signal,
                ))
            }
        };
        let property_subscription = bus.subscribe_to_signal(
            Some(service),
            Some(PROPERTIES_INTERFACE),
            Some("PropertiesChanged"),
            None,
            None,
            DBusSignalFlags::NONE,
            {
                let (objects, on_change, bus) = (objects.clone(), on_change.clone(), bus.clone());
                move |signal| {
                    let mut objects = objects.borrow_mut();
                    if update_properties(
                        &mut objects,
                        signal.object_path,
                        signal.parameters,
                        |path, interface| read_properties(&bus, service, path, interface),
                    ) {
                        on_change(&objects);
                    }
                }
            },
        );
        let reading = Rc::new(RefCell::new(None::<glib::JoinHandle<()>>));
        let stop_reading = move |reading: &RefCell<Option<glib::JoinHandle<()>>>| {
            reading.take().iter().for_each(glib::JoinHandle::abort);
        };
        let new_watcher = gio::bus_watch_name_on_connection(
            &bus,
            service,
            BusNameWatcherFlags::AUTO_START,
            {
                let (reading, objects, on_change) = (reading.clone(), objects.clone(), on_change.clone());
                move |bus, _, _| {
                    stop_reading(&reading);
                    let (objects, on_change) = (objects.clone(), on_change.clone());
                    let new_reading = read_until_answered(bus, service, watched, objects, on_change);
                    reading.replace(Some(glib::MainContext::ref_thread_default().spawn_local(new_reading)));
                }
            },
            move |_, _| {
                stop_reading(&reading);
                objects.take();
                on_change(&Objects::new());
            },
        );
        *name_watcher.lock().unwrap_or_else(PoisonError::into_inner) = Some(new_watcher);
        main_loop.run();
        drop((property_subscription, object_subscription));
        bus.disconnect(closed_handler);
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the system bus is gone"))
    };
    context
        .with_thread_default(follow_until_closed)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

/// Asks for the current state, and asks again after a while if the service couldn't answer everything.
async fn read_until_answered(
    bus: DBusConnection,
    service: &str,
    watched: WatchedObjects,
    objects: Rc<RefCell<Objects>>,
    on_change: impl Fn(&Objects),
) {
    for _ in 0..=MAX_RETRIES {
        let (current_objects, is_complete) = read_objects(&bus, service, watched);
        objects.replace(current_objects);
        on_change(&objects.borrow());
        if is_complete {
            break;
        }
        glib::timeout_future(RETRY_PAUSE).await;
    }
}

/// Asks for the current state of everything that is followed. Returns it, and whether the service answered every
/// question.
fn read_objects(bus: &DBusConnection, service: &str, watched: WatchedObjects) -> (Objects, bool) {
    let mut is_complete = true;
    let mut log_failure = |subject: &str, e: glib::Error| {
        eprintln!("{service}: {subject}: {e}");
        is_complete = false;
    };
    let objects = match watched {
        WatchedObjects::Listed(listed) => {
            let read_object = |(path, interface): &(&str, &str)| {
                let property_map = read_properties(bus, service, path, interface)
                    .map_err(|e| log_failure(interface, e))
                    .ok()?;
                Some((((*path).into(), (*interface).into()), property_map))
            };
            listed.iter().filter_map(read_object).collect()
        }
        WatchedObjects::Managed(manager, interfaces) => {
            let mut objects = Objects::new();
            match call_method(bus, service, manager, MANAGER_INTERFACE, "GetManagedObjects", None) {
                Ok(answer) => {
                    for object in answer.try_child_value(0).iter().flat_map(Variant::iter) {
                        add_object(&mut objects, &object, interfaces);
                    }
                }
                Err(e) => log_failure("its objects", e),
            }
            objects
        }
    };
    (objects, is_complete)
}

/// Adds an object. `description` has its path and interfaces, in the form that `GetManagedObjects` and
/// `InterfacesAdded` use. Returns false if none of the interfaces is followed.
fn add_object(objects: &mut Objects, description: &Variant, interfaces: &[&str]) -> bool {
    let mut is_added = false;
    let path =
        description.try_child_value(0).and_then(|path| Some(path.str()?.to_owned())).unwrap_or_default();
    for entry in description.try_child_value(1).iter().flat_map(Variant::iter) {
        let interface = entry.try_child_value(0).and_then(|value| value.get::<String>()).unwrap_or_default();
        if interfaces.contains(&interface.as_str()) {
            let property_map =
                entry.try_child_value(1).and_then(|value| json_object(&value)).unwrap_or_default();
            objects.insert((path.clone(), interface), property_map);
            is_added = true;
        }
    }
    is_added
}

fn apply_object_signal(
    objects: &mut Objects,
    signal: &str,
    parameters: &Variant,
    interfaces: &[&str],
) -> bool {
    match signal {
        "InterfacesAdded" => add_object(objects, parameters, interfaces),
        "InterfacesRemoved" => {
            let Some((path, removed)) = parameters.try_child_value(0).zip(parameters.try_child_value(1))
            else {
                return false;
            };
            let path = path.str().unwrap_or_default().to_owned();
            let count_before = objects.len();
            for interface in removed.get::<Vec<String>>().unwrap_or_default() {
                objects.remove(&(path.clone(), interface));
            }
            objects.len() < count_before
        }
        _ => false,
    }
}

/// Calls a method, and waits until it is done. Returns the answer as a JSON list. Don't call this on the
/// pill's main thread.
pub fn call(service: &str, path: &str, interface: &str, method: &str) -> Result<Json, String> {
    with_system_bus(|bus| call_method(bus, service, path, interface, method, None))
        .map(|answer| to_json(&answer))
}

/// Returns the current properties of an object, for when it isn't necessary to follow them.
pub fn object_properties(service: &str, path: &str, interface: &str) -> Result<Map<String, Json>, String> {
    with_system_bus(|bus| read_properties(bus, service, path, interface))
}

/// Sets a property of an object, and waits until it is done.
pub fn set_property(
    service: &str,
    path: &str,
    interface: &str,
    property: &str,
    value: impl ToVariant,
) -> Result<(), String> {
    let parameters = (interface, property, value.to_variant()).to_variant();
    with_system_bus(|bus| call_method(bus, service, path, PROPERTIES_INTERFACE, "Set", Some(&parameters)))
        .map(|_| ())
}

fn with_system_bus<T>(action: impl FnOnce(&DBusConnection) -> Result<T, glib::Error>) -> Result<T, String> {
    let bus = gio::bus_get_sync(BusType::System, Cancellable::NONE);
    bus.and_then(|bus| action(&bus)).map_err(|e| e.message().to_owned())
}

fn call_method(
    bus: &DBusConnection,
    service: &str,
    path: &str,
    interface: &str,
    method: &str,
    parameters: Option<&Variant>,
) -> Result<Variant, glib::Error> {
    let time_limit = if [PROPERTIES_INTERFACE, MANAGER_INTERFACE].contains(&interface) {
        ANSWER_TIME_LIMIT_MS
    } else {
        ACTION_TIME_LIMIT_MS
    };
    let flags = DBusCallFlags::NONE;
    bus.call_sync(
        Some(service),
        path,
        interface,
        method,
        parameters,
        None,
        flags,
        time_limit,
        Cancellable::NONE,
    )
}

fn read_properties(
    bus: &DBusConnection,
    service: &str,
    path: &str,
    interface: &str,
) -> Result<Map<String, Json>, glib::Error> {
    let parameters = (interface,).to_variant();
    let answer = call_method(bus, service, path, PROPERTIES_INTERFACE, "GetAll", Some(&parameters))?;
    Ok(answer.try_child_value(0).and_then(|values| json_object(&values)).unwrap_or_default())
}

/// Updates the state from a `PropertiesChanged` signal. Returns false if the object isn't followed. `read_all`
/// gets all properties again. It is called when the signal names properties that have changed without giving
/// their new values.
fn update_properties(
    objects: &mut Objects,
    path: &str,
    parameters: &Variant,
    read_all: impl FnOnce(&str, &str) -> Result<Map<String, Json>, glib::Error>,
) -> bool {
    let part = |i| parameters.try_child_value(i);
    let Some(interface) = part(0).and_then(|name| name.get::<String>()) else { return false };
    let Some(property_map) = objects.get_mut(&(path.to_owned(), interface.clone())) else { return false };
    property_map.extend(part(1).and_then(|values| json_object(&values)).unwrap_or_default());
    if part(2).is_some_and(|names| names.n_children() > 0) {
        match read_all(path, &interface) {
            Ok(values) => *property_map = values,
            Err(e) => eprintln!("{interface}: {e}"),
        }
    }
    true
}

fn json_object(value: &Variant) -> Option<Map<String, Json>> {
    match to_json(value) {
        Json::Object(map) => Some(map),
        _ => None,
    }
}

/// Returns a D-Bus value as JSON. A variant becomes the value that is in it.
pub fn to_json(value: &Variant) -> Json {
    use glib::VariantClass as Class;
    match value.classify() {
        Class::Boolean => value.get::<bool>().into(),
        Class::Byte => value.get::<u8>().into(),
        Class::Int16 => value.get::<i16>().into(),
        Class::Uint16 => value.get::<u16>().into(),
        Class::Int32 => value.get::<i32>().into(),
        Class::Uint32 => value.get::<u32>().into(),
        Class::Int64 => value.get::<i64>().into(),
        Class::Uint64 => value.get::<u64>().into(),
        Class::Double => value.get::<f64>().into(),
        Class::String | Class::ObjectPath | Class::Signature => value.str().into(),
        Class::Variant => value.as_variant().map_or(Json::Null, |inner| to_json(&inner)),
        Class::Array if value.type_().as_str().starts_with("a{s") => {
            let pair = |entry: Variant| {
                Some((entry.try_child_value(0)?.str()?.to_owned(), to_json(&entry.try_child_value(1)?)))
            };
            Json::Object(value.iter().filter_map(pair).collect())
        }
        Class::Array | Class::Tuple | Class::Maybe => value.iter().map(|element| to_json(&element)).collect(),
        _ => Json::Null,
    }
}

#[cfg(test)]
mod test_service;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_service::{Service, connect_to, wait_for};
    use ostrobar_fuzz::PrivateBus;
    use serde_json::json;
    use std::{thread, time::Duration};

    #[test]
    fn a_service_that_cant_answer_at_first_is_asked_again() {
        const BATTERY_XML: &str = r#"<node><interface name="org.example.Battery">
            <property name="Charge" type="u" access="read"/>
        </interface></node>"#;
        let bus = PrivateBus::start();
        let latest_objects = Arc::new(Mutex::new(Objects::new()));
        let (shared_objects, address) = (latest_objects.clone(), bus.address.clone());
        thread::spawn(move || {
            let on_change = move |objects: &Objects| *shared_objects.lock().unwrap() = objects.clone();
            let watched = WatchedObjects::Listed(&[("/battery", "org.example.Battery")]);
            follow_service(|| connect_to(&address), "org.example.Battery", watched, on_change, &mut || {})
        });
        let service = Service::start(&bus.address, BATTERY_XML, |_| 80_u32.to_variant());
        service.take_name("org.example.Battery");
        thread::sleep(Duration::from_millis(200));
        assert!(latest_objects.lock().unwrap().is_empty());
        service.add_object("/battery");
        assert!(wait_for(|| {
            let objects = latest_objects.lock().unwrap();
            objects.values().any(|properties| properties.get("Charge") == Some(&json!(80)))
        }));
        service.give_up_name("org.example.Battery");
        assert!(wait_for(|| latest_objects.lock().unwrap().is_empty()));
    }

    fn parse_variant(text: &str) -> Variant {
        Variant::parse(None, text).unwrap()
    }

    #[test]
    fn a_bus_that_is_lost_only_ends_the_following() {
        let bus = PrivateBus::start();
        let address = bus.address.clone();
        let service = Service::start(&bus.address, "<node/>", |_| 0_u32.to_variant());
        service.take_name("org.example.Battery");
        let (sender, receiver) = std::sync::mpsc::channel();
        let following = thread::spawn(move || {
            let on_change = move |_: &Objects| _ = sender.send(());
            let watched = WatchedObjects::Listed(&[]);
            follow_service(|| connect_to(&address), "org.example.Battery", watched, on_change, &mut || {})
        });
        assert_eq!(receiver.recv(), Ok(()), "the service has been found");
        drop(bus);
        assert!(following.join().is_ok_and(|result| result.is_err()));
    }

    #[test]
    fn values_as_json() {
        let variant = parse_variant(
            "{'a': <uint32 4>, 'b': <['x', 'y']>, 'c': <(true, 1.5)>, 'd': <objectpath '/a'>, 'e': <@a{sv} {}>}",
        );
        assert_eq!(
            to_json(&variant),
            json!({ "a": 4, "b": ["x", "y"], "c": [true, 1.5], "d": "/a", "e": {} })
        );
    }

    #[test]
    fn objects_are_added_and_removed() {
        let mut objects = Objects::new();
        let added = parse_variant("(objectpath '/a', {'org.A': {'Name': <'x'>}, 'org.B': @a{sv} {}})");
        assert!(!apply_object_signal(&mut objects, "InterfacesAdded", &added, &["org.C"]));
        assert!(apply_object_signal(&mut objects, "InterfacesAdded", &added, &["org.A"]));
        assert_eq!(objects.keys().collect::<Vec<_>>(), [&("/a".to_owned(), "org.A".to_owned())]);
        assert_eq!(
            objects.values().next().map(|property_map| json!(property_map)),
            Some(json!({ "Name": "x" }))
        );
        let removed = parse_variant("(objectpath '/a', ['org.B', 'org.A'])");
        assert!(
            apply_object_signal(&mut objects, "InterfacesRemoved", &removed, &["org.A"])
                && objects.is_empty()
        );
        assert!(!apply_object_signal(&mut objects, "InterfacesRemoved", &removed, &["org.A"]));
    }

    #[test]
    fn only_followed_objects_are_updated() {
        let property_map = json!({ "State": 1, "Other": 2 }).as_object().cloned().unwrap();
        let mut objects = Objects::from([(("/a".into(), "org.A".into()), property_map)]);
        let no_properties = |_: &str, _: &str| Ok(Map::new());
        let change = parse_variant("('org.A', {'State': <uint32 3>}, @as [])");
        assert!(
            !update_properties(&mut objects, "/b", &change, no_properties)
                && update_properties(&mut objects, "/a", &change, no_properties)
        );
        let first_object =
            |objects: &Objects| Json::Object(objects.values().next().cloned().unwrap_or_default());
        assert_eq!(first_object(&objects), json!({ "State": 3, "Other": 2 }));
        let change_without_value = parse_variant("('org.A', @a{sv} {}, ['State'])");
        assert!(update_properties(&mut objects, "/a", &change_without_value, |_, _| Ok(
            json!({ "State": 5 }).as_object().cloned().unwrap()
        )));
        assert_eq!(first_object(&objects), json!({ "State": 5 }));
    }
}
