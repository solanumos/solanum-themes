use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, shaded, smooth};

const STEP: f64 = 0.0008;

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.pick(&["cyan", "green", "accent"]);
    let tilt = (n.value(3.7, 1.9) - 0.5) * 1.6;
    let scale = 1.7 + n.value(5.3, 7.1) * 0.9;
    let aspect = at.width / at.height;
    let (dx, dy) = at.drift();
    let least = at.least / at.height;
    shaded(
        move |x, y| {
            let wash = mix(base, deep, smooth(0.0, 1.0, (x + y) / 2.0));
            let field = |px: f64, py: f64| {
                n.fbm(px * aspect * scale + dx, py * scale + dy, 4) * 9.0 + px * 0.8 + py * tilt
            };
            let here = field(x, y);
            let slope = (field(x + STEP, y) - here).hypot(field(x, y + STEP) - here) / STEP;
            let nearest = here.round();
            let distance = (here - nearest).abs() / slope.max(0.5);
            let (thickness, strength) = if nearest % 5.0 == 0.0 {
                (0.000_80, 0.62)
            } else {
                (0.000_42, 0.30)
            };
            let thickness = f64::max(thickness, least);
            let line = 1.0 - smooth(thickness * 0.55, thickness, distance);
            mix(
                wash,
                mix(accent, second, n.value(x * 2.5, y * 2.5)),
                line * strength,
            )
        },
        at,
    )
}
