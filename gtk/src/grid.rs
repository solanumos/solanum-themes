use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{cairo, graphene};
use solanum_common::theme::Colour;

const NEAR: f64 = 1e-3;

pub struct Grid<'a> {
    pub cr: &'a cairo::Context,
    pub scale: f64,
    pub wide: f64,
    pub high: f64,
}

pub fn scale(widget: &impl IsA<gtk::Widget>) -> f64 {
    let surface = widget.native().and_then(|native| native.surface());
    surface.map_or(1.0, |surface| surface.scale())
}

fn place(area: &gtk::DrawingArea) -> (f64, f64) {
    let Some(native) = area.native() else {
        return (0.0, 0.0);
    };
    let (left, top) = native.surface_transform();
    let here = area.compute_point(&native, &graphene::Point::zero());
    let (x, y) = here.map_or((0.0, 0.0), |here| (here.x(), here.y()));
    (left + f64::from(x), top + f64::from(y))
}

impl Grid<'_> {
    pub fn over<'a>(area: &gtk::DrawingArea, cr: &'a cairo::Context) -> Grid<'a> {
        let scale = scale(area);
        let (x, y) = place(area);
        let [left, top] = [x, y].map(|at| {
            let at = at * scale;
            (at - NEAR).ceil() - at
        });
        let room = |size: i32, lost: f64| (f64::from(size) * scale - lost + NEAR).floor();
        cr.scale(1.0 / scale, 1.0 / scale);
        cr.translate(left, top);
        cr.set_antialias(cairo::Antialias::None);
        Grid {
            cr,
            scale,
            wide: room(area.width(), left),
            high: room(area.height(), top),
        }
    }

    pub fn thin(&self) -> f64 {
        self.scale.floor().max(1.0)
    }

    pub fn ink(&self, Colour { r, g, b }: Colour) {
        let [r, g, b] = [r, g, b].map(|part| f64::from(part) / 255.0);
        self.cr.set_source_rgb(r, g, b);
    }

    pub fn fill(&self, [x, y, wide, high]: [f64; 4]) {
        self.cr.rectangle(x, y, wide.max(0.0), high.max(0.0));
        self.cr.fill().ok();
    }

    pub fn edge(&self, [x, y, wide, high]: [f64; 4], thick: f64) {
        self.fill([x, y, wide, thick]);
        self.fill([x, y + high - thick, wide, thick]);
        self.fill([x, y, thick, high]);
        self.fill([x + wide - thick, y, thick, high]);
    }
}
