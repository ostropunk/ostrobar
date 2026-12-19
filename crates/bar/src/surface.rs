//! Pixels a pill draws itself (a map). They come in a file; the pointer and the keys over them go to the pill.

use gtk::{gdk, gio, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::{
    cell::{Cell, OnceCell, RefCell},
    fs, io,
    rc::Rc,
};

/// The bytes of a pixel: blue, green, red, alpha, the colours multiplied by it.
const PIXEL: usize = 4;

/// What's to be shown: `size` in pixels, one row after the other in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub path: String,
    pub size: (u32, u32),
    /// Another each time there's something new in the file.
    pub number: u64,
}

mod imp {
    use super::*;

    type Tell = Box<dyn Fn(String, bool)>;

    #[derive(Default)]
    pub struct Surface {
        pub tell: OnceCell<Tell>,
        pub high: Cell<i32>,
        pub radius: Cell<f32>,
        pub picture: RefCell<Option<gdk::Texture>>,
        /// The numbers of the frame that was asked for last, and of the one that's shown.
        pub asked: Cell<u64>,
        pub shown: Cell<u64>,
        /// As the pill was told: its size in pixels.
        pub told: Cell<(i32, i32)>,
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
        fn measure(&self, way: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let long = if way == gtk::Orientation::Vertical { self.high.get() } else { 0 };
            (long, long, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let scale = self.obj().scale();
            let now = ((f64::from(width) * scale).round() as i32, (f64::from(height) * scale).round() as i32);
            if width > 0 && height > 0 && self.told.replace(now) != now {
                // (not while it's being laid out)
                let surface = self.obj().downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(surface) = surface.upgrade() {
                        surface.say(format!("size {} {} {scale}", now.0, now.1), true);
                    }
                });
            }
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let (w, h) = (obj.width() as f32, obj.height() as f32);
            let Some(picture) = self.picture.borrow().clone() else { return };
            let scale = obj.scale() as f32;
            let (pw, ph) = (picture.width() as f32 / scale, picture.height() as f32 / scale);
            // (one for another size, until the right one comes: in the middle)
            let at = graphene::Rect::new((w - pw) / 2.0, (h - ph) / 2.0, pw, ph);
            let all = graphene::Rect::new(0.0, 0.0, w, h);
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(all, self.radius.get()));
            snapshot.append_texture(&picture, &at);
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct Surface(ObjectSubclass<imp::Surface>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Surface {
    /// `tell` gets what's done with it, in its own pixels, or its size (true). `still`: only that.
    pub fn new(high: i32, radius: f32, still: bool, tell: impl Fn(String, bool) + 'static) -> Self {
        let new: Self = glib::Object::new();
        let imp = new.imp();
        imp.high.set(high);
        imp.radius.set(radius);
        // (it's new: nothing has been set yet)
        let _ = imp.tell.set(Box::new(tell));
        if !still {
            new.set_focusable(true);
            new.add_css_class("stop");
            new.hear_pointer();
        }
        new
    }

    /// Physical pixels to one of the layout's.
    fn scale(&self) -> f64 {
        self.native().and_then(|native| native.surface()).map_or(1.0, |surface| surface.scale())
    }

    /// "size 800 600 1", "drag -4 10", "zoom 1 300 200" (steps, and where), "press 300 200" (the right button), "key left".
    pub fn tell(&self, what: String) {
        self.say(what, false);
    }

    fn say(&self, what: String, is_room: bool) {
        if let Some(tell) = self.imp().tell.get() {
            tell(what, is_room);
        }
    }

    fn hear_pointer(&self) {
        let drag = gtk::GestureDrag::new();
        // (how far it has come, as the pill knows it)
        let before = Rc::new(Cell::new((0.0, 0.0)));
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            #[strong]
            before,
            move |drag, _, _| {
                before.set((0.0, 0.0));
                // (the card would take it for a click on it)
                drag.set_state(gtk::EventSequenceState::Claimed);
                surface.grab_focus();
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            move |_, x, y| {
                let (bx, by) = before.replace((x, y));
                let scale = surface.scale();
                surface.tell(format!("drag {} {}", (x - bx) * scale, (y - by) * scale));
            }
        ));
        self.add_controller(drag);

        let right = gtk::GestureClick::builder().button(gdk::BUTTON_SECONDARY).build();
        right.connect_pressed(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            move |click, _, x, y| {
                click.set_state(gtk::EventSequenceState::Claimed);
                surface.tell_at("press", x, y);
            }
        ));
        self.add_controller(right);

        let at = Rc::new(Cell::new((0.0, 0.0)));
        let moved = gtk::EventControllerMotion::new();
        moved.connect_motion(glib::clone!(
            #[strong]
            at,
            move |_, x, y| at.set((x, y))
        ));
        self.add_controller(moved);
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = surface)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, steps| {
                let (x, y) = at.get();
                surface.tell_at(&format!("zoom {}", -steps), x, y);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);
    }

    fn tell_at(&self, what: &str, x: f64, y: f64) {
        let scale = self.scale();
        self.tell(format!("{what} {} {}", x * scale, y * scale));
    }

    /// What's in the file now. The picture before stays until it's read.
    pub fn show(&self, frame: Frame) {
        let number = frame.number;
        if frame.path.is_empty() || self.imp().asked.replace(number) == number {
            return;
        }
        let surface = self.downgrade();
        glib::spawn_future_local(async move {
            let (path, (width, height)) = (frame.path, frame.size);
            let Ok(read) = gio::spawn_blocking(move || read(&path, (width, height))).await else { return };
            let Some(surface) = surface.upgrade() else { return };
            match read {
                // (an older one that took longer)
                Ok(_) if surface.imp().shown.get() > number => {}
                Ok(pixels) => {
                    let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
                    let pixels = glib::Bytes::from_owned(pixels);
                    let row = width as usize * PIXEL;
                    let picture = gdk::MemoryTexture::new(width as i32, height as i32, format, &pixels, row);
                    surface.imp().picture.replace(Some(picture.upcast()));
                    surface.imp().shown.set(number);
                    surface.queue_draw();
                }
                Err(e) => log::info!("a surface can't be read: {e}"),
            }
        });
    }
}

/// The file's, if it's as big as it's said to be.
fn read(path: &str, (width, height): (u32, u32)) -> io::Result<Vec<u8>> {
    let about = fs::metadata(path)?;
    let size = width as usize * height as usize * PIXEL;
    if !about.is_file() || about.len() != size as u64 || size == 0 {
        return Err(io::Error::other(format!("{} bytes, not {size}", about.len())));
    }
    let pixels = fs::read(path)?;
    if pixels.len() == size { Ok(pixels) } else { Err(io::Error::other("it changed while it was read")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_of_the_right_size_is_read() {
        let path = std::env::temp_dir().join(format!("ostrobar-surface-{}", std::process::id()));
        fs::write(&path, [0; 24]).expect("a file");
        let name = path.to_string_lossy();
        assert_eq!(read(&name, (3, 2)).expect("read").len(), 24);
        assert!(read(&name, (3, 3)).is_err() && read(&name, (0, 0)).is_err() && read("/", (1, 1)).is_err());
        fs::remove_file(&path).expect("gone");
    }
}
