//! Follows the apps' tray icons on a thread of its own, and passes on what the user does with them. The apps
//! use the D-Bus interface `org.kde.StatusNotifierItem`.

use crate::{menu::MenuEntry, watcher};
use gio::{
    BusNameWatcherFlags, BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags,
    SignalSubscription, glib,
};
use glib::{Variant, VariantDict, prelude::*};
use ostrobar_pill::{TemporaryFolder, Waker, compositor::picture::Picture, keep_running};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

const ITEM_INTERFACE: &str = "org.kde.StatusNotifierItem";
const MENU_INTERFACE: &str = "com.canonical.dbusmenu";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
/// How long an app gets to answer, in milliseconds.
const ANSWER_TIME_LIMIT_MS: i32 = 5_000;
/// The shortest time between two questions to an app that changes all the time, such as one with a moving
/// icon.
const QUESTION_PAUSE: Duration = Duration::from_millis(100);
/// How long to wait before asking again when a question has failed. An app may show its icon before it can answer.
const RETRY_PAUSE: Duration = Duration::from_secs(2);
/// How many times in a row a question that has failed is asked again.
const MAX_RETRIES: u32 = 5;
/// The width that a picture needs in a tab, in pixels, when the screen is scaled to 200 %. An app can send
/// several sizes. The smallest that is at least this wide is used, or else the largest.
const MIN_PICTURE_WIDTH: u32 = 32;
/// The greatest width and height of a picture, in pixels.
const MAX_PICTURE_SIZE: u32 = 1_024;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    /// The icon's number, which never changes and isn't used again.
    pub number: u64,
    /// The app's id for the icon.
    pub id: String,
    /// The name that the user sees.
    pub name: String,
    /// The app has nothing important to show right now.
    pub is_passive: bool,
    /// The name of an icon, or the path of a picture.
    pub icon: String,
    /// A left click also opens the menu.
    pub is_menu_only: bool,
    /// None if the icon has no menu.
    pub menu: Option<MenuEntry>,
}

#[derive(Debug, Clone, Copy)]
pub enum ItemAction {
    Activate,
    SecondaryActivate,
    /// A menu is about to be shown. The number is the id of its entry, and 0 is the whole menu.
    MenuOpened(i32),
    MenuClosed(i32),
    EntryChosen(i32),
}

#[derive(Debug)]
pub struct Host {
    latest_items: Arc<Mutex<Option<Vec<Item>>>>,
    action_sender: async_channel::Sender<(u64, ItemAction)>,
}

impl Host {
    pub fn start(waker: Waker) -> Self {
        let latest_items = Arc::new(Mutex::new(None));
        let (action_sender, action_receiver) = async_channel::unbounded();
        let shared_items = latest_items.clone();
        keep_running("the tray", move |on_started| {
            let (shared_items, waker) = (shared_items.clone(), waker.clone());
            let on_change = move |items| {
                *shared_items.lock().unwrap_or_else(PoisonError::into_inner) = Some(items);
                waker.wake();
            };
            track_items(on_change, action_receiver.clone(), on_started).map_err(io::Error::other)
        });
        Self { latest_items, action_sender }
    }

    /// Returns the icons if they have changed since the last call.
    pub fn take_latest(&self) -> Option<Vec<Item>> {
        self.latest_items.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub fn send_action(&self, number: u64, action: ItemAction) {
        let _ = self.action_sender.try_send((number, action));
    }
}

/// Keeps track of a question that is asked again whenever something changes. Only one is asked at a time. If
/// something changes meanwhile, it is asked once more afterwards. If the app can't answer, it is asked again after a
/// while.
#[derive(Debug, Default)]
struct QuestionState {
    is_asking: Cell<bool>,
    asks_again: Cell<bool>,
    /// How many times in a row it has been asked again because the app couldn't answer.
    retries: Cell<u32>,
}

struct TrackedItem {
    service: String,
    path: String,
    item: RefCell<Item>,
    /// The app has described the icon. Until then the icon isn't shown.
    is_known: Cell<bool>,
    menu_subscription: RefCell<Option<(String, SignalSubscription)>>,
    questions: [QuestionState; 2],
    signal_subscription: RefCell<Option<SignalSubscription>>,
}

struct ItemTracker {
    bus: DBusConnection,
    picture_folder: TemporaryFolder,
    /// The files of the pictures that are in use.
    pictures: RefCell<BTreeSet<PathBuf>>,
    items: RefCell<Vec<Rc<TrackedItem>>>,
    item_count: Cell<u64>,
    on_change: Box<dyn Fn(Vec<Item>)>,
}

/// Follows the icons until the connection to the bus is lost.
fn track_items(
    on_change: impl Fn(Vec<Item>) + 'static,
    action_receiver: async_channel::Receiver<(u64, ItemAction)>,
    on_started: &mut dyn FnMut(),
) -> Result<(), glib::Error> {
    let context = glib::MainContext::new();
    let run_loop = || {
        let bus = gio::bus_get_sync(BusType::Session, Cancellable::NONE)?;
        bus.set_exit_on_close(false);
        let main_loop = glib::MainLoop::new(Some(&context), false);
        bus.connect_closed({
            let main_loop = main_loop.clone();
            move |_, _, _| main_loop.quit()
        });
        watcher::start_watcher(&bus)?;
        on_started();
        let tray = Rc::new(ItemTracker {
            bus: bus.clone(),
            picture_folder: TemporaryFolder::new("tray"),
            pictures: RefCell::default(),
            items: RefCell::default(),
            item_count: Cell::default(),
            on_change: Box::new(on_change),
        });
        let on_item_signal = {
            let tray = tray.clone();
            move |signal: gio::DBusSignalRef| {
                let Some((item,)) = signal.parameters.get::<(String,)>() else { return };
                match signal.signal_name {
                    watcher::ITEM_ADDED_SIGNAL => tray.add_item(&item),
                    watcher::ITEM_REMOVED_SIGNAL => tray.remove_item(&item),
                    _ => {}
                }
            }
        };
        let (name, path, flags) = (watcher::NAME, watcher::PATH, DBusSignalFlags::NONE);
        let subscription =
            bus.subscribe_to_signal(Some(name), Some(name), None, Some(path), None, flags, on_item_signal);
        let (tray_for_start, tray_for_end) = (tray.clone(), tray.clone());
        let on_watcher_started = move |_: DBusConnection, _: &str, _: &str| {
            let tray = tray_for_start.clone();
            glib::MainContext::ref_thread_default().spawn_local(async move { tray.register_host().await });
        };
        // Another program may take over the name, and the apps then register their icons there.
        let on_watcher_gone = move |_: DBusConnection, _: &str| {
            tray_for_end.items.borrow_mut().clear();
            tray_for_end.publish_items();
        };
        gio::bus_watch_name_on_connection(
            &bus,
            name,
            BusNameWatcherFlags::NONE,
            on_watcher_started,
            on_watcher_gone,
        );
        context.spawn_local(async move {
            while let Ok((number, action)) = action_receiver.recv().await {
                tray.perform_action(number, action);
            }
        });
        main_loop.run();
        drop(subscription);
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the session's bus is gone"))
    };
    context
        .with_thread_default(run_loop)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

impl ItemTracker {
    async fn call(
        &self,
        (service, path): (&str, &str),
        interface: &str,
        method: &str,
        parameters: Variant,
    ) -> Result<Variant, glib::Error> {
        let flags = DBusCallFlags::NONE;
        let answer = self.bus.call_future(
            Some(service),
            path,
            interface,
            method,
            Some(&parameters),
            None,
            flags,
            ANSWER_TIME_LIMIT_MS,
        );
        answer.await
    }

    /// Tells the program that keeps the list of icons that there is someone to show them, and asks for the
    /// icons it already has. That program may be this pill or another one.
    async fn register_host(self: Rc<Self>) {
        let watcher = (watcher::NAME, watcher::PATH);
        let host = (format!("org.kde.StatusNotifierHost-{}", std::process::id()),).to_variant();
        let result = self.call(watcher, watcher::NAME, "RegisterStatusNotifierHost", host).await;
        let parameters = (watcher::NAME, watcher::ITEMS_PROPERTY).to_variant();
        let items = match result {
            Ok(_) => self.call(watcher, PROPERTIES_INTERFACE, "Get", parameters).await,
            Err(e) => Err(e),
        };
        match items {
            Ok(answer) => {
                let items = answer.try_child_value(0).and_then(|items| items.as_variant());
                let items = items.and_then(|items| items.get::<Vec<String>>()).unwrap_or_default();
                items.iter().for_each(|item| self.add_item(item));
            }
            Err(e) => eprintln!("the tray's icons: {e}"),
        }
    }

    fn add_item(self: &Rc<Self>, address: &str) {
        let (service, path) = address.split_at(address.find('/').unwrap_or(address.len()));
        let path = if path.is_empty() { "/StatusNotifierItem" } else { path };
        if service.is_empty() || self.items.borrow().iter().any(|h| h.service == service && h.path == path) {
            return;
        }
        self.item_count.set(self.item_count.get() + 1);
        let tracked_item = Rc::new(TrackedItem {
            service: service.into(),
            path: path.into(),
            item: RefCell::new(Item { number: self.item_count.get(), ..Item::default() }),
            is_known: Cell::default(),
            menu_subscription: RefCell::default(),
            questions: Default::default(),
            signal_subscription: RefCell::default(),
        });
        // Whatever the signal says has changed, ask for everything about the icon again.
        tracked_item.signal_subscription.replace(Some(self.subscribe(
            &tracked_item,
            None,
            path,
            ItemTracker::update_item,
        )));
        self.items.borrow_mut().push(tracked_item.clone());
        self.update_item(&tracked_item);
    }

    fn remove_item(&self, address: &str) {
        self.items.borrow_mut().retain(|h| format!("{}{}", h.service, h.path) != address);
        self.publish_items();
    }

    fn subscribe(
        self: &Rc<Self>,
        tracked_item: &Rc<TrackedItem>,
        interface: Option<&str>,
        path: &str,
        on_signal: fn(&Rc<Self>, &Rc<TrackedItem>),
    ) -> SignalSubscription {
        let (weak_tray, weak_item) = (Rc::downgrade(self), Rc::downgrade(tracked_item));
        let handle_signal = move |_: gio::DBusSignalRef| {
            if let (Some(tray), Some(tracked_item)) = (weak_tray.upgrade(), weak_item.upgrade()) {
                on_signal(&tray, &tracked_item);
            }
        };
        let flags = DBusSignalFlags::NONE;
        self.bus.subscribe_to_signal(
            Some(&tracked_item.service),
            interface,
            None,
            Some(path),
            None,
            flags,
            handle_signal,
        )
    }

    /// Asks the app to describe the icon.
    fn update_item(self: &Rc<Self>, tracked_item: &Rc<TrackedItem>) {
        self.ask_and_repeat(tracked_item, 0, Self::update_item, |tray, tracked_item| async move {
            let parameters = (ITEM_INTERFACE,).to_variant();
            match tray
                .call((&tracked_item.service, &tracked_item.path), PROPERTIES_INTERFACE, "GetAll", parameters)
                .await
            {
                Ok(answer) => {
                    tray.read_properties(&tracked_item, &answer);
                    tracked_item.is_known.set(true);
                    tray.publish_items();
                    true
                }
                Err(e) => {
                    eprintln!("{}{}: {e}", tracked_item.service, tracked_item.path);
                    false
                }
            }
        });
    }

    /// Asks the app for the icon's menu.
    fn update_menu(self: &Rc<Self>, tracked_item: &Rc<TrackedItem>) {
        self.ask_and_repeat(tracked_item, 1, Self::update_menu, |tray, tracked_item| async move {
            let Some(path) = tracked_item.menu_path() else { return true };
            let parameters = (0_i32, -1_i32, Vec::<String>::new()).to_variant();
            match tray.call((&tracked_item.service, &path), MENU_INTERFACE, "GetLayout", parameters).await {
                Ok(answer) => {
                    let save_picture = |data: &[u8]| tray.save_picture(data, |path| fs::write(path, data));
                    if let Some(menu) = MenuEntry::read(&answer, &save_picture) {
                        tracked_item.item.borrow_mut().menu = Some(menu);
                        tray.publish_items();
                    }
                    true
                }
                Err(e) => {
                    eprintln!("{}{path}: {e}", tracked_item.service);
                    false
                }
            }
        });
    }

    /// `ask_question` returns whether the app answered. If it didn't, `ask_later` is called after a while.
    fn ask_and_repeat<F: Future<Output = bool> + 'static>(
        self: &Rc<Self>,
        tracked_item: &Rc<TrackedItem>,
        question_index: usize,
        ask_later: fn(&Rc<Self>, &Rc<TrackedItem>),
        ask_question: impl Fn(Rc<Self>, Rc<TrackedItem>) -> F + 'static,
    ) {
        if tracked_item.questions[question_index].is_asking.replace(true) {
            return tracked_item.questions[question_index].asks_again.set(true);
        }
        let (tray, tracked_item) = (self.clone(), tracked_item.clone());
        glib::MainContext::ref_thread_default().spawn_local(async move {
            let question = &tracked_item.questions[question_index];
            let is_answered = loop {
                let is_answered = ask_question(tray.clone(), tracked_item.clone()).await;
                if !question.asks_again.take() {
                    break is_answered;
                }
                glib::timeout_future(QUESTION_PAUSE).await;
            };
            question.is_asking.set(false);
            let retries = if is_answered { 0 } else { question.retries.get() + 1 };
            question.retries.set(retries);
            if (1..=MAX_RETRIES).contains(&retries) {
                // The icon may be gone before it is time.
                let (weak_tray, weak_item) = (Rc::downgrade(&tray), Rc::downgrade(&tracked_item));
                drop((tray, tracked_item));
                glib::timeout_future(RETRY_PAUSE).await;
                if let (Some(tray), Some(tracked_item)) = (weak_tray.upgrade(), weak_item.upgrade()) {
                    ask_later(&tray, &tracked_item);
                }
            }
        });
    }

    fn read_properties(self: &Rc<Self>, tracked_item: &Rc<TrackedItem>, answer: &Variant) {
        let properties =
            answer.try_child_value(0).filter(|properties| properties.type_().as_str() == "a{sv}");
        let properties = VariantDict::new(properties.as_ref());
        let read_text = |key: &str| properties.lookup::<String>(key).ok().flatten().unwrap_or_default();
        let status = read_text("Status");
        let folder = read_text("IconThemePath");
        let read_icon = |kind: &str| {
            let name = read_text(&format!("{kind}IconName"));
            if !name.is_empty() {
                return Some(find_icon(&name, &folder));
            }
            let sizes = properties.lookup_value(&format!("{kind}IconPixmap"), None)?;
            let (picture, data) = best_picture(&sizes)?;
            self.save_picture(&data, |path| picture.save(path))
        };
        let attention = (status == "NeedsAttention").then(|| read_icon("Attention")).flatten();
        let tooltip = properties
            .lookup_value("ToolTip", None)
            .and_then(|tooltip| tooltip.try_child_value(2)?.get::<String>());
        let names = [tooltip.unwrap_or_default(), read_text("Title"), read_text("Id")];
        let menu = properties.lookup_value("Menu", None).and_then(|menu| Some(menu.str()?.to_owned()));
        // Some apps give a path like this when they have no menu.
        let menu = menu.filter(|menu| menu.len() > 1 && menu != "/NO_DBUSMENU");
        {
            let mut item = tracked_item.item.borrow_mut();
            item.id = read_text("Id");
            item.name = names.into_iter().find(|name| !name.trim().is_empty()).unwrap_or_default();
            item.is_passive = status == "Passive";
            item.icon = attention.or_else(|| read_icon("")).unwrap_or_default();
            item.is_menu_only = properties.lookup::<bool>("ItemIsMenu").ok().flatten() == Some(true);
            if menu.is_none() {
                item.menu = None;
            }
        }
        if tracked_item.menu_path() != menu {
            let subscribe_to_menu = |path: String| {
                let subscription =
                    self.subscribe(tracked_item, Some(MENU_INTERFACE), &path, ItemTracker::update_menu);
                (path, subscription)
            };
            tracked_item.menu_subscription.replace(menu.map(subscribe_to_menu));
            self.update_menu(tracked_item);
        }
    }

    /// Saves a picture under a name made from its content, so that a new picture always gets a new name.
    /// Returns None if it can't be saved.
    fn save_picture(&self, data: &[u8], write: impl FnOnce(&Path) -> io::Result<()>) -> Option<String> {
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        let result = self.picture_folder.save(&format!("{:016x}.png", hasher.finish()), write);
        let path = result.map_err(|e| eprintln!("a picture: {e}")).ok()?;
        self.pictures.borrow_mut().insert(path.clone());
        Some(path.to_str()?.into())
    }

    fn publish_items(&self) {
        let tracked_items = self.items.borrow();
        let items: Vec<_> =
            tracked_items.iter().filter(|h| h.is_known.get()).map(|h| h.item.borrow().clone()).collect();
        self.pictures.borrow_mut().retain(|path| {
            let is_used = tracked_items.iter().any(|h| h.item.borrow().uses_picture(path));
            if !is_used {
                let _ = fs::remove_file(path);
            }
            is_used
        });
        (self.on_change)(items);
    }

    fn perform_action(self: &Rc<Self>, number: u64, action: ItemAction) {
        let tracked_item = self.items.borrow().iter().find(|h| h.item.borrow().number == number).cloned();
        let Some(tracked_item) = tracked_item else { return };
        let tray = self.clone();
        glib::MainContext::ref_thread_default().spawn_local(async move {
            let menu_path = tracked_item.menu_path().unwrap_or_default();
            let (item_target, menu_target) = (
                (tracked_item.service.as_str(), tracked_item.path.as_str()),
                (tracked_item.service.as_str(), &*menu_path),
            );
            let menu_event = |entry: i32, event: &str| (entry, event, 0_i32.to_variant(), 0_u32).to_variant();
            let result = match action {
                ItemAction::Activate => {
                    tray.call(item_target, ITEM_INTERFACE, "Activate", (0_i32, 0_i32).to_variant()).await
                }
                ItemAction::SecondaryActivate => {
                    tray.call(item_target, ITEM_INTERFACE, "SecondaryActivate", (0_i32, 0_i32).to_variant())
                        .await
                }
                ItemAction::EntryChosen(entry) => {
                    tray.call(menu_target, MENU_INTERFACE, "Event", menu_event(entry, "clicked")).await
                }
                ItemAction::MenuClosed(entry) => {
                    tray.call(menu_target, MENU_INTERFACE, "Event", menu_event(entry, "closed")).await
                }
                ItemAction::MenuOpened(entry) => {
                    // Some apps fill in the menu only now. Those that don't know this method have already
                    // filled it in, so an error doesn't matter.
                    let _ =
                        tray.call(menu_target, MENU_INTERFACE, "AboutToShow", (entry,).to_variant()).await;
                    let result =
                        tray.call(menu_target, MENU_INTERFACE, "Event", menu_event(entry, "opened")).await;
                    tray.update_menu(&tracked_item);
                    result
                }
            };
            if let Err(e) = result {
                eprintln!("{}: {action:?}: {e}", tracked_item.service);
            }
        });
    }
}

impl TrackedItem {
    fn menu_path(&self) -> Option<String> {
        self.menu_subscription.borrow().as_ref().map(|(path, _)| path.clone())
    }
}

impl Item {
    /// Whether the icon or its menu uses this picture.
    fn uses_picture(&self, path: &Path) -> bool {
        fn entry_uses(entry: &MenuEntry, path: &Path) -> bool {
            Path::new(&entry.icon) == path || entry.entries.iter().any(|e| entry_uses(e, path))
        }
        Path::new(&self.icon) == path || self.menu.as_ref().is_some_and(|menu| entry_uses(menu, path))
    }
}

/// Finds the icon's file in the app's own icon folder. If it isn't there, the name of the icon is returned.
fn find_icon(name: &str, folder: &str) -> String {
    fn find_file(folder: &Path, name: &str, depth: usize) -> Option<PathBuf> {
        let existing_file =
            |extension: &str| Some(folder.join(format!("{name}.{extension}"))).filter(|file| file.is_file());
        if let Some(file) = ["svg", "png"].into_iter().find_map(existing_file) {
            return Some(file);
        }
        // Icons can lie a few folders down, as in hicolor/48x48/status.
        let folders = fs::read_dir(folder).ok().filter(|_| depth < 3)?.flatten().map(|f| f.path());
        folders.filter(|f| f.is_dir()).find_map(|folder| find_file(&folder, name, depth + 1))
    }
    let icon_folder = Path::new(folder);
    let file =
        (icon_folder.is_absolute() && !name.contains('/')).then(|| find_file(icon_folder, name, 0)).flatten();
    file.and_then(|file| Some(file.to_str()?.to_owned())).unwrap_or_else(|| name.into())
}

/// Picks the best size of the icon, and returns it with its data as it came. Each size has a width, a height,
/// and four bytes for each pixel: opacity, red, green and blue.
fn best_picture(sizes: &Variant) -> Option<(Picture, Vec<u8>)> {
    let read_size =
        |size_entry: &Variant, index| size_entry.try_child_value(index)?.get::<i32>()?.try_into().ok();
    let mut pictures: Vec<(u32, u32, Variant)> = Vec::new();
    for size_entry in sizes.iter() {
        if let (Some(width), Some(height), Some(data)) =
            (read_size(&size_entry, 0), read_size(&size_entry, 1), size_entry.try_child_value(2))
            && (1..=MAX_PICTURE_SIZE).contains(&width)
            && (1..=MAX_PICTURE_SIZE).contains(&height)
        {
            pictures.push((width, height, data));
        }
    }
    pictures.sort_by_key(|(width, ..)| *width);
    let (width, height, data) =
        pictures.iter().find(|(width, ..)| *width >= MIN_PICTURE_WIDTH).or(pictures.last())?;
    let data = data.fixed_array::<u8>().ok()?.to_vec();
    let pixels =
        data.as_chunks::<4>().0.iter().flat_map(|[opacity, r, g, b]| [*r, *g, *b, *opacity]).collect();
    Some((Picture::new(*width, *height, pixels)?, data))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use gio::{DBusConnectionFlags, DBusNodeInfo};
    use ostrobar_fuzz::PrivateBus;

    const APP_XML: &str = r#"<node>
        <interface name="org.kde.StatusNotifierItem">
            <property name="Id" type="s" access="read"/>
            <property name="Menu" type="o" access="read"/>
        </interface>
        <interface name="com.canonical.dbusmenu">
            <method name="GetLayout">
                <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
                <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
            </method>
        </interface>
    </node>"#;

    fn connect_to(bus: &PrivateBus) -> DBusConnection {
        let flags = DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        DBusConnection::for_address_sync(&bus.address, flags, None, Cancellable::NONE).unwrap()
    }

    /// The made-up app can answer questions about this from now on.
    fn add_object(app: &DBusConnection, path: &str, interface: &str) {
        let description = DBusNodeInfo::for_xml(APP_XML).unwrap();
        app.register_object(path, &description.lookup_interface(interface).unwrap())
            .property(|_, _, _, _, property| match property {
                "Menu" => glib::variant::ObjectPath::try_from("/menu").unwrap().to_variant(),
                _ => "songs".to_variant(),
            })
            .method_call(|_, _, _, _, _, _, invocation| {
                let menu = Variant::parse(None, "(uint32 1, (0, @a{sv} {}, @av []))").unwrap();
                invocation.return_value(Some(&menu));
            })
            .build()
            .unwrap();
    }

    /// Waits until this is so for the latest icons. Returns false if it takes too long.
    async fn wait_for(items: &RefCell<Vec<Item>>, is_so: impl Fn(&[Item]) -> bool) -> bool {
        for _ in 0..1_000 {
            if is_so(&items.borrow()) {
                return true;
            }
            glib::timeout_future(Duration::from_millis(5)).await;
        }
        false
    }

    #[test]
    fn an_app_that_cant_answer_at_first_is_asked_again() {
        let bus = PrivateBus::start();
        let context = glib::MainContext::new();
        let test = || {
            let (app, latest_items) = (connect_to(&bus), Rc::new(RefCell::new(Vec::new())));
            let shared_items = latest_items.clone();
            let tray = Rc::new(ItemTracker {
                bus: connect_to(&bus),
                picture_folder: TemporaryFolder::new(&format!("tray-test-{}", std::process::id())),
                pictures: RefCell::default(),
                items: RefCell::default(),
                item_count: Cell::default(),
                on_change: Box::new(move |items| _ = shared_items.replace(items)),
            });
            tray.add_item(app.unique_name().unwrap().as_str());
            context.block_on(async {
                glib::timeout_future(Duration::from_millis(200)).await;
                add_object(&app, "/StatusNotifierItem", ITEM_INTERFACE);
                assert!(wait_for(&latest_items, |items| items.iter().any(|item| item.id == "songs")).await);
                glib::timeout_future(Duration::from_millis(200)).await;
                add_object(&app, "/menu", MENU_INTERFACE);
                assert!(
                    wait_for(&latest_items, |items| items.iter().any(|item| item.menu.is_some())).await,
                    "its menu"
                );
            });
        };
        context.with_thread_default(test).unwrap();
    }

    #[test]
    fn the_size_that_fits() {
        let picture = |width: i32, height: i32, shade: u8| {
            (width, height, [255_u8, shade, 2, 3].repeat((width * height) as usize))
        };
        let best_size = |sizes: Vec<(i32, i32, Vec<u8>)>| {
            best_picture(&sizes.to_variant()).map(|(p, _)| (p.width, p.height))
        };
        assert_eq!(
            best_size(vec![picture(64, 64, 1), picture(16, 16, 1), picture(48, 40, 1)]),
            Some((48, 40))
        );
        assert_eq!(best_size(vec![picture(22, 22, 1), picture(16, 16, 1)]), Some((22, 22)));
        assert_eq!(best_size(vec![(8, 8, vec![0; 5]), (-1, 4, Vec::new())]), None);
        let (picture, _) = best_picture(&vec![picture(1, 1, 9)].to_variant()).unwrap();
        assert_eq!(Picture::new(1, 1, vec![9, 2, 3, 255]), Some(picture));
    }

    #[test]
    fn an_app_s_own_icons() {
        let folder = std::env::temp_dir().join(format!("ostrobar-tray-{}", std::process::id()));
        fs::create_dir_all(folder.join("hicolor/16x16/status")).unwrap();
        let file = folder.join("hicolor/16x16/status/idle.png");
        fs::write(&file, "").unwrap();
        let folder_text = folder.to_str().unwrap();
        assert_eq!(find_icon("idle", folder_text), file.to_str().unwrap());
        assert_eq!((find_icon("busy", folder_text), find_icon("idle", "")), ("busy".into(), "idle".into()));
        fs::remove_dir_all(folder).unwrap();
    }
}
