use std::env;
use std::sync::OnceLock;

use ratatui::style::Color;
use solanum_common::theme::Colour;

const STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn whole() -> bool {
    static WHOLE: OnceLock<bool> = OnceLock::new();
    *WHOLE.get_or_init(|| {
        let depth = env::var("COLORTERM").unwrap_or_default();
        let term = env::var("TERM").unwrap_or_default();
        matches!(depth.as_str(), "truecolor" | "24bit")
            || term == "linux"
            || ["kitty", "foot", "alacritty", "direct"]
                .iter()
                .any(|name| term.contains(name))
    })
}

fn apart(one: Colour, [r, g, b]: [u8; 3]) -> u32 {
    let square = |one: u8, two: u8| u32::from(one.abs_diff(two)).pow(2);
    square(one.r, r) + square(one.g, g) + square(one.b, b)
}

fn nearest(colour: Colour) -> u8 {
    let step = |part: u8| {
        let steps = STEPS.iter().enumerate();
        let near = steps.min_by_key(|(_, step)| step.abs_diff(part));
        near.map_or(0, |(at, _)| at)
    };
    let [r, g, b] = [colour.r, colour.g, colour.b].map(step);
    let cube = (16 + 36 * r + 6 * g + b) as u8;
    let mean = (u32::from(colour.r) + u32::from(colour.g) + u32::from(colour.b)) / 3;
    let grey = mean.saturating_sub(3).div_euclid(10).min(23) as u8;
    let shade = 8 + 10 * grey;
    if apart(colour, [shade; 3]) < apart(colour, [STEPS[r], STEPS[g], STEPS[b]]) {
        232 + grey
    } else {
        cube
    }
}

pub fn ink(colour: Colour) -> Color {
    if whole() {
        Color::Rgb(colour.r, colour.g, colour.b)
    } else {
        Color::Indexed(nearest(colour))
    }
}
