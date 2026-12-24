//! The pages of the settings, one for each section.

use crate::{
    Fonts, Got, Size, Theme, desktop,
    parts::{button, capitalize, chip, choice, column, faint, heading, line, slider, swatch, toggle},
};
use ostrobar_pill::{
    Texts,
    parts::{bold_text, text},
};
use ostrobar_protocol::{look::TextSize, node::Node};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Theme,
    Editor,
    Look,
    Bar,
    Keys,
    Dates,
    Units,
    Privacy,
    Pills,
    Apps,
    Access,
    Captures,
    Automations,
}

impl Page {
    /// Returns the key of the page's title.
    pub fn title(self) -> &'static str {
        Self::ALL.iter().find(|(page, ..)| *page == self).map_or("", |(_, _, title, _)| title)
    }

    /// Every page with its name in commands and actions, the key of its title, and its icon.
    pub const ALL: [(Self, &'static str, &'static str, &'static str); 13] = [
        (Self::Theme, "theme", "theme", "moon"),
        (Self::Editor, "editor", "editor_your_own_theme", "palette"),
        (Self::Look, "look", "look", "monitor"),
        (Self::Bar, "bar", "bar", "window"),
        (Self::Keys, "keys", "keyboard_shortcuts", "keyboard"),
        (Self::Dates, "dateTime", "date_and_time", "calendar"),
        (Self::Units, "units", "units", "temperature"),
        (Self::Privacy, "privacy", "privacy", "locked"),
        (Self::Pills, "pills", "pills", "app"),
        (Self::Apps, "apps", "apps_in_the_theme", "star"),
        (Self::Access, "access", "accessibility", "accessibility"),
        (Self::Captures, "captures", "captures", "camera"),
        (Self::Automations, "automations", "automations", "clock"),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n, ..)| *n == name).map(|(page, ..)| *page)
    }
}

/// Builds a page from its parts, with space between them. Empty parts are left out.
pub fn parts(all: Vec<Vec<Node>>) -> Node {
    column(3.0, all.into_iter().filter(|part| !part.is_empty()).map(|part| column(1.0, part)).collect())
}

/// Builds the themes, and the switch for following the automations if there are any.
pub fn theme(got: &Got, words: &Texts) -> Vec<Node> {
    let mut all = themes(got);
    all.extend(follow(got, words));
    all
}

/// Builds the switch for following the automations, with what they do now below it.
pub fn follow(got: &Got, words: &Texts) -> Vec<Node> {
    let mut all = Vec::new();
    let automations = &got.automations;
    if automations.some {
        let said = match (automations.on, automations.now.as_str()) {
            (false, _) => words.t("off_nothing_changes_by_itself", &[]),
            (true, "") => words.t("no_automation_now", &[]),
            (true, now) => now.into(),
        };
        all.push(toggle(words.t("follow_the_automations", &[]), automations.on, "set:automationsOn"));
        all.push(faint(said).id("automations"));
    }
    all
}

/// Builds the whole theme page, including what the theme changes outside the bar.
pub fn whole_theme(got: &Got, words: &Texts, cursors: &[String]) -> Node {
    parts(vec![
        theme(got, words),
        desktop::wallpaper(got, words),
        desktop::pointer(got, words, cursors),
        vec![desktop::contrast(got, words)],
    ])
}

/// Returns a theme's variant, which is the part of its name after the slash.
pub fn variant(theme: &Theme) -> &str {
    theme.name.split_once('/').map_or("", |(_, variant)| variant)
}

/// Returns every colour scheme with its variants, in order.
pub fn schemes(themes: &[Theme]) -> Vec<(&str, Vec<&Theme>)> {
    let mut schemes: Vec<(&str, Vec<&Theme>)> = Vec::new();
    for theme in themes {
        match schemes.iter_mut().find(|(scheme, _)| *scheme == theme.scheme) {
            Some((_, all)) => all.push(theme),
            None => schemes.push((&theme.scheme, vec![theme])),
        }
    }
    schemes.sort_by_key(|(_, all)| all.first().map(|t| t.title.to_lowercase()));
    schemes.iter_mut().for_each(|(_, all)| all.sort_by(|a, b| a.order.total_cmp(&b.order)));
    schemes
}

/// Builds a row for each scheme, with a chip for each variant.
fn themes(got: &Got) -> Vec<Node> {
    let row = |(scheme, all): (&str, Vec<&Theme>)| {
        let on = all.iter().find(|t| t.name == got.theme.name);
        // The row shows the variant that is in use. For other schemes, it shows the one that is as light or
        // dark as the current theme.
        let shown = on.or_else(|| all.iter().find(|t| t.light == got.theme.light)).or(all.first());
        let title = shown.map(|t| t.title.clone()).unwrap_or_default();
        let name = if on.is_some() {
            bold_text(title.clone(), TextSize::Body, "accent")
        } else {
            text(title.clone(), TextSize::Body, "text")
        };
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
    schemes(&got.themes).into_iter().map(row).collect()
}

/// The sizes that can be set here, with their unit and step. The other sizes can only be changed in the
/// config file.
const SIZES: [(&str, &str, f64); 6] = [
    ("scale", "%", 5.0),
    ("radius", "px", 1.0),
    ("cardRadius", "px", 1.0),
    ("boxGap", "px", 1.0),
    ("panelGap", "px", 1.0),
    ("opacity", "%", 5.0),
];

pub fn look(got: &Got, words: &Texts, fonts: &Fonts) -> Node {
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
    for (key, fonts) in [("bar", &fonts.bar), ("desktop", &fonts.all), ("monospace", &fonts.monospace)] {
        if fonts.is_empty() {
            continue;
        }
        let mut options = vec![(String::new(), t("the_theme_s"))];
        let now = got.text("fonts", key);
        options.extend(fonts.iter().map(|f| (f.clone(), f.clone())));
        if !now.is_empty() && !fonts.contains(&now) {
            options.push((now.clone(), now.clone()));
        }
        font.push(choice(t(&format!("option.{key}")), options, &now, &format!("set:fonts.{key}")));
    }
    if !font.is_empty() {
        font.insert(0, heading(t("fonts")));
    }
    let still = got.is_on("reduceMotion");
    let options = vec![
        ("false".into(), capitalize(&t("animated"))),
        ("true".into(), capitalize(&t("reduced_nothing_moves"))),
    ];
    let mode = choice(t("motion_mode"), options, &still.to_string(), "set:reduceMotion");
    let mut motion = vec![heading(t("motion")), mode];
    if !still {
        motion.extend(row("animation", t("motion_duration"), "ms", 10.0));
    }
    parts(vec![sizes, font, motion])
}

pub fn bar(got: &Got, words: &Texts) -> Node {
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
    let opens = [("true", capitalize(&t("on_hover"))), ("false", capitalize(&t("on_click_only")))];
    all.push(one("hoverPeek", "cards_open", &opens, yes("hoverPeek")));
    let languages = got.languages.iter().map(|l| (l.code.clone(), l.name.clone())).collect();
    all.push(choice(t("language"), languages, &got.language, "set:language"));
    let mut keyboard = Vec::new();
    let shows = [("true", capitalize(&t("peek_at_the_card"))), ("false", capitalize(&t("focus_ring")))];
    keyboard.push(one("keyboardPeek", "keyboard_super_b", &shows, yes("keyboardPeek")));
    let starts = ["last", "left", "center", "right"].map(|at| (at, capitalize(&t(&format!("start.{at}")))));
    keyboard.push(one("keyboardStart", "starts_at", &starts, got.setting("keyboardStart")));
    keyboard.push(toggle(t("vim_keys_hjkl"), got.is_on("keyboardVim"), "set:keyboardVim"));
    let runs = [("false", capitalize(&t("reader_found"))), ("true", capitalize(&t("reader_always")))];
    keyboard.push(one("screenReader", "screen_reader_runs", &runs, yes("screenReader")));
    let file = vec![heading(t("your_config")), button(t("open"), "", "config")];
    parts(vec![all, keyboard, file])
}
