//! Talks to the phone through KDE Connect's service. All of these functions wait for an answer, so they must
//! not run on the pill's own thread.

use gio::glib::{Variant, prelude::*};
use ostrobar_bus::session::RemoteObject;
use std::path::Path;

const SERVICE: &str = "org.kde.kdeconnect";
const DAEMON: RemoteObject =
    RemoteObject { service: SERVICE, path: "/modules/kdeconnect", interface: "org.kde.kdeconnect.daemon" };
const DEVICE_INTERFACE: &str = "org.kde.kdeconnect.device";

/// What is known about the phone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Phone {
    /// KDE Connect's id for the phone. Empty if no phone is paired.
    pub id: String,
    pub name: String,
    pub is_reachable: bool,
    /// In percent. None if the phone can't be reached or hasn't reported it.
    pub battery: Option<u8>,
    pub is_charging: bool,
}

/// Reads the state of the phone with the id `wanted_id`. If that is empty, it takes the first paired phone.
pub fn read_phone(wanted_id: &str) -> Phone {
    let id = if wanted_id.is_empty() { first_phone() } else { Some(wanted_id.to_owned()) };
    let Some(id) = id.filter(|id| is_id(id)) else { return Phone::default() };
    let read_property =
        |plugin: &str, property: &str| with_object(&id, plugin, |object| object.read_property(property)).ok();
    let is_reachable = read_property("", "isReachable").and_then(|value| value.get()).unwrap_or(false);
    let battery =
        read_property("battery", "charge").and_then(|charge| charge.get::<i32>()).filter(|_| is_reachable);
    Phone {
        name: read_property("", "name").and_then(|name| name.get()).unwrap_or_default(),
        is_reachable,
        // The value is -1 if the phone hasn't reported it.
        battery: battery.and_then(|charge| u8::try_from(charge).ok()),
        is_charging: is_reachable
            && read_property("battery", "isCharging").and_then(|value| value.get()).unwrap_or(false),
        id,
    }
}

fn first_phone() -> Option<String> {
    let is_phone = |id: &String| {
        let kind = with_object(id, "", |object| object.read_property("type"));
        kind.is_ok_and(|kind| kind.str().is_some_and(|kind| kind.contains("phone")))
    };
    device_ids(true).ok()?.into_iter().find(is_phone)
}

/// Returns the ids of the devices, including those that can't be reached.
pub fn device_ids(only_paired: bool) -> Result<Vec<String>, String> {
    let only_reachable = false;
    let answer = DAEMON.call("devices", Some(&(only_reachable, only_paired).to_variant()))?;
    let ids = answer.try_child_get::<Vec<String>>(0).ok().flatten().unwrap_or_default();
    Ok(ids.into_iter().filter(|id| is_id(id)).collect())
}

/// Whether the id is safe to use as part of a D-Bus path.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Calls `action` with the D-Bus object for one of the device's plugins, or for the device itself if `plugin`
/// is empty.
pub fn with_object<T>(id: &str, plugin: &str, action: impl FnOnce(&RemoteObject) -> T) -> T {
    let path = format!("{}/devices/{id}", DAEMON.path);
    if plugin.is_empty() {
        return action(&RemoteObject { service: SERVICE, path: &path, interface: DEVICE_INTERFACE });
    }
    let (path, interface) = (format!("{path}/{plugin}"), format!("{DEVICE_INTERFACE}.{plugin}"));
    action(&RemoteObject { service: SERVICE, path: &path, interface: &interface })
}

/// Makes KDE Connect search the network for the phone again.
pub fn search_for_devices() -> Result<(), String> {
    DAEMON.call("forceOnNetworkChange", None).map(|_| ())
}

/// What the phone can be asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneRequest {
    Ring,
    /// Show a notification on the phone.
    Notification(String),
    Clipboard,
    Text(String),
    /// Open a web page or a place, or receive a file from this computer.
    Link(String),
    Links(Vec<String>),
}

pub fn send_request(phone_id: &str, request: &PhoneRequest) -> Result<(), String> {
    let (plugin, method, argument) = match request {
        PhoneRequest::Ring => ("findmyphone", "ring", None),
        PhoneRequest::Notification(text) => ("ping", "sendPing", Some((text,).to_variant())),
        PhoneRequest::Clipboard => ("clipboard", "sendClipboard", None),
        PhoneRequest::Text(text) => ("share", "shareText", Some((text,).to_variant())),
        PhoneRequest::Link(link) => ("share", "shareUrl", Some((link,).to_variant())),
        PhoneRequest::Links(links) => ("share", "shareUrls", Some((links,).to_variant())),
    };
    with_object(phone_id, plugin, |object| object.call(method, argument.as_ref())).map(|_: Variant| ())
}

pub fn files_request(paths: &[impl AsRef<Path>]) -> PhoneRequest {
    PhoneRequest::Links(paths.iter().map(|path| ostrobar_bus::files::file_uri(path.as_ref())).collect())
}
