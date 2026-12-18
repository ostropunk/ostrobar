//! The system's services over D-Bus (NetworkManager, BlueZ, UPower): what they say of themselves, and each change.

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
/// How long a service may take to answer, in ms.
const PATIENCE: i32 = 5_000;

/// What a service says: by object and interface, its properties. Empty: it isn't running.
pub type Objects = BTreeMap<(String, String), Map<String, Json>>;

/// A service, followed beside the caller's thread: `wake` is called each time it says something else.
#[derive(Debug)]
pub struct Watch(Arc<Mutex<Option<Objects>>>);

impl Watch {
    /// `wanted`: the objects and their interfaces. The service is started if it can be and isn't running.
    pub fn start(
        service: &'static str,
        wanted: &'static [(&'static str, &'static str)],
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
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

    /// The newest, if it's another since it was last taken.
    pub fn take(&self) -> Option<Objects> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Until the bus is gone.
fn follow(
    service: &'static str,
    wanted: &'static [(&'static str, &'static str)],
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
                    let ask =
                        |(path, interface): &(&str, &str)| match properties(&bus, service, path, interface) {
                            Ok(all) => Some((((*path).into(), (*interface).into()), all)),
                            Err(e) => {
                                eprintln!("{service}: {interface}: {e}");
                                None
                            }
                        };
                    now.replace(wanted.iter().filter_map(ask).collect());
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
        drop(changes);
        bus.disconnect(gone);
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the system bus is gone"))
    };
    context
        .with_thread_default(run)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

fn properties(
    bus: &DBusConnection,
    service: &str,
    path: &str,
    interface: &str,
) -> Result<Map<String, Json>, glib::Error> {
    let about = (interface,).to_variant();
    let flags = DBusCallFlags::NONE;
    let answer = bus.call_sync(
        Some(service),
        path,
        PROPERTIES,
        "GetAll",
        Some(&about),
        None,
        flags,
        PATIENCE,
        Cancellable::NONE,
    )?;
    Ok(answer.try_child_value(0).and_then(|all| object(&all)).unwrap_or_default())
}

/// What a `PropertiesChanged` says, among what's followed. False: nothing of it. `ask`: for what it says has changed,
/// but not to what.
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

fn json(value: &Variant) -> Json {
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
