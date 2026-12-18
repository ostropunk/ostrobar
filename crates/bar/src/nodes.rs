//! A view's nodes as GTK widgets. So far what a tab is made of; the rest comes with the cards.

use crate::{
    apps,
    canvas::Canvas,
    centred::Centred,
    pane::{Form, Pane},
    style::rgba,
};
use gtk::{gdk, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{side, theme::Theme};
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

    fn color(&self, color: Option<&Color>) -> gdk::RGBA {
        let color = color.map_or(Some(self.theme.role("text")), |c| self.theme.color(c));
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
        Centred::new(text, self.theme.tab_icon() as f32, true, Some(self.color(color))).upcast()
    }
}

/// A tab's content, in full or `short`. On a side bar what's beside each other stands on top of each other.
pub fn tab(node: &Node, look: &Look, short: bool) -> gtk::Widget {
    match &node.kind {
        Kind::Text { text, color, .. } => look.text(text, color.as_ref()),
        Kind::Glyph { icon, color, .. } => look.glyph(look.icon(icon), color.as_ref()),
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
                color: look.color(Some(color.as_ref().unwrap_or(&Color::theme("bgRaised")))),
            };
            let frame = Pane::new(form, gtk::AccessibleRole::Generic);
            tab(child, look, short).set_parent(&frame);
            frame.upcast()
        }
        // (a tab's own click: the tab is what's pressed)
        Kind::Press { child, .. } => tab(child, look, short),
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
            let centres = widget.is::<Centred>() || widget.is::<gtk::Image>();
            widget.set_valign(if centres { gtk::Align::Fill } else { align });
        }
        // nothing to show takes no room, and no gap
        let size = |way| widget.measure(way, -1).1;
        widget.set_visible(size(gtk::Orientation::Horizontal) > 0 && size(gtk::Orientation::Vertical) > 0);
        line.append(&widget);
    }
    line.upcast()
}
