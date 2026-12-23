//! A view's nodes as GTK widgets. So far what a tab is made of; the rest comes with the cards.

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
    /// On a side bar: how many characters there's room for across it.
    pub side: Option<Side>,
    /// Folded out from a side bar.
    pub folded: bool,
    /// What's written with where nothing says another: on a tab in a colour of its own.
    pub ink: Option<Rgb>,
}

#[derive(Debug, Clone, Copy)]
pub struct Side {
    pub characters: usize,
    /// Its text too, not its icons alone.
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

    /// One of the theme's icons by name, or a character as it is.
    fn icon<'a>(&'a self, name: &'a str) -> &'a str {
        self.theme.icon(name).unwrap_or_else(|| {
            if name.chars().count() <= 2 {
                return name;
            }
            log::warn!("theme \"{}\": no icon \"{name}\"", self.theme.name);
            "?"
        })
    }

    /// A line of text, at the size the bar has for all its tabs.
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

    /// A frame's background.
    fn ground(&self, color: Option<&Color>) -> gdk::RGBA {
        self.color(Some(color.unwrap_or(&Color::theme("bgRaised"))))
    }

    /// The role of an icon that only has a text's colour: the CSS gives it that, and another under the pointer.
    /// A colour that means something stays, and so does what's written on a tab in a colour of its own.
    fn plain(&self, color: Option<&Color>) -> Option<&'static str> {
        match color {
            None => self.ink.is_none().then_some("text"),
            Some(color) => PLAIN.into_iter().find(|role| *color == Color::theme(role)),
        }
    }
}

/// A tab's plain icon: its class, beside its colour's.
pub const ICON: &str = "tab-icon";
/// The colours of a tab's icon that mean nothing by themselves; as classes too.
pub const PLAIN: [&str; 4] = ["text", "textSoft", "textDim", "buttonText"];
/// How wide a tab's line that moves along is at most, in pixels.
const MOST: f64 = 320.0;
/// A part of a tab with a click of its own: the class of its widget, whose name is the action.
pub const PART: &str = "part";

/// All of a tab, from its root: that may be a click of the whole tab, or its colour.
pub fn whole(root: &Node, look: &Look, short: bool) -> gtk::Widget {
    match &root.kind {
        // (a tab that's clicked may be tinted too)
        Kind::Press { child, .. } => whole(child, look, short),
        Kind::Tinted { color, at, length, runs, child } => {
            let (ground, ink) = look.theme.tint(color);
            let look = Look { ink: Some(ink), ..look.clone() };
            // (folded out over the screen it's on the fold's own ground, in the same colour)
            let line = (Head::new(*at, *length, *runs), rgba(ink, 1.0));
            Tint::new(&tab(child, &look, short), rgba(ground, 1.0), Some(line), look.side.is_some()).upcast()
        }
        // (a background is all of the tab's: its own room around what's in it is room enough)
        Kind::Frame { color, child, .. } => {
            let ground = look.ground(color.as_ref());
            Tint::new(&tab(child, look, short), ground, None, look.side.is_some()).upcast()
        }
        _ => tab(root, look, short),
    }
}

/// A tab's content, in full or `short`. On a side bar what's beside each other stands on top of each other.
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
        // (a part of the tab with a click of its own)
        Kind::Press { child, action, .. } => {
            let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            part.add_css_class(PART);
            part.set_widget_name(action);
            part.append(&tab(child, look, short));
            part.upcast()
        }
        // (nothing in a tab is used by itself)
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
            // (centred text does it itself, in all the height there is: no rounding twice; so does an app's icon)
            let centres = widget.is::<Centred>()
                || widget.is::<gtk::Image>()
                || widget.is::<Cover>()
                || widget.has_css_class(PART);
            widget.set_valign(if centres { gtk::Align::Fill } else { align });
        }
        // nothing to show takes no room, and no gap
        let size = |way| widget.measure(way, -1).1;
        widget.set_visible(size(gtk::Orientation::Horizontal) > 0 && size(gtk::Orientation::Vertical) > 0);
        line.append(&widget);
    }
    line.upcast()
}

/// Those of that kind in there.
pub fn all_in<T: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Vec<T> {
    if let Some(one) = widget.downcast_ref::<T>() {
        return vec![one.clone()];
    }
    let children = std::iter::successors(widget.first_child(), gtk::prelude::WidgetExt::next_sibling);
    children.flat_map(|child| all_in(&child)).collect()
}
