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
    let answer = gio::bus_get_sync(gio::BusType::Session, no_cancellable)
        .and_then(|bus| call_bar(&bus, Some(BUS_NAME), words, time_limit_ms));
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
        Err(e) => {
            eprintln!("ostrobar: {}", describe_call_error(&e, time_limit_ms));
            glib::ExitCode::FAILURE
        }
    }
}

/// Sends a command to the bar and waits for its answer, but no longer than `time_limit_ms`.
fn call_bar(
    connection: &gio::DBusConnection,
    bus_name: Option<&str>,
    words: &[String],
    time_limit_ms: i32,
) -> Result<glib::Variant, glib::Error> {
    connection.call_sync(
        bus_name,
        OBJECT_PATH,
        "io.github.ostropunk.Ostrobar.Bar",
        "Call",
        Some(&(words,).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        time_limit_ms,
        gio::Cancellable::NONE,
    )
}

fn describe_call_error(error: &glib::Error, time_limit_ms: i32) -> String {
    if error.matches(gio::DBusError::ServiceUnknown) || error.matches(gio::DBusError::NameHasNoOwner) {
        "the bar isn't running".into()
    } else if error.matches(gio::IOErrorEnum::TimedOut) || error.matches(gio::DBusError::NoReply) {
        // The bar may still do what it was asked to.
        format!("the bar didn't answer in {} seconds", time_limit_ms / 1_000)
    } else {
        format!("the bar can't be asked: {}", error.message())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    #[test]
    fn a_bar_that_is_too_slow_isnt_called_impossible_to_ask() {
        // The other end of the connection is there, but never answers.
        let (own_end, _silent_end) = UnixStream::pair().expect("a connection");
        let socket = gio::Socket::from_fd(own_end.into()).expect("a socket");
        let flags = gio::DBusConnectionFlags::NONE;
        let connection = gio::DBusConnection::new_sync(
            &socket.connection_factory_create_connection(),
            None,
            flags,
            None,
            gio::Cancellable::NONE,
        )
        .expect("a bus of its own");
        let error = call_bar(&connection, None, &["clock".into()], 100).expect_err("no answer");
        assert_eq!(describe_call_error(&error, 30_000), "the bar didn't answer in 30 seconds");
        let error = glib::Error::new(gio::DBusError::ServiceUnknown, "nobody");
        assert_eq!(describe_call_error(&error, 30_000), "the bar isn't running");
        let error = glib::Error::new(gio::DBusError::AccessDenied, "not you");
        assert_eq!(describe_call_error(&error, 30_000), "the bar can't be asked: not you");
    }
}
