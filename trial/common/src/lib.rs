//! What the trials shared: the recordings played, the theme's colours and sizes, and the commands
//! a test gives. Everforest dark, at 100 %.

use ostrobar_protocol::{
    check,
    line::{self, Line},
    look::{CardWidth, Color, TextSize},
    message::FromPill,
    node::Node,
    view::{Part, View},
};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::Path,
};

pub const PILL: f32 = 24.0;
pub const BAR: f32 = 32.0;
pub const MARGIN: f32 = 8.0;
/// The box from the screen's right edge: room for a panel's corner and the bridge's flare past it.
pub const BOX_RIGHT: f32 = 40.0;
pub const RADIUS: f32 = 5.0;
pub const CARD_RADIUS: f32 = 12.0;
pub const GAP: f32 = 14.0;
pub const FLARE_TOP: f32 = 5.0;
pub const FLARE_BOTTOM: f32 = 9.0;
pub const PAD: f32 = 16.0;
pub const UNIT: f32 = 4.0;
pub const ANIM_MS: f32 = 280.0;
pub const PEEK_MS: u64 = 180;
pub const LEAVE_MS: u64 = 300;
pub const ROW: f32 = 24.0;
/// The layer window: as wide as the screen, high enough for the highest card.
pub const WINDOW: f32 = 700.0;

pub fn width(w: CardWidth) -> f32 {
    match w {
        CardWidth::XS => 300.0,
        CardWidth::S => 400.0,
        CardWidth::M => 600.0,
        CardWidth::L => 800.0,
        CardWidth::XL => 1000.0,
    }
}

pub fn text_px(size: TextSize) -> f32 {
    match size {
        TextSize::Tiny => 10.0,
        TextSize::Small => 11.0,
        TextSize::Body => 13.0,
        TextSize::Medium => 15.0,
        TextSize::Title => 18.0,
        TextSize::Display => 34.0,
    }
}

/// "#rrggbb", or None for clear.
pub fn hex(color: &Color) -> Option<&str> {
    let name = match color {
        Color::Data { data } => return Some(data),
        Color::Theme(name) => name.as_str(),
    };
    Some(match name {
        "bg" => "#2D353B",
        "bgRaised" => "#343F44",
        "bgHigh" => "#3D484D",
        "border" => "#475258",
        "bgSelect" => "#4F585E",
        "textSoft" => "#9DA9A0",
        "textDim" => "#859289",
        "textFaint" => "#7A8478",
        "textOnAccent" => "#2D353B",
        "accent" | "success" | "green" => "#A7C080",
        "highlight" | "warning" | "yellow" => "#DBBC7F",
        "red" | "error" => "#E67E80",
        "orange" => "#E69875",
        "aqua" => "#83C092",
        "blue" => "#7FBBB3",
        "purple" => "#D699B6",
        "clear" => return None,
        _ => "#D3C6AA",
    })
}

pub fn rgb(color: &Color) -> Option<[u8; 3]> {
    let hex = hex(color)?;
    let part = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    Some([part(1), part(3), part(5)])
}

pub fn icon(name: &str) -> &str {
    match name {
        "bell" => "\u{f009a}",
        "refresh" => "\u{f0450}",
        "settings" => "\u{f0493}",
        "weatherPartlyCloudy" => "\u{f0595}",
        other => other,
    }
}

pub struct Pill {
    pub name: String,
    pub views: HashMap<Part, View>,
    /// What comes after the views, kept for the "update" command.
    pub updates: Vec<(Part, Vec<Node>)>,
}

/// The three recordings in `dir` (`$TRIAL`, else recordings/trial).
pub fn pills() -> Vec<Pill> {
    let dir = std::env::var("TRIAL").unwrap_or_else(|_| "recordings/trial".into());
    ["list", "drawing", "fields"].map(|name| play(Path::new(&dir), name)).into()
}

fn play(dir: &Path, name: &str) -> Pill {
    let mut from = BufReader::new(File::open(dir.join(format!("{name}.jsonl"))).expect("the recording"));
    let mut pill = Pill { name: name.into(), views: HashMap::new(), updates: vec![] };
    while let Line::Text(line) = line::read(&mut from, check::LINE).expect("read") {
        match serde_json::from_str(&line).expect("a message") {
            FromPill::Show { part, view, .. } => _ = pill.views.insert(part, view),
            FromPill::Update { part, nodes, .. } => pill.updates.push((part, nodes)),
            _ => {}
        }
    }
    pill
}

/// On a desktop in use ($TRIAL_GUEST): never the keyboard, and no room of its own.
pub fn guest() -> bool {
    std::env::var_os("TRIAL_GUEST").is_some()
}

/// Whether it's to be on this screen: $TRIAL_ONLY names one, else every.
pub fn on_screen(name: &str) -> bool {
    std::env::var("TRIAL_ONLY").map_or(true, |only| only == name)
}

#[derive(Debug, Clone)]
pub enum Command {
    Open(usize, Part),
    Close,
    Update,
    Quit,
}

/// Lines on `$XDG_RUNTIME_DIR/ostrobar-trial.sock`: "open 0 full", "close", "update", "quit".
pub fn listen(send: impl Fn(Command) + Send + 'static) {
    let path = format!("{}/ostrobar-trial.sock", std::env::var("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR"));
    _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(path).expect("the socket");
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut line = String::new();
            _ = BufReader::new(&stream).read_line(&mut line);
            let words: Vec<_> = line.split_whitespace().collect();
            let command = match words[..] {
                ["open", pill, part] => {
                    let part = if part == "peek" { Part::Peek } else { Part::Full };
                    pill.parse().ok().filter(|i| *i < 3).map(|i| Command::Open(i, part))
                }
                ["close"] => Some(Command::Close),
                ["update"] => Some(Command::Update),
                ["quit"] => Some(Command::Quit),
                _ => None,
            };
            _ = stream.write_all(if command.is_some() { b"ok\n" } else { b"?\n" });
            command.into_iter().for_each(&send);
        }
    });
}

/// How far an animation is, eased out (cubic) as the QML bar's.
pub fn ease(ms: f32) -> f32 {
    1.0 - (1.0 - (ms / ANIM_MS).clamp(0.0, 1.0)).powi(3)
}

/// The times between frames while something moves, told when it stops.
#[derive(Default)]
pub struct Frames(Vec<f32>);

impl Frames {
    pub fn add(&mut self, ms: f32) {
        self.0.push(ms);
    }
    pub fn tell(&mut self, what: &str) {
        let mut all = std::mem::take(&mut self.0);
        if all.is_empty() {
            return;
        }
        all.sort_by(f32::total_cmp);
        let sum: f32 = all.iter().sum();
        eprintln!(
            "frames {what}: {} in {sum:.0} ms, middle {:.1}, longest {:.1}",
            all.len(),
            all[all.len() / 2],
            all[all.len() - 1]
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn to(self, other: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self::new(mix(self.x, other.x), mix(self.y, other.y), mix(self.w, other.w), mix(self.h, other.h))
    }
    /// Upside down in something `height` high: a bar along the bottom.
    pub fn flip(self, height: f32) -> Self {
        Self { y: height - self.y - self.h, ..self }
    }
}

/// Points of the bridge between a box and its panel (elements/Bridge.qml), as an SVG path: the filled
/// shape, and the card's border carried on up its two flares. On a top bar.
pub fn bridge(neck_x: f32, neck_w: f32, top: f32, gap: f32) -> (String, String) {
    let (ft, fb) = (FLARE_TOP, FLARE_BOTTOM);
    let (l, r, t, b) = (neck_x, neck_x + neck_w, top, top + gap);
    let k = 0.5523;
    let (lt, rt, tb, bb) = (l - ft, r + ft, t + ft, b - fb);
    let fill = format!(
        "M{lt} {} L{lt} {t} C{} {t} {l} {} {l} {tb} L{l} {bb} A{fb} {fb} 0 0 1 {} {b} L{} {} L{} {} L{} {b} \
         A{fb} {fb} 0 0 1 {r} {bb} L{r} {tb} C{r} {} {} {t} {rt} {t} L{rt} {} Z",
        t - 1.0,
        lt + k * ft,
        tb - k * ft,
        l - fb,
        l - fb,
        b + 2.0,
        r + fb,
        b + 2.0,
        r + fb,
        tb - k * ft,
        rt - k * ft,
        t - 1.0,
    );
    let (b, l, r) = (b + 0.5, l - 0.5, r + 0.5);
    let fb = fb + 0.5;
    let line = format!(
        "M{} {b} A{fb} {fb} 0 0 0 {l} {} M{} {b} A{fb} {fb} 0 0 1 {r} {}",
        l - fb,
        b - fb,
        r + fb,
        b - fb
    );
    (fill, line)
}
