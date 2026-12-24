use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix};
use crate::pixels::{Ramp, pixels};

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let low = colours.pick(&["red", "orange", "accent"]);
    let high = colours.warm();
    let cool = colours.pick(&["cyan", "blue", "accent"]);
    let aspect = at.width / at.height;
    let (drift, _) = at.drift();
    let radius = 0.17 + 0.09 * n.once(31);
    let line = 0.60 + 0.06 * n.once(32);
    let left = aspect * (0.3 + 0.4 * n.once(33));
    let top = line - radius * (0.1 + 0.5 * n.once(34));
    let (above, below) = if colours.bright() {
        (mix(base, cool, 0.22), mix(base, cool, 0.34))
    } else {
        (deep, deep)
    };
    let sky = Ramp::new(vec![
        above,
        base,
        mix(base, low, 0.12),
        mix(base, low, 0.26),
        mix(base, mix(low, high, 0.5), 0.45),
    ]);
    let sun = Ramp::between(mix(base, low, 0.85), mix(base, high, 0.95), 3);
    let water = Ramp::new(vec![
        below,
        mix(below, cool, 0.12),
        mix(below, cool, 0.24),
        mix(base, cool, 0.38),
    ]);
    pixels(at, move |cell| {
        let (x, y) = (cell.x, cell.y);
        if y < line {
            let away = (x - left).hypot(y - top) - radius;
            if away < 0.0 {
                return sun.at((line - y) / (radius * 1.6), cell);
            }
            let cloud = n.fbm(x * 0.7 + 4.0 + drift, y * 5.0, 4) - 0.5;
            let glow = 0.30 * (-away / (radius * 0.9)).exp();
            return sky.at(0.75 * (y / line).powi(3) + glow + cloud * 0.22, cell);
        }
        let near = (y - line) / (1.0 - line);
        let wave = near.powf(0.62) * 26.0;
        let row = wave.floor();
        let ripple = n.value(
            x * (9.0 - 6.0 * near) + row * 17.3 + drift * 20.0,
            row * 5.7,
        );
        let half = radius * (0.95 - 0.25 * near) * (0.45 + 0.75 * n.value(row * 1.9, 3.0));
        let crest = wave - row < 0.62 - 0.1 * near;
        if crest && (x - left).abs() < half * (0.6 + 0.6 * ripple) {
            return sun.at(0.75 - near * 0.9, cell);
        }
        let shine = 0.75 * (1.0 - near).powi(3) + 0.2 + (ripple - 0.5) * 0.5;
        water.at(if crest { shine } else { shine - 0.18 }, cell)
    })
}
