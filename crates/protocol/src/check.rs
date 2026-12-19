//! What the bar looks at before it draws a view. Two kinds of problem: one that gets the view refused
//! (the last good one stays), and one that's only reported (the view shows, its maker is told).
//! What a screen reader would miss is reported, never refused: someone else's pill still works.

use crate::{
    drawing::{Fill, Paint, Shape},
    look::{Color, STEPS},
    message::Popup,
    node::{Kind, Node},
    view::View,
};
use std::collections::HashSet;

/// The longest line either side reads, in bytes ([`crate::line::read`]'s limit).
pub const LINE: usize = 1024 * 1024;
/// How much one view may hold.
pub const NODES: usize = 2000;
pub const DEPTH: usize = 32;
/// Shapes and areas, in all the view's drawings together.
pub const SHAPES: usize = 5000;
/// A side of a surface.
pub const PIXELS: u32 = 16_384;
/// How many rows high a cover is at most.
pub const COVER: u16 = 20;
/// Bars beside each other.
pub const BARS: usize = 128;

/// At most this many problems of each kind are kept: a view that's wrong throughout shan't fill the log.
const KEPT: usize = 20;
/// At most this many popups in a group.
pub const POPUPS: usize = 8;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Any of these, and the view isn't drawn.
    pub refused: Vec<String>,
    pub reported: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.refused.is_empty()
    }
    fn add(&mut self, other: Self) {
        other.refused.into_iter().for_each(|what| self.refuse(what));
        other.reported.into_iter().for_each(|what| self.report(what));
    }
    fn refuse(&mut self, what: String) {
        if self.refused.len() < KEPT {
            self.refused.push(what);
        }
    }
    fn report(&mut self, what: String) {
        if self.reported.len() < KEPT {
            self.reported.push(what);
        }
    }
}

pub fn view(view: &View) -> Report {
    let mut check = Check::default();
    check.node(&view.root, 1);
    let Check { mut report, ids, picks, .. } = check;
    for id in picks.into_iter().filter(|id| !ids.contains(id)) {
        if report.ok() {
            report.report(format!("picks: no \"{id}\" in the view"));
        }
    }
    if view.name.trim().is_empty() {
        report.report("the view has no name for a screen reader".into());
    }
    // a view that was too big wasn't read to its end: its ids aren't all known
    if let Some(id) = view.focus.as_deref().filter(|id| report.ok() && !ids.contains(id)) {
        report.report(format!("focus: no \"{id}\" in the view"));
    }
    report
}

/// Popups, each with its id once, and what's after them.
pub fn popups(popups: &[Popup], more: Option<&Node>) -> Report {
    let mut all = Report::default();
    if popups.len() > POPUPS {
        all.refuse(format!("more than {POPUPS} popups"));
    }
    for (i, popup) in popups.iter().enumerate() {
        if popups[..i].iter().any(|one| one.id == popup.id) {
            all.refuse(format!("popup \"{}\" is there twice", popup.id));
        }
        all.add(view(&popup.view));
    }
    if let Some(more) = more {
        let mut check = Check::default();
        check.node(more, 1);
        all.add(check.report);
    }
    all
}

/// The view with the nodes in their places, checked as a whole: each may be fine by itself, and the
/// view too big or an id there twice. `view` stays as it was when the new one is refused.
pub fn update(view: &mut View, nodes: Vec<Node>) -> Report {
    let mut next = view.clone();
    if let Err(why) = next.update(nodes) {
        return Report { refused: vec![why], reported: vec![] };
    }
    let report = self::view(&next);
    if report.ok() {
        *view = next;
    }
    report
}

#[derive(Default)]
struct Check<'a> {
    report: Report,
    ids: HashSet<&'a str>,
    /// What the fields pick in.
    picks: Vec<&'a str>,
    nodes: usize,
    shapes: usize,
    full: bool,
}

impl<'a> Check<'a> {
    fn node(&mut self, node: &'a Node, depth: usize) {
        if self.full {
            return;
        }
        self.nodes += 1;
        if self.nodes > NODES {
            return self.stop(format!("more than {NODES} parts"));
        }
        if depth > DEPTH {
            return self.stop(format!("more than {DEPTH} parts inside each other"));
        }
        if let Some(id) = node.id.as_deref()
            && !self.ids.insert(id)
        {
            self.report.refuse(format!("the id \"{id}\" is there twice"));
        }
        self.kind(node);
        for child in node.children() {
            self.node(child, depth + 1);
        }
    }

    /// Too big: what's left isn't worth the time.
    fn stop(&mut self, why: String) {
        self.full = true;
        self.report.refuse(why);
    }

    #[expect(clippy::too_many_lines, reason = "older than the rule")]
    fn kind(&mut self, node: &'a Node) {
        match &node.kind {
            Kind::Text { color, .. }
            | Kind::Rolling { color, .. }
            | Kind::Rich { color, .. }
            | Kind::Glyph { color, .. }
            | Kind::Row { color, .. } => {
                self.color(color.as_ref());
            }
            Kind::Button { label, icon, action, .. } if label.is_empty() => {
                if icon.is_empty() {
                    self.report.refuse(format!("button \"{action}\" has neither label nor icon"));
                } else {
                    self.needs_spoken(node, &format!("button \"{action}\" (an icon alone)"));
                }
            }
            Kind::Slider { label, value, min, max, step, color, .. } => {
                self.color(color.as_ref());
                if !(min < max && *step > 0.0 && [value, min, max, step].iter().all(|n| n.is_finite())) {
                    self.report
                        .refuse(format!("slider \"{label}\": min must be below max, and step above 0"));
                }
            }
            Kind::Meter { label, value, color, .. } => {
                self.color(color.as_ref());
                if !(0.0..=1.0).contains(value) {
                    self.report.refuse(format!("meter \"{label}\": {value} is not from 0 to 1"));
                }
                if label.is_empty() && node.spoken.is_none() {
                    self.needs_spoken(node, "a meter without a label");
                }
            }
            Kind::Choices { items, current, action, rows, .. } => {
                self.needs_id(node, &format!("choices \"{action}\""));
                if *rows == 0 {
                    self.report.refuse(format!("choices \"{action}\" with no rows"));
                }
                // (each is a part, as a row would be)
                self.nodes += items.len();
                if self.nodes > NODES {
                    return self.stop(format!("more than {NODES} parts"));
                }
                let mut ids = HashSet::new();
                for item in items {
                    self.color(item.color.as_ref());
                    if !ids.insert(item.id.as_str()) {
                        self.report.refuse(format!("choices \"{action}\": \"{}\" is there twice", item.id));
                    }
                    if item.said().trim().is_empty() {
                        self.report.report(format!("choices \"{action}\": \"{}\" has no label", item.id));
                    }
                }
                if !items.is_empty() && !ids.contains(current.as_str()) {
                    self.report.report(format!("choices \"{action}\": no \"{current}\" in it"));
                }
            }
            Kind::TextField { label, .. } | Kind::SecretField { label, .. } => {
                if let Kind::TextField { picks: Some(picks), .. } = &node.kind {
                    self.picks.push(picks);
                }
                self.needs_id(node, &format!("field \"{label}\""));
                self.needs_label(node, label, "a field");
            }
            Kind::TextArea { label, rows, .. } => {
                self.needs_id(node, &format!("field \"{label}\""));
                self.needs_label(node, label, "a field");
                if *rows == 0 {
                    self.report.refuse(format!("field \"{label}\": no rows"));
                }
            }
            Kind::TimeField { label, minutes, .. } => {
                self.needs_id(node, &format!("field \"{label}\""));
                self.needs_label(node, label, "a field");
                if *minutes >= 24 * 60 {
                    self.report.refuse(format!("field \"{label}\": {minutes} minutes is past midnight"));
                }
            }
            Kind::Picture { path, ratio } => {
                if node.spoken.is_none() {
                    self.needs_spoken(node, &format!("picture \"{path}\""));
                }
                if let Some(ratio) = ratio
                    && !(0.1..=10.0).contains(ratio)
                {
                    self.report
                        .refuse(format!("picture \"{path}\": the ratio {ratio} is not from 0.1 to 10"));
                }
            }
            Kind::Cover { icon, rows, .. } => {
                if node.spoken.is_none() {
                    self.needs_spoken(node, &format!("cover \"{icon}\""));
                }
                if !(1..=COVER).contains(rows) {
                    self.report.refuse(format!("cover \"{icon}\": {rows} rows is not from 1 to {COVER}"));
                }
            }
            Kind::Bars { values, colors, .. } => {
                if node.spoken.is_none() {
                    self.needs_spoken(node, "bars");
                }
                colors.iter().for_each(|color| self.color(Some(color)));
                if colors.is_empty() {
                    self.report.refuse("bars: no colours".into());
                }
                if !(1..=BARS).contains(&values.len()) {
                    self.report.refuse(format!("bars: {} of them is not from 1 to {BARS}", values.len()));
                }
                if let Some(value) = values.iter().find(|value| !(0.0..=1.0).contains(*value)) {
                    self.report.refuse(format!("bars: {value} is not from 0 to 1"));
                }
            }
            Kind::Playhead { at, length, step, action, .. } => {
                self.needs_spoken(node, &format!("playhead \"{action}\""));
                self.time(*at, *length);
                if !(step.is_finite() && *step > 0.0) {
                    self.report.refuse(format!("playhead \"{action}\": step must be above 0"));
                }
            }
            Kind::Tinted { color, at, length, .. } => {
                self.color(Some(color));
                self.time(*at, *length);
            }
            Kind::Column { gap, .. } | Kind::Line { gap, .. } | Kind::Table { gap, .. } => {
                self.step("gap", *gap)
            }
            Kind::Grid { columns, gap, .. } => {
                self.step("gap", *gap);
                if *columns == 0 {
                    self.report.refuse("a grid with no columns".into());
                }
            }
            Kind::Scroll { rows, .. } => {
                self.needs_id(node, "a scroll");
                if *rows == 0 {
                    self.report.refuse("a scroll with no rows".into());
                }
            }
            Kind::Frame { color, padding, .. } => {
                self.color(color.as_ref());
                self.step("padding", *padding);
            }
            Kind::Press { action, .. } => self.needs_spoken(node, &format!("press \"{action}\"")),
            Kind::Group { current, children, .. } => {
                if !children.iter().any(|child| has(child, current)) {
                    self.report.report(format!("group: no \"{current}\" in it"));
                }
            }
            Kind::Drawing { width, height, shapes, areas } => {
                self.size("drawing", *width, *height);
                if node.spoken.is_none() {
                    self.report.report("a drawing needs spoken, or \"\" when it's only for show".into());
                }
                self.shapes += shapes.len() + areas.len();
                if self.shapes > SHAPES {
                    return self.stop(format!("more than {SHAPES} shapes"));
                }
                for shape in shapes {
                    self.shape(shape);
                }
                for area in areas {
                    self.finite("an area", &[area.x, area.y, area.width, area.height]);
                    if area.spoken.trim().is_empty() {
                        self.report.report(format!("area \"{}\" needs spoken", area.action));
                    }
                }
            }
            Kind::Pad { width, height, shapes, x, y, step, action } => {
                self.size("pad", *width, *height);
                self.needs_spoken(node, &format!("pad \"{action}\""));
                self.shapes += shapes.len();
                if self.shapes > SHAPES {
                    return self.stop(format!("more than {SHAPES} shapes"));
                }
                shapes.iter().for_each(|shape| self.shape(shape));
                if x.is_none() && y.is_none() {
                    self.report.refuse(format!("pad \"{action}\": neither x nor y"));
                }
                if let Some(at) = [x, y].into_iter().flatten().find(|at| !(0.0..=1.0).contains(*at)) {
                    self.report.refuse(format!("pad \"{action}\": {at} is not from 0 to 1"));
                }
                if !(*step > 0.0 && *step <= 1.0) {
                    self.report.refuse(format!("pad \"{action}\": step must be above 0, at most 1"));
                }
            }
            Kind::Surface { width, height, action, .. } => {
                if *width > PIXELS || *height > PIXELS {
                    self.report.refuse(format!("a surface of {width} × {height}: more than {PIXELS} a side"));
                }
                self.needs_spoken(node, &format!("surface \"{action}\""));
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

    fn time(&mut self, at: f64, length: f64) {
        if ![at, length].iter().all(|time| time.is_finite() && *time >= 0.0) {
            self.report.refuse(format!("{at} of {length} seconds is no time"));
        }
    }

    fn shape(&mut self, shape: &Shape) {
        match shape {
            Shape::Rect { x, y, width, height, radius, paint } => {
                self.finite("a rect", &[*x, *y, *width, *height, *radius]);
                self.paint(paint);
            }
            Shape::Circle { x, y, radius, paint } => {
                self.finite("a circle", &[*x, *y, *radius]);
                self.paint(paint);
            }
            Shape::Path { paint, .. } => self.paint(paint),
            Shape::Text { x, y, color, .. } => {
                self.finite("a text", &[*x, *y]);
                self.color(color.as_ref());
            }
            Shape::Unknown => {}
        }
    }

    fn paint(&mut self, paint: &Paint) {
        match &paint.fill {
            Some(Fill::Color(color)) => self.color(Some(color)),
            Some(Fill::Gradient { colors, from, to }) => {
                if colors.len() < 2 {
                    self.report.refuse("a gradient needs two colours or more".into());
                }
                self.finite("a gradient", &[from[0], from[1], to[0], to[1]]);
                for color in colors {
                    self.color(Some(color));
                }
            }
            None => {}
        }
        self.color(paint.stroke.as_ref());
        self.finite("a stroke", &[paint.stroke_width.unwrap_or(1.0)]);
        if paint.opacity.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
            self.report.refuse("an opacity that's not from 0 to 1".into());
        }
    }

    /// A name this bar doesn't know may be a newer one's: the part gets its usual colour. A fixed
    /// colour is a mistake whatever the version.
    fn color(&mut self, color: Option<&Color>) {
        let Some((color, problem)) = color.and_then(|c| c.problem().map(|p| (c, p))) else { return };
        match color {
            Color::Theme(name) if !name.starts_with('#') => self.report.report(problem),
            _ => self.report.refuse(problem),
        }
    }

    fn step(&mut self, what: &str, value: f32) {
        if !STEPS.contains(&value) {
            self.report.refuse(format!("{what} {value} is not one of the steps {STEPS:?}"));
        }
    }

    fn size(&mut self, what: &str, width: f32, height: f32) {
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            self.report.refuse(format!("a {what} of {width} × {height}"));
        }
    }

    /// A number too big for an f32 is read as infinite.
    fn finite(&mut self, what: &str, numbers: &[f32]) {
        if !numbers.iter().all(|n| n.is_finite()) {
            self.report.refuse(format!("{what} with a number that's too big"));
        }
    }

    fn needs_id(&mut self, node: &Node, what: &str) {
        if node.id.as_deref().is_none_or(str::is_empty) {
            self.report.refuse(format!("{what} needs an id"));
        }
    }

    fn needs_spoken(&mut self, node: &Node, what: &str) {
        if node.spoken.as_deref().is_none_or(|s| s.trim().is_empty()) {
            self.report.report(format!("{what} needs spoken: what it is, in words"));
        }
    }

    fn needs_label(&mut self, node: &Node, label: &str, what: &str) {
        if label.trim().is_empty() {
            self.needs_spoken(node, &format!("{what} without a label"));
        }
    }
}

fn has(node: &Node, id: &str) -> bool {
    node.id.as_deref() == Some(id) || node.children().iter().any(|child| has(child, id))
}
