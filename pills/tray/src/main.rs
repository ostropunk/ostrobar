//! Shows the apps' tray icons, each on a tab of its own. A left click does what the app decides, a middle
//! click does the app's second action, and a right click opens the app's menu in one of the bar's cards.

mod host;
mod menu;
mod watcher;

use host::{Ask, Host, Item};
use menu::Entry;
use ostrobar_pill::{
    Bar, Program, SentTabs, Settings, Start, list_setting, load_texts,
    parts::{column, line, scroll, view},
    run,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{Place, PointerButton, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// The greatest height of a menu before it scrolls, in rows of text.
const ROWS: u16 = 24;
/// The most icons that are shown.
const TABS: usize = 64;

struct Tray {
    host: Host,
    /// The word "Back", which leads out of a submenu.
    back: String,
    /// The theme has a light background.
    light: bool,
    /// The ids of the icons that each entry hides.
    entries: BTreeMap<String, Vec<String>>,
    items: Vec<Item>,
    /// The menu that is open: the number of its icon, and the ids of the submenus that the user has gone
    /// into.
    open: Option<(u64, Vec<i32>)>,
    tabs: SentTabs,
}

fn main() -> ExitCode {
    run::<Tray>()
}

impl Program for Tray {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            host: Host::start(waker),
            back: load_texts(&surroundings).t("back", &[]),
            light: surroundings.light,
            entries: hidden(&instances),
            items: Vec::new(),
            open: None,
            tabs: SentTabs::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = hidden(&instances);
                self.tabs.retain(|name| instances.contains_key(name));
            }
            ToPill::Surroundings { surroundings } => {
                (self.back, self.light) = (load_texts(&surroundings).t("back", &[]), surroundings.light);
            }
            ToPill::Click { place, button } => self.clicked(bar, place, button)?,
            ToPill::Opened { place, part: Part::Full, .. } => {
                if let Some(number) = number(&place) {
                    self.open = Some((number, Vec::new()));
                    self.host.ask(number, Ask::Opened(0));
                }
            }
            ToPill::Closed { place, .. } => {
                if let Some((number, _)) = self.open.take_if(|(open, _)| number(&place) == Some(*open)) {
                    self.host.ask(number, Ask::Closed(0));
                }
            }
            ToPill::Action { place, action, .. } => self.act(bar, &place, &action)?,
            ToPill::Key { place, action, .. } if action == "tray.back" => self.act(bar, &place, "back")?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(items) = self.host.take() {
            self.items = items;
        }
        self.show(bar)
    }
}

fn hidden(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Vec<String>> {
    let hidden = |settings| list_setting(settings, "hiddenIds").map(Into::into).collect();
    instances.iter().map(|(name, settings)| (name.clone(), hidden(settings))).collect()
}

/// Returns the number of the icon that the tab shows.
fn number(place: &Place) -> Option<u64> {
    place.tab.as_ref()?.parse().ok()
}

impl Tray {
    fn clicked(&self, bar: &Bar, place: Place, button: PointerButton) -> io::Result<()> {
        let Some(item) = self.items.iter().find(|item| Some(item.number) == number(&place)) else {
            return Ok(());
        };
        match button {
            PointerButton::Middle => self.host.ask(item.number, Ask::Second),
            PointerButton::Right if item.menu.is_none() => {}
            PointerButton::Right if self.open.as_ref().is_some_and(|(open, _)| *open == item.number) => {
                bar.close(&place)?;
            }
            PointerButton::Right => bar.open(place, Part::Full)?,
            // This comes from the keyboard, on a tab without a menu.
            PointerButton::Left => self.host.ask(item.number, Ask::Activate),
        }
        Ok(())
    }

    fn act(&mut self, bar: &Bar, place: &Place, action: &str) -> io::Result<()> {
        let Some(number) = number(place) else { return Ok(()) };
        if action == "activate" {
            self.host.ask(number, Ask::Activate);
            return Ok(());
        }
        let Some((_, path)) = self.open.as_mut().filter(|(open, _)| *open == number) else { return Ok(()) };
        if action == "back" {
            if let Some(left) = path.pop() {
                self.host.ask(number, Ask::Closed(left));
            }
            return Ok(());
        }
        let menu = self.items.iter().find(|item| item.number == number).and_then(|item| item.menu.as_ref());
        let shown = menu.and_then(|menu| menu.follow(path).pop());
        let chosen = shown.and_then(|shown| shown.entries.iter().find(|e| action == row_id(e)));
        match chosen {
            Some(entry) if entry.opens => {
                path.push(entry.id);
                self.host.ask(number, Ask::Opened(entry.id));
                Ok(())
            }
            Some(entry) => {
                self.host.ask(number, Ask::Chosen(entry.id));
                // Turning something on or off doesn't open a window, so the bar keeps the keyboard focus.
                if entry.on.is_some() { bar.close(place) } else { bar.close_for_window(place) }
            }
            None => Ok(()),
        }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        // The app may have removed the submenu in the meantime.
        if let Some((open, path)) = &mut self.open {
            let menu =
                self.items.iter().find(|item| item.number == *open).and_then(|item| item.menu.as_ref());
            path.truncate(menu.map_or(0, |menu| menu.follow(path).len() - 1));
        }
        for (instance, hidden) in &self.entries {
            let shown = self.items.iter().filter(|item| !hidden.contains(&item.id)).take(TABS);
            let one = |item: &Item| {
                let open = self.open.as_ref().filter(|(open, _)| *open == item.number);
                let path = open.map_or(&[][..], |(_, path)| path);
                let card = item.menu.as_ref().map(|menu| card(item, &menu.follow(path), &self.back));
                (item.number.to_string(), tab(item, self.light), None, card)
            };
            self.tabs.show(bar, instance, shown.map(one).collect())?;
        }
        Ok(())
    }
}

fn tab(item: &Item, light: bool) -> View {
    let mut root: Node =
        Kind::AppIcon { app: item.icon.clone(), size: TextSize::Body, faint: item.passive }.into();
    // Tray icons are drawn for the system's icon theme, and light icons are common because many themes are
    // dark. On a light bar they need a darker background to be visible.
    if light {
        let ground = Some(Color::theme("textFaint"));
        let framed = Kind::Frame { color: ground, padding: 0.5, child: Box::new(root) };
        // Inside a line, the frame is only as high as the icon. Otherwise it would be as high as the bar.
        root = line(0.0, vec![framed.into()]);
    }
    if !(item.only_menu && item.menu.is_some()) {
        root = Node::from(Kind::Press { action: "activate".into(), aside: None, child: Box::new(root) })
            .spoken(item.name.clone());
    }
    view(root, item.name.clone(), CardWidth::XS)
}

fn row_id(entry: &Entry) -> String {
    format!("entry:{}", entry.id)
}

/// Builds the card with a menu. `way` leads from the whole menu to the submenu that is open, so the last one
/// is shown.
fn card(item: &Item, way: &[&Entry], back: &str) -> View {
    let mut rows = Vec::new();
    if way.len() > 1 {
        rows.push(row(back, "chevronLeft", "", "textDim", Some("back")).id("back"));
    }
    rows.extend(way.last().into_iter().flat_map(|menu| &menu.entries).map(entry));
    let root = scroll(ROWS, column(0.0, rows));
    let depth = way.iter().skip(1).map(|e| e.id.to_string()).collect::<Vec<_>>().join(" ");
    let mut root = root.id(format!("menu {depth}"));
    let mut name = item.name.clone();
    if let [_, .., last] = way {
        root = root.back("back");
        name.clone_from(&last.label);
    }
    view(root, name, CardWidth::XS)
}

fn row(label: &str, icon: &str, app: &str, color: &str, action: Option<&str>) -> Node {
    Kind::Row {
        label: label.into(),
        value: String::new(),
        icon: icon.into(),
        app: app.into(),
        color: Some(Color::theme(color)),
        action: action.map(Into::into),
    }
    .into()
}

fn entry(entry: &Entry) -> Node {
    let id = row_id(entry);
    if entry.separator {
        return Node::from(Kind::Separator).id(id);
    }
    if !entry.enabled {
        return row(&entry.label, "", &entry.icon, "textFaint", None).id(id);
    }
    if let Some(on) = entry.on {
        let toggle = Kind::Toggle { label: entry.label.clone(), icon: String::new(), on, action: id.clone() };
        return Node::from(toggle).id(id);
    }
    let mut node = row(&entry.label, "", &entry.icon, "text", Some(&id));
    if let (true, Kind::Row { value, .. }) = (entry.opens, &mut node.kind) {
        *value = "›".into();
        node = node.spoken(entry.label.clone());
    }
    node.id(id)
}
