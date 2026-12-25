//! The editor for a theme of the user's own, made from one colour with [`crate::theme_maker`]. It starts from the
//! current theme, and the bar shows the new one while it is being made. The result is saved as the theme
//! "Current" when the user leaves the page, or under a name.

use crate::{
    BarState,
    elements::{button, column, drop_down, field, help_text, line, toggle},
    pages::page_sections,
    theme_maker::{self, Colors, HARMONIES, Hsv, ReadabilityChecks, Recipe},
};
use ostrobar_pill::elements::{TextField, main_button};
use ostrobar_pill::{
    Texts,
    elements::{column_aligned, small_wrapped_text},
};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Align, Color},
    message::ElementValue,
    node::{Kind, Node},
};
use serde::Deserialize;
use serde_json::{Value as Json, json};

/// The name the theme is saved under if the user doesn't give it one.
const UNNAMED_THEME: &str = "Current";
/// The name used here for the colour that the theme is made from, alongside the names of the theme's own
/// colours.
pub const BASE_COLOR: &str = "base";
/// The colours that the user can set by hand.
const EDITABLE_COLORS: [&str; 14] = [
    "bg",
    "text",
    "accent",
    "highlight",
    "error",
    "warning",
    "success",
    "red",
    "orange",
    "yellow",
    "green",
    "aqua",
    "blue",
    "purple",
];
/// The highest chroma that the slider for colourfulness can set.
const MAX_CHROMA: f64 = 0.25;
/// The size of the picker's square, and below it the width of the strip beside the square.
const SQUARE_SIZE: f32 = 170.0;
const STRIP_WIDTH: f32 = 20.0;

/// How a theme was made, as it is saved in the theme's file.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedRecipe {
    base: String,
    harmony: String,
    matching_colors: bool,
    fixed_colors: Colors,
}

#[derive(Debug)]
pub struct Editor {
    /// The theme that the editor started from. Cancel goes back to it.
    original_theme: String,
    /// The current theme as far as the editor knows, and in `saved_recipe` how it was made.
    current_theme: String,
    saved_recipe: Option<SavedRecipe>,
    hue: f64,
    chroma: f64,
    lightness: f64,
    harmony: String,
    is_light: bool,
    has_matching_colors: bool,
    fixed_colors: Colors,
    /// The colour whose row is shown.
    edited_color: String,
    picker_color: Option<PickerColor>,
    /// Whether something differs from what is saved.
    pub has_changes: bool,
    typed_name: String,
    /// Why the theme couldn't be saved.
    pub problem: String,
}

/// The colour in the picker, before the user sets it.
#[derive(Debug)]
struct PickerColor {
    hsv: Hsv,
    /// The same colour as "#rrggbb".
    hex: String,
    /// Whether the user has changed the colour since the picker was opened.
    is_changed: bool,
}

/// What the caller has to do after an action.
pub enum ActionResult {
    /// The page has changed, and maybe the theme that the bar shows.
    Redraw,
    /// The same, and the keyboard focus goes to the node with this id.
    MoveFocus(String),
    /// Pick a colour from the screen, for the colour with this name.
    PickFromScreen(String),
    /// Save the theme, either under the name the user has typed or without one.
    Save { is_named: bool },
    /// Drop the changes. If the current theme isn't the one the editor started from, that is the theme to go
    /// back to.
    Cancel(Option<String>),
}

impl Editor {
    pub fn new(bar_state: &BarState) -> Self {
        let current_theme = bar_state.theme.name.clone();
        let recipe =
            bar_state.theme.recipe.clone().filter(|recipe| theme_maker::parse_hex(&recipe.base).is_some());
        let accent_color = bar_state
            .themes
            .iter()
            .find(|theme| theme.name == current_theme)
            .and_then(|theme| theme.colors.get("accent"));
        let mut editor = Self {
            original_theme: current_theme.clone(),
            current_theme,
            saved_recipe: bar_state.theme.recipe.clone(),
            hue: 0.0,
            chroma: 0.1,
            lightness: 0.7,
            harmony: HARMONIES[0].into(),
            is_light: bar_state.theme.light,
            has_matching_colors: false,
            fixed_colors: Colors::new(),
            edited_color: String::new(),
            picker_color: None,
            has_changes: false,
            typed_name: String::new(),
            problem: String::new(),
        };
        match recipe {
            Some(recipe) => {
                editor.set_base(&recipe.base);
                if HARMONIES.contains(&recipe.harmony.as_str()) {
                    editor.harmony = recipe.harmony;
                }
                (editor.has_matching_colors, editor.fixed_colors) =
                    (recipe.matching_colors, recipe.fixed_colors);
            }
            None => _ = accent_color.map(|accent_color| editor.set_base(accent_color)),
        }
        editor
    }

    /// Whether nothing is being edited and the current theme is no longer the one the editor knows, so that
    /// the editor has to start again.
    pub fn is_outdated(&self, bar_state: &BarState) -> bool {
        !self.has_changes
            && self.picker_color.is_none()
            && (&self.current_theme, &self.saved_recipe) != (&bar_state.theme.name, &bar_state.theme.recipe)
    }

    /// Called when the theme has been saved without a name, as the theme `theme_name`. Cancel still goes back to the
    /// theme from before.
    pub fn handle_saved(&mut self, theme_name: &str) {
        let recipe = self.recipe();
        self.current_theme = theme_name.into();
        self.saved_recipe = Some(SavedRecipe {
            base: recipe.base,
            harmony: recipe.harmony,
            matching_colors: recipe.has_matching_colors,
            fixed_colors: recipe.fixed_colors,
        });
    }

    fn set_base(&mut self, hex: &str) -> bool {
        let Some(rgb) = theme_maker::parse_hex(hex) else { return false };
        let oklch = theme_maker::rgb_to_oklch(rgb);
        (self.lightness, self.chroma) = (oklch.l, oklch.c);
        // A grey has no hue, so the hue from before is kept.
        if oklch.c > 0.005 {
            self.hue = oklch.h;
        }
        true
    }

    fn base_color(&self) -> String {
        theme_maker::oklch_to_hex(self.lightness, self.chroma, self.hue)
    }

    fn recipe(&self) -> Recipe {
        let (harmony, fixed_colors) = (self.harmony.clone(), self.fixed_colors.clone());
        Recipe {
            base: self.base_color(),
            harmony,
            is_light: self.is_light,
            has_matching_colors: self.has_matching_colors,
            fixed_colors,
        }
    }

    /// Returns the theme's colours, including the colour in the picker.
    fn colors_with_picker(&self) -> (Colors, ReadabilityChecks) {
        let mut recipe = self.recipe();
        if let Some(picker_color) = self.picker_color.as_ref().filter(|picker_color| picker_color.is_changed)
        {
            if self.edited_color == BASE_COLOR {
                recipe.base.clone_from(&picker_color.hex);
            } else {
                recipe.fixed_colors.insert(self.edited_color.clone(), picker_color.hex.clone());
            }
        }
        theme_maker::make_theme(&recipe)
    }

    /// Returns the theme for the bar to show, or null if the bar should show the current theme.
    pub fn preview(&self) -> Json {
        if self.is_previewing() {
            json!({ "light": self.is_light, "colors": self.colors_with_picker().0 })
        } else {
            Json::Null
        }
    }

    /// Returns the theme to save, without a colour that is still in the picker.
    pub fn theme_to_save(&self, is_named: bool) -> Json {
        let recipe = self.recipe();
        let mut saved_recipe = json!({ "base": recipe.base, "harmony": recipe.harmony });
        if recipe.has_matching_colors {
            saved_recipe["matchingColors"] = true.into();
        }
        if !recipe.fixed_colors.is_empty() {
            saved_recipe["fixedColors"] = json!(recipe.fixed_colors);
        }
        let name = if is_named { &self.typed_name } else { UNNAMED_THEME };
        json!({ "name": name, "light": recipe.is_light, "recipe": saved_recipe, "colors": theme_maker::make_theme(&recipe).0 })
    }

    /// Returns the current value of one of the colours.
    fn color_value(&self, name: &str) -> String {
        if name == BASE_COLOR {
            return self.base_color();
        }
        theme_maker::make_theme(&self.recipe()).0.remove(name).unwrap_or_default()
    }

    fn set_color(&mut self, name: &str, color: &str) -> bool {
        let Some(rgb) = theme_maker::parse_hex(color) else { return false };
        if name == BASE_COLOR {
            self.set_base(color);
        } else {
            self.fixed_colors.insert(name.into(), theme_maker::to_hex(rgb));
        }
        self.mark_changed();
        true
    }

    /// Whether the bar is showing something that isn't saved.
    pub fn is_previewing(&self) -> bool {
        self.has_changes || self.picker_color.as_ref().is_some_and(|picker_color| picker_color.is_changed)
    }

    fn mark_changed(&mut self) {
        self.has_changes = true;
        self.problem.clear();
    }

    fn open_picker(&mut self, color: &str) {
        let hsv = theme_maker::rgb_to_hsv(theme_maker::parse_hex(color).unwrap_or_default());
        self.picker_color = Some(PickerColor { hsv, hex: color.into(), is_changed: false });
    }

    /// Takes a colour that was typed or picked from the screen. If the picker is open for that colour, it
    /// goes into the picker, otherwise it is set at once.
    pub fn use_color(&mut self, name: &str, color: &str) {
        let Some(rgb) = theme_maker::parse_hex(color) else { return };
        match self.picker_color.as_mut().filter(|_| self.edited_color == name) {
            Some(picker_color) => {
                let (old_hsv, new_hsv) = (picker_color.hsv, theme_maker::rgb_to_hsv(rgb));
                // A grey has no hue and black has no saturation, so the values from before are kept.
                picker_color.hsv.v = new_hsv.v;
                picker_color.hsv.s = if new_hsv.v > 0.0 { new_hsv.s } else { old_hsv.s };
                picker_color.hsv.h = if new_hsv.s > 0.0 { new_hsv.h } else { old_hsv.h };
                (picker_color.hex, picker_color.is_changed) = (theme_maker::to_hex(rgb), true);
            }
            None => _ = self.set_color(name, color),
        }
    }

    /// Carries out an action such as "hue" or "unpin:error". Returns None if there is nothing to do.
    pub fn handle_action(&mut self, action: &str, value: Option<&ElementValue>) -> Option<ActionResult> {
        let (command, color_name) = action.split_once(':').unwrap_or((action, ""));
        let number = match value {
            Some(ElementValue::Number(number)) => Some(*number),
            _ => None,
        };
        let text = match value {
            Some(ElementValue::Text(text)) => text.as_str(),
            _ => "",
        };
        match command {
            "hue" => self.hue = number?,
            "chroma" => self.chroma = number? / 100.0 * MAX_CHROMA,
            "lightness" => self.lightness = number? / 100.0,
            "harmony" => self.harmony = text.into(),
            "light" => self.is_light = text == "true",
            "set" => self.has_matching_colors = matches!(value, Some(ElementValue::Bool(true))),
            "color" => {
                self.use_color(color_name, text);
                return Some(ActionResult::Redraw);
            }
            "row" => {
                let is_open = self.picker_color.is_some();
                if self.edited_color != color_name {
                    self.edited_color = color_name.into();
                    if is_open {
                        self.open_picker(&self.color_value(color_name));
                    }
                }
                return Some(ActionResult::Redraw);
            }
            "picker" => {
                self.edited_color = color_name.into();
                self.open_picker(&self.color_value(color_name));
                return Some(ActionResult::Redraw);
            }
            "square" | "strip" => {
                let (x, y) = text.split_once(' ')?;
                let (x, y) = (x.parse::<f64>().ok()?, y.parse::<f64>().ok()?);
                let picker_color = self.picker_color.as_mut()?;
                if command == "strip" {
                    // 360 degrees is the same hue as 0, so the strip stops at 359.
                    picker_color.hsv.h = (y * 360.0).min(359.0);
                } else {
                    (picker_color.hsv.s, picker_color.hsv.v) = (x, 1.0 - y);
                }
                (picker_color.hex, picker_color.is_changed) =
                    (theme_maker::to_hex(theme_maker::hsv_to_rgb(picker_color.hsv)), true);
                return Some(ActionResult::Redraw);
            }
            "take" | "drop" => {
                let picker_color = self.picker_color.take()?;
                let color_name = self.edited_color.clone();
                if command == "take" {
                    self.set_color(&color_name, &picker_color.hex);
                }
                return Some(ActionResult::MoveFocus(picker_button_id(&color_name)));
            }
            "unpin" => {
                self.picker_color = None;
                self.fixed_colors.remove(color_name);
                self.mark_changed();
                return Some(ActionResult::MoveFocus(picker_button_id(color_name)));
            }
            "screen" => return Some(ActionResult::PickFromScreen(color_name.into())),
            "name" => {
                self.typed_name = text.trim().into();
                self.problem.clear();
                return Some(ActionResult::Redraw);
            }
            "save" => return Some(ActionResult::Save { is_named: true }),
            "done" => return Some(ActionResult::Save { is_named: false }),
            "cancel" => {
                return Some(ActionResult::Cancel(
                    (self.original_theme != self.current_theme).then(|| self.original_theme.clone()),
                ));
            }
            _ => return None,
        }
        self.mark_changed();
        Some(ActionResult::Redraw)
    }

    /// Builds the page. `can_pick` is whether the program that picks a colour from the screen is installed.
    pub fn page(&self, texts: &Texts, can_pick: bool) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let (colors, readability) = self.colors_with_picker();
        let end_buttons = line(
            1.0,
            vec![button(t("editor_done"), "", "editor:done"), button(t("cancel"), "", "editor:cancel")],
        );

        let mut base_nodes = vec![self.color_row(BASE_COLOR, texts, can_pick)];
        if self.edited_color == BASE_COLOR {
            base_nodes.extend(self.picker(texts));
        }
        base_nodes.extend([
            value_slider(t("editor_hue"), "hue", self.hue, 359.0, format!("{:.0}°", self.hue)),
            percent_slider(texts, t("editor_colourfulness"), "chroma", self.chroma / MAX_CHROMA, 0.0, 100.0),
            percent_slider(texts, t("editor_lightness"), "lightness", self.lightness, 30.0, 95.0),
        ]);
        let harmonies = HARMONIES.map(|harmony| (harmony.into(), t(&format!("editor_harmony_{harmony}"))));
        base_nodes.push(drop_down(t("editor_harmony"), harmonies.into(), &self.harmony, "editor:harmony"));
        let variants = vec![("false".into(), t("editor_dark")), ("true".into(), t("editor_light"))];
        base_nodes.push(drop_down(t("variant"), variants, &self.is_light.to_string(), "editor:light"));

        let palette_nodes = vec![
            toggle(t("editor_set_palette"), self.has_matching_colors, "editor:set"),
            help_text(t("editor_set_palette_note")),
        ];

        let dot_nodes =
            EDITABLE_COLORS.iter().map(|name| self.color_dot(name, colors.get(*name), texts)).collect();
        let dot_line = Kind::Line { gap: 2.0, align: Align::Start, wrap: true, children: dot_nodes };
        let format_contrast = |contrast: f64| texts.format_number(contrast, 1).into();
        let contrast_texts = [
            ("text", format_contrast(readability.text_contrast)),
            ("accent", format_contrast(readability.accent_contrast)),
            ("faint", format_contrast(readability.faint_contrast)),
        ];
        let difference_text = t(if readability.is_readable { "editor_apart_ok" } else { "editor_apart_low" });
        let readability_text =
            format!("{}  ·  {difference_text}", texts.t("editor_readable", &contrast_texts));
        let mut color_nodes = vec![
            crate::elements::heading(t("editor_colours")),
            Node::from(dot_line).id("dots"),
            small_wrapped_text(readability_text, if readability.is_readable { "textDim" } else { "warning" }),
            help_text(t("editor_colours_note")),
        ];
        if !self.edited_color.is_empty() && self.edited_color != BASE_COLOR {
            color_nodes.push(self.color_row(&self.edited_color, texts, can_pick));
            color_nodes.extend(self.picker(texts));
        }

        let name_field = TextField {
            label: t("editor_name"),
            placeholder: t("editor_name_placeholder"),
            action: "editor:name".into(),
            // Every change is sent while the user types, because the next thing they press is the button that
            // uses the name.
            edited: Some("editor:name".into()),
            ..TextField::default()
        };
        // The id contains the theme, so that the field is empty again for another theme.
        let mut save_nodes = vec![Node::from(name_field).id(format!("editor:name {}", self.original_theme))];
        if self.has_changes && !self.typed_name.is_empty() {
            save_nodes.push(button(t("editor_save"), "", "editor:save").id("editor:save"));
        }
        if !self.problem.is_empty() {
            let problem = match self.problem.as_str() {
                "name" => t("editor_why_name"),
                "builtin" => t("editor_why_builtin"),
                other => other.into(),
            };
            save_nodes.push(small_wrapped_text(problem, "error").announce());
        }
        page_sections(vec![vec![end_buttons], base_nodes, palette_nodes, color_nodes, save_nodes])
    }

    /// Builds the row for a colour, where it can be typed, picked from the screen or chosen in the picker.
    fn color_row(&self, name: &str, texts: &Texts, can_pick: bool) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let label = color_label(name, texts);
        let picker_color = self.picker_color.as_ref().filter(|_| self.edited_color == name);
        let color =
            picker_color.map_or_else(|| self.color_value(name), |picker_color| picker_color.hex.clone());
        let picker_press = Kind::Press {
            action: format!("editor:picker:{name}"),
            aside: None,
            child: Box::new(color_patch(&color, (44.0, 22.0), picker_color.is_some())),
        };
        let picker_button = Node::from(picker_press)
            .spoken(format!("{label}: {}", t("editor_picker")))
            .id(picker_button_id(name));
        let fields = vec![
            field(label.clone(), String::new(), color, &format!("editor:color:{name}")).grow(),
            picker_button,
        ];
        let action_button = |key: &str, action: &str| {
            let action = format!("editor:{action}:{name}");
            button(t(key), "", &action).spoken(format!("{label}: {}", t(key))).id(action)
        };
        let mut buttons = Vec::new();
        if can_pick {
            buttons.push(action_button("editor_pick_from_the_screen", "screen"));
        }
        if self.fixed_colors.contains_key(name) {
            buttons.push(action_button("editor_worked_out", "unpin"));
        }
        let button_line = Kind::Line { gap: 1.0, align: Align::Start, wrap: true, children: buttons };
        column(1.0, vec![line(1.0, fields), button_line.into()]).id(format!("row {name}"))
    }

    /// Builds the dot for one of the theme's colours, with its name below. A colour that is set by hand has a
    /// stronger ring.
    fn color_dot(&self, name: &str, color: Option<&String>, texts: &Texts) -> Node {
        let (label, is_set) = (color_label(name, texts), self.fixed_colors.contains_key(name));
        let ring = if is_set { ("text", 3.0) } else { ("border", 1.0) };
        let fill = Fill::Color(Color::Data { data: color.cloned().unwrap_or_default() });
        let paint = Paint {
            fill: Some(fill),
            stroke: Some(Color::theme(ring.0)),
            stroke_width: Some(ring.1),
            opacity: None,
        };
        let circle = Shape::Circle { x: 11.0, y: 11.0, radius: 9.0, paint };
        let drawing = Kind::Drawing { width: 22.0, height: 22.0, shapes: vec![circle], areas: Vec::new() };
        let dot_line = line(0.0, vec![Node::from(drawing).spoken("")]);
        let caption =
            small_wrapped_text(label.clone(), if self.edited_color == name { "accent" } else { "textDim" });
        let action = format!("editor:row:{name}");
        let spoken = if is_set { format!("{label}, {}", texts.t("editor_by_hand", &[])) } else { label };
        let child = Box::new(column_aligned(0.5, Align::Center, vec![dot_line, caption]));
        Node::from(Kind::Press { action: action.clone(), aside: None, child }).spoken(spoken).id(action)
    }

    /// Builds the picker, which works as in drawing programs: a square with the shades of one hue, and a
    /// strip with all the hues.
    fn picker(&self, texts: &Texts) -> Option<Node> {
        let picker_color = self.picker_color.as_ref()?;
        let t = |key: &str| texts.t(key, &[]);
        let (label, Hsv { h, s, v }) = (color_label(&self.edited_color, texts), picker_color.hsv);
        let to_color = |hex: &str| Color::Data { data: hex.into() };
        let pure_hue = theme_maker::hsv_to_rgb(Hsv { h, s: 1.0, v: 1.0 });
        let gradient =
            |(width, height): (f32, f32), colors: Vec<Color>, opacity: Option<f32>, end: [f32; 2]| {
                let fill = Some(Fill::Gradient { colors, from: [0.0, 0.0], to: end });
                let paint = Paint { fill, opacity, ..Paint::default() };
                Shape::Rect { x: 0.0, y: 0.0, width, height, radius: 0.0, paint }
            };
        let square_size = (SQUARE_SIZE, SQUARE_SIZE);
        let saturation_layer = gradient(
            square_size,
            vec![to_color("#ffffff"), to_color(&theme_maker::to_hex(pure_hue))],
            None,
            [SQUARE_SIZE, 0.0],
        );
        let brightness_layer =
            gradient(square_size, vec![Color::theme("clear"), to_color("#000000")], None, [0.0, SQUARE_SIZE]);
        let color_text = t(&format!(
            "colour.{}",
            theme_maker::color_name(theme_maker::parse_hex(&picker_color.hex).unwrap_or_default())
        ));
        let square = Kind::Pad {
            width: SQUARE_SIZE,
            height: SQUARE_SIZE,
            shapes: vec![saturation_layer, brightness_layer],
            x: Some(s as f32),
            y: Some(1.0 - v as f32),
            step: 0.02,
            action: "editor:square".into(),
        };
        let square = Node::from(square)
            .spoken(format!("{label}: {}: {color_text}, {}", t("editor_picker"), picker_color.hex))
            .id("editor:square");
        let hue_colors = ["#ff0000", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff", "#ff0000"];
        let hue_gradient =
            gradient((STRIP_WIDTH, SQUARE_SIZE), hue_colors.map(to_color).into(), None, [0.0, SQUARE_SIZE]);
        let strip = Kind::Pad {
            width: STRIP_WIDTH,
            height: SQUARE_SIZE,
            shapes: vec![hue_gradient],
            x: None,
            y: Some((h / 360.0) as f32),
            step: 5.0 / 360.0,
            action: "editor:strip".into(),
        };
        let hue_text = t(&format!("colour.{}", theme_maker::hue_name(theme_maker::rgb_to_oklch(pure_hue))));
        let strip = Node::from(strip)
            .spoken(format!("{label}: {}: {hue_text}, {h:.0}°", t("editor_hue")))
            .id("editor:strip");
        let picker_button =
            |key: &str, action: &str| button(t(key), "", action).spoken(format!("{label}: {}", t(key)));
        let set_button = main_button(t("editor_set"), "", "editor:take");
        let set_button = set_button.spoken(format!("{label}: {}", t("editor_set")));
        let old_color = self.color_value(&self.edited_color);
        let side_column = column(
            2.0,
            vec![
                line(
                    0.5,
                    vec![
                        color_patch(&old_color, (48.0, 24.0), false),
                        color_patch(&picker_color.hex, (48.0, 24.0), false),
                    ],
                ),
                small_wrapped_text(color_text, "text"),
                line(1.0, vec![set_button, picker_button("cancel", "editor:drop")]),
            ],
        );
        let child = Box::new(line(4.0, vec![square, strip, side_column.grow()]));
        Some(Node::from(Kind::Frame { color: None, padding: 3.0, child }).id("picker"))
    }
}

fn picker_button_id(name: &str) -> String {
    format!("square {name}")
}

/// Returns the name of a colour in the user's language.
fn color_label(name: &str, texts: &Texts) -> String {
    if name == BASE_COLOR { texts.t("editor_colour", &[]) } else { texts.t(&format!("editor_c_{name}"), &[]) }
}

fn color_patch(color: &str, (width, height): (f32, f32), is_highlighted: bool) -> Node {
    let (edge_color, edge_width) = if is_highlighted { ("accent", 2.0) } else { ("border", 1.0) };
    let paint = Paint {
        fill: Some(Fill::Color(Color::Data { data: color.into() })),
        stroke: Some(Color::theme(edge_color)),
        stroke_width: Some(edge_width),
        opacity: None,
    };
    let (x, y) = (edge_width / 2.0, edge_width / 2.0);
    let shape =
        Shape::Rect { x, y, width: width - edge_width, height: height - edge_width, radius: 5.0, paint };
    Node::from(Kind::Drawing { width, height, shapes: vec![shape], areas: Vec::new() }).spoken("")
}

fn value_slider(label: String, setting: &str, value: f64, max: f64, value_text: String) -> Node {
    range_slider(label, setting, value, (0.0, max), value_text)
}

fn percent_slider(texts: &Texts, label: String, setting: &str, fraction: f64, min: f64, max: f64) -> Node {
    let value = (fraction * 100.0).round();
    range_slider(
        label,
        setting,
        value,
        (min, max),
        texts.t("percent", &[("n", texts.format_number(value, 0).into())]),
    )
}

fn range_slider(
    label: String,
    setting: &str,
    value: f64,
    (min, max): (f64, f64),
    value_text: String,
) -> Node {
    let action = format!("editor:{setting}");
    let slider = Kind::Slider {
        label,
        value: value.clamp(min, max).round(),
        min,
        max,
        step: 1.0,
        text: Some(value_text),
        color: None,
        live: true,
        action: action.clone(),
    };
    Node::from(slider).id(action)
}
