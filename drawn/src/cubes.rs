use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, shaded};
use crate::plates::Plates;
use crate::shapes::{Point, ROOT3};

const TALLEST: i64 = 5;

struct Field {
    base: Rgb,
    deep: Rgb,
    accent: Rgb,
    second: Rgb,
    light: Rgb,
    n: Noise,
    width: f64,
    edge: f64,
    step_x: f64,
    step_y: f64,
    rim: f64,
    drift: (f64, f64),
}

impl Field {
    fn at(&self, i: f64, j: f64, z: f64) -> Point {
        Point {
            x: self.width / 2.0 + (i - j) * self.step_x,
            y: (i + j) * self.step_y - z * self.edge,
        }
    }

    fn level(&self, i: i64, j: i64) -> i64 {
        let rise = self.n.fbm(
            i as f64 * 0.055 + 3.7 + self.drift.0,
            j as f64 * 0.055 + 1.3 + self.drift.1,
            4,
        );
        (((rise - 0.45) * 13.0).round() as i64).clamp(0, TALLEST)
    }

    fn top(&self, i: i64, j: i64, level: i64) -> Rgb {
        let mut top = mix(self.base, self.light, 0.07 + 0.035 * level as f64);
        if level == 0 {
            top = mix(self.base, self.second, 0.10);
        } else if level >= TALLEST - 1 {
            top = mix(top, self.accent, 0.55);
        }
        if self.n.toss(i, j, 1) < 0.008 && level > 0 {
            top = mix(top, self.accent, 0.75);
        }
        top
    }

    fn cube(&self, all: &mut Plates, i: i64, j: i64) {
        let level = self.level(i, j);
        let (fi, fj, z) = (i as f64, j as f64, level as f64);
        let top = self.top(i, j, level);
        if level > 0 {
            all.fill(
                &[
                    self.at(fi, fj + 1.0, z),
                    self.at(fi + 1.0, fj + 1.0, z),
                    self.at(fi + 1.0, fj + 1.0, 0.0),
                    self.at(fi, fj + 1.0, 0.0),
                ],
                mix(top, self.deep, 0.35),
            );
            all.fill(
                &[
                    self.at(fi + 1.0, fj, z),
                    self.at(fi + 1.0, fj + 1.0, z),
                    self.at(fi + 1.0, fj + 1.0, 0.0),
                    self.at(fi + 1.0, fj, 0.0),
                ],
                mix(top, self.deep, 0.62),
            );
        }
        all.fill(
            &[
                self.at(fi, fj, z),
                self.at(fi + 1.0, fj, z),
                self.at(fi + 1.0, fj + 1.0, z),
                self.at(fi, fj + 1.0, z),
            ],
            top,
        );
        if level > 0 {
            let rim = mix(top, self.light, 0.22);
            all.line(
                self.at(fi, fj + 1.0, z),
                self.at(fi + 1.0, fj + 1.0, z),
                self.rim,
                rim,
            );
            all.line(
                self.at(fi + 1.0, fj, z),
                self.at(fi + 1.0, fj + 1.0, z),
                self.rim,
                rim,
            );
        }
    }
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let edge = 60.0 * at.unit;
    let field = Field {
        base,
        deep,
        accent: colours.pick(&["accent", "blue"]),
        second: colours.analogous(),
        light: colours.pick(&["foreground"]),
        n,
        width: at.width,
        edge,
        step_x: edge * ROOT3 / 2.0,
        step_y: edge / 2.0,
        rim: at.line(1.2 * at.unit),
        drift: at.drift(),
    };
    let mut all = Plates::new(at.width, at.height);
    let reach = (at.width / 2.0 / field.step_x) as i64 + 2;
    let last = ((at.height + TALLEST as f64 * edge) / field.step_y) as i64 + 2;
    for v in -2..=last {
        for u in -reach..=reach {
            if (u + v) % 2 == 0 {
                field.cube(&mut all, (u + v) / 2, (v - u) / 2);
            }
        }
    }
    all.painter(shaded(colours.wash(), at))
}
