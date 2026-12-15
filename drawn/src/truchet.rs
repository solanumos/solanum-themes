use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, supersampled};

const TURNS: f64 = 40.0;

pub(crate) fn epoch(n: Noise, i: i64, j: i64, salt: u32, at: Area, every: f64) -> u32 {
    ((at.t + n.toss(i, j, salt) * every) / every).floor() as u32
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let field = colours.wash();
    let cell = 90.0 * at.unit;
    let line = at.line(1.8 * at.unit);
    let (dx, dy) = at.drift();
    supersampled(
        move |x, y| {
            let (i, j) = ((x / cell) as i64, (y / cell) as i64);
            let (mut u, v) = (x / cell - i as f64, y / cell - j as f64);
            let mut turned = 0;
            let salt = 4u32.wrapping_add(epoch(n, i, j, 12, at, TURNS).wrapping_mul(16));
            if n.toss(i, j, salt) < 0.5 {
                u = 1.0 - u;
                turned = 1;
            }
            let near = u.hypot(v);
            let far = (1.0 - u).hypot(1.0 - v);
            let mut ground = field(x / at.width, y / at.height);
            if (near < 0.5 || far < 0.5) == ((i + j + turned) % 2 == 0) {
                ground = mix(ground, accent, 0.07);
            }
            if (near - 0.5).abs().min((far - 0.5).abs()) * cell < line {
                let wave = n.value(
                    x / at.height * 3.0 + 0.5 + dx * 8.0,
                    y / at.height * 3.0 + 0.5 + dy * 8.0,
                );
                return mix(ground, mix(accent, second, wave), 0.7);
            }
            ground
        },
        at,
    )
}
