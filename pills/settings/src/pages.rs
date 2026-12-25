//! The pages of the settings, one for each section.

use crate::{
    BarState, InstalledFonts, SizeSetting, Theme, desktop,
    elements::{
        button, capitalize, chip, column, drop_down, heading, help_text, line, slider, theme_sample, toggle,
    },
};
use ostrobar_pill::{
    Texts,
    elements::{bold_text, text},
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
    Accessibility,
    Captures,
    Automations,
}

impl Page {
    /// Returns the key of the page's title.
    pub fn title_key(self) -> &'static str {
        Self::ALL.iter().find(|(page, ..)| *page == self).map_or("", |(_, _, title_key, _)| title_key)
    }

    /// Every page with its name in commands and actions, the key of its title, and its icon.
    pub const ALL: [(Self, &'static str, &'static str, &'static str); 13] = [
        (Self::Theme, "theme", "theme", "moon"),
        (Self::Editor, "editor", "editor_your_own_theme", "palette"),
        (Self::Look, "look", "layout", "monitor"),
        (Self::Bar, "bar", "bar", "window"),
        (Self::Keys, "keys", "keyboard_shortcuts", "keyboard"),
        (Self::Dates, "dateTime", "date_and_time", "calendar"),
        (Self::Units, "units", "units", "temperature"),
        (Self::Privacy, "privacy", "privacy", "locked"),
        (Self::Pills, "pills", "pills", "app"),
        (Self::Apps, "apps", "apps_in_the_theme", "star"),
        (Self::Accessibility, "accessibility", "accessibility", "accessibility"),
        (Self::Captures, "captures", "captures", "camera"),
        (Self::Automations, "automations", "automations", "clock"),
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, page_name, ..)| *page_name == name).map(|(page, ..)| *page)
    }
}

/// Builds a page from its parts, with space between them. Empty parts are left out.
pub fn page_sections(sections: Vec<Vec<Node>>) -> Node {
    column(
        3.0,
        sections
            .into_iter()
            .filter(|section| !section.is_empty())
            .map(|section| column(1.0, section))
            .collect(),
    )
}

/// Builds the themes, and the switch for following the automations if there are any.
pub fn themes_and_automations_switch(bar_state: &BarState, texts: &Texts) -> Vec<Node> {
    let mut nodes = theme_rows(bar_state);
    nodes.extend(automations_switch(bar_state, texts));
    nodes
}

/// Builds the switch for following the automations, with what they do now below it.
pub fn automations_switch(bar_state: &BarState, texts: &Texts) -> Vec<Node> {
    let mut nodes = Vec::new();
    let automations = &bar_state.automations;
    if automations.has_any {
        let status = match (automations.on, automations.active_effects.as_str()) {
            (false, _) => texts.t("off_nothing_changes_by_itself", &[]),
            (true, "") => texts.t("no_automation_now", &[]),
            (true, current_automation) => current_automation.into(),
        };
        nodes.push(toggle(texts.t("follow_the_automations", &[]), automations.on, "set:automationsOn"));
        nodes.push(help_text(status).id("automations"));
    }
    nodes
}

/// Builds the whole theme page, including what the theme changes outside the bar.
pub fn theme_page(bar_state: &BarState, texts: &Texts, cursor_themes: &[String]) -> Node {
    page_sections(vec![
        themes_and_automations_switch(bar_state, texts),
        desktop::wallpaper_section(bar_state, texts),
        desktop::cursor_section(bar_state, texts, cursor_themes),
        vec![desktop::contrast_choice(bar_state, texts)],
    ])
}

/// Returns a theme's variant, which is the part of its name after the slash.
pub fn variant_id(theme: &Theme) -> &str {
    theme.name.split_once('/').map_or("", |(_, variant_id)| variant_id)
}

/// Returns every colour scheme with its variants, in order.
pub fn group_by_scheme(themes: &[Theme]) -> Vec<(&str, Vec<&Theme>)> {
    let mut schemes: Vec<(&str, Vec<&Theme>)> = Vec::new();
    for theme in themes {
        match schemes.iter_mut().find(|(scheme, _)| *scheme == theme.scheme) {
            Some((_, variants)) => variants.push(theme),
            None => schemes.push((&theme.scheme, vec![theme])),
        }
    }
    schemes.sort_by_key(|(_, variants)| variants.first().map(|theme| theme.title.to_lowercase()));
    schemes.iter_mut().for_each(|(_, variants)| variants.sort_by(|a, b| a.order.total_cmp(&b.order)));
    schemes
}

/// Builds a row for each scheme, with a chip for each variant.
fn theme_rows(bar_state: &BarState) -> Vec<Node> {
    let scheme_row = |(scheme, variants): (&str, Vec<&Theme>)| {
        let current_theme = variants.iter().find(|theme| theme.name == bar_state.theme.name);
        // The row shows the variant that is in use. For other schemes, it shows the one that is as light or
        // dark as the current theme.
        let sample_theme = current_theme
            .or_else(|| variants.iter().find(|theme| theme.light == bar_state.theme.light))
            .or(variants.first());
        let title = sample_theme.map(|theme| theme.title.clone()).unwrap_or_default();
        let title_node = if current_theme.is_some() {
            bold_text(title.clone(), TextSize::Body, "accent")
        } else {
            text(title.clone(), TextSize::Body, "text")
        };
        let mut parts: Vec<_> = sample_theme.map(|theme| theme_sample(&theme.colors)).into_iter().collect();
        parts.push(title_node.grow());
        parts.extend(variants.iter().map(|theme| {
            let chip = chip(
                theme.variant.clone(),
                "",
                theme.name == bar_state.theme.name,
                format!("theme:{}", theme.name),
            );
            chip.id(format!("theme:{}", theme.name)).spoken(format!("{title}, {}", theme.variant))
        }));
        line(1.5, parts).id(format!("scheme:{scheme}"))
    };
    group_by_scheme(&bar_state.themes).into_iter().map(scheme_row).collect()
}

/// The sizes that can be set here, with their unit and step. The other sizes can only be changed in the
/// config file.
const SIZE_SLIDERS: [(&str, &str, f64); 6] = [
    ("scale", "%", 5.0),
    ("radius", "px", 1.0),
    ("cardRadius", "px", 1.0),
    ("boxGap", "px", 1.0),
    ("panelGap", "px", 1.0),
    ("opacity", "%", 5.0),
];

pub fn look_page(bar_state: &BarState, texts: &Texts, fonts: &InstalledFonts) -> Node {
    let t = |key: &str| texts.t(key, &[]);
    let find_size = |key: &str| bar_state.sizes.iter().find(|size| size.key == key);
    let size_slider = |key: &str, label: String, unit: &str, step: f64| {
        find_size(key).map(|size: &SizeSetting| slider(texts, label, size, unit, step))
    };
    let size_sliders: Vec<_> = SIZE_SLIDERS
        .iter()
        .filter_map(|(key, unit, step)| size_slider(key, t(&format!("option.{key}")), unit, *step))
        .collect();
    let mut font_choices = Vec::new();
    for (key, families) in [("bar", &fonts.bar), ("desktop", &fonts.all), ("monospace", &fonts.monospace)] {
        if families.is_empty() {
            continue;
        }
        let mut options = vec![(String::new(), t("the_theme_s"))];
        let current_font = bar_state.member_text("fonts", key);
        options.extend(families.iter().map(|font| (font.clone(), font.clone())));
        if !current_font.is_empty() && !families.contains(&current_font) {
            options.push((current_font.clone(), current_font.clone()));
        }
        font_choices.push(drop_down(
            t(&format!("option.{key}")),
            options,
            &current_font,
            &format!("set:fonts.{key}"),
        ));
    }
    if !font_choices.is_empty() {
        font_choices.insert(0, heading(t("fonts")));
    }
    let is_motion_reduced = bar_state.is_setting_on("reduceMotion");
    let options = vec![
        ("false".into(), capitalize(&t("animated"))),
        ("true".into(), capitalize(&t("reduced_nothing_moves"))),
    ];
    let motion_choice =
        drop_down(t("motion_mode"), options, &is_motion_reduced.to_string(), "set:reduceMotion");
    let mut motion_nodes = vec![heading(t("motion")), motion_choice];
    if !is_motion_reduced {
        motion_nodes.extend(size_slider("animation", t("motion_duration"), "ms", 10.0));
    }
    page_sections(vec![size_sliders, font_choices, motion_nodes])
}

pub fn bar_page(bar_state: &BarState, texts: &Texts) -> Node {
    let t = |key: &str| texts.t(key, &[]);
    let setting_choice = |key: &str, label: &str, options: &[(&str, String)], value: String| {
        let options = options.iter().map(|(value, name)| ((*value).to_owned(), name.clone())).collect();
        drop_down(t(label), options, &value, &format!("set:{key}"))
    };
    let switch_value = |key: &str| bar_state.is_setting_on(key).to_string();
    let edge = bar_state.text_setting("barEdge");
    let edges = [("top", t("top")), ("bottom", t("bottom")), ("left", t("left")), ("right", t("right"))];
    let mut bar_choices = vec![setting_choice("barEdge", "bar_position", &edges, edge.clone())];
    if edge == "left" || edge == "right" {
        let widths = [("compact", t("compact")), ("wide", t("wide"))];
        bar_choices.push(setting_choice(
            "barWidth",
            "bar_width",
            &widths,
            bar_state.text_setting("barWidth"),
        ));
    }
    let open_options = [("true", capitalize(&t("on_hover"))), ("false", capitalize(&t("on_click_only")))];
    bar_choices.push(setting_choice("hoverPeek", "cards_open", &open_options, switch_value("hoverPeek")));
    let languages =
        bar_state.languages.iter().map(|language| (language.code.clone(), language.name.clone())).collect();
    bar_choices.push(drop_down(t("language"), languages, &bar_state.language, "set:language"));
    let mut keyboard_nodes = Vec::new();
    let peek_options =
        [("true", capitalize(&t("peek_at_the_card"))), ("false", capitalize(&t("focus_ring")))];
    keyboard_nodes.push(setting_choice(
        "keyboardPeek",
        "keyboard_super_b",
        &peek_options,
        switch_value("keyboardPeek"),
    ));
    let start_options =
        ["last", "left", "center", "right"].map(|place| (place, capitalize(&t(&format!("start.{place}")))));
    keyboard_nodes.push(setting_choice(
        "keyboardStart",
        "starts_at",
        &start_options,
        bar_state.text_setting("keyboardStart"),
    ));
    keyboard_nodes.push(toggle(
        t("vim_keys_hjkl"),
        bar_state.is_setting_on("keyboardVim"),
        "set:keyboardVim",
    ));
    let screen_reader_options =
        [("false", capitalize(&t("reader_found"))), ("true", capitalize(&t("reader_always")))];
    keyboard_nodes.push(setting_choice(
        "screenReader",
        "screen_reader_runs",
        &screen_reader_options,
        switch_value("screenReader"),
    ));
    let config_nodes = vec![heading(t("your_config")), button(t("open"), "", "config")];
    page_sections(vec![bar_choices, keyboard_nodes, config_nodes])
}
