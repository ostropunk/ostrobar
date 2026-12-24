//! Receives the apps' notifications (`org.freedesktop.Notifications`) on a thread of its own. Only one
//! program on the desktop can have that name. If another program has it, the pill is told which one, and
//! takes over the name when that program ends.

use crate::note::{Live, Note, Urgency, pieces, plain};
use gio::prelude::FileExt;
use gio::{
    BusNameOwnerFlags, BusNameWatcherFlags, BusType, Cancellable, DBusCallFlags, DBusConnection,
    DBusNodeInfo, glib,
};
use glib::{Variant, VariantDict, prelude::*};
use ostrobar_pill::{RuntimeFolder, Waker, compositor::picture::Picture, keep, now};
use std::{
    cell::Cell,
    fs, io,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const BUS: (&str, &str) = ("org.freedesktop.DBus", "/org/freedesktop/DBus");
const PATIENCE: i32 = 1_000;
/// The largest width and height of a picture, in pixels.
const MOST: i32 = 2_048;
/// The most parents of a process that are looked up.
const PARENTS: usize = 32;

const ABOUT: &str = r#"<node><interface name="org.freedesktop.Notifications">
    <method name="Notify">
        <arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
        <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
        <arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/>
    </method>
    <method name="CloseNotification"><arg type="u" direction="in"/></method>
    <method name="GetCapabilities"><arg type="as" direction="out"/></method>
    <method name="GetServerInformation">
        <arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/>
    </method>
    <signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
    <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
    <signal name="NotificationReplied"><arg type="u"/><arg type="s"/></signal>
</interface></node>"#;

const CAN: [&str; 7] =
    ["actions", "body", "body-hyperlinks", "body-markup", "icon-static", "inline-reply", "persistence"];

#[derive(Debug)]
pub enum Event {
    /// A notification has come, or one with the same number has changed.
    Came(Box<Note>),
    /// The app has taken back its notification.
    Closed(i64),
    /// The name of another program that gets the notifications, or `None` if this pill gets them.
    Other(Option<String>),
}

#[derive(Debug)]
pub enum Say {
    /// The notification was closed. The second number is why: its time passed (1), the user closed it (2) or
    /// its app did (3).
    Closed(i64, u32),
    Action(i64, String),
    /// The number of the notification, the sender's name on the bus, and the answer. It is only sent to that
    /// app.
    Reply(i64, String, String),
}

#[derive(Debug)]
pub struct Server {
    come: Arc<Mutex<Vec<Event>>>,
    say: async_channel::Sender<Say>,
}

impl Server {
    pub fn start(waker: Waker, shelf: RuntimeFolder) -> Self {
        let come = Arc::new(Mutex::new(Vec::new()));
        let (say, said) = async_channel::unbounded();
        let its = come.clone();
        keep("the notifications", move |began| {
            let (its, waker) = (its.clone(), waker.clone());
            let tell = move |event| {
                its.lock().unwrap_or_else(PoisonError::into_inner).push(event);
                waker.wake();
            };
            serve(Rc::new(tell), shelf.clone(), said.clone(), began).map_err(io::Error::other)
        });
        Self { come, say }
    }

    pub fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.come.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn say(&self, what: Say) {
        let _ = self.say.try_send(what);
    }
}

/// Runs until the bus is gone.
fn serve(
    tell: Rc<dyn Fn(Event)>,
    shelf: RuntimeFolder,
    said: async_channel::Receiver<Say>,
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
        answer(&bus, tell.clone(), shelf)?;
        began();
        gio::bus_own_name_on_connection(&bus, NAME, BusNameOwnerFlags::NONE, |_, _| {}, |_, _| {});
        let (own, none) = (bus.unique_name(), tell.clone());
        let has = move |bus: DBusConnection, _: &str, owner: &str| {
            if own.as_deref() == Some(owner) {
                return tell(Event::Other(None));
            }
            let (tell, owner) = (tell.clone(), owner.to_owned());
            glib::MainContext::ref_thread_default().spawn_local(async move {
                let process = process_of(&bus, &owner).await;
                let name = process.and_then(|id| fs::read_to_string(format!("/proc/{id}/comm")).ok());
                tell(Event::Other(Some(name.map_or_else(|| "?".into(), |name| name.trim().into()))));
            });
        };
        let nobody = move |_: DBusConnection, _: &str| none(Event::Other(None));
        gio::bus_watch_name_on_connection(&bus, NAME, BusNameWatcherFlags::NONE, has, nobody);
        context.spawn_local(async move {
            while let Ok(what) = said.recv().await {
                let (to, signal, about) = match what {
                    Say::Closed(id, why) => (None, "NotificationClosed", (id as u32, why).to_variant()),
                    Say::Action(id, name) => (None, "ActionInvoked", (id as u32, name).to_variant()),
                    Say::Reply(id, to, text) => {
                        (Some(to), "NotificationReplied", (id as u32, text).to_variant())
                    }
                };
                if let Err(e) = bus.emit_signal(to.as_deref(), PATH, NAME, signal, Some(&about)) {
                    eprintln!("{signal}: {e}");
                }
            }
        });
        main.run();
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the session's bus is gone"))
    };
    context
        .with_thread_default(run)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

fn answer(bus: &DBusConnection, tell: Rc<dyn Fn(Event)>, shelf: RuntimeFolder) -> Result<(), glib::Error> {
    let about = DBusNodeInfo::for_xml(ABOUT)?;
    let Some(about) = about.lookup_interface(NAME) else { return Ok(()) };
    let count = Cell::new(0_u32);
    let calls = bus.register_object(PATH, &about);
    let calls = calls.method_call(move |bus, sender, _, _, method, said, answer| match method {
        "Notify" => {
            let Some((mut note, process)) = read(&said, &shelf, &count) else {
                return answer
                    .return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "not a notification");
            };
            note.live.sender = sender.unwrap_or_default().into();
            let tell = tell.clone();
            // The sender waits for the answer, so its process still exists and can be looked up.
            glib::MainContext::ref_thread_default().spawn_local(async move {
                let process = match process {
                    Some(process) => Some(process),
                    None => process_of(&bus, &note.live.sender).await,
                };
                note.live.processes = process.map(parents).unwrap_or_default();
                let id = note.id as u32;
                tell(Event::Came(Box::new(note)));
                answer.return_value(Some(&(id,).to_variant()));
            });
        }
        "CloseNotification" => {
            if let Some((id,)) = said.get::<(u32,)>() {
                tell(Event::Closed(id.into()));
            }
            answer.return_value(None);
        }
        "GetCapabilities" => answer.return_value(Some(&(CAN.map(ToOwned::to_owned).to_vec(),).to_variant())),
        _ => {
            let about = ("ostrobar", "ostrobar", env!("CARGO_PKG_VERSION"), "1.2");
            answer.return_value(Some(&about.to_variant()));
        }
    });
    calls.build().map(drop)
}

/// Reads what an app sent with `Notify`. Also returns the number of the sender's process, if the app gave it.
fn read(said: &Variant, shelf: &RuntimeFolder, count: &Cell<u32>) -> Option<(Note, Option<u32>)> {
    let text = |i| said.try_child_value(i)?.get::<String>();
    let replaces: u32 = said.try_child_value(1)?.get()?;
    let hints = VariantDict::new(Some(&said.try_child_value(6).filter(|h| h.type_().as_str() == "a{sv}")?));
    let hint = |key: &str| hints.lookup_value(key, None);
    let word = |key: &str| hint(key).and_then(|v| v.get::<String>()).unwrap_or_default();
    let truth = |key: &str| hint(key).and_then(|v| v.get::<bool>()).unwrap_or(false);
    let id = if (1..=count.get()).contains(&replaces) {
        replaces
    } else {
        count.set(count.get() + 1);
        count.get()
    };
    let pieces = pieces(&text(4)?);
    let all: Vec<String> = said.try_child_value(5)?.get()?;
    let mut actions: Vec<_> =
        all.as_chunks::<2>().0.iter().map(|[name, says]| (name.clone(), says.clone())).collect();
    let answers = actions.iter().any(|(name, _)| name == "inline-reply");
    actions.retain(|(name, _)| name != "inline-reply");
    let picture = ["image-data", "image_data"].iter().find_map(|key| drawn(&hint(key)?, id, shelf));
    let picture = picture
        .or_else(|| Some(path(&word("image-path"))).filter(|path| !path.is_empty()))
        .or_else(|| drawn(&hint("icon_data")?, id, shelf));
    let process = hint("sender-pid").and_then(|v| {
        v.get::<i64>().or_else(|| v.get::<i32>().map(Into::into)).or_else(|| v.get::<u32>().map(Into::into))
    });
    let note = Note {
        elsewhere: false,
        id: id.into(),
        time: now(),
        app: text(0)?,
        entry: word("desktop-entry"),
        icon: path(&text(2)?),
        picture: picture.unwrap_or_default(),
        title: text(3)?.split_whitespace().collect::<Vec<_>>().join(" "),
        body: plain(&pieces),
        pieces,
        urgency: match hint("urgency").and_then(|v| v.get::<u8>()) {
            Some(0) => Urgency::Low,
            Some(2) => Urgency::Critical,
            _ => Urgency::Normal,
        },
        live: Live {
            actions,
            reply: answers.then(|| word("x-kde-reply-placeholder-text")),
            resident: truth("resident"),
            transient: truth("transient"),
            ..Live::default()
        },
    };
    Some((note, process.and_then(|id| u32::try_from(id).ok()).filter(|id| *id > 1)))
}

/// Turns a file:// address into a path. Anything else is returned as it is.
fn path(said: &str) -> String {
    let path = said.starts_with("file://").then(|| gio::File::for_uri(said).path()).flatten();
    path.and_then(|path| path.to_str().map(Into::into)).unwrap_or_else(|| said.into())
}

/// Saves a picture that was sent as pixels, and returns its path. The values are the width, the height, the
/// length of a row in bytes, whether there is transparency, the bits for each colour, the number of colours,
/// and the bytes.
fn drawn(said: &Variant, id: u32, shelf: &RuntimeFolder) -> Option<String> {
    let number = |i| said.try_child_value(i)?.get::<i32>();
    let (width, height, row, bits, colors) = (number(0)?, number(1)?, number(2)?, number(4)?, number(5)?);
    let fits = (1..=MOST).contains(&width) && (1..=MOST).contains(&height);
    if !fits || bits != 8 || !(3..=4).contains(&colors) || row < width * colors {
        return None;
    }
    let (wide, row, colors) = ((width * colors) as usize, row as usize, colors as usize);
    let bytes = said.try_child_value(6)?;
    let bytes = bytes.fixed_array::<u8>().ok()?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for line in bytes.chunks(row).take(height as usize) {
        for pixel in line.get(..wide)?.chunks_exact(colors) {
            pixels.extend([pixel[0], pixel[1], pixel[2], pixel.get(3).copied().unwrap_or(255)]);
        }
    }
    let picture = Picture::new(width as u32, height as u32, pixels)?;
    // Each picture gets a new name, because the bar doesn't read the same path twice.
    let kept = shelf.save(&format!("{id}-{}.png", now()), |path| picture.save(path));
    let path = kept.map_err(|e| eprintln!("a picture: {e}")).ok()?;
    path.to_str().map(Into::into)
}

async fn process_of(bus: &DBusConnection, name: &str) -> Option<u32> {
    let about = (name,).to_variant();
    let (method, flags) = ("GetConnectionUnixProcessID", DBusCallFlags::NONE);
    let asked = bus.call_future(Some(BUS.0), BUS.1, BUS.0, method, Some(&about), None, flags, PATIENCE);
    asked.await.ok()?.try_child_value(0)?.get()
}

/// Returns a process and its parents. If a command was run in a terminal, the terminal's window belongs to
/// one of them.
fn parents(process: u32) -> Vec<u32> {
    // The name of the process comes before this, in parentheses, and can contain any characters.
    let parent = |id: &u32| {
        let stat = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok().filter(|id| *id > 1)
    };
    std::iter::successors(Some(process), parent).take(PARENTS).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn what_an_app_says() {
        let count = Cell::new(4);
        let shelf = RuntimeFolder::new("notification-test");
        let of = |said: &str| read(&Variant::parse(None, said).unwrap(), &shelf, &count);
        let said = "('App', uint32 3, 'file:///a%20b.png', ' Hi  there ', '<b>x</b>', ['default', 'Open', 'inline-reply', 'Reply', 'ok', 'OK'],
            {'urgency': <byte 2>, 'sender-pid': <int64 77>, 'resident': <true>, 'x-kde-reply-placeholder-text': <'Say'>}, -1)";
        let (note, process) = of(said).unwrap();
        assert_eq!(
            (note.id, process, note.icon.as_str(), note.title.as_str()),
            (3, Some(77), "/a b.png", "Hi there")
        );
        assert_eq!(note.live.actions, [("default".into(), "Open".into()), ("ok".into(), "OK".into())]);
        assert!(note.is_critical() && note.live.resident && note.live.reply.as_deref() == Some("Say"));
        let next = "('App', uint32 9, '', 'x', '', @as [], @a{sv} {}, -1)";
        assert_eq!((of(next).unwrap().0.id, of(next).unwrap().0.id), (5, 6));
    }

    #[test]
    fn a_process_and_its_parents() {
        let all = parents(std::process::id());
        assert!(
            all.len() > 1 && all[0] == std::process::id() && all[1] == std::os::unix::process::parent_id()
        );
    }
}
