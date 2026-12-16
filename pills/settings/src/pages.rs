//! The pages, a section each.

use crate::{
    Got, Size, Theme,
    dates::Dates,
    own::{self, Wrong},
    parts::{button, chip, choice, column, heading, line, slider, swatch, text, toggle},
};
use ostrobar_pill::Words;
use ostrobar_protocol::node::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Theme,
    Look,
    Bar,
    Dates,
    Pills,
}

impl Page {
    /// With its name in a command and an action, its text's key and its icon.
    pub const ALL: [(Self, &'static str, &'static str, &'static str); 5] = [
        (Self::Theme, "theme", "theme", "moon"),
        (Self::Look, "look", "look", "monitor"),
        (Self::Bar, "bar", "bar", "window"),
        (Self::Dates, "dateTime", "date_and_time", "calendar"),
        (Self::Pills, "pills", "pills", "app"),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n, ..)| *n == name).map(|(page, ..)| *page)
    }

    pub fn view(
        self,
        got: &Got,
        words: &Words,
        fonts: &[String],
        chosen: Option<&str>,
        wrong: &Wrong,
        dates: &Dates,
    ) -> Node {
        match self {
            Self::Theme => column(1.0, themes(got)),
            Self::Look => look(got, words, fonts),
            Self::Bar => bar(got, words),
            Self::Dates => dates.page(got, words),
            Self::Pills => own::page(got, words, chosen, wrong),
        }
    }
}

/// Parts of a page, each with its heading if it has one.
fn parts(all: Vec<Vec<Node>>) -> Node {
    column(3.0, all.into_iter().filter(|part| !part.is_empty()).map(|part| column(1.0, part)).collect())
}

/// A row for each scheme, with a chip for each variant.
pub fn themes(got: &Got) -> Vec<Node> {
    let mut schemes: Vec<(&str, Vec<&Theme>)> = Vec::new();
    for theme in &got.themes {
        match schemes.iter_mut().find(|(scheme, _)| *scheme == theme.scheme) {
            Some((_, all)) => all.push(theme),
            None => schemes.push((&theme.scheme, vec![theme])),
        }
    }
    schemes.sort_by_key(|(_, all)| all.first().map(|t| t.title.to_lowercase()));
    let row = |(scheme, mut all): (&str, Vec<&Theme>)| {
        all.sort_by(|a, b| a.order.total_cmp(&b.order));
        let on = all.iter().find(|t| t.name == got.theme.name);
        // shown as it is, else as it would be: as light or dark as now
        let shown = on.or_else(|| all.iter().find(|t| t.light == got.theme.light)).or(all.first());
        let title = shown.map(|t| t.title.clone()).unwrap_or_default();
        let name = text(title.clone(), if on.is_some() { "accent" } else { "text" }, on.is_some());
        let mut parts: Vec<_> = shown.map(|t| swatch(&t.colors)).into_iter().collect();
        parts.push(name.grow());
        parts.extend(all.iter().map(|theme| {
            let chip = chip(
                theme.variant.clone(),
                "",
                theme.name == got.theme.name,
                format!("theme:{}", theme.name),
            );
            chip.id(format!("theme:{}", theme.name)).spoken(format!("{title}, {}", theme.variant))
        }));
        line(1.5, parts).id(format!("scheme:{scheme}"))
    };
    schemes.into_iter().map(row).collect()
}

/// The sizes ⚙ has, with their unit and step. (The others are for who edits the file.)
const SIZES: [(&str, &str, f64); 6] = [
    ("scale", "%", 5.0),
    ("radius", "px", 1.0),
    ("cardRadius", "px", 1.0),
    ("boxGap", "px", 1.0),
    ("panelGap", "px", 1.0),
    ("opacity", "%", 5.0),
];

fn look(got: &Got, words: &Words, fonts: &[String]) -> Node {
    let t = |key: &str| words.t(key, &[]);
    let size = |key: &str| got.sizes.iter().find(|s| s.key == key);
    let row = |key: &str, label: String, unit: &str, step: f64| {
        size(key).map(|at: &Size| slider(words, label, at, unit, step))
    };
    let sizes: Vec<_> = SIZES
        .iter()
        .filter_map(|(key, unit, step)| row(key, t(&format!("option.{key}")), unit, *step))
        .collect();
    let mut font = Vec::new();
    if !fonts.is_empty() {
        let mut options = vec![(String::new(), t("the_theme_s"))];
        let now = got.text("fonts", "bar");
        options.extend(fonts.iter().map(|f| (f.clone(), f.clone())));
        if !now.is_empty() && !fonts.contains(&now) {
            options.push((now.clone(), now.clone()));
        }
        font = vec![heading(t("fonts")), choice(t("option.bar"), options, &now, "set:fonts.bar")];
    }
    let still = got.is_on("reduceMotion");
    let options =
        vec![("false".into(), cap(t("animated"))), ("true".into(), cap(t("reduced_nothing_moves")))];
    let mode = choice(t("motion_mode"), options, &still.to_string(), "set:reduceMotion");
    let mut motion = vec![heading(t("motion")), mode];
    if !still {
        motion.extend(row("animation", t("motion_duration"), "ms", 10.0));
    }
    parts(vec![sizes, font, motion])
}

fn bar(got: &Got, words: &Words) -> Node {
    let t = |key: &str| words.t(key, &[]);
    let one = |key: &str, label: &str, options: &[(&str, String)], now: String| {
        let options = options.iter().map(|(value, name)| ((*value).to_owned(), name.clone())).collect();
        choice(t(label), options, &now, &format!("set:{key}"))
    };
    let yes = |key: &str| got.is_on(key).to_string();
    let edge = got.setting("barEdge");
    let edges = [("top", t("top")), ("bottom", t("bottom")), ("left", t("left")), ("right", t("right"))];
    let mut all = vec![one("barEdge", "bar_position", &edges, edge.clone())];
    if edge == "left" || edge == "right" {
        let widths = [("compact", t("compact")), ("wide", t("wide"))];
        all.push(one("barWidth", "bar_width", &widths, got.setting("barWidth")));
    }
    let opens = [("true", cap(t("on_hover"))), ("false", cap(t("on_click_only")))];
    all.push(one("hoverPeek", "cards_open", &opens, yes("hoverPeek")));
    let languages = got.languages.iter().map(|l| (l.code.clone(), l.name.clone())).collect();
    all.push(choice(t("language"), languages, &got.language, "set:language"));
    let mut keyboard = Vec::new();
    let shows = [("true", cap(t("peek_at_the_card"))), ("false", cap(t("focus_ring")))];
    keyboard.push(one("keyboardPeek", "keyboard_super_b", &shows, yes("keyboardPeek")));
    let starts = ["last", "left", "center", "right"].map(|at| (at, cap(t(&format!("start.{at}")))));
    keyboard.push(one("keyboardStart", "starts_at", &starts, got.setting("keyboardStart")));
    keyboard.push(toggle(t("vim_keys_hjkl"), got.is_on("keyboardVim"), "set:keyboardVim"));
    let file = vec![heading(t("your_config")), button(t("open"), "", "config")];
    parts(vec![all, keyboard, file])
}

/// A sentence's start: the texts have them small, for within one.
pub fn cap(text: String) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
