//! The lock key: Num Lock or Caps Lock, as what it types on a keycap ("1", "a" / "A"); bright with a tiny lock while
//! on, faint while off. The lights are read from the keyboard's LEDs once a second while it's seen.
//!
//! A click switches it where the bar may press the key on the keyboards (the installer's opt-in: write access to
//! their event devices), and Caps Lock only while the layout doesn't make that key another. The press goes into
//! each keyboard's own device, so the compositor sees it come from that keyboard: it keeps a state for each.

mod keys;

use ostrobar_pill::{Bar, Next, Settings, compositor, now, parts::line, words};
use ostrobar_protocol::{
    drawing::{Anchor, Fill, Paint, Shape},
    look::{Color, TextSize},
    message::{FromPill, Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use std::{collections::BTreeMap, io};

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
    surroundings: Surroundings,
    /// Each entry in config.json → its key.
    keys: BTreeMap<String, Key>,
    seen: bool,
    lights: keys::Lights,
    /// What's on: [num, caps].
    on: [bool; 2],
    /// Whether the bar may switch it: [num, caps].
    can: [bool; 2],
    reads: u32,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let compositor = compositor::current();
    let mut pill = LockKey {
        surroundings: Surroundings::default(),
        keys: BTreeMap::new(),
        seen: true,
        lights: keys::Lights::find(),
        on: [false; 2],
        can: [false; 2],
        reads: 0,
    };
    pill.can = keys::can_switch(compositor.as_deref());
    let mut next = None;
    loop {
        match bar.next_by(next)? {
            Next::End => return Ok(()),
            Next::Time => {
                pill.look(compositor.as_deref());
                pill.show(&bar)?;
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.surroundings = surroundings;
                    pill.set(&instances);
                    pill.on = pill.lights.read().unwrap_or(pill.on);
                    pill.show(&bar)?;
                }
                ToPill::Settings { instances } => {
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.surroundings = surroundings;
                    pill.show(&bar)?;
                }
                ToPill::Seen { seen } => pill.seen = seen,
                ToPill::Click { place, .. } => {
                    let Some(&key) = pill.keys.get(&place.instance) else { continue };
                    if pill.can[key as usize] {
                        if let Err(e) = keys::switch(compositor.as_deref(), key == Key::Caps) {
                            eprintln!("the key can't be pressed: {e}");
                        }
                        pill.on = pill.lights.read().unwrap_or(pill.on);
                        pill.show(&bar)?;
                    }
                }
                _ => {}
            },
        }
        next = pill.seen.then(|| now() + EVERY);
    }
}

impl LockKey {
    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let key = |settings: &Settings| match settings.get("key").and_then(|key| key.as_str()) {
            Some("caps") => Key::Caps,
            _ => Key::Num,
        };
        self.keys = instances.iter().map(|(name, settings)| (name.clone(), key(settings))).collect();
    }

    /// The lights; a keyboard that's gone or come, and with it whether the bar may switch them.
    fn look(&mut self, compositor: Option<&dyn compositor::Compositor>) {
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

    fn show(&self, bar: &Bar) -> io::Result<()> {
        let language = words(&self.surroundings);
        for (instance, &key) in &self.keys {
            let name = language.t(if key == Key::Caps { "name.caps" } else { "name.num" }, &[]);
            let on = self.on[key as usize];
            let state = if on { "spoken.on" } else { "spoken.off" };
            let spoken = language.t(state, &[("name", name.as_str().into())]);
            let view = View {
                // (its name says it all: "Caps Lock, on")
                root: line(0.0, vec![keycap(key, on)]).spoken(""),
                name: spoken,
                width: Default::default(),
                style: Default::default(),
                focus: None,
            };
            let place = Place::of(instance.clone());
            bar.send(&FromPill::Show { place, part: Part::Tab, view })?;
        }
        Ok(())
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
