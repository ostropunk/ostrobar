//! Refuses commands that nobody should be able to run by a slip of the finger: those that erase a disk or a
//! home folder, and those that need root.
//!
//! This only looks at the text of the command, so it prevents accidents but isn't a security barrier. It
//! can't see what a script does. `sudo` inside a script still doesn't work, because of how `main.rs` runs the
//! commands.

/// Programs that do nothing but run another program as root, or edit a file as root.
const ROOT_PROGRAMS: [&str; 6] = ["sudo", "su", "doas", "pkexec", "run0", "sudoedit"];
/// Programs that change disks and partitions.
const DISK_PROGRAMS: [&str; 11] = [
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
const PREFIX_WORDS: [&str; 21] = [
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
/// The options of those programs whose value is the next word, as in `timeout -s KILL`. Each program has its
/// one-letter options and its long ones.
const OPTIONS_WITH_VALUE: [(&str, &str, &[&str]); 10] = [
    ("env", "uC", &["unset", "chdir"]),
    ("nice", "n", &["adjustment"]),
    ("ionice", "cnpPu", &["class", "classdata", "pid", "pgid", "uid"]),
    ("exec", "a", &[]),
    ("time", "fo", &["format", "output"]),
    ("timeout", "sk", &["signal", "kill-after"]),
    ("xargs", "ILnPsEda", &["max-args", "max-procs", "max-chars", "delimiter", "arg-file"]),
    ("stdbuf", "ioe", &["input", "output", "error"]),
    (
        "systemd-run",
        "puEHM",
        &[
            "property",
            "unit",
            "setenv",
            "host",
            "machine",
            "slice",
            "description",
            "service-type",
            "uid",
            "gid",
            "nice",
            "working-directory",
            "on-active",
            "on-boot",
            "on-startup",
            "on-unit-active",
            "on-unit-inactive",
            "on-calendar",
            "timer-property",
            "path-property",
            "socket-property",
        ],
    ),
    ("app", "statud", &[]),
];
const SHELLS: [&str; 7] = ["sh", "bash", "dash", "zsh", "fish", "ksh", "eval"];
const DOWNLOADERS: [&str; 2] = ["curl", "wget"];
/// If `find` has one of these options, it only selects some of the files.
const FIND_FILTERS: [&str; 14] = [
    "-name", "-iname", "-path", "-ipath", "-regex", "-iregex", "-mtime", "-mmin", "-atime", "-ctime",
    "-newer", "-size", "-user", "-empty",
];

/// Returns the part of the command line that must not be run, or None if the line is fine.
pub fn find_refused_part(command_line: &str) -> Option<String> {
    if command_line.replace(char::is_whitespace, "").contains(":(){:|:&") {
        return Some(command_line.to_owned());
    }
    split_commands(command_line).iter().find_map(|command| {
        let (program, arguments) = find_program(&command.words)?;
        let is_shell = SHELLS.contains(&program);
        let inner_part =
            if is_shell { arguments.iter().find_map(|word| find_refused_part(word)) } else { None };
        let runs_downloaded_code = is_shell && (command.has_downloaded_input || command.has_downloaded_words);
        inner_part.or_else(|| {
            (runs_downloaded_code || is_harmful(program, arguments)).then(|| command.words.join(" "))
        })
    })
}

fn is_harmful(program: &str, arguments: &[String]) -> bool {
    let has_option = |short_flags: &[char], long_name: &str| {
        arguments.iter().any(|argument| match argument.strip_prefix("--") {
            Some(name) => name.split('=').next() == Some(long_name),
            None => argument.strip_prefix('-').is_some_and(|flags| flags.contains(short_flags)),
        })
    };
    let paths: Vec<_> =
        arguments.iter().filter(|argument| !argument.starts_with('-')).map(String::as_str).collect();
    match program {
        "rm" => has_option(&['r', 'R'], "recursive") && paths.iter().any(|path| is_too_broad(path)),
        // Changing everything in the folder that a script has just moved into is common, so `.` and `*` are
        // allowed here.
        "chmod" | "chown" | "chgrp" => {
            has_option(&['R'], "recursive")
                && paths.iter().any(|path| is_too_broad(path) && !path.starts_with(['.', '*']))
        }
        "find" => {
            let start_paths = arguments.iter().take_while(|argument| !argument.starts_with(['-', '!']));
            let has_broad_start = arguments.first().is_none_or(|argument| argument.starts_with('-'))
                || start_paths.into_iter().any(|path| is_too_broad(path));
            let is_deleting = arguments.iter().any(|argument| argument == "-delete" || argument == "rm");
            is_deleting
                && has_broad_start
                && !arguments.iter().any(|argument| FIND_FILTERS.contains(&argument.as_str()))
        }
        // The last path is the destination, unless an option gives it.
        "mv" => {
            let destination_count = usize::from(paths.len() > 1 && !has_option(&['t'], "target-directory"));
            paths[..paths.len() - destination_count].iter().any(|path| is_too_broad(path))
        }
        program => {
            ROOT_PROGRAMS.contains(&program)
                || DISK_PROGRAMS.contains(&program)
                || program.starts_with("mkfs")
        }
    }
}

/// Whether the path covers too much to be erased: the whole disk, a home folder, a folder directly under `/`,
/// or everything in the current folder. A path that becomes one of these when a variable is empty also
/// counts.
fn is_too_broad(path: &str) -> bool {
    let path = path.replace("${HOME}", "~").replace("$HOME", "~");
    let mut shortened = path.as_str();
    while let Some(shorter) =
        ["/", "/*", "/.", "/.*"].iter().find_map(|ending| shortened.strip_suffix(ending))
    {
        shortened = shorter;
    }
    // The temporary folders are shared by all, and are meant to be emptied.
    if shortened == "/tmp" || shortened == "/var/tmp" {
        return false;
    }
    if ["", "~", ".", "..", "*", ".*"].contains(&shortened) {
        return true;
    }
    if shortened.starts_with('$') {
        return !shortened.contains('/') && shortened != path;
    }
    let Some(path_below_root) = shortened.strip_prefix('/') else { return false };
    let parts: Vec<_> = path_below_root.split('/').filter(|part| !part.is_empty()).collect();
    parts.len() < 2 || parts.len() == 2 && parts[0] == "home"
}

/// Returns the program that a command runs, without its folder, and the program's arguments.
fn find_program(words: &[String]) -> Option<(&str, &[String])> {
    let mut prefix_word = "";
    let mut is_option_value = false;
    for (index, word) in words.iter().enumerate() {
        if std::mem::take(&mut is_option_value) {
            continue;
        }
        let program_name = word.rsplit('/').next().unwrap_or(word);
        let is_assignment = word.split_once('=').is_some_and(|(key, _)| {
            !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if index > 0 && word.starts_with('-') {
            is_option_value = is_value_in_next_word(prefix_word, word);
        } else if PREFIX_WORDS.contains(&program_name) {
            prefix_word = program_name;
        } else if !is_assignment && !(index > 0 && word.starts_with(|c: char| c.is_ascii_digit())) {
            return Some((program_name, &words[index + 1..]));
        }
    }
    None
}

/// Whether this option of the program takes a value, and the value isn't in the same word, as it is in
/// `-sKILL` and `--signal=KILL`.
fn is_value_in_next_word(program: &str, option: &str) -> bool {
    let Some((_, short_flags, long_names)) = OPTIONS_WITH_VALUE.iter().find(|(name, ..)| *name == program)
    else {
        return false;
    };
    match option.strip_prefix("--") {
        Some(name) => long_names.contains(&name),
        None => option.find(|flag| short_flags.contains(flag)) == Some(option.len() - 1),
    }
}

#[derive(Debug, Default)]
struct ShellCommand {
    words: Vec<String>,
    /// The command reads the output of the command before it.
    is_piped: bool,
    /// What the command reads comes from the internet.
    has_downloaded_input: bool,
    /// The command's words include something from the internet, as in `"$(curl …)"`.
    has_downloaded_words: bool,
}

/// The state while reading a command line, or the part of one that is inside `$(…)`, `<(…)`, `(…)` or
/// backticks.
#[derive(Debug, Default)]
struct ParseLevel {
    command: ShellCommand,
    current_word: Option<String>,
    open_quote: Option<char>,
    /// The character that ends this part. None for the whole line.
    end_character: Option<char>,
    /// The output of the last command comes from the internet.
    has_downloaded_output: bool,
}

impl ParseLevel {
    fn end_word(&mut self) {
        self.command.words.extend(self.current_word.take());
    }

    /// Ends the current command and returns it, and begins the next one.
    fn end_command(&mut self, is_piped: bool) -> ShellCommand {
        self.end_word();
        let mut ended_command =
            std::mem::replace(&mut self.command, ShellCommand { is_piped, ..ShellCommand::default() });
        ended_command.has_downloaded_input = ended_command.is_piped && self.has_downloaded_output;
        self.has_downloaded_output = ended_command.has_downloaded_input
            || find_program(&ended_command.words).is_some_and(|(name, _)| DOWNLOADERS.contains(&name));
        ended_command
    }
}

/// Splits a line into its commands, roughly as a shell would.
fn split_commands(command_line: &str) -> Vec<ShellCommand> {
    let (mut commands, mut outer_levels) = (Vec::new(), Vec::<ParseLevel>::new());
    let mut level = ParseLevel::default();
    let mut characters = command_line.chars().peekable();
    while let Some(character) = characters.next() {
        let open_quote = level.open_quote;
        if open_quote == Some('\'') {
            if character == '\'' {
                level.open_quote = None
            } else {
                level.current_word.get_or_insert_default().push(character)
            }
            continue;
        }
        if character == '\\' {
            // A backslash at the end of a line means that the command continues on the next line.
            if let Some(escaped) = characters.next().filter(|escaped| *escaped != '\n') {
                level.current_word.get_or_insert_default().push(escaped);
            }
        } else if level.end_character == Some(character) && (open_quote.is_none() || character == '`') {
            commands.push(level.end_command(false));
            let has_downloaded_output = level.has_downloaded_output;
            level = outer_levels.pop().unwrap_or_default();
            level.command.has_downloaded_words |= has_downloaded_output;
        } else if character == '`'
            || "$<>".contains(character)
                && characters.peek() == Some(&'(')
                && (character == '$' || open_quote.is_none())
        {
            let end_character = if character == '`' { '`' } else { ')' };
            characters.next_if(|_| character != '`');
            level.current_word.get_or_insert_default().push_str("$(…)");
            outer_levels.push(std::mem::replace(
                &mut level,
                ParseLevel { end_character: Some(end_character), ..ParseLevel::default() },
            ));
        } else if open_quote == Some(character) {
            level.open_quote = None;
        } else if open_quote.is_some() {
            level.current_word.get_or_insert_default().push(character);
        } else if character == '\'' || character == '"' {
            level.open_quote = Some(character);
            level.current_word.get_or_insert_default();
        } else if character == '(' {
            commands.push(level.end_command(false));
            outer_levels.push(std::mem::replace(
                &mut level,
                ParseLevel { end_character: Some(')'), ..ParseLevel::default() },
            ));
        } else if ";&|\n){}".contains(character)
            && !is_variable_brace(level.current_word.as_deref(), character)
        {
            let is_doubled = characters.next_if_eq(&character).is_some();
            commands.push(level.end_command(character == '|' && !is_doubled));
        } else if character.is_whitespace() || "<>".contains(character) {
            level.end_word();
        } else {
            level.current_word.get_or_insert_default().push(character);
        }
    }
    commands.push(level.end_command(false));
    commands.extend(outer_levels.into_iter().rev().map(|mut level| level.end_command(false)));
    commands
}

/// Whether the brace belongs to a variable written as `${…}`.
fn is_variable_brace(word: Option<&str>, brace: char) -> bool {
    let word = word.unwrap_or_default();
    brace == '{' && word.ends_with('$')
        || brace == '}' && word.rfind("${").is_some_and(|start| !word[start..].contains('}'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dangerous_commands_are_refused() {
        for command_line in [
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
            "timeout -s KILL 5 rm -rf ~",
            "timeout --signal KILL 5 rm -rf ~",
            "timeout -sKILL 5 rm -rf ~",
            "timeout --signal=KILL 5 rm -rf ~",
            "env -u NAME rm -rf ~",
            "env -iu NAME rm -rf ~",
            "env -i rm -rf ~",
            "nice -n 5 timeout -k 1 5 rm -rf ~",
            "true | xargs -I {} rm -rf ~",
            "systemd-run --user --unit thing rm -rf ~",
            "uwsm app -s b -- rm -rf ~",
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
            assert!(find_refused_part(command_line).is_some(), "{command_line}");
        }
    }

    #[test]
    fn harmless_commands_are_allowed() {
        for command_line in [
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
            "env -i echo sudo",
            "timeout -s KILL 5 echo dd",
            "systemd-run --user --unit dd sleep 5",
            "echo ${a:-b} >/tmp/x",
        ] {
            assert_eq!(find_refused_part(command_line), None, "{command_line}");
        }
    }
}
