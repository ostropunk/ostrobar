//! Handles commands from outside, `ostrobar <target> <function> [arguments]`. They use a method on the
//! session bus, so there can be an answer, and the bar doesn't need a socket of its own.

use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;

const BUS_NAME: &str = "io.github.ostropunk.Ostrobar";
const OBJECT_PATH: &str = "/io/github/ostropunk/Ostrobar/Bar";
const INTERFACE_XML: &str = "<node><interface name='io.github.ostropunk.Ostrobar.Bar'><method name='Call'>
    <arg name='words' type='as' direction='in'/><arg name='ok' type='b' direction='out'/>
    <arg name='text' type='s' direction='out'/></method></interface></node>";
/// How long to wait for the bar's answer, in ms. This is longer than a pill has to answer.
const ANSWER_TIME_LIMIT_MS: i32 = 15_000;
/// The same for commands where the user may have to unlock the keyring, perhaps more than once.
const KEYRING_TIME_LIMIT_MS: i32 = 400_000;

/// The bar's own commands: the target, the function, and the arguments it takes.
pub const BAR_COMMANDS: [(&str, &str, &str); 34] = [
    ("bar", "toggleKeyboard", ""),
    ("bar", "focusPill", "<pill>"),
    ("bar", "pills", ""),
    ("bar", "restart", ""),
    ("config", "problems", ""),
    ("config", "open", ""),
    ("automations", "now", ""),
    ("nightLight", "toggle", ""),
    ("nightLight", "setPause", "true | false"),
    ("nightLight", "pauseState", ""),
    ("mode", "get", ""),
    ("mode", "set", "<name> | off | auto"),
    ("mode", "toggle", "[name]"),
    ("theme", "get", ""),
    ("theme", "set", "<scheme>/<variant> or <scheme>"),
    ("theme", "light", ""),
    ("theme", "dark", ""),
    ("theme", "toggle", ""),
    ("lens", "get", ""),
    ("lens", "toggle", ""),
    ("lens", "on", ""),
    ("lens", "off", ""),
    ("lens", "zoomIn", ""),
    ("lens", "zoomOut", ""),
    ("lang", "get", ""),
    ("lang", "set", "<code>"),
    ("location", "get", ""),
    ("location", "set", "<name> <lat> <lon>"),
    ("location", "getHome", ""),
    ("location", "setHome", "<name> <lat> <lon>"),
    ("location", "clearHome", ""),
    ("location", "setAtHome", "true | false"),
    ("share", "receivers", ""),
    ("share", "send", "<type> <data> [label]"),
];

/// What a command returns: a text, or why it failed.
pub type CommandResult = Result<String, String>;
/// Called with the result of a command once it is there.
pub type ResultHandler = Box<dyn FnOnce(CommandResult)>;

/// Takes commands for as long as the bar runs, and passes them to `run_command`.
pub fn serve_commands(
    bus: &gio::DBusConnection,
    run_command: impl Fn(Vec<String>, ResultHandler) + 'static,
) -> Result<(), glib::Error> {
    let node = gio::DBusNodeInfo::for_xml(INTERFACE_XML)?;
    let Some(interface) = node.lookup_interface("io.github.ostropunk.Ostrobar.Bar") else { return Ok(()) };
    let registration =
        bus.register_object(OBJECT_PATH, &interface).method_call(move |_, _, _, _, _, words, invocation| {
            let words = words.child_value(0).get::<Vec<String>>().unwrap_or_default();
            let send_result = move |result: CommandResult| {
                let (ok, text) = match result {
                    Ok(text) => (true, text),
                    Err(text) => (false, text),
                };
                invocation.return_value(Some(&(ok, text).to_variant()));
            };
            run_command(words, Box::new(send_result));
        });
    registration.build().map(|_| ())
}

/// Sends a command to the bar that is running, and prints its answer.
pub fn send_command(words: &[String]) -> glib::ExitCode {
    let no_cancellable = gio::Cancellable::NONE;
    let time_limit_ms = if words.first().is_some_and(|w| w == "location") {
        KEYRING_TIME_LIMIT_MS
    } else {
        ANSWER_TIME_LIMIT_MS
    };
    let answer = gio::bus_get_sync(gio::BusType::Session, no_cancellable).and_then(|bus| {
        let interface = "io.github.ostropunk.Ostrobar.Bar";
        let flags = gio::DBusCallFlags::NO_AUTO_START;
        bus.call_sync(
            Some(BUS_NAME),
            OBJECT_PATH,
            interface,
            "Call",
            Some(&(words,).to_variant()),
            None,
            flags,
            time_limit_ms,
            no_cancellable,
        )
    });
    match answer.map(|v| v.get::<(bool, String)>()) {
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
        Err(e) if e.matches(gio::IOErrorEnum::TimedOut) || e.matches(gio::DBusError::NoReply) => {
            // The bar may still do what it was asked to.
            eprintln!("ostrobar: the bar didn't answer in {} seconds", time_limit_ms / 1_000);
            glib::ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("ostrobar: the bar can't be asked: {}", e.message());
            glib::ExitCode::FAILURE
        }
    }
}
