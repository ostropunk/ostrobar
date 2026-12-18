//! What's shown: the tab, the card, and what's said of a level where the bar can't be seen.

use crate::pipewire::{Graph, Node as Sound, What};
use ostrobar_pill::{
    Words,
    parts::{aligned, button, column, glyph, line, small, text},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::FromPill,
    node::{Kind, Node},
    view::{Style, View},
};

/// The microphone's level, in the card.
pub const LEVEL: &str = "level";
/// How many apps show before they scroll, and how many rows of text are seen then.
const APPS: usize = 5;
const ROWS: u16 = 14;

fn volume_icon(sound: &Sound) -> &'static str {
    match sound.volume() {
        _ if sound.muted => "volumeMute",
        volume if volume <= 0.001 => "volumeMute",
        volume if volume < 0.34 => "volumeLow",
        volume if volume < 0.67 => "volumeMid",
        _ => "volumeHigh",
    }
}

fn device_icon(sound: &Sound) -> &'static str {
    if sound.what == What::Input {
        return "mic";
    }
    let name = format!("{} {}", sound.description, sound.name).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["bluez", "headset", "evolve", "buds", "airpods"]) {
        "headset"
    } else if has(&["hdmi", "displayport"]) {
        "monitor"
    } else {
        "speaker"
    }
}

fn percent(words: &Words, volume: f64) -> String {
    words.t("percent", &[("n", (volume * 100.0).round().into())])
}

/// `level`: the % beside the icon.
pub fn tab(graph: &Graph, words: &Words, level: bool) -> View {
    let output = graph.output();
    let muted = output.is_some_and(|out| out.muted);
    let recorded = graph.all(What::Recorder).next().is_some();
    let icon = output.map_or("volumeMute", |out| match device_icon(out) {
        "headset" if !muted => "headset",
        _ => volume_icon(out),
    });
    let mut parts = vec![glyph(icon, TextSize::Body, "text")];
    if recorded {
        parts.push(glyph("mic", TextSize::Body, "error"));
    }
    if level {
        let volume = output.filter(|_| !muted).map_or(0.0, Sound::volume);
        parts.push(text(percent(words, volume), TextSize::Body, "text"));
    }
    let mut root = line(1.5, parts);
    if muted {
        root = Kind::Frame { color: Some(Color::theme("muted")), padding: 1.0, child: Box::new(root) }.into();
    }
    let mut name = words.t("sound", &[]);
    for (said, key) in [(muted, "muted"), (recorded, "microphone_in_use")] {
        if said {
            name = format!("{name}, {}", words.t(key, &[]));
        }
    }
    View { root: root.wheel("step"), name, width: CardWidth::S, style: Style::Card, focus: None }
}

/// `heard`: how loud the microphone is.
pub fn card(graph: &Graph, words: &Words, heard: f64) -> View {
    let mut all = Vec::new();
    if let Some(out) = graph.output() {
        all.push(volume(words, out, volume_icon(out)));
    }
    all.extend(devices(graph, words, What::Output, graph.output()));

    all.push(Kind::Separator.into());
    all.push(Kind::Heading { text: words.t("input", &[]) }.into());
    let mut recorders: Vec<_> = graph.all(What::Recorder).map(|one| one.label.as_str()).collect();
    recorders.dedup();
    if !recorders.is_empty() {
        let said = words.t("microphone_in_use_2", &[("recorder_names", recorders.join(", ").into())]);
        all.push(line(1.5, vec![glyph("mic", TextSize::Small, "error"), small(said, "error").grow()]));
    }
    if let Some(input) = graph.input() {
        all.push(volume(words, input, if input.muted { "micOff" } else { "mic" }));
        all.push(level(heard));
    }
    all.extend(devices(graph, words, What::Input, graph.input()));

    all.push(Kind::Separator.into());
    all.push(Kind::Heading { text: words.t("apps", &[]) }.into());
    let apps: Vec<_> = graph.all(What::Player).map(|app| player(words, app)).collect();
    if apps.is_empty() {
        all.push(small(words.t("no_apps_are_playing_sound", &[]), "textFaint"));
    } else if apps.len() > APPS {
        let child = Box::new(column(1.5, apps));
        all.push(Node::from(Kind::Scroll { rows: ROWS, child }).id("apps"));
    } else {
        all.extend(apps);
    }
    View {
        root: column(1.5, all),
        name: words.t("output", &[]),
        width: CardWidth::S,
        style: Style::Card,
        focus: None,
    }
}

/// The microphone's level: only for show.
pub fn level(heard: f64) -> Node {
    let color = Some(Color::theme("highlight"));
    Node::from(Kind::Meter { label: String::new(), value: heard, text: None, color }).id(LEVEL).spoken("")
}

/// Mute, and how loud: 0 to 100 % on the slider, and over that with the wheel and the arrow keys.
fn volume(words: &Words, sound: &Sound, icon: &str) -> Node {
    let (id, volume) = (sound.id, sound.volume());
    let muted = words.t("mute", &[]) + ": " + &sound.label;
    let muted = words.t(if sound.muted { "spoken.on" } else { "spoken.off" }, &[("name", muted.into())]);
    let slider = Kind::Slider {
        label: sound.label.clone(),
        value: (volume * 100.0).round(),
        min: 0.0,
        max: 100.0,
        step: 1.0,
        text: Some(if sound.muted { words.t("off", &[]) } else { percent(words, volume) }),
        color: Some(Color::theme(match () {
            () if sound.muted => "textFaint",
            () if volume > 1.0 => "orange",
            () => "accent",
        })),
        live: true,
        action: format!("volume:{id}"),
    };
    let slider = Node::from(slider).id(format!("volume:{id}")).wheel(format!("step:{id}")).grow();
    line(1.5, vec![button("", icon, &format!("mute:{id}")).spoken(muted).id(format!("mute:{id}")), slider])
}

/// An app, and what it plays.
fn player(words: &Words, app: &Sound) -> Node {
    let mut both = vec![volume(words, app, volume_icon(app))];
    if !app.media.is_empty() {
        both.push(text(app.media.clone(), TextSize::Tiny, "textFaint"));
    }
    aligned(0.0, Align::Fill, both)
}

/// To choose from, when there are several.
fn devices(graph: &Graph, words: &Words, what: What, current: Option<&Sound>) -> Vec<Node> {
    let all: Vec<_> = graph.all(what).collect();
    if all.len() < 2 {
        return Vec::new();
    }
    let row = |one: &&Sound| {
        let on = current.is_some_and(|current| current.id == one.id);
        let row = Kind::Row {
            label: one.label.clone(),
            value: String::new(),
            icon: if on { "current" } else { device_icon(one) }.into(),
            app: String::new(),
            color: Some(Color::theme(if on { "accent" } else { "textSoft" })),
            action: Some(format!("choose:{}", one.id)),
        };
        let said = words.t("spoken.on", &[("name", one.label.as_str().into())]);
        let row = Node::from(row).id(format!("choose:{}", one.id));
        if on { row.spoken(said) } else { row }
    };
    vec![column(0.0, all.iter().map(row).collect())]
}

/// For where the bar can't be seen.
pub fn indicator(words: &Words, sound: &Sound) -> FromPill {
    let icon = match sound.what {
        What::Input if sound.muted => "micOff",
        What::Input => "mic",
        _ => volume_icon(sound),
    };
    let text = if sound.muted { words.t("muted", &[]) } else { percent(words, sound.volume()) };
    FromPill::Indicate { icon: icon.into(), level: sound.volume(), text, off: sound.muted }
}
