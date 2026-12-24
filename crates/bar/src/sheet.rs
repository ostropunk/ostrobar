//! An open card or panel: its content, and its frame while it opens or closes.

use crate::{
    choices::Choices,
    cover::Cover,
    elements::{self, Kit, Live, Says},
    nodes,
    screen_bar::{TabAt, Times},
};
use gtk::{accessible::Property, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    card::{Kind, Rect, ease},
    spoken,
    steps::{self, Way},
    theme::Theme,
};
use ostrobar_protocol::view::{Part, View};
use std::rc::Rc;

pub struct Sheet {
    pub at: TabAt,
    pub part: Part,
    pub kind: Kind,
    /// Whether the card grows out of its pill alone, and not out of the whole box.
    pub grown: bool,
    pub view: View,
    live: Live,
    /// The content, which scrolls when there isn't room for all of it.
    pub body: gtk::ScrolledWindow,
    pub heading: gtk::Widget,
    kit: Rc<Kit>,
    /// The place of the frame where its movement started, where it is now, and where it is going.
    start: Rect,
    pub now: Rect,
    pub to: Rect,
    /// When the movement started, in microseconds. None until its first frame.
    since: Option<i64>,
    moving: bool,
    /// How much of the content is visible, from 0 to 1.
    pub seen: f32,
    /// The value of `seen` when the fading started.
    faded_from: f32,
    /// When the fading started, in microseconds. None until its first frame.
    fading_since: Option<i64>,
    pub closing: bool,
    /// The pictures that the tab has too, when the card grows out of its pill. Each one moves from its place
    /// on the tab to its place in the card.
    covers: Vec<Moving>,
}

/// A picture that moves together with the frame. It is found by its id, and its places are like those of the
/// frame.
struct Moving {
    id: String,
    start: Rect,
    now: Rect,
    to: Rect,
    /// The radius of its corners at the start, now and at the end.
    round: (f32, f32, f32),
}

/// The space above and below the content of a card, in pixels. The ring that shows the keyboard focus goes
/// this far outside its element, and would otherwise be cut off at the edge of the content.
pub const RING: i32 = 4;

fn hold(body: &gtk::ScrolledWindow, live: &Live) {
    live.widget.set_margin_top(RING);
    live.widget.set_margin_bottom(RING);
    body.set_child(Some(&live.widget));
}

impl Sheet {
    /// Builds the card and puts it in `parent`, but doesn't show it yet.
    pub fn new(
        parent: &impl IsA<gtk::Widget>,
        at: TabAt,
        part: Part,
        (kind, grown): (Kind, bool),
        view: View,
        kit: Rc<Kit>,
    ) -> Self {
        let live = Live::new(&view.root, &kit);
        let body = gtk::ScrolledWindow::builder()
            .focusable(false)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .build();
        hold(&body, &live);
        body.update_property(&[Property::Label(&view.name)]);
        let heading = kit.heading(&view.name);
        body.set_parent(parent);
        heading.set_parent(parent);
        body.set_child_visible(false);
        heading.set_child_visible(false);
        Self {
            at,
            part,
            kind,
            grown,
            view,
            live,
            body,
            heading,
            kit,
            start: Rect::default(),
            now: Rect::default(),
            to: Rect::default(),
            since: None,
            moving: false,
            seen: 0.0,
            faded_from: 0.0,
            fading_since: None,
            closing: false,
            covers: Vec::new(),
        }
    }

    /// Whether the card is drawn with this theme.
    pub fn looks(&self, theme: &Theme) -> bool {
        *self.kit.theme == *theme
    }

    /// Whether the user is dragging something in the card with the pointer. That would be lost if the card
    /// was built again.
    pub fn is_held(&self) -> bool {
        self.live.is_held()
    }

    pub fn says(&self) -> &Says {
        &self.kit.says
    }

    /// Takes the place of another card as that one is now, with the same frame and the keyboard focus at the
    /// same element.
    pub fn instead_of(&mut self, other: &Self, focus: Option<&gtk::Widget>) {
        (self.start, self.now, self.to) = (other.now, other.now, other.now);
        (self.seen, self.faded_from) = (other.seen, other.seen);
        self.body.set_child_visible(true);
        self.heading.set_child_visible(true);
        // It is the same view with another look, so each element has one that matches it.
        if self.view.root == other.view.root {
            self.live.take_typed(&other.live);
        }
        elements::as_far(&self.body, &other.body);
        self.live.take_scrolled(&other.live);
        if let Some(path) = focus.and_then(|f| other.live.way_to(f)) {
            self.live.stand_on(&path);
        }
    }

    /// Continues from the pill's other view, when a peek becomes a full card. The text that has been typed is
    /// taken over. Returns the id of the field with the keyboard focus and the cursor's position in its text.
    pub fn go_on_from(&self, other: &Self) -> Option<(String, i32)> {
        self.live.take_fields(&other.live);
        let field = other.typed_in()?;
        Some((other.id_at(field.upcast_ref())?, field.position()))
    }

    /// Moves the keyboard focus to that field, with the cursor at the same position as before.
    pub fn go_on_in(&self, field: &str, at: i32) {
        if let Some(field) = self.live.find(field) {
            field.grab_focus();
        }
        self.go_on_at(at);
    }

    /// Returns the text field in this card that has the keyboard focus.
    fn typed_in(&self) -> Option<gtk::Entry> {
        let focus = self.body.root().and_then(|root| root.focus())?;
        focus.ancestor(gtk::Entry::static_type()).and_downcast().filter(|_| self.has_keyboard())
    }

    /// Puts the cursor at `at` in the text, with nothing selected, so that what is typed next is added. -1 is
    /// the end of the text.
    pub fn go_on_at(&self, at: i32) {
        if let Some(field) = self.typed_in() {
            field.set_position(at);
        }
    }

    /// Adds this text at the cursor, in the text field that has the keyboard focus.
    pub fn type_in(&self, text: &str) {
        if let Some(field) = self.typed_in() {
            let mut at = field.position();
            field.insert_text(text, &mut at);
            field.set_position(at);
        }
    }

    /// Whether the card has a field that wants the keyboard focus as soon as the card opens.
    pub fn is_ready(&self) -> bool {
        self.view.root.is_ready()
    }

    /// Returns the choices that the text field with the keyboard focus controls.
    pub fn picks(&self, focus: &gtk::Widget) -> Option<Choices> {
        self.live.find(self.live.picks(focus)?)?.downcast_ref().cloned()
    }

    /// Shows a new version of the pill's view. The frame changes when the card is laid out next.
    pub fn set(&mut self, view: &View) {
        if *view == self.view {
            return;
        }
        let before = spoken::news(&self.view.root);
        self.renew(view);
        // This comes last, because a screen reader stops talking when the keyboard focus moves.
        let new = spoken::news(&view.root).into_iter().filter(|said| !before.contains(said));
        new.for_each(|said| self.body.announce(&said, gtk::AccessibleAnnouncementPriority::Medium));
    }

    fn renew(&mut self, view: &View) {
        if view.name != self.view.name {
            if let (Some(parent), old) = (self.heading.parent(), self.heading.clone()) {
                self.heading = self.kit.heading(&view.name);
                self.heading.set_parent(&parent);
                old.unparent();
            }
            self.body.update_property(&[Property::Label(&view.name)]);
        }
        let focus = self.body.root().and_then(|root| root.focus());
        let had =
            focus.filter(|_| self.has_keyboard()).map(|focus| self.live.way_to(&focus).unwrap_or_default());
        let names = had.as_ref().map(|way| self.live.names(way));
        let wants = view.focus != self.view.focus;
        if self.live.set(&view.root) {
            hold(&self.body, &self.live);
        }
        self.view = view.clone();
        let focused = self.body.root().and_then(|root| root.focus());
        // The element that had the keyboard focus is now at another place, for example because a list was
        // sorted again. The focus goes along with it.
        if let (Some(way), Some(names)) = (&had, &names)
            && !wants
            && self.live.names(way) != *names
            && let Some(id) = names.last().filter(|id| !id.is_empty())
            && !self.live.grouped(way)
            && let Some(there) = self.live.find(id)
        {
            // A field that already has the focus would get all its text selected.
            if !focused.is_some_and(|focus| focus == *there || focus.is_ancestor(there)) {
                there.grab_focus();
            }
            return;
        }
        // The element that had the keyboard focus is gone. The focus goes to the nearest one, or else to
        // where it starts in the card. Without this, GTK would choose a place by itself.
        if let (Some(way), Some(names)) = (had, names)
            && !self.has_keyboard()
        {
            let same = self.live.names(&way).iter().zip(&names).take_while(|(now, was)| now == was).count();
            let spot = self.live.spot(self.body.upcast_ref(), false);
            let near = steps::left(&spot, &way, same).filter(|_| !wants);
            if !near.is_some_and(|near| self.live.stand_on(&near)) {
                self.focus(false);
            }
        }
    }

    fn has_keyboard(&self) -> bool {
        let focus = self.body.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.body))
    }

    /// Gives the keyboard focus to the element that the pill has chosen, or else to the first one that can be
    /// used. If `all` is true, because the card was opened with the keyboard, it goes to the first element of
    /// all, so that a screen reader starts at the top.
    pub fn focus(&self, all: bool) {
        let wanted = self.view.focus.as_ref().and_then(|id| self.live.find(id));
        if wanted.is_some_and(gtk::prelude::WidgetExt::grab_focus) {
            return;
        }
        let first = self.live.first_used().filter(|_| !all);
        if !first.is_some_and(gtk::prelude::WidgetExt::grab_focus) {
            self.body.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// Returns the id of the element with the keyboard focus, or of the nearest one around it that has an id.
    pub fn id_at(&self, focus: &gtk::Widget) -> Option<String> {
        self.live.id_at(focus).map(Into::into)
    }

    /// Returns the action that Esc sends instead of closing the card, when the keyboard focus is on `focus`.
    pub fn back(&self, focus: &gtk::Widget) -> Option<String> {
        self.live.back(focus).map(Into::into)
    }

    /// Returns the action that ← and → send there, instead of moving the slider.
    pub fn steps(&self, focus: &gtk::Widget) -> Option<String> {
        self.live.steps(focus).map(Into::into)
    }

    /// Moves the keyboard focus with an arrow key. Returns false if there is nothing more in that direction.
    pub fn walk(&self, from: &gtk::Widget, way: Way) -> bool {
        let Some(from) = self.live.way_to(from) else { return false };
        if self.live.tell_arrow(&from, way) {
            return true;
        }
        let to = steps::step(&self.live.spot(self.body.upcast_ref(), false), &from, way);
        to.is_some_and(|to| self.live.stand_on(&to))
    }

    /// Sets where the frame starts, without any movement.
    pub fn from(&mut self, now: Rect) {
        (self.now, self.to, self.start) = (now, now, now);
    }

    /// Continues from where another card of the same pill or box is now.
    pub fn follow(&mut self, other: &Self) {
        self.from(other.now);
        self.covers = other.covers.iter().map(Moving::stop).collect();
    }

    /// Sets where the pictures are going: to their places in the card when it opens, and to their places on
    /// the tab when it closes. `on_tab` are the pictures on the tab, and `at` returns the place of a picture.
    pub fn place_covers(&mut self, on_tab: &[Cover], at: impl Fn(&Cover) -> Option<Rect>) {
        for own in self.own_covers() {
            let id = own.widget_name();
            let Some(tab) = on_tab.iter().find(|cover| cover.widget_name() == id) else { continue };
            let (Some(there), Some(here)) = (at(tab), at(&own)) else { continue };
            own.set_away(true);
            let i = self.covers.iter().position(|one| one.id == id).unwrap_or_else(|| {
                let round = (tab.radius(), tab.radius(), tab.radius());
                self.covers.push(Moving { id: id.into(), start: there, now: there, to: there, round });
                self.covers.len() - 1
            });
            let one = &mut self.covers[i];
            let (to, round) = if self.closing { (there, tab.radius()) } else { (here, own.radius()) };
            // If the card is laid out again while it isn't moving, the picture goes to its new place at once.
            if one.to != to {
                (one.start, one.to) = (one.now, to);
                one.round = (one.round.1, one.round.1, round);
                if !self.moving {
                    one.step(1.0);
                }
            }
        }
    }

    fn own_covers(&self) -> Vec<Cover> {
        if self.grown { nodes::all_in(&self.live.widget) } else { Vec::new() }
    }

    /// Draws the pictures where they are at this moment.
    pub fn draw_covers(&self, snapshot: &gtk::Snapshot) {
        for own in self.own_covers() {
            if let Some(one) = self.covers.iter().find(|one| one.id == own.widget_name()) {
                own.draw(snapshot, one.now, one.round.1);
            }
        }
    }

    pub fn go(&mut self, to: Rect) {
        if to != self.to {
            (self.start, self.to, self.since, self.moving) = (self.now, to, None, true);
        }
    }

    pub fn close(&mut self) {
        self.closing = true;
        self.fade();
    }

    pub fn fade(&mut self) {
        (self.faded_from, self.fading_since) = (self.seen, None);
    }

    /// Moves the frame, the pictures and the fading one step forward. `time` is the time of the screen's
    /// frame in microseconds, and `takes` is how long the movement lasts in milliseconds. Returns false when
    /// everything has arrived.
    pub fn step(&mut self, time: i64, takes: f32, times: Times) -> bool {
        let ms = |since: &mut Option<i64>| (time - *since.get_or_insert(time)) as f32 / 1000.0;
        if self.moving {
            let t = ease(ms(&mut self.since), takes);
            self.now = self.start.toward(self.to, t);
            self.covers.iter_mut().for_each(|one| one.step(t));
            self.moving = t < 1.0;
        }
        let goal = if self.closing { 0.0 } else { 1.0 };
        if self.seen != goal {
            let fade = if self.closing { times.fade_out } else { times.fade_in }.as_millis() as f32;
            let t =
                if takes == 0.0 || fade == 0.0 { 1.0 } else { (ms(&mut self.fading_since) / fade).min(1.0) };
            self.seen = self.faded_from + (goal - self.faded_from) * t;
        }
        self.moving || self.seen != goal
    }

    pub fn gone(&self) -> bool {
        self.closing && !self.moving && self.seen == 0.0
    }

    pub fn take_out(&self) {
        self.body.unparent();
        self.heading.unparent();
    }
}

impl Moving {
    fn step(&mut self, t: f32) {
        self.now = self.start.toward(self.to, t);
        self.round.1 = self.round.0 + (self.round.2 - self.round.0) * t;
    }

    /// Returns the picture standing still where it is now, so that a new movement can start from there.
    fn stop(&self) -> Self {
        let round = (self.round.1, self.round.1, self.round.1);
        Self { id: self.id.clone(), start: self.now, now: self.now, to: self.now, round }
    }
}
