//! Checks a view before the bar draws it.
//!
//! There are two kinds of problems. A serious one makes the bar refuse the view and keep showing the last
//! good one. A lesser one is only reported to the pill's author, and the view is still shown. Something
//! missing for a screen reader is only reported, so that a pill made by someone else still works.

use crate::{
    drawing::{Area, Fill, Paint, Shape},
    look::{Color, SPACING_STEPS},
    message::Popup,
    node::{ChoiceItem, Kind, Node},
    view::View,
};
use std::collections::HashSet;

/// The longest line that either side reads, in bytes. [`crate::line::read_line`] takes it as its limit.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;
/// The most elements that one view may have, and how deep they may be nested.
pub const MAX_NODES: usize = 2000;
pub const MAX_DEPTH: usize = 32;
/// The most shapes and areas in one view, counted over all its drawings.
pub const MAX_SHAPES: usize = 5000;
/// The longest side of a surface, in pixels.
pub const MAX_SURFACE_PIXELS: u32 = 16_384;
/// The greatest height of a cover, in rows of text.
pub const MAX_COVER_ROWS: u16 = 20;
/// The most bars in one `bars` element.
pub const MAX_BARS: usize = 128;

/// The most problems of each kind that are kept, so that a view with mistakes everywhere doesn't fill the
/// log.
const MAX_PROBLEMS: usize = 20;
/// The most popups in one group.
pub const MAX_POPUPS: usize = 8;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Serious problems. If there are any, the view isn't drawn.
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl Report {
    pub fn is_accepted(&self) -> bool {
        self.errors.is_empty()
    }
    fn merge(&mut self, other: Self) {
        other.errors.into_iter().for_each(|problem| self.add_error(problem));
        other.warnings.into_iter().for_each(|problem| self.add_warning(problem));
    }
    fn add_error(&mut self, problem: String) {
        if self.errors.len() < MAX_PROBLEMS {
            self.errors.push(problem);
        }
    }
    fn add_warning(&mut self, problem: String) {
        if self.warnings.len() < MAX_PROBLEMS {
            self.warnings.push(problem);
        }
    }
}

pub fn check_view(view: &View) -> Report {
    let mut checker = ViewChecker::default();
    checker.check_node(&view.root, 1);
    let ViewChecker { mut report, ids, picked_ids, .. } = checker;
    for id in picked_ids.into_iter().filter(|id| !ids.contains(id)) {
        if report.is_accepted() {
            report.add_warning(format!("picks: no \"{id}\" in the view"));
        }
    }
    if view.title.trim().is_empty() {
        report.add_warning("the view has no title for a screen reader".into());
    }
    // A view that was too big wasn't read to its end, so some of its ids may be unknown here.
    if let Some(id) = view.focus.as_deref().filter(|id| report.is_accepted() && !ids.contains(id)) {
        report.add_warning(format!("focus: no \"{id}\" in the view"));
    }
    report
}

/// Checks a group of popups, and the element that comes after the last one. Each popup must have an id of its
/// own.
pub fn check_popups(popups: &[Popup], last_element: Option<&Node>) -> Report {
    let mut report = Report::default();
    if popups.len() > MAX_POPUPS {
        report.add_error(format!("more than {MAX_POPUPS} popups"));
    }
    for (i, popup) in popups.iter().enumerate() {
        if popups[..i].iter().any(|other| other.id == popup.id) {
            report.add_error(format!("popup \"{}\" is there twice", popup.id));
        }
        report.merge(check_view(&popup.view));
    }
    if let Some(last_element) = last_element {
        let mut checker = ViewChecker::default();
        checker.check_node(last_element, 1);
        report.merge(checker.report);
    }
    report
}

/// Checks the whole view with the new nodes in place. Each node may be fine by itself, and still make the
/// view too big or use an id that is already taken. If the result is refused, `view` is left as it was.
pub fn update_view(view: &mut View, nodes: Vec<Node>) -> Report {
    let mut new_view = view.clone();
    if let Err(problem) = new_view.replace_nodes(nodes) {
        return Report { errors: vec![problem], warnings: vec![] };
    }
    let report = self::check_view(&new_view);
    if report.is_accepted() {
        *view = new_view;
    }
    report
}

#[derive(Default)]
struct ViewChecker<'a> {
    report: Report,
    ids: HashSet<&'a str>,
    /// The ids of the `choices` that text fields control with `picks`.
    picked_ids: Vec<&'a str>,
    node_count: usize,
    shape_count: usize,
    is_stopped: bool,
}

impl<'a> ViewChecker<'a> {
    fn check_node(&mut self, node: &'a Node, depth: usize) {
        if self.is_stopped {
            return;
        }
        self.node_count += 1;
        if self.node_count > MAX_NODES {
            return self.stop_check(format!("more than {MAX_NODES} elements"));
        }
        if depth > MAX_DEPTH {
            return self.stop_check(format!("more than {MAX_DEPTH} elements inside each other"));
        }
        if let Some(id) = node.id.as_deref()
            && !self.ids.insert(id)
        {
            self.report.add_error(format!("the id \"{id}\" is there twice"));
        }
        self.check_kind(node);
        for child in node.children() {
            self.check_node(child, depth + 1);
        }
    }

    /// Stops the check because the view is too big. Checking the rest would only waste time.
    fn stop_check(&mut self, problem: String) {
        self.is_stopped = true;
        self.report.add_error(problem);
    }

    /// Checks what each type of element must have. A type that needs more than a line or two has a function
    /// of its own below.
    fn check_kind(&mut self, node: &'a Node) {
        match &node.kind {
            Kind::Text { color, .. }
            | Kind::Marquee { color, .. }
            | Kind::Rich { color, .. }
            | Kind::Glyph { color, .. }
            | Kind::Row { color, .. } => self.check_color(color.as_ref()),
            Kind::Button { label, icon, action, .. } if label.is_empty() => {
                self.check_button_without_label(node, icon, action);
            }
            Kind::Slider { label, value, min, max, step, color, .. } => {
                self.check_color(color.as_ref());
                self.check_slider(label, [*value, *min, *max, *step]);
            }
            Kind::Meter { label, value, color, .. } => {
                self.check_color(color.as_ref());
                self.check_meter(node, label, *value);
            }
            Kind::Choices { items, marked, action, rows, .. } => {
                self.require_id(node, &format!("choices \"{action}\""));
                self.check_choices(items, marked, action, *rows);
            }
            Kind::TextField { label, picks, .. } => {
                self.picked_ids.extend(picks.as_deref());
                self.check_field(node, label);
            }
            Kind::SecretField { label, .. } => self.check_field(node, label),
            Kind::TextArea { label, rows, .. } => {
                self.check_field(node, label);
                self.require_rows(*rows, &format!("field \"{label}\": no rows"));
            }
            Kind::TimeField { label, minutes, .. } => {
                self.check_field(node, label);
                if *minutes >= 24 * 60 {
                    self.report.add_error(format!("field \"{label}\": {minutes} minutes is past midnight"));
                }
            }
            Kind::Picture { path, ratio } => self.check_picture(node, path, *ratio),
            Kind::Cover { icon, rows, .. } => self.check_cover(node, icon, *rows),
            Kind::Bars { values, colors, .. } => self.check_bars(node, values, colors),
            Kind::Playhead { at, length, step, action, .. } => {
                self.require_spoken(node, &format!("playhead \"{action}\""));
                self.check_play_time(*at, *length);
                if !(step.is_finite() && *step > 0.0) {
                    self.report.add_error(format!("playhead \"{action}\": step must be above 0"));
                }
            }
            Kind::Tinted { color, at, length, .. } => {
                self.check_color(Some(color));
                self.check_play_time(*at, *length);
            }
            Kind::Column { gap, .. } | Kind::Line { gap, .. } | Kind::Table { gap, .. } => {
                self.check_spacing("gap", *gap);
            }
            Kind::Grid { columns, gap, .. } => {
                self.check_spacing("gap", *gap);
                if *columns == 0 {
                    self.report.add_error("a grid with no columns".into());
                }
            }
            Kind::Scroll { rows, .. } => {
                self.require_id(node, "a scroll");
                self.require_rows(*rows, "a scroll with no rows");
            }
            Kind::Frame { color, padding, .. } => {
                self.check_color(color.as_ref());
                self.check_spacing("padding", *padding);
            }
            Kind::Press { action, .. } => self.require_spoken(node, &format!("press \"{action}\"")),
            Kind::Group { current, children, .. } => {
                if !children.iter().any(|child| contains_id(child, current)) {
                    self.report.add_warning(format!("group: no \"{current}\" in it"));
                }
            }
            Kind::Drawing { width, height, shapes, areas } => {
                self.check_size("drawing", *width, *height);
                self.check_drawing(node, shapes, areas);
            }
            Kind::Pad { width, height, shapes, x, y, step, action } => {
                self.check_size("pad", *width, *height);
                self.require_spoken(node, &format!("pad \"{action}\""));
                self.check_pad(shapes, [*x, *y], *step, action);
            }
            Kind::Surface { width, height, rows, action, .. } => {
                self.require_rows(*rows, &format!("surface \"{action}\" with no rows"));
                self.check_surface(node, *width, *height, action);
            }
            Kind::Heading { .. }
            | Kind::AppIcon { .. }
            | Kind::Avatar { .. }
            | Kind::Button { .. }
            | Kind::Chip { .. }
            | Kind::Toggle { .. }
            | Kind::DropDown { .. }
            | Kind::Badge { .. }
            | Kind::Separator
            | Kind::Stack { .. }
            | Kind::Unknown => {}
        }
    }

    fn check_button_without_label(&mut self, node: &Node, icon: &str, action: &str) {
        if icon.is_empty() {
            self.report.add_error(format!("button \"{action}\" has neither label nor icon"));
        } else {
            self.require_spoken(node, &format!("button \"{action}\" (an icon alone)"));
        }
    }

    fn check_surface(&mut self, node: &Node, width: u32, height: u32, action: &str) {
        if width > MAX_SURFACE_PIXELS || height > MAX_SURFACE_PIXELS {
            self.report
                .add_error(format!("a surface of {width} × {height}: more than {MAX_SURFACE_PIXELS} a side"));
        }
        self.require_spoken(node, &format!("surface \"{action}\""));
    }

    fn check_slider(&mut self, label: &str, numbers: [f64; 4]) {
        let [_, min, max, step] = numbers;
        if !(min < max && step > 0.0 && numbers.iter().all(|n| n.is_finite())) {
            self.report.add_error(format!("slider \"{label}\": min must be below max, and step above 0"));
        }
    }

    fn check_meter(&mut self, node: &Node, label: &str, value: f64) {
        if !(0.0..=1.0).contains(&value) {
            self.report.add_error(format!("meter \"{label}\": {value} is not from 0 to 1"));
        }
        if label.is_empty() {
            self.require_spoken_or_empty(node, "a meter without a label");
        }
    }

    fn check_choices(&mut self, items: &[ChoiceItem], current: &str, action: &str, rows: u16) {
        self.require_rows(rows, &format!("choices \"{action}\" with no rows"));
        // Each item counts as an element, as a row would.
        self.node_count += items.len();
        if self.node_count > MAX_NODES {
            return self.stop_check(format!("more than {MAX_NODES} elements"));
        }
        let mut ids = HashSet::new();
        for item in items {
            self.check_color(item.color.as_ref());
            if !ids.insert(item.id.as_str()) {
                self.report.add_error(format!("choices \"{action}\": \"{}\" is there twice", item.id));
            }
            if item.spoken_text().trim().is_empty() {
                self.report.add_warning(format!("choices \"{action}\": \"{}\" has no label", item.id));
            }
        }
        if !items.is_empty() && !ids.contains(current) {
            self.report.add_warning(format!("choices \"{action}\": no \"{current}\" in it"));
        }
    }

    fn check_field(&mut self, node: &Node, label: &str) {
        self.require_id(node, &format!("field \"{label}\""));
        if label.trim().is_empty() {
            self.require_spoken(node, "a field without a label");
        }
    }

    fn check_picture(&mut self, node: &Node, path: &str, ratio: Option<f32>) {
        self.require_spoken_or_empty(node, &format!("picture \"{path}\""));
        if let Some(ratio) = ratio
            && !(0.1..=10.0).contains(&ratio)
        {
            self.report.add_error(format!("picture \"{path}\": the ratio {ratio} is not from 0.1 to 10"));
        }
    }

    fn check_cover(&mut self, node: &Node, icon: &str, rows: u16) {
        self.require_spoken_or_empty(node, &format!("cover \"{icon}\""));
        if !(1..=MAX_COVER_ROWS).contains(&rows) {
            self.report.add_error(format!("cover \"{icon}\": {rows} rows is not from 1 to {MAX_COVER_ROWS}"));
        }
    }

    fn check_bars(&mut self, node: &Node, values: &[f32], colors: &[Color]) {
        self.require_spoken_or_empty(node, "bars");
        colors.iter().for_each(|color| self.check_color(Some(color)));
        if colors.is_empty() {
            self.report.add_error("bars: no colours".into());
        }
        if !(1..=MAX_BARS).contains(&values.len()) {
            self.report.add_error(format!("bars: {} of them is not from 1 to {MAX_BARS}", values.len()));
        }
        if let Some(value) = values.iter().find(|value| !(0.0..=1.0).contains(*value)) {
            self.report.add_error(format!("bars: {value} is not from 0 to 1"));
        }
    }

    fn check_drawing(&mut self, node: &Node, shapes: &[Shape], areas: &[Area]) {
        if node.spoken.is_none() {
            self.report.add_warning("a drawing needs spoken, or \"\" when it's only for show".into());
        }
        if !self.add_shapes(shapes.len() + areas.len()) {
            return;
        }
        shapes.iter().for_each(|shape| self.check_shape(shape));
        for area in areas {
            self.check_finite("an area", &[area.x, area.y, area.width, area.height]);
            if area.spoken.trim().is_empty() {
                self.report.add_warning(format!("area \"{}\" needs spoken", area.action));
            }
        }
    }

    fn check_pad(&mut self, shapes: &[Shape], position: [Option<f32>; 2], step: f32, action: &str) {
        if !self.add_shapes(shapes.len()) {
            return;
        }
        shapes.iter().for_each(|shape| self.check_shape(shape));
        if position == [None, None] {
            self.report.add_error(format!("pad \"{action}\": neither x nor y"));
        }
        if let Some(coordinate) =
            position.into_iter().flatten().find(|coordinate| !(0.0..=1.0).contains(coordinate))
        {
            self.report.add_error(format!("pad \"{action}\": {coordinate} is not from 0 to 1"));
        }
        if !(step > 0.0 && step <= 1.0) {
            self.report.add_error(format!("pad \"{action}\": step must be above 0, at most 1"));
        }
    }

    /// Counts more shapes. Returns false if there are now too many.
    fn add_shapes(&mut self, added_count: usize) -> bool {
        self.shape_count += added_count;
        if self.shape_count > MAX_SHAPES {
            self.stop_check(format!("more than {MAX_SHAPES} shapes"));
        }
        !self.is_stopped
    }

    fn check_play_time(&mut self, position: f64, length: f64) {
        if ![position, length].iter().all(|time| time.is_finite() && *time >= 0.0) {
            self.report.add_error(format!("{position} of {length} seconds is no time"));
        }
    }

    fn check_shape(&mut self, shape: &Shape) {
        match shape {
            Shape::Rect { x, y, width, height, radius, paint } => {
                self.check_finite("a rect", &[*x, *y, *width, *height, *radius]);
                self.check_paint(paint);
            }
            Shape::Circle { x, y, radius, paint } => {
                self.check_finite("a circle", &[*x, *y, *radius]);
                self.check_paint(paint);
            }
            Shape::Path { paint, .. } => self.check_paint(paint),
            Shape::Text { x, y, color, .. } => {
                self.check_finite("a text", &[*x, *y]);
                self.check_color(color.as_ref());
            }
            Shape::Unknown => {}
        }
    }

    fn check_paint(&mut self, paint: &Paint) {
        match &paint.fill {
            Some(Fill::Color(color)) => self.check_color(Some(color)),
            Some(Fill::Gradient { colors, from, to }) => {
                if colors.len() < 2 {
                    self.report.add_error("a gradient needs two colours or more".into());
                }
                self.check_finite("a gradient", &[from[0], from[1], to[0], to[1]]);
                for color in colors {
                    self.check_color(Some(color));
                }
            }
            None => {}
        }
        self.check_color(paint.stroke.as_ref());
        self.check_finite("a stroke", &[paint.stroke_width.unwrap_or(1.0)]);
        if paint.opacity.is_some_and(|opacity| !(0.0..=1.0).contains(&opacity)) {
            self.report.add_error("an opacity that's not from 0 to 1".into());
        }
    }

    /// Checks a colour. An unknown name may come from a newer version, so it is only reported, and the
    /// element gets its usual colour. A fixed colour is always a mistake.
    fn check_color(&mut self, color: Option<&Color>) {
        let Some((color, problem)) = color.and_then(|color| color.problem().map(|problem| (color, problem)))
        else {
            return;
        };
        match color {
            Color::Theme(name) if !name.starts_with('#') => self.report.add_warning(problem),
            _ => self.report.add_error(problem),
        }
    }

    fn check_spacing(&mut self, field_name: &str, value: f32) {
        if !SPACING_STEPS.contains(&value) {
            self.report.add_error(format!("{field_name} {value} is not one of the steps {SPACING_STEPS:?}"));
        }
    }

    fn check_size(&mut self, element_name: &str, width: f32, height: f32) {
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            self.report.add_error(format!("a {element_name} of {width} × {height}"));
        }
    }

    /// Refuses infinite numbers. A number that is too big for an `f32` is read as infinite.
    fn check_finite(&mut self, element_name: &str, numbers: &[f32]) {
        if !numbers.iter().all(|number| number.is_finite()) {
            self.report.add_error(format!("{element_name} with a number that's too big"));
        }
    }

    fn require_id(&mut self, node: &Node, element_name: &str) {
        if node.id.as_deref().is_none_or(str::is_empty) {
            self.report.add_error(format!("{element_name} needs an id"));
        }
    }

    fn require_spoken(&mut self, node: &Node, element_name: &str) {
        if node.spoken.as_deref().is_none_or(|text| text.trim().is_empty()) {
            self.report.add_warning(format!("{element_name} needs spoken: what it is, in words"));
        }
    }

    /// Like `require_spoken`, but `""` is also allowed, for something that is only decoration.
    fn require_spoken_or_empty(&mut self, node: &Node, element_name: &str) {
        if node.spoken.is_none() {
            self.require_spoken(node, element_name);
        }
    }

    fn require_rows(&mut self, rows: u16, problem: &str) {
        if rows == 0 {
            self.report.add_error(problem.into());
        }
    }
}

fn contains_id(node: &Node, id: &str) -> bool {
    node.id.as_deref() == Some(id) || node.children().iter().any(|child| contains_id(child, id))
}
