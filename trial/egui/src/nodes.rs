//! A view's nodes drawn with egui. What's typed, chosen and moved is kept in `State`, by id.

use crate::shapes;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Id, Key, Layout, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use ostrobar_protocol::{
    drawing::{Anchor, Fill, Paint, Shape},
    look::{Align, Color, TextSize},
    node::{Kind, Node},
};
use std::collections::HashMap;
use trial_common::{ROW, UNIT, icon, rgb, text_px};

#[derive(Default)]
pub struct State {
    texts: HashMap<String, String>,
    numbers: HashMap<String, f64>,
    /// Nodes that came in an update, in the place of the view's own.
    pub new: HashMap<String, Node>,
}

pub fn color(c: &Color) -> Color32 {
    rgb(c).map_or(Color32::TRANSPARENT, |[r, g, b]| Color32::from_rgb(r, g, b))
}
pub fn named(name: &str) -> Color32 {
    color(&Color::theme(name))
}

fn used(action: &str, value: &str) {
    eprintln!("action {action} {value}");
}

fn font(size: TextSize) -> FontId {
    FontId::proportional(text_px(size))
}

fn text(ui: &mut Ui, text: &str, size: TextSize, c: Color32) -> Response {
    ui.add(egui::Label::new(RichText::new(text).font(font(size)).color(c)).selectable(false))
}

/// A line centred on what's seen, from `left`: letters by the height of a capital, an icon by its own ink.
/// egui centres the font's line box, which leaves both low. Answers where its right edge is.
fn centred(ui: &Ui, left: f32, middle: f32, words: &str, is_icon: bool, font: FontId, c: Color32) -> f32 {
    let p = ui.painter();
    let galley = p.layout_no_wrap(words.into(), font.clone(), c);
    let seen = if is_icon { galley.mesh_bounds } else { p.layout_no_wrap("H".into(), font, c).mesh_bounds };
    let one = ui.ctx().pixels_per_point();
    // (a half goes up: low is what's noticed)
    let y = ((middle - seen.center().y) * one - 0.5).ceil() / one;
    let right = left + galley.size().x;
    p.galley(pos2(left, y), galley, c);
    right
}

fn wide(ui: &Ui, words: &str, font: FontId) -> Vec2 {
    ui.painter().layout_no_wrap(words.into(), font, Color32::WHITE).size()
}

/// The ring round what the keyboard is on.
fn ring(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, 5.0, Stroke::new(2.0, named("highlight")), StrokeKind::Inside);
    }
}

fn button(
    ui: &mut Ui,
    label: &str,
    spoken: &str,
    bg: Color32,
    fg: Color32,
    role: Role,
    on: Option<bool>,
) -> Response {
    let galley = ui.painter().layout_no_wrap(label.into(), font(TextSize::Body), fg);
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, ROW), Sense::click());
    r.widget_info(|| match on {
        Some(on) => WidgetInfo::selected(role, true, on, spoken),
        None => WidgetInfo::labeled(role, true, spoken),
    });
    ui.painter().rect_filled(rect, 5.0, if r.hovered() { bg.gamma_multiply(1.2) } else { bg });
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    ring(ui, &r);
    r
}

/// A label, and the rest of the line for what it names.
fn field<R>(ui: &mut Ui, label: &str, what: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), ROW),
        Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(150.0, ROW), Sense::hover());
            let at = rect.left_center();
            ui.painter().text(at, Align2::LEFT_CENTER, label, font(TextSize::Body), named("textSoft"));
            what(ui)
        },
    )
    .inner
}

fn entry(ui: &mut Ui, id: &str, label: &str, hint: &str, now: &mut String, secret: bool) -> (bool, bool) {
    let r = ui.add(
        egui::TextEdit::singleline(now)
            .id(Id::unique(id))
            .password(secret)
            .hint_text(RichText::new(hint).color(named("textFaint")))
            .font(font(TextSize::Body))
            .text_color(named("text"))
            .background_color(named("bgRaised"))
            .margin(egui::Margin::symmetric(8, 3))
            .min_size(vec2(0.0, ROW))
            .desired_width(f32::INFINITY),
    );
    ui.ctx().accesskit_node_builder(r.id, |node| node.set_label(label));
    ring(ui, &r);
    let enter = (r.lost_focus() || r.has_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
    if enter {
        r.request_focus();
    }
    (r.changed(), enter)
}

pub fn show(ui: &mut Ui, node: &Node, state: &mut State) {
    let replaced = node.id.as_ref().and_then(|id| state.new.get(id).cloned());
    let node = replaced.as_ref().unwrap_or(node);
    let id = node.id.clone().unwrap_or_default();
    let spoken = node.spoken.as_deref();
    match &node.kind {
        Kind::Text { text: words, size, color: c, wrap: false, .. } => {
            let (rect, r) = ui.allocate_exact_size(wide(ui, words, font(*size)), Sense::hover());
            r.widget_info(|| WidgetInfo::labeled(Role::Label, true, spoken.unwrap_or(words)));
            let c = c.as_ref().map_or(named("text"), color);
            centred(ui, rect.left(), rect.center().y, words, false, font(*size), c);
        }
        Kind::Text { text: words, size, color: c, .. } => {
            _ = text(ui, words, *size, c.as_ref().map_or(named("text"), color));
        }
        Kind::Heading { text: words } => {
            let words_ = RichText::new(words).font(FontId::new(13.0, FontFamily::Name("bold".into())));
            let r = ui.add(egui::Label::new(words_.color(named("textSoft"))).selectable(false));
            ui.ctx().accesskit_node_builder(r.id, |node| {
                node.set_role(Role::Heading);
                node.set_label(words.as_str());
            });
        }
        Kind::Glyph { icon: name, size, color: c } => {
            let c = c.as_ref().map_or(named("text"), color);
            let (rect, _) = ui.allocate_exact_size(wide(ui, icon(name), font(*size)), Sense::hover());
            centred(ui, rect.left(), rect.center().y, icon(name), true, font(*size), c);
        }
        Kind::Button { label, icon: name, action, accent } => {
            let both =
                [icon(name), label].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ");
            let (bg, fg) = if *accent { ("accent", "textOnAccent") } else { ("bgHigh", "text") };
            if button(ui, &both, spoken.unwrap_or(label), named(bg), named(fg), Role::Button, None).clicked()
            {
                used(action, "");
            }
        }
        Kind::Chip { label, on, action, .. } => {
            let key = format!("chip {action}");
            let on = *state.numbers.entry(key.clone()).or_insert(f64::from(*on)) != 0.0;
            let (bg, fg) = if on { ("accent", "textOnAccent") } else { ("bgHigh", "text") };
            if button(ui, label, label, named(bg), named(fg), Role::Button, Some(on)).clicked() {
                state.numbers.insert(key, f64::from(!on));
                used(action, &(!on).to_string());
            }
        }
        Kind::Row { label, value, icon: name, color: c, action } => {
            let sense = if action.is_some() { Sense::click() } else { Sense::hover() };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
            let own = if id.is_empty() { ui.next_auto_id() } else { Id::unique(&id) };
            let r = ui.interact(rect, own, sense);
            let said = spoken.map_or_else(|| format!("{label}, {value}"), Into::into);
            r.widget_info(|| {
                WidgetInfo::labeled(if action.is_some() { Role::Button } else { Role::Label }, true, &said)
            });
            if r.has_focus() && !ui.clip_rect().contains_rect(rect) {
                r.scroll_to_me(None);
            }
            if !ui.is_rect_visible(rect) {
                return;
            }
            let p = ui.painter();
            if r.hovered() && action.is_some() {
                p.rect_filled(rect, 5.0, named("bgSelect"));
            }
            let c = c.as_ref().map_or(named("text"), color);
            let mut x = rect.left();
            if !name.is_empty() {
                x = centred(ui, x, rect.center().y, icon(name), true, font(TextSize::Medium), c) + 8.0;
            }
            let body = font(TextSize::Body);
            centred(ui, x, rect.center().y, label, false, body.clone(), named("textSoft"));
            let x = rect.right() - wide(ui, value, body.clone()).x;
            centred(ui, x, rect.center().y, value, false, body, c);
            ring(ui, &r);
            if let Some(action) = action
                && r.clicked()
            {
                used(action, "");
            }
        }
        Kind::Toggle { label, on, action, .. } => {
            let on = state.numbers.entry(id).or_insert(f64::from(*on));
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            if r.clicked() {
                *on = 1.0 - *on;
                used(action, &(*on != 0.0).to_string());
            }
            let is = *on != 0.0;
            r.widget_info(|| WidgetInfo::selected(Role::Switch, true, is, label));
            let how = ui.ctx().animate_bool(r.id, is);
            let p = ui.painter();
            p.text(rect.left_center(), Align2::LEFT_CENTER, label, font(TextSize::Body), named("text"));
            let track =
                Rect::from_min_size(pos2(rect.right() - 30.0, rect.center().y - 8.0), vec2(30.0, 16.0));
            p.rect_filled(track, 8.0, if is { named("accent") } else { named("bgHigh") });
            let knob = named(if is { "textOnAccent" } else { "textDim" });
            p.circle_filled(pos2(track.left() + 8.0 + 14.0 * how, track.center().y), 6.0, knob);
            ring(ui, &r);
        }
        Kind::Slider { label, value, min, max, step, action, .. } => {
            let value = state.numbers.entry(id.clone()).or_insert(*value);
            let r = field(ui, label, |ui| {
                ui.spacing_mut().slider_width = ui.available_width();
                let slider = egui::Slider::new(value, *min..=*max)
                    .step_by(*step)
                    .show_value(false)
                    .trailing_fill(true);
                ui.add(slider)
            });
            ui.ctx().accesskit_node_builder(r.id, |node| node.set_label(label.as_str()));
            ring(ui, &r);
            if r.changed() {
                used(action, &value.to_string());
            }
        }
        Kind::TextField { label, placeholder, text: now, action, edited } => {
            let now = state.texts.entry(id.clone()).or_insert_with(|| now.clone());
            let (changed, enter) = field(ui, label, |ui| entry(ui, &id, label, placeholder, now, false));
            if let Some(edited) = edited
                && changed
            {
                used(edited, now);
            }
            if enter {
                used(action, now);
            }
        }
        Kind::SecretField { label, placeholder, action } => {
            let now = state.texts.entry(id.clone()).or_default();
            if field(ui, label, |ui| entry(ui, &id, label, placeholder, now, true)).1 {
                used(action, &format!("(secret, {} long)", now.chars().count()));
            }
        }
        Kind::TimeField { label, minutes, action } => {
            let start = || format!("{:02}:{:02}", minutes / 60, minutes % 60);
            let now = state.texts.entry(id.clone()).or_insert_with(start);
            if field(ui, label, |ui| entry(ui, &id, label, "", now, false)).1 {
                used(action, now);
            }
        }
        Kind::DropDown { label, options, value, action } => {
            let now = state.texts.entry(id.clone()).or_insert_with(|| value.clone());
            let was = now.clone();
            let name = |v: &str| options.iter().find(|o| o.value == v).map_or("", |o| o.label.as_str());
            let r = field(ui, label, |ui| {
                egui::ComboBox::from_id_salt(&id)
                    .width(ui.available_width())
                    .selected_text(name(now))
                    .show_ui(ui, |ui| {
                        for o in options {
                            ui.selectable_value(now, o.value.clone(), &o.label);
                        }
                    })
            });
            ui.ctx().accesskit_node_builder(r.response.id, |node| {
                node.set_label(label.as_str());
                node.set_value(name(now));
            });
            ring(ui, &r.response);
            if *now != was {
                used(action, now);
            }
        }
        Kind::Meter { label, value, .. } => {
            let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            r.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, label));
            ui.ctx().accesskit_node_builder(r.id, |node| {
                node.set_numeric_value(*value);
                node.set_min_numeric_value(0.0);
                node.set_max_numeric_value(1.0);
            });
            let p = ui.painter();
            let body = font(TextSize::Body);
            p.text(rect.left_top(), Align2::LEFT_TOP, label, body.clone(), named("textSoft"));
            let part = format!("{:.0}%", value * 100.0);
            p.text(rect.right_top(), Align2::RIGHT_TOP, part, body, named("text"));
            let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 6.0), rect.max);
            p.rect_filled(bar, 3.0, named("bgHigh"));
            let full = Rect::from_min_size(bar.min, vec2(bar.width() * *value as f32, 6.0));
            p.rect_filled(full, 3.0, named("accent"));
        }
        Kind::Separator => _ = ui.separator(),
        Kind::Column { gap, children, .. } => {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, gap * UNIT);
                children.iter().for_each(|child| show(ui, child, state));
            });
        }
        Kind::Line { gap, align, children, .. } => {
            let layout = match align {
                Align::Center => Layout::left_to_right(egui::Align::Center),
                _ => Layout::left_to_right(egui::Align::Min),
            };
            // (centred things need a height to be centred in)
            let h = if *align == Align::Center { ui.available_height().min(ROW) } else { 0.0 };
            ui.allocate_ui_with_layout(vec2(ui.available_width(), h), layout, |ui| {
                ui.spacing_mut().item_spacing = vec2(gap * UNIT, 0.0);
                children.iter().for_each(|child| show(ui, child, state));
            });
        }
        Kind::Scroll { rows, child } => {
            egui::ScrollArea::vertical()
                .id_salt(&id)
                .max_height(f32::from(*rows) * ROW)
                .auto_shrink([false, true])
                .show(ui, |ui| show(ui, child, state));
        }
        Kind::Drawing { width, height, shapes: all, areas } => {
            let scale = ui.available_width() / width;
            let (rect, r) = ui.allocate_exact_size(vec2(width * scale, height * scale), Sense::hover());
            if let Some(spoken) = spoken {
                r.widget_info(|| WidgetInfo::labeled(Role::Group, true, spoken));
            }
            for shape in all {
                draw(ui, rect.min, scale, shape);
            }
            for (i, a) in areas.iter().enumerate() {
                let at = rect.min + vec2(a.x, a.y) * scale;
                let part = Rect::from_min_size(at, vec2(a.width, a.height) * scale);
                let r = ui.interact(part, r.id.with(i), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &a.spoken));
                if r.hovered() {
                    ui.painter().rect_filled(part, 5.0, named("text").gamma_multiply(0.06));
                }
                ring(ui, &r);
                if r.clicked() {
                    used(&a.action, "");
                }
            }
        }
        _ => {}
    }
}

fn draw(ui: &Ui, origin: Pos2, scale: f32, shape: &Shape) {
    let place = |p: Pos2| origin + p.to_vec2() * scale;
    let p = ui.painter();
    let plain = |paint: &Paint| {
        let opacity = paint.opacity.unwrap_or(1.0);
        let fill = match &paint.fill {
            Some(Fill::Color(c)) => color(c).gamma_multiply(opacity),
            _ => Color32::TRANSPARENT,
        };
        let stroke = paint.stroke.as_ref().map_or(Stroke::NONE, |c| {
            Stroke::new(paint.stroke_width.unwrap_or(1.0) * scale, color(c).gamma_multiply(opacity))
        });
        (fill, stroke)
    };
    match shape {
        Shape::Rect { x, y, width, height, radius, paint } => {
            let (fill, stroke) = plain(paint);
            let rect = Rect::from_min_size(place(pos2(*x, *y)), Vec2::new(*width, *height) * scale);
            p.rect(rect, CornerRadius::from(radius * scale), fill, stroke, StrokeKind::Middle);
        }
        Shape::Circle { x, y, radius, paint } => {
            let (fill, stroke) = plain(paint);
            p.circle(place(pos2(*x, *y)), radius * scale, fill, stroke);
        }
        Shape::Path { d, paint } => {
            let Some(path) = shapes::parse(d) else { return };
            let (fill, stroke) = plain(paint);
            match &paint.fill {
                Some(Fill::Gradient { colors, from, to }) if colors.len() > 1 => {
                    let (from, to) = (pos2(from[0], from[1]), pos2(to[0], to[1]));
                    let way = to - from;
                    let opacity = paint.opacity.unwrap_or(1.0);
                    let ends =
                        [&colors[0], &colors[colors.len() - 1]].map(|c| color(c).gamma_multiply(opacity));
                    p.add(shapes::fill(&path, place, |at| {
                        let t = ((at - from).dot(way) / way.length_sq()).clamp(0.0, 1.0);
                        ends[0].lerp_to_gamma(ends[1], t)
                    }));
                }
                Some(_) => _ = p.add(shapes::fill(&path, place, |_| fill)),
                None => {}
            }
            if !stroke.is_empty() {
                p.extend(shapes::line(&path, place, stroke));
            }
        }
        Shape::Text { x, y, text, size, color: c, anchor } => {
            let align = match anchor {
                Anchor::Start => Align2::LEFT_BOTTOM,
                Anchor::Middle => Align2::CENTER_BOTTOM,
                Anchor::End => Align2::RIGHT_BOTTOM,
            };
            let font = FontId::proportional(text_px(*size) * scale);
            let c = c.as_ref().map_or(named("text"), color);
            // y is the baseline: a quarter of the size is under it
            p.text(place(pos2(*x, *y)) + vec2(0.0, font.size * 0.28), align, text, font, c);
        }
        Shape::Unknown => {}
    }
}

/// A place for the body: its own ui, laid out from the top left, as high as it gets.
pub fn body(
    ui: &mut Ui,
    rect: Rect,
    clip: Rect,
    opacity: f32,
    key: Id,
    node: &Node,
    state: &mut State,
) -> f32 {
    ui.scope_builder(
        UiBuilder::new().max_rect(rect).id_salt(key).layout(Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_clip_rect(clip);
            ui.set_opacity(opacity);
            show(ui, node, state);
            ui.min_rect().height()
        },
    )
    .inner
}
