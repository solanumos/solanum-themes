use crate::burst::{Frame, SIZE, lit};
use crate::colours::Colours;
use crate::paint::{Area, HEIGHT, Rgb};
use crate::shapes::bayer;

const MARGIN: i64 = 6;
const SUB: i64 = 4;
const SPAN: i64 = SIZE as i64 + 2 * MARGIN;
pub(crate) const CELLS: i64 = SPAN * SUB;

#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) scale: i64,
    pub(crate) left: i64,
    pub(crate) top: i64,
}

pub(crate) fn place(width: usize, height: usize) -> Place {
    let scale = SUB * ((SUB as f64 * height as f64 / HEIGHT).round() as i64).max(1);
    let size = SIZE as i64;
    Place {
        scale,
        left: (width as i64 - size * scale) / 2 - MARGIN * scale,
        top: (height as i64 - size * scale) / 2 - MARGIN * scale,
    }
}

fn blurred(glow: &[f64], across: bool) -> Vec<f64> {
    let mut pass = vec![0.0; glow.len()];
    for (at, out) in pass.iter_mut().enumerate() {
        let (x, y) = (at as i64 % SPAN, at as i64 / SPAN);
        let mut sum = 0.0;
        for k in -2..=2 {
            let (xx, yy) = if across { (x + k, y) } else { (x, y + k) };
            if xx >= 0 && yy >= 0 && xx < SPAN && yy < SPAN {
                sum += glow[(yy * SPAN + xx) as usize];
            }
        }
        *out = sum / 5.0;
    }
    pass
}

fn glow_of(frame: &Frame) -> Vec<f64> {
    let mut glow: Vec<f64> = (0..SPAN * SPAN)
        .map(|at| {
            let lit = lit(frame, at % SPAN - MARGIN, at / SPAN - MARGIN);
            if lit { 1.0 } else { 0.0 }
        })
        .collect();
    for _ in 0..2 {
        glow = blurred(&blurred(&glow, true), false);
    }
    glow
}

fn halo_at(glow: &[f64], gx: i64, gy: i64, sx: i64, sy: i64) -> bool {
    let value = |x: i64, y: i64| {
        if x < SPAN && y < SPAN {
            glow[(y * SPAN + x) as usize]
        } else {
            0.0
        }
    };
    let fx = (sx as f64 + 0.5) / SUB as f64;
    let fy = (sy as f64 + 0.5) / SUB as f64;
    let g = (value(gx, gy) * (1.0 - fx) + value(gx + 1, gy) * fx) * (1.0 - fy)
        + (value(gx, gy + 1) * (1.0 - fx) + value(gx + 1, gy + 1) * fx) * fy;
    let (px, py) = (gx * SUB + sx, gy * SUB + sy);
    g * 1.35 * 16.0 > bayer(px, py) + 0.5
}

pub(crate) fn grid(frame: &Frame) -> Vec<u8> {
    let glow = glow_of(frame);
    (0..CELLS * CELLS)
        .map(|at| {
            let (x, y) = (at % CELLS, at / CELLS);
            let (gx, gy) = (x / SUB, y / SUB);
            if lit(frame, gx - MARGIN, gy - MARGIN) {
                1
            } else if halo_at(&glow, gx, gy, x % SUB, y % SUB) {
                2
            } else {
                0
            }
        })
        .collect()
}

pub(crate) fn paints(colours: &Colours) -> [Rgb; 3] {
    [
        colours.pick(&["background"]),
        colours.pick(&["foreground"]),
        colours.pick(&["accent", "blue"]),
    ]
}

pub(crate) fn paint(
    colours: &Colours,
    frame: &Frame,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let paints = paints(colours);
    let grid = grid(frame);
    let place = place(at.width as usize, at.height as usize);
    let size = place.scale / SUB;
    move |y, row| {
        let y = y as i64;
        let cy = (y - place.top).div_euclid(size);
        for (x, cell) in row.iter_mut().enumerate() {
            let x = x as i64;
            let cx = (x - place.left).div_euclid(size);
            *cell = paints[0];
            if y >= place.top && x >= place.left && cx < CELLS && cy < CELLS {
                *cell = paints[grid[(cy * CELLS + cx) as usize] as usize];
            }
        }
    }
}
