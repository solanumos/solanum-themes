use crate::paint::Area;

const BAYER: [f64; 16] = [
    0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
];

pub(crate) const ROOT3: f64 = 1.732_050_807_568_877_2;

#[derive(Clone, Copy)]
pub(crate) struct Point {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

pub(crate) fn bayer(x: i64, y: i64) -> f64 {
    BAYER[((y & 3) * 4 + (x & 3)) as usize]
}

pub(crate) fn hexagon(x: f64, y: f64, size: f64) -> (i64, i64, f64, f64) {
    let q = (ROOT3 / 3.0 * x - y / 3.0) / size;
    let r = 2.0 / 3.0 * y / size;
    let s = -q - r;
    let (mut rq, mut rr, rs) = (q.round(), r.round(), s.round());
    let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs - s).abs());
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    (
        rq as i64,
        rr as i64,
        x - size * ROOT3 * (rq + rr / 2.0),
        y - size * 1.5 * rr,
    )
}

pub(crate) fn hex_bounds(at: Area, size: f64) -> (i64, i64, i64, i64) {
    (
        (-(at.height + 2.0) / 3.0 / size) as i64 - 2,
        -2,
        (ROOT3 / 3.0 * (at.width + 2.0) / size) as i64 + 2,
        (2.0 / 3.0 * (at.height + 2.0) / size) as i64 + 2,
    )
}

pub(crate) fn hex_edge(dx: f64, dy: f64, inner: f64) -> f64 {
    let half = ROOT3 / 2.0;
    inner
        - dx.abs().max(
            (dx * 0.5 + dy * half)
                .abs()
                .max((dx * 0.5 - dy * half).abs()),
        )
}

pub(crate) struct Grid<F: Fn(i64, i64) -> f64> {
    left: i64,
    top: i64,
    columns: i64,
    rows: i64,
    values: Vec<f64>,
    value: F,
}

impl<F: Fn(i64, i64) -> f64> Grid<F> {
    pub(crate) fn new(left: i64, top: i64, right: i64, bottom: i64, value: F) -> Grid<F> {
        let columns = (right - left + 1).max(0);
        let rows = (bottom - top + 1).max(0);
        let values = (0..columns * rows)
            .map(|at| value(left + at % columns, top + at / columns))
            .collect();
        Grid {
            left,
            top,
            columns,
            rows,
            values,
            value,
        }
    }

    pub(crate) fn at(&self, i: i64, j: i64) -> f64 {
        let (x, y) = (i - self.left, j - self.top);
        if x < 0 || y < 0 || x >= self.columns || y >= self.rows {
            return (self.value)(i, j);
        }
        self.values[(y * self.columns + x) as usize]
    }
}
