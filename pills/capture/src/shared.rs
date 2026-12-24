//! Knows whether another app is capturing the screen, such as a video call, OBS or a browser. The desktop's
//! portal gives such an app the screen as a PipeWire stream, so this looks for those streams.

use ostrobar_pill::{ChildProgram, Waker, keep};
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
const STREAM: &str = "xdph";

#[derive(Clone)]
pub struct Shared {
    is: Arc<AtomicBool>,
    program: ChildProgram,
}

impl Shared {
    /// Starts watching. `waker` is woken each time the answer changes.
    pub fn watch(waker: Waker) -> Self {
        let new = Self { is: Arc::default(), program: ChildProgram::default() };
        let its = new.clone();
        keep("whether the screen is shared", move |started| {
            let output = its.program.start("pw-dump", &["--monitor", "--no-colors"])?;
            let change_to = |is_shared| {
                if its.is.swap(is_shared, Ordering::Relaxed) != is_shared {
                    waker.wake();
                }
            };
            let mut streams = HashSet::new();
            let reports = serde_json::Deserializer::from_reader(BufReader::new(output)).into_iter::<Json>();
            for report in reports.map_while(Result::ok) {
                started();
                report.as_array().into_iter().flatten().for_each(|object| follow(&mut streams, object));
                change_to(!streams.is_empty());
            }
            // PipeWire has ended, and all its streams with it.
            change_to(false);
            Err(io::Error::other("pw-dump has ended"))
        });
        new
    }

    pub fn is(&self) -> bool {
        self.is.load(Ordering::Relaxed)
    }
}

/// Updates `streams` with what PipeWire says about one of its objects. An object without "info" is gone.
fn follow(streams: &mut HashSet<u64>, one: &Json) {
    let Some(id) = one["id"].as_u64() else { return };
    if one["info"].is_null() {
        streams.remove(&id);
    } else if let Some(name) = one["info"]["props"]["node.name"].as_str()
        && name.to_lowercase().starts_with(STREAM)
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
        follow(&mut streams, &node(4, "alsa_output"));
        assert!(streams.is_empty());
        follow(&mut streams, &node(7, "xdph-streaming-3"));
        follow(&mut streams, &json!({ "id": 7, "info": { "change-mask": ["state"] } }));
        assert_eq!(streams.len(), 1);
        follow(&mut streams, &json!({ "id": 7, "info": null }));
        assert!(streams.is_empty());
    }
}
