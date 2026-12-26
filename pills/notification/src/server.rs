//! Receives the apps' notifications (`org.freedesktop.Notifications`) on a thread of its own. Only one
//! program on the desktop can have that name. If another program has it, the pill is told which one, and
//! takes over the name when that program ends.

use crate::notification::{LiveDetails, Notification, Urgency, parse_markup, plain_text};
use gio::prelude::FileExt;
use gio::{
    BusNameOwnerFlags, BusNameWatcherFlags, BusType, Cancellable, DBusCallFlags, DBusConnection,
    DBusNodeInfo, glib,
};
use glib::{Variant, VariantDict, prelude::*};
use ostrobar_pill::{TemporaryFolder, Waker, compositor::picture::Picture, keep_running, now};
use std::{
    cell::Cell,
    fs, io,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

const BUS_NAME: &str = "org.freedesktop.Notifications";
const OBJECT_PATH: &str = "/org/freedesktop/Notifications";
const DBUS_ADDRESS: (&str, &str) = ("org.freedesktop.DBus", "/org/freedesktop/DBus");
const CALL_TIME_LIMIT_MS: i32 = 1_000;
/// The largest width and height of a picture, in pixels.
const MAX_PICTURE_SIZE: i32 = 2_048;
/// The most parents of a process that are looked up.
const MAX_PROCESSES: usize = 32;

const INTERFACE_XML: &str = r#"<node><interface name="org.freedesktop.Notifications">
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

const CAPABILITIES: [&str; 7] =
    ["actions", "body", "body-hyperlinks", "body-markup", "icon-static", "inline-reply", "persistence"];

#[derive(Debug)]
pub enum Event {
    /// A notification has come, or one with the same number has changed.
    NotificationReceived(Box<Notification>),
    /// The app has taken back its notification.
    NotificationClosed(i64),
    /// The name of another program that gets the notifications, or `None` if this pill gets them.
    OtherServer(Option<String>),
}

#[derive(Debug)]
pub enum AppMessage {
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
    events: Arc<Mutex<Vec<Event>>>,
    message_sender: async_channel::Sender<AppMessage>,
}

impl Server {
    pub fn start(waker: Waker, runtime_folder: TemporaryFolder) -> Self {
        let events = Arc::new(Mutex::new(Vec::new()));
        let (message_sender, message_receiver) = async_channel::unbounded();
        let shared_events = events.clone();
        keep_running("the notifications", move |on_started| {
            let (shared_events, waker) = (shared_events.clone(), waker.clone());
            let send_event = move |event| {
                shared_events.lock().unwrap_or_else(PoisonError::into_inner).push(event);
                waker.wake();
            };
            run_server(Rc::new(send_event), runtime_folder.clone(), message_receiver.clone(), on_started)
                .map_err(io::Error::other)
        });
        Self { events, message_sender }
    }

    /// Returns a server that receives nothing, for the tests.
    #[cfg(test)]
    pub fn stand_in() -> Self {
        Self { events: Arc::default(), message_sender: async_channel::unbounded().0 }
    }

    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn send_message(&self, message: AppMessage) {
        let _ = self.message_sender.try_send(message);
    }
}

/// Runs until the bus is gone.
fn run_server(
    send_event: Rc<dyn Fn(Event)>,
    runtime_folder: TemporaryFolder,
    message_receiver: async_channel::Receiver<AppMessage>,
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
        register_methods(&bus, send_event.clone(), runtime_folder)?;
        on_started();
        gio::bus_own_name_on_connection(&bus, BUS_NAME, BusNameOwnerFlags::NONE, |_, _| {}, |_, _| {});
        let (own_name, send_vanished) = (bus.unique_name(), send_event.clone());
        let on_name_appeared = move |bus: DBusConnection, _: &str, owner: &str| {
            if own_name.as_deref() == Some(owner) {
                return send_event(Event::OtherServer(None));
            }
            let (send_event, owner) = (send_event.clone(), owner.to_owned());
            glib::MainContext::ref_thread_default().spawn_local(async move {
                let process_id = find_process_id(&bus, &owner).await;
                let name = process_id.and_then(|id| fs::read_to_string(format!("/proc/{id}/comm")).ok());
                send_event(Event::OtherServer(Some(
                    name.map_or_else(|| "?".into(), |name| name.trim().into()),
                )));
            });
        };
        let on_name_vanished = move |_: DBusConnection, _: &str| send_vanished(Event::OtherServer(None));
        gio::bus_watch_name_on_connection(
            &bus,
            BUS_NAME,
            BusNameWatcherFlags::NONE,
            on_name_appeared,
            on_name_vanished,
        );
        context.spawn_local(async move {
            while let Ok(message) = message_receiver.recv().await {
                let (recipient, signal, parameters) = match message {
                    AppMessage::Closed(id, reason) => {
                        (None, "NotificationClosed", (id as u32, reason).to_variant())
                    }
                    AppMessage::Action(id, name) => (None, "ActionInvoked", (id as u32, name).to_variant()),
                    AppMessage::Reply(id, sender, text) => {
                        (Some(sender), "NotificationReplied", (id as u32, text).to_variant())
                    }
                };
                if let Err(e) =
                    bus.emit_signal(recipient.as_deref(), OBJECT_PATH, BUS_NAME, signal, Some(&parameters))
                {
                    eprintln!("{signal}: {e}");
                }
            }
        });
        main_loop.run();
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the session's bus is gone"))
    };
    context
        .with_thread_default(run_loop)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

fn register_methods(
    bus: &DBusConnection,
    send_event: Rc<dyn Fn(Event)>,
    runtime_folder: TemporaryFolder,
) -> Result<(), glib::Error> {
    let node_info = DBusNodeInfo::for_xml(INTERFACE_XML)?;
    let Some(interface_info) = node_info.lookup_interface(BUS_NAME) else { return Ok(()) };
    let last_id = Cell::new(0_u32);
    let registration = bus.register_object(OBJECT_PATH, &interface_info);
    let registration =
        registration.method_call(move |bus, sender, _, _, method, parameters, invocation| match method {
            "Notify" => {
                let Some((mut notification, process_id)) =
                    read_notification(&parameters, &runtime_folder, &last_id)
                else {
                    return invocation
                        .return_dbus_error("org.freedesktop.DBus.Error.InvalidArgs", "not a notification");
                };
                notification.live.sender_bus_name = sender.unwrap_or_default().into();
                let send_event = send_event.clone();
                // The sender waits for the answer, so its process still exists and can be looked up.
                glib::MainContext::ref_thread_default().spawn_local(async move {
                    let process_id = match process_id {
                        Some(process_id) => Some(process_id),
                        None => find_process_id(&bus, &notification.live.sender_bus_name).await,
                    };
                    notification.live.process_ids = process_id.map(process_and_parents).unwrap_or_default();
                    let id = notification.id as u32;
                    send_event(Event::NotificationReceived(Box::new(notification)));
                    invocation.return_value(Some(&(id,).to_variant()));
                });
            }
            "CloseNotification" => {
                if let Some((id,)) = parameters.get::<(u32,)>() {
                    send_event(Event::NotificationClosed(id.into()));
                }
                invocation.return_value(None);
            }
            "GetCapabilities" => {
                invocation.return_value(Some(&(CAPABILITIES.map(ToOwned::to_owned).to_vec(),).to_variant()))
            }
            _ => {
                let server_info = ("ostrobar", "ostrobar", env!("CARGO_PKG_VERSION"), "1.2");
                invocation.return_value(Some(&server_info.to_variant()));
            }
        });
    registration.build().map(drop)
}

/// Reads what an app sent with `Notify`. Also returns the number of the sender's process, if the app gave it.
fn read_notification(
    parameters: &Variant,
    runtime_folder: &TemporaryFolder,
    last_id: &Cell<u32>,
) -> Option<(Notification, Option<u32>)> {
    let read_text = |index| parameters.try_child_value(index)?.get::<String>();
    let replaced_id: u32 = parameters.try_child_value(1)?.get()?;
    let hints = VariantDict::new(Some(
        &parameters.try_child_value(6).filter(|value| value.type_().as_str() == "a{sv}")?,
    ));
    let find_hint = |key: &str| hints.lookup_value(key, None);
    let text_hint = |key: &str| find_hint(key).and_then(|value| value.get::<String>()).unwrap_or_default();
    let bool_hint = |key: &str| find_hint(key).and_then(|value| value.get::<bool>()).unwrap_or(false);
    let id = if (1..=last_id.get()).contains(&replaced_id) {
        replaced_id
    } else {
        last_id.set(last_id.get() + 1);
        last_id.get()
    };
    let pieces = parse_markup(&read_text(4)?);
    let action_texts: Vec<String> = parameters.try_child_value(5)?.get()?;
    let mut actions: Vec<_> =
        action_texts.as_chunks::<2>().0.iter().map(|[name, label]| (name.clone(), label.clone())).collect();
    let can_reply = actions.iter().any(|(name, _)| name == "inline-reply");
    actions.retain(|(name, _)| name != "inline-reply");
    let picture = ["image-data", "image_data"]
        .iter()
        .find_map(|key| save_picture(&find_hint(key)?, id, runtime_folder));
    let picture = picture
        .or_else(|| Some(path_of_address(&text_hint("image-path"))).filter(|path| !path.is_empty()))
        .or_else(|| save_picture(&find_hint("icon_data")?, id, runtime_folder));
    let process_id = find_hint("sender-pid").and_then(|value| {
        value
            .get::<i64>()
            .or_else(|| value.get::<i32>().map(Into::into))
            .or_else(|| value.get::<u32>().map(Into::into))
    });
    let notification = Notification {
        is_shown_by_other_pill: false,
        id: id.into(),
        time: now(),
        app: read_text(0)?,
        entry: text_hint("desktop-entry"),
        icon: path_of_address(&read_text(2)?),
        picture: picture.unwrap_or_default(),
        title: read_text(3)?.split_whitespace().collect::<Vec<_>>().join(" "),
        body: plain_text(&pieces),
        pieces,
        urgency: match find_hint("urgency").and_then(|value| value.get::<u8>()) {
            Some(0) => Urgency::Low,
            Some(2) => Urgency::Critical,
            _ => Urgency::Normal,
        },
        live: LiveDetails {
            actions,
            reply_placeholder: can_reply.then(|| text_hint("x-kde-reply-placeholder-text")),
            is_resident: bool_hint("resident"),
            is_transient: bool_hint("transient"),
            ..LiveDetails::default()
        },
    };
    Some((
        notification,
        process_id.and_then(|process_id| u32::try_from(process_id).ok()).filter(|process_id| *process_id > 1),
    ))
}

/// Turns a file:// address into a path. Anything else is returned as it is.
fn path_of_address(address: &str) -> String {
    let path = address.starts_with("file://").then(|| gio::File::for_uri(address).path()).flatten();
    path.and_then(|path| path.to_str().map(Into::into)).unwrap_or_else(|| address.into())
}

/// Saves a picture that was sent as pixels, and returns its path. The values are the width, the height, the
/// length of a row in bytes, whether there is transparency, the bits for each colour, the number of colours,
/// and the bytes.
fn save_picture(
    picture_data: &Variant,
    notification_id: u32,
    runtime_folder: &TemporaryFolder,
) -> Option<String> {
    let read_number = |index| picture_data.try_child_value(index)?.get::<i32>();
    let (width, height, row_length, bits_per_color, color_count) =
        (read_number(0)?, read_number(1)?, read_number(2)?, read_number(4)?, read_number(5)?);
    let is_valid_size = (1..=MAX_PICTURE_SIZE).contains(&width) && (1..=MAX_PICTURE_SIZE).contains(&height);
    if !is_valid_size
        || bits_per_color != 8
        || !(3..=4).contains(&color_count)
        || row_length < width * color_count
    {
        return None;
    }
    let (pixels_length, row_length, color_count) =
        ((width * color_count) as usize, row_length as usize, color_count as usize);
    let bytes = picture_data.try_child_value(6)?;
    let bytes = bytes.fixed_array::<u8>().ok()?;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for pixel_row in bytes.chunks(row_length).take(height as usize) {
        for pixel in pixel_row.get(..pixels_length)?.chunks_exact(color_count) {
            pixels.extend([pixel[0], pixel[1], pixel[2], pixel.get(3).copied().unwrap_or(255)]);
        }
    }
    let picture = Picture::new(width as u32, height as u32, pixels)?;
    // Each picture gets a new name, because the bar doesn't read the same path twice.
    let saved_path =
        runtime_folder.save(&format!("{notification_id}-{}.png", now()), |path| picture.save(path));
    let path = saved_path.map_err(|e| eprintln!("a picture: {e}")).ok()?;
    path.to_str().map(Into::into)
}

async fn find_process_id(bus: &DBusConnection, name: &str) -> Option<u32> {
    let arguments = (name,).to_variant();
    let (method, flags) = ("GetConnectionUnixProcessID", DBusCallFlags::NONE);
    let answer = bus.call_future(
        Some(DBUS_ADDRESS.0),
        DBUS_ADDRESS.1,
        DBUS_ADDRESS.0,
        method,
        Some(&arguments),
        None,
        flags,
        CALL_TIME_LIMIT_MS,
    );
    answer.await.ok()?.try_child_value(0)?.get()
}

/// Returns a process and its parents. If a command was run in a terminal, the terminal's window belongs to
/// one of them.
fn process_and_parents(process_id: u32) -> Vec<u32> {
    // The name of the process comes before this, in parentheses, and can contain any characters.
    let find_parent = |id: &u32| {
        let stat = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
        stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok().filter(|id| *id > 1)
    };
    std::iter::successors(Some(process_id), find_parent).take(MAX_PROCESSES).collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn an_apps_notification_is_read() {
        let count = Cell::new(4);
        let runtime_folder = TemporaryFolder::new("notification-test");
        let read_text =
            |text: &str| read_notification(&Variant::parse(None, text).unwrap(), &runtime_folder, &count);
        let text = "('App', uint32 3, 'file:///a%20b.png', ' Hi  there ', '<b>x</b>', ['default', 'Open', 'inline-reply', 'Reply', 'ok', 'OK'],
            {'urgency': <byte 2>, 'sender-pid': <int64 77>, 'resident': <true>, 'x-kde-reply-placeholder-text': <'Say'>}, -1)";
        let (notification, process_id) = read_text(text).unwrap();
        assert_eq!(
            (notification.id, process_id, notification.icon.as_str(), notification.title.as_str()),
            (3, Some(77), "/a b.png", "Hi there")
        );
        assert_eq!(
            notification.live.actions,
            [("default".into(), "Open".into()), ("ok".into(), "OK".into())]
        );
        assert!(
            notification.is_critical()
                && notification.live.is_resident
                && notification.live.reply_placeholder.as_deref() == Some("Say")
        );
        let next_text = "('App', uint32 9, '', 'x', '', @as [], @a{sv} {}, -1)";
        assert_eq!((read_text(next_text).unwrap().0.id, read_text(next_text).unwrap().0.id), (5, 6));
    }

    #[test]
    fn a_process_and_its_parents() {
        let process_ids = process_and_parents(std::process::id());
        assert!(
            process_ids.len() > 1
                && process_ids[0] == std::process::id()
                && process_ids[1] == std::os::unix::process::parent_id()
        );
    }
}
