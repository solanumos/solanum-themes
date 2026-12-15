use crate::paint::{Rgb, mix};
use crate::shapes::Point;

struct Side {
    ax: f64,
    ay: f64,
    ex: f64,
    ey: f64,
    length: f64,
}

struct Plate {
    sides: Vec<Side>,
    turn: f64,
    colour: Rgb,
    left: i64,
    right: i64,
    top: i64,
    foot: i64,
}

pub(crate) struct Plates {
    list: Vec<Plate>,
    width: i64,
    height: i64,
}

impl Plates {
    pub(crate) fn new(width: f64, height: f64) -> Plates {
        Plates {
            list: Vec::new(),
            width: width as i64,
            height: height as i64,
        }
    }

    pub(crate) fn fill(&mut self, corners: &[Point], colour: Rgb) {
        let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
        let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut area = 0.0;
        let mut sides = Vec::with_capacity(corners.len());
        for (index, a) in corners.iter().enumerate() {
            let b = corners[(index + 1) % corners.len()];
            area += a.x * b.y - b.x * a.y;
            min_x = min_x.min(a.x);
            min_y = min_y.min(a.y);
            max_x = max_x.max(a.x);
            max_y = max_y.max(a.y);
            let (ex, ey) = (b.x - a.x, b.y - a.y);
            sides.push(Side {
                ax: a.x,
                ay: a.y,
                ex,
                ey,
                length: ex.hypot(ey),
            });
        }
        self.list.push(Plate {
            sides,
            turn: 1f64.copysign(area),
            colour,
            left: (min_x as i64 - 1).max(0),
            right: (max_x as i64 + 1).min(self.width - 1),
            top: (min_y as i64 - 1).max(0),
            foot: (max_y as i64 + 1).min(self.height - 1),
        });
    }

    pub(crate) fn line(&mut self, a: Point, b: Point, thickness: f64, colour: Rgb) {
        let length = (b.x - a.x).hypot(b.y - a.y);
        if length == 0.0 {
            return;
        }
        let nx = -(b.y - a.y) / length * thickness / 2.0;
        let ny = (b.x - a.x) / length * thickness / 2.0;
        let corner = |x: f64, y: f64| Point { x, y };
        self.fill(
            &[
                corner(a.x + nx, a.y + ny),
                corner(b.x + nx, b.y + ny),
                corner(b.x - nx, b.y - ny),
                corner(a.x - nx, a.y - ny),
            ],
            colour,
        );
    }

    pub(crate) fn painter(
        self,
        ground: impl Fn(usize, &mut [Rgb]) + Sync,
    ) -> impl Fn(usize, &mut [Rgb]) + Sync {
        move |y, row| {
            ground(y, row);
            let y = y as i64;
            for plate in &self.list {
                if y >= plate.top && y <= plate.foot {
                    plate.cover(row, y);
                }
            }
        }
    }
}

impl Plate {
    fn cover(&self, row: &mut [Rgb], y: i64) {
        let py = y as f64 + 0.5;
        for x in self.left..=self.right {
            let px = x as f64 + 0.5;
            let outside = self.sides.iter().fold(f64::NEG_INFINITY, |most, s| {
                most.max(self.turn * ((px - s.ax) * s.ey - (py - s.ay) * s.ex) / s.length)
            });
            let covered = (0.85 - outside).clamp(0.0, 1.0);
            if covered > 0.0 {
                let at = x as usize;
                row[at] = mix(row[at], self.colour, covered);
            }
        }
    }
}
