use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth};
use crate::pixels::{Ramp, Stars, pixels};

fn paints(colours: &Colours) -> (Ramp, Ramp) {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    if colours.bright() {
        let warm = colours.warm();
        let haze = vec![
            mix(base, accent, 0.30),
            mix(base, accent, 0.21),
            mix(base, accent, 0.13),
            mix(base, accent, 0.05),
            base,
            mix(base, warm, 0.18),
        ];
        let sun = Ramp::between(mix(base, warm, 0.50), mix(base, warm, 0.82), 4);
        return (Ramp::new(haze), sun);
    }
    let light = colours.pick(&["foreground"]);
    let haze = vec![
        deep,
        base,
        mix(base, accent, 0.10),
        mix(base, accent, 0.21),
        mix(base, mix(accent, second, 0.35), 0.34),
        mix(base, mix(accent, second, 0.7), 0.48),
    ];
    let moon = vec![
        mix(base, accent, 0.16),
        mix(base, mix(accent, light, 0.4), 0.42),
        mix(base, mix(accent, light, 0.7), 0.68),
        mix(base, light, 0.86),
        mix(base, light, 0.97),
    ];
    (Ramp::new(haze), Ramp::new(moon))
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let day = colours.bright();
    let (haze, face) = paints(colours);
    let stars = Stars::new(n, colours);
    let aspect = at.width / at.height;
    let (drift, _) = at.drift();
    let radius = 0.035 + 0.23 * n.once(31);
    let (left, top) = (aspect * (0.2 + 0.6 * n.once(32)), 0.30 + 0.24 * n.once(33));
    let lean = (n.once(34) - 0.5) * 1.6;
    let milky = smooth(0.45, 0.8, n.once(35));
    let rise = 0.35 + 0.4 * n.once(36);
    let shadow = (n.once(37) - 0.35) * 2.4;
    pixels(at, move |cell| {
        let (x, y) = (cell.x, cell.y);
        let away = (x - left).hypot(y - top);
        let cloud = n.fbm(x * 0.7 + drift * 3.0 + 4.0, y * 5.0 + 1.0, 5) - 0.5;
        let glow = 0.20 * (-(away - radius).max(0.0) / (0.05 + radius)).exp();
        let across = (y - rise - (x - aspect / 2.0) * lean) * 4.2;
        let dust = milky
            * (-across * across).exp()
            * (1.3 * n.fbm(x * 2.4 + 7.0, y * 2.4 + 2.0, 5) + 0.02);
        let tone = 0.03
            + 0.58 * smooth(0.35, 1.15, y + cloud * 0.7)
            + glow
            + if day { 0.0 } else { 0.16 * dust };
        if away < radius {
            let (px, py) = ((x - left) / radius, (y - top) / radius);
            let streak = n.fbm(x * 1.1 + 2.0 + drift * 4.0, y * 13.0 + 5.0, 3) - 0.5;
            let veil = smooth(0.12, 0.28, streak + py * 0.14);
            if veil > 0.35 && cell.lit(veil) {
                return haze.at(tone + 0.12, cell);
            }
            if day {
                return face.at(0.55 - py * 0.6, cell);
            }
            let seas = smooth(0.45, 0.58, n.fbm(px * 1.5 + 9.0, py * 1.5 + 3.0, 5));
            let round = (1.0 - px * px - py * py).max(0.0).sqrt();
            let lit = smooth(-0.1, 0.5, round - (px * 0.9 + py * 0.35) * shadow);
            return face.at(lit * (0.98 - seas * 0.42), cell);
        }
        let share = (0.0011 + 0.007 * dust) * (1.0 - smooth(0.24, 0.5, tone));
        stars.at(cell, share).unwrap_or_else(|| haze.at(tone, cell))
    })
}
