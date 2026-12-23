use std::f64::consts::TAU;

use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth};
use crate::pixels::{Ramp, Stars, pixels};

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let light = colours.pick(&["foreground"]);
    let (drift, _) = at.drift();
    let radius = 0.26 + 0.5 * n.once(31).powi(2);
    let left = at.width / at.height * (0.25 + 0.55 * n.once(32));
    let top = 0.45 + 0.35 * n.once(33) + (radius - 0.26) * 0.9;
    let turn = n.once(34) * TAU;
    let depth = n.once(35) * 1.3 - 0.75;
    let length = (1.0 + depth * depth).sqrt();
    let (lx, ly, lz) = (turn.cos() / length, turn.sin() / length, depth / length);
    let (sin, cos) = ((n.once(36) - 0.5) * 1.2).sin_cos();
    let banded = n.once(37) > 0.5;
    let body = Ramp::new(vec![
        mix(base, deep, 0.6),
        mix(base, second, 0.16),
        mix(base, mix(second, accent, 0.4), 0.34),
        mix(base, accent, 0.58),
        mix(base, mix(accent, light, 0.35), 0.82),
    ]);
    let air = Ramp::between(base, mix(base, accent, 0.55), 4);
    let stars = Stars::new(n, colours);
    pixels(at, move |cell| {
        let (x, y) = ((cell.x - left) / radius, (cell.y - top) / radius);
        let away = x.hypot(y);
        if away < 1.0 {
            let z = (1.0 - away * away).sqrt();
            let lit = (x * lx + y * ly + z * lz).max(0.0).powf(0.85);
            let skin = if banded {
                let (across, along) = (y * cos + x * sin, x * cos - y * sin);
                let bend = n.fbm(along * 1.4 + 3.0 + drift * 12.0, across * 7.0, 4) - 0.5;
                n.fbm(8.0 + drift * 2.0, across * 5.5 + bend * 0.7, 3)
            } else {
                n.fbm(x * 2.2 + 5.0 + drift * 8.0, y * 2.2 + 1.0, 5)
            };
            return body.at(lit * (0.55 + 0.75 * smooth(0.25, 0.75, skin)), cell);
        }
        let side = ((x * lx + y * ly) / away * 0.5 + 0.5).powi(2);
        let rim = (-(away - 1.0) * 9.0).exp() * (0.15 + 0.75 * side);
        if rim < 0.08 {
            if let Some(star) = stars.at(cell, 0.0013) {
                return star;
            }
        }
        air.at(rim, cell)
    })
}
