use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, shaded, smooth};
use crate::shapes::{Grid, bayer};

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let field = colours.wash();
    let least = if at.fine { 2 } else { 1 };
    let dot = ((10.0 * at.unit).round() as i64).max(least);
    let (dx, dy) = at.drift();
    let center = move |px: i64, py: i64| {
        (
            (px as f64 + 0.5) * dot as f64 / at.height,
            (py as f64 + 0.5) * dot as f64 / at.height,
        )
    };
    let levels = Grid::new(
        0,
        0,
        at.width as i64 / dot + 1,
        at.height as i64 / dot + 1,
        move |px, py| {
            let (cx, cy) = center(px, py);
            smooth(
                0.40,
                0.80,
                n.fbm(cx * 1.4 + 3.3 + dx, cy * 1.4 + 6.6 + dy, 5),
            ) * 0.55
        },
    );
    shaded(
        move |x, y| {
            let px = (x * at.width).round() as i64 / dot;
            let py = (y * at.height).round() as i64 / dot;
            let (cx, cy) = center(px, py);
            let ground = field(x, y);
            if levels.at(px, py) * 16.0 > bayer(px, py) + 0.5 {
                let tone = smooth(0.25, 0.75, n.value(cx * 1.2 + 9.1, cy * 1.2 + 0.7));
                return mix(ground, mix(accent, second, tone), 0.7);
            }
            ground
        },
        at,
    )
}
