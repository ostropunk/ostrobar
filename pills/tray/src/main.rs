//! Shows the apps' tray icons, each on a tab of its own. A left click does what the app decides, a middle
//! click does the app's second action, and a right click opens the app's menu in one of the bar's cards.

mod host;
mod menu;
mod watcher;

use host::{Host, Item, ItemAction};
use menu::MenuEntry;
use ostrobar_pill::{
    Bar, Program, SentTabs, Settings, Start,
    elements::{column, line, scrollable, view},
    list_setting, load_texts, run,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{Place, PointerButton, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// The greatest height of a menu before it scrolls, in rows of text.
const MAX_MENU_ROWS: u16 = 24;
/// The most icons that are shown.
const MAX_ICONS: usize = 64;

struct Tray {
    host: Host,
    /// The word "Back", which leads out of a submenu.
    back_text: String,
    /// The theme has a light background.
    is_light: bool,
    /// The ids of the icons that each entry hides.
    hidden_ids: BTreeMap<String, Vec<String>>,
    items: Vec<Item>,
    /// The menu that is open: the number of its icon, and the ids of the submenus that the user has gone
    /// into.
    open_menu: Option<(u64, Vec<i32>)>,
    tabs: SentTabs,
}

fn main() -> ExitCode {
    run::<Tray>()
}

impl Program for Tray {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            host: Host::start(waker),
            back_text: load_texts(&surroundings).t("back", &[]),
            is_light: surroundings.light,
            hidden_ids: read_hidden_ids(&instances),
            items: Vec::new(),
            open_menu: None,
            tabs: SentTabs::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.hidden_ids = read_hidden_ids(&instances);
                self.tabs.retain(|name| instances.contains_key(name));
            }
            ToPill::Surroundings { surroundings } => {
                (self.back_text, self.is_light) =
                    (load_texts(&surroundings).t("back", &[]), surroundings.light);
            }
            ToPill::Click { place, button } => self.handle_click(bar, place, button)?,
            ToPill::Opened { place, part: Part::Full, .. } => {
                if let Some(number) = item_number(&place) {
                    self.open_menu = Some((number, Vec::new()));
                    self.host.send_action(number, ItemAction::MenuOpened(0));
                }
            }
            ToPill::Closed { place, .. } => {
                if let Some((number, _)) =
                    self.open_menu.take_if(|(open_number, _)| item_number(&place) == Some(*open_number))
                {
                    self.host.send_action(number, ItemAction::MenuClosed(0));
                }
            }
            ToPill::Action { place, action, .. } => self.handle_action(bar, &place, &action)?,
            ToPill::Key { place, action, .. } if action == "tray.back" => {
                self.handle_action(bar, &place, "back")?
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(items) = self.host.take_latest() {
            self.items = items;
        }
        self.send_views(bar)
    }
}

fn read_hidden_ids(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Vec<String>> {
    let read_instance = |settings| list_setting(settings, "hiddenIds").map(Into::into).collect();
    instances.iter().map(|(name, settings)| (name.clone(), read_instance(settings))).collect()
}

/// Returns the number of the icon that the tab shows.
fn item_number(place: &Place) -> Option<u64> {
    place.tab.as_ref()?.parse().ok()
}

impl Tray {
    fn handle_click(&self, bar: &Bar, place: Place, button: PointerButton) -> io::Result<()> {
        let Some(item) = self.items.iter().find(|item| Some(item.number) == item_number(&place)) else {
            return Ok(());
        };
        match button {
            PointerButton::Middle => self.host.send_action(item.number, ItemAction::SecondaryActivate),
            PointerButton::Right if item.menu.is_none() => {}
            PointerButton::Right
                if self.open_menu.as_ref().is_some_and(|(open_number, _)| *open_number == item.number) =>
            {
                bar.close_card(&place)?;
            }
            PointerButton::Right => bar.open_card(place, Part::Full)?,
            // This comes from the keyboard, on a tab without a menu.
            PointerButton::Left => self.host.send_action(item.number, ItemAction::Activate),
        }
        Ok(())
    }

    fn handle_action(&mut self, bar: &Bar, place: &Place, action: &str) -> io::Result<()> {
        let Some(number) = item_number(place) else { return Ok(()) };
        if action == "activate" {
            self.host.send_action(number, ItemAction::Activate);
            return Ok(());
        }
        let Some((_, path)) = self.open_menu.as_mut().filter(|(open_number, _)| *open_number == number)
        else {
            return Ok(());
        };
        if action == "back" {
            if let Some(left_id) = path.pop() {
                self.host.send_action(number, ItemAction::MenuClosed(left_id));
            }
            return Ok(());
        }
        let menu = self.items.iter().find(|item| item.number == number).and_then(|item| item.menu.as_ref());
        let shown_menu = menu.and_then(|menu| menu.open_menus(path).pop());
        let chosen_entry = shown_menu.and_then(|menu| menu.entries.iter().find(|e| action == row_id(e)));
        match chosen_entry {
            Some(entry) if entry.opens_submenu => {
                path.push(entry.id);
                self.host.send_action(number, ItemAction::MenuOpened(entry.id));
                Ok(())
            }
            Some(entry) => {
                self.host.send_action(number, ItemAction::EntryChosen(entry.id));
                // Turning something on or off doesn't open a window, so the bar keeps the keyboard focus.
                if entry.toggle_state.is_some() {
                    bar.close_card(place)
                } else {
                    bar.close_card_for_window(place)
                }
            }
            None => Ok(()),
        }
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        // The app may have removed the submenu in the meantime.
        if let Some((open_number, path)) = &mut self.open_menu {
            let menu = self
                .items
                .iter()
                .find(|item| item.number == *open_number)
                .and_then(|item| item.menu.as_ref());
            path.truncate(menu.map_or(0, |menu| menu.open_menus(path).len() - 1));
        }
        for (instance, hidden) in &self.hidden_ids {
            let shown_items = self.items.iter().filter(|item| !hidden.contains(&item.id)).take(MAX_ICONS);
            let tab_and_card = |item: &Item| {
                let open_menu =
                    self.open_menu.as_ref().filter(|(open_number, _)| *open_number == item.number);
                let path = open_menu.map_or(&[][..], |(_, path)| path);
                let card = item.menu.as_ref().map(|menu| card(item, &menu.open_menus(path), &self.back_text));
                (item.number.to_string(), tab(item, self.is_light), None, card)
            };
            self.tabs.show(bar, instance, shown_items.map(tab_and_card).collect())?;
        }
        Ok(())
    }
}

fn tab(item: &Item, is_light: bool) -> View {
    let mut root: Node =
        Kind::AppIcon { app: item.icon.clone(), size: TextSize::Body, faint: item.is_passive }.into();
    // Tray icons are drawn for the system's icon theme, and light icons are common because many themes are
    // dark. On a light bar they need a darker background to be visible.
    if is_light {
        let background = Some(Color::theme("textFaint"));
        let frame = Kind::Frame { color: background, padding: 0.5, child: Box::new(root) };
        // Inside a line, the frame is only as high as the icon. Otherwise it would be as high as the bar.
        root = line(0.0, vec![frame.into()]);
    }
    if !(item.is_menu_only && item.menu.is_some()) {
        root = Node::from(Kind::Press { action: "activate".into(), aside: None, child: Box::new(root) })
            .spoken(item.name.clone());
    }
    view(root, item.name.clone(), CardWidth::XS)
}

fn row_id(entry: &MenuEntry) -> String {
    format!("entry:{}", entry.id)
}

/// Builds the card with a menu. `open_menus` leads from the whole menu to the submenu that is open, so the last one
/// is shown.
fn card(item: &Item, open_menus: &[&MenuEntry], back_text: &str) -> View {
    let mut rows = Vec::new();
    if open_menus.len() > 1 {
        rows.push(row(back_text, "chevronLeft", "", "textDim", Some("back")).id("back"));
    }
    rows.extend(open_menus.last().into_iter().flat_map(|menu| &menu.entries).map(entry_row));
    let root = scrollable(MAX_MENU_ROWS, column(0.0, rows));
    let depth = open_menus.iter().skip(1).map(|e| e.id.to_string()).collect::<Vec<_>>().join(" ");
    let mut root = root.id(format!("menu {depth}"));
    let mut name = item.name.clone();
    if let [_, .., last] = open_menus {
        root = root.on_escape("back");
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

fn entry_row(entry: &MenuEntry) -> Node {
    let id = row_id(entry);
    if entry.is_separator {
        return Node::from(Kind::Separator).id(id);
    }
    if !entry.is_enabled {
        return row(&entry.label, "", &entry.icon, "textFaint", None).id(id);
    }
    if let Some(is_on) = entry.toggle_state {
        let toggle =
            Kind::Toggle { label: entry.label.clone(), icon: String::new(), on: is_on, action: id.clone() };
        return Node::from(toggle).id(id);
    }
    let mut node = row(&entry.label, "", &entry.icon, "text", Some(&id));
    if let (true, Kind::Row { value, .. }) = (entry.opens_submenu, &mut node.kind) {
        *value = "›".into();
        node = node.spoken(entry.label.clone());
    }
    node.id(id)
}
