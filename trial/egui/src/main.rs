//! The trial in egui. What GTK brings along is ours here: the layer window, GL, keys, the pointer,
//! scaling, the input method and the way to the screen reader.

mod nodes;
mod shapes;
mod stage;

use accesskit_unix::Adapter;
use egui::{Event, ImeEvent, Key, accesskit, pos2, vec2};
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext},
    display::{Display, DisplayApiPreference},
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region},
    delegate_dispatch2, delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{EventLoop, LoopHandle, channel},
        calloop_wayland_source::WaylandSource,
        client::{
            Connection, Proxy, QueueHandle,
            globals::registry_queue_init,
            protocol::{
                wl_keyboard::WlKeyboard, wl_output, wl_pointer::WlPointer, wl_seat::WlSeat,
                wl_surface::WlSurface,
            },
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
};
use stage::Stage;
use std::{
    num::NonZeroU32,
    ptr::NonNull,
    sync::Arc,
    time::{Duration, Instant},
};
use trial_common::{BAR, Command, WINDOW};
use wayland_protocols::wp::{
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    text_input::zv3::client::{
        zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        zwp_text_input_v3::{self, ContentHint, ContentPurpose, ZwpTextInputV3},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

enum Asked {
    Command(Command),
    /// A screen reader came (None) or did something in window n.
    Reader(usize, Option<accesskit::ActionRequest>),
}

struct Gl {
    display: Display,
    config: glutin::config::Config,
    context: PossiblyCurrentContext,
    glow: Arc<egui_glow::glow::Context>,
}

struct Win {
    layer: LayerSurface,
    viewport: WpViewport,
    surface: Option<(Surface<WindowSurface>, egui_glow::Painter)>,
    ctx: egui::Context,
    stage: Stage,
    size: (f32, f32),
    scale: f32,
    events: Vec<Event>,
    /// A frame is on its way to the screen: the next is drawn when it's there.
    waiting: bool,
    dirty: bool,
    again: Option<Instant>,
    adapter: Adapter,
    keyboard: KeyboardInteractivity,
    focused: bool,
    region: Vec<trial_common::Rect>,
    ime: Option<(egui::Rect, bool)>,
}

#[derive(Default)]
struct Pending {
    preedit: String,
    commit: Option<String>,
    delete: (u32, u32),
}

struct App {
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    compositor: CompositorState,
    shell: LayerShell,
    scales: Option<WpFractionalScaleManagerV1>,
    viewporter: WpViewporter,
    texts: Option<ZwpTextInputManagerV3>,
    text: Option<ZwpTextInputV3>,
    pending: Pending,
    composing: bool,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    modifiers: egui::Modifiers,
    gl: Gl,
    wins: Vec<Win>,
    bottom: bool,
    start: Instant,
    send: channel::Sender<Asked>,
    handle: LoopHandle<'static, App>,
    done: bool,
}

fn main() {
    let conn = Connection::connect_to_env().expect("Wayland");
    let (globals, queue) = registry_queue_init(&conn).expect("the registry");
    let qh: QueueHandle<App> = queue.handle();
    let mut events: EventLoop<'static, App> = EventLoop::try_new().expect("a loop");
    let handle = events.handle();
    WaylandSource::new(conn.clone(), queue).insert(handle.clone()).expect("the Wayland source");
    let (send, receive) = channel::channel();
    let commands = send.clone();
    trial_common::listen(move |c| _ = commands.send(Asked::Command(c)));
    let insert = handle.insert_source(receive, |event, (), app| {
        if let channel::Event::Msg(asked) = event {
            app.asked(asked);
        }
    });
    insert.expect("the channel");

    let mut app = App {
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh).expect("wl_compositor"),
        shell: LayerShell::bind(&globals, &qh).expect("the layer shell"),
        scales: globals.bind(&qh, 1..=1, Own).ok(),
        viewporter: globals.bind(&qh, 1..=1, Own).expect("wp_viewporter"),
        texts: globals.bind(&qh, 1..=1, Own).ok(),
        text: None,
        pending: Pending::default(),
        composing: false,
        keyboard: None,
        pointer: None,
        modifiers: egui::Modifiers::NONE,
        gl: gl(&conn),
        wins: vec![],
        bottom: std::env::args().any(|a| a == "--bottom"),
        start: Instant::now(),
        send,
        handle,
        done: false,
    };
    while !app.done {
        let now = Instant::now();
        let wait = app.wins.iter().filter_map(|w| w.again).min().map(|at| at.saturating_duration_since(now));
        events.dispatch(wait, &mut app).expect("dispatch");
        let now = Instant::now();
        for i in 0..app.wins.len() {
            let win = &mut app.wins[i];
            if win.again.is_some_and(|at| at <= now) {
                win.again = None;
                win.dirty = true;
            }
            if win.dirty && !win.waiting && win.size.0 > 0.0 {
                app.draw(i, &qh);
            }
        }
    }
}

#[allow(unsafe_code)]
fn gl(conn: &Connection) -> Gl {
    let raw = NonNull::new(conn.backend().display_ptr().cast()).expect("the display");
    let raw = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(raw));
    unsafe {
        let display = Display::new(raw, DisplayApiPreference::Egl).expect("EGL");
        let template =
            ConfigTemplateBuilder::new().with_alpha_size(8).with_depth_size(0).with_stencil_size(0).build();
        let config = display.find_configs(template).expect("configs").next().expect("a config");
        let attributes = ContextAttributesBuilder::new().with_context_api(ContextApi::Gles(None)).build(None);
        let context = display.create_context(&config, &attributes).expect("a context");
        let context = context.treat_as_possibly_current();
        let PossiblyCurrentContext::Egl(egl) = &context;
        egl.make_current_surfaceless().expect("surfaceless");
        let glow = egui_glow::glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s));
        Gl { display, config, context, glow: Arc::new(glow) }
    }
}

/// The system's fonts, as egui has no fontconfig: each is named here, and mapped, not read.
#[allow(unsafe_code)]
fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::empty();
    let mut add = |name: &str, pattern: &str, families: &[&str]| {
        let found = std::process::Command::new("fc-match")
            .args(["-f", "%{file}", pattern])
            .output()
            .expect("fc-match");
        let file = std::fs::File::open(String::from_utf8_lossy(&found.stdout).as_ref()).expect("a font");
        let map: &'static memmap2::Mmap =
            Box::leak(Box::new(unsafe { memmap2::Mmap::map(&file) }.expect("mapped")));
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(map)));
        for family in families {
            let family = match *family {
                "text" => egui::FontFamily::Proportional,
                "mono" => egui::FontFamily::Monospace,
                other => egui::FontFamily::Name(other.into()),
            };
            fonts.families.entry(family).or_default().push(name.into());
        }
    };
    add("sans", "Noto Sans:regular", &["text", "mono"]);
    add("sans bold", "Noto Sans:bold", &["bold"]);
    add("icons", "Symbols Nerd Font", &["text"]);
    add("cjk", "Noto Sans CJK JP", &["text"]);
    fonts
}

fn style(ctx: &egui::Context) {
    use nodes::named;
    let mut style = egui::Style { visuals: egui::Visuals::dark(), ..Default::default() };
    style.spacing.interact_size.y = trial_common::ROW;
    let v = &mut style.visuals;
    v.override_text_color = Some(named("text"));
    v.selection.bg_fill = named("bgSelect");
    v.window_fill = named("bg");
    v.panel_fill = egui::Color32::TRANSPARENT;
    v.extreme_bg_color = named("bgRaised");
    v.slider_trailing_fill = true;
    for (w, c) in [
        (&mut v.widgets.inactive, "bgHigh"),
        (&mut v.widgets.hovered, "border"),
        (&mut v.widgets.active, "border"),
    ] {
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke) = (named(c), named(c), egui::Stroke::NONE);
    }
    v.selection.stroke = egui::Stroke::NONE;
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

struct Reader(usize, channel::Sender<Asked>);
impl accesskit::ActivationHandler for Reader {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        _ = self.1.send(Asked::Reader(self.0, None));
        None
    }
}
impl accesskit::ActionHandler for Reader {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        _ = self.1.send(Asked::Reader(self.0, Some(request)));
    }
}
impl accesskit::DeactivationHandler for Reader {
    fn deactivate_accessibility(&mut self) {}
}

impl App {
    fn window(&mut self, output: &wl_output::WlOutput, qh: &QueueHandle<Self>) {
        let surface = self.compositor.create_surface(qh);
        if let Some(scales) = &self.scales {
            scales.get_fractional_scale(&surface, qh, ScaleOf(surface.clone()));
        }
        let viewport = self.viewporter.get_viewport(&surface, qh, Own);
        let layer =
            self.shell.create_layer_surface(qh, surface, Layer::Top, Some("ostrobar-trial"), Some(output));
        let edge = if self.bottom { Anchor::BOTTOM } else { Anchor::TOP };
        layer.set_anchor(edge | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, WINDOW as u32);
        layer.set_exclusive_zone(BAR as i32);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts());
        style(&ctx);
        let n = self.wins.len();
        let reader = || Reader(n, self.send.clone());
        self.wins.push(Win {
            layer,
            viewport,
            surface: None,
            ctx,
            stage: Stage::new(trial_common::pills(), self.bottom),
            size: (0.0, 0.0),
            scale: 1.0,
            events: vec![],
            waiting: false,
            dirty: true,
            again: None,
            adapter: Adapter::new(reader(), reader(), reader()),
            keyboard: KeyboardInteractivity::None,
            focused: false,
            region: vec![],
            ime: None,
        });
    }

    fn asked(&mut self, asked: Asked) {
        match asked {
            Asked::Command(Command::Quit) => self.done = true,
            Asked::Command(command) => {
                let win = &mut self.wins[0];
                match command {
                    Command::Open(pill, part) => win.stage.open(pill, part),
                    Command::Close => win.stage.close(),
                    Command::Update => win.stage.play_updates(),
                    Command::Quit => {}
                }
                win.dirty = true;
            }
            Asked::Reader(n, request) => {
                let win = &mut self.wins[n];
                win.ctx.enable_accesskit();
                win.events.extend(request.map(Event::AccessKitActionRequest));
                win.dirty = true;
            }
        }
    }

    #[allow(unsafe_code)]
    fn draw(&mut self, i: usize, qh: &QueueHandle<Self>) {
        let began = Instant::now();
        let (gl, win) = (&self.gl, &mut self.wins[i]);
        let wl = win.layer.wl_surface().clone();
        let px = ((win.size.0 * win.scale).round() as u32, (win.size.1 * win.scale).round() as u32);
        let (w, h) = (NonZeroU32::new(px.0).expect("wide"), NonZeroU32::new(px.1).expect("high"));
        let (surface, painter) = win.surface.get_or_insert_with(|| {
            let raw = NonNull::new(wl.id().as_ptr().cast()).expect("the surface");
            let raw = RawWindowHandle::Wayland(WaylandWindowHandle::new(raw));
            let attributes = SurfaceAttributesBuilder::<WindowSurface>::new().build(raw, w, h);
            let surface =
                unsafe { gl.display.create_window_surface(&gl.config, &attributes) }.expect("a surface");
            gl.context.make_current(&surface).expect("current");
            _ = surface.set_swap_interval(&gl.context, SwapInterval::DontWait);
            let painter = egui_glow::Painter::new(gl.glow.clone(), "", None, false).expect("a painter");
            (surface, painter)
        });
        gl.context.make_current(surface).expect("current");
        surface.resize(&gl.context, w, h);

        win.dirty = false;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(win.size.0, win.size.1))),
            time: Some(self.start.elapsed().as_secs_f64()),
            events: std::mem::take(&mut win.events),
            focused: win.focused,
            ..Default::default()
        };
        if let Some(v) = input.viewports.get_mut(&egui::ViewportId::ROOT) {
            v.native_pixels_per_point = Some(win.scale);
        }
        let stage = &mut win.stage;
        let mut out = win.ctx.run_ui(input, |ui| stage.ui(ui));
        let shapes = win.ctx.tessellate(out.shapes, out.pixels_per_point);
        painter.clear([px.0, px.1], [0.0; 4]);
        painter.paint_and_update_textures(
            [px.0, px.1],
            out.pixels_per_point,
            &shapes,
            &mut out.textures_delta,
        );

        if let Some(update) = out.platform_output.accesskit_update.take() {
            win.adapter.update_if_active(|| update);
        }
        // the keyboard: held until the pointer comes onto the card, as in the GTK trial
        let want = match (win.stage.pinned(), win.keyboard) {
            (false, _) => KeyboardInteractivity::None,
            (true, KeyboardInteractivity::None) => KeyboardInteractivity::Exclusive,
            (true, now) => now,
        };
        if want != win.keyboard {
            win.keyboard = want;
            win.layer.set_keyboard_interactivity(want);
        }
        if win.region != win.stage.input
            && let Ok(region) = Region::new(&self.compositor)
        {
            win.region.clone_from(&win.stage.input);
            for r in &win.region {
                region.add(r.x as i32, r.y as i32, r.w.ceil() as i32, r.h.ceil() as i32);
            }
            wl.set_input_region(Some(region.wl_region()));
        }
        win.viewport.set_destination(win.size.0 as i32, win.size.1 as i32);
        wl.frame(qh, FrameCallbackData(wl.clone()));
        win.waiting = true;
        surface.swap_buffers(&gl.context).expect("swapped");
        if began.elapsed() > Duration::from_millis(13) {
            eprintln!("frames: one took {} ms to draw", began.elapsed().as_millis());
        }

        let delay =
            out.viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        if delay.is_zero() {
            win.dirty = true;
        } else if delay < Duration::from_secs(3600) {
            win.again = Some(Instant::now() + delay);
        }
        let ime =
            out.platform_output.ime.map(|ime| (ime.cursor_rect, ime.purpose == egui::IMEPurpose::Password));
        self.input_method(i, ime);
    }

    /// Tells the input method where the cursor is, and when there's a field at all.
    fn input_method(&mut self, i: usize, now: Option<(egui::Rect, bool)>) {
        let win = &mut self.wins[i];
        let Some(text) = &self.text else { return };
        if win.ime == now || !win.focused {
            return;
        }
        let was = std::mem::replace(&mut win.ime, now);
        let Some((at, secret)) = now else {
            text.disable();
            text.commit();
            return;
        };
        if was.is_none_or(|w| w.1 != secret) {
            text.enable();
            let (hint, purpose) = if secret {
                (ContentHint::HiddenText | ContentHint::SensitiveData, ContentPurpose::Password)
            } else {
                (ContentHint::None, ContentPurpose::Normal)
            };
            text.set_content_type(hint, purpose);
        }
        text.set_cursor_rectangle(
            at.min.x as i32,
            at.min.y as i32,
            at.width().max(1.0) as i32,
            at.height() as i32,
        );
        text.commit();
    }

    fn win(&mut self, surface: &WlSurface) -> Option<&mut Win> {
        self.wins.iter_mut().find(|w| w.layer.wl_surface() == surface)
    }

    fn key(&mut self, event: &KeyEvent, pressed: bool) {
        let modifiers = self.modifiers;
        let Some(win) = self.wins.iter_mut().find(|w| w.focused) else { return };
        win.dirty = true;
        if event.keysym == Keysym::Escape {
            if pressed {
                win.stage.close();
            }
            return;
        }
        let key = match event.keysym {
            Keysym::Tab | Keysym::ISO_Left_Tab => Some(Key::Tab),
            Keysym::Return | Keysym::KP_Enter => Some(Key::Enter),
            Keysym::BackSpace => Some(Key::Backspace),
            Keysym::Delete => Some(Key::Delete),
            Keysym::Left => Some(Key::ArrowLeft),
            Keysym::Right => Some(Key::ArrowRight),
            Keysym::Up => Some(Key::ArrowUp),
            Keysym::Down => Some(Key::ArrowDown),
            Keysym::Home => Some(Key::Home),
            Keysym::End => Some(Key::End),
            Keysym::space => Some(Key::Space),
            sym => sym.key_char().and_then(|c| Key::from_name(&c.to_uppercase().to_string())),
        };
        if let Some(key) = key {
            win.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
        }
        if let Some(text) = event.utf8.as_ref().filter(|t| pressed && !t.chars().any(char::is_control))
            && !modifiers.ctrl
            && !modifiers.alt
        {
            win.events.push(Event::Text(text.clone()));
        }
    }
}

/// Our own objects of protocols the toolkit under us doesn't cover.
struct Own;
struct ScaleOf(WlSurface);

macro_rules! quiet {
    ($($what:ty),*) => { $(impl Dispatch2<$what, App> for Own {
        fn event(&self, _: &mut App, _: &$what, _: <$what as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
    })* };
}
quiet!(WpFractionalScaleManagerV1, WpViewporter, WpViewport, ZwpTextInputManagerV3);

impl Dispatch2<WpFractionalScaleV1, App> for ScaleOf {
    fn event(
        &self,
        app: &mut App,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && let Some(win) = app.win(&self.0)
        {
            win.scale = scale as f32 / 120.0;
            win.dirty = true;
        }
    }
}

impl Dispatch2<ZwpTextInputV3, App> for Own {
    fn event(
        &self,
        app: &mut App,
        _: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        use zwp_text_input_v3::Event as E;
        match event {
            E::Leave { .. } => app.wins.iter_mut().for_each(|w| w.ime = None),
            E::PreeditString { text, .. } => app.pending.preedit = text.unwrap_or_default(),
            E::CommitString { text } => app.pending.commit = text,
            E::DeleteSurroundingText { before_length, after_length } => {
                app.pending.delete = (before_length, after_length)
            }
            E::Done { .. } => {
                let pending = std::mem::take(&mut app.pending);
                let composed = std::mem::replace(&mut app.composing, !pending.preedit.is_empty());
                let Some(win) = app.wins.iter_mut().find(|w| w.focused) else { return };
                if pending.delete != (0, 0) {
                    let (before_chars, after_chars) = (pending.delete.0 as usize, pending.delete.1 as usize);
                    win.events.push(Event::Ime(ImeEvent::DeleteSurrounding { before_chars, after_chars }));
                }
                if let Some(text) = pending.commit {
                    win.events.push(Event::Ime(ImeEvent::Commit(text)));
                }
                if composed || !pending.preedit.is_empty() {
                    let preedit = ImeEvent::Preedit { text: pending.preedit, active_range_chars: None };
                    win.events.push(Event::Ime(preedit));
                }
                win.dirty = true;
            }
            _ => {}
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: i32) {}
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        if let Some(win) = self.win(surface) {
            win.waiting = false;
        }
    }
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.window(&output, qh);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {}
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        c: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(win) = self.win(layer.wl_surface()) {
            win.size = (c.new_size.0 as f32, c.new_size.1 as f32);
            win.dirty = true;
            let r = accesskit::Rect::new(0.0, 0.0, win.size.0.into(), win.size.1.into());
            win.adapter.set_root_window_bounds(r, r);
        }
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            let repeat = Box::new(|app: &mut App, _: &WlKeyboard, event: KeyEvent| app.key(&event, true));
            let keyboard = self.seats.get_keyboard_with_repeat(qh, &seat, None, self.handle.clone(), repeat);
            self.keyboard = keyboard.ok();
            self.text = self.texts.as_ref().map(|t| t.get_text_input(&seat, qh, Own));
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seats.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        s: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        if let Some(win) = self.win(s) {
            win.focused = true;
            win.dirty = true;
            win.events.push(Event::WindowFocused(true));
            win.adapter.update_window_focus_state(true);
        }
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, s: &WlSurface, _: u32) {
        if let Some(win) = self.win(s) {
            win.focused = false;
            win.dirty = true;
            win.events.push(Event::WindowFocused(false));
            win.adapter.update_window_focus_state(false);
            win.stage.close();
        }
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, event: KeyEvent) {
        self.key(&event, true);
    }
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, event: KeyEvent) {
        self.key(&event, true);
    }
    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(&event, false);
    }
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        m: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.modifiers =
            egui::Modifiers { alt: m.alt, ctrl: m.ctrl, shift: m.shift, mac_cmd: false, command: m.ctrl };
        for win in &mut self.wins {
            win.events.push(Event::ModifiersChanged(self.modifiers));
        }
    }
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        let modifiers = self.modifiers;
        for event in events {
            let Some(win) = self.win(&event.surface) else { continue };
            let pos = pos2(event.position.0 as f32, event.position.1 as f32);
            win.dirty = true;
            let button = |button: u32, pressed| {
                let button = match button {
                    0x110 => egui::PointerButton::Primary,
                    0x111 => egui::PointerButton::Secondary,
                    _ => egui::PointerButton::Middle,
                };
                Event::PointerButton { pos, button, pressed, modifiers }
            };
            match event.kind {
                PointerEventKind::Enter { .. } => win.events.push(Event::PointerMoved(pos)),
                PointerEventKind::Motion { .. } => {
                    win.events.push(Event::PointerMoved(pos));
                    if win.focused && win.keyboard == KeyboardInteractivity::Exclusive {
                        win.keyboard = KeyboardInteractivity::OnDemand;
                        win.layer.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
                        win.layer.commit();
                    }
                }
                PointerEventKind::Leave { .. } => win.events.push(Event::PointerGone),
                PointerEventKind::Press { button: b, .. } => win.events.push(button(b, true)),
                PointerEventKind::Release { button: b, .. } => win.events.push(button(b, false)),
                PointerEventKind::Axis { horizontal, vertical, .. } => win.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(-horizontal.absolute as f32, -vertical.absolute as f32),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers,
                }),
            }
        }
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}
delegate_registry!(App);
delegate_dispatch2!(App);
