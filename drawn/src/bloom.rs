use crate::burst::{SIZE, lit, still};
use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth};
use crate::pixels::{Ramp, pixels, size};

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let light = colours.pick(&["foreground"]);
    let one = size(at);
    let half = SIZE as f64 / 2.0;
    let block = ((0.0275 + 0.0175 * n.once(31)) / one).round().max(2.0) * one;
    let left = (at.width / at.height * (0.42 + 0.38 * n.once(32)) / one).round() * one;
    let top = ((0.32 + 0.36 * n.once(33)) / one).round() * one;
    let frame = still();
    let far = if colours.bright() { base } else { deep };
    let ground = Ramp::new(vec![
        far,
        mix(far, accent, 0.05),
        mix(far, accent, 0.11),
        mix(far, accent, 0.19),
    ]);
    let petal = Ramp::between(
        mix(far, accent, 0.14),
        mix(base, mix(accent, light, 0.3), 0.80),
        6,
    );
    let breath = (at.t * 0.1).sin() * 0.12;
    pixels(at, move |cell| {
        let (x, y) = (
            (cell.x - left) / block + half,
            (cell.y - top) / block + half,
        );
        let away = (x - half).hypot(y - half) / half;
        let edge = one / block * 0.75;
        let inside = x.fract() > edge && y.fract() > edge;
        if inside && lit(&frame, x.floor() as i64, y.floor() as i64) {
            return petal.at(
                0.10 + 0.90 * (1.0 - smooth(0.15, 1.20, away)) + breath,
                cell,
            );
        }
        ground.at(0.95 * (1.0 - smooth(0.0, 1.45 + breath, away)), cell)
    })
}
