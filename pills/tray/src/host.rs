//! The icons the apps have, followed on a thread of its own (`org.kde.StatusNotifierItem`), and what's done with them.

use crate::{menu::Entry, watcher};
use gio::{
    BusNameWatcherFlags, BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags,
    SignalSubscription, glib,
};
use glib::{Variant, VariantDict, prelude::*};
use ostrobar_pill::{Shelf, Waker, compositor::picture::Picture, keep};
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

const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// How long an app may take to answer, in ms.
const PATIENCE: i32 = 5_000;
/// An app that changes all the time (an icon that moves) is asked this often.
const PAUSE: Duration = Duration::from_millis(100);
/// Of an icon's sizes, the first that's this wide (a tab's, at 200 %); else the largest.
const WIDE: u32 = 32;
/// No icon is wider or higher.
const MOST: u32 = 1_024;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    /// Its own as long as it's there.
    pub number: u64,
    /// What the app calls it.
    pub id: String,
    /// In words.
    pub name: String,
    /// The app has nothing to say with it.
    pub passive: bool,
    /// An icon's name, or a picture's path.
    pub icon: String,
    /// A click opens its menu, too.
    pub only_menu: bool,
    /// None: it has none.
    pub menu: Option<Entry>,
}

#[derive(Debug, Clone, Copy)]
pub enum Ask {
    Activate,
    Second,
    /// A menu (0: the whole) is about to be seen.
    Opened(i32),
    Closed(i32),
    Chosen(i32),
}

#[derive(Debug)]
pub struct Host {
    latest: Arc<Mutex<Option<Vec<Item>>>>,
    ask: async_channel::Sender<(u64, Ask)>,
}

impl Host {
    pub fn start(waker: Waker) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let (ask, asked) = async_channel::unbounded();
        let its = latest.clone();
        keep("the tray", move |began| {
            let (its, waker) = (its.clone(), waker.clone());
            let tell = move |items| {
                *its.lock().unwrap_or_else(PoisonError::into_inner) = Some(items);
                waker.wake();
            };
            follow(tell, asked.clone(), began).map_err(io::Error::other)
        });
        Self { latest, ask }
    }

    /// The icons, if they're others since they were last taken.
    pub fn take(&self) -> Option<Vec<Item>> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub fn ask(&self, item: u64, what: Ask) {
        let _ = self.ask.try_send((item, what));
    }
}

/// What's asked for again when it changes: one question at a time, and one more when it has changed meanwhile.
#[derive(Debug, Default)]
struct Asking {
    now: Cell<bool>,
    again: Cell<bool>,
}

struct Held {
    service: String,
    path: String,
    item: RefCell<Item>,
    /// Nothing's shown until it has said what it is.
    known: Cell<bool>,
    menu: RefCell<Option<(String, SignalSubscription)>>,
    asking: [Asking; 2],
    signals: RefCell<Option<SignalSubscription>>,
}

struct Tray {
    bus: DBusConnection,
    shelf: Shelf,
    /// The pictures that are there now.
    pictures: RefCell<BTreeSet<PathBuf>>,
    held: RefCell<Vec<Rc<Held>>>,
    count: Cell<u64>,
    tell: Box<dyn Fn(Vec<Item>)>,
}

/// Until the bus is gone.
fn follow(
    tell: impl Fn(Vec<Item>) + 'static,
    asked: async_channel::Receiver<(u64, Ask)>,
    began: &mut dyn FnMut(),
) -> Result<(), glib::Error> {
    let context = glib::MainContext::new();
    let run = || {
        let bus = gio::bus_get_sync(BusType::Session, Cancellable::NONE)?;
        bus.set_exit_on_close(false);
        let main = glib::MainLoop::new(Some(&context), false);
        bus.connect_closed({
            let main = main.clone();
            move |_, _, _| main.quit()
        });
        watcher::start(&bus)?;
        began();
        let tray = Rc::new(Tray {
            bus: bus.clone(),
            shelf: Shelf::new("tray"),
            pictures: RefCell::default(),
            held: RefCell::default(),
            count: Cell::default(),
            tell: Box::new(tell),
        });
        let came = {
            let tray = tray.clone();
            move |signal: gio::DBusSignalRef| {
                let Some((item,)) = signal.parameters.get::<(String,)>() else { return };
                match signal.signal_name {
                    watcher::CAME => tray.add(&item),
                    watcher::WENT => tray.remove(&item),
                    _ => {}
                }
            }
        };
        let (name, path, flags) = (watcher::NAME, watcher::PATH, DBusSignalFlags::NONE);
        let signals = bus.subscribe_to_signal(Some(name), Some(name), None, Some(path), None, flags, came);
        let (there, gone) = (tray.clone(), tray.clone());
        let begins = move |_: DBusConnection, _: &str, _: &str| {
            let tray = there.clone();
            glib::MainContext::ref_thread_default().spawn_local(async move { tray.begin().await });
        };
        // (another may have the name next: the apps register there)
        let ends = move |_: DBusConnection, _: &str| {
            gone.held.borrow_mut().clear();
            gone.say();
        };
        gio::bus_watch_name_on_connection(&bus, name, BusNameWatcherFlags::NONE, begins, ends);
        context.spawn_local(async move {
            while let Ok((number, what)) = asked.recv().await {
                tray.ask(number, what);
            }
        });
        main.run();
        drop(signals);
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the session's bus is gone"))
    };
    context
        .with_thread_default(run)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

impl Tray {
    async fn call(
        &self,
        (service, path): (&str, &str),
        interface: &str,
        method: &str,
        about: Variant,
    ) -> Result<Variant, glib::Error> {
        let flags = DBusCallFlags::NONE;
        let call =
            self.bus.call_future(Some(service), path, interface, method, Some(&about), None, flags, PATIENCE);
        call.await
    }

    /// Whoever keeps the list, it's told there's someone to show them, and asked for those there are.
    async fn begin(self: Rc<Self>) {
        let watcher = (watcher::NAME, watcher::PATH);
        let host = (format!("org.kde.StatusNotifierHost-{}", std::process::id()),).to_variant();
        let told = self.call(watcher, watcher::NAME, "RegisterStatusNotifierHost", host).await;
        let about = (watcher::NAME, watcher::ITEMS).to_variant();
        let items = match told {
            Ok(_) => self.call(watcher, PROPERTIES, "Get", about).await,
            Err(e) => Err(e),
        };
        match items {
            Ok(items) => {
                let items = items.try_child_value(0).and_then(|items| items.as_variant());
                let items = items.and_then(|items| items.get::<Vec<String>>()).unwrap_or_default();
                items.iter().for_each(|item| self.add(item));
            }
            Err(e) => eprintln!("the tray's icons: {e}"),
        }
    }

    fn add(self: &Rc<Self>, item: &str) {
        let (service, path) = item.split_at(item.find('/').unwrap_or(item.len()));
        let path = if path.is_empty() { "/StatusNotifierItem" } else { path };
        if service.is_empty() || self.held.borrow().iter().any(|h| h.service == service && h.path == path) {
            return;
        }
        self.count.set(self.count.get() + 1);
        let held = Rc::new(Held {
            service: service.into(),
            path: path.into(),
            item: RefCell::new(Item { number: self.count.get(), ..Item::default() }),
            known: Cell::default(),
            menu: RefCell::default(),
            asking: Default::default(),
            signals: RefCell::default(),
        });
        // (whatever it says has changed, it's asked how it is)
        held.signals.replace(Some(self.listen(&held, None, path, Tray::look)));
        self.held.borrow_mut().push(held.clone());
        self.look(&held);
    }

    fn remove(&self, item: &str) {
        self.held.borrow_mut().retain(|h| format!("{}{}", h.service, h.path) != item);
        self.say();
    }

    fn listen(
        self: &Rc<Self>,
        held: &Rc<Held>,
        interface: Option<&str>,
        path: &str,
        then: fn(&Rc<Self>, &Rc<Held>),
    ) -> SignalSubscription {
        let (tray, its) = (Rc::downgrade(self), Rc::downgrade(held));
        let hear = move |_: gio::DBusSignalRef| {
            if let (Some(tray), Some(held)) = (tray.upgrade(), its.upgrade()) {
                then(&tray, &held);
            }
        };
        let flags = DBusSignalFlags::NONE;
        self.bus.subscribe_to_signal(Some(&held.service), interface, None, Some(path), None, flags, hear)
    }

    /// The icon, as the app says it.
    fn look(self: &Rc<Self>, held: &Rc<Held>) {
        self.again(held, 0, |tray, held| async move {
            let about = (ITEM,).to_variant();
            match tray.call((&held.service, &held.path), PROPERTIES, "GetAll", about).await {
                Ok(said) => {
                    tray.read(&held, &said);
                    held.known.set(true);
                    tray.say();
                }
                Err(e) => eprintln!("{}{}: {e}", held.service, held.path),
            }
        });
    }

    /// And its menu.
    fn look_in(self: &Rc<Self>, held: &Rc<Held>) {
        self.again(held, 1, |tray, held| async move {
            let Some(path) = held.menu_path() else { return };
            let about = (0_i32, -1_i32, Vec::<String>::new()).to_variant();
            match tray.call((&held.service, &path), MENU, "GetLayout", about).await {
                Ok(said) => {
                    let picture = |data: &[u8]| tray.keep(data, |path| fs::write(path, data));
                    if let Some(menu) = Entry::read(&said, &picture) {
                        held.item.borrow_mut().menu = Some(menu);
                        tray.say();
                    }
                }
                Err(e) => eprintln!("{}{path}: {e}", held.service),
            }
        });
    }

    fn again<F: Future<Output = ()> + 'static>(
        self: &Rc<Self>,
        held: &Rc<Held>,
        which: usize,
        what: impl Fn(Rc<Self>, Rc<Held>) -> F + 'static,
    ) {
        if held.asking[which].now.replace(true) {
            return held.asking[which].again.set(true);
        }
        let (tray, held) = (self.clone(), held.clone());
        glib::MainContext::ref_thread_default().spawn_local(async move {
            loop {
                what(tray.clone(), held.clone()).await;
                if !held.asking[which].again.take() {
                    break;
                }
                glib::timeout_future(PAUSE).await;
            }
            held.asking[which].now.set(false);
        });
    }

    fn read(self: &Rc<Self>, held: &Rc<Held>, said: &Variant) {
        let its = said.try_child_value(0).filter(|its| its.type_().as_str() == "a{sv}");
        let its = VariantDict::new(its.as_ref());
        let word = |key: &str| its.lookup::<String>(key).ok().flatten().unwrap_or_default();
        let status = word("Status");
        let folder = word("IconThemePath");
        let icon = |kind: &str| {
            let name = word(&format!("{kind}IconName"));
            if !name.is_empty() {
                return Some(named(&name, &folder));
            }
            let sizes = its.lookup_value(&format!("{kind}IconPixmap"), None)?;
            let (picture, data) = drawn(&sizes)?;
            self.keep(&data, |path| picture.save(path))
        };
        let attention = (status == "NeedsAttention").then(|| icon("Attention")).flatten();
        let tip = its.lookup_value("ToolTip", None).and_then(|tip| tip.try_child_value(2)?.get::<String>());
        let names = [tip.unwrap_or_default(), word("Title"), word("Id")];
        let menu = its.lookup_value("Menu", None).and_then(|menu| Some(menu.str()?.to_owned()));
        // (some say so for none)
        let menu = menu.filter(|menu| menu.len() > 1 && menu != "/NO_DBUSMENU");
        {
            let mut item = held.item.borrow_mut();
            item.id = word("Id");
            item.name = names.into_iter().find(|name| !name.trim().is_empty()).unwrap_or_default();
            item.passive = status == "Passive";
            item.icon = attention.or_else(|| icon("")).unwrap_or_default();
            item.only_menu = its.lookup::<bool>("ItemIsMenu").ok().flatten() == Some(true);
            if menu.is_none() {
                item.menu = None;
            }
        }
        if held.menu_path() != menu {
            let listens = |path: String| {
                let signals = self.listen(held, Some(MENU), &path, Tray::look_in);
                (path, signals)
            };
            held.menu.replace(menu.map(listens));
            self.look_in(held);
        }
    }

    /// A picture under a name that's its own, so another is another's. None: it can't be kept.
    fn keep(&self, data: &[u8], write: impl FnOnce(&Path) -> io::Result<()>) -> Option<String> {
        let mut hash = DefaultHasher::new();
        data.hash(&mut hash);
        let kept = self.shelf.put(&format!("{:016x}.png", hash.finish()), write);
        let path = kept.map_err(|e| eprintln!("a picture: {e}")).ok()?;
        self.pictures.borrow_mut().insert(path.clone());
        Some(path.to_str()?.into())
    }

    fn say(&self) {
        let held = self.held.borrow();
        let items: Vec<_> = held.iter().filter(|h| h.known.get()).map(|h| h.item.borrow().clone()).collect();
        self.pictures.borrow_mut().retain(|path| {
            let stays = held.iter().any(|h| h.item.borrow().shows(path));
            if !stays {
                let _ = fs::remove_file(path);
            }
            stays
        });
        (self.tell)(items);
    }

    fn ask(self: &Rc<Self>, number: u64, what: Ask) {
        let held = self.held.borrow().iter().find(|h| h.item.borrow().number == number).cloned();
        let Some(held) = held else { return };
        let tray = self.clone();
        glib::MainContext::ref_thread_default().spawn_local(async move {
            let menu = held.menu_path().unwrap_or_default();
            let (its, menu) = ((held.service.as_str(), held.path.as_str()), (held.service.as_str(), &*menu));
            let told = |entry: i32, what: &str| (entry, what, 0_i32.to_variant(), 0_u32).to_variant();
            let done = match what {
                Ask::Activate => tray.call(its, ITEM, "Activate", (0_i32, 0_i32).to_variant()).await,
                Ask::Second => tray.call(its, ITEM, "SecondaryActivate", (0_i32, 0_i32).to_variant()).await,
                Ask::Chosen(entry) => tray.call(menu, MENU, "Event", told(entry, "clicked")).await,
                Ask::Closed(entry) => tray.call(menu, MENU, "Event", told(entry, "closed")).await,
                Ask::Opened(entry) => {
                    // (some fill it in only now; those without this have it filled in)
                    let _ = tray.call(menu, MENU, "AboutToShow", (entry,).to_variant()).await;
                    let done = tray.call(menu, MENU, "Event", told(entry, "opened")).await;
                    tray.look_in(&held);
                    done
                }
            };
            if let Err(e) = done {
                eprintln!("{}: {what:?}: {e}", held.service);
            }
        });
    }
}

impl Held {
    fn menu_path(&self) -> Option<String> {
        self.menu.borrow().as_ref().map(|(path, _)| path.clone())
    }
}

impl Item {
    /// Whether that picture is in it.
    fn shows(&self, path: &Path) -> bool {
        fn has(entry: &Entry, path: &Path) -> bool {
            Path::new(&entry.icon) == path || entry.entries.iter().any(|e| has(e, path))
        }
        Path::new(&self.icon) == path || self.menu.as_ref().is_some_and(|menu| has(menu, path))
    }
}

/// An icon's name, or its file in the folder the app has its own in.
fn named(name: &str, folder: &str) -> String {
    fn find(folder: &Path, name: &str, depth: usize) -> Option<PathBuf> {
        let there = |end: &str| Some(folder.join(format!("{name}.{end}"))).filter(|file| file.is_file());
        if let Some(file) = ["svg", "png"].into_iter().find_map(there) {
            return Some(file);
        }
        // (hicolor/48x48/status)
        let folders = fs::read_dir(folder).ok().filter(|_| depth < 3)?.flatten().map(|f| f.path());
        folders.filter(|f| f.is_dir()).find_map(|folder| find(&folder, name, depth + 1))
    }
    let own = Path::new(folder);
    let file = (own.is_absolute() && !name.contains('/')).then(|| find(own, name, 0)).flatten();
    file.and_then(|file| Some(file.to_str()?.to_owned())).unwrap_or_else(|| name.into())
}

/// The best of an icon's sizes, and its data as it came. Each is a width, a height, and for each pixel how solid, red,
/// green and blue.
fn drawn(sizes: &Variant) -> Option<(Picture, Vec<u8>)> {
    let size = |one: &Variant, i| one.try_child_value(i)?.get::<i32>()?.try_into().ok();
    let mut all: Vec<(u32, u32, Variant)> = Vec::new();
    for one in sizes.iter() {
        if let (Some(width), Some(height), Some(data)) =
            (size(&one, 0), size(&one, 1), one.try_child_value(2))
            && (1..=MOST).contains(&width)
            && (1..=MOST).contains(&height)
        {
            all.push((width, height, data));
        }
    }
    all.sort_by_key(|(width, ..)| *width);
    let (width, height, data) = all.iter().find(|(width, ..)| *width >= WIDE).or(all.last())?;
    let data = data.fixed_array::<u8>().ok()?.to_vec();
    let pixels = data.as_chunks::<4>().0.iter().flat_map(|[solid, r, g, b]| [*r, *g, *b, *solid]).collect();
    Some((Picture::new(*width, *height, pixels)?, data))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_size_that_fits() {
        let one = |width: i32, height: i32, shade: u8| {
            (width, height, [255_u8, shade, 2, 3].repeat((width * height) as usize))
        };
        let of =
            |sizes: Vec<(i32, i32, Vec<u8>)>| drawn(&sizes.to_variant()).map(|(p, _)| (p.width, p.height));
        assert_eq!(of(vec![one(64, 64, 1), one(16, 16, 1), one(48, 40, 1)]), Some((48, 40)));
        assert_eq!(of(vec![one(22, 22, 1), one(16, 16, 1)]), Some((22, 22)));
        assert_eq!(of(vec![(8, 8, vec![0; 5]), (-1, 4, Vec::new())]), None);
        let (picture, _) = drawn(&vec![one(1, 1, 9)].to_variant()).unwrap();
        assert_eq!(Picture::new(1, 1, vec![9, 2, 3, 255]), Some(picture));
    }

    #[test]
    fn an_app_s_own_icons() {
        let folder = std::env::temp_dir().join(format!("ostrobar-tray-{}", std::process::id()));
        fs::create_dir_all(folder.join("hicolor/16x16/status")).unwrap();
        let file = folder.join("hicolor/16x16/status/idle.png");
        fs::write(&file, "").unwrap();
        let at = folder.to_str().unwrap();
        assert_eq!(named("idle", at), file.to_str().unwrap());
        assert_eq!((named("busy", at), named("idle", "")), ("busy".into(), "idle".into()));
        fs::remove_dir_all(folder).unwrap();
    }
}
