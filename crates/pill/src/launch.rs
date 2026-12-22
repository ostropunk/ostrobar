//! Other programs, for the user: they live on without the pill.

use ostrobar_core::programs::{is_installed, succeeds};
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
    thread,
};

/// Starts one, with its arguments. (In a scope of its own: a pill's ends all that's in it.)
pub fn launch(program: &[&str]) {
    launch_with(program, None);
}

/// The same, given something to read: not on a command line, which anyone on the computer can read.
pub fn launch_with(program: &[&str], input: Option<Vec<u8>>) {
    let Some(name) = program.first() else { return };
    let mut command = Command::new("systemd-run");
    // (by its name alone: the arguments, such as what's searched for, would end up in the system's log)
    command.args(["--user", "--scope", "--expand-environment=no", "--quiet", "--collect"]);
    command.args([&format!("--description={name}"), "--"]);
    command.args(program).stdout(Stdio::null());
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    match command.spawn() {
        Ok(mut child) => {
            let name = (*name).to_owned();
            thread::spawn(move || {
                if let Some((mut to, input)) = child.stdin.take().zip(input)
                    && let Err(e) = to.write_all(&input)
                {
                    eprintln!("{name} didn't take what it was given: {e}");
                }
                child.wait()
            });
        }
        Err(e) => eprintln!("{name} can't be started: {e}"),
    }
}

/// How a terminal is started.
struct Terminal {
    name: &'static str,
    /// Its arguments before and after its window's class and title.
    start: &'static [&'static str],
    end: &'static [&'static str],
    /// How it's given those two, where {} is; empty: it can't be.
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

/// The first that's there is used.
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
/// One that isn't among them.
const ANOTHER: Terminal = terminal("", &[], &["-e"], "", "");
/// Those a screen reader can read.
const READ: [&str; 2] = ["gnome-terminal", "xfce4-terminal"];

/// The window a program gets in a terminal; what's empty is as it would be anyway.
#[derive(Debug, Clone, Copy, Default)]
pub struct TerminalWindow<'a> {
    /// Which terminal.
    pub terminal: &'a str,
    /// For the user's window rules.
    pub class: &'a str,
    pub title: &'a str,
    /// Said when the program is done: the window then waits for Enter.
    pub done: &'a str,
}

/// Runs the program, and waits: $1 says so.
const HOLD: &str = r#"done=$1; shift; "$@"; printf "\n%s " "$done"; read -r _"#;

/// Starts a program in a terminal's window: the one that's said, else `$TERMINAL`, else the first one there is. With Orca
/// running, one it can read.
pub fn launch_in_terminal(program: &[&str], window: &TerminalWindow) {
    let own = Some(window.terminal.to_owned()).filter(|name| !name.is_empty());
    let wanted = own.or_else(|| env::var("TERMINAL").ok()).filter(|name| !name.is_empty());
    let reader = wanted.is_none() && succeeds(&["pgrep", "-x", "orca"]);
    let Some(command) = in_terminal(wanted.as_deref(), reader, window, is_installed) else {
        return eprintln!("no terminal is there: set $TERMINAL");
    };
    let mut command: Vec<_> = command.iter().map(String::as_str).collect();
    if !window.done.is_empty() {
        command.extend(["sh", "-c", HOLD, "sh", window.done]);
    }
    command.extend(program);
    launch(&command);
}

/// The command, up to the program.
fn in_terminal(
    wanted: Option<&str>,
    reader: bool,
    window: &TerminalWindow,
    there: impl Fn(&str) -> bool,
) -> Option<Vec<String>> {
    // (it may come with arguments, or a path)
    let wanted = wanted.and_then(|name| name.split_whitespace().next()).filter(|name| there(name));
    let (program, its) = match wanted {
        Some(wanted) => {
            let name = wanted.rsplit('/').next().unwrap_or(wanted);
            (wanted, TERMINALS.iter().find(|one| one.name == name).unwrap_or(&ANOTHER))
        }
        None => {
            let readable = TERMINALS.iter().filter(|one| reader && READ.contains(&one.name));
            readable.chain(&TERMINALS).find(|one| there(one.name)).map(|one| (one.name, one))?
        }
    };
    let mut command = vec![program.to_owned()];
    command.extend(its.start.iter().map(|one| (*one).to_owned()));
    for (how, what) in [(its.class, window.class), (its.title, window.title)] {
        if !what.is_empty() {
            command.extend(how.split_whitespace().map(|word| word.replace("{}", what)));
        }
    }
    command.extend(its.end.iter().map(|one| (*one).to_owned()));
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_terminal() {
        let with = |there: &'static [&str]| move |name: &str| there.contains(&name);
        let of = |wanted: Option<&str>, reader: bool, there: &'static [&str]| {
            in_terminal(wanted, reader, &TerminalWindow::default(), with(there)).map(|all| all.join(" "))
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
        let of = |name: &str| in_terminal(Some(name), false, &window, |_| true).unwrap_or_default();
        assert_eq!(of("kitty"), ["kitty", "--class", "a-class", "--title", "Two words", "--"]);
        assert_eq!(of("wezterm"), ["wezterm", "start", "--class", "a-class", "--"]);
        assert_eq!(of("kgx"), ["kgx", "--title=Two words", "--"]);
        assert_eq!(of("st"), ["st", "-e"]);
    }
}
