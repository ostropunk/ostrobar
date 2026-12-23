//! Helps a user who doesn't have the bar's settings pill, and so has to edit the config by hand: tells them
//! where it is, and which text editor can open it.

use crate::{ask::Item, packages::has_program, run::Run};

/// The text editors to look for, the simplest ones first.
const EDITORS: [&str; 8] = ["nano", "micro", "vim", "nvim", "vi", "hx", "emacs", "kak"];
/// The two editors that are offered if there is none, each with the key of the text that describes it.
const OFFERED: [(&str, &str); 2] =
    [("nano", "simple_ctrl_o_saves_ctrl_x"), ("vim", "powerful_but_it_has_to_be")];
const NONE: &str = "–";

pub fn by_hand(run: &Run) {
    let path = run.short(&run.folders.user_config());
    let defaults = run.folders.default_config().display().to_string();
    let values = [("path", path.as_str().into()), ("home_path", defaults.into())];
    println!(
        "\n{}: {}",
        run.bold("your_settings_by_hand"),
        run.t("without_the_bar_has_no_settings", &values)
    );
    let open = |editor: &str| {
        println!("  {}", run.t("open_it_with", &[("path", format!("{editor} {path}").into())]));
    };
    let is_there = |command: &String| command.split_whitespace().next().is_some_and(has_program);
    let own = ["VISUAL", "EDITOR"].into_iter().filter_map(|name| std::env::var(name).ok()).find(is_there);
    if let Some(editor) = own.or_else(|| EDITORS.into_iter().find(|one| has_program(one)).map(Into::into)) {
        return open(&editor);
    }
    println!("  {}", run.t("there_s_no_text_editor_here", &[]));
    let mut items: Vec<_> =
        OFFERED.iter().map(|(name, about)| Item::new(name, name, &run.t(about, &[]))).collect();
    items.push(Item::new(NONE, NONE, &run.t("not_now_2", &[])));
    let chosen = run.one(&run.t("which_editor_to_install", &[]), &items, OFFERED[0].0);
    if chosen == NONE {
        println!("  {}", run.t("later_by_hand", &[("nano", "sudo pacman -S nano".into())]));
    } else if run.command(&["sudo", "pacman", "-S", "--needed", &chosen]) {
        open(&chosen);
    }
}
