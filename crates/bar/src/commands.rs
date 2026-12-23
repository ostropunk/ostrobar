//! Handles commands from outside, `ostrobar <target> <function> [arguments]`. They use a method on the
//! session bus, so there can be an answer, and the bar doesn't need a socket of its own.

use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;

const NAME: &str = "io.github.ostropunk.Ostrobar";
const PATH: &str = "/io/github/ostropunk/Ostrobar/Bar";
const INTERFACE: &str = "<node><interface name='io.github.ostropunk.Ostrobar.Bar'><method name='Call'>
    <arg name='words' type='as' direction='in'/><arg name='ok' type='b' direction='out'/>
    <arg name='text' type='s' direction='out'/></method></interface></node>";
/// How long to wait for the bar's answer, in ms. This is longer than a pill has to answer.
const PATIENCE: i32 = 15_000;
/// The same for commands where the user may have to unlock the keyring, perhaps more than once.
const LONG_PATIENCE: i32 = 400_000;

/// The bar's own commands: the target, the function, and the arguments it takes.
pub const OWN: [(&str, &str, &str); 34] = [
    ("bar", "nav", ""),
    ("bar", "navTo", "<pill>"),
    ("bar", "pills", ""),
    ("bar", "restart", ""),
    ("config", "problems", ""),
    ("config", "open", ""),
    ("automations", "now", ""),
    ("automations", "pause", ""),
    ("automations", "setPause", "true | false"),
    ("automations", "pauseState", ""),
    ("mode", "get", ""),
    ("mode", "set", "<name> | off | auto"),
    ("mode", "toggle", "[name]"),
    ("theme", "get", ""),
    ("theme", "set", "<scheme>/<variant> or <scheme>"),
    ("theme", "light", ""),
    ("theme", "dark", ""),
    ("theme", "toggle", ""),
    ("lens", "state", ""),
    ("lens", "toggle", ""),
    ("lens", "on", ""),
    ("lens", "off", ""),
    ("lens", "in", ""),
    ("lens", "out", ""),
    ("lang", "get", ""),
    ("lang", "set", "<code>"),
    ("location", "get", ""),
    ("location", "set", "<name> <lat> <lon>"),
    ("location", "home", ""),
    ("location", "setHome", "<name> <lat> <lon>"),
    ("location", "clearHome", ""),
    ("location", "atHome", "true | false"),
    ("share", "catalog", ""),
    ("share", "send", "<type> <data> [label]"),
];

/// What a command returns: a text, or why it failed.
pub type Given = Result<String, String>;
/// Called with the result of a command once it is there.
pub type Answer = Box<dyn FnOnce(Given)>;

/// Takes commands for as long as the bar runs, and passes them to `heard`.
pub fn serve(
    bus: &gio::DBusConnection,
    heard: impl Fn(Vec<String>, Answer) + 'static,
) -> Result<(), glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(INTERFACE)?;
    let Some(interface) = node.lookup_interface("io.github.ostropunk.Ostrobar.Bar") else { return Ok(()) };
    let taken = bus.register_object(PATH, &interface).method_call(move |_, _, _, _, _, words, invocation| {
        let words = words.child_value(0).get::<Vec<String>>().unwrap_or_default();
        let answer = move |given: Given| {
            let (ok, text) = match given {
                Ok(text) => (true, text),
                Err(text) => (false, text),
            };
            invocation.return_value(Some(&(ok, text).to_variant()));
        };
        heard(words, Box::new(answer));
    });
    taken.build().map(|_| ())
}

/// Sends a command to the bar that is running, and prints its answer.
pub fn give(words: &[String]) -> glib::ExitCode {
    let none = gio::Cancellable::NONE;
    let patience = if words.first().is_some_and(|w| w == "location") { LONG_PATIENCE } else { PATIENCE };
    let given = gio::bus_get_sync(gio::BusType::Session, none).and_then(|bus| {
        let interface = "io.github.ostropunk.Ostrobar.Bar";
        let flags = gio::DBusCallFlags::NO_AUTO_START;
        bus.call_sync(
            Some(NAME),
            PATH,
            interface,
            "Call",
            Some(&(words,).to_variant()),
            None,
            flags,
            patience,
            none,
        )
    });
    match given.map(|v| v.get::<(bool, String)>()) {
        Ok(Some((ok, text))) => {
            match ok {
                true if text.is_empty() => {}
                true => println!("{text}"),
                false => eprintln!("ostrobar: {text}"),
            }
            if ok { glib::ExitCode::SUCCESS } else { glib::ExitCode::FAILURE }
        }
        Ok(None) => glib::ExitCode::FAILURE,
        Err(e) if e.matches(gio::DBusError::ServiceUnknown) || e.matches(gio::DBusError::NameHasNoOwner) => {
            eprintln!("ostrobar: the bar isn't running");
            glib::ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ostrobar: the bar can't be asked: {}", e.message());
            glib::ExitCode::FAILURE
        }
    }
}
