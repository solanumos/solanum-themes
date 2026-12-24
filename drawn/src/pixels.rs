use std::thread;

use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, within};
use crate::shapes::bayer;

const DOT: f64 = 4.0;

#[derive(Clone, Copy)]
pub(crate) struct Cell {
    pub(crate) i: i64,
    pub(crate) j: i64,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl Cell {
    pub(crate) fn lit(self, tone: f64) -> bool {
        tone * 16.0 > bayer(self.i, self.j) + 0.5
    }
}

pub(crate) struct Ramp(Vec<Rgb>);

impl Ramp {
    pub(crate) fn new(steps: Vec<Rgb>) -> Ramp {
        Ramp(steps)
    }

    pub(crate) fn between(from: Rgb, to: Rgb, steps: usize) -> Ramp {
        let step = |step| mix(from, to, step as f64 / steps as f64);
        Ramp((0..=steps).map(step).collect())
    }

    pub(crate) fn at(&self, tone: f64, cell: Cell) -> Rgb {
        let last = self.0.len() - 1;
        let along = within(tone, 0.0, 1.0) * last as f64;
        let low = along.floor();
        let up = usize::from(cell.lit(along - low));
        self.0[(low as usize + up).min(last)]
    }
}

pub(crate) struct Stars {
    n: Noise,
    night: bool,
    paints: [Rgb; 4],
}

impl Stars {
    pub(crate) fn new(n: Noise, colours: &Colours) -> Stars {
        let base = colours.pick(&["background"]);
        let light = colours.pick(&["foreground"]);
        Stars {
            n,
            night: !colours.bright(),
            paints: [0.24, 0.40, 0.62, 0.92].map(|share| mix(base, light, share)),
        }
    }

    pub(crate) fn at(&self, cell: Cell, share: f64) -> Option<Rgb> {
        let shines = self.night && self.n.toss(cell.i, cell.j, 21) < share;
        let bright = self.n.toss(cell.i, cell.j, 22).powi(2);
        shines.then(|| self.paints[(bright * 4.0) as usize % 4])
    }
}

pub(crate) fn size(at: Area) -> f64 {
    dot(at) as f64 / at.height
}

fn dot(at: Area) -> usize {
    ((DOT * at.unit).round() as usize).max(1)
}

pub(crate) fn pixels(
    at: Area,
    shade: impl Fn(Cell) -> Rgb + Sync,
) -> impl Fn(usize, &mut [Rgb]) + Sync {
    let dot = dot(at);
    let columns = (at.width as usize).div_ceil(dot);
    let rows = (at.height as usize).div_ceil(dot);
    let mut cells = vec![Rgb::default(); columns * rows];
    let threads = thread::available_parallelism().map_or(1, |count| count.get());
    let band = rows.div_ceil(threads.min(rows));
    thread::scope(|scope| {
        for (index, chunk) in cells.chunks_mut(band * columns).enumerate() {
            let shade = &shade;
            scope.spawn(move || {
                for (offset, out) in chunk.iter_mut().enumerate() {
                    let i = offset % columns;
                    let j = index * band + offset / columns;
                    *out = shade(Cell {
                        i: i as i64,
                        j: j as i64,
                        x: (i as f64 + 0.5) * dot as f64 / at.height,
                        y: (j as f64 + 0.5) * dot as f64 / at.height,
                    });
                }
            });
        }
    });
    move |y, row| {
        let line = &cells[y / dot * columns..][..columns];
        for (x, out) in row.iter_mut().enumerate() {
            *out = line[x / dot];
        }
    }
}
