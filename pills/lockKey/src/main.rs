//! The lock key: Num Lock or Caps Lock, as what it types on a keycap ("1", "a" / "A"); bright with a tiny lock while
//! on, faint while off. The lights are read from the keyboard's LEDs once a second while it's seen.
//!
//! A click switches it where the bar may press the key on the keyboards (the installer's opt-in: write access to
//! their event devices), and Caps Lock only while the layout doesn't make that key another. The press goes into
//! each keyboard's own device, so the compositor sees it come from that keyboard: it keeps a state for each.

mod keys;

use ostrobar_pill::{
    Bar, Program, Sent, Settings, Start, Words,
    compositor::{self, Compositor},
    now,
    parts::{line, view},
    run, text_of, words,
};
use ostrobar_protocol::{
    drawing::{Anchor, Fill, Paint, Shape},
    look::{CardWidth, Color, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// How often the lights are read while it's seen, in ms.
const EVERY: i64 = 1000;
/// Without lights (no keyboard yet), how many reads before they're looked for again.
const LOOK_AGAIN: u32 = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Num,
    Caps,
}

struct LockKey {
    words: Words,
    /// Each entry in config.json → its key.
    keys: BTreeMap<String, Key>,
    compositor: Option<Box<dyn Compositor>>,
    seen: bool,
    /// When the lights are read again, while it's seen.
    next: i64,
    lights: keys::Lights,
    /// What's on: [num, caps].
    on: [bool; 2],
    /// Whether the bar may switch it: [num, caps].
    can: [bool; 2],
    reads: u32,
    sent: Sent,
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
            words: words(&surroundings),
            keys: keys_of(&instances),
            seen: true,
            next: now() + EVERY,
            on: lights.read().unwrap_or_default(),
            lights,
            can: keys::can_switch(compositor.as_deref()),
            compositor,
            reads: 0,
            sent: Sent::default(),
        })
    }

    fn hear(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.keys = keys_of(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => self.words = words(&surroundings),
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

    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        if self.wakes().is_some_and(|next| next <= now()) {
            self.next = now() + EVERY;
            self.look();
        }
        for (instance, &key) in &self.keys {
            let name = self.words.t(if key == Key::Caps { "name.caps" } else { "name.num" }, &[]);
            let on = self.on[key as usize];
            let state = if on { "spoken.on" } else { "spoken.off" };
            let spoken = self.words.t(state, &[("name", name.as_str().into())]);
            // (its name says it all: "Caps Lock, on")
            let root = line(0.0, vec![keycap(key, on)]).spoken("");
            let tab = view(root, spoken, CardWidth::S);
            self.sent.show(bar, &Place::of(instance.clone()), [(Part::Tab, tab)])?;
        }
        Ok(())
    }

    fn wakes(&self) -> Option<i64> {
        self.seen.then_some(self.next)
    }
}

fn keys_of(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Key> {
    let key = |settings| if text_of(settings, "key") == "caps" { Key::Caps } else { Key::Num };
    instances.iter().map(|(name, settings)| (name.clone(), key(settings))).collect()
}

impl LockKey {
    /// The lights; a keyboard that's gone or come, and with it whether the bar may switch them.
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
        // (the layout's options change with the compositor's config)
        if self.reads.is_multiple_of(LOOK_AGAIN) {
            self.can = keys::can_switch(compositor);
        }
    }
}

/// A square around what the key types; while on, a tiny lock on its corner.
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
        // (a padlock: its shackle, then its body)
        let lock = Paint { opacity: Some(0.8), ..Paint::default() };
        let ink = Some(Color::theme("buttonText"));
        let shackle = Paint { stroke: ink.clone(), stroke_width: Some(1.0), ..lock.clone() };
        shapes.push(Shape::Path { d: "M15.5 4V2.5a1.5 1.5 0 0 1 3 0V4".into(), paint: shackle });
        let body = Paint { fill: ink.map(Fill::Color), ..lock };
        shapes.push(Shape::Rect { x: 14.5, y: 4.0, width: 5.0, height: 4.0, radius: 0.5, paint: body });
    }
    Node::from(Kind::Drawing { width: 20.0, height: 16.0, shapes, areas: Vec::new() })
}
