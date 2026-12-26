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
    elements::{line, view},
    load_texts, now, run, text_setting,
};
use ostrobar_protocol::{
    drawing::{Anchor, Fill, Paint, Shape},
    look::{CardWidth, Color, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};

/// How often the lights are read while the pill can be seen, in milliseconds.
const READ_INTERVAL_MS: i64 = 1000;
/// If a light is missing, because no keyboard that is connected has it, it is looked for again after this many reads.
const READS_BETWEEN_CHECKS: u32 = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Num,
    Caps,
}

struct LockKey {
    texts: Texts,
    /// The key that each entry in config.json shows.
    keys: BTreeMap<String, Key>,
    compositor: Option<Box<dyn Compositor>>,
    is_visible: bool,
    /// When the lights are read next, if the pill can be seen.
    next_read_at: i64,
    lights: keys::LockLights,
    /// Where the lights are looked for.
    leds_folder: PathBuf,
    /// Which locks are on: [num, caps].
    locks_on: [bool; 2],
    /// Which locks the pill may switch: [num, caps].
    can_switch: [bool; 2],
    read_count: u32,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<LockKey>()
}

impl Program for LockKey {
    fn start(bar: &Bar, Start { instances, surroundings, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        let compositor = compositor::current();
        let leds_folder = PathBuf::from(keys::LEDS_FOLDER);
        let lights = keys::LockLights::find(&leds_folder);
        Ok(Self {
            texts: load_texts(&surroundings),
            keys: read_keys(&instances),
            is_visible: true,
            next_read_at: now() + READ_INTERVAL_MS,
            locks_on: lights.read().unwrap_or_default(),
            lights,
            leds_folder,
            can_switch: keys::can_switch(compositor.as_deref()),
            compositor,
            read_count: 0,
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.keys = read_keys(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Visible { visible, .. } => self.is_visible = visible,
            ToPill::Click { place, .. } => {
                if let Some(&key) =
                    self.keys.get(&place.instance).filter(|key| self.can_switch[**key as usize])
                {
                    if let Err(e) = keys::switch_lock(self.compositor.as_deref(), key == Key::Caps) {
                        eprintln!("the key can't be pressed: {e}");
                    }
                    self.locks_on = self.lights.read().unwrap_or(self.locks_on);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if self.next_wake().is_some_and(|next_read_at| next_read_at <= now()) {
            self.next_read_at = now() + READ_INTERVAL_MS;
            self.read_lights();
        }
        for (instance, &key) in &self.keys {
            let name = self.texts.t(if key == Key::Caps { "name.caps" } else { "name.num" }, &[]);
            let is_on = self.locks_on[key as usize];
            let state_key = if is_on { "spoken.on" } else { "spoken.off" };
            let spoken = self.texts.t(state_key, &[("name", name.as_str().into())]);
            // The tab's name already says everything, as in "Caps Lock, on".
            let root = line(0.0, vec![keycap(key, is_on)]).spoken("");
            let tab = view(root, spoken, CardWidth::S);
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), [(Part::Tab, tab)])?;
        }
        Ok(())
    }

    fn next_wake(&self) -> Option<i64> {
        self.is_visible.then_some(self.next_read_at)
    }
}

fn read_keys(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Key> {
    let read_key = |settings| if text_setting(settings, "key") == "caps" { Key::Caps } else { Key::Num };
    instances.iter().map(|(name, settings)| (name.clone(), read_key(settings))).collect()
}

impl LockKey {
    /// Reads the lights. Finds them again if a keyboard was unplugged, and now and then while a light is missing,
    /// because a keyboard that has it may have been connected.
    fn read_lights(&mut self) {
        self.read_count += 1;
        let is_check_due = self.read_count.is_multiple_of(READS_BETWEEN_CHECKS);
        let mut locks_on = self.lights.read();
        let is_unplugged = locks_on.is_none();
        if is_unplugged || is_check_due && self.lights.is_one_missing() {
            self.lights = keys::LockLights::find(&self.leds_folder);
            locks_on = self.lights.read();
        }
        self.locks_on = locks_on.unwrap_or_default();
        // The keyboard options change if the compositor's config is changed.
        if is_unplugged || is_check_due {
            self.can_switch = keys::can_switch(self.compositor.as_deref());
        }
    }
}

/// Draws a square around what the key types. While the lock is on, it has a tiny lock in the corner.
fn keycap(key: Key, is_on: bool) -> Node {
    let color = Color::theme(if is_on { "buttonText" } else { "textFaint" });
    let left = if is_on { 0.5 } else { 2.5 };
    let paint = Paint { stroke: Some(color.clone()), stroke_width: Some(1.0), ..Paint::default() };
    let typed_text = match (key, is_on) {
        (Key::Num, _) => "1",
        (Key::Caps, false) => "a",
        (Key::Caps, true) => "A",
    };
    let mut shapes = vec![
        Shape::Rect { x: left, y: 0.5, width: 15.0, height: 15.0, radius: 3.0, paint },
        Shape::Text {
            x: left + 7.5,
            y: 11.5,
            text: typed_text.into(),
            size: TextSize::Small,
            color: Some(color),
            anchor: Anchor::Middle,
        },
    ];
    if is_on {
        // A padlock: first the shackle, then the body.
        let padlock_paint = Paint { opacity: Some(0.8), ..Paint::default() };
        let padlock_color = Some(Color::theme("buttonText"));
        let shackle_paint =
            Paint { stroke: padlock_color.clone(), stroke_width: Some(1.0), ..padlock_paint.clone() };
        shapes.push(Shape::Path { d: "M15.5 4V2.5a1.5 1.5 0 0 1 3 0V4".into(), paint: shackle_paint });
        let body_paint = Paint { fill: padlock_color.map(Fill::Color), ..padlock_paint };
        shapes.push(Shape::Rect { x: 14.5, y: 4.0, width: 5.0, height: 4.0, radius: 0.5, paint: body_paint });
    }
    Node::from(Kind::Drawing { width: 20.0, height: 16.0, shapes, areas: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs};

    #[test]
    fn a_light_on_a_keyboard_that_is_connected_later_is_found() {
        let leds_folder = env::temp_dir().join(format!("ostrobar-lockKey-{}", std::process::id()));
        let turn_on = |light: &str| {
            let folder = leds_folder.join(light);
            fs::create_dir_all(&folder).expect("a folder");
            fs::write(folder.join("brightness"), "1").expect("a light");
        };
        turn_on("input1::capslock");
        let mut pill = LockKey {
            texts: Texts::default(),
            keys: BTreeMap::new(),
            compositor: None,
            is_visible: true,
            next_read_at: 0,
            lights: keys::LockLights::find(&leds_folder),
            leds_folder: leds_folder.clone(),
            locks_on: [false; 2],
            can_switch: [false; 2],
            read_count: 0,
            sent_views: SentViews::default(),
        };
        pill.read_lights();
        assert_eq!(pill.locks_on, [false, true]);
        turn_on("input2::numlock");
        (0..READS_BETWEEN_CHECKS).for_each(|_| pill.read_lights());
        assert_eq!(pill.locks_on, [true, true]);
        fs::remove_dir_all(leds_folder).expect("removed");
        pill.read_lights();
        assert_eq!(pill.locks_on, [false, false], "both keyboards are gone");
    }
}
