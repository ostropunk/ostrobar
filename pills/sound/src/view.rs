//! What the pill shows: the tab, the card, and the volume on the screen when the bar can't be seen.

use crate::pipewire::{Graph, Node as Sound, What};
use ostrobar_pill::{
    Texts,
    parts::{button, column, column_aligned, glyph, line, scroll, small_text, text},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::FromPill,
    node::{Kind, Node},
    view::{Style, View},
};

/// The id of the microphone's level in the card.
pub const LEVEL: &str = "level";
/// If more apps than this play sound, their list scrolls.
const APPS: usize = 5;
/// The height of that list, in rows of text.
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

fn percent(words: &Texts, volume: f64) -> String {
    words.t("percent", &[("n", (volume * 100.0).round().into())])
}

/// Builds the tab. `level` is whether the percentage is shown beside the icon.
pub fn tab(graph: &Graph, words: &Texts, level: bool) -> View {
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
        root = Kind::Frame { color: Some(Color::theme("muted")), padding: 0.0, child: Box::new(root) }.into();
    }
    let mut name = words.t("sound", &[]);
    for (said, key) in [(muted, "muted"), (recorded, "microphone_in_use")] {
        if said {
            name = format!("{name}, {}", words.t(key, &[]));
        }
    }
    View { root: root.wheel("step"), name, width: CardWidth::S, style: Style::Card, focus: None }
}

/// Builds the card. `heard` is how loud the microphone is.
pub fn card(graph: &Graph, words: &Texts, heard: f64) -> View {
    let mut all = Vec::new();
    if let Some(out) = graph.output() {
        all.push(volume(words, out, volume_icon(out), &out.label));
    }
    all.extend(devices(graph, words, What::Output, graph.output()));

    all.push(Kind::Separator.into());
    all.push(Kind::Heading { text: words.t("input", &[]) }.into());
    let mut recorders: Vec<_> = graph.all(What::Recorder).map(|one| one.label.as_str()).collect();
    recorders.dedup();
    if !recorders.is_empty() {
        let said = words.t("microphone_in_use_2", &[("recorder_names", recorders.join(", ").into())]);
        all.push(line(1.5, vec![glyph("mic", TextSize::Small, "error"), small_text(said, "error").grow()]));
    }
    if let Some(input) = graph.input() {
        all.push(volume(words, input, if input.muted { "micOff" } else { "mic" }, &input.label));
        all.push(level(heard));
    }
    all.extend(devices(graph, words, What::Input, graph.input()));

    all.push(Kind::Separator.into());
    all.push(Kind::Heading { text: words.t("apps", &[]) }.into());
    let apps: Vec<_> = graph.all(What::Player).collect();
    let apps: Vec<_> = apps.iter().zip(names(&apps)).map(|(app, name)| player(words, app, &name)).collect();
    if apps.is_empty() {
        all.push(small_text(words.t("no_apps_are_playing_sound", &[]), "textFaint"));
    } else if apps.len() > APPS {
        let child = column(1.5, apps);
        all.push(scroll(ROWS, child).id("apps"));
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

/// Builds the microphone's level. Screen readers skip it.
pub fn level(heard: f64) -> Node {
    let color = Some(Color::theme("highlight"));
    Node::from(Kind::Meter { label: String::new(), value: heard, text: None, color }).id(LEVEL).spoken("")
}

/// Builds a mute button and a volume slider. The slider goes from 0 to 100 %, but the wheel and the arrow
/// keys can go above that. `name` is what a screen reader calls the sound.
fn volume(words: &Texts, sound: &Sound, icon: &str, name: &str) -> Node {
    let (id, volume) = (sound.id, sound.volume());
    let press = format!("{}: {name}", words.t(if sound.muted { "unmute" } else { "mute" }, &[]));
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
    let slider =
        Node::from(slider).id(format!("volume:{id}")).spoken(name).wheel(format!("step:{id}")).grow();
    line(1.5, vec![button("", icon, &format!("mute:{id}")).spoken(press).id(format!("mute:{id}")), slider])
}

/// Returns the names of the apps for a screen reader. An app can play several sounds, and those are told apart
/// by what they play, or else by a number.
fn names(apps: &[&Sound]) -> Vec<String> {
    let name = |app: &&Sound| {
        let has_more = apps.iter().filter(|one| one.label == app.label).count() > 1;
        if has_more && !app.media.is_empty() {
            format!("{}, {}", app.label, app.media)
        } else {
            app.label.clone()
        }
    };
    let names: Vec<_> = apps.iter().map(name).collect();
    let same = |among: &[String], name: &String| among.iter().filter(|one| *one == name).count();
    let numbered = |(i, name): (usize, &String)| match same(&names, name) {
        1 => name.clone(),
        _ => format!("{name} {}", same(&names[..=i], name)),
    };
    names.iter().enumerate().map(numbered).collect()
}

/// Builds the volume of an app, and what the app is playing.
fn player(words: &Texts, app: &Sound, name: &str) -> Node {
    let mut both = vec![volume(words, app, volume_icon(app), name)];
    if !app.media.is_empty() {
        both.push(text(app.media.clone(), TextSize::Tiny, "textFaint"));
    }
    column_aligned(0.0, Align::Fill, both)
}

/// Builds the list of devices to choose from. It is empty if there is only one device.
fn devices(graph: &Graph, words: &Texts, what: What, current: Option<&Sound>) -> Vec<Node> {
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

/// Shows a volume on the screen, for when the bar can't be seen.
pub fn indicator(words: &Texts, sound: &Sound) -> FromPill {
    let icon = match sound.what {
        What::Input if sound.muted => "micOff",
        What::Input => "mic",
        _ => volume_icon(sound),
    };
    let text = if sound.muted { words.t("muted", &[]) } else { percent(words, sound.volume()) };
    FromPill::Indicate { icon: icon.into(), level: sound.volume(), text, off: sound.muted }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sounds_of_one_app_have_different_names() {
        let app = |label: &str, media: &str| Sound::app(label, media);
        let all = [app("Browser", "A film"), app("Browser", "A tune"), app("Player", "A tune")];
        assert_eq!(names(&all.each_ref()), ["Browser, A film", "Browser, A tune", "Player"]);
        let all = [app("Browser", "Playback"), app("Browser", "Playback"), app("Game", ""), app("Game", "")];
        assert_eq!(
            names(&all.each_ref()),
            ["Browser, Playback 1", "Browser, Playback 2", "Game 1", "Game 2"]
        );
    }
}
