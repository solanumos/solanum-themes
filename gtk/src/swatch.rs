use std::cell::Cell;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};
use solanum_common::theme::Colour;

pub const SIZE: i32 = 26;
pub const SMALL: i32 = 18;

#[derive(Clone)]
pub struct Swatch {
    pub area: gtk::DrawingArea,
    colour: Rc<Cell<Colour>>,
}

impl Swatch {
    pub fn new(size: i32) -> Swatch {
        let area: gtk::DrawingArea = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .property("content-width", size)
            .property("content-height", size)
            .property("valign", gtk::Align::Center)
            .build();
        area.add_css_class("swatch");
        let colour = Rc::new(Cell::new(Colour::BLACK));
        let shown = colour.clone();
        area.set_draw_func(move |_, cr, _, _| {
            let Colour { r, g, b } = shown.get();
            let [r, g, b] = [r, g, b].map(|part| f64::from(part) / 255.0);
            cr.set_source_rgb(r, g, b);
            cr.paint().ok();
        });
        Swatch { area, colour }
    }

    pub fn show(&self, colour: Colour) {
        if self.colour.replace(colour) != colour {
            self.area.queue_draw();
        }
    }
}
