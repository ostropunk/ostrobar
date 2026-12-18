//! Other programs, for the user: they live on without the pill.

use std::{
    env,
    io::Write,
    path::Path,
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
    command.args(["--user", "--scope", "--quiet", "--collect", &format!("--description={name}"), "--"]);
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

/// Those a terminal's looked for among, the first that's there, and what goes before the program in each.
const TERMINALS: [(&str, &[&str]); 11] = [
    ("xdg-terminal-exec", &[]),
    ("kitty", &["--"]),
    ("foot", &["--"]),
    ("alacritty", &["-e"]),
    ("wezterm", &["start", "--"]),
    ("ghostty", &["-e"]),
    ("kgx", &["--"]),
    ("gnome-terminal", &["--wait", "--"]),
    ("xfce4-terminal", &["--disable-server", "-x"]),
    ("konsole", &["-e"]),
    ("xterm", &["-e"]),
];
/// Those a screen reader can read.
const READ: [&str; 2] = ["gnome-terminal", "xfce4-terminal"];

/// Starts a program in a terminal's window: `$TERMINAL`, else the first one there is. With Orca running, one it can read.
pub fn launch_in_terminal(program: &[&str]) {
    let wanted = env::var("TERMINAL").ok().filter(|name| !name.is_empty());
    let reader = wanted.is_none() && runs("orca");
    let Some(mut command) = terminal(wanted.as_deref(), reader, there) else {
        return eprintln!("no terminal is there: set $TERMINAL");
    };
    command.extend(program);
    launch(&command);
}

fn terminal(wanted: Option<&str>, reader: bool, there: impl Fn(&str) -> bool) -> Option<Vec<&str>> {
    // (it may come with arguments, or a path)
    let wanted = wanted.and_then(|name| name.split_whitespace().next()).filter(|name| there(name));
    if let Some(wanted) = wanted {
        let name = wanted.rsplit('/').next().unwrap_or(wanted);
        let before = TERMINALS.iter().find(|(one, _)| *one == name).map_or(&["-e"][..], |(_, before)| before);
        return Some([&[wanted], before].concat());
    }
    let readable = TERMINALS.iter().filter(|(name, _)| reader && READ.contains(name));
    let (name, before) = readable.chain(&TERMINALS).find(|(name, _)| there(name))?;
    Some([&[*name], *before].concat())
}

fn there(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    env::var_os("PATH").is_some_and(|all| env::split_paths(&all).any(|folder| folder.join(program).is_file()))
}

fn runs(program: &str) -> bool {
    Command::new("pgrep").args(["-x", program]).stdout(Stdio::null()).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_terminal() {
        let with = |there: &'static [&str]| move |name: &str| there.contains(&name);
        assert_eq!(terminal(None, false, with(&["xterm", "foot"])), Some(vec!["foot", "--"]));
        assert_eq!(terminal(Some("xterm"), false, with(&["xterm", "foot"])), Some(vec!["xterm", "-e"]));
        assert_eq!(terminal(Some("/opt/st -f x"), false, with(&["/opt/st"])), Some(vec!["/opt/st", "-e"]));
        assert_eq!(terminal(Some("gone"), false, with(&["kitty"])), Some(vec!["kitty", "--"]));
        let both = with(&["kitty", "gnome-terminal"]);
        assert_eq!(terminal(None, true, both), Some(vec!["gnome-terminal", "--wait", "--"]));
        assert_eq!(terminal(None, true, with(&[])), None);
    }
}
