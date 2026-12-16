//! An open card or panel: what's in it, and its frame on its way open or closed.

use crate::{
    elements::{Kit, Live},
    rail::TabAt,
};
use gtk::{accessible::Property, prelude::*};
use gtk4 as gtk;
use ostrobar_core::card::{Kind, Rect, ease};
use ostrobar_protocol::view::{Part, View};
use std::rc::Rc;

/// How long what's in a card takes to come, and to go. (The frame's time is the theme's.)
const FADE_IN: f32 = 200.0;
const FADE_OUT: f32 = 80.0;

pub struct Sheet {
    pub at: TabAt,
    pub part: Part,
    pub kind: Kind,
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
}

impl Sheet {
    /// Built, and in `parent`, but not shown yet.
    pub fn new(
        parent: &impl IsA<gtk::Widget>,
        at: TabAt,
        part: Part,
        kind: Kind,
        view: View,
        kit: Rc<Kit>,
    ) -> Self {
        let live = Live::new(&view.root, &kit);
        let body = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&live.widget)
            .build();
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
        }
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
        if self.live.set(&view.root) {
            self.body.set_child(Some(&self.live.widget));
        }
        self.view = view.clone();
    }

    /// The part that's to have the keyboard first.
    pub fn focus(&self) {
        let wanted = self.view.focus.as_ref().and_then(|id| self.live.find(id));
        if !wanted.is_some_and(gtk::prelude::WidgetExt::grab_focus) {
            self.body.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// Where it starts from.
    pub fn from(&mut self, now: Rect) {
        (self.now, self.to, self.start) = (now, now, now);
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
    pub fn step(&mut self, time: i64, takes: f32) -> bool {
        let ms = |since: &mut Option<i64>| (time - *since.get_or_insert(time)) as f32 / 1000.0;
        if self.moving {
            let t = ease(ms(&mut self.since), takes);
            self.now = self.start.toward(self.to, t);
            self.moving = t < 1.0;
        }
        let goal = if self.closing { 0.0 } else { 1.0 };
        if self.seen != goal {
            let fade = if self.closing { FADE_OUT } else { FADE_IN };
            let t = if takes == 0.0 { 1.0 } else { (ms(&mut self.fading_since) / fade).min(1.0) };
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
