//! The text of a `hyprland.lua`: what its lines say, and those lines as others. Binds are read by `ostrobar_compositor::binds`.

const START: &str = "hl.exec_cmd(";
const NOTE: &str = "-- (ostrobar-rs setup)";

/// A line as it is, and as it would be.
pub type Pair = (String, String);

/// The lines that aren't comments.
pub fn code(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim_start().starts_with("--"))
}

/// Those without spaces and line breaks.
pub fn bare(text: &str) -> String {
    code(text).flat_map(str::chars).filter(|c| !c.is_whitespace()).collect()
}

/// Whether one of them has that in it.
pub fn says(text: &str, what: &str) -> bool {
    code(text).any(|line| line.contains(what))
}

/// The command that a line starts, when the config is read or at login; not one that a key runs.
pub fn started(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if line.starts_with("--") {
        return None;
    }
    let rest = line[line.find(START)? + START.len()..].trim_start();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    rest[1..].split(quote).next()
}

pub fn program(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// Whether that program is started.
pub fn starts(text: &str, name: &str) -> bool {
    let is_it = |command: &str| command.split_whitespace().any(|word| program(word) == name);
    text.lines().any(|line| started(line).is_some_and(is_it))
}

/// The lines that start commands at login.
pub fn at_login(what: &str, commands: &[&str]) -> String {
    let all: String = commands.iter().map(|command| format!("    {START}\"{command}\")\n")).collect();
    format!(
        "\n-- {what}: started at login (ostrobar-rs setup)\nhl.on(\"hyprland.start\", function ()\n{all}end)\n"
    )
}

pub fn commented(line: &str) -> String {
    let text = line.trim_start();
    format!("{}-- {text}", &line[..line.len() - text.len()])
}

/// An environment variable that's set: its line, and the value.
pub fn variable<'a>(text: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    code(text).find_map(|line| {
        let mut quoted = line.trim_start().strip_prefix("hl.env(")?.split('"').skip(1).step_by(2);
        (quoted.next()? == name).then_some((line, quoted.next()?))
    })
}

/// A setting's line, what's in it before the value, and the value without its quotes.
pub fn setting<'a>(text: &'a str, name: &str) -> Option<(&'a str, &'a str, &'a str)> {
    text.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix(name)?.trim_start().strip_prefix('=')?.trim_start();
        let before = &line[..line.len() - rest.len()];
        let value = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next(),
            None => rest.split([',', ' ']).next(),
        };
        Some((line, before, value?))
    })
}

/// The line with another value in its quotes.
pub fn other_value(line: &str, value: &str, wanted: &str) -> Pair {
    (line.into(), line.replacen(&format!("\"{value}\""), &format!("\"{wanted}\""), 1))
}

/// Another value on its line. What was said there of the old one goes.
pub fn with(text: &str, name: &str, value: &str) -> Option<Pair> {
    let (line, before, _) = setting(text, name)?;
    let end = if name.starts_with("local ") { "" } else { "," };
    Some((line.into(), format!("{before}{value}{end} {NOTE}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_that_is_set() {
        let text = "-- hl.env(\"TERMINAL\", \"foot\")\n  hl.env(\"TERMINAL\", \"kitty -1\") -- \"mine\"\nhl.env(\"XCURSOR_SIZE\", \"24\")\n";
        assert_eq!(variable(text, "TERMINAL").map(|(_, value)| value), Some("kitty -1"));
        assert_eq!(variable(text, "EDITOR"), None);
    }
}
