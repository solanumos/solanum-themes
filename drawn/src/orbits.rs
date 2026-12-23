use std::f64::consts::TAU;

use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix};
use crate::pixels::{Ramp, Stars, pixels, size};

const PATHS: i64 = 7;
const DASH: f64 = 6.0;

struct Path {
    radius: f64,
    x: f64,
    y: f64,
    body: f64,
    dotted: bool,
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let light = colours.pick(&["foreground"]);
    let one = size(at);
    let flat = 0.34 + 0.5 * n.once(31);
    let (sin, cos) = ((n.once(32) - 0.5) * 0.9).sin_cos();
    let left = at.width / at.height * (0.3 + 0.4 * n.once(33));
    let top = 0.42 + 0.2 * n.once(34);
    let heart = 0.09 + 0.07 * n.once(35);
    let paths: Vec<Path> = (0..PATHS)
        .map(|path| {
            let toss = |salt| n.toss(path, 5, salt);
            let out = path as f64;
            let radius = heart * 1.9 + 0.135 * out * (1.0 + 0.12 * out);
            let (sin, cos) = (toss(41) * TAU + at.t * 0.02 / (1.0 + out)).sin_cos();
            Path {
                radius,
                x: cos * radius,
                y: sin * radius,
                body: 0.006 + 0.022 * toss(42).powi(2),
                dotted: toss(43) < 0.4,
            }
        })
        .collect();
    let far = if colours.bright() {
        base
    } else {
        mix(base, deep, 0.7)
    };
    let ground = Ramp::new(vec![base, far]);
    let sun = Ramp::between(mix(base, deep, 0.9), mix(base, accent, 0.8), 4);
    let ball = Ramp::between(
        mix(base, second, 0.30),
        mix(base, mix(second, light, 0.4), 0.95),
        3,
    );
    let line = mix(base, accent, 0.34);
    let stars = Stars::new(n, colours);
    pixels(at, move |cell| {
        let (px, py) = (cell.x - left, cell.y - top);
        let (x, y) = (px * cos + py * sin, (py * cos - px * sin) / flat);
        let away = px.hypot(py);
        for path in &paths {
            let (bx, by) = (x - path.x, (y - path.y) * flat);
            if bx.hypot(by) < path.body && (away > heart || y > 0.0) {
                return ball.at(0.55 - (bx + by) / path.body * 0.5, cell);
            }
        }
        if away < heart {
            let round = (1.0 - (away / heart).powi(2)).sqrt();
            return sun.at(0.15 - (px + py) / heart * 0.55 + round * 0.35, cell);
        }
        let out = x.hypot(y);
        let slope = (x / out).hypot(y / out / flat);
        for path in &paths {
            let dash = y.atan2(x) * path.radius / one / DASH;
            let drawn = !path.dotted || dash.rem_euclid(1.0) < 0.4;
            if drawn && (out - path.radius).abs() / slope < one * 0.5 {
                return line;
            }
        }
        stars
            .at(cell, 0.0010)
            .unwrap_or_else(|| ground.at((cell.x * at.height / at.width + cell.y) * 0.5, cell))
    })
}
