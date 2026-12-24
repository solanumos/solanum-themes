use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix};
use crate::pixels::{Ramp, pixels};

const PITCH: f64 = 0.030;

struct Stone {
    x: f64,
    y: f64,
    wide: f64,
    high: f64,
    reach: f64,
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let light = colours.pick(&["foreground"]);
    let aspect = at.width / at.height;
    let count = 1 + (n.once(31) * 3.0) as i64;
    let stones: Vec<Stone> = (0..count)
        .map(|k| {
            let own = |salt: u32| n.toss(k, 3, salt);
            let wide = match k {
                0 => 0.10 + 0.05 * own(51),
                _ => 0.035 + 0.05 * own(51),
            };
            let place = (n.once(32) + k as f64 * 0.38).fract();
            Stone {
                x: aspect * (0.14 + 0.72 * place),
                y: 0.26 + 0.5 * own(53),
                wide,
                high: wide * (0.62 + 0.25 * own(54)),
                reach: (4.0 + 5.0 * own(55)).floor() * PITCH,
            }
        })
        .collect();
    let ground = Ramp::new(vec![
        mix(base, deep, 0.9),
        mix(base, deep, 0.45),
        base,
        mix(base, accent, 0.12),
        mix(base, accent, 0.26),
    ]);
    let rock = Ramp::between(mix(base, deep, 0.95), mix(base, light, 0.46), 5);
    let wander = at.t * 0.003;
    pixels(at, move |cell| {
        let (x, y) = (cell.x, cell.y);
        let mut along = y + (n.fbm(x * 0.5 + 2.0 + wander, y * 0.5, 2) - 0.5) * 0.10;
        let mut facing = 1.0;
        let mut nearest = f64::INFINITY;
        for stone in &stones {
            let (px, py) = ((x - stone.x) / stone.wide, (y - stone.y) / stone.high);
            let d = px.hypot(py).max(0.001);
            let bump = n.fbm(px / d + 4.0 + stone.x * 9.0, py / d + 7.0, 3) - 0.5;
            let rim = 1.0 + 0.22 * bump;
            if d < rim {
                let (px, py) = (px / rim, py / rim);
                let round = (1.0 - px * px - py * py).max(0.0).sqrt();
                let rough = n.fbm(px * 2.3 + 1.0, py * 2.3 + stone.x, 5) - 0.5;
                let lit = 0.10 + 0.95 * (round * 0.55 - px * 0.35 - py * 0.65) + rough * 0.75;
                return rock.at(lit, cell);
            }
            let away = (d - rim) * (stone.wide + stone.high) / 2.0;
            if away < stone.reach && away < nearest {
                (nearest, along) = (away, away);
                facing = (py * 0.88 + px * 0.47) / d;
            }
        }
        let furrow = (along / PITCH * std::f64::consts::TAU).sin();
        let crest = furrow.abs().powf(0.7).copysign(furrow);
        let mut tone = 0.5 - 0.42 * crest * facing;
        if nearest < 0.02 {
            tone -= 0.35 * (1.0 - nearest / 0.02);
        }
        ground.at(tone, cell)
    })
}
