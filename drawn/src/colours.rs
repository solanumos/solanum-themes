use crate::noise::seed;
use crate::paint::{Rgb, mix, smooth};

pub const NAMES: [&str; 12] = [
    "background",
    "foreground",
    "accent",
    "blue",
    "cyan",
    "green",
    "darker_background",
    "dark_background",
    "red",
    "orange",
    "yellow",
    "magenta",
];

const HUES: [&str; 7] = [
    "red", "orange", "yellow", "green", "cyan", "blue", "magenta",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Colours {
    light: bool,
    named: Vec<(String, Rgb)>,
}

impl Colours {
    pub fn new(light: bool) -> Colours {
        Colours {
            light,
            named: Vec::new(),
        }
    }

    pub fn set(&mut self, name: &str, colour: [u8; 3]) {
        let colour = Rgb::from_bytes(colour);
        match self.named.iter_mut().find(|(each, _)| each == name) {
            Some((_, value)) => *value = colour,
            None => self.named.push((name.to_string(), colour)),
        }
    }

    pub fn find(&self, name: &str) -> Option<Rgb> {
        self.named
            .iter()
            .find(|(each, _)| each == name)
            .map(|(_, colour)| *colour)
    }

    pub(crate) fn pick(&self, names: &[&str]) -> Rgb {
        names
            .iter()
            .find_map(|name| self.find(name))
            .unwrap_or(Rgb::new(128.0, 128.0, 128.0))
    }

    pub fn key(&self) -> u32 {
        let mut text = String::from(if self.light { "light" } else { "dark" });
        for name in NAMES {
            if let Some(colour) = self.find(name) {
                let [r, g, b] = colour.bytes();
                text.push_str(&format!(" {name}={r:02x}{g:02x}{b:02x}"));
            }
        }
        seed(&text)
    }

    pub(crate) fn bright(&self) -> bool {
        self.light
    }

    pub(crate) fn depths(&self) -> (Rgb, Rgb) {
        let base = self.pick(&["background"]);
        if self.light {
            return (base, mix(base, self.pick(&["foreground"]), 0.30));
        }
        (
            base,
            self.pick(&["darker_background", "dark_background", "background"]),
        )
    }

    pub(crate) fn wash(&self) -> impl Fn(f64, f64) -> Rgb + Sync + use<> {
        let (base, deep) = self.depths();
        move |x, y| mix(base, deep, smooth(0.0, 1.0, (x + y) / 2.0))
    }

    pub(crate) fn warm(&self) -> Rgb {
        let accent = self.pick(&["accent", "orange"]);
        let (angle, strength) = hue(accent);
        if strength >= 0.15 && !(60.0..330.0).contains(&angle) {
            return accent;
        }
        self.pick(&["orange", "yellow", "accent"])
    }

    pub(crate) fn analogous(&self) -> Rgb {
        let accent = self.pick(&["accent", "blue"]);
        let (angle, strength) = hue(accent);
        if strength < 0.2 {
            return mix(accent, self.pick(&["foreground"]), 0.5);
        }
        let mut best = self.pick(&["cyan", "green", "accent"]);
        let mut gap = 360.0;
        for name in HUES {
            let Some(colour) = self.find(name) else {
                continue;
            };
            let (other, vivid) = hue(colour);
            let distance = ((other - angle + 540.0).rem_euclid(360.0) - 180.0).abs();
            if vivid >= 0.2 && distance >= 20.0 && distance < gap {
                best = colour;
                gap = distance;
            }
        }
        best
    }
}

fn hue(c: Rgb) -> (f64, f64) {
    let high = c.r.max(c.g.max(c.b));
    let low = c.r.min(c.g.min(c.b));
    if high == low {
        return (0.0, 0.0);
    }
    let spread = high - low;
    let turn = if high == c.r {
        ((c.g - c.b) / spread + 6.0) % 6.0
    } else if high == c.g {
        (c.b - c.r) / spread + 2.0
    } else {
        (c.r - c.g) / spread + 4.0
    };
    (turn * 60.0, spread / high)
}
