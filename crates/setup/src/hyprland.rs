//! The user's `hyprland.lua`: what it starts at login, and the lines the bar needs in it.

use crate::run::Run;
use ostrobar_compositor::binds;
use std::path::{Path, PathBuf};

/// Programs that are a bar, or bring one, where this bar goes.
pub const OTHER_BARS: [&str; 12] = [
    "waybar",
    "polybar",
    "eww",
    "ags",
    "hyprpanel",
    "nwg-panel",
    "yambar",
    "ironbar",
    "sfwbar",
    "gBar",
    "tint2",
    "lemonbar",
];
/// The bar before this one is a folder of Quickshell's.
const THE_OLD_ONE: &str = "quickshell/ostrobar";
const START: &str = "hl.exec_cmd(";

pub fn file(run: &Run) -> PathBuf {
    run.config_folder().join("hypr/hyprland.lua")
}

/// The command that a line starts, when the config is read or at login; not one that a key runs.
fn started(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if line.starts_with("--") {
        return None;
    }
    let rest = line[line.find(START)? + START.len()..].trim_start();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    rest[1..].split(quote).next()
}

fn program(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// Whether the config starts that program.
pub fn starts(lua: &Path, name: &str) -> bool {
    let text = std::fs::read_to_string(lua).unwrap_or_default();
    let is_it = |command: &str| command.split_whitespace().any(|word| program(word) == name);
    text.lines().any(|line| started(line).is_some_and(is_it))
}

/// The lines that start a command at login.
pub fn at_login(what: &str, command: &str) -> String {
    format!(
        "\n-- {what}: started at login (ostrobar-rs setup)\nhl.on(\"hyprland.start\", function ()\n    {START}\"{command}\")\nend)\n"
    )
}

/// This bar, and not a command given to it.
fn starts_the_bar(line: &str) -> bool {
    started(line).is_some_and(|command| {
        let mut words = command.split_whitespace().skip_while(|word| word.contains('='));
        words.next().is_some_and(|word| program(word) == "ostrobar-rs") && words.next().is_none()
    })
}

fn starts_another_bar(line: &str) -> bool {
    started(line).is_some_and(|command| {
        let mut words = command.split(|c: char| c.is_whitespace() || "&;|()".contains(c)).map(program);
        let old = command.contains(THE_OLD_ONE) && !command.contains(" ipc ");
        old || words.any(|word| OTHER_BARS.iter().any(|bar| bar.eq_ignore_ascii_case(word)))
    })
}

/// The lines that start another bar, and the same as comments: only whole ones, as half of a call left behind would break the file.
fn others(lua: &str) -> Vec<(String, String)> {
    let is_whole = |line: &&str| line.matches('(').count() == line.matches(')').count();
    let all = lua.split('\n').filter(|line| starts_another_bar(line)).filter(is_whole);
    let one = |line: &str| {
        let text = line.trim_start();
        (line.to_owned(), format!("{}-- {text}", &line[..line.len() - text.len()]))
    };
    all.map(one).collect()
}

/// The lines it needs: the bar started at login, and the bar's keys.
pub fn lines(run: &mut Run) -> Result<(), String> {
    let file = file(run);
    let Ok(lua) = std::fs::read_to_string(&file) else {
        let folder = run.short(&run.config_folder().join("hypr"));
        let values = [("hypr", folder.into()), ("home_target", run.start_command().into())];
        println!("\n{}", run.t("no_hyprland_config_found_in_to", &values));
        return Ok(());
    };
    let name = || ("name", "hyprland.lua".into());
    println!("\n{}", run.t("each_file_is_copied_first_install", &[]));

    let others = others(&lua);
    if !others.is_empty() {
        println!("\n{}", run.t("starts_another_bar_at_login", &[name()]));
        for (before, after) in &others {
            println!("  - {before}\n  + {after}");
        }
        let question = run.t("comment_it_out_it_s_kept", &[]);
        if run.may(&question, false) {
            run.replace("another_bar_at_login_commented_out", &file, others)?;
        }
    }

    if lua.lines().any(starts_the_bar) {
        println!("\n{}", run.t("starts_the_bar_at_login_already", &[name()]));
    } else {
        let block = at_login("ostrobar, the bar", &run.start_command());
        run.offer("the_bar_at_login", &file, &block)?;
    }

    match binds::line(&lua, &run.folders.shortcuts(), &run.home()) {
        None => println!("\n{}", run.t("loads_the_bar_s_binds", &[name()])),
        Some(line) => {
            println!(
                "\n{}: {}",
                run.bold("the_bar_s_hyprland_binds"),
                run.t("super_b_then_the_arrows_enter", &[])
            );
            let block = format!(
                "\n-- the bar's keys (ostrobar-rs setup): changed in its settings, or keys.json\n{line}\n"
            );
            run.offer("the_bar_s_hyprland_binds", &file, &block)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_config_starts() {
        assert!(starts_the_bar(r#"    hl.exec_cmd("ostrobar-rs")"#));
        assert!(starts_the_bar(
            r#"hl.on("hyprland.start", function () hl.exec_cmd('LANG=C /usr/bin/ostrobar-rs') end)"#
        ));
        assert!(!starts_the_bar(r#"-- hl.exec_cmd("ostrobar-rs")"#));
        assert!(!starts_the_bar(r#"hl.exec_cmd("ostrobar-rs theme dark")"#), "a command for it");
        assert!(!starts_the_bar(r#"hl.bind("SUPER + B", hl.dsp.exec_cmd("ostrobar-rs"))"#), "a key");
    }

    #[test]
    fn another_bar_is_made_a_comment() {
        let lua = "hl.on(\"hyprland.start\", function ()\n    hl.exec_cmd(\"waybar & mako\")\n    hl.exec_cmd(\"qs -p ~/.config/quickshell/ostrobar\")\n\
                   hl.exec_cmd(\"qs -p ~/.config/quickshell/ostrobar ipc call theme dark\")\n    hl.exec_cmd(\"swaybar-tool\")\nend)\n\
                   hl.bind(\"SUPER + W\", hl.dsp.exec_cmd(\"waybar\"))\nhl.on(\"x\", function () hl.exec_cmd(\"waybar\")\nend)";
        let found = others(lua);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].1, "    -- hl.exec_cmd(\"waybar & mako\")");
    }
}
