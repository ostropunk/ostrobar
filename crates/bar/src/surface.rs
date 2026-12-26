//! Pixels that a pill draws itself, such as a map. The pixels come in a file, and the pill is told what the
//! user does over them with the cursor and the keys.

use gtk::{gdk, gio, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::{
    cell::{Cell, OnceCell, RefCell},
    fs, io,
    rc::Rc,
};

/// The number of bytes for each pixel: blue, green, red and alpha. The colours are already multiplied by the
/// alpha.
const BYTES_PER_PIXEL: usize = 4;

/// A picture to show. The file has one row of pixels after the other, and `size` is the width and height in
/// pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub path: String,
    pub size: (u32, u32),
    /// A number that changes each time the file has a new picture.
    pub number: u64,
}

mod imp {
    use super::*;

    type SendHandler = Box<dyn Fn(String, bool)>;

    #[derive(Default)]
    pub struct Surface {
        pub on_input: OnceCell<SendHandler>,
        pub height: Cell<i32>,
        pub radius: Cell<f32>,
        pub picture: RefCell<Option<gdk::Texture>>,
        /// The number of the frame that was asked for last.
        pub requested_number: Cell<Option<u64>>,
        /// The number of the frame that is shown.
        pub shown_number: Cell<u64>,
        /// The size in physical pixels that the pill was last told.
        pub sent_size: Cell<(i32, i32)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Surface {
        const NAME: &'static str = "OstrobarSurface";
        type Type = super::Surface;
        type ParentType = gtk::Widget;
        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Surface {}

    impl WidgetImpl for Surface {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let length = if orientation == gtk::Orientation::Vertical { self.height.get() } else { 0 };
            (length, length, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let scale = self.obj().scale();
            let new_size =
                ((f64::from(width) * scale).round() as i32, (f64::from(height) * scale).round() as i32);
            if width > 0 && height > 0 && self.sent_size.replace(new_size) != new_size {
                // This is done afterwards, because the widget is being laid out now.
                let surface = self.obj().downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(surface) = surface.upgrade() {
                        surface.send_text(format!("size {} {} {scale}", new_size.0, new_size.1), true);
                    }
                });
            }
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let (w, h) = (obj.width() as f32, obj.height() as f32);
            let Some(picture) = self.picture.borrow().clone() else { return };
            let scale = obj.scale() as f32;
            let (picture_width, picture_height) =
                (picture.width() as f32 / scale, picture.height() as f32 / scale);
            // Until a picture of the right size comes, the old one is shown in the middle.
            let picture_area = graphene::Rect::new(
                (w - picture_width) / 2.0,
                (h - picture_height) / 2.0,
                picture_width,
                picture_height,
            );
            let area = graphene::Rect::new(0.0, 0.0, w, h);
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(area, self.radius.get()));
            snapshot.append_texture(&picture, &picture_area);
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct Surface(ObjectSubclass<imp::Surface>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Surface {
    /// `on_input` is called with what the user does, and with true if the text is about the size instead. All
    /// numbers are in physical pixels. If `ignores_input` is true, the pill is only told the size.
    pub fn new(
        height: i32,
        radius: f32,
        ignores_input: bool,
        on_input: impl Fn(String, bool) + 'static,
    ) -> Self {
        let surface: Self = glib::Object::new();
        let imp = surface.imp();
        imp.height.set(height);
        imp.radius.set(radius);
        // This can't fail, since the widget is new and nothing has been set yet.
        let _ = imp.on_input.set(Box::new(on_input));
        if !ignores_input {
            surface.set_focusable(true);
            surface.add_css_class("stop");
            surface.add_pointer_controllers();
        }
        surface
    }

    /// Returns how many physical pixels there are for each pixel of the layout.
    fn scale(&self) -> f64 {
        self.native().and_then(|native| native.surface()).map_or(1.0, |surface| surface.scale())
    }

    /// Tells the pill what the user did. The text is one of "drag -4 10", "zoom 1 300 200" with the wheel's
    /// steps and the place, "press 300 200" for the right button, and "key left". `send_text` also sends the size,
    /// as "size 800 600 1".
    pub fn send(&self, text: String) {
        self.send_text(text, false);
    }

    fn send_text(&self, text: String, is_size: bool) {
        if let Some(on_input) = self.imp().on_input.get() {
            on_input(text, is_size);
        }
    }

    fn add_pointer_controllers(&self) {
        let drag = gtk::GestureDrag::new();
        // How far the drag has come, as far as the pill knows.
        let sent_offset = Rc::new(Cell::new((0.0, 0.0)));
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            #[strong]
            sent_offset,
            move |drag, _, _| {
                sent_offset.set((0.0, 0.0));
                // Otherwise the card would take this for a click on itself.
                drag.set_state(gtk::EventSequenceState::Claimed);
                surface.grab_focus();
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            move |_, x, y| {
                let (old_x, old_y) = sent_offset.replace((x, y));
                let scale = surface.scale();
                surface.send(format!("drag {} {}", (x - old_x) * scale, (y - old_y) * scale));
            }
        ));
        self.add_controller(drag);

        let right_click = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        right_click.connect_pressed(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            move |click, _, x, y| {
                click.set_state(gtk::EventSequenceState::Claimed);
                surface.send_at("press", x, y);
            }
        ));
        self.add_controller(right_click);

        let cursor_position = Rc::new(Cell::new((0.0, 0.0)));
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[strong]
            cursor_position,
            move |_, x, y| cursor_position.set((x, y))
        ));
        self.add_controller(motion);
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, steps| {
                let (x, y) = cursor_position.get();
                surface.send_at(&format!("zoom {}", -steps), x, y);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);
    }

    fn send_at(&self, action: &str, x: f64, y: f64) {
        let scale = self.scale();
        self.send(format!("{action} {} {}", x * scale, y * scale));
    }

    /// Shows the picture that is in the file now. The old one stays until the new one is read.
    pub fn load_frame(&self, frame: Frame) {
        let number = frame.number;
        if frame.path.is_empty() || self.imp().requested_number.replace(Some(number)) == Some(number) {
            return;
        }
        let surface = self.downgrade();
        glib::spawn_future_local(async move {
            let (path, (width, height)) = (frame.path, frame.size);
            let Ok(result) = gio::spawn_blocking(move || read_pixels(&path, (width, height))).await else {
                return;
            };
            let Some(surface) = surface.upgrade() else { return };
            match result {
                // This is an older picture that took longer to read than a newer one.
                Ok(_) if surface.imp().shown_number.get() > number => {}
                Ok(pixels) => {
                    let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
                    let pixels = glib::Bytes::from_owned(pixels);
                    let row_bytes = width as usize * BYTES_PER_PIXEL;
                    let picture =
                        gdk::MemoryTexture::new(width as i32, height as i32, format, &pixels, row_bytes);
                    surface.imp().picture.replace(Some(picture.upcast()));
                    surface.imp().shown_number.set(number);
                    surface.queue_draw();
                }
                Err(e) => log::info!("a surface can't be read: {e}"),
            }
        });
    }
}

/// Returns the pixels in the file, if the file has the size that the pill said.
fn read_pixels(path: &str, (width, height): (u32, u32)) -> io::Result<Vec<u8>> {
    let metadata = fs::metadata(path)?;
    let byte_count = width as usize * height as usize * BYTES_PER_PIXEL;
    if !metadata.is_file() || metadata.len() != byte_count as u64 || byte_count == 0 {
        return Err(io::Error::other(format!("{} bytes, not {byte_count}", metadata.len())));
    }
    let pixels = fs::read(path)?;
    if pixels.len() == byte_count {
        Ok(pixels)
    } else {
        Err(io::Error::other("it changed while it was read"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_of_the_right_size_is_read() {
        let path = std::env::temp_dir().join(format!("ostrobar-surface-{}", std::process::id()));
        fs::write(&path, [0; 24]).expect("a file");
        let name = path.to_string_lossy();
        assert_eq!(read_pixels(&name, (3, 2)).expect("read").len(), 24);
        assert!(
            read_pixels(&name, (3, 3)).is_err()
                && read_pixels(&name, (0, 0)).is_err()
                && read_pixels("/", (1, 1)).is_err()
        );
        fs::remove_file(&path).expect("gone");
    }

    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn a_picture_without_a_number_is_shown() {
        gtk::init().expect("a display");
        let path = std::env::temp_dir().join(format!("ostrobar-frame-{}", std::process::id()));
        fs::write(&path, [0; 24]).expect("a file");
        let surface = Surface::new(10, 0.0, true, |_, _| {});
        surface.load_frame(Frame { path: path.to_string_lossy().into(), size: (3, 2), number: 0 });
        let started_at = std::time::Instant::now();
        while surface.imp().picture.borrow().is_none() && started_at.elapsed().as_secs() < 2 {
            glib::MainContext::default().iteration(false);
        }
        fs::remove_file(&path).expect("gone");
        assert!(surface.imp().picture.borrow().is_some());
    }
}
