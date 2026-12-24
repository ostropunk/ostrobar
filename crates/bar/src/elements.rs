//! The view of a card as GTK widgets. A new version of the view changes the widgets that are already there,
//! so that what is in use stays as it is: a slider that is being dragged, text that has been typed, the
//! keyboard focus, and how far a list is scrolled.

mod make;

use crate::{
    apps, area,
    bars::Bars,
    canvas::Canvas,
    centred::Centred,
    choices::Choices,
    cover::Cover,
    pane::{Form, Pane},
    playhead::{Head, Seek},
    style::{ROW, rgba},
    surface::{Frame, Surface},
};
use gtk::{
    AccessibleRole,
    accessible::{Property, Relation, State},
    gdk, glib, pango,
    prelude::*,
};
use gtk4 as gtk;
use make::{Made, Maker};
use ostrobar_core::{
    card::Rect,
    clock,
    pairs::{self, Step},
    steps::{Layout, Spot, Way},
    theme::Theme,
};
use ostrobar_protocol::{
    look::{Align, Color, TextSize},
    message::Value,
    node::{Item, Kind, Node, Run},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    mem::discriminant,
    rc::Rc,
    time::Duration,
};

/// How long a slider must rest before its value is sent to the pill.
pub const RESTED: Duration = Duration::from_millis(120);

/// How the user wants the times and percentages that the bar itself writes in a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Says {
    /// Whether the clock has 12 hours instead of 24.
    pub twelve: bool,
    /// How the user's language writes a percentage, such as "{n} %".
    pub percent: Rc<str>,
}

impl Default for Says {
    fn default() -> Self {
        Self { twelve: false, percent: "{n}%".into() }
    }
}

impl Says {
    /// Writes a share from 0 to 1 as a percentage.
    pub fn percent(&self, share: f64) -> String {
        self.percent.replace("{n}", &format!("{:.0}", share * 100.0))
    }
}

/// What all the elements of a card share.
pub struct Kit {
    pub theme: Rc<Theme>,
    pub says: Says,
    /// Makes the names beside the fields as wide as the widest of them.
    pub names: gtk::SizeGroup,
    /// Makes the values after the sliders as wide as the widest of them.
    pub values: gtk::SizeGroup,
    /// Called when an element is used, with its action and the value it was set to.
    pub used: Used,
    /// Called when a drawing that the pill makes itself has got its space, with its action and the size. This
    /// is separate from `used`, because the user hasn't done anything.
    pub laid: Laid,
    /// The keys for a button's action, shown when the pointer rests on the button. They come from
    /// `Keys::tips`.
    pub tips: BTreeMap<String, Vec<String>>,
}

pub type Used = Box<dyn Fn(&str, Option<Value>)>;
pub type Laid = Box<dyn Fn(&str, String)>;

/// A node of the view and its widget on the screen.
pub struct Live {
    node: Node,
    /// The whole element, which is what its container holds.
    pub widget: gtk::Widget,
    /// The part of the element that is used, gets the keyboard focus and has the name for screen readers. For
    /// a field, this is the field without its label.
    target: gtk::Widget,
    /// The value beside a slider, or the icon in front in a text field.
    beside: Option<Centred>,
    actions: Rc<Actions>,
    children: Vec<Live>,
    /// Its place in a list and how long the list is, for screen readers.
    nth: Option<(i32, i32)>,
    /// For a table: what makes the parts of each column equally wide.
    columns: Vec<gtk::SizeGroup>,
    kit: Rc<Kit>,
}

/// What the signals of a widget do. It is kept apart from the widget, because an update of the view may
/// change it.
#[derive(Default)]
struct Actions {
    used: RefCell<String>,
    edited: RefCell<Option<String>>,
    wheel: RefCell<Option<String>>,
    aside: RefCell<Option<String>>,
    /// The value of a time field that the pill knows, in minutes after midnight. It is only sent again if it
    /// changes, or on Enter.
    minutes: Cell<u16>,
    /// Whether the bar itself is changing the widget now, so that the pill isn't told that the user did it.
    quiet: Cell<bool>,
    /// What follows the number in a slider's text, such as " px", when the text starts with the number. The
    /// bar can then write the text itself while the slider moves. None if the pill's text doesn't start with
    /// the number.
    unit: RefCell<Option<String>>,
    /// Whether a slider sends its value while it moves.
    live: Cell<bool>,
    /// What a button shows while it waits for a key. If it is empty, the button doesn't wait for one.
    listens: RefCell<String>,
    /// The timer of a slider that has moved but hasn't sent its value yet.
    resting: RefCell<Option<glib::SourceId>>,
}

impl Actions {
    fn new(node: &Node) -> Rc<Self> {
        let new = Self::default();
        new.set(node);
        Rc::new(new)
    }

    fn set(&self, node: &Node) {
        self.wheel.replace(node.wheel.clone());
        let action = match &node.kind {
            Kind::Button { action, .. }
            | Kind::Chip { action, .. }
            | Kind::Toggle { action, .. }
            | Kind::Slider { action, .. }
            | Kind::TextField { action, .. }
            | Kind::TextArea { action, .. }
            | Kind::SecretField { action, .. }
            | Kind::TimeField { action, .. }
            | Kind::DropDown { action, .. }
            | Kind::Choices { action, .. }
            | Kind::Playhead { action, .. }
            | Kind::Press { action, .. }
            | Kind::Surface { action, .. }
            | Kind::Pad { action, .. }
            | Kind::Group { arrows: Some(action), .. }
            | Kind::Row { action: Some(action), .. } => action,
            _ => return,
        };
        self.used.replace(action.clone());
        if let Kind::Button { listens, .. } = &node.kind {
            self.listens.replace(listens.clone());
        }
        if let Kind::TimeField { minutes, .. } = &node.kind {
            self.minutes.set(*minutes);
        }
        if let Kind::Slider { value, text, live, .. } = &node.kind {
            self.live.set(*live);
            let number = shown(None, *value);
            self.unit.replace(match text {
                Some(text) => text.strip_prefix(&number).map(ToOwned::to_owned),
                None => Some(String::new()),
            });
        }
        if let Kind::Press { aside, .. } = &node.kind {
            self.aside.replace(aside.clone());
        }
        if let Kind::TextField { edited, .. }
        | Kind::TextArea { edited, .. }
        | Kind::Choices { at: edited, .. } = &node.kind
        {
            self.edited.replace(edited.clone());
        }
    }

    fn quietly(&self, change: impl FnOnce()) {
        self.quiet.set(true);
        change();
        self.quiet.set(false);
    }

    fn tell(&self, kit: &Kit, value: Option<Value>) {
        if !self.quiet.get() {
            let action = self.used.borrow().clone();
            (kit.used)(&action, value);
        }
    }
}

impl Live {
    pub fn new(node: &Node, kit: &Rc<Kit>) -> Self {
        let actions = Actions::new(node);
        let Made { widget, target, beside, children, columns } = Maker { kit, actions: &actions }.make(node);
        let target = target.unwrap_or_else(|| widget.clone());
        let for_show = node.spoken.as_deref() == Some("");
        if (only_read(&node.kind) || node.is_whole()) && !for_show {
            // The keyboard can still stop here, so that a screen reader reads it, and so that a list without
            // buttons can be scrolled.
            target.set_focusable(true);
            target.add_css_class("stop");
        }
        if node.wheel.is_some() {
            widget.add_controller(wheel(kit, &actions));
        }
        let (node, kit) = (node.clone(), kit.clone());
        let live = Self { node, widget, target, beside, actions, children, nth: None, columns, kit };
        live.name();
        live
    }

    /// Gives a screen reader the element's name, when the widget doesn't have one itself.
    fn name(&self) {
        let own = match &self.node.kind {
            Kind::Button { label, .. } | Kind::Chip { label, .. } => label.clone(),
            Kind::Row { label, value, .. } => {
                [label.as_str(), value].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
            }
            Kind::Toggle { label, .. }
            | Kind::Slider { label, .. }
            | Kind::TextField { label, .. }
            | Kind::TextArea { label, .. }
            | Kind::SecretField { label, .. }
            | Kind::TimeField { label, .. } => label.clone(),
            // A drop-down gets its name in `name_list`.
            _ => String::new(),
        };
        let said = self.node.spoken.as_ref().unwrap_or(&own);
        if !said.is_empty() {
            self.target.update_property(&[Property::Label(said)]);
        } else if self.node.spoken.is_some()
            || matches!(
                self.node.kind,
                Kind::Glyph { .. }
                    | Kind::AppIcon { .. }
                    | Kind::Avatar { .. }
                    | Kind::Picture { .. }
                    | Kind::Cover { .. }
                    | Kind::Bars { .. }
                    | Kind::Drawing { .. }
            )
        {
            self.widget.update_state(&[State::Hidden(true)]);
        }
        match &self.node.details {
            Some(details) => self.target.update_property(&[Property::Description(details)]),
            None => self.target.reset_property(gtk::AccessibleProperty::Description),
        }
    }

    /// Shows the new version of the same element. Returns true if it got another widget.
    pub fn set(&mut self, node: &Node) -> bool {
        if *node == self.node {
            return false;
        }
        let same = discriminant(&node.kind) == discriminant(&self.node.kind)
            && (&node.id, node.grow, node.wheel.is_some(), node.is_whole())
                == (&self.node.id, self.node.grow, self.node.wheel.is_some(), self.node.is_whole());
        if same && self.changed(&node.kind) {
            let is_moved = matches!(node.kind, Kind::Pad { .. }) && node.spoken != self.node.spoken;
            self.actions.set(node);
            self.node = node.clone();
            self.name();
            if is_moved && self.has_keyboard() && !self.is_held() {
                node.spoken.iter().for_each(|said| announce(&self.target, said));
            }
            return false;
        }
        // The container asked for a fixed size when the old drawing was placed in it, so the new one must be
        // told too.
        let is_fixed = node.grow == self.node.grow && self.drawing().is_some_and(Canvas::is_fixed);
        *self = Self::new(node, &self.kit);
        if let Some(canvas) = self.drawing().filter(|_| is_fixed) {
            canvas.fix_size();
        }
        true
    }

    /// Changes the widget to match the new version. Returns false if that can't be done, and a new widget is
    /// needed.
    fn changed(&mut self, new: &Kind) -> bool {
        let actions = self.actions.clone();
        match (&self.node.kind, new) {
            (Kind::Button { .. } | Kind::Chip { .. }, _) => self.on(|button: &gtk::Button| {
                actions.quietly(|| self.kit.dress(button, new, self.node.grow));
            }),
            (Kind::Row { action: Some(_), .. }, Kind::Row { action: Some(_), .. }) => {
                self.on(|button: &gtk::Button| button.set_child(Some(&self.kit.row(new))))
            }
            (Kind::Toggle { label, icon, .. }, Kind::Toggle { label: l, icon: i, on, .. })
                if (label, icon) == (l, i) =>
            {
                self.on(|switch: &gtk::Switch| actions.quietly(|| switch.set_active(*on)))
            }
            (
                Kind::Slider { label, min, max, step, color, text: before, .. },
                Kind::Slider { label: l, min: a, max: b, step: s, color: c, value, text, .. },
            ) if (label, min, max, step, before.is_some()) == (l, a, b, s, text.is_some()) => {
                self.on(|scale: &gtk::Scale| {
                    recolor(scale, color.as_ref(), c.as_ref());
                    self.slide(scale, *value, text.as_deref());
                })
            }
            (
                Kind::TextField { label, icon, text, .. },
                Kind::TextField { label: l, icon: i, text: now, placeholder, .. },
            ) if (label, icon.is_empty()) == (l, i.is_empty()) => self.on(|entry: &gtk::Entry| {
                entry.set_placeholder_text(Some(placeholder));
                if let Some(shown) = &self.beside {
                    shown.set_text(self.kit.icon(i));
                }
                if text != now && entry.text() != *now {
                    actions.quietly(|| entry.set_text(now));
                    entry.set_position(-1);
                }
            }),
            (
                Kind::TextArea { label, rows, text, .. },
                Kind::TextArea { label: l, rows: r, text: now, .. },
            ) if (label, rows) == (l, r) => self.on(|area: &gtk::TextView| {
                if text != now && area::text(area) != *now {
                    actions.quietly(|| area::set_text(area, now));
                }
            }),
            (
                Kind::SecretField { label, placeholder, .. },
                Kind::SecretField { label: l, placeholder: p, .. },
            ) => (label, placeholder) == (l, p),
            (Kind::TimeField { label, .. }, Kind::TimeField { label: l, minutes, .. }) if label == l => {
                self.on(|entry: &gtk::Entry| entry.set_text(&clock::said(*minutes, self.kit.says.twelve)))
            }
            (Kind::DropDown { label, options, .. }, Kind::DropDown { label: l, options: o, value, .. })
                if (label, options) == (l, o) =>
            {
                self.on(|list: &gtk::DropDown| actions.quietly(|| list.set_selected(chosen(options, value))))
            }
            (Kind::Stack { .. }, _) => false,
            (old, _) if !self.children.is_empty() && same_container(old, new) => {
                self.refill(new);
                true
            }
            _ => self.own_changed(new),
        }
    }

    /// Does the same as `changed` for the bar's own types of widgets.
    fn own_changed(&self, new: &Kind) -> bool {
        match (&self.node.kind, new) {
            (
                Kind::Choices { tiles, rows, .. },
                Kind::Choices { tiles: t, rows: r, items, current, empty, .. },
            ) if (tiles, rows) == (t, r) => {
                self.on(|choices: &Choices| self.choose(choices, items, current, empty))
            }
            (Kind::Meter { label, text: None, .. }, Kind::Meter { label: now, value, text: None, color })
                if label.is_empty() && now.is_empty() =>
            {
                self.on(|share: &Pane| {
                    share.set_form(self.kit.share(*value, color.as_ref()));
                    measure(share, *value, &self.kit.says.percent(*value));
                })
            }
            (Kind::Rolling { size, color, bold, .. }, Kind::Rolling { text, size: s, color: c, bold: b })
                if (size, color, bold) == (s, c, b) =>
            {
                self.on(|line: &Centred| {
                    line.set_text(text);
                    line.set_visible(!text.is_empty());
                })
            }
            (Kind::Cover { icon, rows, .. }, Kind::Cover { icon: i, rows: r, path })
                if (icon, rows) == (i, r) =>
            {
                self.on(|cover: &Cover| cover.set_path(path))
            }
            (Kind::Bars { values, direction, colors }, Kind::Bars { values: v, direction: d, colors: c })
                if (values.len(), direction, colors) == (v.len(), d, c) =>
            {
                self.on(|bars: &Bars| bars.set_values(v))
            }
            (
                Kind::Surface { rows, still, action, .. },
                Kind::Surface { rows: r, still: s, action: a, path, width, height, frame },
            ) if (rows, still, action) == (r, s, a) => self.on(|surface: &Surface| {
                surface.show(Frame { path: path.clone(), size: (*width, *height), number: *frame });
            }),
            (Kind::Playhead { step, .. }, Kind::Playhead { step: s, at, length, runs, .. }) if step == s => {
                // `target` is the scale inside this widget, so `on` can't be used.
                let Some(seek) = self.widget.downcast_ref::<Seek>() else { return false };
                self.actions.quietly(|| seek.set(Head::new(*at, *length, *runs)));
                true
            }
            (
                Kind::Pad { width, height, step, .. },
                Kind::Pad { width: w, height: h, step: s, shapes, x, y, .. },
            ) if (width, height, step) == (w, h, s) => {
                self.on(|canvas: &Canvas| canvas.set_pad(shapes, (*x, *y)))
            }
            _ => false,
        }
    }

    /// Calls `change` with the part that is used, if it is a widget of this type. Returns whether it was.
    fn on<W: IsA<gtk::Widget>>(&self, change: impl FnOnce(&W)) -> bool {
        self.target.downcast_ref().map(change).is_some()
    }

    /// Moves a slider to the pill's value, unless the user is moving it.
    fn slide(&self, scale: &gtk::Scale, value: f64, text: Option<&str>) {
        let busy =
            self.actions.resting.borrow().is_some() || scale.state_flags().contains(gtk::StateFlags::ACTIVE);
        if !busy {
            self.actions.quietly(|| scale.set_value(value));
        }
        if let Some(said) = self.beside.as_ref().filter(|_| !busy || text.is_some()) {
            said.set_text(&shown(text, value));
        }
    }

    fn choose(&self, choices: &Choices, items: &[Item], current: &str, empty: &str) {
        let had = choices.current().is_some();
        if choices.set(items, current, self.kit.nothing(empty)) {
            // Tells which item Enter would choose now.
            let said = choices.said().or_else(|| had.then(|| empty.to_owned()));
            said.iter().for_each(|said| announce(choices.upcast_ref(), said));
        } else if let Kind::Choices { items: before, empty: why, .. } = &self.node.kind
            && before.is_empty()
            && items.is_empty()
            && why != empty
        {
            // It is still empty, but for another reason, such as "No matches" after "Searching…".
            announce(choices.upcast_ref(), empty);
        }
    }

    /// Updates a container with the elements that are in it now.
    fn refill(&mut self, new: &Kind) {
        self.set_children(new);
        if let Kind::Group { current, arrows, .. } = new {
            // Without `arrows`, the bar moves the keyboard focus in the group by itself, and the pill isn't
            // told where it is. So the focus stays on the element that the user pressed.
            let here = self.focused().filter(|_| arrows.is_none());
            match here {
                Some(here) => self.children.iter().for_each(|c| c.stand_alone(Some(&here))),
                None => stand_at(&self.children, current),
            }
            // The pill has moved the current element, so the keyboard focus follows.
            if arrows.is_some()
                && self.has_keyboard()
                && let Some(here) = self.children.iter().find_map(|c| c.find(current))
            {
                here.grab_focus();
            }
        }
        if let Kind::Table { .. } = new {
            line_up(&mut self.columns, &self.children);
        }
    }

    fn set_children(&mut self, new: &Kind) {
        let holder = Node::from(new.clone());
        let nodes = holder.children();
        // In a grid, the place of an element is given by its number, so there they are all matched by it.
        let by_place = self.widget.is::<gtk::Grid>();
        let id = |node: &'_ Node| node.id.clone().filter(|_| !by_place);
        let was: Vec<_> = self.children.iter().map(|c| id(&c.node)).collect();
        let is: Vec<_> = nodes.iter().map(id).collect();
        let was: Vec<_> = was.iter().map(Option::as_deref).collect();
        let is: Vec<_> = is.iter().map(Option::as_deref).collect();
        let steps = pairs::steps(&was, &is);
        let mut old = std::mem::take(&mut self.children).into_iter();
        let mut left = None;
        for step in steps {
            let i = self.children.len();
            match step {
                Step::Remove => {
                    let Some(gone) = old.next() else { continue };
                    if gone.has_keyboard() {
                        left = Some(i);
                    }
                    take_out(&self.widget, &gone.widget);
                }
                Step::Insert => {
                    let child = Self::new(&nodes[i], &self.kit);
                    place(&self.widget, new, i, &child, None);
                    // It is now last, but some of the old ones come after it.
                    if old.len() > 0 {
                        child.widget.insert_after(&self.widget, self.children.last().map(|c| &c.widget));
                    }
                    self.children.push(child);
                }
                Step::Keep => {
                    let Some(mut child) = old.next() else { continue };
                    let (before, focused) = (child.widget.clone(), child.has_keyboard());
                    if child.set(&nodes[i]) {
                        place(&self.widget, new, i, &child, Some(&before));
                        if focused {
                            child.take_keyboard();
                        }
                    }
                    self.children.push(child);
                }
            }
        }
        // The element that had the keyboard focus is gone, so the focus goes to the one that took its place.
        if let Some(next) = left.and_then(|i| self.children.get(i)) {
            next.take_keyboard();
        }
        number(new, &mut self.children);
    }

    fn take_keyboard(&self) {
        self.target.grab_focus();
        // GTK selects all the text of a field that gets the focus, and the next letter would then replace it.
        if let Some(field) = self.target.downcast_ref::<gtk::Entry>() {
            field.set_position(-1);
        }
    }

    /// Whether the keyboard focus is on the element or inside it, such as on a field's text or a drop-down's
    /// button.
    fn has_keyboard(&self) -> bool {
        self.focused().is_some()
    }

    /// Returns the widget with the keyboard focus, if it is this element or inside it.
    fn focused(&self) -> Option<gtk::Widget> {
        let focus = self.target.root().and_then(|root| root.focus());
        focus.filter(|focus| *focus == self.target || focus.is_ancestor(&self.target))
    }

    /// Whether this is one of the parts that a group consists of: a button, or a container that is read as
    /// one thing.
    fn in_group(&self) -> bool {
        self.target.is::<gtk::Button>() || self.node.is_whole()
    }

    /// Makes this the only part in the group that the Tab key stops at. If `here` is None, it can stop at all
    /// of them.
    fn stand_alone(&self, here: Option<&gtk::Widget>) {
        if self.in_group() {
            return self.target.set_focusable(here.is_none_or(|h| *h == self.target));
        }
        self.children.iter().for_each(|c| c.stand_alone(here));
    }

    /// Describes how the element is built, so that `ostrobar_core::steps` can find where an arrow key goes.
    /// `grouped` means that it is inside a group, where the arrow keys can go to every button.
    pub fn spot(&self, within: &gtk::Widget, grouped: bool) -> Spot {
        let shown = self.widget.is_visible();
        let group = matches!(self.node.kind, Kind::Group { .. });
        let part = self.in_group();
        let layout = match &self.node.kind {
            Kind::Column { .. } | Kind::Table { .. } => Layout::List,
            Kind::Line { wrap: true, .. } => Layout::Flow,
            // A grid with only one row is a line with equal parts.
            Kind::Line { children, .. } if panes(children) => Layout::Panes,
            Kind::Grid { columns, children, .. }
                if children.len() <= usize::from(*columns) && panes(children) =>
            {
                Layout::Panes
            }
            Kind::Line { .. } => Layout::Row,
            Kind::Grid { columns, .. } => Layout::Grid(usize::from(*columns).max(1)),
            _ => Layout::Plain,
        };
        let at = self
            .widget
            .compute_bounds(within)
            .map_or_else(Rect::default, |b| Rect::new(b.x(), b.y(), b.width(), b.height()));
        let stop = shown && self.target.is_sensitive() && !group && (self.can_stand() || grouped && part);
        let mut children = Vec::new();
        if shown && !stop {
            children.extend(self.children.iter().map(|c| c.spot(within, grouped || group)));
        }
        Spot { layout, stop, group, here: part && self.target.is_focusable(), at, children }
    }

    /// Whether the keyboard focus can be on this element. In a text field, a drop-down and a drawing, it is
    /// really on something inside: the text, the button and the areas that can be clicked.
    fn can_stand(&self) -> bool {
        let it = &self.target;
        let one = matches!(self.node.kind, Kind::Press { .. }) || self.node.is_whole();
        let holds = !one && !self.node.children().is_empty();
        // A drawing without areas has nothing that can get the focus, so an arrow key would get stuck in
        // front of it.
        let areas = matches!(&self.node.kind, Kind::Drawing { areas, .. } if !areas.is_empty());
        let within = it.is::<gtk::Editable>() || it.is::<gtk::DropDown>() || areas;
        !holds && (it.is_focusable() || within)
    }

    /// Returns the ids of the elements along a path down from this one, as far as the path exists. An element
    /// without an id gives an empty text.
    pub fn names(&self, way: &[usize]) -> Vec<String> {
        let down = |at: &mut &Self, i: &usize| {
            *at = at.children.get(*i)?;
            Some(at.node.id.clone().unwrap_or_default())
        };
        way.iter().scan(self, down).collect()
    }

    /// Whether there is a group along this path. A group decides by itself where the keyboard focus is.
    pub fn grouped(&self, way: &[usize]) -> bool {
        matches!(self.node.kind, Kind::Group { .. })
            || way
                .split_first()
                .is_some_and(|(i, rest)| self.children.get(*i).is_some_and(|c| c.grouped(rest)))
    }

    /// Returns the path down to the element that a widget is in.
    pub fn way_to(&self, widget: &gtk::Widget) -> Option<Vec<usize>> {
        if *widget != self.widget && !widget.is_ancestor(&self.widget) {
            return None;
        }
        let further = self.children.iter().enumerate().find_map(|(i, c)| {
            let mut path = vec![i];
            path.extend(c.way_to(widget)?);
            Some(path)
        });
        Some(further.unwrap_or_default())
    }

    /// Takes over the text that has been typed but not sent, and the positions of the sliders, from another
    /// card with the same elements.
    pub fn take_typed(&self, other: &Self) {
        if let (Some(here), Some(there)) =
            (self.target.downcast_ref::<gtk::Scale>(), other.target.downcast_ref::<gtk::Scale>())
        {
            self.actions.quietly(|| here.set_value(there.value()));
        }
        if let (Some(here), Some(there)) = (
            self.target.dynamic_cast_ref::<gtk::Editable>(),
            other.target.dynamic_cast_ref::<gtk::Editable>(),
        ) {
            self.actions.quietly(|| here.set_text(&there.text()));
            here.set_position(there.position());
        }
        self.children.iter().zip(&other.children).for_each(|(here, there)| here.take_typed(there));
    }

    /// Returns the drawing, if this is a drawing or a `Press` around one.
    fn drawing(&self) -> Option<&Canvas> {
        match self.node.kind {
            Kind::Press { .. } => self.children.first()?.drawing(),
            _ => self.widget.downcast_ref(),
        }
    }

    /// Whether the user is dragging something in it with the pointer.
    pub fn is_held(&self) -> bool {
        let it = &self.target;
        (it.is::<gtk::Scale>() || it.is::<Canvas>()) && it.state_flags().contains(gtk::StateFlags::ACTIVE)
            || self.children.iter().any(Self::is_held)
    }

    /// Scrolls as far down as another card with the same elements.
    pub fn take_scrolled(&self, other: &Self) {
        if let (Some(here), Some(there)) = (
            self.target.downcast_ref::<gtk::ScrolledWindow>(),
            other.target.downcast_ref::<gtk::ScrolledWindow>(),
        ) && self.node.id == other.node.id
        {
            as_far(here, there);
        }
        self.children.iter().zip(&other.children).for_each(|(here, there)| here.take_scrolled(there));
    }

    /// Takes over what has been typed in the text fields that the other card has too. They are matched by
    /// their ids.
    pub fn take_fields(&self, other: &Self) {
        if let (Kind::TextField { .. }, Some(id)) = (&self.node.kind, &self.node.id)
            && let Some(here) = self.target.downcast_ref::<gtk::Entry>()
            && let Some(there) = other.find(id).and_then(|field| field.downcast_ref::<gtk::Entry>())
        {
            self.actions.quietly(|| here.set_text(&there.text()));
        }
        self.children.iter().for_each(|child| child.take_fields(other));
    }

    /// Returns the id of the choices that the text field with the keyboard focus controls.
    pub fn picks(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| match &node.kind {
            Kind::TextField { picks, .. } => picks.as_deref(),
            _ => None,
        })
    }

    /// Tells the pill about an arrow key, if there is a group along the path whose pill wants the arrow keys.
    /// Returns whether there was one.
    pub fn tell_arrow(&self, path: &[usize], way: Way) -> bool {
        if let Kind::Group { arrows: Some(_), .. } = self.node.kind {
            self.actions.tell(&self.kit, Some(Value::Text(way.name().into())));
            return true;
        }
        let Some((i, rest)) = path.split_first() else { return false };
        self.children.get(*i).is_some_and(|c| c.tell_arrow(rest, way))
    }

    /// Moves the keyboard focus to the element at this path. Returns false if that isn't possible.
    pub fn stand_on(&self, path: &[usize]) -> bool {
        if let Kind::Group { .. } = self.node.kind
            && let Some(to) = path.iter().try_fold(self, |live, i| live.children.get(*i))
        {
            self.children.iter().for_each(|c| c.stand_alone(Some(&to.target)));
        }
        match path.split_first() {
            Some((i, rest)) => self.children.get(*i).is_some_and(|c| c.stand_on(rest)),
            None => self.target.grab_focus() || self.target.child_focus(gtk::DirectionType::TabForward),
        }
    }

    /// Returns the first element that can be used, and not only read.
    pub fn first_used(&self) -> Option<&gtk::Widget> {
        let used =
            !only_read(&self.node.kind) && self.target.is_focusable() || self.target.is::<gtk::Entry>();
        if used { Some(&self.target) } else { self.children.iter().find_map(Self::first_used) }
    }

    /// Returns the action that Esc sends when the keyboard focus is on `focus`: the nearest `back` around it.
    pub fn back(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| node.back.as_deref())
    }

    /// Returns the action that ← and → send on the slider with the keyboard focus, when the pill moves the
    /// slider itself.
    pub fn steps(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| node.wheel.as_deref().filter(|_| matches!(node.kind, Kind::Slider { .. })))
    }

    /// Returns the id of the element with the keyboard focus, or of the nearest one around it that has an id.
    pub fn id_at(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| node.id.as_deref())
    }

    /// Looks from the element with the keyboard focus and outwards, and returns the first value that `has`
    /// finds.
    fn around<'a>(
        &'a self,
        focus: &gtk::Widget,
        has: &impl Fn(&'a Node) -> Option<&'a str>,
    ) -> Option<&'a str> {
        if !focus.is_ancestor(&self.widget) && focus != &self.widget {
            return None;
        }
        self.children.iter().find_map(|c| c.around(focus, has)).or_else(|| has(&self.node))
    }

    /// Returns the widget that gets the keyboard focus for an id. For a group, that is its current element.
    pub fn find(&self, id: &str) -> Option<&gtk::Widget> {
        if self.node.id.as_deref() == Some(id) {
            let Kind::Group { current, .. } = &self.node.kind else { return Some(&self.target) };
            return self.children.iter().find_map(|c| c.find(current));
        }
        self.children.iter().find_map(|c| c.find(id))
    }
}

/// Puts the keyboard focus on the chosen option when the list of a drop-down opens. The first time, GTK would
/// put it on the first option, even though another one is marked.
fn start_on_chosen(list: &gtk::DropDown) {
    let inside = |of: &gtk::Widget| {
        let mut all = vec![of.clone()];
        while let Some(widget) = all.pop() {
            if let Some(view) = widget.downcast_ref::<gtk::ListView>() {
                return Some(view.clone());
            }
            all.extend(std::iter::successors(widget.first_child(), gtk::Widget::next_sibling));
        }
        None
    };
    let Some(view) = inside(list.upcast_ref()) else { return };
    // A long list has a text field for searching, and the keyboard focus must stay in it.
    let flags = if list.enables_search() { gtk::ListScrollFlags::NONE } else { gtk::ListScrollFlags::FOCUS };
    let list = list.downgrade();
    view.connect_map(move |view| {
        // This runs after GTK has put the focus where it wants, but before anything that waits. Otherwise a
        // key that is pressed in between would be undone.
        glib::idle_add_local_full(
            glib::Priority::HIGH,
            glib::clone!(
                #[weak]
                view,
                #[strong]
                list,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let chosen = list.upgrade().map(|list| list.selected());
                    if let Some(chosen) = chosen.filter(|at| *at != gtk::INVALID_LIST_POSITION) {
                        view.scroll_to(chosen, flags, None);
                    }
                    glib::ControlFlow::Break
                }
            ),
        );
    });
}

/// Wraps a label in a widget that can get the keyboard focus, because GTK doesn't let a label have it.
fn held(label: &gtk::Widget, text: &str, role: AccessibleRole) -> gtk::Widget {
    let holder = Pane::new(Form::Frame { padding: 0, radius: 0.0, color: gdk::RGBA::TRANSPARENT }, role);
    holder.update_property(&[Property::Label(text)]);
    holder.set_visible(!text.is_empty());
    // The label is hidden from screen readers, so that the text is only read once.
    label.update_state(&[State::Hidden(true)]);
    label.set_parent(&holder);
    holder.upcast()
}

/// Whether an element only says something, and can't be used.
fn only_read(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Text { .. }
            | Kind::Rolling { .. }
            | Kind::Rich { .. }
            | Kind::Heading { .. }
            | Kind::Row { action: None, .. }
            | Kind::Meter { .. }
    )
}

/// Tells a screen reader the place of each element in a list, so that it can say "3 of 12". A list is what a
/// column or a line has of rows to press, of chips, or of other things to press.
fn number(container: &Kind, children: &mut [Live]) {
    if !matches!(container, Kind::Column { .. } | Kind::Line { .. }) {
        return;
    }
    let kind = |live: &Live| match live.node.kind {
        Kind::Row { action: Some(_), .. } => Some(0),
        Kind::Chip { .. } => Some(1),
        Kind::Press { .. } => Some(2),
        _ => None,
    };
    let kinds: Vec<_> = children.iter().map(kind).collect();
    for (i, child) in children.iter_mut().enumerate() {
        let same = |among: &[Option<u8>]| among.iter().filter(|kind| **kind == kinds[i]).count() as i32;
        let nth = kinds[i].map(|_| (same(&kinds[..=i]), same(&kinds))).filter(|(_, all)| *all > 1);
        if child.nth == nth {
            continue;
        }
        child.nth = nth;
        match nth {
            Some((at, all)) => {
                child.target.update_relation(&[Relation::PosInSet(at), Relation::SetSize(all)])
            }
            None => {
                child.target.reset_relation(gtk::AccessibleRelation::PosInSet);
                child.target.reset_relation(gtk::AccessibleRelation::SetSize);
            }
        }
    }
}

/// Makes a group a single stop for the Tab key: its current element.
fn stand_at(children: &[Live], current: &str) {
    let here = children.iter().find_map(|c| c.find(current)).cloned();
    children.iter().for_each(|c| c.stand_alone(here.as_ref()));
}

/// Stops the keyboard focus from going to anything inside something that is one button, or that is read as
/// one thing.
fn inert(live: &Live) {
    live.target.set_focusable(false);
    live.children.iter().for_each(inert);
}

/// A drop-down with more options than this gets a text field for searching.
const SEARCHED: usize = 20;
/// The CSS class of a container that is read as one thing.
const WHOLE: &str = "whole";

fn in_whole(holder: &gtk::Widget) -> bool {
    std::iter::successors(Some(holder.clone()), gtk::Widget::parent).any(|w| w.has_css_class(WHOLE))
}

/// Lines up the elements of several lines in columns, each as wide as its widest element.
fn line_up(columns: &mut Vec<gtk::SizeGroup>, lines: &[Live]) {
    for line in lines {
        for (i, part) in line.children.iter().enumerate() {
            if columns.len() <= i {
                columns.push(gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
            }
            // If the element is already in the size group, GTK doesn't add it again.
            columns[i].add_widget(&part.widget);
        }
    }
}

fn moved(scale: &gtk::Scale, kit: &Rc<Kit>, actions: &Rc<Actions>, said: &Centred) {
    // While a slider is dragged, GTK lets it stop between its steps, so it is moved to the nearest step here.
    let range = scale.adjustment();
    let (value, least, step) = (scale.value(), range.lower(), range.step_increment());
    let whole = (least + ((value - least) / step).round() * step).min(range.upper());
    if !actions.quiet.get() && (whole - value).abs() > step * 1e-6 {
        return scale.set_value(whole);
    }
    if let Some(unit) = actions.unit.borrow().as_ref() {
        said.set_text(&format!("{}{unit}", shown(None, scale.value())));
    }
    if actions.quiet.get() {
        return;
    }
    if actions.live.get() {
        return actions.tell(kit, Some(Value::Number(scale.value())));
    }
    rest(scale, kit, actions);
}

/// The CSS class of a field where an input method is composing a character.
const COMPOSING: &str = "composing";

/// Whether the user can type in this widget.
pub fn is_text(focus: &gtk::Widget) -> bool {
    focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>()
}

/// Marks whether an input method is composing in this field. `word` is what it has so far, and is empty when
/// it is done.
pub fn compose(field: &impl IsA<gtk::Widget>, word: &str) {
    if word.is_empty() { field.remove_css_class(COMPOSING) } else { field.add_css_class(COMPOSING) }
}

pub fn composing(focus: &gtk::Widget) -> bool {
    focus.has_css_class(COMPOSING)
}

/// Makes the widget fade out and in again and again, if `breathes` is true. It doesn't move if the user wants
/// less motion, which `style.rs` takes care of.
pub fn breathing(widget: gtk::Widget, breathes: bool) -> gtk::Widget {
    if breathes {
        widget.add_css_class("breathes");
    }
    widget
}

/// Makes a screen reader say this text.
pub fn announce(widget: &gtk::Widget, text: &str) {
    // The card says it, because a screen reader doesn't hear anything from the text of a field, or from an
    // element it hasn't been to.
    let card = widget.ancestor(gtk::ScrolledWindow::static_type()).filter(|_| widget.is_mapped());
    if let Some(card) = card {
        card.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }
}

/// Tells a screen reader the value of a meter.
fn measure(share: &Pane, value: f64, said: &str) {
    share.update_property(&[
        Property::ValueMin(0.0),
        Property::ValueMax(1.0),
        Property::ValueNow(value),
        Property::ValueText(said),
    ]);
}

/// Sends the slider's value when it has rested and the pointer has let go of it. It waits, because the value
/// may change the bar itself, and the card with it.
fn rest(scale: &gtk::Scale, kit: &Rc<Kit>, actions: &Rc<Actions>) {
    let rested = glib::timeout_add_local_once(
        RESTED,
        glib::clone!(
            #[strong]
            kit,
            #[strong]
            actions,
            #[strong]
            scale,
            move || {
                actions.resting.take();
                if scale.state_flags().contains(gtk::StateFlags::ACTIVE) {
                    rest(&scale, &kit, &actions);
                } else {
                    actions.tell(&kit, Some(Value::Number(scale.value())));
                }
            }
        ),
    );
    if let Some(before) = actions.resting.replace(Some(rested)) {
        before.remove();
    }
}

/// Gives a drop-down its name for screen readers. The keyboard focus is really on a button inside it, and GTK
/// names both only by the chosen option. Here they also say what the option is for.
fn name_list(list: &gtk::DropDown, label: &str) {
    let chosen = list.selected_item().and_downcast::<gtk::StringObject>().map(|s| s.string());
    let name = format!("{label}: {}", chosen.unwrap_or_default());
    list.reset_relation(gtk::AccessibleRelation::LabelledBy);
    // Orca reads the chosen option once more after this name. The option must be in the name all the same,
    // because otherwise nothing would be said about it for the button inside the list.
    list.update_property(&[Property::Label(&name)]);
    if let Some(button) = list.first_child() {
        button.update_property(&[Property::Label(&name)]);
    }
}

fn chosen(options: &[ostrobar_protocol::node::Choice], value: &str) -> u32 {
    options.iter().position(|o| o.value == value).map_or(gtk::INVALID_LIST_POSITION, |i| i as u32)
}

/// Returns the text for a slider's value: the pill's own text, or else the number with at most two decimals.
fn shown(text: Option<&str>, value: f64) -> String {
    text.map_or_else(|| format!("{}", (value * 100.0).round() / 100.0), Into::into)
}

/// Whether two containers are the same, whatever is in them.
fn same_container(old: &Kind, new: &Kind) -> bool {
    match (old, new) {
        (Kind::Column { gap, align, .. }, Kind::Column { gap: g, align: a, .. }) => (gap, align) == (g, a),
        (Kind::Line { gap, align, wrap, .. }, Kind::Line { gap: g, align: a, wrap: w, .. }) => {
            (gap, align, wrap) == (g, a, w)
        }
        (Kind::Grid { columns, gap, .. }, Kind::Grid { columns: c, gap: g, .. }) => (columns, gap) == (c, g),
        (Kind::Table { gap, .. }, Kind::Table { gap: g, .. }) => gap == g,
        (Kind::Scroll { rows, end, .. }, Kind::Scroll { rows: r, end: e, .. }) => (rows, end) == (r, e),
        (Kind::Frame { color, padding, .. }, Kind::Frame { color: c, padding: p, .. }) => {
            (color, padding) == (c, p)
        }
        (Kind::Press { .. }, Kind::Press { .. }) | (Kind::Group { .. }, Kind::Group { .. }) => true,
        _ => false,
    }
}

/// Scrolls `here` as far down as `there`. This is done before it is laid out, and it stays there if it is
/// long enough.
pub fn as_far(here: &gtk::ScrolledWindow, there: &gtk::ScrolledWindow) {
    let (here, there) = (here.vadjustment(), there.vadjustment());
    here.configure(
        there.value(),
        there.lower(),
        there.upper(),
        there.step_increment(),
        there.page_increment(),
        there.page_size(),
    );
}

/// Starts at the end, and stays there when more is added, until the user scrolls to another place.
fn stay_at_end(at: &gtk::Adjustment) {
    let there = Rc::new(Cell::new(true));
    at.connect_value_changed({
        let there = there.clone();
        move |at| there.set(at.value() + at.page_size() >= at.upper() - 1.0)
    });
    at.connect_changed(move |at| {
        if there.get() {
            // This is done afterwards, because the list is being laid out now. If it moved now, it would be
            // drawn at its old place.
            let at = at.clone();
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                at.set_value(at.upper() - at.page_size());
                glib::ControlFlow::Break
            });
        }
    });
}

/// Returns the action of the link that is under the pointer.
fn link_at(within: &gtk::Widget, x: f64, y: f64) -> Option<String> {
    let label = within.pick(x, y, gtk::PickFlags::DEFAULT)?.downcast::<gtk::Label>().ok()?;
    label.current_uri().map(Into::into)
}

/// Gives the same slider another colour. It isn't replaced with a new one, since the user may be dragging it.
fn recolor(scale: &gtk::Scale, old: Option<&Color>, new: Option<&Color>) {
    if old != new {
        if let Some(Color::Theme(name)) = old {
            scale.remove_css_class(name);
        }
        if let Some(Color::Theme(name)) = new {
            scale.add_css_class(name);
        }
    }
}

/// Sends the element's `wheel` action when the mouse wheel is turned on it.
fn wheel(kit: &Rc<Kit>, actions: &Rc<Actions>) -> gtk::EventControllerScroll {
    let flags = gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE;
    let wheel = gtk::EventControllerScroll::new(flags);
    // This comes before what GTK itself does with the wheel, such as on a slider.
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (kit, actions) = (kit.clone(), actions.clone());
    wheel.connect_scroll(move |_, _, down| {
        let action = actions.wheel.borrow().clone();
        if let Some(action) = action.filter(|_| down != 0.0) {
            (kit.used)(&action, Some(Value::Number(-down)));
        }
        glib::Propagation::Stop
    });
    wheel
}

/// Sends the `aside` action for a click with the middle or right button.
fn aside(kit: &Rc<Kit>, actions: &Rc<Actions>) -> gtk::GestureClick {
    let click = gtk::GestureClick::builder().button(0).build();
    let (kit, actions) = (kit.clone(), actions.clone());
    click.connect_released(move |click, _, x, y| {
        let other = [gdk::BUTTON_MIDDLE, gdk::BUTTON_SECONDARY].contains(&click.current_button());
        if other
            && click.widget().is_some_and(|w| w.contains(x, y))
            && let Some(action) = actions.aside.borrow().clone()
        {
            (kit.used)(&action, None);
        }
    });
    click
}

/// Whether any of these elements has elements of its own. They are then treated as panes beside each other.
fn panes(children: &[Node]) -> bool {
    children.iter().any(|c| !c.children().is_empty())
}

/// Puts an element in its container, and replaces `instead_of` if there is one.
fn place(holder: &gtk::Widget, kind: &Kind, i: usize, child: &Live, instead_of: Option<&gtk::Widget>) {
    let widget = &child.widget;
    if holder.is::<gtk::Button>() || holder.ancestor(gtk::Button::static_type()).is_some() {
        inert(child);
    } else if in_whole(holder) {
        inert(child);
        // The whole container says it instead.
        widget.update_state(&[State::Hidden(true)]);
    }
    let to_gtk = |align: Align| match align {
        Align::Start => gtk::Align::Start,
        Align::Center => gtk::Align::Center,
        Align::End => gtk::Align::End,
        Align::Fill => gtk::Align::Fill,
    };
    match kind {
        Kind::Column { align, .. } => {
            let fills = matches!(child.node.kind, Kind::Separator | Kind::Drawing { .. });
            // A button is only as wide as its content.
            let own = matches!(child.node.kind, Kind::Button { .. } | Kind::Chip { .. });
            widget.set_halign(match align {
                _ if fills => gtk::Align::Fill,
                Align::Fill if own => gtk::Align::Start,
                align => to_gtk(*align),
            });
            widget.set_vexpand(child.node.grow);
        }
        Kind::Line { align, .. } => {
            // Beside other elements, the scrolling area is as wide as its content.
            if let Some(scrolled) = widget.downcast_ref::<gtk::ScrolledWindow>() {
                scrolled.set_propagate_natural_width(!child.node.grow);
            }
            // This text centres itself in all the height it gets.
            widget.set_valign(if widget.is::<Centred>() { gtk::Align::Fill } else { to_gtk(*align) });
            widget.set_hexpand(child.node.grow);
            // Beside other elements, a drawing keeps the size it says, also when it is inside a `Press`. On
            // its own, it fills the width.
            if let Some(canvas) = child.drawing().filter(|_| !child.node.grow) {
                canvas.fix_size();
            }
        }
        Kind::Group { .. } | Kind::Table { .. } => widget.set_hexpand(true),
        _ => {}
    }
    if let Some(grid) = holder.downcast_ref::<gtk::Grid>() {
        if let Some(old) = instead_of {
            grid.remove(old);
        }
        let columns = if let Kind::Grid { columns, .. } = kind { usize::from(*columns).max(1) } else { 1 };
        let at = i % columns;
        let wide = if child.node.grow && matches!(kind, Kind::Grid { .. }) { columns - at } else { 1 };
        grid.attach(widget, at as i32, (i / columns) as i32, wide as i32, 1);
    } else if let Some(overlay) = holder.downcast_ref::<gtk::Overlay>() {
        if i == 0 { overlay.set_child(Some(widget)) } else { overlay.add_overlay(widget) }
    } else if let Some(scrolled) = holder.downcast_ref::<gtk::ScrolledWindow>() {
        scrolled.set_child(Some(widget));
    } else if let Some(button) = holder.downcast_ref::<gtk::Button>() {
        button.set_child(Some(widget));
    } else {
        let before = instead_of.cloned().or_else(|| holder.last_child());
        widget.insert_after(holder, before.as_ref());
        if let Some(old) = instead_of {
            take_out(holder, old);
        }
    }
}

fn take_out(holder: &gtk::Widget, child: &gtk::Widget) {
    if let Some(line) = holder.downcast_ref::<gtk::Box>() {
        line.remove(child);
    } else if let Some(grid) = holder.downcast_ref::<gtk::Grid>() {
        grid.remove(child);
    } else {
        child.unparent();
    }
}

impl Kit {
    pub fn color(&self, color: Option<&Color>) -> gdk::RGBA {
        let color = color.map_or(Some(self.theme.role("text")), |c| self.theme.color(c));
        color.map_or(gdk::RGBA::TRANSPARENT, |c| rgba(c, 1.0))
    }

    pub fn text(
        &self,
        text: &str,
        size: TextSize,
        color: Option<&Color>,
        bold: bool,
        wrap: bool,
    ) -> gtk::Widget {
        let (px, color) = (self.theme.text(size), self.color(color));
        let widget: gtk::Widget = if wrap {
            let attributes = pango::AttrList::new();
            attributes.insert(pango::AttrSize::new_size_absolute(px * pango::SCALE));
            if bold {
                attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
            }
            let part = |v: f32| (v * 65535.0) as u16;
            let (r, g, b) = (part(color.red()), part(color.green()), part(color.blue()));
            attributes.insert(pango::AttrColor::new_foreground(r, g, b));
            let label = gtk::Label::builder().label(text).attributes(&attributes).xalign(0.0).wrap(true);
            label.wrap_mode(pango::WrapMode::WordChar).build().upcast()
        } else {
            Centred::line(text, px as f32, bold, color).upcast()
        };
        // An empty text is hidden, so that it doesn't leave a gap either.
        widget.set_visible(!text.is_empty());
        widget
    }

    fn rich(&self, runs: &[Run], size: TextSize, color: Option<&Color>, lines: Option<u16>) -> gtk::Label {
        let hex = |color: gdk::RGBA| {
            let part = |v: f32| (v * 255.0).round() as u8;
            format!("#{:02x}{:02x}{:02x}", part(color.red()), part(color.green()), part(color.blue()))
        };
        let (plain, link) = (hex(self.color(color)), hex(self.color(Some(&Color::theme("accent")))));
        let one = |run: &Run| {
            let color = if run.action.is_some() { &link } else { &plain };
            let mut text =
                format!("<span foreground=\"{color}\">{}</span>", glib::markup_escape_text(&run.text));
            for (is, tag) in [(run.bold, "b"), (run.italic, "i"), (run.underlined, "u")] {
                if is {
                    text = format!("<{tag}>{text}</{tag}>");
                }
            }
            match &run.action {
                Some(action) => {
                    let hint = Some(&run.hint).filter(|hint| !hint.is_empty());
                    let hint = hint.map(|hint| format!(" title=\"{}\"", glib::markup_escape_text(hint)));
                    let (action, hint) = (glib::markup_escape_text(action), hint.unwrap_or_default());
                    format!("<a href=\"{action}\"{hint}>{text}</a>")
                }
                None => text,
            }
        };
        let attributes = pango::AttrList::new();
        attributes.insert(pango::AttrSize::new_size_absolute(self.theme.text(size) * pango::SCALE));
        let label = gtk::Label::builder().attributes(&attributes).xalign(0.0).wrap(true);
        let label = label.wrap_mode(pango::WrapMode::WordChar).build();
        label.set_markup(&runs.iter().map(one).collect::<String>());
        if let Some(lines) = lines {
            label.set_lines(lines.into());
            label.set_ellipsize(pango::EllipsizeMode::End);
        }
        label
    }

    /// Makes a round picture as high as three lines of text, with the app's icon in its corner.
    fn avatar(&self, picture: &str, app: &str, icon: &str) -> gtk::Widget {
        let room = self.theme.px(36.0);
        let face =
            if picture.starts_with('/') { apps::round(picture, room) } else { apps::icon(picture, room) };
        let Some(face) = face else {
            return apps::icon(app, room).map_or_else(
                || {
                    let glyph = self.glyph(icon, TextSize::Title, Some(&Color::theme("textDim")));
                    glyph.set_size_request(room, room);
                    glyph
                },
                Cast::upcast,
            );
        };
        let all = gtk::Overlay::builder().child(&face).build();
        if let Some(icon) = apps::icon(app, self.theme.px(16.0)).filter(|_| app != picture) {
            icon.set_halign(gtk::Align::End);
            icon.set_valign(gtk::Align::End);
            all.add_overlay(&icon);
        }
        all.upcast()
    }

    pub fn heading(&self, text: &str) -> gtk::Widget {
        let attributes = pango::AttrList::new();
        attributes
            .insert(pango::AttrSize::new_size_absolute(self.theme.text(TextSize::Small) * pango::SCALE));
        attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
        attributes.insert(pango::AttrInt::new_letter_spacing(pango::SCALE));
        let part = |v: u8| u16::from(v) * 257;
        let dim = self.theme.role("textDim");
        attributes.insert(pango::AttrColor::new_foreground(part(dim.0), part(dim.1), part(dim.2)));
        let label = gtk::Label::builder()
            .label(text.to_uppercase())
            .attributes(&attributes)
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::End)
            .accessible_role(AccessibleRole::Heading)
            .build();
        // The label's text is in capitals, so a screen reader gets it as it was written. Otherwise it might
        // read it letter by letter.
        label.update_property(&[Property::Label(text)]);
        label.upcast()
    }

    /// Returns the bar of a meter, filled to this share.
    fn share(&self, value: f64, color: Option<&Color>) -> Form {
        Form::Share {
            share: value as f32,
            track: self.color(Some(&Color::theme("bgHigh"))),
            color: self.color(Some(color.unwrap_or(&Color::theme("accent")))),
        }
    }

    /// Returns the icon font's character for an icon's name.
    fn icon<'a>(&'a self, icon: &'a str) -> &'a str {
        self.theme.icon(icon).unwrap_or(if icon.chars().count() <= 2 { icon } else { "?" })
    }

    /// Makes the text that is shown when there is nothing to choose from, or None if it is empty.
    fn nothing(&self, text: &str) -> Option<gtk::Widget> {
        let color = Color::theme("textFaint");
        (!text.is_empty()).then(|| self.text(text, TextSize::Body, Some(&color), false, false))
    }

    /// Makes one row in a list of choices. A row with an icon is as high as two lines of text.
    fn item(&self, item: &Item) -> gtk::Widget {
        let role = AccessibleRole::Presentation;
        let line = gtk::Box::builder().spacing(self.theme.space(3.0)).accessible_role(role).build();
        let marked = !item.app.is_empty() || !item.icon.is_empty();
        let height = if item.picture.is_some() {
            64.0
        } else if marked {
            44.0
        } else {
            34.0
        };
        line.set_height_request(self.theme.px(height));
        if let Some(path) = &item.picture {
            let picture =
                gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).can_shrink(true).build();
            if !path.is_empty() {
                picture.set_filename(Some(path));
            }
            // The picture lies on top of an empty box, which keeps the same size whatever size the picture
            // has.
            let room = gtk::Box::builder().accessible_role(role).build();
            room.set_size_request(self.theme.px(92.0), self.theme.px(52.0));
            let room = gtk::Overlay::builder().child(&room).valign(gtk::Align::Center).build();
            room.add_overlay(&picture);
            line.append(&room);
        } else if let Some(icon) = apps::icon(&item.app, self.theme.px(28.0)) {
            line.append(&icon);
        } else if marked {
            let icon = if item.icon.is_empty() { "app" } else { &item.icon };
            let color = item.color.clone().unwrap_or_else(|| Color::theme("textDim"));
            let glyph = self.glyph(icon, TextSize::Title, Some(&color));
            let (form, side) = (self.color(Some(&Color::theme("bgHigh"))), self.theme.px(28.0));
            let form = Form::Frame { padding: 0, radius: self.theme.sizes.radius as f32, color: form };
            let ground = Pane::new(form, role);
            glyph.set_size_request(side, side);
            glyph.set_parent(&ground);
            ground.set_valign(gtk::Align::Center);
            line.append(&ground);
        }
        if !item.lead.is_empty() {
            let color = Color::theme(if item.on { "highlight" } else { "textFaint" });
            let lead = Centred::new(
                self.icon(&item.lead),
                self.theme.text(TextSize::Small) as f32,
                false,
                Some(self.color(Some(&color))),
            );
            lead.set_width_request(self.theme.px(26.0));
            line.append(&lead);
        }
        let (dim, on) = (Color::theme("textDim"), Color::theme("highlight"));
        let color = if item.on { Some(&on) } else { item.picture.as_ref().map(|_| &dim) };
        let label = self.text(&item.label, TextSize::Body, color, marked || item.on, false);
        let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).accessible_role(role).build();
        texts.set_hexpand(true);
        if item.detail.is_empty() {
            label.set_vexpand(true);
            texts.append(&label);
        } else {
            texts.set_valign(gtk::Align::Center);
            texts.set_spacing(self.theme.space(0.5));
            texts.append(&label);
            texts.append(&self.text(&item.detail, TextSize::Tiny, Some(&dim), false, false));
        }
        line.append(&texts);
        if !item.value.is_empty() {
            let color = if item.on && item.lead.is_empty() { &on } else { &dim };
            line.append(&self.text(&item.value, TextSize::Small, Some(color), false, false));
        }
        if item.faint {
            line.set_opacity(0.5);
        }
        line.upcast()
    }

    /// Makes one tile among choices that are shown as tiles.
    fn tile(&self, item: &Item) -> gtk::Widget {
        let text = Centred::new(&item.label, self.theme.px(22.0) as f32, true, Some(self.color(None)));
        text.set_height_request(self.theme.px(44.0));
        text.upcast()
    }

    fn rolling(&self, text: &str, size: TextSize, color: Option<&Color>, bold: bool) -> Centred {
        let (px, scale) = (self.theme.text(size) as f32, self.theme.px(100.0) as f32 / 100.0);
        let line = Centred::rolling(text, px, bold, self.color(color), (scale, 0, self.theme.reduce_motion));
        line.set_visible(!text.is_empty());
        line
    }

    fn glyph(&self, icon: &str, size: TextSize, color: Option<&Color>) -> gtk::Widget {
        Centred::new(self.icon(icon), self.theme.text(size) as f32, true, Some(self.color(color))).upcast()
    }

    /// Makes an app's icon, one and a half times as big as text of that size. If the app has no icon, a
    /// character from the icon font takes the same space.
    fn app_icon(&self, app: &str, otherwise: &str, size: TextSize, color: Option<&Color>) -> gtk::Widget {
        let room = self.theme.text(size) * 3 / 2;
        apps::icon(app, room).map_or_else(
            || {
                let glyph = self.glyph(otherwise, size, color);
                glyph.set_size_request(room, room);
                glyph
            },
            Cast::upcast,
        )
    }

    fn line(&self) -> gtk::Box {
        gtk::Box::new(gtk::Orientation::Horizontal, self.theme.space(2.0))
    }

    /// Returns the height of this many rows, in pixels.
    fn rows(&self, rows: u16) -> i32 {
        i32::from(rows) * self.theme.px(ROW)
    }

    /// Fills a button or a chip with its icon and label, and sets how it looks.
    fn dress(&self, button: &gtk::Button, kind: &Kind, grows: bool) {
        let (label, icon, accent) = match kind {
            Kind::Button { label, icon, accent, .. } => (label, icon, *accent),
            Kind::Chip { label, icon, on, .. } => (label, icon, *on),
            _ => return,
        };
        let plain = matches!(kind, Kind::Chip { plain: true, .. });
        let (size, color) = match (plain, accent) {
            (true, true) => (TextSize::Small, "text"),
            (true, false) => (TextSize::Small, "textSoft"),
            (false, true) => (TextSize::Body, "textOnAccent"),
            (false, false) => (TextSize::Body, "buttonText"),
        };
        let color = Color::theme(color);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, self.theme.space(1.5));
        line.set_halign(if grows || plain { gtk::Align::Start } else { gtk::Align::Center });
        if !icon.is_empty() && !plain {
            line.append(&self.glyph(icon, TextSize::Medium, Some(&color)));
        }
        line.append(&self.text(label, size, Some(&color), false, false));
        button.set_child(Some(&line));
        if accent {
            button.add_css_class("accent");
        } else {
            button.remove_css_class("accent");
        }
        if let Some(chip) = button.downcast_ref::<gtk::ToggleButton>() {
            chip.set_active(accent);
        }
    }

    fn row(&self, kind: &Kind) -> gtk::Widget {
        // A row that can't be pressed is read as one text.
        let role = if matches!(kind, Kind::Row { action: None, .. }) {
            AccessibleRole::Label
        } else {
            AccessibleRole::Generic
        };
        let line = gtk::Box::builder().spacing(self.theme.space(2.0)).accessible_role(role).build();
        line.set_height_request(self.theme.px(ROW));
        let Kind::Row { label, value, icon, app, color, .. } = kind else { return line.upcast() };
        let soft = Color::theme("textSoft");
        let tint = Some(color.as_ref().unwrap_or(&soft));
        if !app.is_empty() {
            line.append(&self.app_icon(
                app,
                if icon.is_empty() { "app" } else { icon },
                TextSize::Body,
                tint,
            ));
        } else if !icon.is_empty() {
            line.append(&self.glyph(icon, TextSize::Medium, tint));
        }
        let name = self.text(label, TextSize::Body, Some(&soft), false, false);
        name.set_hexpand(true);
        name.set_visible(true);
        line.append(&name);
        line.append(&self.text(value, TextSize::Body, color.as_ref(), false, false));
        line.upcast()
    }

    fn value(&self, text: Option<&str>, value: f64) -> Centred {
        let (px, color) = (self.theme.text(TextSize::Body) as f32, self.color(None));
        Centred::line(&shown(text, value), px, false, color)
    }

    /// Puts a field on a line after its label. If the label is empty, the line has only the field, which is
    /// then named by `spoken`.
    fn field(&self, name: &str, what: &impl IsA<gtk::Widget>) -> gtk::Box {
        let line = self.line();
        if !name.is_empty() {
            let label = self.text(name, TextSize::Body, Some(&Color::theme("textSoft")), false, false);
            label.set_width_request(self.theme.px(110.0));
            self.names.add_widget(&label);
            line.append(&label);
        }
        what.set_hexpand(true);
        line.append(what);
        line
    }

    /// Makes the empty widget for a container. `whole` means that a screen reader reads the container as one
    /// thing.
    fn container(&self, kind: &Kind, whole: bool) -> gtk::Widget {
        let space = |gap: f32| self.theme.space(gap);
        let role = if whole { AccessibleRole::Label } else { AccessibleRole::Generic };
        let pane = if whole { AccessibleRole::Label } else { AccessibleRole::Group };
        let boxed = |way, gap| {
            gtk::Box::builder().orientation(way).spacing(gap).accessible_role(role).build().upcast()
        };
        match kind {
            Kind::Line { gap, wrap: true, .. } => Pane::new(Form::Flow { gap: space(*gap) }, pane).upcast(),
            Kind::Line { gap, .. } => boxed(gtk::Orientation::Horizontal, space(*gap)),
            Kind::Grid { gap, .. } => gtk::Grid::builder()
                .row_spacing(space(*gap))
                .column_spacing(space(*gap))
                .column_homogeneous(true)
                .accessible_role(role)
                .build()
                .upcast(),
            Kind::Stack { .. } => gtk::Overlay::builder().accessible_role(role).build().upcast(),
            Kind::Scroll { rows, end, .. } => {
                let scrolled = gtk::ScrolledWindow::builder()
                    .focusable(false)
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .max_content_height(self.rows(*rows))
                    .build();
                if *end {
                    stay_at_end(&scrolled.vadjustment());
                }
                scrolled.upcast()
            }
            Kind::Frame { color, padding, .. } => {
                let color = self.color(Some(color.as_ref().unwrap_or(&Color::theme("bgRaised"))));
                let radius = self.theme.sizes.radius as f32;
                let form = Form::Frame { padding: space(*padding), radius, color };
                Pane::new(form, pane).upcast()
            }
            Kind::Press { .. } => {
                let button = gtk::Button::new();
                button.add_css_class("press");
                button.upcast()
            }
            Kind::Column { gap, .. } | Kind::Table { gap, .. } => {
                boxed(gtk::Orientation::Vertical, space(*gap))
            }
            _ => boxed(gtk::Orientation::Vertical, 0),
        }
    }
}
