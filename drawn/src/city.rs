use crate::colours::Colours;
use crate::noise::Noise;
use crate::paint::{Area, Rgb, mix, smooth};
use crate::pixels::{Cell, Ramp, Stars, pixels, size};

const WIDE: [f64; 3] = [0.055, 0.075, 0.115];
const RISE: [f64; 3] = [0.30, 0.19, 0.085];
const VARY: [f64; 3] = [0.20, 0.16, 0.11];
const LIT: [f64; 3] = [0.05, 0.13, 0.16];
const GLOW: [f64; 3] = [0.32, 0.58, 0.82];

struct House {
    number: i64,
    place: i64,
    span: i64,
    top: f64,
}

fn street(n: Noise, layer: usize, columns: i64, one: f64) -> Vec<House> {
    let own = layer as i64;
    let wide = WIDE[layer] / one;
    let mut houses = Vec::with_capacity(columns as usize);
    let mut number = 0;
    while (houses.len() as i64) < columns {
        let toss = |salt| n.toss(number, own, salt);
        let span = (wide * (0.5 + toss(61))) as i64 + 1;
        let crowd = n.fbm(houses.len() as f64 * one * 2.4 + 3.0, own as f64 * 9.0, 2) - 0.5;
        let rise = RISE[layer] + (toss(62) - 0.35) * VARY[layer] + crowd * 0.35;
        let gap = if toss(63) < 0.12 { 0.6 } else { 1.0 };
        houses.extend((0..span).map(|place| House {
            number,
            place,
            span,
            top: 1.0 - rise * gap,
        }));
        number += 1;
    }
    houses
}

pub(crate) fn paint(
    colours: &Colours,
    n: Noise,
    at: Area,
) -> impl Fn(usize, &mut [Rgb]) + Sync + use<> {
    let (base, deep) = colours.depths();
    let accent = colours.pick(&["accent", "blue"]);
    let second = colours.pick(&["magenta", "red", "accent"]);
    let light = colours.pick(&["foreground"]);
    let lamp = colours.pick(&["yellow", "orange", "accent"]);
    let aspect = at.width / at.height;
    let one = size(at);
    let (dx, _) = at.drift();
    let radius = 0.15 + 0.10 * n.once(31);
    let (mx, my) = (aspect * (0.2 + 0.6 * n.once(32)), 0.34 + 0.12 * n.once(33));
    let sky = Ramp::new(vec![
        deep,
        base,
        mix(base, accent, 0.11),
        mix(base, mix(accent, second, 0.3), 0.23),
        mix(base, mix(accent, second, 0.7), 0.36),
    ]);
    let moon = Ramp::between(
        mix(base, second, 0.45),
        mix(base, mix(second, light, 0.5), 0.90),
        4,
    );
    let walls = [
        mix(base, mix(accent, second, 0.4), 0.20),
        mix(base, accent, 0.085),
        mix(deep, base, 0.2),
    ];
    let stars = Stars::new(n, colours);
    let columns = (at.width / at.height / one).ceil() as i64 + 1;
    let streets = [0, 1, 2].map(|layer| street(n, layer, columns, one));
    let now = (at.t * 0.02).floor() as i64;
    let built = move |layer: usize, cell: Cell| {
        let house = &streets[layer][cell.i as usize];
        let floor = ((cell.y - house.top) / one).floor() as i64;
        if floor < 0 {
            let mast = n.toss(house.number, layer as i64, 64) < 0.2;
            return (mast && house.place == house.span / 2 && floor > -14).then_some(walls[layer]);
        }
        let (column, line) = (house.place - 3, floor - 4);
        let window = column >= 0
            && line >= 0
            && column % 4 < 2
            && line % 5 < 2
            && column / 4 < (house.span - 4) / 4;
        let on = n.toss(
            column / 4 + house.number * 31 + now,
            line / 5 + layer as i64 * 97,
            65,
        );
        if window && on < LIT[layer] {
            return Some(mix(walls[layer], lamp, GLOW[layer]));
        }
        Some(walls[layer])
    };
    pixels(at, move |cell| {
        if let Some(wall) = (0..3).rev().find_map(|layer| built(layer, cell)) {
            return wall;
        }
        let (x, y) = (cell.x, cell.y);
        let d = (x - mx).hypot(y - my);
        let cloud = n.fbm(x * 0.6 + 4.0 + dx * 3.0, y * 9.0, 4) - 0.5;
        let glow = 0.22 * (-(d - radius).max(0.0) / radius).exp();
        let tone = 0.02 + 0.80 * smooth(0.0, 1.05, y + cloud * 0.4) + glow;
        if d < radius {
            let down = (y - my + radius) / (2.0 * radius);
            let strip = (down - 0.42) * 7.0;
            let gap = strip > 0.0 && strip.fract() < 0.10 + 0.09 * strip.floor();
            return if gap {
                sky.at(tone, cell)
            } else {
                moon.at(1.0 - down, cell)
            };
        }
        stars
            .at(cell, 0.0014 * (1.0 - smooth(0.2, 0.45, tone)))
            .unwrap_or_else(|| sky.at(tone, cell))
    })
}
