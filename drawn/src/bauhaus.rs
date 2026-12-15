use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, supersampled};
use crate::truchet::epoch;

const CHANGES: f64 = 30.0;

fn shape(n: Noise, i: i64, j: i64, salt: u32, u: f64, v: f64) -> bool {
    let toss = |offset: u32| n.toss(i, j, salt.wrapping_add(offset));
    let (cu, cv) = (toss(7).round(), toss(8).round());
    match (toss(6) * 10.0) as i64 {
        0 => (u - cu).hypot(v - cv) < 1.0,
        1 => (u - 0.5).hypot(v - cv) < 0.5,
        2 => (u - 0.5).hypot(v - 0.5) < 0.36,
        3 => (u > v) == (cu > 0.5),
        4 => {
            let r = (u - 0.5).hypot(v - 0.5);
            r > 0.2 && r < 0.4
        }
        5 => (u - cu).hypot(v - cv) < 0.5 || (u - 1.0 + cu).hypot(v - 1.0 + cv) < 0.5,
        _ => false,
    }
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, _) = colours.depths();
    let paints = [
        colours.pick(&["accent", "blue"]),
        colours.analogous(),
        colours.pick(&["foreground"]),
    ];
    let field = colours.wash();
    let cell = 160.0 * at.unit;
    supersampled(
        move |x, y| {
            let (i, j) = ((x / cell) as i64, (y / cell) as i64);
            let (u, v) = (x / cell - i as f64, y / cell - j as f64);
            let salt = epoch(n, i, j, 13, at, CHANGES).wrapping_mul(16);
            let paint = |offset: u32| {
                let pick = (n.toss(i, j, salt.wrapping_add(offset)) * paints.len() as f64) as usize;
                mix(base, paints[pick.min(paints.len() - 1)], 0.55)
            };
            let mut back = field(x / at.width, y / at.height);
            if n.toss(i, j, salt.wrapping_add(5)) < 0.25 {
                back = mix(back, paint(10), 0.18);
            }
            if shape(n, i, j, salt, u, v) {
                return paint(11);
            }
            back
        },
        at,
    )
}
