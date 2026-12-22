//! An open card or panel: what's in it, and its frame on its way open or closed.

use crate::{
    choices::Choices,
    cover::Cover,
    elements::{self, Kit, Live, Says},
    nodes,
    rail::{TabAt, Times},
};
use gtk::{accessible::Property, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    card::{Kind, Rect, ease},
    steps::{self, Way},
    theme::Theme,
};
use ostrobar_protocol::view::{Part, View};
use std::rc::Rc;

pub struct Sheet {
    pub at: TabAt,
    pub part: Part,
    pub kind: Kind,
    /// Grown out of its pill alone.
    pub grown: bool,
    pub view: View,
    live: Live,
    /// What's in it, scrolled when there's no room for it all.
    pub body: gtk::ScrolledWindow,
    pub heading: gtk::Widget,
    kit: Rc<Kit>,
    /// The frame: where it set out from, is now and is going.
    start: Rect,
    pub now: Rect,
    pub to: Rect,
    since: Option<i64>,
    moving: bool,
    /// How much of what's in it is seen, from 0 to 1, since when it's changing, and from what.
    pub seen: f32,
    faded_from: f32,
    fading_since: Option<i64>,
    pub closing: bool,
    /// Grown out of its pill: its covers that the tab has too, each on its way from there (by its id).
    covers: Vec<Moving>,
}

/// A cover on its way with the frame, as the frame is.
struct Moving {
    id: String,
    start: Rect,
    now: Rect,
    to: Rect,
    /// Its corners: where it set out from, and now.
    round: (f32, f32, f32),
}

/// Over and under what's in a card, in pixels: the keyboard's ring goes that far outside the part it's around, and is
/// cut off where the card's content ends.
pub const RING: i32 = 4;

fn hold(body: &gtk::ScrolledWindow, live: &Live) {
    live.widget.set_margin_top(RING);
    live.widget.set_margin_bottom(RING);
    body.set_child(Some(&live.widget));
}

impl Sheet {
    /// Built, and in `parent`, but not shown yet.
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

    /// It's drawn in that look.
    pub fn looks(&self, theme: &Theme) -> bool {
        *self.kit.theme == *theme
    }

    /// Something in it is on its way with the pointer, and would be lost if it was made anew.
    pub fn is_held(&self) -> bool {
        self.live.is_held()
    }

    pub fn says(&self) -> &Says {
        &self.kit.says
    }

    /// In another's place, as that is now: the same frame, and the keyboard where it was.
    pub fn instead_of(&mut self, other: &Self, focus: Option<&gtk::Widget>) {
        (self.start, self.now, self.to) = (other.now, other.now, other.now);
        (self.seen, self.faded_from) = (other.seen, other.seen);
        self.body.set_child_visible(true);
        self.heading.set_child_visible(true);
        // (the same view in another look: each part has its like)
        if self.view.root == other.view.root {
            self.live.take_typed(&other.live);
        }
        elements::as_far(&self.body, &other.body);
        self.live.take_scrolled(&other.live);
        if let Some(path) = focus.and_then(|f| other.live.way_to(f)) {
            self.live.stand_on(&path);
        }
    }

    /// The pill's other view of the same: what's typed goes on in it. Gives the field with the keyboard, and where in
    /// its text.
    pub fn go_on_from(&self, other: &Self) -> Option<(String, i32)> {
        self.live.take_fields(&other.live);
        let field = other.typed_in()?;
        Some((other.id_at(field.upcast_ref())?, field.position()))
    }

    /// The keyboard goes on in that field, where it was in the text.
    pub fn go_on_in(&self, field: &str, at: i32) {
        if let Some(field) = self.live.find(field) {
            field.grab_focus();
        }
        self.go_on_at(at);
    }

    /// Its field with the keyboard.
    fn typed_in(&self) -> Option<gtk::Entry> {
        let focus = self.body.root().and_then(|root| root.focus())?;
        focus.ancestor(gtk::Entry::static_type()).and_downcast().filter(|_| self.has_keyboard())
    }

    /// The keyboard is in the text at `at`, with none of it chosen: what's typed next is added.
    pub fn go_on_at(&self, at: i32) {
        if let Some(field) = self.typed_in() {
            field.set_position(at);
        }
    }

    /// The keyboard is in the field that's ready for it, with this added to its text.
    pub fn type_in(&self, text: &str) {
        if let Some(field) = self.typed_in() {
            let mut at = field.position();
            field.insert_text(text, &mut at);
            field.set_position(at);
        }
    }

    /// A field here is to have the keyboard as soon as it's open.
    pub fn is_ready(&self) -> bool {
        self.view.root.is_ready()
    }

    /// What the field with the keyboard picks in.
    pub fn picks(&self, focus: &gtk::Widget) -> Option<Choices> {
        self.live.find(self.live.picks(focus)?)?.downcast_ref().cloned()
    }

    /// What its pill shows there now. Its frame follows when it's laid out.
    pub fn set(&mut self, view: &View) {
        if *view == self.view {
            return;
        }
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
        // what had the keyboard is in another place (a list that's sorted anew): it goes along
        if let (Some(way), Some(names)) = (&had, &names)
            && !wants
            && self.live.names(way) != *names
            && let Some(id) = names.last().filter(|id| !id.is_empty())
            && !self.live.grouped(way)
            && let Some(there) = self.live.find(id)
        {
            there.grab_focus();
            return;
        }
        // what had the keyboard is gone: it goes to what's nearest there, else where it starts; not to wherever GTK
        // would put it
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

    /// The part that's to have the keyboard first: the one the pill says, else the first that's used; with the
    /// keyboard (`all`) the first of all, so a screen reader starts at the top.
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

    /// The keyboard from a part to the next that way. False: there's none.
    /// The id of the part the keyboard is on: the nearest around it that has one.
    pub fn id_at(&self, focus: &gtk::Widget) -> Option<String> {
        self.live.id_at(focus).map(Into::into)
    }

    /// What Esc sends with the keyboard on `focus`, instead of closing.
    pub fn back(&self, focus: &gtk::Widget) -> Option<String> {
        self.live.back(focus).map(Into::into)
    }

    /// What ← and → send there, instead of moving the slider.
    pub fn steps(&self, focus: &gtk::Widget) -> Option<String> {
        self.live.steps(focus).map(Into::into)
    }

    pub fn walk(&self, from: &gtk::Widget, way: Way) -> bool {
        let Some(from) = self.live.way_to(from) else { return false };
        if self.live.tell_arrow(&from, way) {
            return true;
        }
        let to = steps::step(&self.live.spot(self.body.upcast_ref(), false), &from, way);
        to.is_some_and(|to| self.live.stand_on(&to))
    }

    /// Where it starts from.
    pub fn from(&mut self, now: Rect) {
        (self.now, self.to, self.start) = (now, now, now);
    }

    /// As another of the same pill is now.
    pub fn follow(&mut self, other: &Self) {
        self.from(other.now);
        self.covers = other.covers.iter().map(Moving::stop).collect();
    }

    /// Where its covers are in the end, and on the tab: as they're to be when it's open and when it's closed.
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
            // (one that's laid out anew while it stands still is there at once)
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

    /// Its covers where they are on their way.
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

    /// A step on its way. False once it's there.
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

    /// Where it is now, to go on from there.
    fn stop(&self) -> Self {
        let round = (self.round.1, self.round.1, self.round.1);
        Self { id: self.id.clone(), start: self.now, now: self.now, to: self.now, round }
    }
}
