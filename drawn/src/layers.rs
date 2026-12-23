use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth};
use crate::pixels::{Ramp, pixels};

const LEVELS: usize = 8;
const REACH: i32 = 14;
const STEP: f64 = 0.0035;

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let (dx, dy) = at.drift();
    let scale = 0.8 + 0.6 * n.once(31);
    let tilt = (n.once(32) - 0.5) * 0.5;
    let ramps: Vec<Ramp> = (0..LEVELS)
        .map(|level| {
            let tone = level as f64 / (LEVELS - 1) as f64;
            let face = if colours.bright() {
                mix(base, mix(accent, second, tone), 0.30 * (1.0 - tone))
            } else {
                let floor = mix(deep, base, smooth(0.0, 0.35, tone));
                mix(floor, mix(second, accent, tone), 0.30 * tone)
            };
            Ramp::between(face, mix(face, deep, 0.8), 4)
        })
        .collect();
    let level = move |x: f64, y: f64| {
        let field = n.fbm(x * scale + 3.0 + dx, y * scale + 8.0 + dy, 3) + (y - 0.5) * tilt;
        ((field - 0.24) / 0.52 * LEVELS as f64).clamp(0.0, LEVELS as f64 - 1.0) as usize
    };
    pixels(at, move |cell| {
        let here = level(cell.x, cell.y);
        let above = (1..=REACH).find(|step| {
            let far = f64::from(*step) * STEP;
            level(cell.x - far * 0.7, cell.y - far) > here
        });
        let shade = above.map_or(0.0, |step| 1.0 - f64::from(step - 1) / f64::from(REACH));
        ramps[here].at(shade.powf(1.4), cell)
    })
}
