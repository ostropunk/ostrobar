//! Whether the computer is online, by NetworkManager's own connectivity check.

use ostrobar_bus::{Objects, Wanted, Watch};
use ostrobar_pill::{
    Bar, Next,
    parts::{capital, glyph, line, text},
    words,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{FromPill, Place, Surroundings, ToPill},
    node::Node,
    view::{Part, Style, View},
};
use std::{collections::BTreeMap, io};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const WANTED: Wanted = Wanted::These(&[("/org/freedesktop/NetworkManager", SERVICE)]);

/// NetworkManager's numbers for it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Checking = 0,
    Offline = 1,
    /// A page to log in on first.
    Login = 2,
    Limited = 3,
    Online = 4,
}

#[derive(Default)]
struct Network {
    surroundings: Surroundings,
    instances: Vec<String>,
    /// None: NetworkManager isn't running.
    online: Option<State>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let watch = Watch::start(SERVICE, WANTED, move || waker.wake());
    let mut pill = Network::default();
    loop {
        match bar.next_by(None)? {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(now) = watch.take().map(|said| online(&said))
                    && now != pill.online
                {
                    pill.online = now;
                    pill.show(&bar)?;
                }
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.surroundings = surroundings;
                    pill.set(instances);
                    pill.show(&bar)?;
                }
                ToPill::Settings { instances } => {
                    pill.set(instances);
                    pill.show(&bar)?;
                }
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.surroundings = surroundings;
                    pill.show(&bar)?;
                }
                _ => {}
            },
        }
    }
}

fn online(said: &Objects) -> Option<State> {
    let its = said.values().next()?;
    Some(match its.get("Connectivity")?.as_u64()? {
        1 => State::Offline,
        2 => State::Login,
        3 => State::Limited,
        4 => State::Online,
        _ => State::Checking,
    })
}

impl Network {
    fn set<T>(&mut self, instances: BTreeMap<String, T>) {
        self.instances = instances.into_keys().collect();
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        let words = words(&self.surroundings);
        for instance in &self.instances {
            let place = Place::of(instance.clone());
            let Some(online) = self.online else {
                bar.send(&FromPill::Hide { place })?;
                continue;
            };
            let (key, color) = match online {
                State::Checking => ("state.checking", "textDim"),
                State::Offline => ("state.offline", "error"),
                State::Login => ("state.login_needed", "warning"),
                State::Limited => ("state.limited", "warning"),
                State::Online => ("state.online", "text"),
            };
            let (name, state) = (words.t("name", &[]), words.t(key, &[]));
            let globe = glyph("network", TextSize::Body, color);
            let (tab, spoken) = if online == State::Online {
                (globe, format!("{name}, {state}"))
            } else {
                (line(1.5, vec![globe, text(&*state, TextSize::Body, color)]), name.clone())
            };
            let card = text(capital(&state), TextSize::Body, color);
            for (part, root, name) in [(Part::Tab, tab, spoken), (Part::Peek, card, name)] {
                bar.send(&FromPill::Show { place: place.clone(), part, view: view(root, name) })?;
            }
        }
        Ok(())
    }
}

fn view(root: Node, name: String) -> View {
    View { root, name, width: CardWidth::XS, style: Style::Card, focus: None }
}
