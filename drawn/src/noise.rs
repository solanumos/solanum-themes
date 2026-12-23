use crate::paint::smooth;

#[derive(Clone, Copy)]
pub(crate) struct Noise {
    seed: u32,
}

impl Noise {
    pub(crate) fn new(seed: u32) -> Noise {
        Noise { seed }
    }

    pub(crate) fn lattice(self, x: i64, y: i64) -> f64 {
        let mut hash = (x as u32)
            .wrapping_mul(374_761_393)
            .wrapping_add((y as u32).wrapping_mul(668_265_263))
            .wrapping_add(self.seed.wrapping_mul(2_147_483_647));
        hash = (hash ^ (hash >> 13)).wrapping_mul(1_274_126_177);
        hash ^= hash >> 16;
        f64::from(hash) / f64::from(u32::MAX)
    }

    pub(crate) fn value(self, x: f64, y: f64) -> f64 {
        let (fx, fy) = (x.floor(), y.floor());
        let (ix, iy) = (fx as i64, fy as i64);
        let (tx, ty) = (smooth(0.0, 1.0, x - fx), smooth(0.0, 1.0, y - fy));
        let corner = |dx, dy| self.lattice(ix + dx, iy + dy);
        let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * tx;
        let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * tx;
        top + (bottom - top) * ty
    }

    pub(crate) fn fbm(self, mut x: f64, mut y: f64, octaves: u32) -> f64 {
        let (mut total, mut amplitude, mut norm) = (0.0, 0.5, 0.0);
        for _ in 0..octaves {
            total += self.value(x, y) * amplitude;
            norm += amplitude;
            x = x * 2.03 + 17.1;
            y = y * 2.03 + 9.2;
            amplitude *= 0.5;
        }
        total / norm
    }

    pub(crate) fn toss(self, i: i64, j: i64, salt: u32) -> f64 {
        Noise::new(self.seed ^ salt.wrapping_mul(0x9e37_79b9)).lattice(i, j)
    }

    pub(crate) fn once(self, salt: u32) -> f64 {
        self.toss(1, 1, salt)
    }

    pub(crate) fn grain(self) -> Noise {
        Noise::new(self.seed ^ 0x9e37_79b9)
    }
}

pub fn seed(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |hash: u32, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}
