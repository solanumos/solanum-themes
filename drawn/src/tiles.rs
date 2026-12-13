use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, supersampled};
use crate::shapes::{Grid, Point, ROOT3, hex_bounds, hex_edge, hexagon};

struct Paints {
    bright: [Rgb; 3],
    second: Rgb,
    light: Rgb,
    deep: Rgb,
    dusk: Rgb,
}

impl Paints {
    fn face(&self, ground: Rgb, kind: f64, chance: f64, which: usize) -> Rgb {
        if kind > 0.66 || chance < 0.012 {
            return self.bright[which];
        }
        if kind < 0.33 {
            if which == 2 {
                return self.dusk;
            }
            return mix(ground, self.second, [0.24, 0.13][which]);
        }
        if which == 2 {
            return mix(ground, self.deep, 0.32);
        }
        mix(ground, self.light, [0.07, 0.025][which])
    }
}

fn face_of(dx: f64, dy: f64) -> usize {
    let angle = (-dy).atan2(dx).to_degrees();
    if (30.0..150.0).contains(&angle) {
        0
    } else if !(-90.0..150.0).contains(&angle) {
        1
    } else {
        2
    }
}

fn spoke_edge(mut edge: f64, dx: f64, dy: f64) -> f64 {
    let half = ROOT3 / 2.0;
    let spokes = [
        Point { x: half, y: -0.5 },
        Point { x: -half, y: -0.5 },
        Point { x: 0.0, y: 1.0 },
    ];
    for spoke in spokes {
        if dx * spoke.x + dy * spoke.y > 0.0 {
            edge = edge.min((dx * spoke.y - dy * spoke.x).abs());
        }
    }
    edge
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.analogous();
    let paints = Paints {
        bright: [
            mix(base, accent, 0.62),
            mix(base, accent, 0.40),
            mix(deep, accent, 0.22),
        ],
        second,
        light: colours.pick(&["foreground"]),
        deep,
        dusk: mix(deep, second, 0.10),
    };
    let field = colours.wash();
    let size = 84.0 * at.unit;
    let line = at.line(0.8 * at.unit);
    let inner = size * ROOT3 / 2.0;
    let (left, top, right, bottom) = hex_bounds(at, size);
    let (dx, dy) = at.drift();
    let kinds = Grid::new(left, top, right, bottom, move |q, r| {
        n.fbm(q as f64 * 0.11 + 5.1 + dx, r as f64 * 0.11 + 2.3 + dy, 3)
    });
    let chances = Grid::new(left, top, right, bottom, move |q, r| n.toss(q, r, 2));
    supersampled(
        move |x, y| {
            let (q, r, dx, dy) = hexagon(x, y, size);
            let ground = field(x / at.width, y / at.height);
            let face = paints.face(ground, kinds.at(q, r), chances.at(q, r), face_of(dx, dy));
            if spoke_edge(hex_edge(dx, dy, inner), dx, dy) < line {
                return mix(face, deep, 0.35);
            }
            face
        },
        at,
    )
}
