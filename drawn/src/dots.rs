use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth, supersampled};

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, _) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let light = colours.pick(&["foreground"]);
    let field = colours.wash();
    let cell = 40.0 * at.unit;
    let columns = (at.width / cell) as usize + 1;
    let rows = (at.height / cell) as usize + 1;
    let (dx, dy) = at.drift();
    let mut radius = Vec::with_capacity(columns * rows);
    let mut tint = Vec::with_capacity(columns * rows);
    for j in 0..rows {
        for i in 0..columns {
            let cx = (i as f64 + 0.5) * cell / at.height;
            let cy = (j as f64 + 0.5) * cell / at.height;
            let swell = smooth(
                0.42,
                0.78,
                n.fbm(cx * 1.6 + 7.3 + dx, cy * 1.6 + 2.9 + dy, 4),
            );
            radius.push(cell * (0.07 + 0.32 * swell));
            tint.push(mix(
                mix(base, light, 0.20),
                mix(accent, second, n.value(cx * 2.2 + 1.7, cy * 2.2 + 4.1)),
                smooth(0.05, 0.6, swell) * 0.85,
            ));
        }
    }
    supersampled(
        move |x, y| {
            let (i, j) = ((x / cell) as usize, (y / cell) as usize);
            let at_cell = (j * columns + i).min(radius.len() - 1);
            let dx = x - (i as f64 + 0.5) * cell;
            let dy = y - (j as f64 + 0.5) * cell;
            if dx.hypot(dy) < radius[at_cell] {
                return tint[at_cell];
            }
            field(x / at.width, y / at.height)
        },
        at,
    )
}
