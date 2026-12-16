//! Puts it together: the user's setup, a window for each bar, and what the pills show in them.

use crate::{
    compositor::{self, Compositor},
    hub::{Hub, LEAVES, Said, State, What},
    nodes::{Look, Side},
    own,
    rail::{Manner, Shared, TabBox},
    style,
    tab::{Cards, Tab, Use},
    watch::Watch,
    window::BarWindow,
};
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    card::Grow,
    folders::Folders,
    layout::{Bar, Edge, PillBox},
    pills::{self, Instances, Missing},
    problem::{Problem, Say},
    setup::Setup,
    theme::Theme,
};
use ostrobar_protocol::{
    message::{Place, Surroundings, ToPill},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    io,
    rc::Rc,
    time::Duration,
};

/// How often the pills are asked whether they're there. (One that's used is asked then.)
const ASKED_EVERY: u32 = 60;
/// How long one may take to answer before that's shown, and how much longer before it's started again.
const PATIENCE: Duration = Duration::from_secs(5);
const MORE_PATIENCE: Duration = Duration::from_secs(10);
/// Between one drawing of what the pills say and the next: however much they say, no more often than a
/// screen shows it.
const FRAME: Duration = Duration::from_millis(16);
/// What can be asked of it from outside, as `<part>.<command>`.
pub const COMMANDS: [&str; 1] = ["bar.nav"];
/// The ⚠ box's pill, as the QML bar calls it.
const CHECK: &str = "configCheck";

pub struct App {
    app: gtk::Application,
    display: gdk::Display,
    css: gtk::CssProvider,
    setup: RefCell<Setup>,
    hub: RefCell<Hub>,
    /// By screen and edge.
    windows: RefCell<HashMap<(String, Edge), BarWindow>>,
    wanted: RefCell<BTreeMap<String, Instances>>,
    /// By the unit that shows them ([`Said::unit`]).
    tabs: RefCell<HashMap<String, Views>>,
    problems: RefCell<Vec<Problem>>,
    watch: RefCell<Watch>,
    shared: Rc<Shared>,
    compositor: Box<dyn Compositor>,
}

/// What a pill shows.
#[derive(Default)]
struct Views {
    run: u64,
    at: HashMap<(Place, Part), View>,
    /// Why the last thing it said couldn't be shown.
    refused: Option<String>,
}

impl App {
    pub fn start(app: &gtk::Application, folders: Folders) -> Option<Rc<Self>> {
        let display = gdk::Display::default()?;
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let (hub, said, ends) = Hub::new(folders.clone());
        let this = Rc::new(Self {
            app: app.clone(),
            display,
            css,
            setup: RefCell::new(Setup::read(folders)),
            hub: RefCell::new(hub),
            windows: RefCell::default(),
            wanted: RefCell::default(),
            tabs: RefCell::default(),
            problems: RefCell::default(),
            watch: RefCell::default(),
            shared: Rc::default(),
            compositor: compositor::current(),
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
                    glib::timeout_future(FRAME).await;
                }
            }
        });
        glib::spawn_future_local({
            let this = this.clone();
            async move {
                while let Ok((run, status)) = ends.recv().await {
                    let ended = this.hub.borrow_mut().ended(run, status);
                    let Some(ended) = ended else { continue };
                    this.redraw(&ended.unit);
                    if let Some(pause) = ended.again {
                        let this = this.clone();
                        glib::timeout_add_local_once(pause, move || {
                            this.hub.borrow_mut().again(&ended.unit);
                            this.redraw(&ended.unit);
                        });
                    }
                }
            }
        });
        glib::timeout_add_seconds_local(ASKED_EVERY, {
            let this = Rc::downgrade(&this);
            move || {
                let Some(this) = this.upgrade() else { return glib::ControlFlow::Break };
                this.ask(None);
                glib::ControlFlow::Continue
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
                    let (named, sized) = (again.clone(), again.clone());
                    monitor.connect_connector_notify(move |_| named());
                    monitor.connect_geometry_notify(move |_| sized());
                }
            }
        };
        follow(&monitors, 0, monitors.n_items());
        monitors.connect_items_changed(move |monitors, at, _, added| {
            follow(monitors, at, added);
            again();
        });
        for name in COMMANDS {
            let action = gio::SimpleAction::new(name, None);
            let this = Rc::downgrade(&this);
            action.connect_activate(move |_, _| {
                if let Some(this) = this.upgrade() {
                    this.command(name);
                }
            });
            app.add_action(&action);
        }
        this.setup_read();
        Some(this)
    }

    /// The files were read: everything that comes from them.
    fn setup_read(self: &Rc<Self>) {
        {
            let setup = self.setup.borrow();
            if let Err(e) = keep(&setup) {
                log::warn!("the config can't be kept for a start with a broken one: {e}");
            }
            self.css.load_from_string(&style::css(&setup.theme));
        }
        self.rebuild();
    }

    /// Follows every file the bar is made from: the setup's and the pills'.
    fn follow(self: &Rc<Self>, setup: &Setup) {
        let changed: Rc<dyn Fn()> = Rc::new({
            let this = Rc::downgrade(self);
            move || {
                if let Some(this) = this.upgrade() {
                    this.setup.borrow_mut().again();
                    this.setup_read();
                }
            }
        });
        let mut files = setup.files();
        files.extend(self.wanted.borrow().keys().flat_map(|p| pills::Found::files(&setup.folders, p)));
        self.watch.borrow_mut().set(files, &changed);
    }

    fn command(&self, name: &str) {
        match name {
            "bar.nav" => self.nav(),
            _ => log::warn!("no command \"{name}\""),
        }
    }

    /// The keyboard to the bar of the screen the user is on (its first, when there are more), or back.
    fn nav(&self) {
        let windows = self.windows.borrow();
        let mut rails: Vec<_> = windows.iter().map(|((screen, _), bar)| (screen, &bar.rail)).collect();
        rails.sort_by_key(|(screen, _)| screen.as_str());
        let here = self.compositor.focused_screen();
        let there = rails.iter().find(|(_, rail)| rail.holds());
        let first = there
            .or_else(|| rails.iter().find(|(screen, _)| Some(*screen) == here.as_ref()))
            .or(rails.first());
        if let Some((_, rail)) = first {
            let rail =
                if rail.holds() { (*rail).clone() } else { rail.beside().first().unwrap_or(rail).clone() };
            drop(windows);
            rail.toggle_nav();
        }
    }

    /// Asks a pill, or all, whether they're there, and sees to those that don't answer.
    fn ask(self: &Rc<Self>, only: Option<&str>) {
        let Some(request) = self.hub.borrow_mut().ping(only) else { return };
        let this = self.clone();
        glib::timeout_add_local_once(PATIENCE, move || {
            let silent = this.hub.borrow_mut().silent(request);
            if silent.is_empty() {
                return;
            }
            silent.iter().for_each(|unit| this.redraw(unit));
            glib::timeout_add_local_once(MORE_PATIENCE, move || this.hub.borrow_mut().give_up(request));
        });
    }

    /// What's wrong, for the ⚠ box: in the user's files, and the pills that aren't there.
    fn find_problems(&self, setup: &Setup) {
        let mut problems = setup.problems.clone();
        let file = setup.config.path();
        problems.extend(
            self.hub
                .borrow()
                .missing()
                .iter()
                .filter_map(|(pill, why)| why.problem(pill, file.to_path_buf())),
        );
        if *self.problems.borrow() != problems {
            for problem in &problems {
                let line = problem.line.map(|l| format!(":{l}")).unwrap_or_default();
                log::warn!("{} ({}{line})", setup.language.problem(problem), problem.file.display());
            }
            self.problems.replace(problems);
        }
    }

    /// Something was done with a pill. One that stopped has only the bar's own card.
    fn used(self: &Rc<Self>, pill: &str, place: &Place, what: Use) {
        let unit =
            self.hub.borrow().unit(pill, &place.instance).map(|(unit, state)| (unit.to_owned(), state));
        match unit {
            Some((unit, State::Waits | State::Stopped)) => {
                if matches!(what, Use::Action(..)) {
                    self.hub.borrow_mut().restart(&unit);
                    self.redraw(&unit);
                }
            }
            Some((unit, _)) => {
                let place = place.clone();
                if let Use::Key(key) = &what {
                    let hub = self.hub.borrow();
                    if let Some(action) = self.setup.borrow().keys.of_pill(pill, hub.keys(pill), key) {
                        hub.tell(&unit, ToPill::Key { place, action });
                    }
                    return;
                }
                let asks = !matches!(what, Use::Prepare | Use::Closed);
                let message = match what {
                    Use::Click(button) => ToPill::Click { place, button },
                    Use::Prepare => ToPill::Prepare { place },
                    Use::Opened(part) => ToPill::Opened { place, part },
                    Use::Closed => ToPill::Closed { place },
                    Use::Action(action, value) => ToPill::Action { place, action, value },
                    Use::Key(_) => return,
                };
                self.hub.borrow().tell(&unit, message);
                if asks {
                    self.ask(Some(&unit));
                }
            }
            None => {}
        }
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
        let leaving = self.hub.borrow().leaving();
        if !leaving.is_empty() {
            let this = self.clone();
            glib::timeout_add_local_once(LEAVES, move || this.hub.borrow_mut().leave(&leaving));
        }
        self.tabs.borrow_mut().retain(|unit, views| {
            // (by instance: a unit is a pill, or one instance of it)
            let there = |instance: &str| wanted.values().any(|i| i.contains_key(instance));
            views.at.retain(|(place, _), _| there(&place.instance));
            there(unit)
        });
        self.wanted.replace(wanted);
        self.find_problems(&setup);
        self.follow(&setup);

        let theme = Rc::new(setup.theme.clone());
        let keys = Rc::new(setup.keys.clone());
        for (bars, name, monitor) in &screens {
            for (i, bar) in bars.iter().enumerate() {
                let mut windows = self.windows.borrow_mut();
                let window = windows
                    .entry((name.clone(), bar.edge))
                    .or_insert_with(|| BarWindow::new(&self.app, monitor, bar.edge, self.shared.clone()));
                let thickness = window.thickness(&theme, bar.wide);
                window.set_thickness(thickness);
                let mut rows = self.rows(name, bar, &theme);
                // what's wrong is on every screen, at the start of its first bar's end
                if i == 0 && !self.problems.borrow().is_empty() {
                    rows[2].insert(0, self.check(bar, &theme, &setup));
                }
                let screen = monitor.geometry();
                let manner = Manner {
                    theme: theme.clone(),
                    hover: setup.config.is_on("hoverPeek"),
                    twelve: setup.config.get("dateTime", "clock").and_then(Json::as_str) == Some("12h"),
                    screen: (screen.width(), screen.height()),
                    screen_name: name.clone(),
                    keys: keys.clone(),
                    keyboard_peek: setup.config.is_on("keyboardPeek"),
                    start: setup.config.text("keyboardStart").into(),
                };
                window.rail.set(rows, manner, thickness);
                window.window.present();
            }
        }
    }

    fn rows(self: &Rc<Self>, screen: &str, bar: &Bar, theme: &Rc<Theme>) -> [Vec<TabBox>; 3] {
        let (hub, wanted) = (self.hub.borrow(), self.wanted.borrow());
        let boxed = |b: &PillBox| {
            let tabs = b.pills.iter().map(|pill| {
                let look = look(bar, theme, hub.side_text(&pill.name, &pill.settings));
                let instance = wanted.get(&pill.name).and_then(|i| pills::instance(i, &pill.settings));
                let place =
                    Place { instance: instance.unwrap_or(&pill.name).into(), screen: Some(screen.into()) };
                let tab = Tab::new(&pill.name, &place.instance.clone(), pill.anchor, look, {
                    let (this, name) = (Rc::downgrade(self), pill.name.clone());
                    move |what| {
                        if let Some(this) = this.upgrade() {
                            this.used(&name, &place, what);
                        }
                    }
                });
                self.draw(&tab, screen);
                tab
            });
            TabBox { anchor: b.anchor, grow: b.grow.as_deref().and_then(Grow::named), tabs: tabs.collect() }
        };
        [&bar.start, &bar.center, &bar.end].map(|row| row.iter().map(boxed).collect())
    }

    /// The ⚠ box.
    fn check(&self, bar: &Bar, theme: &Rc<Theme>, setup: &Setup) -> TabBox {
        let problems = self.problems.borrow();
        let file = setup.config.path().to_path_buf();
        let tab = Tab::new(CHECK, CHECK, false, look(bar, theme, true), move |what| {
            if matches!(what, Use::Action(..)) {
                open_file(&file);
            }
        });
        tab.cards.borrow_mut().peek = Some(own::problems(&problems, setup));
        let said: Vec<_> = problems.iter().map(|p| setup.language.problem(p)).collect();
        let said = format!("{}: {}", setup.language.t("config_problems", &[]), said.join(". "));
        tab.problems(problems.len(), &said);
        TabBox { anchor: false, grow: None, tabs: vec![tab] }
    }

    /// A tab as its pill has it: this screen's own, else the one for every screen.
    fn draw(&self, tab: &Tab, screen: &str) {
        let hub = self.hub.borrow();
        let Some((unit, state)) = hub.unit(&tab.pill, &tab.instance) else {
            return match hub.missing().get(&tab.pill) {
                Some(Missing::ToCome) => tab.nothing(),
                // (left out: the ⚠ box says why)
                _ => tab.show(None, None),
            };
        };
        let (tabs, setup) = (self.tabs.borrow(), self.setup.borrow());
        let views = tabs.get(unit);
        let part = |part: Part| {
            let at = |screen: Option<&str>| {
                let place = Place { instance: tab.instance.clone(), screen: screen.map(Into::into) };
                views?.at.get(&(place, part))
            };
            at(Some(screen)).or_else(|| at(None))
        };
        let view = part(Part::Tab);
        let opens_as = hub.setting(&tab.pill, &tab.instance, "opensAs").and_then(Json::as_str);
        let mut cards = Cards {
            peek: part(Part::Peek).cloned(),
            full: part(Part::Full).cloned(),
            opens_as: match opens_as {
                Some("card") => Some(Style::Card),
                Some("panel") => Some(Style::Panel),
                _ => None,
            },
        };
        let name = view.map(|v| v.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(&tab.pill);
        let t = |key: &str, what: &'static str| setup.language.t(key, &[(what, Say::from(name))]);
        match state {
            State::Waits | State::Stopped => {
                let stopped = t("stopped", "type");
                tab.trouble(&stopped);
                cards = Cards {
                    peek: Some(own::stopped(&stopped, &hub.errors(unit), &setup)),
                    ..Cards::default()
                };
            }
            State::Silent if view.is_none() => tab.trouble(&t("not_answering", "type")),
            State::Silent => tab.show(view, Some(&t("not_answering", "type"))),
            State::Runs | State::Done => match views.and_then(|v| v.refused.as_deref()) {
                Some(why) if view.is_none() => {
                    let values = [("pill", Say::from(name)), ("error", Say::from(why))];
                    tab.trouble(&setup.language.t("problem.pill_not_made", &values));
                }
                _ => tab.show(view, None),
            },
        }
        tab.cards.replace(cards);
    }

    /// A pill's tabs, on every bar.
    fn redraw(&self, unit: &str) {
        for ((screen, _), bar) in self.windows.borrow().iter() {
            bar.rail.for_tabs(|tab| {
                let its = self.hub.borrow().unit(&tab.pill, &tab.instance).is_some_and(|(u, _)| u == unit);
                if its {
                    self.draw(tab, screen);
                    bar.rail.refresh(tab);
                }
            });
        }
    }

    fn heard(&self, all: Vec<Said>) {
        let mut changed = Vec::new();
        for said in all {
            if !self.hub.borrow().counts(&said) {
                continue;
            }
            if let What::Answers(request) = said.what {
                if self.hub.borrow_mut().answered(&said.unit, request) && !changed.contains(&said.unit) {
                    changed.push(said.unit);
                }
                continue;
            }
            // (an entry it doesn't have, or has no more)
            if let What::Shows(place, ..) | What::Hides(place) = &said.what
                && !self.hub.borrow().has(&said.unit, &place.instance)
            {
                log::info!("{}: \"{}\" isn't one of its instances", said.unit, place.instance);
                continue;
            }
            let mut tabs = self.tabs.borrow_mut();
            let views = tabs.entry(said.unit.clone()).or_default();
            if views.run != said.run {
                // (started again: what it showed before has been there until now)
                *views = Views { run: said.run, ..Views::default() };
            }
            match said.what {
                What::Shows(place, part, view) => {
                    if part == Part::Tab {
                        views.refused = None;
                    }
                    views.at.insert((place, part), *view);
                }
                What::Answers(_) => continue,
                What::Hides(place) => {
                    views.refused = None;
                    views.at.retain(|(at, part), _| *at != place || *part != Part::Tab);
                }
                What::Refused(why) => views.refused = Some(why),
            }
            if !changed.contains(&said.unit) {
                changed.push(said.unit);
            }
        }
        changed.iter().for_each(|unit| self.redraw(unit));
    }
}

fn look(bar: &Bar, theme: &Rc<Theme>, text: bool) -> Look {
    let side = bar.edge.is_side().then_some(Side { characters: if bar.wide { 4 } else { 2 }, text });
    Look { theme: theme.clone(), side }
}

/// In the user's own editor.
fn open_file(file: &std::path::Path) {
    let uri = gio::File::for_path(file).uri();
    if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE) {
        log::warn!("{}: can't be opened: {e}", file.display());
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
