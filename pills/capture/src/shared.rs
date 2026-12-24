//! Knows whether another app is capturing the screen, such as a video call, OBS or a browser. The desktop's
//! portal gives such an app the screen as a PipeWire stream, so this looks for those streams.

use ostrobar_pill::{ChildProgram, Waker, keep_running};
use serde_json::Value as Json;
use std::{
    collections::HashSet,
    io::{self, BufReader},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// The names of the streams from Hyprland's portal begin with this.
const PORTAL_STREAM_PREFIX: &str = "xdph";

#[derive(Clone)]
pub struct ScreenShareWatch {
    is_shared: Arc<AtomicBool>,
    pw_dump: ChildProgram,
}

impl ScreenShareWatch {
    /// Starts watching. `waker` is woken each time the answer changes.
    pub fn start(waker: Waker) -> Self {
        let watch = Self { is_shared: Arc::default(), pw_dump: ChildProgram::default() };
        let watch_clone = watch.clone();
        keep_running("whether the screen is shared", move |on_started| {
            let output = watch_clone.pw_dump.start("pw-dump", &["--monitor", "--no-colors"])?;
            let set_shared = |is_shared| {
                if watch_clone.is_shared.swap(is_shared, Ordering::Relaxed) != is_shared {
                    waker.wake();
                }
            };
            let mut streams = HashSet::new();
            let reports = serde_json::Deserializer::from_reader(BufReader::new(output)).into_iter::<Json>();
            for report in reports.map_while(Result::ok) {
                on_started();
                report
                    .as_array()
                    .into_iter()
                    .flatten()
                    .for_each(|object| update_streams(&mut streams, object));
                set_shared(!streams.is_empty());
            }
            // PipeWire has ended, and all its streams with it.
            set_shared(false);
            Err(io::Error::other("pw-dump has ended"))
        });
        watch
    }

    pub fn is_shared(&self) -> bool {
        self.is_shared.load(Ordering::Relaxed)
    }
}

/// Updates `streams` with what PipeWire says about one of its objects. An object without "info" is gone.
fn update_streams(streams: &mut HashSet<u64>, object: &Json) {
    let Some(id) = object["id"].as_u64() else { return };
    if object["info"].is_null() {
        streams.remove(&id);
    } else if let Some(name) = object["info"]["props"]["node.name"].as_str()
        && name.to_lowercase().starts_with(PORTAL_STREAM_PREFIX)
    {
        streams.insert(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn as_long_as_its_there() {
        let mut streams = HashSet::new();
        let node = |id: u64, name: &str| json!({ "id": id, "info": { "props": { "node.name": name } } });
        update_streams(&mut streams, &node(4, "alsa_output"));
        assert!(streams.is_empty());
        update_streams(&mut streams, &node(7, "xdph-streaming-3"));
        update_streams(&mut streams, &json!({ "id": 7, "info": { "change-mask": ["state"] } }));
        assert_eq!(streams.len(), 1);
        update_streams(&mut streams, &json!({ "id": 7, "info": null }));
        assert!(streams.is_empty());
    }
}
