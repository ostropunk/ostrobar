//! The user's `hyprland.lua`: what it starts at login, and the lines the bar needs in it.

use crate::{example, run::Run};
use ostrobar_compositor::binds;
use ostrobar_core::{
    keys::{Key, Shortcut},
    setup::Setup,
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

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
/// What it had its keys in.
const ITS_KEYS: &str = "/ostrobar/keys/hyprland.lua";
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

/// Whether a line that isn't a comment has that in it.
pub fn says(lua: &Path, what: &str) -> bool {
    let text = std::fs::read_to_string(lua).unwrap_or_default();
    text.lines().any(|line| line.contains(what) && !line.trim_start().starts_with("--"))
}

/// The lines that start commands at login.
pub fn at_login(what: &str, commands: &[&str]) -> String {
    let all: String = commands.iter().map(|command| format!("    {START}\"{command}\")\n")).collect();
    format!(
        "\n-- {what}: started at login (ostrobar-rs setup)\nhl.on(\"hyprland.start\", function ()\n{all}end)\n"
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
        starts_the_old_one(line)
            || words.any(|word| OTHER_BARS.iter().any(|bar| bar.eq_ignore_ascii_case(word)))
    })
}

pub fn commented(line: &str) -> String {
    let text = line.trim_start();
    format!("{}-- {text}", &line[..line.len() - text.len()])
}

/// The lines that start another bar, and the same as comments: only whole ones, as half of a call left behind would break the file.
fn others(lua: &str) -> Vec<(String, String)> {
    let is_whole = |line: &&str| line.matches('(').count() == line.matches(')').count();
    let all = lua.split('\n').filter(|line| starts_another_bar(line)).filter(is_whole);
    all.map(|line| (line.to_owned(), commented(line))).collect()
}

/// The lines it needs: the bar started at login, and the bar's keys. `pills`: those that are to run.
pub fn lines(run: &mut Run, pills: &BTreeSet<String>) -> Result<(), String> {
    let shortcuts = Setup::read(run.folders.clone()).keys.shortcuts(pills);
    example::first(run)?;
    example::settings(run, &shortcuts)?;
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
        let block = at_login("ostrobar, the bar", &[&run.start_command()]);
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
    // (without that line the keys would do nothing at all)
    let lua = std::fs::read_to_string(&file).unwrap_or_default();
    if run.dry || binds::line(&lua, &run.folders.shortcuts(), &run.home()).is_none() {
        free_keys(run, &file, &lua, &shortcuts)?;
    }
    Ok(())
}

/// The keys that `hyprland.lua` has and the bar wants: each asked about, and its line made a comment.
fn free_keys(run: &mut Run, file: &Path, lua: &str, shortcuts: &[Shortcut]) -> Result<(), String> {
    let lines: Vec<_> = lua.split('\n').collect();
    let mut gone = Vec::new();
    let old = lines.iter().find(|line| line.contains(ITS_KEYS) && !line.trim_start().starts_with("--"));
    if let Some(line) = old.filter(|_| !lines.iter().any(|line| starts_the_old_one(line))) {
        println!("\n  - {line}");
        let question = run.t("setup.old_keys", &[("name", "hyprland.lua".into())]);
        if run.may(&question, true) {
            gone.push(((*line).to_owned(), commented(line)));
        }
    }
    let theirs = binds::in_file(lua);
    for (one, key) in shortcuts.iter().flat_map(|one| one.keys.iter().map(move |key| (one, key))) {
        let wanted = Key::written(key);
        for bind in theirs.iter().filter(|bind| Key::written(&bind.key) == wanted) {
            // (a function of the user's own that has the bar do something: that's as they want it)
            if bind.command.is_none() && bind.does.contains("ostrobar") {
                continue;
            }
            let line = lines[bind.line];
            let values = [
                ("key", key.as_str().into()),
                ("line", (bind.line + 1).into()),
                ("action", one.action.as_str().into()),
                ("does", bind.does.as_str().into()),
            ];
            if !is_one_bind(line) {
                println!("  {}", run.t("binds_by_hand", &values));
                continue;
            }
            let is_same = bind.command.as_ref() == Some(&one.command);
            let question = run.t(if is_same { "binds_move_same" } else { "binds_move_other" }, &values);
            if run.dry {
                println!("  {question}");
            } else if run.ask(&format!("  {question}"), is_same) {
                gone.push((
                    line.to_owned(),
                    format!("{} -- (the bar's now: {})", commented(line), one.action),
                ));
            }
        }
    }
    if gone.is_empty() { Ok(()) } else { run.replace("the_bar_s_hyprland_binds", file, gone) }
}

/// Nothing else is on the line, and all of it is.
fn is_one_bind(line: &str) -> bool {
    line.trim_start().starts_with("hl.bind(")
        && line.matches("hl.bind(").count() == 1
        && line.matches('(').count() == line.matches(')').count()
}

fn starts_the_old_one(line: &str) -> bool {
    started(line).is_some_and(|command| command.contains(THE_OLD_ONE) && !command.contains(" ipc "))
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
