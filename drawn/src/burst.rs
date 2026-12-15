use std::sync::OnceLock;
use std::time::Duration;

pub const SIZE: usize = 32;
const TICK: Duration = Duration::from_nanos(16_666_666);
const MARK: &str = "logo6";
const FLIPBOOK: &str = include_str!("flipbook.txt");

pub type Frame = [u32; SIZE];

struct Shown {
    ticks: u32,
    name: String,
    pixels: Frame,
}

fn read(text: &str) -> Vec<Shown> {
    let mut frames = Vec::new();
    for line in text.trim().lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != SIZE + 2 {
            continue;
        }
        let Ok(ticks) = fields[0].parse::<u32>() else {
            continue;
        };
        if ticks < 1 {
            continue;
        }
        let mut pixels = [0; SIZE];
        for (row, word) in fields[2..].iter().enumerate() {
            pixels[row] = u32::from_str_radix(word, 16).unwrap_or(0);
        }
        frames.push(Shown {
            ticks,
            name: fields[1].to_string(),
            pixels,
        });
    }
    frames
}

fn frames() -> &'static [Shown] {
    static LOOP: OnceLock<Vec<Shown>> = OnceLock::new();
    LOOP.get_or_init(|| read(FLIPBOOK))
}

pub fn flipbook() -> &'static str {
    FLIPBOOK
}

pub fn still() -> Frame {
    frames()
        .iter()
        .find(|frame| frame.name == MARK)
        .map_or([0; SIZE], |frame| frame.pixels)
}

pub fn lit(frame: &Frame, x: i64, y: i64) -> bool {
    let size = SIZE as i64;
    x >= 0 && y >= 0 && x < size && y < size && (frame[y as usize] >> (size - 1 - x)) & 1 == 1
}

pub struct Player {
    at: usize,
}

impl Default for Player {
    fn default() -> Player {
        Player::new()
    }
}

impl Player {
    pub fn new() -> Player {
        let at = frames()
            .iter()
            .position(|frame| frame.name == MARK)
            .unwrap_or(0);
        Player { at }
    }

    pub fn frame(&self) -> Frame {
        frames()
            .get(self.at)
            .map_or([0; SIZE], |frame| frame.pixels)
    }

    pub fn hold(&self) -> Duration {
        frames()
            .get(self.at)
            .map_or(Duration::from_secs(3600), |frame| TICK * frame.ticks)
    }

    pub fn step(&mut self) {
        let count = frames().len().max(1);
        self.at = (self.at + 1) % count;
    }
}
