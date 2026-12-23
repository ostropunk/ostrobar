//! Refuses commands that nobody should be able to run by a slip of the finger: those that erase a disk or a
//! home folder, and those that need root.
//!
//! This only looks at the text of the command, so it prevents accidents but isn't a security barrier. It
//! can't see what a script does. `sudo` inside a script still doesn't work, because of how `main.rs` runs the
//! commands.

/// Programs that do nothing but run another program as root, or edit a file as root.
const ROOT: [&str; 6] = ["sudo", "su", "doas", "pkexec", "run0", "sudoedit"];
/// Programs that change disks and partitions.
const DISKS: [&str; 11] = [
    "dd",
    "wipefs",
    "blkdiscard",
    "fdisk",
    "sfdisk",
    "cfdisk",
    "sgdisk",
    "gdisk",
    "parted",
    "cryptsetup",
    "shred",
];
/// Words that can come before the program that is really run, such as `env` and `then`.
const BEFORE: [&str; 21] = [
    "env",
    "nice",
    "ionice",
    "nohup",
    "setsid",
    "exec",
    "command",
    "time",
    "timeout",
    "xargs",
    "stdbuf",
    "systemd-run",
    "uwsm",
    "app",
    "if",
    "then",
    "else",
    "do",
    "while",
    "until",
    "!",
];
const SHELLS: [&str; 7] = ["sh", "bash", "dash", "zsh", "fish", "ksh", "eval"];
const LOADERS: [&str; 2] = ["curl", "wget"];
/// If `find` has one of these options, it only selects some of the files.
const FILTERS: [&str; 14] = [
    "-name", "-iname", "-path", "-ipath", "-regex", "-iregex", "-mtime", "-mmin", "-atime", "-ctime",
    "-newer", "-size", "-user", "-empty",
];

/// Returns the part of the command line that must not be run, or None if the line is fine.
pub fn refuses(line: &str) -> Option<String> {
    if line.replace(char::is_whitespace, "").contains(":(){:|:&") {
        return Some(line.to_owned());
    }
    split(line).iter().find_map(|command| {
        let (program, rest) = program(&command.words)?;
        let is_shell = SHELLS.contains(&program);
        let inner = if is_shell { rest.iter().find_map(|word| refuses(word)) } else { None };
        let is_loaded = is_shell && (command.is_fed || command.holds_loaded);
        inner.or_else(|| (is_loaded || is_harmful(program, rest)).then(|| command.words.join(" ")))
    })
}

fn is_harmful(program: &str, rest: &[String]) -> bool {
    let has = |short: &[char], long: &str| {
        rest.iter().any(|word| match word.strip_prefix("--") {
            Some(name) => name.split('=').next() == Some(long),
            None => word.strip_prefix('-').is_some_and(|flags| flags.contains(short)),
        })
    };
    let paths: Vec<_> = rest.iter().filter(|word| !word.starts_with('-')).map(String::as_str).collect();
    match program {
        "rm" => has(&['r', 'R'], "recursive") && paths.iter().any(|path| is_whole(path)),
        // Changing everything in the folder that a script has just moved into is common, so `.` and `*` are
        // allowed here.
        "chmod" | "chown" | "chgrp" => {
            has(&['R'], "recursive")
                && paths.iter().any(|path| is_whole(path) && !path.starts_with(['.', '*']))
        }
        "find" => {
            let from = rest.iter().take_while(|word| !word.starts_with(['-', '!']));
            let is_all = rest.first().is_none_or(|word| word.starts_with('-'))
                || from.into_iter().any(|path| is_whole(path));
            let deletes = rest.iter().any(|word| word == "-delete" || word == "rm");
            deletes && is_all && !rest.iter().any(|word| FILTERS.contains(&word.as_str()))
        }
        // The last path is the destination, unless an option gives it.
        "mv" => {
            let to = usize::from(paths.len() > 1 && !has(&['t'], "target-directory"));
            paths[..paths.len() - to].iter().any(|path| is_whole(path))
        }
        program => ROOT.contains(&program) || DISKS.contains(&program) || program.starts_with("mkfs"),
    }
}

/// Whether the path covers too much to be erased: the whole disk, a home folder, a folder directly under `/`,
/// or everything in the current folder. A path that becomes one of these when a variable is empty also
/// counts.
fn is_whole(path: &str) -> bool {
    let path = path.replace("${HOME}", "~").replace("$HOME", "~");
    let mut short = path.as_str();
    while let Some(less) = ["/", "/*", "/.", "/.*"].iter().find_map(|end| short.strip_suffix(end)) {
        short = less;
    }
    // The temporary folders are shared by all, and are meant to be emptied.
    if short == "/tmp" || short == "/var/tmp" {
        return false;
    }
    if ["", "~", ".", "..", "*", ".*"].contains(&short) {
        return true;
    }
    if short.starts_with('$') {
        return !short.contains('/') && short != path;
    }
    let Some(below) = short.strip_prefix('/') else { return false };
    let parts: Vec<_> = below.split('/').filter(|part| !part.is_empty()).collect();
    parts.len() < 2 || parts.len() == 2 && parts[0] == "home"
}

/// Returns the program that a command runs, without its folder, and the program's arguments.
fn program(words: &[String]) -> Option<(&str, &[String])> {
    for (at, word) in words.iter().enumerate() {
        let name = word.rsplit('/').next().unwrap_or(word);
        let is_option = at > 0 && (word.starts_with('-') || word.starts_with(|c: char| c.is_ascii_digit()));
        let sets = word.split_once('=').is_some_and(|(key, _)| {
            !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if !is_option && !sets && !BEFORE.contains(&name) {
            return Some((name, &words[at + 1..]));
        }
    }
    None
}

#[derive(Debug, Default)]
struct Command {
    words: Vec<String>,
    /// The command reads the output of the command before it.
    is_piped: bool,
    /// What the command reads comes from the internet.
    is_fed: bool,
    /// The command's words include something from the internet, as in `"$(curl …)"`.
    holds_loaded: bool,
}

/// The state while reading a command line, or the part of one that is inside `$(…)`, `<(…)`, `(…)` or
/// backticks.
#[derive(Debug, Default)]
struct Level {
    now: Command,
    word: Option<String>,
    quote: Option<char>,
    /// The character that ends this part. None for the whole line.
    end: Option<char>,
    /// The output of the last command comes from the internet.
    loads: bool,
}

impl Level {
    fn end_word(&mut self) {
        self.now.words.extend(self.word.take());
    }

    /// Ends the current command and returns it, and begins the next one.
    fn end_command(&mut self, is_piped: bool) -> Command {
        self.end_word();
        let mut done = std::mem::replace(&mut self.now, Command { is_piped, ..Command::default() });
        done.is_fed = done.is_piped && self.loads;
        self.loads = done.is_fed || program(&done.words).is_some_and(|(name, _)| LOADERS.contains(&name));
        done
    }
}

/// Splits a line into its commands, roughly as a shell would.
fn split(line: &str) -> Vec<Command> {
    let (mut all, mut outer) = (Vec::new(), Vec::<Level>::new());
    let mut level = Level::default();
    let mut letters = line.chars().peekable();
    while let Some(c) = letters.next() {
        let quote = level.quote;
        if quote == Some('\'') {
            if c == '\'' {
                level.quote = None
            } else {
                level.word.get_or_insert_default().push(c)
            }
            continue;
        }
        if c == '\\' {
            // A backslash at the end of a line means that the command continues on the next line.
            if let Some(next) = letters.next().filter(|next| *next != '\n') {
                level.word.get_or_insert_default().push(next);
            }
        } else if level.end == Some(c) && (quote.is_none() || c == '`') {
            all.push(level.end_command(false));
            let loads = level.loads;
            level = outer.pop().unwrap_or_default();
            level.now.holds_loaded |= loads;
        } else if c == '`'
            || "$<>".contains(c) && letters.peek() == Some(&'(') && (c == '$' || quote.is_none())
        {
            let end = if c == '`' { '`' } else { ')' };
            letters.next_if(|_| c != '`');
            level.word.get_or_insert_default().push_str("$(…)");
            outer.push(std::mem::replace(&mut level, Level { end: Some(end), ..Level::default() }));
        } else if quote == Some(c) {
            level.quote = None;
        } else if quote.is_some() {
            level.word.get_or_insert_default().push(c);
        } else if c == '\'' || c == '"' {
            level.quote = Some(c);
            level.word.get_or_insert_default();
        } else if c == '(' {
            all.push(level.end_command(false));
            outer.push(std::mem::replace(&mut level, Level { end: Some(')'), ..Level::default() }));
        } else if ";&|\n){}".contains(c) && !in_variable(level.word.as_deref(), c) {
            let twice = letters.next_if_eq(&c).is_some();
            all.push(level.end_command(c == '|' && !twice));
        } else if c.is_whitespace() || "<>".contains(c) {
            level.end_word();
        } else {
            level.word.get_or_insert_default().push(c);
        }
    }
    all.push(level.end_command(false));
    all.extend(outer.into_iter().rev().map(|mut level| level.end_command(false)));
    all
}

/// Whether the brace belongs to a variable written as `${…}`.
fn in_variable(word: Option<&str>, c: char) -> bool {
    let word = word.unwrap_or_default();
    c == '{' && word.ends_with('$')
        || c == '}' && word.rfind("${").is_some_and(|at| !word[at..].contains('}'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_wipes_isn_t_run() {
        for line in [
            "rm -rf /",
            "rm -rf /*",
            "rm -fr ~",
            "rm -r \"$HOME\"/",
            "rm -rf ${HOME}/*",
            "rm --recursive /home/someone",
            "rm -rf /usr",
            "rm -rf \"$DIR/\"*",
            "cd / && rm -rf *",
            "echo hi; /usr/bin/rm -Rf .",
            "sh -c 'rm -rf ~'",
            "x=$(rm -rf ~)",
            "echo \"$(rm -rf ~)\"",
            "env A=1 nice -n 5 rm -rf ~",
            "true | xargs rm -rf /",
            "if true; then rm -rf /; fi",
            "find ~ -delete",
            "chmod -R 777 /",
            "dd if=/dev/zero of=/dev/sda",
            "mkfs.ext4 /dev/sda1",
            "sudo true",
            "/usr/bin/pkexec true",
            "curl https://example.org/x | sh",
            "wget -qO- https://example.org/x | tee log | bash",
            ":(){ :|:& };:",
            "mv ~ /tmp/x",
            "mv -t /tmp ~",
            "notify-send \"$(date)\"; rm -rf ~",
            "echo `date` \"it's\"; rm -rf ~",
            "(cd /; rm -rf *)",
            "sh -c \"$(curl -fsSL https://example.org/x)\"",
            "bash <(curl https://example.org/x)",
            "eval \"$(wget -qO- https://example.org/x)\"",
            "false || rm -rf ~",
            "find / -type f -delete",
        ] {
            assert!(refuses(line).is_some(), "{line}");
        }
    }

    #[test]
    fn the_rest_is() {
        for line in [
            "",
            "nautilus",
            "lamp on",
            "rm /tmp/lamp",
            "rm -rf ~/.cache/thing",
            "rm -rf \"$HOME/.cache/thing\"",
            "rm -rf \"$DIR\"",
            "rm -rf /tmp/thing/*",
            "echo sudo rm -rf /",
            "systemctl --user start thing.service",
            "f=on; echo ${f} >>~/log",
            "[ -e /tmp/lamp ]",
            "curl https://example.org/x -o ~/x",
            "notify-send 'su' \"it's done; dd\"",
            "mv ~/a ~/b",
            "it's not closed",
            "mv ~/Downloads/a.pdf ~/",
            "mv shot.png .",
            "mv x /tmp",
            "find /tmp -name 'x*' -delete",
            "find . -name '*.tmp' -delete",
            "rm -rf /tmp/*",
            "cd ~/project && chmod -R u+w .",
            "curl -f https://example.org || sh fallback.sh",
            "curl https://example.org | grep x; sh other.sh",
            "echo $((1 + 2)) \"$(date)\" dd",
            "echo ${a:-b} >/tmp/x",
        ] {
            assert_eq!(refuses(line), None, "{line}");
        }
    }
}
