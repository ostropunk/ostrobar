//! Puts it together: the user's setup, a window for each bar, and what the pills show in them.

use crate::{
    hub::{Hub, Said, What},
    nodes::{Look, Side},
    rail::TabBox,
    style,
    tab::Tab,
    watch::Watch,
    window::BarWindow,
};
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    folders::Folders,
    layout::{Bar, Edge, PillBox},
    pills::{self, Instances},
    setup::Setup,
    theme::Theme,
};
use ostrobar_protocol::{
    message::{Place, Surroundings, ToPill},
    view::{Part, View},
};
use serde_json::Value as Json;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    io,
    rc::Rc,
};

pub struct App {
    app: gtk::Application,
    display: gdk::Display,
    css: gtk::CssProvider,
    setup: RefCell<Setup>,
    hub: RefCell<Hub>,
    /// By screen and edge.
    windows: RefCell<HashMap<(String, Edge), BarWindow>>,
    wanted: RefCell<BTreeMap<String, Instances>>,
    tabs: RefCell<HashMap<String, Views>>,
    watch: RefCell<Watch>,
}

/// What a pill shows, by place.
type Views = HashMap<Place, View>;

impl App {
    pub fn start(app: &gtk::Application, folders: Folders) -> Option<Rc<Self>> {
        let display = gdk::Display::default()?;
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let (hub, said) = Hub::new(folders.clone());
        let this = Rc::new(Self {
            app: app.clone(),
            display,
            css,
            setup: RefCell::new(Setup::read(folders)),
            hub: RefCell::new(hub),
            windows: RefCell::default(),
            wanted: RefCell::default(),
            tabs: RefCell::default(),
            watch: RefCell::default(),
        });
        // (kept while no screen is on: the application ends with its last window otherwise)
        let hold = app.hold();
        app.connect_shutdown({
            let (this, hold) = (this.clone(), RefCell::new(Some(hold)));
            move |_| {
                this.hub.borrow_mut().stop_all();
                hold.take();
            }
        });
        glib::spawn_future_local({
            let this = this.clone();
            async move {
                while let Ok(first) = said.recv().await {
                    // all that's waiting at once: only the newest of each is drawn
                    let mut all = vec![first];
                    while let Ok(next) = said.try_recv() {
                        all.push(next);
                    }
                    this.heard(all);
                }
            }
        });
        let again: Rc<dyn Fn()> = Rc::new({
            let this = Rc::downgrade(&this);
            move || {
                let this = this.clone();
                glib::idle_add_local_once(move || {
                    if let Some(this) = this.upgrade() {
                        this.rebuild();
                    }
                });
            }
        });
        let monitors = this.display.monitors();
        // (a new screen's name comes after it)
        let follow = {
            let again = again.clone();
            move |monitors: &gio::ListModel, at: u32, count: u32| {
                for monitor in
                    (at..at + count).filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
                {
                    let again = again.clone();
                    monitor.connect_connector_notify(move |_| again());
                }
            }
        };
        follow(&monitors, 0, monitors.n_items());
        monitors.connect_items_changed(move |monitors, at, _, added| {
            follow(monitors, at, added);
            again();
        });
        this.setup_read();
        Some(this)
    }

    /// The files were read: everything that comes from them.
    fn setup_read(self: &Rc<Self>) {
        {
            let setup = self.setup.borrow();
            for problem in &setup.problems {
                let line = problem.line.map(|l| format!(":{l}")).unwrap_or_default();
                log::warn!("{} ({}{line})", setup.language.problem(problem), problem.file.display());
            }
            if let Err(e) = keep(&setup) {
                log::warn!("the config can't be kept for a start with a broken one: {e}");
            }
            self.css.load_from_string(&style::css(&setup.theme));
            let changed: Rc<dyn Fn()> = Rc::new({
                let this = Rc::downgrade(self);
                move || {
                    if let Some(this) = this.upgrade() {
                        this.setup.borrow_mut().again();
                        this.setup_read();
                    }
                }
            });
            self.watch.borrow_mut().set(setup.files(), &changed);
        }
        self.rebuild();
    }

    /// Every screen's bars as the config has them now.
    fn rebuild(self: &Rc<Self>) {
        let setup = self.setup.borrow();
        let monitors = self.display.monitors();
        let screens: Vec<_> = (0..monitors.n_items())
            .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
            .filter_map(|m| Some((m.connector()?.to_string(), m)))
            .map(|(name, monitor)| (setup.config.bars(&name), name, monitor))
            .collect();

        self.windows.borrow_mut().retain(|(name, edge), bar| {
            let stays = screens.iter().any(|(bars, n, monitor)| {
                n == name && *monitor == bar.monitor && bars.iter().any(|b| b.edge == *edge)
            });
            if !stays {
                bar.window.destroy();
            }
            stays
        });
        let wanted = pills::wanted(screens.iter().flat_map(|(bars, ..)| bars));
        self.hub.borrow_mut().set(&wanted, &surroundings(&setup));
        self.tabs.borrow_mut().retain(|pill, views| {
            let instances = wanted.get(pill);
            views.retain(|place, _| instances.is_some_and(|i| i.contains_key(&place.instance)));
            instances.is_some()
        });
        self.wanted.replace(wanted);

        let theme = Rc::new(setup.theme.clone());
        for (bars, name, monitor) in &screens {
            for bar in bars {
                let mut windows = self.windows.borrow_mut();
                let window = windows
                    .entry((name.clone(), bar.edge))
                    .or_insert_with(|| BarWindow::new(&self.app, monitor, bar.edge));
                let thickness = window.thickness(&theme, bar.wide);
                window.set_thickness(thickness);
                window.rail.set(self.rows(name, bar, &theme), theme.clone(), thickness);
                window.window.present();
            }
        }
    }

    fn rows(self: &Rc<Self>, screen: &str, bar: &Bar, theme: &Rc<Theme>) -> [Vec<TabBox>; 3] {
        let (hub, wanted) = (self.hub.borrow(), self.wanted.borrow());
        let boxed = |b: &PillBox| {
            let tabs = b.pills.iter().map(|pill| {
                let found = hub.found(&pill.name);
                let side = bar.edge.is_side().then(|| Side {
                    characters: if bar.wide { 4 } else { 2 },
                    text: found.is_some_and(|f| f.side_text(&pill.settings)),
                });
                let instance = wanted.get(&pill.name).and_then(|i| pills::instance(i, &pill.settings));
                let place =
                    Place { instance: instance.unwrap_or(&pill.name).into(), screen: Some(screen.into()) };
                let look = Look { theme: theme.clone(), side };
                let tab = Tab::new(&pill.name, &place.instance.clone(), pill.anchor, look, {
                    let (this, name) = (Rc::downgrade(self), pill.name.clone());
                    move |button| {
                        if let Some(this) = this.upgrade() {
                            this.hub.borrow().tell(&name, ToPill::Click { place: place.clone(), button });
                        }
                    }
                });
                self.draw(&tab, screen, found.is_some());
                tab
            });
            TabBox { anchor: b.anchor, tabs: tabs.collect() }
        };
        [&bar.start, &bar.center, &bar.end].map(|row| row.iter().map(boxed).collect())
    }

    /// A tab as its pill has it: this screen's own, else the one for every screen.
    fn draw(&self, tab: &Tab, screen: &str, runs: bool) {
        if !runs {
            return tab.nothing();
        }
        let tabs = self.tabs.borrow();
        let views = tabs.get(&tab.pill);
        let at = |screen: Option<&str>| {
            views?.get(&Place { instance: tab.instance.clone(), screen: screen.map(Into::into) })
        };
        tab.show(at(Some(screen)).or_else(|| at(None)));
    }

    fn heard(&self, all: Vec<Said>) {
        let mut changed = Vec::new();
        for said in all {
            if !self.hub.borrow().counts(&said) {
                continue;
            }
            match said.what {
                What::Shows(place, Part::Tab, view) => {
                    self.tabs.borrow_mut().entry(said.pill.clone()).or_default().insert(place, *view);
                }
                // (cards: not yet)
                What::Shows(..) => continue,
                What::Hides(place) => {
                    self.tabs.borrow_mut().entry(said.pill.clone()).or_default().remove(&place);
                }
                What::Ended(how) => {
                    log::warn!("{}: ended ({how})", said.pill);
                    self.hub.borrow_mut().ended(&said.pill);
                    self.tabs.borrow_mut().remove(&said.pill);
                }
            }
            if !changed.contains(&said.pill) {
                changed.push(said.pill);
            }
        }
        for ((screen, _), bar) in self.windows.borrow().iter() {
            bar.rail.for_tabs(|tab| {
                if changed.contains(&tab.pill) {
                    let runs = self.hub.borrow().found(&tab.pill).is_some();
                    self.draw(tab, screen, runs);
                }
            });
        }
    }
}

/// What every pill is told of the setup.
fn surroundings(setup: &Setup) -> Surroundings {
    let object =
        |key: &str| setup.config.data().get(key).and_then(Json::as_object).cloned().unwrap_or_default();
    Surroundings {
        language: setup.language.code.clone(),
        date_time: object("dateTime"),
        units: object("units"),
        theme: setup.theme.name.clone(),
        light: setup.theme.light,
        reduce_motion: setup.theme.reduce_motion,
        colors: setup.theme.hexes(),
    }
}

/// The user's config as it works now, for a start with a broken one.
fn keep(setup: &Setup) -> io::Result<()> {
    let Some(text) = setup.to_keep() else { return Ok(()) };
    let path = setup.folders.last_good_config();
    std::fs::create_dir_all(&setup.folders.state)?;
    // (whole or not at all)
    let new = path.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, path)
}
