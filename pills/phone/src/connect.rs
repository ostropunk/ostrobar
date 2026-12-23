//! Talks to the phone through KDE Connect's service. All of these functions wait for an answer, so they must
//! not run on the pill's own thread.

use gio::glib::{Variant, prelude::*};
use ostrobar_bus::session::Object;
use std::path::Path;

const SERVICE: &str = "org.kde.kdeconnect";
const DAEMON: Object =
    Object { service: SERVICE, path: "/modules/kdeconnect", interface: "org.kde.kdeconnect.daemon" };
const DEVICE: &str = "org.kde.kdeconnect.device";

/// What is known about the phone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Phone {
    /// KDE Connect's id for the phone. Empty if no phone is paired.
    pub id: String,
    pub name: String,
    pub reachable: bool,
    /// In percent. None if the phone can't be reached or hasn't reported it.
    pub battery: Option<u8>,
    pub charging: bool,
}

/// Reads the state of the phone with the id `wanted`. If that is empty, it takes the first paired phone.
pub fn look(wanted: &str) -> Phone {
    let id = if wanted.is_empty() { first_phone() } else { Some(wanted.to_owned()) };
    let Some(id) = id.filter(|id| is_id(id)) else { return Phone::default() };
    let is = |part: &str, property: &str| about(&id, part, |its| its.get(property)).ok();
    let reachable = is("", "isReachable").and_then(|is| is.get()).unwrap_or(false);
    let battery = is("battery", "charge").and_then(|charge| charge.get::<i32>()).filter(|_| reachable);
    Phone {
        name: is("", "name").and_then(|name| name.get()).unwrap_or_default(),
        reachable,
        // The value is -1 if the phone hasn't reported it.
        battery: battery.and_then(|charge| u8::try_from(charge).ok()),
        charging: reachable && is("battery", "isCharging").and_then(|is| is.get()).unwrap_or(false),
        id,
    }
}

fn first_phone() -> Option<String> {
    let is_phone = |id: &String| {
        let kind = about(id, "", |its| its.get("type"));
        kind.is_ok_and(|kind| kind.str().is_some_and(|kind| kind.contains("phone")))
    };
    devices(true).ok()?.into_iter().find(is_phone)
}

/// Returns the ids of the devices, including those that can't be reached.
pub fn devices(only_paired: bool) -> Result<Vec<String>, String> {
    let only_reachable = false;
    let all = DAEMON.call("devices", Some(&(only_reachable, only_paired).to_variant()))?;
    let all = all.try_child_get::<Vec<String>>(0).ok().flatten().unwrap_or_default();
    Ok(all.into_iter().filter(|id| is_id(id)).collect())
}

/// Whether the id is safe to use as part of a D-Bus path.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Calls `what` with the D-Bus object for one of the device's plugins, or for the device itself if `plugin`
/// is empty.
pub fn about<T>(id: &str, plugin: &str, what: impl FnOnce(&Object) -> T) -> T {
    let path = format!("{}/devices/{id}", DAEMON.path);
    if plugin.is_empty() {
        return what(&Object { service: SERVICE, path: &path, interface: DEVICE });
    }
    let (path, interface) = (format!("{path}/{plugin}"), format!("{DEVICE}.{plugin}"));
    what(&Object { service: SERVICE, path: &path, interface: &interface })
}

/// Makes KDE Connect search the network for the phone again.
pub fn search() -> Result<(), String> {
    DAEMON.call("forceOnNetworkChange", None).map(|_| ())
}

/// What the phone can be asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Ring,
    /// Show a notification on the phone.
    Ping(String),
    Clipboard,
    Text(String),
    /// Open a web page or a place, or receive a file from this computer.
    Link(String),
    Links(Vec<String>),
}

pub fn ask(id: &str, what: &Ask) -> Result<(), String> {
    let (plugin, method, about_it) = match what {
        Ask::Ring => ("findmyphone", "ring", None),
        Ask::Ping(text) => ("ping", "sendPing", Some((text,).to_variant())),
        Ask::Clipboard => ("clipboard", "sendClipboard", None),
        Ask::Text(text) => ("share", "shareText", Some((text,).to_variant())),
        Ask::Link(link) => ("share", "shareUrl", Some((link,).to_variant())),
        Ask::Links(links) => ("share", "shareUrls", Some((links,).to_variant())),
    };
    about(id, plugin, |its| its.call(method, about_it.as_ref())).map(|_: Variant| ())
}

pub fn files(paths: &[impl AsRef<Path>]) -> Ask {
    Ask::Links(paths.iter().map(|path| ostrobar_bus::files::link(path.as_ref())).collect())
}
