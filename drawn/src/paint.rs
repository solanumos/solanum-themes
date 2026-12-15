use std::thread;

use crate::noise::Noise;

pub(crate) const HEIGHT: f64 = 1600.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    pub const fn new(r: f64, g: f64, b: f64) -> Rgb {
        Rgb { r, g, b }
    }

    pub fn from_bytes([r, g, b]: [u8; 3]) -> Rgb {
        Rgb::new(f64::from(r), f64::from(g), f64::from(b))
    }

    pub fn bytes(self) -> [u8; 3] {
        [byte(self.r), byte(self.g), byte(self.b)]
    }

    fn shifted(self, by: f64) -> [u8; 3] {
        [byte(self.r + by), byte(self.g + by), byte(self.b + by)]
    }
}

pub(crate) fn byte(value: f64) -> u8 {
    within(value.round(), 0.0, 255.0) as u8
}

pub(crate) fn within(value: f64, low: f64, high: f64) -> f64 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

pub(crate) fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let t = within(t, 0.0, 1.0);
    Rgb::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

pub(crate) fn smooth(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = within((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy)]
pub(crate) struct Area {
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) unit: f64,
    pub(crate) t: f64,
    pub(crate) least: f64,
    pub(crate) fine: bool,
}

impl Area {
    pub(crate) fn still(width: usize, height: usize) -> Area {
        Area {
            width: width as f64,
            height: height as f64,
            unit: height as f64 / HEIGHT,
            t: 0.0,
            least: 0.0,
            fine: true,
        }
    }

    pub(crate) fn drift(self) -> (f64, f64) {
        (self.t * 0.004, self.t * 0.0025)
    }

    pub(crate) fn line(self, thickness: f64) -> f64 {
        thickness.max(self.least)
    }
}

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl Image {
    pub fn filled(width: usize, height: usize, colour: Rgb) -> Image {
        let width = width.max(1);
        let height = height.max(1);
        Image {
            width,
            height,
            rgb: colour.bytes().repeat(width * height),
        }
    }

    pub fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
        writer
            .write_image_data(&self.rgb)
            .map_err(|error| error.to_string())?;
        writer.finish().map_err(|error| error.to_string())?;
        Ok(out)
    }
}

pub(crate) fn render(
    width: usize,
    height: usize,
    paint: &(dyn Fn(usize, &mut [Rgb]) + Sync),
    grain: Option<Noise>,
) -> Image {
    let width = width.max(1);
    let height = height.max(1);
    let mut rgb = vec![0u8; width * height * 3];
    let threads = thread::available_parallelism().map_or(1, |count| count.get());
    let band = height.div_ceil(threads.min(height));
    thread::scope(|scope| {
        for (index, chunk) in rgb.chunks_mut(band * width * 3).enumerate() {
            scope.spawn(move || {
                let mut row = vec![Rgb::default(); width];
                for (offset, line) in chunk.chunks_mut(width * 3).enumerate() {
                    let y = index * band + offset;
                    paint(y, &mut row);
                    for (x, (colour, out)) in row.iter().zip(line.chunks_mut(3)).enumerate() {
                        let shift = grain
                            .map_or(0.0, |grain| (grain.lattice(x as i64, y as i64) - 0.5) * 2.4);
                        out.copy_from_slice(&colour.shifted(shift));
                    }
                }
            });
        }
    });
    Image { width, height, rgb }
}

pub(crate) fn shaded(
    shade: impl Fn(f64, f64) -> Rgb + Sync,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync {
    move |y, row| {
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = shade(x as f64 / at.width, y as f64 / at.height);
        }
    }
}

pub(crate) fn supersampled(
    shade: impl Fn(f64, f64) -> Rgb + Sync,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync {
    let k = match (at.fine, at.unit > 1.0) {
        (false, _) => 1,
        (true, true) => 2,
        (true, false) => 3,
    };
    let side = f64::from(k);
    let count = side * side;
    shaded(
        move |x, y| {
            let mut sum = Rgb::default();
            for sy in 0..k {
                for sx in 0..k {
                    let c = shade(
                        x * at.width + (f64::from(sx) + 0.5) / side,
                        y * at.height + (f64::from(sy) + 0.5) / side,
                    );
                    sum = Rgb::new(sum.r + c.r, sum.g + c.g, sum.b + c.b);
                }
            }
            Rgb::new(sum.r / count, sum.g / count, sum.b / count)
        },
        at,
    )
}
