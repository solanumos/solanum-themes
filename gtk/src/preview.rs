use std::cell::RefCell;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, cairo, glib, pango};
use solanum_common::theme::{Colour, Theme};
use themes_core::scene::{self, Face, LEAST, Place, Rect, Shape};

const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
const QUARTER: u8 = 4;
const ACROSS: f64 = 0.6;
const DOWN: f64 = 1.3;
const USUAL: f64 = 14.0;
const HATCH: i32 = 4;
const UNIT: i32 = 4;
const EDGE: f64 = 2.0;

#[derive(Clone)]
pub struct Preview {
    pub area: gtk::DrawingArea,
    theme: Rc<RefCell<Option<Theme>>>,
}

struct Pen<'a> {
    cr: &'a cairo::Context,
    area: &'a gtk::DrawingArea,
    theme: &'a Theme,
    cell: (f64, f64),
    zoom: f64,
}

fn metrics(theme: &Theme, size: (f64, f64)) -> ((f64, f64), f64) {
    let sized = |key: &str| theme.size(key).unwrap_or(USUAL);
    let tall = sized("body-size").max(sized("code-size"));
    let cell = (sized("code-size") * ACROSS, tall * DOWN);
    let fits = |room: f64, cell: f64, least: i32| room / (cell * f64::from(least));
    let zoom = fits(size.0, cell.0, LEAST.0)
        .min(fits(size.1, cell.1, LEAST.1))
        .min(1.0);
    ((cell.0 * zoom, cell.1 * zoom), zoom)
}

fn cells(room: f64, cell: f64) -> i32 {
    (room / cell + 0.01).floor().max(1.0) as i32
}

impl Pen<'_> {
    fn ink(&self, key: &str) {
        let Colour { r, g, b } = self.theme.colour(key);
        let [r, g, b] = [r, g, b].map(|part| f64::from(part) / 255.0);
        self.cr.set_source_rgb(r, g, b);
    }

    fn place(&self, at: Rect) -> [f64; 4] {
        let across = |cells: i32| (f64::from(cells) * self.cell.0).round();
        let down = |cells: i32| (f64::from(cells) * self.cell.1).round();
        let (x, y) = (across(at.x), down(at.y));
        [x, y, across(at.x + at.wide) - x, down(at.y + at.high) - y]
    }

    fn fill(&self, [x, y, wide, high]: [f64; 4]) {
        self.cr.rectangle(x, y, wide, high);
        self.cr.fill().ok();
    }

    fn edge(&self, [x, y, wide, high]: [f64; 4]) {
        self.fill([x, y, wide, EDGE]);
        self.fill([x, y + high - EDGE, wide, EDGE]);
        self.fill([x, y, EDGE, high]);
        self.fill([x + wide - EDGE, y, EDGE, high]);
    }

    fn dither(&self, [x, y, wide, high]: [f64; 4]) {
        for row in 0..high as i32 / UNIT + 1 {
            for column in 0..wide as i32 / UNIT + 1 {
                if BAYER[row as usize % 4][column as usize % 4] < QUARTER {
                    let (left, top) = (f64::from(column * UNIT), f64::from(row * UNIT));
                    let size = f64::from(UNIT);
                    let wide = size.min(wide - left).max(0.0);
                    let high = size.min(high - top).max(0.0);
                    self.cr.rectangle(x + left, y + top, wide, high);
                }
            }
        }
        self.cr.fill().ok();
    }

    fn font(&self, face: Face) -> pango::FontDescription {
        let (family, size) = match face {
            Face::Display => ("display", "display-size"),
            Face::Title => ("display", "display-size-large"),
            Face::Body => ("body", "body-size"),
            Face::Code => ("code", "code-size"),
        };
        let size = self.theme.size(size).unwrap_or(USUAL) * self.zoom;
        let mut font = pango::FontDescription::new();
        font.set_family(self.theme.value(family).unwrap_or_default());
        font.set_absolute_size(size * f64::from(pango::SCALE));
        font
    }

    fn words(&self, at: Rect, place: Place, text: &str, face: Face) {
        let [x, y, wide, high] = self.place(at);
        let slack = match place {
            Place::Start => 0.0,
            Place::Middle => 0.5,
            Place::End => 1.0,
        };
        let layout = self.area.create_pango_layout(Some(text));
        layout.set_font_description(Some(&self.font(face)));
        layout.set_width((wide * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        layout.set_single_paragraph_mode(true);
        let (long, tall) = layout.pixel_size();
        let left = x + ((wide - f64::from(long)) * slack).round();
        self.cr
            .move_to(left, y + ((high - f64::from(tall)) / 2.0).round());
        pangocairo::functions::show_layout(self.cr, &layout);
    }

    fn draw(&self, shape: &Shape) {
        match shape {
            Shape::Fill(at, ink) => {
                self.ink(ink);
                self.fill(self.place(*at));
            }
            Shape::Edge(at, ink) => {
                self.ink(ink);
                self.edge(self.place(*at));
            }
            Shape::Dither(at, ink) => {
                self.ink(ink);
                self.dither(self.place(*at));
            }
            Shape::Rule(at, ink) => {
                let [x, y, wide, high] = self.place(*at);
                self.ink(ink);
                self.fill([x, y + high - 1.0, wide, 1.0]);
            }
            Shape::Words {
                at,
                place,
                text,
                face,
                ink,
            } => {
                self.ink(ink);
                self.words(*at, *place, text, *face);
            }
        }
    }
}

fn paint(area: &gtk::DrawingArea, cr: &cairo::Context, theme: &Theme) {
    let size = (f64::from(area.width()), f64::from(area.height()));
    let (cell, zoom) = metrics(theme, size);
    let (across, down) = (cells(size.0, cell.0), cells(size.1, cell.1));
    let pen = Pen {
        cr,
        area,
        theme,
        cell: (size.0 / f64::from(across), size.1 / f64::from(down)),
        zoom,
    };
    let shapes = scene::scene(across, down);
    shapes.iter().for_each(|shape| pen.draw(shape));
}

fn hatch(area: &gtk::DrawingArea, cr: &cairo::Context) {
    let ink = area.color();
    cr.set_source_rgb(ink.red().into(), ink.green().into(), ink.blue().into());
    for row in 0..area.height() / HATCH + 1 {
        for column in (0..area.width() / HATCH + 1).filter(|column| (column + row) % HATCH == 0) {
            let [x, y, size] = [column * HATCH, row * HATCH, HATCH].map(f64::from);
            cr.rectangle(x, y, size, size);
        }
    }
    cr.fill().ok();
}

impl Preview {
    pub fn new(wide: i32, high: i32) -> Preview {
        let area: gtk::DrawingArea = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .property("content-width", wide)
            .property("content-height", high)
            .build();
        area.add_css_class("preview");
        let theme: Rc<RefCell<Option<Theme>>> = Rc::default();
        let shown = theme.clone();
        area.set_draw_func(move |area, cr, _, _| match shown.borrow().as_ref() {
            Some(theme) => paint(area, cr, theme),
            None => hatch(area, cr),
        });
        Preview { area, theme }
    }

    pub fn show(&self, theme: Option<&Theme>) {
        if self.theme.borrow().as_ref() != theme {
            self.theme.replace(theme.cloned());
            self.area.queue_draw();
        }
    }
}
