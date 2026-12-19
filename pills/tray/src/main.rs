//! The apps' tray icons, a tab each. Left click: what the app does; middle: its second action; right: its menu, in the
//! bar's own card.

mod host;
mod menu;
mod watcher;

use host::{Ask, Host, Item};
use menu::Entry;
use ostrobar_pill::{
    Bar, Next, Settings, Tabs,
    parts::{column, line, scroll},
    words,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{Place, PointerButton, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use std::{collections::BTreeMap, io};

/// How many rows of a menu show before it scrolls.
const ROWS: u16 = 24;
/// No more tabs are taken.
const TABS: usize = 64;

struct Tray {
    host: Host,
    surroundings: Surroundings,
    /// Each entry's hidden icons.
    entries: BTreeMap<String, Vec<String>>,
    items: Vec<Item>,
    /// The menu that's open: its icon, and the submenus gone into.
    open: Option<(u64, Vec<i32>)>,
    tabs: Tabs,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let mut pill = Tray {
        host: Host::start(waker),
        surroundings: Surroundings::default(),
        entries: BTreeMap::new(),
        items: Vec::new(),
        open: None,
        tabs: Tabs::default(),
    };
    loop {
        match bar.next_by(None)? {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(items) = pill.host.take() {
                    pill.items = items;
                    pill.show(&bar)?;
                }
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.surroundings = surroundings;
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Settings { instances } => {
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.surroundings = surroundings;
                    pill.show(&bar)?;
                }
                ToPill::Click { place, button } => pill.clicked(&bar, place, button)?,
                ToPill::Opened { place, part: Part::Full, .. } => {
                    if let Some(number) = number(&place) {
                        pill.open = Some((number, Vec::new()));
                        pill.host.ask(number, Ask::Opened(0));
                    }
                }
                ToPill::Closed { place, .. } => {
                    if let Some((number, _)) = pill.open.take_if(|(open, _)| number(&place) == Some(*open)) {
                        pill.host.ask(number, Ask::Closed(0));
                        pill.show(&bar)?;
                    }
                }
                ToPill::Action { place, action, .. } => pill.act(&bar, place, &action)?,
                ToPill::Key { place, action, .. } if action == "tray.back" => {
                    pill.act(&bar, place, "back")?
                }
                _ => {}
            },
        }
    }
}

/// The icon whose tab it is.
fn number(place: &Place) -> Option<u64> {
    place.tab.as_ref()?.parse().ok()
}

impl Tray {
    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let hidden = |settings: &Settings| {
            let ids = settings.get("hiddenIds").and_then(|ids| ids.as_array()).into_iter().flatten();
            ids.filter_map(|id| id.as_str().map(Into::into)).collect()
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), hidden(settings))).collect();
        self.tabs.retain(|name| instances.contains_key(name));
    }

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
            // (the keyboard's, on one without a menu)
            PointerButton::Left => self.host.ask(item.number, Ask::Activate),
        }
        Ok(())
    }

    fn act(&mut self, bar: &Bar, place: Place, action: &str) -> io::Result<()> {
        let Some(number) = number(&place) else { return Ok(()) };
        if action == "activate" {
            self.host.ask(number, Ask::Activate);
            return Ok(());
        }
        let Some((_, path)) = self.open.as_mut().filter(|(open, _)| *open == number) else { return Ok(()) };
        if action == "back" {
            if let Some(left) = path.pop() {
                self.host.ask(number, Ask::Closed(left));
            }
            return self.show(bar);
        }
        let menu = self.items.iter().find(|item| item.number == number).and_then(|item| item.menu.as_ref());
        let shown = menu.and_then(|menu| menu.follow(path).pop());
        let chosen = shown.and_then(|shown| shown.entries.iter().find(|e| action == row_id(e)));
        match chosen {
            Some(entry) if entry.opens => {
                path.push(entry.id);
                self.host.ask(number, Ask::Opened(entry.id));
                self.show(bar)
            }
            Some(entry) => {
                self.host.ask(number, Ask::Chosen(entry.id));
                // (a switch opens no window: the keyboard stays on the bar)
                if entry.on.is_some() { bar.close(&place) } else { bar.close_for_window(&place) }
            }
            None => Ok(()),
        }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        // (a submenu may have gone meanwhile)
        if let Some((open, path)) = &mut self.open {
            let menu =
                self.items.iter().find(|item| item.number == *open).and_then(|item| item.menu.as_ref());
            path.truncate(menu.map_or(0, |menu| menu.follow(path).len() - 1));
        }
        let back = words(&self.surroundings).t("back", &[]);
        for (instance, hidden) in &self.entries {
            let shown = self.items.iter().filter(|item| !hidden.contains(&item.id)).take(TABS);
            let one = |item: &Item| {
                let open = self.open.as_ref().filter(|(open, _)| *open == item.number);
                let path = open.map_or(&[][..], |(_, path)| path);
                let card = item.menu.as_ref().map(|menu| card(item, &menu.follow(path), &back));
                (item.number.to_string(), tab(item, self.surroundings.light), None, card)
            };
            self.tabs.show(bar, instance, shown.map(one).collect())?;
        }
        Ok(())
    }
}

fn tab(item: &Item, light: bool) -> View {
    let mut root: Node =
        Kind::AppIcon { app: item.icon.clone(), size: TextSize::Body, faint: item.passive }.into();
    // (the icons are drawn for the system's icon theme, light ones for a dark one: a darker ground makes them visible)
    if light {
        let ground = Some(Color::theme("textFaint"));
        let framed = Kind::Frame { color: ground, padding: 0.5, child: Box::new(root) };
        // (in a line: as high as it is, not as the bar)
        root = line(0.0, vec![framed.into()]);
    }
    if !(item.only_menu && item.menu.is_some()) {
        root = Node::from(Kind::Press { action: "activate".into(), aside: None, child: Box::new(root) })
            .spoken(item.name.clone());
    }
    View { root, name: item.name.clone(), width: CardWidth::XS, style: Style::Card, focus: None }
}

fn row_id(entry: &Entry) -> String {
    format!("entry:{}", entry.id)
}

/// A menu, or the submenu that's been gone into: the last of `way`.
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
    View { root, name, width: CardWidth::XS, style: Style::Card, focus: None }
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
