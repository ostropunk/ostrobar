//! Makes the bar's own cards from the same parts as a pill's: one for the problems in the config, and one for
//! a pill that has stopped, with the last it said.

use ostrobar_core::{
    loaded_settings::LoadedSettings,
    problem::{Problem, TextValue},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// The start of the action of a button that fixes a problem. After it comes the fix's index among the fixes
/// of all the problems.
pub const FIX_ACTION: &str = "fix:";

pub fn problems_card(problems: &[Problem], loaded_settings: &LoadedSettings) -> View {
    let language = &loaded_settings.language;
    let home = std::env::var("HOME").unwrap_or_default();
    let mut elements: Vec<Node> = Vec::new();
    let mut fix_count = 0;
    for problem in problems {
        let file = problem.file.display().to_string();
        let file = match file.strip_prefix(&home) {
            Some(rest) if rest.starts_with('/') && !home.is_empty() => format!("~{rest}"),
            _ => file,
        };
        let location = match problem.line {
            Some(line) => language
                .t("config_line", &[("file", TextValue::from(&*file)), ("line", TextValue::from(line))]),
            None => file,
        };
        let mut children = vec![
            text_node(language.describe_problem(problem), TextSize::Body, "text"),
            text_node(location, TextSize::Small, "textFaint"),
        ];
        let buttons = problem.fixes.iter().map(|fix| {
            let (key, values) = fix.button_text();
            fix_count += 1;
            button_node(language.t(key, &values), &format!("{FIX_ACTION}{}", fix_count - 1))
        });
        let buttons: Vec<_> = buttons.collect();
        if !buttons.is_empty() {
            children
                .push(Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: buttons }.into());
        }
        elements.push(Kind::Column { gap: 0.5, align: Align::Fill, children }.into());
    }
    elements.push(button_node(language.t("open_your_config", &[]), "open"));
    card(language.t("config_problems", &[]), elements)
}

pub fn stopped_card(name: &str, errors: &[String], loaded_settings: &LoadedSettings) -> View {
    let mut elements: Vec<_> =
        errors.iter().map(|e| text_node(e.clone(), TextSize::Small, "textDim")).collect();
    elements.push(button_node(loaded_settings.language.t("restart", &[]), "restart"));
    card(name.into(), elements)
}

fn card(title: String, children: Vec<Node>) -> View {
    let root = Kind::Column { gap: 2.0, align: Align::Fill, children }.into();
    View { root, title, width: CardWidth::S, style: Style::Card, focus: None }
}

fn text_node(text: String, size: TextSize, color: &str) -> Node {
    Kind::Text { text, size, color: Some(Color::theme(color)), bold: false, wrap: true }.into()
}

fn button_node(label: String, action: &str) -> Node {
    Kind::Button {
        label,
        icon: String::new(),
        action: action.into(),
        accent: false,
        key_prompt: String::new(),
    }
    .into()
}
