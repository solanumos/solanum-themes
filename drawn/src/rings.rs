use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth};
use crate::pixels::{Ramp, pixels};

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let (dx, dy) = at.drift();
    let left = at.width / at.height * (0.12 + 0.76 * n.once(31));
    let top = 0.15 + 0.8 * n.once(32);
    let count = 9.0 + 9.0 * n.once(33);
    let ramp = Ramp::new(vec![
        mix(base, deep, if colours.bright() { 0.3 } else { 0.9 }),
        base,
        mix(base, mix(second, accent, 0.5), 0.10),
        mix(base, accent, 0.22),
        mix(base, accent, 0.38),
    ]);
    pixels(at, move |cell| {
        let (x, y) = (cell.x - left, cell.y - top);
        let away = x.hypot(y).max(0.0001);
        let wobble = n.fbm(x / away * 0.9 + 5.0 + dx, y / away * 0.9 + 9.0 + dy, 4) - 0.5;
        let grain = n.fbm(cell.x * 2.2 + 2.0, cell.y * 2.2 + 6.0, 3) - 0.5;
        let grown = away * (1.0 + 0.55 * wobble) + grain * 0.10;
        let along = grown * count + n.value(grown * 5.0 + 3.0, 0.5) * 2.0;
        let ring = along.floor();
        let edge = (along - ring).powi(3) * (0.35 + 0.5 * n.toss(ring as i64, 7, 41));
        ramp.at(0.18 + edge - smooth(0.0, 0.9, away) * 0.12, cell)
    })
}
