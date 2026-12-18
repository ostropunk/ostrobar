//! Still pictures of windows, also of those that aren't on a screen. By Wayland's own protocols
//! (ext-foreign-toplevel-list, ext-image-copy-capture), the same for every compositor that has them; which window is
//! which is the adapter's to say ([`Window::identifier`]).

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
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_callback::WlCallback,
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
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};

/// A window that isn't drawn by then (it's closing) is left out.
const PATIENCE: Duration = Duration::from_secs(1);
/// A window that changes its size meanwhile is asked again, this many times in all.
const TRIES: usize = 3;
/// No window is wider or higher than this.
const MOST: u32 = 16_384;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and how solid, a byte each.
    pixels: Vec<u8>,
}

impl Picture {
    /// Red, green, blue and how solid, a byte each. None: that's not as many as there should be.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let bytes = u64::from(width) * u64::from(height) * 4;
        (bytes == pixels.len() as u64).then_some(Self { width, height, pixels })
    }

    /// As a PNG.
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

/// A picture of each of these windows (by [`Window::id`]), made smaller to fit in `size`; `each` gets them as they're taken. One that
/// can't be taken is left out. The connection is its own: whatever goes wrong here harms nothing else.
pub fn take(
    compositor: &dyn Compositor,
    windows: &[String],
    size: (u32, u32),
    mut each: impl FnMut(&str, Picture),
) -> io::Result<()> {
    let state = compositor.state()?;
    let connection = Connection::connect_to_env().map_err(io::Error::other)?;
    let (globals, mut events) = registry_queue_init::<Taking>(&connection).map_err(io::Error::other)?;
    let queue = events.handle();
    let missing = |e| io::Error::new(io::ErrorKind::Unsupported, format!("no pictures of windows: {e}"));
    let shm: WlShm = globals.bind(&queue, 1..=1, ()).map_err(missing)?;
    let sources: ExtForeignToplevelImageCaptureSourceManagerV1 =
        globals.bind(&queue, 1..=1, ()).map_err(missing)?;
    let captures: ExtImageCopyCaptureManagerV1 = globals.bind(&queue, 1..=1, ()).map_err(missing)?;
    let _list: ExtForeignToplevelListV1 = globals.bind(&queue, 1..=1, ()).map_err(missing)?;

    // (the windows there are come before the answer to this)
    let mut taking = Taking::default();
    connection.display().sync(&queue, ());
    wait(&connection, &mut events, &mut taking, |taking| taking.listed)?;
    let there = |id: &String| state.windows.iter().find(|window| window.id == *id);
    for Window { id: window, identifier, .. } in windows.iter().filter_map(there) {
        let Some((handle, _)) = taking.windows.iter().find(|(_, known)| known == identifier).cloned() else {
            eprintln!("no picture of a window: the compositor doesn't list it");
            continue;
        };
        let source = sources.create_source(&handle, &queue, ());
        let mut tries = 0;
        let taken = loop {
            tries += 1;
            taking.frame = Frame::default();
            // (a new session says how big it is now)
            let session = captures.create_session(&source, Options::empty(), &queue, ());
            let taken = one(&connection, &mut events, &mut taking, &session, &shm);
            session.destroy();
            if taken.is_ok() || tries == TRIES || taking.frame.over != Some(Over::Resized) {
                break taken;
            }
        };
        source.destroy();
        match taken {
            Ok((width, height, format, raw)) => each(window, smaller(&raw, (width, height), size, format)),
            // (the connection itself is gone)
            Err(e) if connection.protocol_error().is_some() || e.kind() == io::ErrorKind::BrokenPipe => {
                return Err(e);
            }
            Err(e) => eprintln!("no picture of a window: {e}"),
        }
    }
    Ok(())
}

/// Its size, format and pixels.
fn one(
    connection: &Connection,
    events: &mut EventQueue<Taking>,
    taking: &mut Taking,
    session: &ExtImageCopyCaptureSessionV1,
    shm: &WlShm,
) -> io::Result<(u32, u32, Format, Vec<u8>)> {
    let queue = events.handle();
    wait(connection, events, taking, |taking| taking.frame.described || taking.frame.over.is_some())?;
    let Frame { size: (width, height), format, .. } = taking.frame;
    let format = format.ok_or_else(|| io::Error::other("no format of 8 bits a colour"))?;
    if !(1..=MOST).contains(&width) || !(1..=MOST).contains(&height) {
        return Err(io::Error::other(format!("it's {width} × {height}")));
    }
    let bytes = width as usize * height as usize * 4;
    let number = |n: usize| i32::try_from(n).map_err(io::Error::other);
    let mut file = File::from(memfd_create("ostrobar-picture", MemfdFlags::CLOEXEC)?);
    file.set_len(bytes as u64)?;
    let pool = shm.create_pool(file.as_fd(), number(bytes)?, &queue, ());
    let (w, h) = (number(width as usize)?, number(height as usize)?);
    let buffer = pool.create_buffer(0, w, h, number(width as usize * 4)?, format, &queue, ());
    let frame = session.create_frame(&queue, ());
    frame.attach_buffer(&buffer);
    frame.damage_buffer(0, 0, w, h);
    frame.capture();
    let waited = wait(connection, events, taking, |taking| taking.frame.over.is_some());
    frame.destroy();
    buffer.destroy();
    pool.destroy();
    waited?;
    match taking.frame.over {
        Some(Over::Taken) => {}
        Some(Over::Resized) => return Err(io::Error::other("it changes its size")),
        Some(Over::Gone) => return Err(io::Error::other("it's gone")),
        _ => return Err(io::Error::other("the compositor couldn't")),
    }
    let mut raw = Vec::with_capacity(bytes);
    file.rewind()?;
    file.read_to_end(&mut raw)?;
    Ok((width, height, format, raw))
}

/// What has come goes to `taking`, until it's `done`.
fn wait(
    connection: &Connection,
    events: &mut EventQueue<Taking>,
    taking: &mut Taking,
    done: impl Fn(&Taking) -> bool,
) -> io::Result<()> {
    let end = Instant::now() + PATIENCE;
    loop {
        events.dispatch_pending(taking).map_err(io::Error::other)?;
        if done(taking) {
            return Ok(());
        }
        connection.flush().map_err(io::Error::other)?;
        let Some(reading) = events.prepare_read() else { continue };
        let left = end.saturating_duration_since(Instant::now());
        let left = Timespec::try_from(left).map_err(io::Error::other)?;
        let come = match poll(&mut [PollFd::new(&reading.connection_fd(), PollFlags::IN)], Some(&left)) {
            Err(rustix::io::Errno::INTR) => continue,
            come => come?,
        };
        if come == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        reading.read().map_err(|e| io::Error::new(io::ErrorKind::BrokenPipe, e))?;
    }
}

/// Made smaller to fit in `most`, never bigger: each pixel the mean of those it stands for.
fn smaller(raw: &[u8], (width, height): (u32, u32), most: (u32, u32), format: Format) -> Picture {
    let share = (f64::from(most.0) / f64::from(width)).min(f64::from(most.1) / f64::from(height)).min(1.0);
    let part = |n: u32| ((f64::from(n) * share).round() as u32).max(1);
    let (w, h) = (part(width), part(height));
    // (the words are little-endian: "argb" is b, g, r, a in memory)
    let (red, blue) = if matches!(format, Format::Abgr8888 | Format::Xbgr8888) { (0, 2) } else { (2, 0) };
    let solid = matches!(format, Format::Xrgb8888 | Format::Xbgr8888);
    let range = |at: u32, of: u32, all: u32| {
        let edge = |at: u32| (u64::from(at) * u64::from(all) / u64::from(of)) as usize;
        edge(at)..edge(at + 1).max(edge(at) + 1)
    };
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut count) = ([0_u32; 4], 0);
            for row in range(y, h, height) {
                let columns = range(x, w, width);
                let start = row * width as usize * 4;
                for pixel in raw[start + columns.start * 4..start + columns.end * 4].as_chunks::<4>().0 {
                    sum.iter_mut().zip(pixel).for_each(|(sum, byte)| *sum += u32::from(*byte));
                    count += 1;
                }
            }
            let alpha = if solid { 255 * count } else { sum[3] };
            // (the colours come multiplied by how solid they are; a PNG's aren't)
            let color = |sum: u32| (sum * 255).checked_div(alpha).unwrap_or(0).min(255) as u8;
            pixels.extend([color(sum[red]), color(sum[1]), color(sum[blue]), (alpha / count) as u8]);
        }
    }
    Picture { width: w, height: h, pixels }
}

/// What the compositor has said so far.
#[derive(Default)]
struct Taking {
    /// Each window, with the compositor's identifier for it.
    windows: Vec<(ExtForeignToplevelHandleV1, String)>,
    listed: bool,
    frame: Frame,
}

/// The picture being taken.
#[derive(Default, Clone, Copy)]
struct Frame {
    size: (u32, u32),
    format: Option<Format>,
    described: bool,
    over: Option<Over>,
}

/// How it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Over {
    Taken,
    /// The picture's size isn't the window's any more.
    Resized,
    Gone,
    Failed,
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            taking.windows.push((toplevel, String::new()));
        }
    }

    event_created_child!(Taking, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                let one = taking.windows.iter_mut().find(|(one, _)| one.id() == handle.id());
                one.into_iter().for_each(|one| one.1.clone_from(&identifier));
            }
            ext_foreign_toplevel_handle_v1::Event::Closed => {
                taking.windows.retain(|(one, _)| one.id() != handle.id());
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        let frame = &mut taking.frame;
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
            Event::Done => frame.described = true,
            Event::Stopped => frame.over = Some(Over::Gone),
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        taking.frame.over = Some(match event {
            Event::Ready => Over::Taken,
            Event::Failed { reason: WEnum::Value(FailureReason::BufferConstraints) } => Over::Resized,
            Event::Failed { reason: WEnum::Value(FailureReason::Stopped) } => Over::Gone,
            Event::Failed { .. } => Over::Failed,
            _ => return,
        });
    }
}

impl Dispatch<WlCallback, ()> for Taking {
    fn event(
        taking: &mut Self,
        _: &WlCallback,
        _: <WlCallback as Proxy>::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        taking.listed = true;
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Taking {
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

delegate_noop!(Taking: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Taking: ExtImageCaptureSourceV1);
delegate_noop!(Taking: ExtImageCopyCaptureManagerV1);
delegate_noop!(Taking: WlShmPool);
delegate_noop!(Taking: ignore WlShm);
delegate_noop!(Taking: ignore WlBuffer);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaller_is_the_mean_of_what_it_stands_for() {
        // two pixels beside each other, blue 100 and 200, the fourth byte without a meaning
        let raw = [100, 0, 40, 7, 200, 0, 60, 9];
        let one = smaller(&raw, (2, 1), (1, 1), Format::Xrgb8888);
        assert_eq!((one.width, one.height, &one.pixels[..]), (1, 1, &[50, 0, 150, 255][..]));
        let other = smaller(&raw, (2, 1), (1, 1), Format::Xbgr8888);
        assert_eq!(other.pixels, [150, 0, 50, 255], "the colours in the other order");
    }

    #[test]
    fn half_solid_keeps_its_colour() {
        let one = smaller(&[0, 0, 128, 128], (1, 1), (9, 9), Format::Argb8888);
        assert_eq!((one.width, one.pixels), (1, vec![255, 0, 0, 128]), "never bigger");
        let nothing = smaller(&[0, 0, 0, 0], (1, 1), (1, 1), Format::Argb8888);
        assert_eq!(nothing.pixels, [0, 0, 0, 0]);
    }

    #[test]
    fn it_keeps_its_shape() {
        let raw = vec![9; 1000 * 300 * 4];
        let one = smaller(&raw, (1000, 300), (512, 320), Format::Xrgb8888);
        assert_eq!((one.width, one.height), (512, 154));
        assert!(one.pixels.chunks(4).all(|p| p == [9, 9, 9, 255]));
    }
}
