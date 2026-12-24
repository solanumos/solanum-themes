use std::cell::RefCell;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, cairo, glib, pango};
use solanum_common::theme::Theme;
use solanum_common::words::t;

use crate::grid::Grid;

const PLAIN: Sizes = Sizes {
    small: 11.0,
    title: 22.0,
    body: 14.0,
    code: 14.0,
};
const UNIT: f64 = 4.0;
const GAP: f64 = 8.0;
const EDGE: f64 = 2.0;
const APP: f64 = 0.595;
const PAGE: f64 = 0.47;
const SIDE: f64 = 0.3;
const LETTER: f64 = 0.6;
const COLOURS: usize = 8;

type Spot = [f64; 4];

#[derive(Clone)]
pub struct Preview {
    pub area: gtk::DrawingArea,
    theme: Rc<RefCell<Option<Theme>>>,
}

#[derive(Clone, Copy)]
struct Sizes {
    small: f64,
    title: f64,
    body: f64,
    code: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Small,
    Title,
    Body,
    Code,
}

#[derive(Clone, Copy)]
enum Place {
    Start,
    Middle,
    End,
}

struct Pen<'a> {
    grid: Grid<'a>,
    area: &'a gtk::DrawingArea,
    theme: &'a Theme,
    sizes: Sizes,
    zoom: f64,
}

impl Sizes {
    fn of(theme: &Theme) -> Sizes {
        let size = |key: &str, usual: f64| theme.size(key).unwrap_or(usual);
        Sizes {
            small: size("display-size", PLAIN.small),
            title: size("display-size-large", PLAIN.title),
            body: size("body-size", PLAIN.body),
            code: size("code-size", PLAIN.code),
        }
    }

    fn bar(self) -> f64 {
        (24.0 * self.small / PLAIN.small).round().max(24.0)
    }

    fn line(self) -> f64 {
        (24.0 * self.body / PLAIN.body).round()
    }

    fn row(self) -> f64 {
        (28.0 * self.body / PLAIN.body).round()
    }

    fn head(self) -> f64 {
        (28.0 * self.title / PLAIN.title).round()
    }

    fn press(self) -> f64 {
        (28.0 * self.small / PLAIN.small).round()
    }

    fn side(self) -> f64 {
        (76.0 * self.body / PLAIN.body).round()
    }

    fn list(self) -> f64 {
        (128.0 * self.body / PLAIN.body).round()
    }

    fn shell(self) -> f64 {
        (24.0 * self.code / PLAIN.code).round()
    }

    fn across(self) -> [f64; 2] {
        let app = self.side() + self.list() + 16.0;
        let shell = 16.0 * LETTER * self.code + 12.0;
        [app, shell].map(|room| room + 2.0 * EDGE)
    }

    fn down(self) -> f64 {
        let words = self.head() + self.line() + 4.0 * self.row() + self.press();
        self.bar() + words + 52.0 + 2.0 * EDGE + 2.0 * GAP
    }

    fn zoom(self, wide: f64, high: f64) -> f64 {
        let across = self.across().iter().sum::<f64>() + 3.0 * GAP;
        (wide / across).min(high / self.down()).min(1.0)
    }
}

fn eighths(size: f64) -> f64 {
    (size / GAP).round() * GAP
}

impl Pen<'_> {
    fn dots(&self, size: f64) -> f64 {
        (size * self.zoom * self.grid.scale).round()
    }

    fn at(&self, [x, y, wide, high]: Spot) -> Spot {
        let (left, top) = (self.dots(x), self.dots(y));
        [
            left,
            top,
            self.dots(x + wide) - left,
            self.dots(y + high) - top,
        ]
    }

    fn fill(&self, at: Spot, ink: &str) {
        self.grid.ink(self.theme.colour(ink));
        self.grid.fill(self.at(at));
    }

    fn frame(&self, at: Spot, ink: &str, thick: f64) {
        self.grid.ink(self.theme.colour(ink));
        self.grid.edge(self.at(at), thick * self.grid.thin());
    }

    fn rule(&self, at: Spot, ink: &str) {
        let [x, y, wide, high] = self.at(at);
        let thin = self.grid.thin();
        self.grid.ink(self.theme.colour(ink));
        self.grid.fill([x, y + high - thin, wide, thin]);
    }

    fn dither(&self, [x, y, wide, high]: Spot) {
        for row in 0..(high / GAP).ceil() as i32 {
            for column in 0..(wide / GAP).ceil() as i32 {
                let left = x + UNIT + f64::from(column) * GAP;
                let top = y + f64::from(row) * GAP;
                let [left, top, wide, high] = self.at([left, top, UNIT, UNIT]);
                self.grid.cr.rectangle(left, top, wide, high);
            }
        }
        self.grid.ink(self.theme.colour("dim"));
        self.grid.cr.fill().ok();
    }

    fn window(&self, at: Spot, ink: &str) -> Spot {
        self.fill(at, "bg");
        self.frame(at, ink, EDGE);
        let [x, y, wide, high] = at;
        [x + EDGE, y + EDGE, wide - 2.0 * EDGE, high - 2.0 * EDGE]
    }

    fn font(&self, face: Face) -> pango::FontDescription {
        let (family, size) = match face {
            Face::Small => ("display", self.sizes.small),
            Face::Title => ("display", self.sizes.title),
            Face::Body => ("body", self.sizes.body),
            Face::Code => ("code", self.sizes.code),
        };
        let mut font = pango::FontDescription::new();
        font.set_family(self.theme.value(family).unwrap_or_default());
        let size = size * self.zoom * self.grid.scale;
        font.set_absolute_size(size * f64::from(pango::SCALE));
        font
    }

    fn words(&self, at: Spot, face: Face, ink: &str, text: &str, place: Place) {
        let [x, y, wide, high] = self.at(at);
        let layout = self.area.create_pango_layout(Some(text));
        layout.set_font_description(Some(&self.font(face)));
        if face == Face::Small {
            let list = pango::AttrList::new();
            let apart = self.grid.scale * self.zoom * f64::from(pango::SCALE);
            list.insert(pango::AttrInt::new_letter_spacing(apart.round() as i32));
            layout.set_attributes(Some(&list));
        }
        layout.set_width((wide * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        layout.set_single_paragraph_mode(true);
        let (long, tall) = layout.pixel_size();
        let (long, tall) = (f64::from(long), f64::from(tall));
        let left = match place {
            Place::Start => x,
            Place::Middle => x + ((wide - long) / 2.0).round(),
            Place::End => x + wide - long,
        };
        self.grid.ink(self.theme.colour(ink));
        self.grid
            .cr
            .move_to(left, y + ((high - tall) / 2.0).round());
        pangocairo::functions::show_layout(self.grid.cr, &layout);
    }

    fn text(&self, at: Spot, face: Face, ink: &str, text: &str) {
        self.words(at, face, ink, &t(text, &[]), Place::Start);
    }

    fn bar(&self, wide: f64) {
        let high = self.sizes.bar();
        self.fill([0.0, 0.0, wide, high], "raise");
        self.rule([0.0, 0.0, wide, high], "line");
        self.fill([0.0, 0.0, high, high - 1.0], "fg");
        for (at, ink) in ["bg", "fg-2", "fg-2"].into_iter().enumerate() {
            let here = [at as f64 * high, 0.0, high, high];
            let name = (at + 1).to_string();
            self.words(here, Face::Small, ink, &name, Place::Middle);
        }
        let whole = [0.0, 0.0, wide - GAP, high];
        self.words(
            [0.0, 0.0, wide, high],
            Face::Small,
            "fg",
            "14:30",
            Place::Middle,
        );
        self.words(whole, Face::Small, "fg", "80%", Place::End);
    }

    fn side(&self, [x, y, wide, high]: Spot) {
        self.fill([x, y, wide, high], "raise");
        self.fill([x + wide - 1.0, y, 1.0, high], "line");
        let line = self.sizes.line();
        for (at, name) in ["Home", "Look", "Sound", "Power", "About"]
            .into_iter()
            .enumerate()
        {
            let top = y + 8.0 + at as f64 * line;
            if at == 1 {
                self.fill([x, top, wide - 1.0, line], "dim");
                self.fill([x + wide - 1.0 - UNIT, top, UNIT, line], "accent");
            }
            let words = [x + 12.0, top, wide - 12.0 - 2.0 * UNIT, line];
            self.text(words, Face::Body, "fg", name);
        }
    }

    fn switch(&self, [x, y]: [f64; 2]) {
        self.frame([x, y, 32.0, 16.0], "fg-2", 1.0);
        self.fill([x + 3.0, y + 3.0, 10.0, 10.0], "fg-2");
    }

    fn list(&self, [x, y, wide, _]: Spot) {
        let sizes = self.sizes;
        let inner = |top: f64, high: f64| [x + 8.0, y + top, wide - 16.0, high];
        let mut top = 8.0;
        self.text(inner(top, sizes.head()), Face::Title, "fg", "Look");
        top += sizes.head();
        self.text(inner(top, sizes.line()), Face::Body, "fg-2", "Quiet text");
        top += sizes.line() + 12.0;
        let row = sizes.row();
        for name in ["Theme", "Wallpaper", "Fonts", "Icons"] {
            let here = [x, y + top, wide, row];
            let picked = name == "Wallpaper";
            if picked {
                self.fill(here, "accent");
            } else {
                self.rule(here, "line");
            }
            let ink = if picked { "bg" } else { "fg" };
            self.text(inner(top, row), Face::Body, ink, name);
            top += row;
        }
        let middle = y + top - row / 2.0 - 8.0;
        self.switch([x + wide - 8.0 - 32.0, middle.round()]);
        top += 20.0;
        self.press([x + 8.0, y + top]);
    }

    fn press(&self, [x, y]: [f64; 2]) {
        let high = self.sizes.press();
        let wide = (68.0 * self.sizes.small / PLAIN.small).round();
        self.fill([x + UNIT, y + UNIT, wide, high], "fg");
        self.fill([x, y, wide + 1.0, high + 1.0], "bg");
        self.fill([x, y, wide, high], "fg");
        let word = t("Apply", &[]).to_uppercase();
        let here = [x, y, wide, high];
        self.words(here, Face::Small, "bg", &word, Place::Middle);
    }

    fn page(&self, at: Spot) {
        let [x, y, wide, _] = self.window(at, "line");
        let line = self.sizes.line();
        for (at, (ink, words)) in [
            ("fg-2", "From a friend"),
            ("fg", "What you read"),
            ("accent", "A link to follow"),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 6.0 + at as f64 * line;
            self.text([x + 8.0, top, wide - 16.0, line], Face::Body, ink, words);
        }
    }

    fn shell(&self, at: Spot) {
        let [x, y, wide, high] = self.window(at, "line");
        let line = self.sizes.shell();
        let here = |at: f64| [x + 8.0, y + 6.0 + at * line, wide - 8.0, line];
        self.text(here(0.0), Face::Code, "fg", "$ ls");
        let mut left = x + 8.0;
        let letter = LETTER * self.sizes.code;
        for (ink, name) in [
            ("color4", "docs"),
            ("color2", "run"),
            ("color1", "err"),
            ("color8", "old"),
        ] {
            let room = (name.len() + 1) as f64 * letter;
            let place = [left, y + 6.0 + line, room, line];
            self.words(place, Face::Code, ink, name, Place::Start);
            left += room;
        }
        let many = COLOURS as f64;
        let room = wide - 16.0 - (many - 1.0) * UNIT;
        let size = ((room / many / UNIT).floor() * UNIT).clamp(UNIT, 4.0 * UNIT);
        let top = y + high - 12.0 - 2.0 * size - UNIT;
        for at in 0..2 * COLOURS {
            let (row, column) = ((at / COLOURS) as f64, (at % COLOURS) as f64);
            let step = size + UNIT;
            let square = [x + 8.0 + column * step, top + row * step, size, size];
            let ink = format!("color{at}");
            self.fill(square, &ink);
            if self.theme.colour(&ink) == self.theme.colour("bg") {
                self.frame(square, "line", 1.0);
            }
        }
    }

    fn scene(&self, wide: f64, high: f64) {
        let bar = self.sizes.bar();
        self.fill([0.0, 0.0, wide, high], "bg");
        self.dither([0.0, bar, wide, high - bar]);
        self.bar(wide);
        let [app, shell] = self.sizes.across();
        let across = wide - 3.0 * GAP;
        let app = eighths(across * APP).max(app).min(across - shell);
        let top = bar + GAP;
        let tall = high - top - GAP;
        let beside = GAP + app + GAP;
        let rest = across - app;
        let [x, y, room, deep] = self.window([GAP, top, app, tall], "fg");
        let side = self.sizes.side().max(eighths(room * SIDE));
        self.side([x, y, side, deep]);
        self.list([x + side + 8.0, y, room - side - 16.0, deep]);
        let page = eighths((tall - GAP) * PAGE);
        self.page([beside, top, rest, page]);
        self.shell([beside, top + page + GAP, rest, tall - GAP - page]);
        self.frame([0.0, 0.0, wide, high], "line", 1.0);
    }
}

fn paint(area: &gtk::DrawingArea, cr: &cairo::Context, theme: &Theme) {
    let grid = Grid::over(area, cr);
    let sizes = Sizes::of(theme);
    let (wide, high) = (f64::from(area.width()), f64::from(area.height()));
    let zoom = sizes.zoom(wide, high);
    let pen = Pen {
        grid,
        area,
        theme,
        sizes,
        zoom,
    };
    pen.scene(wide / zoom, high / zoom);
}

impl Preview {
    pub fn new(wide: i32, high: i32) -> Preview {
        let area: gtk::DrawingArea = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .property("content-width", wide)
            .property("content-height", high)
            .property("halign", gtk::Align::Start)
            .build();
        area.set_direction(gtk::TextDirection::Ltr);
        let theme: Rc<RefCell<Option<Theme>>> = Rc::default();
        let shown = theme.clone();
        area.set_draw_func(move |area, cr, _, _| {
            if let Some(theme) = shown.borrow().as_ref() {
                paint(area, cr, theme);
            }
        });
        Preview { area, theme }
    }

    pub fn show(&self, theme: Option<&Theme>) {
        if self.theme.borrow().as_ref() != theme {
            self.theme.replace(theme.cloned());
            self.area.queue_draw();
        }
    }

    pub fn turn(&self, wide: i32, high: i32) {
        self.area.set_content_width(wide);
        self.area.set_content_height(high);
    }

    pub fn scaled(&self) {
        self.area.queue_draw();
    }
}
