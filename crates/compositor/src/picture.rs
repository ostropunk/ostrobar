//! Takes still pictures of screens and windows, also of windows that aren't visible on a screen. This uses Wayland's own
//! protocols (ext-foreign-toplevel-list and ext-image-copy-capture), so it works the same for every
//! compositor that supports them. The compositor's adapter tells which window is which
//! ([`Window::toplevel_identifier`]).

use crate::{Compositor, Window};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, memfd_create},
};
use std::{
    fs::File,
    io::{self, BufWriter, Read, Seek, Write},
    os::fd::AsFd,
    path::Path,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
    globals::{BindError, Global, GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::WlCallback,
        wl_output::{self, WlOutput},
        wl_registry::WlRegistry,
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
        ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
        ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};

/// How long to wait for a window to be drawn. A window that takes longer, for example because it is closing,
/// is left out.
const DRAW_TIME_LIMIT: Duration = Duration::from_secs(1);
/// How many times to try in all, when a window changes its size while its picture is taken.
const MAX_TRIES: usize = 3;
/// The largest width and height of a window, in pixels.
const MAX_SIDE_PIXELS: u32 = 16_384;
/// The first version of wl_output that tells the screen's name.
const OUTPUT_VERSION_WITH_NAME: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// The pixels, with one byte each for red, green, blue and alpha.
    pixels: Vec<u8>,
}

impl Picture {
    /// Makes a picture from pixels with one byte each for red, green, blue and alpha. Returns None if the
    /// number of bytes doesn't match the size.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let bytes = u64::from(width) * u64::from(height) * 4;
        (bytes == pixels.len() as u64).then_some(Self { width, height, pixels })
    }

    /// Returns red, green and blue of a pixel, or None outside the picture.
    pub fn color_at(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        let index = (y as usize * self.width as usize + x as usize) * 4;
        let pixel = self.pixels.get(index..index + 3).filter(|_| x < self.width)?;
        pixel.try_into().ok()
    }

    /// Saves the picture as a PNG.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut file = BufWriter::new(File::create(path)?);
        let mut encoder = png::Encoder::new(&mut file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.pixels)?;
        writer.finish()?;
        file.flush()
    }
}

/// Takes a picture of each of these windows, given as [`Window::id`]. The pictures are made smaller to fit in
/// `max_size`, and `on_picture` gets them one by one as they are taken. A window whose picture can't be taken is left
/// out.
///
/// This uses a Wayland connection of its own, so an error here can't harm anything else.
pub fn capture_windows(
    compositor: &dyn Compositor,
    windows: &[String],
    max_size: (u32, u32),
    mut on_picture: impl FnMut(&str, Picture),
) -> io::Result<()> {
    let state = compositor.state()?;
    let connection = Connection::connect_to_env().map_err(io::Error::other)?;
    let (globals, mut events) = registry_queue_init::<CaptureState>(&connection).map_err(io::Error::other)?;
    let queue = events.handle();
    let shm: WlShm = globals.bind(&queue, 1..=1, ()).map_err(to_unsupported_error)?;
    let source_manager: ExtForeignToplevelImageCaptureSourceManagerV1 =
        globals.bind(&queue, 1..=1, ()).map_err(to_unsupported_error)?;
    let capture_manager: ExtImageCopyCaptureManagerV1 =
        globals.bind(&queue, 1..=1, ()).map_err(to_unsupported_error)?;
    let _list: ExtForeignToplevelListV1 = globals.bind(&queue, 1..=1, ()).map_err(to_unsupported_error)?;

    // The compositor lists the existing windows before it answers this request.
    let mut capture_state = CaptureState::default();
    connection.display().sync(&queue, ());
    wait_until(&connection, &mut events, &mut capture_state, |capture_state| capture_state.is_list_complete)?;
    let find_window = |id: &String| state.windows.iter().find(|candidate| candidate.id == *id);
    for Window { id: window_id, toplevel_identifier: identifier, .. } in
        windows.iter().filter_map(find_window)
    {
        let Some((handle, _)) = capture_state
            .windows
            .iter()
            .find(|(_, known_identifier)| known_identifier == identifier)
            .cloned()
        else {
            eprintln!("no picture of a window: the compositor doesn't list it");
            continue;
        };
        let source = source_manager.create_source(&handle, &queue, ());
        let result =
            capture_source(&connection, &mut events, &mut capture_state, (&capture_manager, &shm), &source);
        match result {
            Ok((width, height, format, raw_pixels)) => {
                on_picture(window_id, scale_down(&raw_pixels, (width, height), max_size, format))
            }
            // The connection itself is lost, so the other windows can't be captured either.
            Err(e) if connection.protocol_error().is_some() || e.kind() == io::ErrorKind::BrokenPipe => {
                return Err(e);
            }
            Err(e) => eprintln!("no picture of a window: {e}"),
        }
    }
    Ok(())
}

/// Takes a picture of a screen, such as "DP-1", in the screen's own pixels. It shows what every other capture through the
/// compositor shows, so what is hidden in captures isn't in it.
pub fn capture_screen(screen: &str) -> io::Result<Picture> {
    let connection = Connection::connect_to_env().map_err(io::Error::other)?;
    let (globals, mut events) = registry_queue_init::<CaptureState>(&connection).map_err(io::Error::other)?;
    let queue = events.handle();
    let shm: WlShm = globals.bind(&queue, 1..=1, ()).map_err(to_unsupported_error)?;
    let source_manager: ExtOutputImageCaptureSourceManagerV1 =
        globals.bind(&queue, 1..=1, ()).map_err(to_unsupported_error)?;
    let capture_manager: ExtImageCopyCaptureManagerV1 =
        globals.bind(&queue, 1..=1, ()).map_err(to_unsupported_error)?;
    globals.contents().with_list(|list| {
        let has_name = |global: &&Global| {
            global.interface == WlOutput::interface().name && global.version >= OUTPUT_VERSION_WITH_NAME
        };
        for global in list.iter().filter(has_name) {
            _ = globals.registry().bind::<WlOutput, _, _>(global.name, OUTPUT_VERSION_WITH_NAME, &queue, ());
        }
    });
    let mut capture_state = CaptureState::default();
    connection.display().sync(&queue, ());
    wait_until(&connection, &mut events, &mut capture_state, |capture_state| capture_state.is_list_complete)?;
    let found_output = capture_state.outputs.iter().find(|(_, name)| name == screen);
    let output = found_output.map(|(output, _)| output.clone());
    let output = output.ok_or_else(|| io::Error::other(format!("no screen is called {screen}")))?;
    let source = source_manager.create_source(&output, &queue, ());
    let (width, height, format, raw_pixels) =
        capture_source(&connection, &mut events, &mut capture_state, (&capture_manager, &shm), &source)?;
    Ok(scale_down(&raw_pixels, (width, height), (width, height), format))
}

fn to_unsupported_error(error: BindError) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, format!("the compositor can't take pictures: {error}"))
}

/// Takes one picture of a window or a screen, and tries again if its size changes meanwhile. Returns the same as
/// [`capture_frame`].
fn capture_source(
    connection: &Connection,
    events: &mut EventQueue<CaptureState>,
    capture_state: &mut CaptureState,
    (capture_manager, shm): (&ExtImageCopyCaptureManagerV1, &WlShm),
    source: &ExtImageCaptureSourceV1,
) -> io::Result<(u32, u32, Format, Vec<u8>)> {
    let queue = events.handle();
    let mut try_count = 0;
    let result = loop {
        try_count += 1;
        capture_state.frame = Frame::default();
        // A new session tells the current size.
        let session = capture_manager.create_session(source, Options::empty(), &queue, ());
        let result = capture_frame(connection, events, capture_state, &session, shm);
        session.destroy();
        let is_resized = capture_state.frame.outcome == Some(CaptureOutcome::Resized);
        if result.is_ok() || try_count == MAX_TRIES || !is_resized {
            break result;
        }
    };
    source.destroy();
    result
}

/// Takes one picture. Returns its width, height, format and pixels.
fn capture_frame(
    connection: &Connection,
    events: &mut EventQueue<CaptureState>,
    capture_state: &mut CaptureState,
    session: &ExtImageCopyCaptureSessionV1,
    shm: &WlShm,
) -> io::Result<(u32, u32, Format, Vec<u8>)> {
    let queue = events.handle();
    wait_until(connection, events, capture_state, |capture_state| {
        capture_state.frame.is_described || capture_state.frame.outcome.is_some()
    })?;
    let Frame { size: (width, height), format, .. } = capture_state.frame;
    let format = format.ok_or_else(|| io::Error::other("no format of 8 bits a colour"))?;
    if !(1..=MAX_SIDE_PIXELS).contains(&width) || !(1..=MAX_SIDE_PIXELS).contains(&height) {
        return Err(io::Error::other(format!("it's {width} × {height}")));
    }
    let byte_count = width as usize * height as usize * 4;
    let to_i32 = |value: usize| i32::try_from(value).map_err(io::Error::other);
    let mut file = File::from(memfd_create("ostrobar-picture", MemfdFlags::CLOEXEC)?);
    file.set_len(byte_count as u64)?;
    let pool = shm.create_pool(file.as_fd(), to_i32(byte_count)?, &queue, ());
    let (signed_width, signed_height) = (to_i32(width as usize)?, to_i32(height as usize)?);
    let buffer =
        pool.create_buffer(0, signed_width, signed_height, to_i32(width as usize * 4)?, format, &queue, ());
    let frame = session.create_frame(&queue, ());
    frame.attach_buffer(&buffer);
    frame.damage_buffer(0, 0, signed_width, signed_height);
    frame.capture();
    let wait_result =
        wait_until(connection, events, capture_state, |capture_state| capture_state.frame.outcome.is_some());
    frame.destroy();
    buffer.destroy();
    pool.destroy();
    wait_result?;
    match capture_state.frame.outcome {
        Some(CaptureOutcome::Captured) => {}
        Some(CaptureOutcome::Resized) => return Err(io::Error::other("it changes its size")),
        Some(CaptureOutcome::WindowGone) => return Err(io::Error::other("it's gone")),
        _ => return Err(io::Error::other("the compositor couldn't")),
    }
    let mut raw_pixels = Vec::with_capacity(byte_count);
    file.rewind()?;
    file.read_to_end(&mut raw_pixels)?;
    Ok((width, height, format, raw_pixels))
}

/// Handles the compositor's events, which update `capture_state`, until `is_done` returns true. Returns an error if
/// that takes too long.
fn wait_until(
    connection: &Connection,
    events: &mut EventQueue<CaptureState>,
    capture_state: &mut CaptureState,
    is_done: impl Fn(&CaptureState) -> bool,
) -> io::Result<()> {
    let deadline = Instant::now() + DRAW_TIME_LIMIT;
    loop {
        events.dispatch_pending(capture_state).map_err(io::Error::other)?;
        if is_done(capture_state) {
            return Ok(());
        }
        connection.flush().map_err(io::Error::other)?;
        let Some(read_guard) = events.prepare_read() else { continue };
        let time_left = deadline.saturating_duration_since(Instant::now());
        let time_left = Timespec::try_from(time_left).map_err(io::Error::other)?;
        let ready_count =
            match poll(&mut [PollFd::new(&read_guard.connection_fd(), PollFlags::IN)], Some(&time_left)) {
                Err(rustix::io::Errno::INTR) => continue,
                result => result?,
            };
        if ready_count == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        read_guard.read().map_err(|e| io::Error::new(io::ErrorKind::BrokenPipe, e))?;
    }
}

/// Makes a picture smaller so that it fits in `max_size`. It is never made bigger. Each new pixel is the average
/// of the pixels that it replaces.
fn scale_down(
    raw_pixels: &[u8],
    (width, height): (u32, u32),
    max_size: (u32, u32),
    format: Format,
) -> Picture {
    let scale =
        (f64::from(max_size.0) / f64::from(width)).min(f64::from(max_size.1) / f64::from(height)).min(1.0);
    let scaled = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
    let (new_width, new_height) = (scaled(width), scaled(height));
    // The formats are named after little-endian words, so "argb" is stored as b, g, r, a in memory.
    let (red, blue) = if matches!(format, Format::Abgr8888 | Format::Xbgr8888) { (0, 2) } else { (2, 0) };
    let is_opaque = matches!(format, Format::Xrgb8888 | Format::Xbgr8888);
    let source_range = |index: u32, new_length: u32, source_length: u32| {
        let range_start =
            |index: u32| (u64::from(index) * u64::from(source_length) / u64::from(new_length)) as usize;
        range_start(index)..range_start(index + 1).max(range_start(index) + 1)
    };
    let mut pixels = Vec::with_capacity(new_width as usize * new_height as usize * 4);
    for y in 0..new_height {
        for x in 0..new_width {
            let (mut sum, mut count) = ([0_u32; 4], 0);
            for row in source_range(y, new_height, height) {
                let columns = source_range(x, new_width, width);
                let start = row * width as usize * 4;
                for pixel in raw_pixels[start + columns.start * 4..start + columns.end * 4].as_chunks::<4>().0
                {
                    sum.iter_mut().zip(pixel).for_each(|(sum, byte)| *sum += u32::from(*byte));
                    count += 1;
                }
            }
            let alpha = if is_opaque { 255 * count } else { sum[3] };
            // The compositor's colours are already multiplied by the alpha value, but those in a PNG aren't.
            let color = |sum: u32| (sum * 255).checked_div(alpha).unwrap_or(0).min(255) as u8;
            pixels.extend([color(sum[red]), color(sum[1]), color(sum[blue]), (alpha / count) as u8]);
        }
    }
    Picture { width: new_width, height: new_height, pixels }
}

/// What the compositor has told so far.
#[derive(Default)]
struct CaptureState {
    /// Every window, with the compositor's identifier for it.
    windows: Vec<(ExtForeignToplevelHandleV1, String)>,
    /// Every screen, with its name.
    outputs: Vec<(WlOutput, String)>,
    is_list_complete: bool,
    frame: Frame,
}

/// The picture that is being taken.
#[derive(Default, Clone, Copy)]
struct Frame {
    size: (u32, u32),
    format: Option<Format>,
    is_described: bool,
    outcome: Option<CaptureOutcome>,
}

/// How taking the picture ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureOutcome {
    Captured,
    /// The window has another size than the picture.
    Resized,
    WindowGone,
    Failed,
}

impl Dispatch<ExtForeignToplevelListV1, ()> for CaptureState {
    fn event(
        capture_state: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            capture_state.windows.push((toplevel, String::new()));
        }
    }

    event_created_child!(CaptureState, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for CaptureState {
    fn event(
        capture_state: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                let known_window = capture_state
                    .windows
                    .iter_mut()
                    .find(|(known_handle, _)| known_handle.id() == handle.id());
                known_window.into_iter().for_each(|known_window| known_window.1.clone_from(&identifier));
            }
            ext_foreign_toplevel_handle_v1::Event::Closed => {
                capture_state.windows.retain(|(known_handle, _)| known_handle.id() != handle.id());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for CaptureState {
    fn event(
        capture_state: &mut Self,
        output: &WlOutput,
        event: wl_output::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            capture_state.outputs.push((output.clone(), name));
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for CaptureState {
    fn event(
        capture_state: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        let frame = &mut capture_state.frame;
        match event {
            Event::BufferSize { width, height } => frame.size = (width, height),
            Event::ShmFormat { format: WEnum::Value(format) }
                if matches!(
                    format,
                    Format::Argb8888 | Format::Xrgb8888 | Format::Abgr8888 | Format::Xbgr8888
                ) =>
            {
                frame.format.get_or_insert(format);
            }
            Event::Done => frame.is_described = true,
            Event::Stopped => frame.outcome = Some(CaptureOutcome::WindowGone),
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for CaptureState {
    fn event(
        capture_state: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        capture_state.frame.outcome = Some(match event {
            Event::Ready => CaptureOutcome::Captured,
            Event::Failed { reason: WEnum::Value(FailureReason::BufferConstraints) } => {
                CaptureOutcome::Resized
            }
            Event::Failed { reason: WEnum::Value(FailureReason::Stopped) } => CaptureOutcome::WindowGone,
            Event::Failed { .. } => CaptureOutcome::Failed,
            _ => return,
        });
    }
}

impl Dispatch<WlCallback, ()> for CaptureState {
    fn event(
        capture_state: &mut Self,
        _: &WlCallback,
        _: <WlCallback as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        capture_state.is_list_complete = true;
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for CaptureState {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(CaptureState: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(CaptureState: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(CaptureState: ExtImageCaptureSourceV1);
delegate_noop!(CaptureState: ExtImageCopyCaptureManagerV1);
delegate_noop!(CaptureState: WlShmPool);
delegate_noop!(CaptureState: ignore WlShm);
delegate_noop!(CaptureState: ignore WlBuffer);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_down_pixels_are_averages() {
        // Two pixels next to each other, with blue 100 and 200. The fourth byte has no meaning in this
        // format.
        let raw_pixels = [100, 0, 40, 7, 200, 0, 60, 9];
        let picture = scale_down(&raw_pixels, (2, 1), (1, 1), Format::Xrgb8888);
        assert_eq!((picture.width, picture.height, &picture.pixels[..]), (1, 1, &[50, 0, 150, 255][..]));
        let swapped_picture = scale_down(&raw_pixels, (2, 1), (1, 1), Format::Xbgr8888);
        assert_eq!(swapped_picture.pixels, [150, 0, 50, 255], "the colours in the other order");
    }

    #[test]
    fn a_pixel_outside_the_picture_has_no_color() {
        let picture = Picture::new(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]).unwrap();
        assert_eq!((picture.color_at(0, 0), picture.color_at(1, 0)), (Some([1, 2, 3]), Some([4, 5, 6])));
        assert_eq!((picture.color_at(2, 0), picture.color_at(0, 1)), (None, None));
    }

    #[test]
    fn half_transparent_pixels_keep_their_color() {
        let picture = scale_down(&[0, 0, 128, 128], (1, 1), (9, 9), Format::Argb8888);
        assert_eq!((picture.width, picture.pixels), (1, vec![255, 0, 0, 128]), "never bigger");
        let transparent_picture = scale_down(&[0, 0, 0, 0], (1, 1), (1, 1), Format::Argb8888);
        assert_eq!(transparent_picture.pixels, [0, 0, 0, 0]);
    }

    #[test]
    fn proportions_are_kept() {
        let raw_pixels = vec![9; 1000 * 300 * 4];
        let picture = scale_down(&raw_pixels, (1000, 300), (512, 320), Format::Xrgb8888);
        assert_eq!((picture.width, picture.height), (512, 154));
        assert!(picture.pixels.chunks(4).all(|pixel| pixel == [9, 9, 9, 255]));
    }
}
