//! Talks to PipeWire through its own programs. `pw-dump` reports each change, `pw-cli` and `wpctl` make
//! changes, and `pw-record` is used to measure how loud the microphone is.

use ostrobar_pill::{ChildProgram, Waker, keep_running};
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
const OWN_APP_NAME: &str = "ostrobar";

/// What `pw-dump` reports about one object. If both `info` and `metadata` are missing, the object is gone.
#[derive(Debug, Deserialize)]
pub struct Object {
    id: u32,
    #[serde(default)]
    info: Option<Info>,
    #[serde(default)]
    props: Option<Json>,
    #[serde(default)]
    metadata: Option<Vec<MetadataEntry>>,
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
struct MetadataEntry {
    key: String,
    #[serde(default)]
    value: Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Output,
    Input,
    /// An app that plays sound.
    Player,
    /// An app that records sound.
    Recorder,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub id: u32,
    pub kind: NodeKind,
    /// PipeWire's name for it.
    pub name: String,
    /// The name that the user sees, of a device or an app.
    pub label: String,
    /// What an app is playing.
    pub media: String,
    pub description: String,
    pub is_muted: bool,
    /// The volume of each channel, as the ear hears it. 1 is 100 %.
    channel_volumes: Vec<f64>,
    /// The id of the device whose route sets the volume, and the device's own number for this output or
    /// input. None if there is no such device.
    route_device: Option<(u32, i64)>,
}

impl Sound {
    #[cfg(test)]
    pub fn app(label: &str, media: &str) -> Self {
        Self {
            id: 1,
            kind: NodeKind::Player,
            name: String::new(),
            label: label.into(),
            media: media.into(),
            description: String::new(),
            is_muted: false,
            channel_volumes: vec![1.0],
            route_device: None,
        }
    }

    pub fn volume(&self) -> f64 {
        if self.channel_volumes.is_empty() {
            return 0.0;
        }
        self.channel_volumes.iter().sum::<f64>() / self.channel_volumes.len() as f64
    }

    /// Changes the volume, and keeps the balance between the channels.
    pub fn set_volume(&mut self, volume: f64) {
        let old_volume = self.volume();
        for channel in &mut self.channel_volumes {
            *channel = if old_volume > 0.0 { *channel * volume / old_volume } else { volume };
        }
    }
}

/// All the devices and streams, kept up to date with what `pw-dump` reports.
#[derive(Debug, Default)]
pub struct Graph {
    nodes: BTreeMap<u32, Sound>,
    /// The routes of each device. The device's own number for an output or input leads to the number of its
    /// route.
    routes: BTreeMap<u32, BTreeMap<i64, i64>>,
    defaults_id: Option<u32>,
    output_name: String,
    input_name: String,
    /// Changes that PipeWire may not have made yet. Each is shown as if it were done, until the given time.
    pending_changes: BTreeMap<u32, (Sound, i64)>,
}

/// How long PipeWire gets to make a change, in milliseconds. During that time the new value is shown, so that
/// a slider that is being moved doesn't jump back.
const CHANGE_TIME_LIMIT_MS: i64 = 300;

impl Graph {
    pub fn apply_objects(&mut self, objects: Vec<Object>) {
        for Object { id, info, props, metadata } in objects {
            if let Some(entries) = metadata {
                if props.as_ref().is_some_and(|p| p["metadata.name"] == "default") {
                    self.defaults_id = Some(id);
                    self.set_defaults(&entries);
                }
                continue;
            }
            let Some(info) = info else {
                self.nodes.remove(&id);
                self.routes.remove(&id);
                if self.defaults_id == Some(id) {
                    (self.defaults_id, self.output_name, self.input_name) = Default::default();
                }
                continue;
            };
            let params = info.params.unwrap_or_default();
            if !params.routes.is_empty() {
                let device_and_route =
                    |route: &Json| Some((route["device"].as_i64()?, route["index"].as_i64()?));
                self.routes.insert(id, params.routes.iter().filter_map(device_and_route).collect());
            }
            match parse_node(id, &info.props.unwrap_or_default(), &params.props) {
                Some(node) => _ = self.nodes.insert(id, node),
                None => _ = self.nodes.remove(&id),
            }
        }
    }

    /// Updates only the defaults that are in `entries`, and leaves the others as they are.
    fn set_defaults(&mut self, entries: &[MetadataEntry]) {
        for MetadataEntry { key, value } in entries {
            let name = match key.as_str() {
                "default.audio.sink" => &mut self.output_name,
                "default.audio.source" => &mut self.input_name,
                _ => continue,
            };
            *name = value["name"].as_str().unwrap_or_default().into();
        }
    }

    pub fn nodes_of_kind(&self, kind: NodeKind) -> impl Iterator<Item = &Sound> {
        self.nodes.values().filter(move |node| node.kind == kind).map(|node| self.with_pending_change(node))
    }

    pub fn default_output(&self) -> Option<&Sound> {
        self.nodes_of_kind(NodeKind::Output).find(|node| node.name == self.output_name)
    }

    pub fn default_input(&self) -> Option<&Sound> {
        self.nodes_of_kind(NodeKind::Input).find(|node| node.name == self.input_name)
    }

    pub fn get(&self, id: u32) -> Option<&Sound> {
        self.nodes.get(&id).map(|node| self.with_pending_change(node))
    }

    fn with_pending_change<'a>(&'a self, node: &'a Sound) -> &'a Sound {
        self.pending_changes.get(&node.id).map_or(node, |(pending_node, _)| pending_node)
    }

    /// Returns when the next change should have been made.
    pub fn next_deadline(&self) -> Option<i64> {
        self.pending_changes.values().map(|(_, deadline)| *deadline).min()
    }

    pub fn drop_expired_changes(&mut self, now: i64) {
        self.pending_changes.retain(|_, (_, deadline)| *deadline > now);
    }

    /// Shows the volume and mute of `node` from now on, and returns the program that sets them in PipeWire.
    /// For a device they are set through its route, because that is also how they are remembered. `wpctl`
    /// isn't used, because it would lose the balance between the channels.
    pub fn note_change_and_make_command(&mut self, node: Sound, now: i64) -> Vec<String> {
        let channels: Vec<f64> = node.channel_volumes.iter().map(|volume| volume.powi(3)).collect();
        let props = json!({ "mute": node.is_muted, "channelVolumes": channels });
        let route = node.route_device.and_then(|(route_device, port)| {
            Some((route_device, port, *self.routes.get(&route_device)?.get(&port)?))
        });
        let (id, param, value) = match route {
            Some((route_device, port, index)) => (
                route_device,
                "Route",
                json!({ "index": index, "device": port, "props": props, "save": true }),
            ),
            None => (node.id, "Props", props),
        };
        self.pending_changes.insert(node.id, (node, now + CHANGE_TIME_LIMIT_MS));
        ["pw-cli", "set-param", &id.to_string(), param, &value.to_string()].map(Into::into).into()
    }
}

/// Returns the program that makes a device the default one.
pub fn set_default_command(id: u32) -> Vec<String> {
    ["wpctl", "set-default", &id.to_string()].map(Into::into).into()
}

/// Reads an object. Returns None if it neither plays nor records sound.
fn parse_node(id: u32, props: &Json, params: &[Json]) -> Option<Sound> {
    let read_text = |key: &str| match &props[key] {
        Json::String(text) => text.clone(),
        Json::Null => String::new(),
        other => other.to_string(),
    };
    let kind = match props["media.class"].as_str()? {
        "Audio/Sink" => NodeKind::Output,
        "Audio/Source" => NodeKind::Input,
        "Stream/Output/Audio" => NodeKind::Player,
        "Stream/Input/Audio" => NodeKind::Recorder,
        _ => return None,
    };
    let app = read_text("application.name");
    if kind == NodeKind::Recorder
        && !uses_microphone(&app, &read_text("stream.capture.sink"), &read_text("node.virtual"))
    {
        return None;
    }
    let (name, description) = (read_text("node.name"), read_text("node.description"));
    let label_choices = match kind {
        NodeKind::Output | NodeKind::Input => [read_text("node.nick"), description.clone(), name.clone()],
        NodeKind::Player | NodeKind::Recorder => [app, name.clone(), String::new()],
    };
    let volume_params = params.iter().find(|params_entry| params_entry["channelVolumes"].is_array());
    let channels = volume_params
        .and_then(|params_entry| params_entry["channelVolumes"].as_array())
        .into_iter()
        .flatten();
    let read_number = |key: &str| props[key].as_i64().or_else(|| props[key].as_str()?.parse().ok());
    Some(Sound {
        id,
        kind,
        label: label_choices.into_iter().find(|name| !name.is_empty()).unwrap_or_else(|| "?".into()),
        name,
        media: read_text("media.name"),
        description,
        is_muted: volume_params.is_some_and(|params_entry| params_entry["mute"] == true),
        channel_volumes: channels.filter_map(Json::as_f64).map(|volume| volume.max(0.0).cbrt()).collect(),
        route_device: read_number("device.id")
            .and_then(|id| u32::try_from(id).ok())
            .zip(read_number("card.profile.device")),
    })
}

/// Whether this is an app that uses the microphone. Programs that listen to what is being played, such as
/// visualisers, don't count, nor do filters, `cava` or the streams of a bar.
fn uses_microphone(app: &str, captures_output: &str, is_filter: &str) -> bool {
    let app = app.to_lowercase();
    let is_ignored = [OWN_APP_NAME, "quickshell", "cava"].iter().any(|prefix| app.starts_with(prefix));
    !app.is_empty() && !is_ignored && captures_output != "true" && is_filter != "true"
}

/// Follows what PipeWire reports. If `pw-dump` ends, it is started again.
#[derive(Debug)]
pub struct PipeWireWatch {
    reports: Receiver<Report>,
    program: ChildProgram,
}

#[derive(Debug)]
pub enum Report {
    /// The list begins again, so everything from before is gone.
    Restarted,
    Objects(Vec<Object>),
}

impl PipeWireWatch {
    pub fn start(waker: Waker) -> Self {
        let (sender, reports) = channel();
        let program = ChildProgram::default();
        let program_clone = program.clone();
        keep_running("PipeWire", move |on_started| {
            let output = program_clone.start("pw-dump", &["--monitor", "--no-colors"])?;
            let mut is_first = true;
            for objects in serde_json::Deserializer::from_reader(BufReader::new(output)).into_iter() {
                let objects = objects?;
                if std::mem::take(&mut is_first) {
                    on_started();
                    let _ = sender.send(Report::Restarted);
                }
                // Sending fails only if the pill is ending, and that is fine.
                let _ = sender.send(Report::Objects(objects));
                waker.wake();
            }
            let _ = sender.send(Report::Restarted);
            waker.wake();
            Err(io::Error::other("pw-dump has ended"))
        });
        Self { reports, program }
    }

    pub fn take_report(&self) -> Option<Report> {
        self.reports.try_recv().ok()
    }
}

impl Drop for PipeWireWatch {
    fn drop(&mut self) {
        self.program.stop();
    }
}

/// Measures how loud the microphone is, ten times a second, for as long as this exists. The sound itself is
/// never saved.
#[derive(Debug)]
pub struct MicrophoneLevel {
    peak: Arc<AtomicU32>,
    program: ChildProgram,
}

const SAMPLE_RATE: usize = 8000;
const LEVELS_PER_SECOND: usize = 10;

impl MicrophoneLevel {
    pub fn start(waker: Waker) -> io::Result<Self> {
        let (rate, properties) = (
            SAMPLE_RATE.to_string(),
            format!("{{ application.name={OWN_APP_NAME} node.name={OWN_APP_NAME}-level }}"),
        );
        let program = ChildProgram::default();
        let mut output = program.start(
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
                &properties,
                "-",
            ],
        )?;
        let peak = Arc::new(AtomicU32::new(0));
        let shared_peak = peak.clone();
        thread::spawn(move || {
            let mut bytes = [0; SAMPLE_RATE / LEVELS_PER_SECOND * 2];
            while output.read_exact(&mut bytes).is_ok() {
                shared_peak.store(loudest_sample(&bytes).into(), Ordering::Relaxed);
                waker.wake();
            }
        });
        Ok(Self { peak, program })
    }

    /// Returns the level from 0 to 1, as the ear hears it, in whole hundredths.
    pub fn current(&self) -> f64 {
        let peak = f64::from(self.peak.load(Ordering::Relaxed)) / f64::from(i16::MAX);
        (peak.cbrt() * 100.0).round().min(100.0) / 100.0
    }
}

impl Drop for MicrophoneLevel {
    fn drop(&mut self) {
        self.program.stop();
    }
}

fn loudest_sample(bytes: &[u8]) -> u16 {
    let samples =
        bytes.as_chunks().0.iter().map(|sample_bytes| i16::from_ne_bytes(*sample_bytes).unsigned_abs());
    samples.max().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_graph(reports_text: &str) -> Graph {
        let mut graph = Graph::default();
        for objects in serde_json::Deserializer::from_str(reports_text).into_iter() {
            graph.apply_objects(objects.unwrap());
        }
        graph
    }

    const REPORTS_TEXT: &str = r#"[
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
    fn the_microphones_users_and_the_output_are_found() {
        let graph_before_last_report = read_graph(REPORTS_TEXT.rsplit_once("\n").unwrap().0);
        let recorders: Vec<_> = graph_before_last_report
            .nodes_of_kind(NodeKind::Recorder)
            .map(|recorder| recorder.label.as_str())
            .collect();
        assert_eq!(recorders, ["Recorder"]);
        let graph = read_graph(REPORTS_TEXT);
        let output = graph.default_output().unwrap();
        assert_eq!(
            (output.label.as_str(), (output.volume() * 100.0).round(), output.is_muted),
            ("Built in", 35.0, false)
        );
        assert!(graph.default_input().is_none() && graph.nodes_of_kind(NodeKind::Recorder).next().is_none());
    }

    #[test]
    fn a_volume_keeps_the_balance_and_goes_to_the_devices_route() {
        let mut graph = read_graph(REPORTS_TEXT);
        let mut output = graph.default_output().unwrap().clone();
        output.set_volume(0.7);
        assert!(
            (output.volume() - 0.7).abs() < 1e-9
                && (output.channel_volumes[0] / output.channel_volumes[1] - 2.5).abs() < 1e-9
        );
        let command = graph.note_change_and_make_command(output.clone(), 0);
        assert_eq!(graph.default_output(), Some(&output));
        graph.drop_expired_changes(CHANGE_TIME_LIMIT_MS);
        assert_eq!((graph.default_output().unwrap().volume() * 100.0).round(), 35.0);
        assert_eq!(command[..4], ["pw-cli", "set-param", "43", "Route"]);
        let value: Json = serde_json::from_str(&command[4]).unwrap();
        assert_eq!((&value["index"], &value["device"], &value["save"]), (&json!(2), &json!(1), &json!(true)));
        graph.routes.clear();
        assert_eq!(graph.note_change_and_make_command(output.clone(), 0)[2..4], ["50", "Props"]);
        output.set_volume(0.0);
        output.set_volume(0.5);
        assert_eq!(output.channel_volumes, [0.5, 0.5]);
    }

    #[test]
    fn the_loudest_sample_is_found() {
        assert_eq!(loudest_sample(&[0, 0, 5, 0, 0, 0x80]), 0x8000);
    }
}
