//! Makes the bar's own cards from the same parts as a pill's: one for the problems in the config, and one for
//! a pill that has stopped, with the last it said.

use ostrobar_core::{
    problem::{Problem, Say},
    setup::Setup,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// The start of the action of a button that fixes a problem. After it comes the fix's index among the fixes
/// of all the problems.
pub const FIX: &str = "fix:";

pub fn problems(problems: &[Problem], setup: &Setup) -> View {
    let words = &setup.language;
    let home = std::env::var("HOME").unwrap_or_default();
    let mut all: Vec<Node> = Vec::new();
    let mut fixes = 0;
    for problem in problems {
        let file = problem.file.display().to_string();
        let file = match file.strip_prefix(&home) {
            Some(rest) if rest.starts_with('/') && !home.is_empty() => format!("~{rest}"),
            _ => file,
        };
        let place = match problem.line {
            Some(line) => words.t("config_line", &[("file", Say::from(&*file)), ("line", Say::from(line))]),
            None => file,
        };
        let mut children = vec![
            text(words.problem(problem), TextSize::Body, "text"),
            text(place, TextSize::Small, "textFaint"),
        ];
        let buttons = problem.fixes.iter().map(|fix| {
            let (key, values) = fix.says();
            fixes += 1;
            button(words.t(key, &values), &format!("{FIX}{}", fixes - 1))
        });
        let buttons: Vec<_> = buttons.collect();
        if !buttons.is_empty() {
            children
                .push(Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: buttons }.into());
        }
        all.push(Kind::Column { gap: 0.5, align: Align::Fill, children }.into());
    }
    all.push(button(words.t("open_your_config", &[]), "open"));
    card(words.t("config_problems", &[]), all)
}

pub fn stopped(name: &str, errors: &[String], setup: &Setup) -> View {
    let mut all: Vec<_> = errors.iter().map(|e| text(e.clone(), TextSize::Small, "textDim")).collect();
    all.push(button(setup.language.t("restart", &[]), "restart"));
    card(name.into(), all)
}

fn card(name: String, children: Vec<Node>) -> View {
    let root = Kind::Column { gap: 2.0, align: Align::Fill, children }.into();
    View { root, name, width: CardWidth::S, style: Style::Card, focus: None }
}

fn text(text: String, size: TextSize, color: &str) -> Node {
    Kind::Text { text, size, color: Some(Color::theme(color)), bold: false, wrap: true }.into()
}

fn button(label: String, action: &str) -> Node {
    Kind::Button { label, icon: String::new(), action: action.into(), accent: false, listens: String::new() }
        .into()
}
