use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth, supersampled};
use crate::shapes::{Grid, ROOT3};

fn triangle_at(x: f64, y: f64, side: f64, tall: f64) -> (i64, i64, i64, f64) {
    let b = y / tall;
    let a = x / side - b / 2.0;
    let (ia, ib) = (a.floor(), b.floor());
    let (fa, fb) = (a - ia, b - ib);
    if fa + fb > 1.0 {
        let edge = (1.0 - fa).min(1.0 - fb).min(fa + fb - 1.0) * tall;
        return (ia as i64, ib as i64, 1, edge);
    }
    (
        ia as i64,
        ib as i64,
        0,
        fa.min(fb).min(1.0 - fa - fb) * tall,
    )
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let side = 120.0 * at.unit;
    let line = at.line(0.9 * at.unit);
    let tall = side * ROOT3 / 2.0;
    let (dx, dy) = at.drift();
    let shades = Grid::new(
        (-(at.height + 2.0) / tall / 2.0) as i64 - 2,
        -4,
        ((at.width + 2.0) / side) as i64 + 2,
        2 * ((at.height + 2.0) / tall) as i64 + 4,
        move |i, j| {
            let third = (1 + (j & 1)) as f64 / 3.0;
            let (ca, cb) = (i as f64 + third, (j >> 1) as f64 + third);
            let cx = (ca + cb / 2.0) * side / at.height;
            let cy = cb * tall / at.height;
            smooth(
                0.28,
                0.72,
                n.fbm(cx * 2.4 + 2.2 + dx, cy * 2.4 + 8.1 + dy, 4) + (n.toss(i, j, 3) - 0.5) * 0.08,
            )
        },
    );
    supersampled(
        move |x, y| {
            let (ia, ib, half, edge) = triangle_at(x, y, side, tall);
            let t = shades.at(ia, ib * 2 + half);
            let mut face = mix(mix(deep, second, 0.12), base, t * 2.0);
            if t > 0.5 {
                face = mix(base, mix(base, accent, 0.4), (t - 0.5) * 2.0);
            }
            if edge < line {
                return mix(face, deep, 0.25);
            }
            face
        },
        at,
    )
}
