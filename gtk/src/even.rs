use solanum_common::look::gtk;
use solanum_common::look::gtk::glib;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::subclass::prelude::*;

use crate::columns::turned;

const GAP: i32 = 8;

type Spot = (gtk::Widget, [i32; 4]);

mod imp {
    use std::cell::Cell;

    use super::*;

    #[derive(Default)]
    pub struct Even {
        pub(super) places: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Even {
        const NAME: &'static str = "SolanumThemeEven";
        type Type = super::Even;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for Even {}

    impl LayoutManagerImpl for Even {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            widget: &gtk::Widget,
            way: gtk::Orientation,
            size: i32,
        ) -> (i32, i32, i32, i32) {
            if way == gtk::Orientation::Vertical {
                let high = self.obj().spots(widget, size).1;
                return (high, high, -1, -1);
            }
            let wide = children(widget).into_iter().map(|child| wide(&child));
            let (most, whole) = wide.fold((0, -GAP), |(most, whole), wide| {
                (most.max(wide), whole + wide + GAP)
            });
            (most, whole.max(most), -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, _: i32, _: i32) {
            for (child, spot) in self.obj().spots(widget, width).0 {
                child.size_allocate(&turned(widget, width, spot), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Even(ObjectSubclass<imp::Even>) @extends gtk::LayoutManager;
}

fn children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
    let children = std::iter::successors(widget.first_child(), |child| child.next_sibling());
    children.filter(|child| child.should_layout()).collect()
}

fn wide(child: &gtk::Widget) -> i32 {
    child.measure(gtk::Orientation::Horizontal, -1).1
}

fn main(child: &gtk::Widget) -> bool {
    child.has_css_class("main")
}

impl Default for Even {
    fn default() -> Even {
        glib::Object::new()
    }
}

impl Even {
    pub fn places(&self, places: i32) {
        if self.imp().places.replace(places) != places {
            self.layout_changed();
        }
    }

    fn spots(&self, widget: &gtk::Widget, width: i32) -> (Vec<Spot>, i32) {
        let children = children(widget);
        let naturals: Vec<i32> = children.iter().map(wide).collect();
        let high = |child: &gtk::Widget, wide| child.measure(gtk::Orientation::Vertical, wide).1;
        let places = self.imp().places.get().max(children.len() as i32).max(1);
        let each = (width - GAP * (places - 1)) / places;
        let tall = children.iter().map(|child| high(child, -1)).max();
        let tall = tall.unwrap_or(0);
        if width < 0 || naturals.iter().all(|wide| *wide <= each) {
            let spots = children.into_iter().enumerate().map(|(at, child)| {
                let last = main(&child);
                let place = if last { places - 1 } else { at as i32 };
                let left = place * (each + GAP);
                let wide = if last { width - left } else { each };
                (child, [left, 0, wide, tall])
            });
            return (spots.collect(), tall);
        }
        let (mut x, mut y) = (0, 0);
        let mut spots = Vec::new();
        for (child, wide) in children.into_iter().zip(naturals) {
            if x > 0 && x + wide > width {
                (x, y) = (0, y + tall + GAP);
            }
            spots.push((child, [x, y, wide.min(width), tall]));
            x += wide + GAP;
        }
        (spots, y + tall)
    }
}
