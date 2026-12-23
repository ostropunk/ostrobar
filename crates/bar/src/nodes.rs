//! The view of a tab as GTK widgets. The views of cards are in `elements.rs`.

use crate::{
    apps,
    bars::Bars,
    canvas::Canvas,
    centred::Centred,
    cover::Cover,
    pane::{Form, Pane},
    playhead::{Head, Tint},
    style::rgba,
};
use gtk::{gdk, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    side,
    theme::{Rgb, Theme},
};
use ostrobar_protocol::{
    look::{Align, Color},
    node::{Kind, Node, Only},
};
use std::rc::Rc;

/// What a tab is drawn with.
#[derive(Debug, Clone)]
pub struct Look {
    pub theme: Rc<Theme>,
    /// Set on a side bar: how much a tab has room for there.
    pub side: Option<Side>,
    /// Whether this is the part that is folded out from a side bar.
    pub folded: bool,
    /// The colour for what has no colour of its own, on a tab that has its own background. None on an
    /// ordinary tab, where the theme's text colour is used.
    pub ink: Option<Rgb>,
}

#[derive(Debug, Clone, Copy)]
pub struct Side {
    pub characters: usize,
    /// Whether text is shown too, and not only icons.
    pub text: bool,
}

impl Look {
    fn shows(&self, node: &Node) -> bool {
        let here = match self.side {
            Some(_) => Only::Side,
            None if self.folded => Only::Folded,
            None => Only::Across,
        };
        node.only.is_none_or(|only| only == here)
    }

    pub fn colors(&self, colors: &[Color]) -> Vec<gdk::RGBA> {
        colors.iter().map(|color| self.color(Some(color))).collect()
    }

    fn color(&self, color: Option<&Color>) -> gdk::RGBA {
        let color = color.map_or(Some(self.ink.unwrap_or(self.theme.role("text"))), |c| self.theme.color(c));
        color.map_or(gdk::RGBA::TRANSPARENT, |c| rgba(c, 1.0))
    }

    /// Returns the theme's icon with this name. A name of one or two characters is used as it is.
    fn icon<'a>(&'a self, name: &'a str) -> &'a str {
        self.theme.icon(name).unwrap_or_else(|| {
            if name.chars().count() <= 2 {
                return name;
            }
            log::warn!("theme \"{}\": no icon \"{name}\"", self.theme.name);
            "?"
        })
    }

    /// Makes a line of text, in the text size that all tabs of the bar have. On a side bar it may become
    /// several rows, or only the icons in the text.
    pub fn text(&self, text: &str, color: Option<&Color>) -> gtk::Widget {
        let line = |text: &str| {
            Centred::new(text, self.theme.tab_text() as f32, false, Some(self.color(color)))
                .upcast::<gtk::Widget>()
        };
        let Some(side) = self.side else { return line(text) };
        let rows = side.text.then(|| side::rows(text, side.characters)).flatten();
        let rows = rows.unwrap_or_else(|| vec![side::glyphs(text)]);
        let rows: Vec<_> = rows.into_iter().filter(|r| !r.is_empty()).collect();
        match &rows[..] {
            [one] => line(one),
            rows => {
                let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
                rows.iter().for_each(|row| all.append(&line(row)));
                all.upcast()
            }
        }
    }

    pub fn glyph(&self, text: &str, color: Option<&Color>) -> gtk::Widget {
        let glyph = |color| Centred::new(text, self.theme.tab_icon() as f32, true, color);
        let Some(role) = self.plain(color) else { return glyph(Some(self.color(color))).upcast() };
        let glyph = glyph(None);
        glyph.set_css_classes(&[ICON, role]);
        glyph.upcast()
    }

    /// Returns the background colour of a frame.
    fn ground(&self, color: Option<&Color>) -> gdk::RGBA {
        self.color(Some(color.unwrap_or(&Color::theme("bgRaised"))))
    }

    /// Returns the colour role of an icon that only has an ordinary text colour. The CSS then gives it that
    /// colour, and another one under the pointer. A colour that means something never changes, and neither
    /// does what is on a tab with its own background.
    fn plain(&self, color: Option<&Color>) -> Option<&'static str> {
        match color {
            None => self.ink.is_none().then_some("text"),
            Some(color) => PLAIN.into_iter().find(|role| *color == Color::theme(role)),
        }
    }
}

/// The CSS class of a tab's icon that has an ordinary text colour. It has a class for the colour too.
pub const ICON: &str = "tab-icon";
/// The text colours that don't mean anything by themselves. They are also the names of CSS classes for a
/// tab's icons.
pub const PLAIN: [&str; 4] = ["text", "textSoft", "textDim", "buttonText"];
/// The most width of a line that rolls on a tab, in pixels at 100 % scale.
const MOST: f64 = 320.0;
/// The CSS class of a part of a tab that can be clicked by itself. The name of the widget is its action.
pub const PART: &str = "part";

/// Makes the whole content of a tab, starting at its root. The root may make the whole tab clickable, or give
/// it a background.
pub fn whole(root: &Node, look: &Look, short: bool) -> gtk::Widget {
    match &root.kind {
        // A tab that can be clicked may also have a background of its own.
        Kind::Press { child, .. } => whole(child, look, short),
        Kind::Tinted { color, at, length, runs, child } => {
            let (ground, ink) = look.theme.tint(color);
            let look = Look { ink: Some(ink), ..look.clone() };
            // The line that shows how far something has played has the same colour as the text.
            let line = (Head::new(*at, *length, *runs), rgba(ink, 1.0));
            Tint::new(&tab(child, &look, short), rgba(ground, 1.0), Some(line), look.side.is_some()).upcast()
        }
        // The background covers the whole tab. The tab's usual space around its content is enough, so there
        // is no extra padding.
        Kind::Frame { color, child, .. } => {
            let ground = look.ground(color.as_ref());
            Tint::new(&tab(child, look, short), ground, None, look.side.is_some()).upcast()
        }
        _ => tab(root, look, short),
    }
}

/// Makes the content of a tab, in full or in its `short` form. On a side bar, elements that would be beside
/// each other are placed below each other.
pub fn tab(node: &Node, look: &Look, short: bool) -> gtk::Widget {
    match &node.kind {
        Kind::Text { text, color, .. } => look.text(text, color.as_ref()),
        Kind::Glyph { icon, color, breathes, .. } => {
            crate::elements::breathing(look.glyph(look.icon(icon), color.as_ref()), *breathes)
        }
        Kind::AppIcon { app, faint, .. } => {
            let icon = apps::icon(app, look.theme.tab_icon())
                .map_or_else(|| look.glyph(look.icon("app"), None), Cast::upcast);
            apps::faint(icon, *faint)
        }
        Kind::Badge { count } => look.text(&if *count > 99 { "99+".into() } else { count.to_string() }, None),
        Kind::Line { gap, align, children, .. } => {
            let way =
                if look.side.is_some() { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
            lay(way, *gap, *align, children, look, short)
        }
        Kind::Column { gap, align, children } => {
            lay(gtk::Orientation::Vertical, *gap, *align, children, look, short)
        }
        Kind::Frame { color, padding, child } => {
            let form = Form::Frame {
                padding: look.theme.space(*padding),
                radius: look.theme.sizes.radius as f32,
                color: look.ground(color.as_ref()),
            };
            let frame = Pane::new(form, gtk::AccessibleRole::Generic);
            tab(child, look, short).set_parent(&frame);
            frame.upcast()
        }
        Kind::Rolling { text, color, .. } => {
            if look.side.is_some() {
                return look.text(text, color.as_ref());
            }
            let (scale, most) = (look.theme.px(100.0) as f32 / 100.0, look.theme.px(MOST));
            let (px, color) = (look.theme.tab_text() as f32, look.color(color.as_ref()));
            Centred::rolling(text, px, false, color, (scale, most, look.theme.reduce_motion)).upcast()
        }
        Kind::Cover { path, icon, .. } => {
            let (side, ink) = (look.theme.tab_icon(), look.color(None));
            let icon = Centred::new(look.icon(icon), side as f32 * 0.7, true, Some(ink));
            let id = node.id.as_deref().unwrap_or_default();
            Cover::new(id, path, icon, side, look.theme.px(3.0) as f32, ink.with_alpha(0.15)).upcast()
        }
        Kind::Bars { values, direction, colors } => {
            Bars::new(values, *direction, look.colors(colors), &look.theme, look.side.is_some()).upcast()
        }
        // A part of the tab that can be clicked by itself.
        Kind::Press { child, action, .. } => {
            let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            part.add_css_class(PART);
            part.set_widget_name(action);
            part.append(&tab(child, look, short));
            part.upcast()
        }
        // Nothing inside a drawing on a tab can be clicked by itself.
        Kind::Drawing { width, height, shapes, .. } => {
            let canvas = Canvas::new(*width, *height, shapes, &[], &look.theme, |_: &str| {});
            canvas.fix_size();
            canvas.upcast()
        }
        Kind::Unknown => gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast(),
        _ => {
            log::warn!("a tab can't show this yet: {:?}", std::mem::discriminant(&node.kind));
            gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast()
        }
    }
}

fn lay(
    way: gtk::Orientation,
    gap: f32,
    align: Align,
    children: &[Node],
    look: &Look,
    short: bool,
) -> gtk::Widget {
    let line = gtk::Box::new(way, look.theme.space(gap));
    let align = match align {
        _ if look.side.is_some() => gtk::Align::Center,
        Align::Start => gtk::Align::Start,
        Align::Center => gtk::Align::Center,
        Align::End => gtk::Align::End,
        Align::Fill => gtk::Align::Fill,
    };
    for child in children.iter().filter(|c| look.shows(c) && !(short && c.extra)) {
        let widget = tab(child, look, short);
        if way == gtk::Orientation::Vertical {
            widget.set_halign(align);
        } else {
            // These widgets centre themselves in all the height they get, so that their position isn't
            // rounded twice.
            let centres = widget.is::<Centred>()
                || widget.is::<gtk::Image>()
                || widget.is::<Cover>()
                || widget.has_css_class(PART);
            widget.set_valign(if centres { gtk::Align::Fill } else { align });
        }
        // An element with nothing to show is hidden, so that it takes no space and leaves no gap.
        let size = |way| widget.measure(way, -1).1;
        widget.set_visible(size(gtk::Orientation::Horizontal) > 0 && size(gtk::Orientation::Vertical) > 0);
        line.append(&widget);
    }
    line.upcast()
}

/// Returns all widgets of this type in `widget`, or only `widget` itself if it is of this type.
pub fn all_in<T: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Vec<T> {
    if let Some(one) = widget.downcast_ref::<T>() {
        return vec![one.clone()];
    }
    let children = std::iter::successors(widget.first_child(), gtk::prelude::WidgetExt::next_sibling);
    children.flat_map(|child| all_in(&child)).collect()
}
