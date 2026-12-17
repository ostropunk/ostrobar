//! Whether the user is away: no input for a while. The compositor tells (ext-idle-notify); a film playing isn't away.

use std::{cell::RefCell, thread, time::Duration};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{Event, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

pub struct Idle {
    connection: Connection,
    queue: QueueHandle<Told>,
    notifier: ExtIdleNotifierV1,
    seat: WlSeat,
    notice: RefCell<Option<(Duration, ExtIdleNotificationV1)>>,
    away: async_channel::Sender<bool>,
}

/// Who's told when the user leaves and comes back.
struct Told(async_channel::Sender<bool>);

impl Idle {
    /// None: the compositor can't tell.
    pub fn new(away: async_channel::Sender<bool>) -> Option<Self> {
        Self::connect(away).map_err(|e| log::warn!("being away isn't noticed: {e}")).ok()
    }

    fn connect(away: async_channel::Sender<bool>) -> Result<Self, Box<dyn std::error::Error>> {
        let connection = Connection::connect_to_env()?;
        let (globals, events) = registry_queue_init::<Told>(&connection)?;
        let queue = events.handle();
        let (notifier, seat) = (globals.bind(&queue, 1..=1, ())?, globals.bind(&queue, 1..=1, ())?);
        let told = Told(away.clone());
        thread::Builder::new().name("idle".into()).spawn(move || listen(events, told))?;
        Ok(Self { connection, queue, notifier, seat, notice: RefCell::default(), away })
    }

    /// Away after this long. None: never.
    pub fn set(&self, after: Option<Duration>) {
        let mut notice = self.notice.borrow_mut();
        if notice.as_ref().map(|(after, _)| *after) == after {
            return;
        }
        if let Some((_, old)) = notice.take() {
            old.destroy();
            // (it can't tell any more that they're back)
            _ = self.away.try_send(false);
        }
        *notice = after.map(|after| {
            let ms = u32::try_from(after.as_millis()).unwrap_or(u32::MAX);
            (after, self.notifier.get_idle_notification(ms, &self.seat, &self.queue, ()))
        });
        if let Err(e) = self.connection.flush() {
            log::warn!("being away isn't noticed: {e}");
        }
    }
}

fn listen(mut events: EventQueue<Told>, mut told: Told) {
    while events.blocking_dispatch(&mut told).is_ok() {}
}

impl Dispatch<ExtIdleNotificationV1, ()> for Told {
    fn event(
        told: &mut Self,
        _: &ExtIdleNotificationV1,
        event: Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            Event::Idled => _ = told.0.try_send(true),
            Event::Resumed => _ = told.0.try_send(false),
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Told {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Told: ExtIdleNotifierV1);
delegate_noop!(Told: ignore WlSeat);
