use std::cell::{Cell, RefCell};

use solanum_common::look::gtk;
use solanum_drawn::{Frame, Rgb};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Cells {
        pub(super) texture: RefCell<Option<(gdk::Texture, graphene::Rect)>>,
        pub(super) ground: Cell<[f32; 3]>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Cells {
        const NAME: &'static str = "SolanumWallpaperCells";
        type Type = super::Cells;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Cells {}

    impl WidgetImpl for Cells {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let [red, green, blue] = self.ground.get();
            let whole =
                graphene::Rect::new(0.0, 0.0, widget.width() as f32, widget.height() as f32);
            snapshot.append_color(&gdk::RGBA::new(red, green, blue, 1.0), &whole);
            if let Some((texture, place)) = &*self.texture.borrow() {
                snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, place);
            }
        }
    }
}

glib::wrapper! {
    pub struct Cells(ObjectSubclass<imp::Cells>) @extends gtk::Widget;
}

impl Default for Cells {
    fn default() -> Cells {
        glib::Object::new()
    }
}

fn channel(value: f64) -> f32 {
    (value / 255.0).clamp(0.0, 1.0) as f32
}

impl Cells {
    pub fn show(&self, frame: Frame, scale: f64) {
        let Rgb { r, g, b } = frame.background;
        let imp = self.imp();
        imp.ground.set([channel(r), channel(g), channel(b)]);
        let stride = frame.columns * 3;
        let texture = gdk::MemoryTexture::new(
            frame.columns as i32,
            frame.rows as i32,
            gdk::MemoryFormat::R8g8b8,
            &glib::Bytes::from_owned(frame.rgb),
            stride,
        );
        let scale = scale.max(0.25);
        let place = graphene::Rect::new(
            (frame.left as f64 / scale) as f32,
            (frame.top as f64 / scale) as f32,
            ((frame.columns as i64 * frame.cell) as f64 / scale) as f32,
            ((frame.rows as i64 * frame.cell) as f64 / scale) as f32,
        );
        imp.texture.replace(Some((texture.upcast(), place)));
        self.queue_draw();
    }
}
