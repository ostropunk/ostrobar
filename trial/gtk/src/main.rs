//! The trial in GTK 4: a layer window per screen, with the box of three pills in it.

mod canvas;
mod centred;
mod nodes;
mod stage;

use gtk::{gdk, glib, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::Cell;
use trial_common::{BAR, Command, WINDOW};

fn main() -> glib::ExitCode {
    let bottom = std::env::args().any(|a| a == "--bottom");
    let (send, receive) = async_channel::unbounded();
    trial_common::listen(move |c| _ = send.send_blocking(c));
    let app = gtk::Application::builder()
        .application_id("se.ostrobar.Trial")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        let display = gdk::Display::default().expect("a display");
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let monitors = display.monitors();
        let stages: Vec<_> = (0..monitors.n_items())
            .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
            .filter(|m| trial_common::on_screen(m.connector().as_deref().unwrap_or_default()))
            .map(|monitor| window(app, &monitor, bottom))
            .collect();
        let (receive, app) = (receive.clone(), app.clone());
        glib::spawn_future_local(async move {
            while let Ok(command) = receive.recv().await {
                // a test's commands go to the first screen
                let stage = &stages[0];
                match command {
                    Command::Open(pill, part) => stage.open(pill, part),
                    Command::Close => stage.close(),
                    Command::Update => stage.play_updates(),
                    Command::Quit => app.quit(),
                }
            }
        });
    });
    app.run_with_args::<&str>(&[])
}

fn window(app: &gtk::Application, monitor: &gdk::Monitor, bottom: bool) -> stage::Stage {
    let window = gtk::ApplicationWindow::new(app);
    window.init_layer_shell();
    window.set_namespace(Some("ostrobar-trial"));
    window.set_layer(Layer::Top);
    window.set_monitor(Some(monitor));
    window.set_anchor(Edge::Left, true);
    window.set_anchor(Edge::Right, true);
    window.set_anchor(if bottom { Edge::Bottom } else { Edge::Top }, true);
    window.set_exclusive_zone(if trial_common::guest() { 0 } else { BAR as i32 });
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_default_height((WINDOW as i32).min(monitor.geometry().height()));

    let stage = stage::Stage::new(trial_common::pills(), bottom);
    window.set_child(Some(&stage));

    // Opened, the card takes the keyboard, and holds it until the pointer comes onto it: let go of
    // before that, Hyprland gives it to the window under the pointer. After that a click elsewhere
    // takes it, and losing it closes the card.
    stage.connect_pinned({
        let window = window.clone();
        move |pinned| {
            window.set_keyboard_mode(if pinned && !trial_common::guest() {
                KeyboardMode::Exclusive
            } else {
                KeyboardMode::None
            })
        }
    });
    let over = gtk::EventControllerMotion::new();
    over.connect_motion({
        let (window, stage) = (window.clone(), stage.clone());
        move |_, _, _| {
            if window.is_active() && stage.pinned() && window.keyboard_mode() == KeyboardMode::Exclusive {
                window.set_keyboard_mode(KeyboardMode::OnDemand);
            }
        }
    });
    window.add_controller(over);
    let had = Cell::new(false);
    window.connect_is_active_notify({
        let stage = stage.clone();
        move |window| {
            // a drop-down's list is a window of its own, and has the keyboard meanwhile
            let list = GtkWindowExt::focus(window).and_then(|w| w.native());
            if list.is_some_and(|n| n.is::<gtk::Popover>()) {
                return;
            }
            if had.replace(window.is_active()) && !window.is_active() {
                stage.close();
            }
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed({
        let stage = stage.clone();
        move |_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            stage.close();
            glib::Propagation::Stop
        }
    });
    window.add_controller(keys);
    window.present();
    stage
}
