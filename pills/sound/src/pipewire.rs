//! Talks to PipeWire through its own programs. `pw-dump` reports each change, `pw-cli` and `wpctl` make
//! changes, and `pw-record` is used to measure how loud the microphone is.

use ostrobar_pill::{ChildProgram, Waker, keep};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    io::{self, BufReader, Read},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
};

/// The app name of the bar's own streams, so that they aren't taken for another app's.
const OWN: &str = "ostrobar";

/// What `pw-dump` reports about one object. If both `info` and `metadata` are missing, the object is gone.
#[derive(Debug, Deserialize)]
pub struct Object {
    id: u32,
    #[serde(default)]
    info: Option<Info>,
    #[serde(default)]
    props: Option<Json>,
    #[serde(default)]
    metadata: Option<Vec<Entry>>,
}

#[derive(Debug, Default, Deserialize)]
struct Info {
    #[serde(default)]
    props: Option<Json>,
    #[serde(default)]
    params: Option<Params>,
}

#[derive(Debug, Default, Deserialize)]
struct Params {
    #[serde(default, rename = "Props")]
    props: Vec<Json>,
    #[serde(default, rename = "Route")]
    routes: Vec<Json>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    key: String,
    #[serde(default)]
    value: Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Output,
    Input,
    /// An app that plays sound.
    Player,
    /// An app that records sound.
    Recorder,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: u32,
    pub what: What,
    /// PipeWire's name for it.
    pub name: String,
    /// The name that the user sees, of a device or an app.
    pub label: String,
    /// What an app is playing.
    pub media: String,
    pub description: String,
    pub muted: bool,
    /// The volume of each channel, as the ear hears it. 1 is 100 %.
    channels: Vec<f64>,
    /// The id of the device whose route sets the volume, and the device's own number for this output or
    /// input. None if there is no such device.
    device: Option<(u32, i64)>,
}

impl Node {
    #[cfg(test)]
    pub fn app(label: &str, media: &str) -> Self {
        Self {
            id: 1,
            what: What::Player,
            name: String::new(),
            label: label.into(),
            media: media.into(),
            description: String::new(),
            muted: false,
            channels: vec![1.0],
            device: None,
        }
    }

    pub fn volume(&self) -> f64 {
        if self.channels.is_empty() {
            return 0.0;
        }
        self.channels.iter().sum::<f64>() / self.channels.len() as f64
    }

    /// Changes the volume, and keeps the balance between the channels.
    pub fn set_volume(&mut self, volume: f64) {
        let now = self.volume();
        for channel in &mut self.channels {
            *channel = if now > 0.0 { *channel * volume / now } else { volume };
        }
    }
}

/// All the devices and streams, kept up to date with what `pw-dump` reports.
#[derive(Debug, Default)]
pub struct Graph {
    nodes: BTreeMap<u32, Node>,
    /// The routes of each device. The device's own number for an output or input leads to the number of its
    /// route.
    routes: BTreeMap<u32, BTreeMap<i64, i64>>,
    defaults: Option<u32>,
    output: String,
    input: String,
    /// Changes that PipeWire may not have made yet. Each is shown as if it were done, until the given time.
    asked: BTreeMap<u32, (Node, i64)>,
}

/// How long PipeWire gets to make a change, in milliseconds. During that time the new value is shown, so that
/// a slider that is being moved doesn't jump back.
const DONE_IN: i64 = 300;

impl Graph {
    pub fn take(&mut self, objects: Vec<Object>) {
        for Object { id, info, props, metadata } in objects {
            if let Some(entries) = metadata {
                if props.as_ref().is_some_and(|p| p["metadata.name"] == "default") {
                    self.defaults = Some(id);
                    self.set_defaults(&entries);
                }
                continue;
            }
            let Some(info) = info else {
                self.nodes.remove(&id);
                self.routes.remove(&id);
                if self.defaults == Some(id) {
                    (self.defaults, self.output, self.input) = Default::default();
                }
                continue;
            };
            let params = info.params.unwrap_or_default();
            if !params.routes.is_empty() {
                let pair = |route: &Json| Some((route["device"].as_i64()?, route["index"].as_i64()?));
                self.routes.insert(id, params.routes.iter().filter_map(pair).collect());
            }
            match node(id, &info.props.unwrap_or_default(), &params.props) {
                Some(node) => _ = self.nodes.insert(id, node),
                None => _ = self.nodes.remove(&id),
            }
        }
    }

    /// Updates only the defaults that are in `entries`, and leaves the others as they are.
    fn set_defaults(&mut self, entries: &[Entry]) {
        for Entry { key, value } in entries {
            let its = match key.as_str() {
                "default.audio.sink" => &mut self.output,
                "default.audio.source" => &mut self.input,
                _ => continue,
            };
            *its = value["name"].as_str().unwrap_or_default().into();
        }
    }

    pub fn all(&self, what: What) -> impl Iterator<Item = &Node> {
        self.nodes.values().filter(move |node| node.what == what).map(|node| self.as_asked(node))
    }

    pub fn output(&self) -> Option<&Node> {
        self.all(What::Output).find(|node| node.name == self.output)
    }

    pub fn input(&self) -> Option<&Node> {
        self.all(What::Input).find(|node| node.name == self.input)
    }

    pub fn get(&self, id: u32) -> Option<&Node> {
        self.nodes.get(&id).map(|node| self.as_asked(node))
    }

    fn as_asked<'a>(&'a self, node: &'a Node) -> &'a Node {
        self.asked.get(&node.id).map_or(node, |(asked, _)| asked)
    }

    /// Returns when the next change should have been made.
    pub fn done_by(&self) -> Option<i64> {
        self.asked.values().map(|(_, by)| *by).min()
    }

    pub fn look(&mut self, now: i64) {
        self.asked.retain(|_, (_, by)| *by > now);
    }

    /// Shows the volume and mute of `node` from now on, and returns the program that sets them in PipeWire.
    /// For a device they are set through its route, because that is also how they are remembered. `wpctl`
    /// isn't used, because it would lose the balance between the channels.
    pub fn set(&mut self, node: Node, now: i64) -> Vec<String> {
        let channels: Vec<f64> = node.channels.iter().map(|volume| volume.powi(3)).collect();
        let props = json!({ "mute": node.muted, "channelVolumes": channels });
        let route =
            node.device.and_then(|(device, its)| Some((device, its, *self.routes.get(&device)?.get(&its)?)));
        let (id, param, value) = match route {
            Some((device, its, index)) => {
                (device, "Route", json!({ "index": index, "device": its, "props": props, "save": true }))
            }
            None => (node.id, "Props", props),
        };
        self.asked.insert(node.id, (node, now + DONE_IN));
        ["pw-cli", "set-param", &id.to_string(), param, &value.to_string()].map(Into::into).into()
    }
}

/// Returns the program that makes a device the default one.
pub fn choose(id: u32) -> Vec<String> {
    ["wpctl", "set-default", &id.to_string()].map(Into::into).into()
}

/// Reads an object. Returns None if it neither plays nor records sound.
fn node(id: u32, props: &Json, params: &[Json]) -> Option<Node> {
    let text = |key: &str| match &props[key] {
        Json::String(text) => text.clone(),
        Json::Null => String::new(),
        other => other.to_string(),
    };
    let what = match props["media.class"].as_str()? {
        "Audio/Sink" => What::Output,
        "Audio/Source" => What::Input,
        "Stream/Output/Audio" => What::Player,
        "Stream/Input/Audio" => What::Recorder,
        _ => return None,
    };
    let app = text("application.name");
    if what == What::Recorder && !records(&app, &text("stream.capture.sink"), &text("node.virtual")) {
        return None;
    }
    let (name, description) = (text("node.name"), text("node.description"));
    let names = match what {
        What::Output | What::Input => [text("node.nick"), description.clone(), name.clone()],
        What::Player | What::Recorder => [app, name.clone(), String::new()],
    };
    let sound = params.iter().find(|one| one["channelVolumes"].is_array());
    let channels = sound.and_then(|one| one["channelVolumes"].as_array()).into_iter().flatten();
    let number = |key: &str| props[key].as_i64().or_else(|| props[key].as_str()?.parse().ok());
    Some(Node {
        id,
        what,
        label: names.into_iter().find(|name| !name.is_empty()).unwrap_or_else(|| "?".into()),
        name,
        media: text("media.name"),
        description,
        muted: sound.is_some_and(|one| one["mute"] == true),
        channels: channels.filter_map(Json::as_f64).map(|volume| volume.max(0.0).cbrt()).collect(),
        device: number("device.id").and_then(|id| u32::try_from(id).ok()).zip(number("card.profile.device")),
    })
}

/// Whether this is an app that uses the microphone. Programs that listen to what is being played, such as
/// visualisers, don't count, nor do filters, `cava` or the streams of a bar.
fn records(app: &str, of_output: &str, filter: &str) -> bool {
    let app = app.to_lowercase();
    let own = [OWN, "quickshell", "cava"].iter().any(|own| app.starts_with(own));
    !app.is_empty() && !own && of_output != "true" && filter != "true"
}

/// Follows what PipeWire reports. If `pw-dump` ends, it is started again.
#[derive(Debug)]
pub struct Follower {
    says: Receiver<Said>,
    running: ChildProgram,
}

#[derive(Debug)]
pub enum Said {
    /// The list begins again, so everything from before is gone.
    Anew,
    Objects(Vec<Object>),
}

impl Follower {
    pub fn start(waker: Waker) -> Self {
        let (tell, says) = channel();
        let running = ChildProgram::default();
        let its = running.clone();
        keep("PipeWire", move |began| {
            let dump = its.start("pw-dump", &["--monitor", "--no-colors"])?;
            let mut first = true;
            for objects in serde_json::Deserializer::from_reader(BufReader::new(dump)).into_iter() {
                let objects = objects?;
                if std::mem::take(&mut first) {
                    began();
                    let _ = tell.send(Said::Anew);
                }
                // Sending fails only if the pill is ending, and that is fine.
                let _ = tell.send(Said::Objects(objects));
                waker.wake();
            }
            let _ = tell.send(Said::Anew);
            waker.wake();
            Err(io::Error::other("pw-dump has ended"))
        });
        Self { says, running }
    }

    pub fn take(&self) -> Option<Said> {
        self.says.try_recv().ok()
    }
}

impl Drop for Follower {
    fn drop(&mut self) {
        self.running.stop();
    }
}

/// Measures how loud the microphone is, ten times a second, for as long as this exists. The sound itself is
/// never saved.
#[derive(Debug)]
pub struct Level {
    peak: Arc<AtomicU32>,
    running: ChildProgram,
}

const RATE: usize = 8000;
const A_SECOND: usize = 10;

impl Level {
    pub fn start(waker: Waker) -> io::Result<Self> {
        let (rate, own) = (RATE.to_string(), format!("{{ application.name={OWN} node.name={OWN}-level }}"));
        let running = ChildProgram::default();
        let mut sound = running.start(
            "pw-record",
            &[
                "--raw",
                "--rate",
                &rate,
                "--channels",
                "1",
                "--format",
                "s16",
                "--latency",
                "100ms",
                "-P",
                &own,
                "-",
            ],
        )?;
        let peak = Arc::new(AtomicU32::new(0));
        let its = peak.clone();
        thread::spawn(move || {
            let mut piece = [0; RATE / A_SECOND * 2];
            while sound.read_exact(&mut piece).is_ok() {
                its.store(loudest(&piece).into(), Ordering::Relaxed);
                waker.wake();
            }
        });
        Ok(Self { peak, running })
    }

    /// Returns the level from 0 to 1, as the ear hears it, in whole hundredths.
    pub fn now(&self) -> f64 {
        let loudest = f64::from(self.peak.load(Ordering::Relaxed)) / f64::from(i16::MAX);
        (loudest.cbrt() * 100.0).round().min(100.0) / 100.0
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        self.running.stop();
    }
}

fn loudest(piece: &[u8]) -> u16 {
    let samples = piece.as_chunks().0.iter().map(|two| i16::from_ne_bytes(*two).unsigned_abs());
    samples.max().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(said: &str) -> Graph {
        let mut graph = Graph::default();
        for objects in serde_json::Deserializer::from_str(said).into_iter() {
            graph.take(objects.unwrap());
        }
        graph
    }

    const SAID: &str = r#"[
        { "id": 39, "type": "PipeWire:Interface:Metadata", "props": { "metadata.name": "default" }, "metadata": [
            { "subject": 0, "key": "default.audio.sink", "type": "Spa:String:JSON", "value": { "name": "speakers" } }] },
        { "id": 40, "type": "PipeWire:Interface:Metadata", "props": { "metadata.name": "settings" }, "metadata": [] },
        { "id": 43, "info": { "props": {}, "params": { "Route": [{ "index": 2, "device": 1 }] } } },
        { "id": 50, "info": { "props": { "media.class": "Audio/Sink", "node.name": "speakers", "node.nick": "", "node.description": "Built in", "device.id": 43, "card.profile.device": 1 },
            "params": { "Props": [{ "volume": 1.0, "mute": false, "channelVolumes": [0.125, 0.008] }, { "params": [] }] } } },
        { "id": 60, "info": { "props": { "media.class": "Stream/Input/Audio", "application.name": "Recorder" } } },
        { "id": 61, "info": { "props": { "media.class": "Stream/Input/Audio", "application.name": "cava" } } },
        { "id": 62, "info": { "props": { "media.class": "Stream/Input/Audio", "application.name": "Visual", "stream.capture.sink": true } } },
        { "id": 63, "info": { "props": { "media.class": "Video/Source" } } }
    ]
    [{ "id": 60, "info": null }, { "id": 39, "props": { "metadata.name": "default" }, "metadata": [{ "key": "default.audio.source", "value": { "name": "mic" } }] }]"#;

    #[test]
    fn what_there_is() {
        let before = graph(SAID.rsplit_once("\n").unwrap().0);
        let recorders: Vec<_> = before.all(What::Recorder).map(|one| one.label.as_str()).collect();
        assert_eq!(recorders, ["Recorder"]);
        let graph = graph(SAID);
        let out = graph.output().unwrap();
        assert_eq!(
            (out.label.as_str(), (out.volume() * 100.0).round(), out.muted),
            ("Built in", 35.0, false)
        );
        assert!(graph.input().is_none() && graph.all(What::Recorder).next().is_none());
    }

    #[test]
    fn a_volume_keeps_the_balance_and_goes_to_the_devices_route() {
        let mut graph = graph(SAID);
        let mut out = graph.output().unwrap().clone();
        out.set_volume(0.7);
        assert!((out.volume() - 0.7).abs() < 1e-9 && (out.channels[0] / out.channels[1] - 2.5).abs() < 1e-9);
        let program = graph.set(out.clone(), 0);
        assert_eq!(graph.output(), Some(&out));
        graph.look(DONE_IN);
        assert_eq!((graph.output().unwrap().volume() * 100.0).round(), 35.0);
        assert_eq!(program[..4], ["pw-cli", "set-param", "43", "Route"]);
        let value: Json = serde_json::from_str(&program[4]).unwrap();
        assert_eq!((&value["index"], &value["device"], &value["save"]), (&json!(2), &json!(1), &json!(true)));
        graph.routes.clear();
        assert_eq!(graph.set(out.clone(), 0)[2..4], ["50", "Props"]);
        out.set_volume(0.0);
        out.set_volume(0.5);
        assert_eq!(out.channels, [0.5, 0.5]);
    }

    #[test]
    fn the_loudest() {
        assert_eq!(loudest(&[0, 0, 5, 0, 0, 0x80]), 0x8000);
    }
}
