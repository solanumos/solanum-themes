mod aurora;
mod bauhaus;
mod bloom;
pub mod burst;
mod city;
mod colours;
mod contours;
mod cubes;
mod dither;
mod dots;
mod hexagons;
mod layers;
mod life;
mod logo;
mod noise;
mod orbits;
mod paint;
mod pixels;
mod planet;
mod plates;
mod rings;
mod sand;
mod sea;
mod shapes;
mod sky;
mod tiles;
mod triangles;
mod truchet;

use std::time::Duration;

pub use colours::{Colours, NAMES};
pub use noise::seed;
pub use paint::{Image, Rgb};

use noise::Noise;
use paint::{Area, HEIGHT, render};

pub const STYLES: [&str; 20] = [
    "contours",
    "cubes",
    "tiles",
    "dots",
    "hexagons",
    "triangles",
    "truchet",
    "dither",
    "bauhaus",
    "burst",
    "sky",
    "sea",
    "planet",
    "orbits",
    "aurora",
    "city",
    "rings",
    "layers",
    "sand",
    "bloom",
];

const FLAT: [&str; 10] = [
    "sky", "sea", "planet", "orbits", "aurora", "city", "rings", "layers", "sand", "bloom",
];

pub const LARGEST: usize = 8192;

const LIVE_CELL: f64 = 8.0;
const STYLE_STEP: Duration = Duration::from_millis(500);
const LIFE_STEP: Duration = Duration::from_millis(125);

type Painter = Box<dyn Fn(usize, &mut [Rgb]) + Sync>;

fn painter(style: &str, colours: &Colours, n: Noise, at: Area) -> Painter {
    match style {
        "cubes" => Box::new(cubes::paint(colours, n, at)),
        "tiles" => Box::new(tiles::paint(colours, n, at)),
        "dots" => Box::new(dots::paint(colours, n, at)),
        "hexagons" => Box::new(hexagons::paint(colours, n, at)),
        "triangles" => Box::new(triangles::paint(colours, n, at)),
        "truchet" => Box::new(truchet::paint(colours, n, at)),
        "dither" => Box::new(dither::paint(colours, n, at)),
        "bauhaus" => Box::new(bauhaus::paint(colours, n, at)),
        "aurora" => Box::new(aurora::paint(colours, n, at)),
        "bloom" => Box::new(bloom::paint(colours, n, at)),
        "city" => Box::new(city::paint(colours, n, at)),
        "layers" => Box::new(layers::paint(colours, n, at)),
        "orbits" => Box::new(orbits::paint(colours, n, at)),
        "planet" => Box::new(planet::paint(colours, n, at)),
        "rings" => Box::new(rings::paint(colours, n, at)),
        "sand" => Box::new(sand::paint(colours, n, at)),
        "sea" => Box::new(sea::paint(colours, n, at)),
        "sky" => Box::new(sky::paint(colours, n, at)),
        "burst" => Box::new(logo::paint(colours, &burst::still(), at)),
        _ => Box::new(contours::paint(colours, n, at)),
    }
}

fn sized(width: usize, height: usize) -> (usize, usize) {
    (width.clamp(1, LARGEST), height.clamp(1, LARGEST))
}

pub fn draw(style: &str, colours: &Colours, seed: u32, width: usize, height: usize) -> Image {
    let (width, height) = sized(width, height);
    let n = Noise::new(seed);
    let at = Area::still(width, height);
    let grain = (!FLAT.contains(&style)).then(|| n.grain());
    render(width, height, &*painter(style, colours, n, at), grain)
}

pub fn gradient(top: Rgb, bottom: Rgb, seed: u32, width: usize, height: usize) -> Image {
    let (width, height) = sized(width, height);
    let grain = Noise::new(seed);
    let last = height.saturating_sub(1).max(1) as f64;
    let paint = move |y: usize, row: &mut [Rgb]| {
        let along = y as f64 / last;
        for (x, cell) in row.iter_mut().enumerate() {
            let jitter = grain.toss(x as i64, y as i64, 0) - 0.5;
            *cell = Rgb::new(
                top.r + (bottom.r - top.r) * along + jitter,
                top.g + (bottom.g - top.g) * along + jitter,
                top.b + (bottom.b - top.b) * along + jitter,
            );
        }
    };
    render(width, height, &paint, None)
}

pub struct Frame {
    pub columns: usize,
    pub rows: usize,
    pub rgb: Vec<u8>,
    pub left: i64,
    pub top: i64,
    pub cell: i64,
    pub background: Rgb,
}

impl Frame {
    pub fn still(&self, width: usize, height: usize) -> Image {
        let mut image = Image::filled(width, height, self.background);
        let cell = self.cell.max(1);
        for y in 0..image.height {
            let cy = (y as i64 - self.top).div_euclid(cell);
            if y < self.top.max(0) as usize || cy >= self.rows as i64 {
                continue;
            }
            let row = &mut image.rgb[y * image.width * 3..(y + 1) * image.width * 3];
            for (x, out) in row.chunks_mut(3).enumerate() {
                let cx = (x as i64 - self.left).div_euclid(cell);
                if (x as i64) < self.left || cx >= self.columns as i64 {
                    continue;
                }
                let at = (cy as usize * self.columns + cx as usize) * 3;
                out.copy_from_slice(&self.rgb[at..at + 3]);
            }
        }
        image
    }
}

enum Kind {
    Style {
        name: String,
        cell: usize,
        columns: usize,
        rows: usize,
    },
    Life {
        game: Box<life::Game>,
        place: life::Place,
    },
    Burst {
        player: burst::Player,
        place: logo::Place,
    },
}

pub struct Live {
    kind: Kind,
    colours: Colours,
    seed: u32,
    width: usize,
    height: usize,
    t: u64,
}

impl Live {
    pub fn new(
        kind: &str,
        colours: &Colours,
        seed: u32,
        width: usize,
        height: usize,
    ) -> Option<Live> {
        let (width, height) = sized(width, height);
        let kind = match kind {
            "life" => {
                let place = life::place(width, height);
                Kind::Life {
                    game: Box::new(life::Game::new(seed, place.columns, place.rows)),
                    place,
                }
            }
            "burst" => Kind::Burst {
                player: burst::Player::new(),
                place: logo::place(width, height),
            },
            name if STYLES.contains(&name) => {
                let cell = ((LIVE_CELL * height as f64 / HEIGHT).round() as usize).max(2);
                Kind::Style {
                    name: name.to_string(),
                    cell,
                    columns: width.div_ceil(cell),
                    rows: height.div_ceil(cell),
                }
            }
            _ => return None,
        };
        Some(Live {
            kind,
            colours: colours.clone(),
            seed,
            width,
            height,
            t: 0,
        })
    }

    pub fn recolour(&mut self, colours: &Colours) {
        self.colours = colours.clone();
    }

    pub fn wait(&self) -> Duration {
        match &self.kind {
            Kind::Style { .. } => STYLE_STEP,
            Kind::Life { .. } => LIFE_STEP,
            Kind::Burst { player, .. } => player.hold(),
        }
    }

    pub fn step(&mut self) {
        self.t += 1;
        match &mut self.kind {
            Kind::Style { .. } => {}
            Kind::Life { game, .. } => game.step(),
            Kind::Burst { player, .. } => player.step(),
        }
    }

    pub fn frame(&self) -> Frame {
        let background = self.colours.pick(&["background"]);
        match &self.kind {
            Kind::Style {
                name,
                cell,
                columns,
                rows,
            } => {
                let at = Area {
                    width: *columns as f64,
                    height: *rows as f64,
                    unit: self.height as f64 / HEIGHT / *cell as f64,
                    t: self.t as f64,
                    least: 0.8,
                    fine: false,
                };
                let n = Noise::new(self.seed);
                let image = render(*columns, *rows, &*painter(name, &self.colours, n, at), None);
                Frame {
                    columns: *columns,
                    rows: *rows,
                    rgb: image.rgb,
                    left: 0,
                    top: 0,
                    cell: *cell as i64,
                    background,
                }
            }
            Kind::Life { game, place } => {
                let ink = self.colours.pick(&["foreground"]);
                let paints =
                    life::INKS.map(|percent| life::blend(background, ink, percent).bytes());
                let mut rgb = Vec::with_capacity(game.ages().len() * 3);
                for age in game.ages() {
                    rgb.extend_from_slice(&paints[usize::from(*age).min(paints.len() - 1)]);
                }
                Frame {
                    columns: game.columns(),
                    rows: game.rows(),
                    rgb,
                    left: place.left as i64,
                    top: place.top as i64,
                    cell: place.pitch as i64,
                    background,
                }
            }
            Kind::Burst { player, place } => {
                let paints = logo::paints(&self.colours).map(Rgb::bytes);
                let mut rgb = Vec::with_capacity((logo::CELLS * logo::CELLS) as usize * 3);
                for value in logo::grid(&player.frame()) {
                    rgb.extend_from_slice(&paints[usize::from(value)]);
                }
                Frame {
                    columns: logo::CELLS as usize,
                    rows: logo::CELLS as usize,
                    rgb,
                    left: place.left,
                    top: place.top,
                    cell: place.scale / 4,
                    background,
                }
            }
        }
    }

    pub fn still(&self) -> Image {
        self.frame().still(self.width, self.height)
    }
}
