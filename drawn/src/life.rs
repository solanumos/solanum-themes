use crate::paint::Rgb;

const ROWS: usize = 90;
const SOWN: u32 = 35;
const WARMUP: usize = 40;
const STREAM: u64 = 0x9e37_79b9_7f4a_7c15;
const TRAIL: u8 = 3;
const CYCLE: usize = 16;
const REPEATS: usize = 60;
pub(crate) const INKS: [u32; TRAIL as usize + 2] = [50, 30, 16, 7, 0];

#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) pitch: usize,
    pub(crate) columns: usize,
    pub(crate) rows: usize,
    pub(crate) left: usize,
    pub(crate) top: usize,
}

pub(crate) fn place(width: usize, height: usize) -> Place {
    let pitch = ((height as f64 / ROWS as f64).round() as usize).max(1);
    let columns = (width / pitch).max(1);
    let rows = (height / pitch).max(1);
    Place {
        pitch,
        columns,
        rows,
        left: width.saturating_sub(columns * pitch) / 2,
        top: height.saturating_sub(rows * pitch) / 2,
    }
}

struct Random {
    state: u64,
    increment: u64,
}

impl Random {
    fn new(seed: u64, stream: u64) -> Random {
        let mut random = Random {
            state: 0,
            increment: (stream << 1) | 1,
        };
        random.next();
        random.state = random.state.wrapping_add(seed);
        random.next();
        random
    }

    fn next(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(self.increment);
        let shifted = (((old >> 18) ^ old) >> 27) as u32;
        shifted.rotate_right((old >> 59) as u32)
    }
}

#[derive(Clone)]
struct Soup {
    columns: usize,
    rows: usize,
    cells: Vec<bool>,
}

impl Soup {
    fn sow(seed: u32, columns: usize, rows: usize) -> Soup {
        let mut random = Random::new(u64::from(seed), STREAM);
        let cells = (0..columns * rows)
            .map(|_| random.next() % 100 < SOWN)
            .collect();
        let mut soup = Soup {
            columns,
            rows,
            cells,
        };
        for _ in 0..WARMUP {
            soup = soup.next();
        }
        soup
    }

    fn next(&self) -> Soup {
        let (columns, rows) = (self.columns, self.rows);
        let mut cells = vec![false; self.cells.len()];
        let mut sums = vec![0u8; columns];
        for y in 0..rows {
            let up = (y + rows - 1) % rows * columns;
            let here = y * columns;
            let down = (y + 1) % rows * columns;
            for (x, sum) in sums.iter_mut().enumerate() {
                *sum = u8::from(self.cells[up + x])
                    + u8::from(self.cells[here + x])
                    + u8::from(self.cells[down + x]);
            }
            for x in 0..columns {
                let at = here + x;
                let count = sums[(x + columns - 1) % columns] + sums[x] + sums[(x + 1) % columns]
                    - u8::from(self.cells[at]);
                cells[at] = count == 3 || count == 2 && self.cells[at];
            }
        }
        Soup {
            columns,
            rows,
            cells,
        }
    }
}

pub(crate) struct Game {
    soup: Soup,
    ages: Vec<u8>,
    hashes: [u64; CYCLE],
    counts: [Option<usize>; 2 * REPEATS],
    same: usize,
    settled: bool,
    generation: usize,
    random: Random,
}

impl Game {
    pub(crate) fn new(seed: u32, columns: usize, rows: usize) -> Game {
        let soup = Soup::sow(seed, columns, rows);
        let ages = soup
            .cells
            .iter()
            .map(|alive| if *alive { 0 } else { TRAIL + 1 })
            .collect();
        Game {
            soup,
            ages,
            hashes: [0; CYCLE],
            counts: [None; 2 * REPEATS],
            same: 0,
            settled: false,
            generation: 0,
            random: Random::new(u64::from(seed), STREAM ^ 1),
        }
    }

    pub(crate) fn ages(&self) -> &[u8] {
        &self.ages
    }

    pub(crate) fn columns(&self) -> usize {
        self.soup.columns
    }

    pub(crate) fn rows(&self) -> usize {
        self.soup.rows
    }

    fn forget(&mut self) {
        self.hashes = [0; CYCLE];
        self.counts = [None; 2 * REPEATS];
        self.same = 0;
    }

    pub(crate) fn step(&mut self) {
        if self.settled {
            let seed = self.random.next();
            self.forget();
            let soup = Soup::sow(seed, self.soup.columns, self.soup.rows);
            self.settle(soup);
            return;
        }
        let next = self.soup.next();
        self.settle(next);
    }

    fn settle(&mut self, next: Soup) {
        let mut population = 0;
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for (at, alive) in next.cells.iter().enumerate() {
            if *alive {
                self.ages[at] = 0;
                population += 1;
                hash = (hash ^ at as u64).wrapping_mul(0x0100_0000_01b3);
            } else if self.ages[at] <= TRAIL {
                self.ages[at] += 1;
            }
        }
        self.soup = next;
        self.generation += 1;
        let seen = self.hashes.contains(&hash);
        self.hashes[self.generation % CYCLE] = hash;
        let at = self.generation % self.counts.len();
        self.same += 1;
        if self.counts[(at + REPEATS) % self.counts.len()] != Some(population) {
            self.same = 0;
        }
        self.counts[at] = Some(population);
        self.settled = population == 0 || seen || self.same >= REPEATS;
    }
}

pub(crate) fn blend(from: Rgb, to: Rgb, percent: u32) -> Rgb {
    let part = |one: f64, other: f64| {
        let (one, other) = (one.round() as u32, other.round() as u32);
        f64::from((one * (100 - percent) + other * percent + 50) / 100)
    };
    Rgb::new(part(from.r, to.r), part(from.g, to.g), part(from.b, to.b))
}
