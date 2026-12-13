use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth, supersampled};
use crate::shapes::{Grid, ROOT3, hex_bounds, hex_edge, hexagon};

const LEVELS: [f64; 5] = [0.02, 0.06, 0.12, 0.22, 0.40];

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (_, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let field = colours.wash();
    let size = 52.0 * at.unit;
    let line = at.line(1.8 * at.unit);
    let inner = size * ROOT3 / 2.0;
    let (left, top, right, bottom) = hex_bounds(at, size);
    let (dx, dy) = at.drift();
    let levels = Grid::new(left, top, right, bottom, move |q, r| {
        let cx = size * ROOT3 * (q as f64 + r as f64 / 2.0) / at.height;
        let cy = size * 1.5 * r as f64 / at.height;
        (smooth(
            0.30,
            0.74,
            n.fbm(cx * 2.0 + 1.1 + dx, cy * 2.0 + 4.4 + dy, 4),
        ) * 4.99)
            .floor()
    });
    supersampled(
        move |x, y| {
            let (q, r, dx, dy) = hexagon(x, y, size);
            let ground = field(x / at.width, y / at.height);
            let level = levels.at(q, r);
            let tint = mix(second, accent, level / 4.0);
            if hex_edge(dx, dy, inner) < line {
                return mix(ground, deep, 0.35);
            }
            mix(ground, tint, LEVELS[(level as usize).min(4)])
        },
        at,
    )
}
