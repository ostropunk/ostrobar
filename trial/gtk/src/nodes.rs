//! A view's nodes as GTK widgets.

use crate::{canvas::Canvas, centred::Centred};
use gtk::{accessible::Property, gdk, pango, prelude::*};
use gtk4 as gtk;
use ostrobar_protocol::{
    look::{Align, Color, TextSize},
    node::{Kind, Node},
};
use std::collections::HashMap;
use trial_common::{ROW, UNIT, hex, icon};

pub type Ids = HashMap<String, gtk::Widget>;

pub fn rgba(color: &Color) -> gdk::RGBA {
    hex(color).and_then(|h| gdk::RGBA::parse(h).ok()).unwrap_or(gdk::RGBA::new(0.0, 0.0, 0.0, 0.0))
}

/// What a test reads: never a secret's text.
fn used(action: &str, value: &str) {
    eprintln!("action {action} {value}");
}

fn label(text: &str, size: TextSize, color: Option<&Color>, bold: bool) -> gtk::Label {
    let attributes = pango::AttrList::new();
    let px = (trial_common::text_px(size) * pango::SCALE as f32) as i32;
    attributes.insert(pango::AttrSize::new_size_absolute(px));
    if bold {
        attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
    }
    if let Some(color) = color {
        let c = rgba(color);
        let part = |v: f32| (v * 65535.0) as u16;
        attributes.insert(pango::AttrColor::new_foreground(part(c.red()), part(c.green()), part(c.blue())));
    }
    gtk::Label::builder().label(text).attributes(&attributes).xalign(0.0).build()
}

fn plain(text: &str) -> gtk::Label {
    label(text, TextSize::Body, None, false)
}

/// A label over what it names.
fn field(name: &str, what: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>)) -> gtk::Widget {
    let label = plain(name);
    label.add_css_class("soft");
    label.set_width_request(150);
    label.set_mnemonic_widget(Some(what));
    what.set_hexpand(true);
    what.update_property(&[Property::Label(name)]);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&label);
    line.append(what);
    line.upcast()
}

pub fn build(node: &Node, ids: &mut Ids) -> gtk::Widget {
    let mut focus = None;
    let widget: gtk::Widget = match &node.kind {
        Kind::Text { text, size, color, bold: false, wrap: false } => {
            Centred::new(text, trial_common::text_px(*size), false, color.as_ref().map(rgba)).upcast()
        }
        Kind::Text { text, size, color, bold, wrap } => {
            let l = label(text, *size, color.as_ref(), *bold);
            l.set_wrap(*wrap);
            if !wrap {
                l.set_ellipsize(pango::EllipsizeMode::None);
            }
            l.upcast()
        }
        Kind::Heading { text } => {
            let l = gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .accessible_role(gtk::AccessibleRole::Heading)
                .build();
            l.add_css_class("heading");
            l.upcast()
        }
        Kind::Glyph { icon: name, size, color } => {
            Centred::new(icon(name), trial_common::text_px(*size), true, color.as_ref().map(rgba)).upcast()
        }
        Kind::Button { label: text, icon: name, action, accent } => {
            let both =
                [icon(name), text].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ");
            let b = gtk::Button::with_label(&both);
            b.add_css_class("plain");
            if *accent {
                b.add_css_class("accent");
            }
            b.set_halign(gtk::Align::Start);
            let action = action.clone();
            b.connect_clicked(move |_| used(&action, ""));
            b.upcast()
        }
        Kind::Chip { label: text, on, action, .. } => {
            let b = gtk::ToggleButton::with_label(text);
            b.add_css_class("chip");
            b.set_active(*on);
            let action = action.clone();
            b.connect_toggled(move |b| used(&action, &b.is_active().to_string()));
            b.upcast()
        }
        Kind::Row { label: text, value, icon: name, color, action } => {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            line.set_height_request(ROW as i32);
            if !name.is_empty() {
                line.append(&Centred::new(
                    icon(name),
                    trial_common::text_px(TextSize::Medium),
                    true,
                    color.as_ref().map(rgba),
                ));
            }
            let body = trial_common::text_px(TextSize::Body);
            let l = Centred::new(text, body, false, Some(rgba(&Color::theme("textSoft"))));
            l.set_hexpand(true);
            line.append(&l);
            line.append(&Centred::new(value, body, false, color.as_ref().map(rgba)));
            match action {
                Some(action) => {
                    let b = gtk::Button::builder().child(&line).build();
                    b.add_css_class("row");
                    b.update_property(&[Property::Label(&format!("{text}, {value}"))]);
                    let action = action.clone();
                    b.connect_clicked(move |_| used(&action, ""));
                    b.upcast()
                }
                None => line.upcast(),
            }
        }
        Kind::Toggle { label: text, on, action, .. } => {
            let s = gtk::Switch::builder().active(*on).valign(gtk::Align::Center).build();
            s.update_property(&[Property::Label(text)]);
            let action = action.clone();
            s.connect_active_notify(move |s| used(&action, &s.is_active().to_string()));
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let l = plain(text);
            l.set_hexpand(true);
            line.append(&l);
            line.append(&s);
            focus = Some(s.upcast());
            line.upcast()
        }
        Kind::Slider { label: text, value, min, max, step, action, .. } => {
            let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, *min, *max, *step);
            s.set_value(*value);
            let action = action.clone();
            s.connect_value_changed(move |s| used(&action, &s.value().to_string()));
            let line = field(text, &s);
            focus = Some(s.upcast());
            line
        }
        Kind::TextField { label: text, placeholder, text: now, action, edited } => {
            let e = gtk::Entry::builder().placeholder_text(placeholder).text(now).build();
            let action = action.clone();
            e.connect_activate(move |e| used(&action, &e.text()));
            if let Some(edited) = edited.clone() {
                e.connect_changed(move |e| used(&edited, &e.text()));
            }
            let line = field(text, &e);
            focus = Some(e.upcast());
            line
        }
        Kind::SecretField { label: text, action, .. } => {
            let e = gtk::PasswordEntry::new();
            let action = action.clone();
            e.connect_activate(move |e| {
                used(&action, &format!("(secret, {} long)", e.text().chars().count()))
            });
            let line = field(text, &e);
            focus = Some(e.upcast());
            line
        }
        Kind::TimeField { label: text, minutes, action } => {
            let e = gtk::Entry::builder().text(format!("{:02}:{:02}", minutes / 60, minutes % 60)).build();
            let action = action.clone();
            e.connect_activate(move |e| used(&action, &e.text()));
            let line = field(text, &e);
            focus = Some(e.upcast());
            line
        }
        Kind::DropDown { label: text, options, value, action } => {
            let names: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
            let d = gtk::DropDown::from_strings(&names);
            d.set_selected(options.iter().position(|o| o.value == *value).unwrap_or(0) as u32);
            let (action, options) = (action.clone(), options.clone());
            d.connect_selected_notify(move |d| used(&action, &options[d.selected() as usize].value));
            let line = field(text, &d);
            focus = Some(d.upcast());
            line
        }
        Kind::Meter { label: text, value, .. } => {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let l = plain(text);
            l.set_hexpand(true);
            l.add_css_class("soft");
            line.append(&l);
            line.append(&plain(&format!("{:.0}%", value * 100.0)));
            let bar = gtk::ProgressBar::builder().fraction(*value).build();
            bar.update_property(&[Property::Label(text)]);
            let both = gtk::Box::new(gtk::Orientation::Vertical, 2);
            both.append(&line);
            both.append(&bar);
            both.upcast()
        }
        Kind::Separator => gtk::Separator::new(gtk::Orientation::Horizontal).upcast(),
        Kind::Column { gap, align, children } => lay(gtk::Orientation::Vertical, *gap, *align, children, ids),
        Kind::Line { gap, align, children, .. } => {
            lay(gtk::Orientation::Horizontal, *gap, *align, children, ids)
        }
        Kind::Scroll { rows, child } => {
            let s = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .propagate_natural_height(true)
                .max_content_height((f32::from(*rows) * ROW) as i32)
                .child(&build(child, ids))
                .build();
            s.upcast()
        }
        Kind::Drawing { width, height, shapes, areas } => {
            Canvas::new(*width, *height, shapes, areas, |action| used(action, "")).upcast()
        }
        // not in the recordings
        _ => gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast(),
    };
    let target = focus.unwrap_or_else(|| widget.clone());
    if let Some(spoken) = &node.spoken {
        target.update_property(&[Property::Label(spoken)]);
    }
    if let Some(id) = &node.id {
        ids.insert(id.clone(), target);
    }
    widget
}

fn lay(way: gtk::Orientation, gap: f32, align: Align, children: &[Node], ids: &mut Ids) -> gtk::Widget {
    let b = gtk::Box::new(way, (gap * UNIT) as i32);
    let align = match align {
        Align::Start => gtk::Align::Start,
        Align::Center => gtk::Align::Center,
        Align::End => gtk::Align::End,
        Align::Fill => gtk::Align::Fill,
    };
    for child in children {
        let widget = build(child, ids);
        if way == gtk::Orientation::Vertical {
            if matches!(child.kind, Kind::Button { .. }) { /* as wide as it is */
            } else {
                widget.set_halign(align)
            }
        } else {
            // (centred text does it itself, in all the height there is: no rounding twice)
            widget.set_valign(if widget.is::<Centred>() { gtk::Align::Fill } else { align });
        }
        b.append(&widget);
    }
    b.upcast()
}

/// Puts new nodes in the old ones' places.
pub fn update(nodes: &[Node], ids: &mut Ids) {
    for node in nodes {
        let Some(old) = node.id.as_ref().and_then(|id| ids.get(id).cloned()) else { continue };
        let Some(parent) = old.parent().and_downcast::<gtk::Box>() else { continue };
        let had_focus = old.has_focus();
        let new = build(node, ids);
        new.set_halign(old.halign());
        new.set_valign(old.valign());
        parent.insert_child_after(&new, Some(&old));
        parent.remove(&old);
        if had_focus {
            new.grab_focus();
        }
    }
}
