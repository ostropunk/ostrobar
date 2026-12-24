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
    launch_with(program, None);
}

/// Starts a program and writes `input` to its stdin. Use it for anything private, because everyone on the
/// computer can read a command line.
pub fn launch_with(program: &[&str], input: Option<Vec<u8>>) {
    let Some(name) = program.first() else { return };
    let mut command = in_own_scope(name);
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
pub(crate) fn in_own_scope(program: &str) -> Command {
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
    start: &'static [&'static str],
    end: &'static [&'static str],
    /// The arguments that set the class and the title, with `{}` in place of the text. An empty one means
    /// that the terminal can't do it.
    class: &'static str,
    title: &'static str,
}

const fn terminal(
    name: &'static str,
    start: &'static [&'static str],
    end: &'static [&'static str],
    class: &'static str,
    title: &'static str,
) -> Terminal {
    Terminal { name, start, end, class, title }
}

/// The terminals that are tried, in order. The first one that is installed is used.
const TERMINALS: [Terminal; 11] = [
    terminal("xdg-terminal-exec", &[], &[], "", ""),
    terminal("kitty", &[], &["--"], "--class {}", "--title {}"),
    terminal("foot", &[], &["--"], "--app-id {}", "--title {}"),
    terminal("alacritty", &[], &["-e"], "--class {}", "--title {}"),
    terminal("wezterm", &["start"], &["--"], "--class {}", ""),
    terminal("ghostty", &[], &["-e"], "", "--title={}"),
    terminal("kgx", &[], &["--"], "", "--title={}"),
    terminal("gnome-terminal", &["--wait"], &["--"], "--class={}", "--title={}"),
    terminal("xfce4-terminal", &["--disable-server"], &["-x"], "--class={}", "--title={}"),
    terminal("konsole", &[], &["-e"], "", ""),
    terminal("xterm", &[], &["-e"], "-class {}", "-T {}"),
];
/// Used for a terminal that isn't in the list.
const UNKNOWN_TERMINAL: Terminal = terminal("", &[], &["-e"], "", "");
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
const WAIT_FOR_ENTER: &str = r#"done=$1; shift; "$@"; printf "\n%s " "$done"; read -r _"#;

/// Starts a program in a terminal window. It uses the terminal in `window`, then the one in `$TERMINAL`, and
/// then the first one that is installed. If a screen reader is running, it picks one that the screen reader
/// can read.
pub fn launch_in_terminal(program: &[&str], window: &TerminalWindow) {
    let from_settings = Some(window.terminal.to_owned()).filter(|name| !name.is_empty());
    let wanted = from_settings.or_else(|| env::var("TERMINAL").ok()).filter(|name| !name.is_empty());
    let uses_screen_reader = wanted.is_none() && run_succeeds(&["pgrep", "-x", "orca"]);
    let Some(command) = terminal_command(wanted.as_deref(), uses_screen_reader, window, is_installed) else {
        return eprintln!("no terminal is there: set $TERMINAL");
    };
    let mut command: Vec<_> = command.iter().map(String::as_str).collect();
    if !window.end_text.is_empty() {
        command.extend(["sh", "-c", WAIT_FOR_ENTER, "sh", window.end_text]);
    }
    command.extend(program);
    launch(&command);
}

/// Returns the terminal's command, up to where the program goes.
fn terminal_command(
    wanted: Option<&str>,
    uses_screen_reader: bool,
    window: &TerminalWindow,
    is_installed: impl Fn(&str) -> bool,
) -> Option<Vec<String>> {
    // The name may be a path, or have arguments after it.
    let wanted = wanted.and_then(|name| name.split_whitespace().next()).filter(|name| is_installed(name));
    let (program, terminal) = match wanted {
        Some(wanted) => {
            let name = wanted.rsplit('/').next().unwrap_or(wanted);
            (wanted, TERMINALS.iter().find(|one| one.name == name).unwrap_or(&UNKNOWN_TERMINAL))
        }
        None => {
            let readable =
                TERMINALS.iter().filter(|one| uses_screen_reader && READABLE_BY_ORCA.contains(&one.name));
            readable.chain(&TERMINALS).find(|one| is_installed(one.name)).map(|one| (one.name, one))?
        }
    };
    let mut command = vec![program.to_owned()];
    command.extend(terminal.start.iter().map(|one| (*one).to_owned()));
    for (option, value) in [(terminal.class, window.class), (terminal.title, window.title)] {
        if !value.is_empty() {
            command.extend(option.split_whitespace().map(|word| word.replace("{}", value)));
        }
    }
    command.extend(terminal.end.iter().map(|one| (*one).to_owned()));
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_terminal() {
        let with = |there: &'static [&str]| move |name: &str| there.contains(&name);
        let of = |wanted: Option<&str>, reader: bool, there: &'static [&str]| {
            terminal_command(wanted, reader, &TerminalWindow::default(), with(there)).map(|all| all.join(" "))
        };
        assert_eq!(of(None, false, &["xterm", "foot"]).as_deref(), Some("foot --"));
        assert_eq!(of(Some("xterm"), false, &["xterm", "foot"]).as_deref(), Some("xterm -e"));
        assert_eq!(of(Some("/opt/st -f x"), false, &["/opt/st"]).as_deref(), Some("/opt/st -e"));
        assert_eq!(of(Some("gone"), false, &["kitty"]).as_deref(), Some("kitty --"));
        assert_eq!(of(None, true, &["kitty", "gnome-terminal"]).as_deref(), Some("gnome-terminal --wait --"));
        assert_eq!(of(None, true, &[]), None);
    }

    #[test]
    fn its_window() {
        let window = TerminalWindow { class: "a-class", title: "Two words", ..TerminalWindow::default() };
        let of = |name: &str| terminal_command(Some(name), false, &window, |_| true).unwrap_or_default();
        assert_eq!(of("kitty"), ["kitty", "--class", "a-class", "--title", "Two words", "--"]);
        assert_eq!(of("wezterm"), ["wezterm", "start", "--class", "a-class", "--"]);
        assert_eq!(of("kgx"), ["kgx", "--title=Two words", "--"]);
        assert_eq!(of("st"), ["st", "-e"]);
    }
}
