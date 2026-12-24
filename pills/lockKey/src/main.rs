//! Shows Num Lock or Caps Lock as a keycap with what the key types: "1", or "a" and "A". It is bright with a
//! tiny lock while the lock is on, and faint while it is off. The state is read from the keyboard's lights
//! once a second while the pill can be seen.
//!
//! A click switches the lock, if the pill is allowed to press keys. That needs write access to the keyboards'
//! event devices, which the user can choose in the installer. Caps Lock can only be switched if the keyboard
//! layout doesn't give that key another meaning. The key press is written to each keyboard's own device,
//! because the compositor keeps a separate state for each keyboard.

mod keys;

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    compositor::{self, Compositor},
    load_texts, now,
    parts::{line, view},
    run, text_setting,
};
use ostrobar_protocol::{
    drawing::{Anchor, Fill, Paint, Shape},
    look::{CardWidth, Color, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// How often the lights are read while the pill can be seen, in milliseconds.
const EVERY: i64 = 1000;
/// If there are no lights, because no keyboard is connected, they are looked for again after this many reads.
const LOOK_AGAIN: u32 = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Num,
    Caps,
}

struct LockKey {
    words: Texts,
    /// The key that each entry in config.json shows.
    keys: BTreeMap<String, Key>,
    compositor: Option<Box<dyn Compositor>>,
    seen: bool,
    /// When the lights are read next, if the pill can be seen.
    next: i64,
    lights: keys::Lights,
    /// Which locks are on: [num, caps].
    on: [bool; 2],
    /// Which locks the pill may switch: [num, caps].
    can: [bool; 2],
    reads: u32,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<LockKey>()
}

impl Program for LockKey {
    fn start(bar: &Bar, Start { instances, surroundings, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        let compositor = compositor::current();
        let lights = keys::Lights::find();
        Ok(Self {
            words: load_texts(&surroundings),
            keys: keys_of(&instances),
            seen: true,
            next: now() + EVERY,
            on: lights.read().unwrap_or_default(),
            lights,
            can: keys::can_switch(compositor.as_deref()),
            compositor,
            reads: 0,
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.keys = keys_of(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            ToPill::Seen { seen } => self.seen = seen,
            ToPill::Click { place, .. } => {
                if let Some(&key) = self.keys.get(&place.instance).filter(|key| self.can[**key as usize]) {
                    if let Err(e) = keys::switch(self.compositor.as_deref(), key == Key::Caps) {
                        eprintln!("the key can't be pressed: {e}");
                    }
                    self.on = self.lights.read().unwrap_or(self.on);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if self.next_wake().is_some_and(|next| next <= now()) {
            self.next = now() + EVERY;
            self.look();
        }
        for (instance, &key) in &self.keys {
            let name = self.words.t(if key == Key::Caps { "name.caps" } else { "name.num" }, &[]);
            let on = self.on[key as usize];
            let state = if on { "spoken.on" } else { "spoken.off" };
            let spoken = self.words.t(state, &[("name", name.as_str().into())]);
            // The tab's name already says everything, as in "Caps Lock, on".
            let root = line(0.0, vec![keycap(key, on)]).spoken("");
            let tab = view(root, spoken, CardWidth::S);
            self.sent.show(bar, &Place::of(instance.clone()), [(Part::Tab, tab)])?;
        }
        Ok(())
    }

    fn next_wake(&self) -> Option<i64> {
        self.seen.then_some(self.next)
    }
}

fn keys_of(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Key> {
    let key = |settings| if text_setting(settings, "key") == "caps" { Key::Caps } else { Key::Num };
    instances.iter().map(|(name, settings)| (name.clone(), key(settings))).collect()
}

impl LockKey {
    /// Reads the lights. If a keyboard was connected or unplugged, it also finds the lights again and checks
    /// what the pill may switch.
    fn look(&mut self) {
        let compositor = self.compositor.as_deref();
        self.reads += 1;
        match self.lights.read() {
            Some(on) => self.on = on,
            None if self.lights.none() && !self.reads.is_multiple_of(LOOK_AGAIN) => {}
            None => {
                self.lights = keys::Lights::find();
                self.can = keys::can_switch(compositor);
                self.on = self.lights.read().unwrap_or_default();
            }
        }
        // The keyboard options change if the compositor's config is changed.
        if self.reads.is_multiple_of(LOOK_AGAIN) {
            self.can = keys::can_switch(compositor);
        }
    }
}

/// Draws a square around what the key types. While the lock is on, it has a tiny lock in the corner.
fn keycap(key: Key, on: bool) -> Node {
    let color = Color::theme(if on { "buttonText" } else { "textFaint" });
    let left = if on { 0.5 } else { 2.5 };
    let paint = Paint { stroke: Some(color.clone()), stroke_width: Some(1.0), ..Paint::default() };
    let types = match (key, on) {
        (Key::Num, _) => "1",
        (Key::Caps, false) => "a",
        (Key::Caps, true) => "A",
    };
    let mut shapes = vec![
        Shape::Rect { x: left, y: 0.5, width: 15.0, height: 15.0, radius: 3.0, paint },
        Shape::Text {
            x: left + 7.5,
            y: 11.5,
            text: types.into(),
            size: TextSize::Small,
            color: Some(color),
            anchor: Anchor::Middle,
        },
    ];
    if on {
        // A padlock: first the shackle, then the body.
        let lock = Paint { opacity: Some(0.8), ..Paint::default() };
        let ink = Some(Color::theme("buttonText"));
        let shackle = Paint { stroke: ink.clone(), stroke_width: Some(1.0), ..lock.clone() };
        shapes.push(Shape::Path { d: "M15.5 4V2.5a1.5 1.5 0 0 1 3 0V4".into(), paint: shackle });
        let body = Paint { fill: ink.map(Fill::Color), ..lock };
        shapes.push(Shape::Rect { x: 14.5, y: 4.0, width: 5.0, height: 4.0, radius: 0.5, paint: body });
    }
    Node::from(Kind::Drawing { width: 20.0, height: 16.0, shapes, areas: Vec::new() })
}
