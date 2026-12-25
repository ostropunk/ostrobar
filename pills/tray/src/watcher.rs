//! The list where the apps register their tray icons, `org.kde.StatusNotifierWatcher`. Only one program on
//! the desktop can have this name. This pill takes it if no other program has it.

use gio::{BusNameOwnerFlags, BusNameWatcherFlags, DBusConnection, DBusNodeInfo, WatcherId, glib};
use glib::{Variant, prelude::*};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

pub const NAME: &str = "org.kde.StatusNotifierWatcher";
pub const PATH: &str = "/StatusNotifierWatcher";
pub const ITEMS_PROPERTY: &str = "RegisteredStatusNotifierItems";
pub const ITEM_ADDED_SIGNAL: &str = "StatusNotifierItemRegistered";
pub const ITEM_REMOVED_SIGNAL: &str = "StatusNotifierItemUnregistered";

const INTERFACE_XML: &str = r#"<node><interface name="org.kde.StatusNotifierWatcher">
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
type RegisteredItems = Rc<RefCell<(u64, BTreeMap<u64, (String, WatcherId)>)>>;

/// Offers the list on the bus. If another program has the name, this one waits for it, for as long as the
/// connection lasts.
pub fn start_watcher(bus: &DBusConnection) -> Result<(), glib::Error> {
    let node_info = DBusNodeInfo::for_xml(INTERFACE_XML)?;
    let Some(interface) = node_info.lookup_interface(NAME) else { return Ok(()) };
    let items = RegisteredItems::default();
    let items_clone = items.clone();
    bus.register_object(PATH, &interface)
        .method_call(move |bus, sender, _, _, method, parameters, invocation| {
            let Some((name,)) = parameters.get::<(String,)>() else {
                return invocation.return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "a name?");
            };
            if method == "RegisterStatusNotifierItem" {
                add_item(&bus, &items_clone, &item_address(sender.unwrap_or_default(), &name));
            } else {
                emit_signal(&bus, "StatusNotifierHostRegistered", None);
            }
            invocation.return_value(None);
        })
        .property(move |_, _, _, _, property| match property {
            ITEMS_PROPERTY => {
                items.borrow().1.values().map(|(item, _)| item.clone()).collect::<Vec<_>>().to_variant()
            }
            "ProtocolVersion" => 0_i32.to_variant(),
            _ => true.to_variant(),
        })
        .build()?;
    gio::bus_own_name_on_connection(bus, NAME, BusNameOwnerFlags::NONE, |_, _| {}, |_, _| {});
    Ok(())
}

/// Returns the icon's service and path as one text. An app registers either the name of its service or the
/// path of its icon.
fn item_address(sender: &str, registered_as: &str) -> String {
    if registered_as.starts_with('/') {
        format!("{sender}{registered_as}")
    } else {
        format!("{registered_as}/StatusNotifierItem")
    }
}

fn add_item(bus: &DBusConnection, items: &RegisteredItems, address: &str) {
    if items.borrow().1.values().any(|(other_address, _)| other_address == address) {
        return;
    }
    let Some(slash) = address.find('/') else { return };
    let number = items.borrow().0;
    let items_clone = items.clone();
    let on_name_lost = move |bus: DBusConnection, _: &str| {
        let removed_item = items_clone.borrow_mut().1.remove(&number);
        if let Some((address, watcher)) = removed_item {
            gio::bus_unwatch_name(watcher);
            emit_signal(&bus, ITEM_REMOVED_SIGNAL, Some(&address));
        }
    };
    let flags = BusNameWatcherFlags::NONE;
    let watcher =
        gio::bus_watch_name_on_connection(bus, &address[..slash], flags, |_, _, _| {}, on_name_lost);
    let mut items = items.borrow_mut();
    items.0 += 1;
    items.1.insert(number, (address.into(), watcher));
    drop(items);
    emit_signal(bus, ITEM_ADDED_SIGNAL, Some(address));
}

fn emit_signal(bus: &DBusConnection, signal: &str, item: Option<&str>) {
    let parameters: Option<Variant> = item.map(|item| (item,).to_variant());
    if let Err(e) = bus.emit_signal(None, PATH, NAME, signal, parameters.as_ref()) {
        eprintln!("{signal}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_says_its_name_or_its_path() {
        assert_eq!(item_address(":1.7", "/org/ayatana/a"), ":1.7/org/ayatana/a");
        assert_eq!(
            item_address(":1.7", "org.kde.StatusNotifierItem-9-1"),
            "org.kde.StatusNotifierItem-9-1/StatusNotifierItem"
        );
    }
}
