use std::cell::RefCell;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, cairo, glib};
use solanum_common::theme::{Colour, Theme};

const KEYS: [&str; 4] = ["bg", "fg", "accent", "fg-2"];
const WIDE: i32 = 40;
const HIGH: i32 = 24;
const LINES: [[f64; 4]; 3] = [
    [4.0, 4.0, 16.0, 4.0],
    [4.0, 10.0, 32.0, 4.0],
    [4.0, 16.0, 12.0, 4.0],
];

type Inks = Option<[Colour; KEYS.len()]>;

#[derive(Clone)]
pub struct Tile {
    pub area: gtk::DrawingArea,
    inks: Rc<RefCell<Inks>>,
}

fn ink(cr: &cairo::Context, Colour { r, g, b }: Colour) {
    let [r, g, b] = [r, g, b].map(|part| f64::from(part) / 255.0);
    cr.set_source_rgb(r, g, b);
}

fn paint(cr: &cairo::Context, [ground, lines @ ..]: [Colour; KEYS.len()]) {
    cr.set_antialias(cairo::Antialias::None);
    ink(cr, ground);
    cr.paint().ok();
    for (colour, [x, y, wide, high]) in lines.into_iter().zip(LINES) {
        ink(cr, colour);
        cr.rectangle(x, y, wide, high);
        cr.fill().ok();
    }
}

impl Tile {
    pub fn new() -> Tile {
        let area: gtk::DrawingArea = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .property("content-width", WIDE)
            .property("content-height", HIGH)
            .property("valign", gtk::Align::Center)
            .build();
        area.add_css_class("sample");
        let inks: Rc<RefCell<Inks>> = Rc::default();
        let shown = inks.clone();
        area.set_draw_func(move |_, cr, _, _| {
            if let Some(inks) = *shown.borrow() {
                paint(cr, inks);
            }
        });
        Tile { area, inks }
    }

    pub fn show(&self, theme: Option<&Theme>) {
        let inks = theme.map(|theme| KEYS.map(|key| theme.colour(key)));
        if self.inks.replace(inks) != inks {
            self.area.queue_draw();
        }
    }
}
