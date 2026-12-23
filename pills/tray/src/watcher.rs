//! The list where the apps register their tray icons, `org.kde.StatusNotifierWatcher`. Only one program on
//! the desktop can have this name. This pill takes it if no other program has it.

use gio::{BusNameOwnerFlags, BusNameWatcherFlags, DBusConnection, DBusNodeInfo, WatcherId, glib};
use glib::{Variant, prelude::*};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub const NAME: &str = "org.kde.StatusNotifierWatcher";
pub const PATH: &str = "/StatusNotifierWatcher";
pub const ITEMS: &str = "RegisteredStatusNotifierItems";
pub const CAME: &str = "StatusNotifierItemRegistered";
pub const WENT: &str = "StatusNotifierItemUnregistered";

const ABOUT: &str = r#"<node><interface name="org.kde.StatusNotifierWatcher">
    <method name="RegisterStatusNotifierItem"><arg name="service" type="s" direction="in"/></method>
    <method name="RegisterStatusNotifierHost"><arg name="service" type="s" direction="in"/></method>
    <property name="RegisteredStatusNotifierItems" type="as" access="read"/>
    <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
    <property name="ProtocolVersion" type="i" access="read"/>
    <signal name="StatusNotifierItemRegistered"><arg type="s"/></signal>
    <signal name="StatusNotifierItemUnregistered"><arg type="s"/></signal>
    <signal name="StatusNotifierHostRegistered"/>
</interface></node>"#;

/// The next free number, and the icons by their numbers, so that they stay in the order they came. Each icon
/// has its service and path as one text, and a watcher that notices when the service is gone.
type Items = Rc<RefCell<(u64, BTreeMap<u64, (String, WatcherId)>)>>;

/// Offers the list on the bus. If another program has the name, this one waits for it, for as long as the
/// connection lasts.
pub fn start(bus: &DBusConnection) -> Result<(), glib::Error> {
    let about = DBusNodeInfo::for_xml(ABOUT)?;
    let Some(about) = about.lookup_interface(NAME) else { return Ok(()) };
    let items = Items::default();
    let registers = items.clone();
    bus.register_object(PATH, &about)
        .method_call(move |bus, sender, _, _, method, said, answer| {
            let Some((name,)) = said.get::<(String,)>() else {
                return answer.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "a name?");
            };
            if method == "RegisterStatusNotifierItem" {
                add(&bus, &registers, &address(sender.unwrap_or_default(), &name));
            } else {
                tell(&bus, "StatusNotifierHostRegistered", None);
            }
            answer.return_value(None);
        })
        .property(move |_, _, _, _, property| match property {
            ITEMS => items.borrow().1.values().map(|(item, _)| item.clone()).collect::<Vec<_>>().to_variant(),
            "ProtocolVersion" => 0_i32.to_variant(),
            _ => true.to_variant(),
        })
        .build()?;
    gio::bus_own_name_on_connection(bus, NAME, BusNameOwnerFlags::NONE, |_, _| {}, |_, _| {});
    Ok(())
}

/// Returns the icon's service and path as one text. An app registers either the name of its service or the
/// path of its icon.
fn address(sender: &str, said: &str) -> String {
    if said.starts_with('/') { format!("{sender}{said}") } else { format!("{said}/StatusNotifierItem") }
}

fn add(bus: &DBusConnection, items: &Items, item: &str) {
    if items.borrow().1.values().any(|(one, _)| one == item) {
        return;
    }
    let Some(slash) = item.find('/') else { return };
    let number = items.borrow().0;
    let its = items.clone();
    let gone = move |bus: DBusConnection, _: &str| {
        let gone = its.borrow_mut().1.remove(&number);
        if let Some((item, watcher)) = gone {
            gio::bus_unwatch_name(watcher);
            tell(&bus, WENT, Some(&item));
        }
    };
    let flags = BusNameWatcherFlags::NONE;
    let watcher = gio::bus_watch_name_on_connection(bus, &item[..slash], flags, |_, _, _| {}, gone);
    let mut items = items.borrow_mut();
    items.0 += 1;
    items.1.insert(number, (item.into(), watcher));
    drop(items);
    tell(bus, CAME, Some(item));
}

fn tell(bus: &DBusConnection, signal: &str, item: Option<&str>) {
    let about: Option<Variant> = item.map(|item| (item,).to_variant());
    if let Err(e) = bus.emit_signal(None, PATH, NAME, signal, about.as_ref()) {
        eprintln!("{signal}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_says_its_name_or_its_path() {
        assert_eq!(address(":1.7", "/org/ayatana/a"), ":1.7/org/ayatana/a");
        assert_eq!(
            address(":1.7", "org.kde.StatusNotifierItem-9-1"),
            "org.kde.StatusNotifierItem-9-1/StatusNotifierItem"
        );
    }
}
