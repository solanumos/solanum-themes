use std::cell::RefCell;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, cairo, glib};
use solanum_common::theme::{Colour, Theme};
use solanum_drawn::burst;

use crate::grid::{self, Grid};

pub const SMALL: i32 = 40;
pub const LARGE: i32 = 80;
const SHARE: f64 = 0.8;
const NEAR: f64 = 1e-3;
const HATCH: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Inks {
    ground: Colour,
    edge: Colour,
    mark: Colour,
}

#[derive(Clone)]
pub struct Tile {
    pub area: gtk::DrawingArea,
    inks: Rc<RefCell<Option<Inks>>>,
}

fn hatch(area: &gtk::DrawingArea, grid: &Grid) {
    let ink = area.color();
    let part = |part: f32| (part * 255.0).round() as u8;
    grid.ink(Colour {
        r: part(ink.red()),
        g: part(ink.green()),
        b: part(ink.blue()),
    });
    let dot = (HATCH * grid.scale).round();
    let many = |room: f64| (room / dot).ceil() as i32;
    for row in 0..many(grid.high) {
        for column in (0..many(grid.wide)).filter(|column| (column + row) % 4 == 0) {
            let (x, y) = (f64::from(column) * dot, f64::from(row) * dot);
            grid.fill([x, y, dot.min(grid.wide - x), dot.min(grid.high - y)]);
        }
    }
}

fn paint(area: &gtk::DrawingArea, grid: &Grid, inks: Inks) {
    let side = grid.wide.min(grid.high);
    let whole = [0.0, 0.0, side, side];
    grid.ink(inks.ground);
    grid.fill(whole);
    grid.ink(inks.edge);
    grid.edge(whole, grid.thin());
    let size = burst::SIZE as f64;
    let room = f64::from(area.width()) * grid.scale * SHARE;
    let dot = (room / size + NEAR).floor().max(1.0);
    let clear = ((side - dot * size) / 2.0).round();
    let frame = burst::still();
    grid.ink(inks.mark);
    for y in 0..burst::SIZE {
        for x in (0..burst::SIZE).filter(|x| burst::lit(&frame, *x as i64, y as i64)) {
            let [x, y] = [x, y].map(|at| clear + at as f64 * dot);
            grid.cr.rectangle(x, y, dot, dot);
        }
    }
    grid.cr.fill().ok();
}

fn draw(area: &gtk::DrawingArea, cr: &cairo::Context, inks: Option<Inks>) {
    let grid = Grid::over(area, cr);
    match inks {
        Some(inks) => paint(area, &grid, inks),
        None => hatch(area, &grid),
    }
}

impl Tile {
    pub fn new(size: i32) -> Tile {
        let area: gtk::DrawingArea = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .property("content-width", size)
            .property("content-height", size)
            .property("valign", gtk::Align::Center)
            .build();
        let inks: Rc<RefCell<Option<Inks>>> = Rc::default();
        let shown = inks.clone();
        area.set_draw_func(move |area, cr, _, _| draw(area, cr, *shown.borrow()));
        Tile { area, inks }
    }

    pub fn show(&self, theme: Option<&Theme>) {
        let inks = theme.map(|theme| Inks {
            ground: theme.colour("bg"),
            edge: theme.colour("line"),
            mark: theme.colour("accent"),
        });
        if self.inks.replace(inks) != inks {
            self.area.queue_draw();
        }
    }

    pub fn moved(&self) {
        if grid::scale(&self.area).fract() > 0.0 {
            self.scaled();
        }
    }

    pub fn scaled(&self) {
        self.area.queue_draw();
    }
}
