//! The system's services on D-Bus, such as NetworkManager, BlueZ and UPower: their properties, and every
//! change to them. The modules are for the session bus: [`session`], [`players`], [`files`] and [`notices`].

pub mod files;
pub mod notices;
pub mod players;
pub mod session;

use gio::{BusNameWatcherFlags, BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, glib};
use glib::{Variant, prelude::*};
use ostrobar_core::keep;
use serde_json::{Map, Value as Json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
/// How long a service may take to answer a question, in ms.
const PATIENCE: i32 = 5_000;
/// How long a service may take to do something, in ms. Connecting to a headset that is off takes a while, for
/// example.
const LONG: i32 = 60_000;

/// What a service tells about itself: the properties for each object and interface. It is empty if the
/// service isn't running.
pub type Objects = BTreeMap<(String, String), Map<String, Json>>;

/// Which parts of a service to follow.
#[derive(Debug, Clone, Copy)]
pub enum Wanted {
    /// These objects, each with one interface.
    These(&'static [(&'static str, &'static str)]),
    /// These interfaces on all objects of the service, also when objects are added and removed. The first
    /// value is the path of the object that manages the others.
    All(&'static str, &'static [&'static str]),
}

/// A service that is followed on a thread of its own. `wake` is called each time something changes.
#[derive(Debug)]
pub struct Watch(Arc<Mutex<Option<Objects>>>);

impl Watch {
    /// Starts following a service. If the service isn't running, it is started if possible.
    pub fn start(service: &'static str, wanted: Wanted, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let (its, wake) = (latest.clone(), Arc::new(wake));
        keep(service, move |began| {
            let (its, wake) = (its.clone(), wake.clone());
            let tell = move |now: &Objects| {
                *its.lock().unwrap_or_else(PoisonError::into_inner) = Some(now.clone());
                wake();
            };
            follow(service, wanted, tell, began).map_err(io::Error::other)
        });
        Self(latest)
    }

    /// Returns the latest state, or None if it hasn't changed since the last call.
    pub fn take(&self) -> Option<Objects> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Follows the service until the connection to the bus is lost.
fn follow(
    service: &'static str,
    wanted: Wanted,
    tell: impl Fn(&Objects) + Clone + 'static,
    began: &mut dyn FnMut(),
) -> Result<(), glib::Error> {
    let context = glib::MainContext::new();
    let run = || {
        let bus = gio::bus_get_sync(BusType::System, Cancellable::NONE)?;
        bus.set_exit_on_close(false);
        began();
        let now = Rc::new(RefCell::new(Objects::new()));
        let main = glib::MainLoop::new(Some(&context), false);
        let gone = bus.connect_closed({
            let main = main.clone();
            move |_, _, _| main.quit()
        });
        let comes_and_goes = match wanted {
            Wanted::These(_) => None,
            Wanted::All(manager, interfaces) => {
                let (now, tell) = (now.clone(), tell.clone());
                let hear = move |signal: gio::DBusSignalRef| {
                    let mut now = now.borrow_mut();
                    if came_or_went(&mut now, signal.signal_name, signal.parameters, interfaces) {
                        tell(&now);
                    }
                };
                let flags = DBusSignalFlags::NONE;
                Some(bus.subscribe_to_signal(
                    Some(service),
                    Some(MANAGER),
                    None,
                    Some(manager),
                    None,
                    flags,
                    hear,
                ))
            }
        };
        let changes = bus.subscribe_to_signal(
            Some(service),
            Some(PROPERTIES),
            Some("PropertiesChanged"),
            None,
            None,
            DBusSignalFlags::NONE,
            {
                let (now, tell, bus) = (now.clone(), tell.clone(), bus.clone());
                move |signal| {
                    let mut now = now.borrow_mut();
                    if changed(&mut now, signal.object_path, signal.parameters, |path, interface| {
                        properties(&bus, service, path, interface)
                    }) {
                        tell(&now);
                    }
                }
            },
        );
        let watcher = gio::bus_watch_name_on_connection(
            &bus,
            service,
            BusNameWatcherFlags::AUTO_START,
            {
                let (now, tell) = (now.clone(), tell.clone());
                move |bus, _, _| {
                    now.replace(all(&bus, service, wanted));
                    tell(&now.borrow());
                }
            },
            move |_, _| {
                now.take();
                tell(&Objects::new());
            },
        );
        main.run();
        gio::bus_unwatch_name(watcher);
        drop((changes, comes_and_goes));
        bus.disconnect(gone);
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the system bus is gone"))
    };
    context
        .with_thread_default(run)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

/// Asks for the current state of everything that is followed.
fn all(bus: &DBusConnection, service: &str, wanted: Wanted) -> Objects {
    let failed = |what: &str, e: glib::Error| eprintln!("{service}: {what}: {e}");
    match wanted {
        Wanted::These(these) => {
            let ask = |(path, interface): &(&str, &str)| {
                let its = properties(bus, service, path, interface).map_err(|e| failed(interface, e)).ok()?;
                Some((((*path).into(), (*interface).into()), its))
            };
            these.iter().filter_map(ask).collect()
        }
        Wanted::All(manager, interfaces) => {
            let mut all = Objects::new();
            match ask(bus, service, manager, MANAGER, "GetManagedObjects", None) {
                Ok(answer) => {
                    for object in answer.try_child_value(0).iter().flat_map(Variant::iter) {
                        add(&mut all, &object, interfaces);
                    }
                }
                Err(e) => failed("its objects", e),
            }
            all
        }
    }
}

/// Adds an object. `said` has its path and interfaces, in the form that `GetManagedObjects` and
/// `InterfacesAdded` use. Returns false if none of the interfaces is followed.
fn add(now: &mut Objects, said: &Variant, interfaces: &[&str]) -> bool {
    let mut any = false;
    let path = said.try_child_value(0).and_then(|path| Some(path.str()?.to_owned())).unwrap_or_default();
    for one in said.try_child_value(1).iter().flat_map(Variant::iter) {
        let name = one.try_child_value(0).and_then(|name| name.get::<String>()).unwrap_or_default();
        if interfaces.contains(&name.as_str()) {
            let its = one.try_child_value(1).and_then(|its| object(&its)).unwrap_or_default();
            now.insert((path.clone(), name), its);
            any = true;
        }
    }
    any
}

fn came_or_went(now: &mut Objects, signal: &str, said: &Variant, interfaces: &[&str]) -> bool {
    match signal {
        "InterfacesAdded" => add(now, said, interfaces),
        "InterfacesRemoved" => {
            let Some((path, gone)) = said.try_child_value(0).zip(said.try_child_value(1)) else {
                return false;
            };
            let path = path.str().unwrap_or_default().to_owned();
            let before = now.len();
            for name in gone.get::<Vec<String>>().unwrap_or_default() {
                now.remove(&(path.clone(), name));
            }
            now.len() < before
        }
        _ => false,
    }
}

/// Calls a method, and waits until it is done. Returns the answer as a JSON list. Don't call this on the
/// pill's main thread.
pub fn call(service: &str, path: &str, interface: &str, method: &str) -> Result<Json, String> {
    on_bus(|bus| ask(bus, service, path, interface, method, None)).map(|answer| json(&answer))
}

/// Returns the current properties of an object, for when it isn't necessary to follow them.
pub fn get(service: &str, path: &str, interface: &str) -> Result<Map<String, Json>, String> {
    on_bus(|bus| properties(bus, service, path, interface))
}

/// Sets a property of an object, and waits until it is done.
pub fn set(
    service: &str,
    path: &str,
    interface: &str,
    property: &str,
    value: impl ToVariant,
) -> Result<(), String> {
    let about = (interface, property, value.to_variant()).to_variant();
    on_bus(|bus| ask(bus, service, path, PROPERTIES, "Set", Some(&about))).map(|_| ())
}

fn on_bus<T>(what: impl FnOnce(&DBusConnection) -> Result<T, glib::Error>) -> Result<T, String> {
    let bus = gio::bus_get_sync(BusType::System, Cancellable::NONE);
    bus.and_then(|bus| what(&bus)).map_err(|e| e.message().to_owned())
}

fn ask(
    bus: &DBusConnection,
    service: &str,
    path: &str,
    interface: &str,
    method: &str,
    about: Option<&Variant>,
) -> Result<Variant, glib::Error> {
    let patience = if [PROPERTIES, MANAGER].contains(&interface) { PATIENCE } else { LONG };
    let flags = DBusCallFlags::NONE;
    bus.call_sync(Some(service), path, interface, method, about, None, flags, patience, Cancellable::NONE)
}

fn properties(
    bus: &DBusConnection,
    service: &str,
    path: &str,
    interface: &str,
) -> Result<Map<String, Json>, glib::Error> {
    let about = (interface,).to_variant();
    let answer = ask(bus, service, path, PROPERTIES, "GetAll", Some(&about))?;
    Ok(answer.try_child_value(0).and_then(|all| object(&all)).unwrap_or_default())
}

/// Updates the state from a `PropertiesChanged` signal. Returns false if the object isn't followed. `ask`
/// gets all properties again. It is called when the signal names properties that have changed without giving
/// their new values.
fn changed(
    now: &mut Objects,
    path: &str,
    said: &Variant,
    ask: impl FnOnce(&str, &str) -> Result<Map<String, Json>, glib::Error>,
) -> bool {
    let part = |i| said.try_child_value(i);
    let Some(interface) = part(0).and_then(|name| name.get::<String>()) else { return false };
    let Some(its) = now.get_mut(&(path.to_owned(), interface.clone())) else { return false };
    its.extend(part(1).and_then(|all| object(&all)).unwrap_or_default());
    if part(2).is_some_and(|names| names.n_children() > 0) {
        match ask(path, &interface) {
            Ok(all) => *its = all,
            Err(e) => eprintln!("{interface}: {e}"),
        }
    }
    true
}

fn object(all: &Variant) -> Option<Map<String, Json>> {
    match json(all) {
        Json::Object(all) => Some(all),
        _ => None,
    }
}

/// Returns a D-Bus value as JSON. A variant becomes the value that is in it.
pub fn json(value: &Variant) -> Json {
    use glib::VariantClass as Is;
    match value.classify() {
        Is::Boolean => value.get::<bool>().into(),
        Is::Byte => value.get::<u8>().into(),
        Is::Int16 => value.get::<i16>().into(),
        Is::Uint16 => value.get::<u16>().into(),
        Is::Int32 => value.get::<i32>().into(),
        Is::Uint32 => value.get::<u32>().into(),
        Is::Int64 => value.get::<i64>().into(),
        Is::Uint64 => value.get::<u64>().into(),
        Is::Double => value.get::<f64>().into(),
        Is::String | Is::ObjectPath | Is::Signature => value.str().into(),
        Is::Variant => value.as_variant().map_or(Json::Null, |inner| json(&inner)),
        Is::Array if value.type_().as_str().starts_with("a{s") => {
            let pair = |one: Variant| {
                Some((one.try_child_value(0)?.str()?.to_owned(), json(&one.try_child_value(1)?)))
            };
            Json::Object(value.iter().filter_map(pair).collect())
        }
        Is::Array | Is::Tuple | Is::Maybe => value.iter().map(|one| json(&one)).collect(),
        _ => Json::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(text: &str) -> Variant {
        Variant::parse(None, text).unwrap()
    }

    #[test]
    fn values_as_json() {
        let all = said(
            "{'a': <uint32 4>, 'b': <['x', 'y']>, 'c': <(true, 1.5)>, 'd': <objectpath '/a'>, 'e': <@a{sv} {}>}",
        );
        assert_eq!(json(&all), json!({ "a": 4, "b": ["x", "y"], "c": [true, 1.5], "d": "/a", "e": {} }));
    }

    #[test]
    fn objects_come_and_go() {
        let mut now = Objects::new();
        let came = said("(objectpath '/a', {'org.A': {'Name': <'x'>}, 'org.B': @a{sv} {}})");
        assert!(!came_or_went(&mut now, "InterfacesAdded", &came, &["org.C"]));
        assert!(came_or_went(&mut now, "InterfacesAdded", &came, &["org.A"]));
        assert_eq!(now.keys().collect::<Vec<_>>(), [&("/a".to_owned(), "org.A".to_owned())]);
        assert_eq!(now.values().next().map(|its| json!(its)), Some(json!({ "Name": "x" })));
        let went = said("(objectpath '/a', ['org.B', 'org.A'])");
        assert!(came_or_went(&mut now, "InterfacesRemoved", &went, &["org.A"]) && now.is_empty());
        assert!(!came_or_went(&mut now, "InterfacesRemoved", &went, &["org.A"]));
    }

    #[test]
    fn a_change_is_taken_where_its_followed() {
        let its = json!({ "State": 1, "Other": 2 }).as_object().cloned().unwrap();
        let mut now = Objects::from([(("/a".into(), "org.A".into()), its)]);
        let no = |_: &str, _: &str| Ok(Map::new());
        let change = said("('org.A', {'State': <uint32 3>}, @as [])");
        assert!(!changed(&mut now, "/b", &change, no) && changed(&mut now, "/a", &change, no));
        let its = |now: &Objects| Json::Object(now.values().next().cloned().unwrap_or_default());
        assert_eq!(its(&now), json!({ "State": 3, "Other": 2 }));
        let untold = said("('org.A', @a{sv} {}, ['State'])");
        assert!(changed(&mut now, "/a", &untold, |_, _| Ok(json!({ "State": 5 })
            .as_object()
            .cloned()
            .unwrap())));
        assert_eq!(its(&now), json!({ "State": 5 }));
    }
}
