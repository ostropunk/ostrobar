//! Reads the text of a `hyprland.lua`, and makes changed versions of its lines. The binds are read by
//! `ostrobar_compositor::binds`.

const START_CALL: &str = "hl.exec_cmd(";
const CHANGE_NOTE: &str = "-- (ostrobar setup)";

/// A line as it is now, and as it would be after the change.
pub type LineChange = (String, String);

/// Returns the lines that aren't comments.
pub fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim_start().starts_with("--"))
}

/// Returns the lines that aren't comments, without spaces and line breaks.
pub fn compact_code(text: &str) -> String {
    code_lines(text).flat_map(str::chars).filter(|character| !character.is_whitespace()).collect()
}

/// Whether a line that isn't a comment contains `code`.
pub fn has_code(text: &str, code: &str) -> bool {
    code_lines(text).any(|line| line.contains(code))
}

/// Returns the command that a line starts when the config is read or at login. A command that a key runs
/// doesn't count.
pub fn started_command(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if line.starts_with("--") {
        return None;
    }
    let rest = line[line.find(START_CALL)? + START_CALL.len()..].trim_start();
    let quote = rest.chars().next().filter(|character| matches!(character, '"' | '\''))?;
    rest[1..].split(quote).next()
}

pub fn program_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// Whether the config starts a program with this name.
pub fn starts_program(text: &str, name: &str) -> bool {
    let has_program_name = |command: &str| command.split_whitespace().any(|word| program_name(word) == name);
    text.lines().any(|line| started_command(line).is_some_and(has_program_name))
}

/// Returns the lines that start commands at login.
pub fn login_block(description: &str, commands: &[&str]) -> String {
    let start_lines: String =
        commands.iter().map(|command| format!("    {START_CALL}\"{command}\")\n")).collect();
    format!(
        "\n-- {description}: started at login (ostrobar setup)\nhl.on(\"hyprland.start\", function ()\n{start_lines}end)\n"
    )
}

pub fn comment_out(line: &str) -> String {
    let text = line.trim_start();
    format!("{}-- {text}", &line[..line.len() - text.len()])
}

/// Finds where an environment variable is set. Returns the line and the value.
pub fn environment_variable<'a>(text: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    code_lines(text).find_map(|line| {
        let mut quoted = line.trim_start().strip_prefix("hl.env(")?.split('"').skip(1).step_by(2);
        (quoted.next()? == name).then_some((line, quoted.next()?))
    })
}

/// Finds a setting. Returns its line, the part of the line before the value, and the value without its
/// quotes.
pub fn find_setting<'a>(text: &'a str, name: &str) -> Option<(&'a str, &'a str, &'a str)> {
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

/// Returns the line with another value between the quotes.
pub fn change_quoted_value(line: &str, value: &str, new_value: &str) -> LineChange {
    (line.into(), line.replacen(&format!("\"{value}\""), &format!("\"{new_value}\""), 1))
}

/// Returns the line of a setting with another value. A comment after the old value is removed, because it was
/// about that value.
pub fn change_setting(text: &str, name: &str, new_value: &str) -> Option<LineChange> {
    let (line, before, _) = find_setting(text, name)?;
    let ending = if name.starts_with("local ") { "" } else { "," };
    Some((line.into(), format!("{before}{new_value}{ending} {CHANGE_NOTE}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_of_a_variable_is_found() {
        let text = "-- hl.env(\"TERMINAL\", \"foot\")\n  hl.env(\"TERMINAL\", \"kitty -1\") -- \"mine\"\nhl.env(\"XCURSOR_SIZE\", \"24\")\n";
        assert_eq!(environment_variable(text, "TERMINAL").map(|(_, value)| value), Some("kitty -1"));
        assert_eq!(environment_variable(text, "EDITOR"), None);
    }
}
