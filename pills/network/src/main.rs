//! Shows whether the computer is online, according to NetworkManager's own connectivity check.

use ostrobar_bus::{Objects, ServiceWatch, WatchedObjects};
use ostrobar_pill::{
    Bar, Program, SentViews, Start, Texts,
    elements::{capitalize, glyph, line, text, view},
    load_texts, run,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, ToPill},
    view::{Part, View},
};
use std::{io, process::ExitCode};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const WATCHED_OBJECTS: WatchedObjects =
    WatchedObjects::Listed(&[("/org/freedesktop/NetworkManager", SERVICE)]);

/// The numbers that NetworkManager uses for the connectivity.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Connectivity {
    Checking = 0,
    Offline = 1,
    /// The network has a page where the user must log in first.
    Login = 2,
    Limited = 3,
    Online = 4,
}

struct Network {
    texts: Texts,
    instances: Vec<String>,
    watch: ServiceWatch,
    /// None if NetworkManager isn't running.
    connectivity: Option<Connectivity>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Network>()
}

impl Program for Network {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            instances: instances.into_keys().collect(),
            watch: ServiceWatch::start(SERVICE, WATCHED_OBJECTS, move || waker.wake()),
            connectivity: None,
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent_views.retain_instances(&instances);
                self.instances = instances.into_keys().collect();
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(objects) = self.watch.take_latest() {
            self.connectivity = read_connectivity(&objects);
        }
        for instance in &self.instances {
            let place = Place::for_instance(instance.clone());
            match self.connectivity {
                Some(connectivity) => self.sent_views.show(bar, &place, views(connectivity, &self.texts))?,
                None => self.sent_views.hide(bar, &place)?,
            }
        }
        Ok(())
    }
}

fn read_connectivity(objects: &Objects) -> Option<Connectivity> {
    let properties = objects.values().next()?;
    Some(match properties.get("Connectivity")?.as_u64()? {
        1 => Connectivity::Offline,
        2 => Connectivity::Login,
        3 => Connectivity::Limited,
        4 => Connectivity::Online,
        _ => Connectivity::Checking,
    })
}

fn views(connectivity: Connectivity, texts: &Texts) -> [(Part, View); 2] {
    let (key, color) = match connectivity {
        Connectivity::Checking => ("state.checking", "textDim"),
        Connectivity::Offline => ("state.offline", "error"),
        Connectivity::Login => ("state.login_needed", "warning"),
        Connectivity::Limited => ("state.limited", "warning"),
        Connectivity::Online => ("state.online", "text"),
    };
    let (name, state) = (texts.t("name", &[]), texts.t(key, &[]));
    let icon = glyph("network", TextSize::Body, color);
    let (tab, spoken) = if connectivity == Connectivity::Online {
        (icon, format!("{name}, {state}"))
    } else {
        (line(1.5, vec![icon, text(&*state, TextSize::Body, color)]), name.clone())
    };
    let card = text(capitalize(&state), TextSize::Body, color);
    [(Part::Tab, view(tab, spoken, CardWidth::XS)), (Part::Peek, view(card, name, CardWidth::XS))]
}
