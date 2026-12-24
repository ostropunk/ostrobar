//! Follows whether the user is away, which means no input for a while. The compositor tells the bar through
//! the protocol ext-idle-notify. A user who is watching a film doesn't count as away.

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

pub struct IdleWatcher {
    connection: Connection,
    queue_handle: QueueHandle<IdleEventHandler>,
    notifier: ExtIdleNotifierV1,
    seat: WlSeat,
    notification: RefCell<Option<(Duration, ExtIdleNotificationV1)>>,
    away_sender: async_channel::Sender<bool>,
}

/// Gets the compositor's events. It sends true when the user leaves and false when they come back.
struct IdleEventHandler(async_channel::Sender<bool>);

impl IdleWatcher {
    /// Returns None if the compositor can't tell whether the user is away.
    pub fn new(away_sender: async_channel::Sender<bool>) -> Option<Self> {
        Self::connect(away_sender).map_err(|e| log::warn!("being away isn't noticed: {e}")).ok()
    }

    fn connect(away_sender: async_channel::Sender<bool>) -> Result<Self, Box<dyn std::error::Error>> {
        let connection = Connection::connect_to_env()?;
        let (globals, events) = registry_queue_init::<IdleEventHandler>(&connection)?;
        let queue_handle = events.handle();
        let (notifier, seat) =
            (globals.bind(&queue_handle, 1..=1, ())?, globals.bind(&queue_handle, 1..=1, ())?);
        let event_handler = IdleEventHandler(away_sender.clone());
        thread::Builder::new().name("idle".into()).spawn(move || dispatch_events(events, event_handler))?;
        Ok(Self { connection, queue_handle, notifier, seat, notification: RefCell::default(), away_sender })
    }

    /// Sets how long there must be no input before the user counts as away. None means never.
    pub fn set_delay(&self, delay: Option<Duration>) {
        let mut notification = self.notification.borrow_mut();
        if notification.as_ref().map(|(old_delay, _)| *old_delay) == delay {
            return;
        }
        if let Some((_, old_notification)) = notification.take() {
            old_notification.destroy();
            // The old notice can no longer tell that the user is back, so that is done here.
            _ = self.away_sender.try_send(false);
        }
        *notification = delay.map(|delay| {
            let ms = u32::try_from(delay.as_millis()).unwrap_or(u32::MAX);
            (delay, self.notifier.get_idle_notification(ms, &self.seat, &self.queue_handle, ()))
        });
        if let Err(e) = self.connection.flush() {
            log::warn!("being away isn't noticed: {e}");
        }
    }
}

fn dispatch_events(mut events: EventQueue<IdleEventHandler>, mut event_handler: IdleEventHandler) {
    while events.blocking_dispatch(&mut event_handler).is_ok() {}
}

impl Dispatch<ExtIdleNotificationV1, ()> for IdleEventHandler {
    fn event(
        handler: &mut Self,
        _: &ExtIdleNotificationV1,
        event: Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            Event::Idled => _ = handler.0.try_send(true),
            Event::Resumed => _ = handler.0.try_send(false),
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for IdleEventHandler {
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

delegate_noop!(IdleEventHandler: ExtIdleNotifierV1);
delegate_noop!(IdleEventHandler: ignore WlSeat);
