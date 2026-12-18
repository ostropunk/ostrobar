//! PipeWire, by its own tools: `pw-dump` tells each change, `pw-cli` and `wpctl` change something, `pw-record` hears
//! how loud the microphone is.

use ostrobar_pill::{Waker, compositor::keep};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    io::{self, BufReader, Read},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

/// The bar's own streams are known by this, so they aren't taken for an app's.
const OWN: &str = "ostrobar";

/// What `pw-dump` says of one thing; without `info` and `metadata` it's gone.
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
    /// An app that plays, and one that records.
    Player,
    Recorder,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: u32,
    pub what: What,
    /// What PipeWire calls it.
    pub name: String,
    /// What the user does: a device's, or an app's.
    pub label: String,
    /// What an app plays.
    pub media: String,
    pub description: String,
    pub muted: bool,
    /// Each channel's volume, as it's heard: 1 is 100 %.
    channels: Vec<f64>,
    /// The device whose route sets it, and which of the device's it is.
    device: Option<(u32, i64)>,
}

impl Node {
    pub fn volume(&self) -> f64 {
        if self.channels.is_empty() {
            return 0.0;
        }
        self.channels.iter().sum::<f64>() / self.channels.len() as f64
    }

    /// Another volume, the balance between the channels as it was.
    pub fn set_volume(&mut self, volume: f64) {
        let now = self.volume();
        for channel in &mut self.channels {
            *channel = if now > 0.0 { *channel * volume / now } else { volume };
        }
    }
}

/// All there is, kept up to date from what `pw-dump` says.
#[derive(Debug, Default)]
pub struct Graph {
    nodes: BTreeMap<u32, Node>,
    /// A device's routes: its own number of what each is for → the route's number.
    routes: BTreeMap<u32, BTreeMap<i64, i64>>,
    defaults: Option<u32>,
    output: String,
    input: String,
    /// What was asked for and PipeWire may not have done yet, until when that's what is shown.
    asked: BTreeMap<u32, (Node, i64)>,
}

/// How long it may take PipeWire to do what it's asked, in ms: meanwhile a slider on its way doesn't jump back.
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

    /// Only those that are said: the others are as they were.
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

    /// When what was asked for is to have been done.
    pub fn done_by(&self) -> Option<i64> {
        self.asked.values().map(|(_, by)| *by).min()
    }

    pub fn look(&mut self, now: i64) {
        self.asked.retain(|_, (_, by)| *by > now);
    }

    /// Shown from now on, and the program that gives it the volume and mute it has here. (A device's are set by its route, which is also how they're
    /// remembered; `wpctl` would lose the balance.)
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

/// The program that makes a device the one that's used.
pub fn choose(id: u32) -> Vec<String> {
    ["wpctl", "set-default", &id.to_string()].map(Into::into).into()
}

/// None: nothing that's heard or recorded.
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

/// An app that uses the microphone: not one that listens to what's played (a visualiser), nor a filter, nor a bar's own.
fn records(app: &str, of_output: &str, filter: &str) -> bool {
    let app = app.to_lowercase();
    let own = [OWN, "quickshell", "cava"].iter().any(|own| app.starts_with(own));
    !app.is_empty() && !own && of_output != "true" && filter != "true"
}

/// A program of ours, ended with us.
#[derive(Debug, Default, Clone)]
struct Running(Arc<Mutex<Option<Child>>>);

impl Running {
    fn start(&self, program: &str, args: &[&str]) -> io::Result<ChildStdout> {
        let mut child =
            Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?;
        let says = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        self.end();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
        Ok(says)
    }

    fn end(&self) {
        if let Some(mut child) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
            // (it may have ended by itself)
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// What PipeWire says, as it says it; asked again when it has been away.
#[derive(Debug)]
pub struct Follower {
    says: Receiver<Said>,
    running: Running,
}

#[derive(Debug)]
pub enum Said {
    /// From the beginning: what was there before is gone.
    Anew,
    Objects(Vec<Object>),
}

impl Follower {
    pub fn start(waker: Waker) -> Self {
        let (tell, says) = channel();
        let running = Running::default();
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
                // (nobody's there to take it: the pill is ending)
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
        self.running.end();
    }
}

/// Runs what changes something, one at a time and the newest for each thing: a slider on its way asks for more than
/// there's time for.
#[derive(Debug)]
pub struct Changer(Sender<(u32, Vec<String>)>);

impl Changer {
    pub fn start() -> Self {
        let (ask, asked) = channel::<(u32, Vec<String>)>();
        thread::spawn(move || {
            while let Ok(first) = asked.recv() {
                let all: BTreeMap<_, _> = std::iter::once(first).chain(asked.try_iter()).collect();
                for program in all.into_values() {
                    run(&program);
                }
            }
        });
        Self(ask)
    }

    pub fn run(&self, what: u32, program: Vec<String>) {
        let _ = self.0.send((what, program));
    }
}

fn run(program: &[String]) {
    let Some((name, args)) = program.split_first() else { return };
    match Command::new(name).args(args).stdin(Stdio::null()).stdout(Stdio::null()).status() {
        Ok(how) if !how.success() => eprintln!("{name} {}: {how}", args.join(" ")),
        Ok(_) => {}
        Err(e) => eprintln!("{name}: {e}"),
    }
}

/// How loud the microphone is, ten times a second, for as long as this is kept. Nothing of it is kept.
#[derive(Debug)]
pub struct Level {
    peak: Arc<AtomicU32>,
    running: Running,
}

const RATE: usize = 8000;
const A_SECOND: usize = 10;

impl Level {
    pub fn start(waker: Waker) -> io::Result<Self> {
        let (rate, own) = (RATE.to_string(), format!("{{ application.name={OWN} node.name={OWN}-level }}"));
        let running = Running::default();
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

    /// 0 to 1, as it's heard, in whole hundredths.
    pub fn now(&self) -> f64 {
        let loudest = f64::from(self.peak.load(Ordering::Relaxed)) / f64::from(i16::MAX);
        (loudest.cbrt() * 100.0).round().min(100.0) / 100.0
    }
}

impl Drop for Level {
    fn drop(&mut self) {
        self.running.end();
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
