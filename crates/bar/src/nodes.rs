//! The view of a tab as GTK widgets. The views of cards are in `elements.rs`.

use crate::{
    apps,
    bars::Bars,
    canvas::Canvas,
    centred::CenteredText,
    cover::Cover,
    pane::{Pane, PaneForm},
    playhead::{PlayPosition, TintedTab},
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
    node::{BarKind, Kind, Node},
};
use std::rc::Rc;

/// What a tab is drawn with.
#[derive(Debug, Clone)]
pub struct TabLook {
    pub theme: Rc<Theme>,
    /// Set on a side bar: how much a tab has room for there.
    pub side: Option<SideRoom>,
    /// Whether this is the part that is folded out from a side bar.
    pub is_unfolded: bool,
    /// The colour for what has no colour of its own, on a tab that has its own background. None on an
    /// ordinary tab, where the theme's text colour is used.
    pub text_color: Option<Rgb>,
}

#[derive(Debug, Clone, Copy)]
pub struct SideRoom {
    pub characters: usize,
    /// Whether text is shown too, and not only icons.
    pub shows_text: bool,
}

impl TabLook {
    fn shows(&self, node: &Node) -> bool {
        let current_place = match self.side {
            Some(_) => BarKind::Side,
            None if self.is_unfolded => BarKind::Folded,
            None => BarKind::Across,
        };
        node.only.is_none_or(|only| only == current_place)
    }

    pub fn colors(&self, colors: &[Color]) -> Vec<gdk::RGBA> {
        colors.iter().map(|color| self.color(Some(color))).collect()
    }

    fn color(&self, color: Option<&Color>) -> gdk::RGBA {
        let color = color
            .map_or(Some(self.text_color.unwrap_or(self.theme.color_named("text"))), |c| self.theme.color(c));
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
    pub fn text_widget(&self, text: &str, color: Option<&Color>) -> gtk::Widget {
        let line_widget = |text: &str| {
            CenteredText::new(text, self.theme.tab_text_size() as f32, false, Some(self.color(color)))
                .upcast::<gtk::Widget>()
        };
        let Some(side) = self.side else { return line_widget(text) };
        let rows = side.shows_text.then(|| side::split_into_rows(text, side.characters)).flatten();
        let rows = rows.unwrap_or_else(|| vec![side::icons_in(text)]);
        let rows: Vec<_> = rows.into_iter().filter(|r| !r.is_empty()).collect();
        match &rows[..] {
            [row] => line_widget(row),
            rows => {
                let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
                rows.iter().for_each(|row| column.append(&line_widget(row)));
                column.upcast()
            }
        }
    }

    pub fn glyph(&self, text: &str, color: Option<&Color>) -> gtk::Widget {
        let new_glyph = |color| CenteredText::new(text, self.theme.tab_icon_size() as f32, true, color);
        let Some(role) = self.plain_role(color) else { return new_glyph(Some(self.color(color))).upcast() };
        let icon = new_glyph(None);
        icon.set_css_classes(&[ICON_CLASS, role]);
        icon.upcast()
    }

    /// Returns the background colour of a frame.
    fn background_color(&self, color: Option<&Color>) -> gdk::RGBA {
        self.color(Some(color.unwrap_or(&Color::theme("bgRaised"))))
    }

    /// Returns the colour role of an icon that only has an ordinary text colour. The CSS then gives it that
    /// colour, and another one under the pointer. A colour that means something never changes, and neither
    /// does what is on a tab with its own background.
    fn plain_role(&self, color: Option<&Color>) -> Option<&'static str> {
        match color {
            None => self.text_color.is_none().then_some("text"),
            Some(color) => PLAIN_COLORS.into_iter().find(|role| *color == Color::theme(role)),
        }
    }
}

/// The CSS class of a tab's icon that has an ordinary text colour. It has a class for the colour too.
pub const ICON_CLASS: &str = "tab-icon";
/// The text colours that don't mean anything by themselves. They are also the names of CSS classes for a
/// tab's icons.
pub const PLAIN_COLORS: [&str; 4] = ["text", "textSoft", "textDim", "buttonText"];
/// The most width of a line that rolls on a tab, in pixels at 100 % scale.
const MAX_ROLLING_WIDTH: f64 = 320.0;
/// The CSS class of a part of a tab that can be clicked by itself. The name of the widget is its action.
pub const CLICKABLE_PART_CLASS: &str = "part";

/// Makes the whole content of a tab, starting at its root. The root may make the whole tab clickable, or give
/// it a background.
pub fn whole_tab(root: &Node, look: &TabLook, is_short: bool) -> gtk::Widget {
    match &root.kind {
        // A tab that can be clicked may also have a background of its own.
        Kind::Press { child, .. } => whole_tab(child, look, is_short),
        Kind::Tinted { color, at, length, runs, child } => {
            let (background, text_color) = look.theme.tab_colors(color);
            let look = TabLook { text_color: Some(text_color), ..look.clone() };
            // The line that shows how far something has played has the same colour as the text.
            let position_line = (PlayPosition::new(*at, *length, *runs), rgba(text_color, 1.0));
            TintedTab::new(
                &tab_content(child, &look, is_short),
                rgba(background, 1.0),
                Some(position_line),
                look.side.is_some(),
            )
            .upcast()
        }
        // The background covers the whole tab. The tab's usual space around its content is enough, so there
        // is no extra padding.
        Kind::Frame { color, child, .. } => {
            let background = look.background_color(color.as_ref());
            TintedTab::new(&tab_content(child, look, is_short), background, None, look.side.is_some())
                .upcast()
        }
        _ => tab_content(root, look, is_short),
    }
}

/// Makes the content of a tab, in full, or in its short form if `is_short` is true. On a side bar, elements that would be beside
/// each other are placed below each other.
pub fn tab_content(node: &Node, look: &TabLook, is_short: bool) -> gtk::Widget {
    match &node.kind {
        Kind::Text { text, color, .. } => look.text_widget(text, color.as_ref()),
        Kind::Glyph { icon, color, breathes, .. } => {
            crate::elements::with_breathing(look.glyph(look.icon(icon), color.as_ref()), *breathes)
        }
        Kind::AppIcon { app, faint, .. } => {
            let icon = apps::icon(app, look.theme.tab_icon_size())
                .map_or_else(|| look.glyph(look.icon("app"), None), Cast::upcast);
            apps::dim_if(icon, *faint)
        }
        Kind::Badge { count } => {
            look.text_widget(&if *count > 99 { "99+".into() } else { count.to_string() }, None)
        }
        Kind::Line { gap, align, children, .. } => {
            let orientation =
                if look.side.is_some() { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
            lay_out(orientation, *gap, *align, children, look, is_short)
        }
        Kind::Column { gap, align, children } => {
            lay_out(gtk::Orientation::Vertical, *gap, *align, children, look, is_short)
        }
        Kind::Frame { color, padding, child } => {
            let form = PaneForm::Frame {
                padding: look.theme.spacing(*padding),
                radius: look.theme.sizes.radius as f32,
                color: look.background_color(color.as_ref()),
            };
            let frame = Pane::new(form, gtk::AccessibleRole::Generic);
            tab_content(child, look, is_short).set_parent(&frame);
            frame.upcast()
        }
        Kind::Rolling { text, color, .. } => {
            if look.side.is_some() {
                return look.text_widget(text, color.as_ref());
            }
            let (scale, max_width) =
                (look.theme.scaled_px(100.0) as f32 / 100.0, look.theme.scaled_px(MAX_ROLLING_WIDTH));
            let (px, color) = (look.theme.tab_text_size() as f32, look.color(color.as_ref()));
            CenteredText::rolling(text, px, false, color, (scale, max_width, look.theme.reduce_motion))
                .upcast()
        }
        Kind::Cover { path, icon, .. } => {
            let (side, text_color) = (look.theme.tab_icon_size(), look.color(None));
            let icon = CenteredText::new(look.icon(icon), side as f32 * 0.7, true, Some(text_color));
            let id = node.id.as_deref().unwrap_or_default();
            Cover::new(id, path, icon, side, look.theme.scaled_px(3.0) as f32, text_color.with_alpha(0.15))
                .upcast()
        }
        Kind::Bars { values, direction, colors } => {
            Bars::new(values, *direction, look.colors(colors), &look.theme, look.side.is_some()).upcast()
        }
        // A part of the tab that can be clicked by itself.
        Kind::Press { child, action, .. } => {
            let part = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            part.add_css_class(CLICKABLE_PART_CLASS);
            part.set_widget_name(action);
            part.append(&tab_content(child, look, is_short));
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

fn lay_out(
    orientation: gtk::Orientation,
    gap: f32,
    align: Align,
    children: &[Node],
    look: &TabLook,
    is_short: bool,
) -> gtk::Widget {
    let line = gtk::Box::new(orientation, look.theme.spacing(gap));
    let align = match align {
        _ if look.side.is_some() => gtk::Align::Center,
        Align::Start => gtk::Align::Start,
        Align::Center => gtk::Align::Center,
        Align::End => gtk::Align::End,
        Align::Fill => gtk::Align::Fill,
    };
    for child in children.iter().filter(|c| look.shows(c) && !(is_short && c.extra)) {
        let widget = tab_content(child, look, is_short);
        if orientation == gtk::Orientation::Vertical {
            widget.set_halign(align);
        } else {
            // These widgets centre themselves in all the height they get, so that their position isn't
            // rounded twice.
            let centers_itself = widget.is::<CenteredText>()
                || widget.is::<gtk::Image>()
                || widget.is::<Cover>()
                || widget.has_css_class(CLICKABLE_PART_CLASS);
            widget.set_valign(if centers_itself { gtk::Align::Fill } else { align });
        }
        // An element with nothing to show is hidden, so that it takes no space and leaves no gap.
        let natural_size = |direction| widget.measure(direction, -1).1;
        widget.set_visible(
            natural_size(gtk::Orientation::Horizontal) > 0 && natural_size(gtk::Orientation::Vertical) > 0,
        );
        line.append(&widget);
    }
    line.upcast()
}

/// Returns all widgets of this type in `widget`, or only `widget` itself if it is of this type.
pub fn find_all<T: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Vec<T> {
    if let Some(own_match) = widget.downcast_ref::<T>() {
        return vec![own_match.clone()];
    }
    let children = std::iter::successors(widget.first_child(), gtk::prelude::WidgetExt::next_sibling);
    children.flat_map(|child| find_all(&child)).collect()
}
