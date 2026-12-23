use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth};
use crate::pixels::{Ramp, Stars, pixels};
use crate::shapes::bayer;

const CURTAINS: i32 = 3;

struct Light {
    n: Noise,
    slant: f64,
    drift: f64,
}

impl Light {
    fn at(&self, x: f64, y: f64) -> (f64, f64) {
        let (n, drift) = (self.n, self.drift);
        let x = x + (y - 0.6) * self.slant;
        let mut brightest = (0.0, 0.0);
        for curtain in 0..CURTAINS {
            let own = f64::from(curtain);
            let sway = n.fbm(x * 0.8 + own * 7.0 + drift * 2.0, own * 3.0 + 1.0, 2) - 0.5;
            let fold = n.fbm(x * 4.2 + own * 3.0 + drift * 4.0, own + 6.0, 2) - 0.5;
            let foot = 0.32 + 0.15 * own + sway * 0.52 + fold * 0.07;
            let tall = 0.15 + 0.27 * n.value(x * 2.1 + own * 5.0 + drift * 3.0, 4.0 + own);
            let up = (foot - y) / tall;
            if up < -0.25 {
                continue;
            }
            let ray = n.fbm(x * 18.0 + own * 11.0 + drift * 6.0, own * 2.0 + y * 0.35, 3);
            let alive = smooth(0.28, 0.60, n.fbm(x * 0.9 + own * 13.0, 8.0 + own, 2));
            let fade = (-up.max(0.0) * 2.3).exp() * smooth(-0.25, 0.16, up);
            let tone = fade * (0.12 + 0.88 * alive) * (0.35 + ray) * (0.88 + 0.12 * own);
            if tone > brightest.0 {
                brightest = (tone, up);
            }
        }
        brightest
    }
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let night = if colours.bright() {
        base
    } else {
        mix(deep, base, 0.45)
    };
    let hues = [
        colours.pick(&["green", "cyan", "accent"]),
        colours.pick(&["cyan", "accent"]),
        colours.pick(&["magenta", "blue", "accent"]),
    ];
    let ramps = hues.map(|hue| Ramp::between(night, mix(night, hue, 0.70), 6));
    let stars = Stars::new(n, colours);
    let light = Light {
        n,
        slant: (n.once(31) - 0.5) * 0.7,
        drift: at.drift().0,
    };
    let shore = 0.77 + 0.06 * n.once(32);
    let land = mix(night, deep, 0.8);
    pixels(at, move |cell| {
        let under = cell.y - shore;
        let hill = 0.004 + 0.014 * n.fbm(cell.x * 5.0, 2.0, 4);
        if (-hill..0.004).contains(&under) {
            return land;
        }
        let (tone, height) = if under > 0.0 {
            let wave = n.value(cell.x * 3.0 + 1.0, cell.y * 90.0) - 0.5;
            let x = cell.x + wave * (0.02 + under * 0.2);
            let (tone, height) = light.at(x, shore - under * 1.9);
            (tone * (0.62 + wave * 0.35), height)
        } else {
            light.at(cell.x, cell.y)
        };
        if tone < 0.10 && under < 0.0 {
            if let Some(star) = stars.at(cell, 0.0014) {
                return star;
            }
        }
        let height = height + (bayer(cell.i + 1, cell.j + 2) / 16.0 - 0.5) * 0.6;
        let hue = usize::from(height > 0.30) + usize::from(height > 0.95);
        ramps[hue].at(tone * 1.15, cell)
    })
}
