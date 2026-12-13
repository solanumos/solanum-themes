mod bauhaus;
pub mod burst;
mod colours;
mod contours;
mod cubes;
mod dither;
mod dots;
mod hexagons;
mod logo;
mod noise;
mod paint;
mod plates;
mod shapes;
mod tiles;
mod triangles;
mod truchet;

pub use colours::{Colours, NAMES};
pub use noise::seed;
pub use paint::{Image, Rgb};

use noise::Noise;
use paint::{Area, render};

pub const STYLES: [&str; 10] = [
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
];

pub const LARGEST: usize = 8192;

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
    render(
        width,
        height,
        &*painter(style, colours, n, at),
        Some(n.grain()),
    )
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
