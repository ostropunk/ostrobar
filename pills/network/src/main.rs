//! Shows whether the computer is online, according to NetworkManager's own connectivity check.

use ostrobar_bus::{Objects, Wanted, Watch};
use ostrobar_pill::{
    Bar, Program, SentViews, Start, Texts, load_texts,
    parts::{capitalize, glyph, line, text, view},
    run,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, ToPill},
    view::{Part, View},
};
use std::{io, process::ExitCode};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const WANTED: Wanted = Wanted::These(&[("/org/freedesktop/NetworkManager", SERVICE)]);

/// The numbers that NetworkManager uses for the connectivity.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Checking = 0,
    Offline = 1,
    /// The network has a page where the user must log in first.
    Login = 2,
    Limited = 3,
    Online = 4,
}

struct Network {
    words: Texts,
    instances: Vec<String>,
    watch: Watch,
    /// None if NetworkManager isn't running.
    online: Option<State>,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Network>()
}

impl Program for Network {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            instances: instances.into_keys().collect(),
            watch: Watch::start(SERVICE, WANTED, move || waker.wake()),
            online: None,
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent.retain_entries(&instances);
                self.instances = instances.into_keys().collect();
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(said) = self.watch.take() {
            self.online = online(&said);
        }
        for instance in &self.instances {
            let place = Place::of(instance.clone());
            match self.online {
                Some(online) => self.sent.show(bar, &place, views(online, &self.words))?,
                None => self.sent.hide(bar, &place)?,
            }
        }
        Ok(())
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

fn views(online: State, words: &Texts) -> [(Part, View); 2] {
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
    let card = text(capitalize(&state), TextSize::Body, color);
    [(Part::Tab, view(tab, spoken, CardWidth::XS)), (Part::Peek, view(card, name, CardWidth::XS))]
}
