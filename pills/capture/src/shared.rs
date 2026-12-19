//! Whether another app has the screen (a call, OBS, the browser): the desktop's portal gives it as a stream of PipeWire's.

use ostrobar_pill::{Running, Waker};
use serde_json::Value as Json;
use std::{
    collections::HashSet,
    io::BufReader,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

/// How Hyprland's portal names them.
const STREAM: &str = "xdph";

#[derive(Clone)]
pub struct Shared {
    is: Arc<AtomicBool>,
    program: Running,
}

impl Shared {
    /// `waker` is woken when it changes.
    pub fn watch(waker: Waker) -> Self {
        let new = Self { is: Arc::default(), program: Running::default() };
        let its = new.clone();
        thread::spawn(move || {
            let says = match its.program.start("pw-dump", &["--monitor", "--no-colors"]) {
                Ok(says) => says,
                Err(e) => return eprintln!("it isn't known whether the screen is shared: pw-dump: {e}"),
            };
            let mut streams = HashSet::new();
            let all = serde_json::Deserializer::from_reader(BufReader::new(says)).into_iter::<Json>();
            for some in all.map_while(Result::ok) {
                some.as_array().into_iter().flatten().for_each(|one| follow(&mut streams, one));
                let is = !streams.is_empty();
                if its.is.swap(is, Ordering::Relaxed) != is {
                    waker.wake();
                }
            }
        });
        new
    }

    pub fn is(&self) -> bool {
        self.is.load(Ordering::Relaxed)
    }
}

/// Something of PipeWire's, as it's now; without "info" it's gone.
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
