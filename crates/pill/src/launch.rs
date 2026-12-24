//! Starts other programs for the user. They continue to run when the pill ends.

use ostrobar_core::programs::{is_installed, run_succeeds};
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
    thread,
};

/// Starts a program with its arguments. It gets a systemd scope of its own, because everything in the pill's
/// scope is stopped together with the pill.
pub fn launch(program: &[&str]) {
    launch_with_input(program, None);
}

/// Starts a program and writes `input` to its stdin. Use it for anything private, because everyone on the
/// computer can read a command line.
pub fn launch_with_input(program: &[&str], input: Option<Vec<u8>>) {
    let Some(name) = program.first() else { return };
    let mut command = command_in_own_scope(name);
    command.args(&program[1..]).stdout(Stdio::null());
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    match command.spawn() {
        Ok(mut child) => {
            let name = (*name).to_owned();
            thread::spawn(move || {
                if let Some((mut stdin, input)) = child.stdin.take().zip(input)
                    && let Err(e) = stdin.write_all(&input)
                {
                    eprintln!("{name} didn't take what it was given: {e}");
                }
                child.wait()
            });
        }
        Err(e) => eprintln!("{name} can't be started: {e}"),
    }
}

/// Returns the command that starts a program in a systemd scope of its own, without the program's arguments.
/// On a system without systemd, the program is started as it is.
pub(crate) fn command_in_own_scope(program: &str) -> Command {
    if !is_installed("systemd-run") {
        return Command::new(program);
    }
    let mut command = Command::new("systemd-run");
    // The scope is named after the program only. The arguments, such as what the user searched for, would
    // otherwise end up in the system's log.
    command.args(["--user", "--scope", "--expand-environment=no", "--quiet", "--collect"]);
    command.args([&format!("--description={program}"), "--", program]);
    command
}

/// How to start a certain terminal.
struct Terminal {
    name: &'static str,
    /// The arguments that come before and after the window's class and title.
    args_before: &'static [&'static str],
    args_after: &'static [&'static str],
    /// The arguments that set the class and the title, with `{}` in place of the text. An empty one means
    /// that the terminal can't do it.
    class_option: &'static str,
    title_option: &'static str,
}

const fn new_terminal(
    name: &'static str,
    args_before: &'static [&'static str],
    args_after: &'static [&'static str],
    class_option: &'static str,
    title_option: &'static str,
) -> Terminal {
    Terminal { name, args_before, args_after, class_option, title_option }
}

/// The terminals that are tried, in order. The first one that is installed is used.
const TERMINALS: [Terminal; 11] = [
    new_terminal("xdg-terminal-exec", &[], &[], "", ""),
    new_terminal("kitty", &[], &["--"], "--class {}", "--title {}"),
    new_terminal("foot", &[], &["--"], "--app-id {}", "--title {}"),
    new_terminal("alacritty", &[], &["-e"], "--class {}", "--title {}"),
    new_terminal("wezterm", &["start"], &["--"], "--class {}", ""),
    new_terminal("ghostty", &[], &["-e"], "", "--title={}"),
    new_terminal("kgx", &[], &["--"], "", "--title={}"),
    new_terminal("gnome-terminal", &["--wait"], &["--"], "--class={}", "--title={}"),
    new_terminal("xfce4-terminal", &["--disable-server"], &["-x"], "--class={}", "--title={}"),
    new_terminal("konsole", &[], &["-e"], "", ""),
    new_terminal("xterm", &[], &["-e"], "-class {}", "-T {}"),
];
/// Used for a terminal that isn't in the list.
const UNKNOWN_TERMINAL: Terminal = new_terminal("", &[], &["-e"], "", "");
/// The terminals whose text a screen reader can read.
const READABLE_BY_ORCA: [&str; 2] = ["gnome-terminal", "xfce4-terminal"];

/// The window for a program that runs in a terminal. An empty field leaves things as the terminal has them.
#[derive(Debug, Clone, Copy, Default)]
pub struct TerminalWindow<'a> {
    /// The name of the terminal to use.
    pub terminal: &'a str,
    /// The class that the user's window rules can match.
    pub class: &'a str,
    pub title: &'a str,
    /// The text to show when the program has finished. The window then stays open until the user presses
    /// Enter.
    pub end_text: &'a str,
}

/// A shell script that runs the program, shows the text in $1 and waits for Enter.
const WAIT_FOR_ENTER_SCRIPT: &str = r#"done=$1; shift; "$@"; printf "\n%s " "$done"; read -r _"#;

/// Starts a program in a terminal window. It uses the terminal in `window`, then the one in `$TERMINAL`, and
/// then the first one that is installed. If a screen reader is running, it picks one that the screen reader
/// can read.
pub fn launch_in_terminal(program: &[&str], window: &TerminalWindow) {
    let name_from_settings = Some(window.terminal.to_owned()).filter(|name| !name.is_empty());
    let terminal_name =
        name_from_settings.or_else(|| env::var("TERMINAL").ok()).filter(|name| !name.is_empty());
    let uses_screen_reader = terminal_name.is_none() && run_succeeds(&["pgrep", "-x", "orca"]);
    let Some(command) = terminal_command(terminal_name.as_deref(), uses_screen_reader, window, is_installed)
    else {
        return eprintln!("no terminal is there: set $TERMINAL");
    };
    let mut command: Vec<_> = command.iter().map(String::as_str).collect();
    if !window.end_text.is_empty() {
        command.extend(["sh", "-c", WAIT_FOR_ENTER_SCRIPT, "sh", window.end_text]);
    }
    command.extend(program);
    launch(&command);
}

/// Returns the terminal's command, up to where the program goes.
fn terminal_command(
    terminal_name: Option<&str>,
    uses_screen_reader: bool,
    window: &TerminalWindow,
    is_installed: impl Fn(&str) -> bool,
) -> Option<Vec<String>> {
    // The name may be a path, or have arguments after it.
    let installed_program =
        terminal_name.and_then(|name| name.split_whitespace().next()).filter(|name| is_installed(name));
    let (program, terminal) = match installed_program {
        Some(program) => {
            let name = program.rsplit('/').next().unwrap_or(program);
            (program, TERMINALS.iter().find(|terminal| terminal.name == name).unwrap_or(&UNKNOWN_TERMINAL))
        }
        None => {
            let readable_terminals = TERMINALS
                .iter()
                .filter(|terminal| uses_screen_reader && READABLE_BY_ORCA.contains(&terminal.name));
            readable_terminals
                .chain(&TERMINALS)
                .find(|terminal| is_installed(terminal.name))
                .map(|terminal| (terminal.name, terminal))?
        }
    };
    let mut command = vec![program.to_owned()];
    command.extend(terminal.args_before.iter().map(|arg| (*arg).to_owned()));
    for (option, value) in [(terminal.class_option, window.class), (terminal.title_option, window.title)] {
        if !value.is_empty() {
            command.extend(option.split_whitespace().map(|word| word.replace("{}", value)));
        }
    }
    command.extend(terminal.args_after.iter().map(|arg| (*arg).to_owned()));
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_is_chosen() {
        let is_in = |installed: &'static [&str]| move |name: &str| installed.contains(&name);
        let command_text = |terminal_name: Option<&str>,
                            uses_screen_reader: bool,
                            installed: &'static [&str]| {
            terminal_command(terminal_name, uses_screen_reader, &TerminalWindow::default(), is_in(installed))
                .map(|command| command.join(" "))
        };
        assert_eq!(command_text(None, false, &["xterm", "foot"]).as_deref(), Some("foot --"));
        assert_eq!(command_text(Some("xterm"), false, &["xterm", "foot"]).as_deref(), Some("xterm -e"));
        assert_eq!(command_text(Some("/opt/st -f x"), false, &["/opt/st"]).as_deref(), Some("/opt/st -e"));
        assert_eq!(command_text(Some("gone"), false, &["kitty"]).as_deref(), Some("kitty --"));
        assert_eq!(
            command_text(None, true, &["kitty", "gnome-terminal"]).as_deref(),
            Some("gnome-terminal --wait --")
        );
        assert_eq!(command_text(None, true, &[]), None);
    }

    #[test]
    fn the_window_gets_its_class_and_title() {
        let window = TerminalWindow { class: "a-class", title: "Two words", ..TerminalWindow::default() };
        let command_for =
            |name: &str| terminal_command(Some(name), false, &window, |_| true).unwrap_or_default();
        assert_eq!(command_for("kitty"), ["kitty", "--class", "a-class", "--title", "Two words", "--"]);
        assert_eq!(command_for("wezterm"), ["wezterm", "start", "--class", "a-class", "--"]);
        assert_eq!(command_for("kgx"), ["kgx", "--title=Two words", "--"]);
        assert_eq!(command_for("st"), ["st", "-e"]);
    }
}
