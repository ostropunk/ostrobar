//! The phone, by KDE Connect's own service. All of it waits for an answer: not on the pill's own thread.

use gio::glib::{Variant, prelude::*};
use ostrobar_bus::session::Object;
use std::path::Path;

const SERVICE: &str = "org.kde.kdeconnect";
const DAEMON: Object =
    Object { service: SERVICE, path: "/modules/kdeconnect", interface: "org.kde.kdeconnect.daemon" };
const DEVICE: &str = "org.kde.kdeconnect.device";

/// What's known of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Phone {
    /// KDE Connect's id; empty: none is paired.
    pub id: String,
    pub name: String,
    pub reachable: bool,
    /// In %, while it can be reached.
    pub battery: Option<u8>,
    pub charging: bool,
}

/// `wanted`: the one with that id; empty: the first phone that's paired.
pub fn look(wanted: &str) -> Phone {
    let id = if wanted.is_empty() { first_phone() } else { Some(wanted.to_owned()) };
    let Some(id) = id.filter(|id| is_id(id)) else { return Phone::default() };
    let is = |part: &str, property: &str| about(&id, part, |its| its.get(property)).ok();
    let reachable = is("", "isReachable").and_then(|is| is.get()).unwrap_or(false);
    let battery = is("battery", "charge").and_then(|charge| charge.get::<i32>()).filter(|_| reachable);
    Phone {
        name: is("", "name").and_then(|name| name.get()).unwrap_or_default(),
        reachable,
        // (-1: it hasn't said)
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

/// Their ids, also of those that can't be reached.
pub fn devices(only_paired: bool) -> Result<Vec<String>, String> {
    let only_reachable = false;
    let all = DAEMON.call("devices", Some(&(only_reachable, only_paired).to_variant()))?;
    let all = all.try_child_get::<Vec<String>>(0).ok().flatten().unwrap_or_default();
    Ok(all.into_iter().filter(|id| is_id(id)).collect())
}

/// It becomes part of a path.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// With one of its plugins, or ("") the device itself.
pub fn about<T>(id: &str, plugin: &str, what: impl FnOnce(&Object) -> T) -> T {
    let path = format!("{}/devices/{id}", DAEMON.path);
    if plugin.is_empty() {
        return what(&Object { service: SERVICE, path: &path, interface: DEVICE });
    }
    let (path, interface) = (format!("{path}/{plugin}"), format!("{DEVICE}.{plugin}"));
    what(&Object { service: SERVICE, path: &path, interface: &interface })
}

/// Has KDE Connect look for it on the network again.
pub fn search() -> Result<(), String> {
    DAEMON.call("forceOnNetworkChange", None).map(|_| ())
}

/// What it can be asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Ring,
    /// A notification there.
    Ping(String),
    Clipboard,
    Text(String),
    /// A web page, a place, or a file here.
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
