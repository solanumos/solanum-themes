use solanum_common::words::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub wide: i32,
    pub high: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Display,
    Title,
    Body,
    Code,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Start,
    Middle,
    End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Fill(Rect, &'static str),
    Edge(Rect, &'static str),
    Dither(Rect, &'static str),
    Rule(Rect, &'static str),
    Words {
        at: Rect,
        place: Place,
        text: String,
        face: Face,
        ink: &'static str,
    },
}

pub const LEAST: (i32, i32) = (34, 15);
const ROOMY: (i32, i32) = (46, 16);
const TERMINAL: i32 = 6;
const SIDE: i32 = 9;
const COLOURS: [&str; 16] = [
    "color0", "color1", "color2", "color3", "color4", "color5", "color6", "color7", "color8",
    "color9", "color10", "color11", "color12", "color13", "color14", "color15",
];

fn rect(x: i32, y: i32, wide: i32, high: i32) -> Rect {
    Rect {
        x,
        y,
        wide: wide.max(0),
        high: high.max(0),
    }
}

impl Rect {
    fn inside(self) -> Rect {
        rect(self.x + 1, self.y + 1, self.wide - 2, self.high - 2)
    }

    fn row(self, at: i32) -> Rect {
        rect(self.x, self.y + at, self.wide, 1)
    }
}

#[derive(Default)]
struct Scene(Vec<Shape>);

impl Scene {
    fn words(&mut self, at: Rect, place: Place, face: Face, ink: &'static str, text: &str) {
        let text = text.to_string();
        self.0.push(Shape::Words {
            at,
            place,
            text,
            face,
            ink,
        });
    }

    fn text(&mut self, at: Rect, face: Face, ink: &'static str, text: &str) {
        self.words(at, Place::Start, face, ink, &t(text, &[]));
    }

    fn window(&mut self, at: Rect, edge: &'static str, fill: &'static str) -> Rect {
        self.0.push(Shape::Fill(at, fill));
        self.0.push(Shape::Edge(at, edge));
        at.inside()
    }

    fn bar(&mut self, at: Rect) {
        self.0.push(Shape::Fill(at, "raise"));
        self.0.push(Shape::Rule(at, "line"));
        self.0.push(Shape::Fill(rect(at.x, at.y, 3, 1), "fg"));
        for (place, ink) in ["bg", "fg-2", "fg-2"].into_iter().enumerate() {
            let here = rect(at.x + 3 * place as i32, at.y, 3, 1);
            let name = (place + 1).to_string();
            self.words(here, Place::Middle, Face::Display, ink, &name);
        }
        self.words(at, Place::Middle, Face::Display, "fg", "14:30");
        let end = rect(at.x, at.y, at.wide - 1, 1);
        self.words(end, Place::End, Face::Display, "fg", "80%");
    }

    fn sidebar(&mut self, at: Rect) {
        self.0.push(Shape::Fill(at, "raise"));
        for (row, name) in ["Home", "Look", "Sound", "Power", "About"]
            .iter()
            .enumerate()
        {
            let here = at.row(row as i32);
            let picked = row == 1;
            if picked {
                self.0.push(Shape::Fill(here, "accent"));
            }
            let ink = if picked { "bg" } else { "fg" };
            self.text(
                rect(here.x + 1, here.y, here.wide - 1, 1),
                Face::Body,
                ink,
                name,
            );
        }
    }

    fn app(&mut self, at: Rect) {
        let mut at = self.window(at, "fg", "bg");
        if at.wide >= SIDE * 2 {
            self.sidebar(rect(at.x, at.y, SIDE, at.high));
            at = rect(at.x + SIDE + 1, at.y, at.wide - SIDE - 1, at.high);
        }
        self.text(at.row(0), Face::Title, "fg", "Look");
        self.text(at.row(2), Face::Body, "fg-2", "Quiet text");
        for (row, name) in [(4, "Theme"), (6, "Fonts"), (7, "Icons")] {
            self.0.push(Shape::Rule(at.row(row), "line"));
            self.text(at.row(row), Face::Body, "fg", name);
        }
        self.0.push(Shape::Fill(at.row(5), "accent"));
        self.text(at.row(5), Face::Body, "bg", "Wallpaper");
        let off = rect(at.x + at.wide - 4, at.y + 7, 4, 1);
        self.0.push(Shape::Fill(off, "dim"));
        let word = t("Off", &[]);
        self.words(off, Place::Middle, Face::Display, "fg-2", &word);
        if at.high > 9 {
            let button = rect(at.x, at.y + 9, at.wide.min(9), 1);
            self.0.push(Shape::Fill(button, "fg"));
            let word = t("Apply", &[]).to_uppercase();
            self.words(button, Place::Middle, Face::Display, "bg", &word);
        }
    }

    fn page(&mut self, at: Rect) {
        let at = self.window(at, "line", "bg");
        let last = at.high - 1;
        let words = "What you read looks like this";
        if at.high > 5 {
            self.text(at.row(last - 2), Face::Body, "fg-2", "From a friend");
        }
        self.text(at.row(last - 1), Face::Body, "fg", words);
        self.text(at.row(last), Face::Body, "accent", "A link to follow");
    }

    fn terminal(&mut self, at: Rect) {
        let at = self.window(at, "line", "bg");
        self.words(at.row(0), Place::Start, Face::Code, "fg", "$ ls");
        let names = [
            ("color4", "docs"),
            ("color2", "run"),
            ("color1", "err"),
            ("color8", "old"),
        ];
        let mut x = at.x;
        for (ink, name) in names {
            let wide = name.len() as i32;
            let here = rect(x, at.y + 1, wide, 1);
            self.words(here, Place::Start, Face::Code, ink, name);
            x += wide + 1;
        }
        let wide = (at.wide / 8).min(3);
        for (place, ink) in COLOURS.into_iter().enumerate() {
            let (row, column) = (place as i32 / 8, place as i32 % 8);
            let block = rect(at.x + column * wide, at.y + at.high - 2 + row, wide, 1);
            self.0.push(Shape::Fill(block, ink));
        }
    }

    fn notice(&mut self, at: Rect) {
        let at = self.window(at, "fg", "raise");
        self.text(at.row(0), Face::Body, "fg", "Updates are in");
        self.text(at.row(1), Face::Body, "fg-2", "37 packages");
    }
}

pub fn scene(wide: i32, high: i32) -> Vec<Shape> {
    let (wide, high) = (wide.max(LEAST.0), high.max(LEAST.1));
    let gap = i32::from(wide >= ROOMY.0);
    let rows = i32::from(high >= ROOMY.1);
    let desktop = rect(0, 1, wide, high - 1);
    let mut scene = Scene::default();
    scene.0.push(Shape::Fill(desktop, "bg"));
    scene.0.push(Shape::Dither(desktop, "dim"));
    scene.bar(rect(0, 0, wide, 1));
    let top = 1 + rows;
    let tall = high - top - rows;
    let left = ((wide - 2 * gap - 1) / 2).min(wide - 2 * gap - 1 - 18);
    let right = wide - 2 * gap - 1 - left;
    let beside = gap + left + 1;
    let upper = tall - rows - TERMINAL;
    scene.app(rect(gap, top, left, tall));
    scene.page(rect(beside, top, right, upper));
    scene.terminal(rect(beside, top + upper + rows, right, tall - rows - upper));
    let note = right.min(18) - 1;
    scene.notice(rect(wide - gap - note, top, note, 4));
    scene.0
}
