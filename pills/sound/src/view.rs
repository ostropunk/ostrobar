//! What the pill shows: the tab, the card, and the volume on the screen when the bar can't be seen.

use crate::pipewire::{Graph, NodeKind, Sound};
use ostrobar_pill::{
    Texts,
    elements::{button, column, column_aligned, glyph, line, scrollable, small_wrapped_text, text},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::FromPill,
    node::{Kind, Node},
    view::{Style, View},
};

/// The id of the microphone's level in the card.
pub const LEVEL_ID: &str = "level";
/// If more apps than this play sound, their list scrolls.
const MAX_UNSCROLLED_APPS: usize = 5;
/// The height of that list, in rows of text.
const APP_LIST_ROWS: u16 = 14;

fn volume_icon(sound: &Sound) -> &'static str {
    match sound.volume() {
        _ if sound.is_muted => "volumeMute",
        volume if volume <= 0.001 => "volumeMute",
        volume if volume < 0.34 => "volumeLow",
        volume if volume < 0.67 => "volumeMid",
        _ => "volumeHigh",
    }
}

fn device_icon(sound: &Sound) -> &'static str {
    if sound.kind == NodeKind::Input {
        return "mic";
    }
    let name = format!("{} {}", sound.description, sound.name).to_lowercase();
    let name_has_any = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if name_has_any(&["bluez", "headset", "evolve", "buds", "airpods"]) {
        "headset"
    } else if name_has_any(&["hdmi", "displayport"]) {
        "monitor"
    } else {
        "speaker"
    }
}

fn percent_text(texts: &Texts, volume: f64) -> String {
    texts.t("percent", &[("n", (volume * 100.0).round().into())])
}

/// Builds the tab. `shows_percent` is whether the percentage is shown beside the icon.
pub fn tab(graph: &Graph, texts: &Texts, shows_percent: bool) -> View {
    let output = graph.default_output();
    let is_muted = output.is_some_and(|output| output.is_muted);
    let is_recorded = graph.nodes_of_kind(NodeKind::Recorder).next().is_some();
    let icon = output.map_or("volumeMute", |output| match device_icon(output) {
        "headset" if !is_muted => "headset",
        _ => volume_icon(output),
    });
    let mut parts = vec![glyph(icon, TextSize::Body, "text")];
    if is_recorded {
        parts.push(glyph("mic", TextSize::Body, "error"));
    }
    if shows_percent {
        let volume = output.filter(|_| !is_muted).map_or(0.0, Sound::volume);
        parts.push(text(percent_text(texts, volume), TextSize::Body, "text"));
    }
    let mut root = line(1.5, parts);
    if is_muted {
        root = Kind::Frame { color: Some(Color::theme("muted")), padding: 0.0, child: Box::new(root) }.into();
    }
    let mut title = texts.t("sound", &[]);
    for (applies, key) in [(is_muted, "muted"), (is_recorded, "microphone_in_use")] {
        if applies {
            title = format!("{title}, {}", texts.t(key, &[]));
        }
    }
    View { root: root.wheel("step"), title, width: CardWidth::S, style: Style::Card, focus: None }
}

/// Builds the card. `microphone_level` is how loud the microphone is.
pub fn card(graph: &Graph, texts: &Texts, microphone_level: f64) -> View {
    let mut nodes = Vec::new();
    if let Some(output) = graph.default_output() {
        nodes.push(volume_line(texts, output, volume_icon(output), &output.label));
    }
    nodes.extend(device_list(graph, texts, NodeKind::Output, graph.default_output()));

    nodes.push(Kind::Separator.into());
    nodes.push(Kind::Heading { text: texts.t("input", &[]) }.into());
    let mut recorders: Vec<_> =
        graph.nodes_of_kind(NodeKind::Recorder).map(|recorder| recorder.label.as_str()).collect();
    recorders.dedup();
    if !recorders.is_empty() {
        let message = texts.t("microphone_used_by", &[("recorder_names", recorders.join(", ").into())]);
        nodes.push(line(
            1.5,
            vec![glyph("mic", TextSize::Small, "error"), small_wrapped_text(message, "error").grow()],
        ));
    }
    if let Some(input) = graph.default_input() {
        nodes.push(volume_line(texts, input, if input.is_muted { "micOff" } else { "mic" }, &input.label));
        nodes.push(level_meter(microphone_level));
    }
    nodes.extend(device_list(graph, texts, NodeKind::Input, graph.default_input()));

    nodes.push(Kind::Separator.into());
    nodes.push(Kind::Heading { text: texts.t("apps", &[]) }.into());
    let apps: Vec<_> = graph.nodes_of_kind(NodeKind::Player).collect();
    let apps: Vec<_> =
        apps.iter().zip(spoken_app_names(&apps)).map(|(app, name)| app_volume(texts, app, &name)).collect();
    if apps.is_empty() {
        nodes.push(small_wrapped_text(texts.t("no_apps_are_playing_sound", &[]), "textFaint"));
    } else if apps.len() > MAX_UNSCROLLED_APPS {
        let child = column(1.5, apps);
        nodes.push(scrollable(APP_LIST_ROWS, child).id("apps"));
    } else {
        nodes.extend(apps);
    }
    View {
        root: column(1.5, nodes),
        title: texts.t("output", &[]),
        width: CardWidth::S,
        style: Style::Card,
        focus: None,
    }
}

/// Builds the microphone's level. Screen readers skip it.
pub fn level_meter(loudness: f64) -> Node {
    let color = Some(Color::theme("highlight"));
    Node::from(Kind::Meter { label: String::new(), value: loudness, text: None, color })
        .id(LEVEL_ID)
        .spoken("")
}

/// Builds a mute button and a volume slider. The slider goes from 0 to 100 %, but the wheel and the arrow
/// keys can go above that. `name` is what a screen reader calls the sound.
fn volume_line(texts: &Texts, sound: &Sound, icon: &str, spoken_name: &str) -> Node {
    let (id, volume) = (sound.id, sound.volume());
    let spoken_action =
        format!("{}: {spoken_name}", texts.t(if sound.is_muted { "unmute" } else { "mute" }, &[]));
    let slider = Kind::Slider {
        label: sound.label.clone(),
        value: (volume * 100.0).round(),
        min: 0.0,
        max: 100.0,
        step: 1.0,
        text: Some(if sound.is_muted { texts.t("off", &[]) } else { percent_text(texts, volume) }),
        color: Some(Color::theme(match () {
            () if sound.is_muted => "textFaint",
            () if volume > 1.0 => "orange",
            () => "accent",
        })),
        live: true,
        action: format!("volume:{id}"),
    };
    let slider =
        Node::from(slider).id(format!("volume:{id}")).spoken(spoken_name).wheel(format!("step:{id}")).grow();
    line(
        1.5,
        vec![button("", icon, &format!("mute:{id}")).spoken(spoken_action).id(format!("mute:{id}")), slider],
    )
}

/// Returns the names of the apps for a screen reader. An app can play several sounds, and those are told apart
/// by what they play, or else by a number.
fn spoken_app_names(apps: &[&Sound]) -> Vec<String> {
    let app_name = |app: &&Sound| {
        let has_more = apps.iter().filter(|other_app| other_app.label == app.label).count() > 1;
        if has_more && !app.media.is_empty() {
            format!("{}, {}", app.label, app.media)
        } else {
            app.label.clone()
        }
    };
    let names: Vec<_> = apps.iter().map(app_name).collect();
    let count_same = |candidates: &[String], name: &String| {
        candidates.iter().filter(|candidate| *candidate == name).count()
    };
    let numbered_name = |(i, name): (usize, &String)| match count_same(&names, name) {
        1 => name.clone(),
        _ => format!("{name} {}", count_same(&names[..=i], name)),
    };
    names.iter().enumerate().map(numbered_name).collect()
}

/// Builds the volume of an app, and what the app is playing.
fn app_volume(texts: &Texts, app: &Sound, spoken_name: &str) -> Node {
    let mut nodes = vec![volume_line(texts, app, volume_icon(app), spoken_name)];
    if !app.media.is_empty() {
        nodes.push(text(app.media.clone(), TextSize::Tiny, "textFaint"));
    }
    column_aligned(0.0, Align::Fill, nodes)
}

/// Builds the list of devices to choose from. It is empty if there is only one device.
fn device_list(graph: &Graph, texts: &Texts, kind: NodeKind, current: Option<&Sound>) -> Vec<Node> {
    let devices: Vec<_> = graph.nodes_of_kind(kind).collect();
    if devices.len() < 2 {
        return Vec::new();
    }
    let device_row = |device: &&Sound| {
        let is_current = current.is_some_and(|current| current.id == device.id);
        let row = Kind::Row {
            label: device.label.clone(),
            value: String::new(),
            icon: if is_current { "current" } else { device_icon(device) }.into(),
            app: String::new(),
            color: Some(Color::theme(if is_current { "accent" } else { "textSoft" })),
            action: Some(format!("choose:{}", device.id)),
        };
        let spoken = texts.t("spoken.chosen", &[("name", device.label.as_str().into())]);
        let row = Node::from(row).id(format!("choose:{}", device.id));
        if is_current { row.spoken(spoken) } else { row }
    };
    vec![column(0.0, devices.iter().map(device_row).collect())]
}

/// Shows a volume on the screen, for when the bar can't be seen.
pub fn indicator(texts: &Texts, sound: &Sound) -> FromPill {
    let icon = match sound.kind {
        NodeKind::Input if sound.is_muted => "micOff",
        NodeKind::Input => "mic",
        _ => volume_icon(sound),
    };
    let text = if sound.is_muted { texts.t("muted", &[]) } else { percent_text(texts, sound.volume()) };
    FromPill::Indicate { icon: icon.into(), level: sound.volume(), text, off: sound.is_muted }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sounds_of_one_app_have_different_names() {
        let app = |label: &str, media: &str| Sound::app(label, media);
        let apps = [app("Browser", "A film"), app("Browser", "A tune"), app("Player", "A tune")];
        assert_eq!(spoken_app_names(&apps.each_ref()), ["Browser, A film", "Browser, A tune", "Player"]);
        let apps = [app("Browser", "Playback"), app("Browser", "Playback"), app("Game", ""), app("Game", "")];
        assert_eq!(
            spoken_app_names(&apps.each_ref()),
            ["Browser, Playback 1", "Browser, Playback 2", "Game 1", "Game 2"]
        );
    }
}
