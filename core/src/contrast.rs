use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;

use crate::fields::{self, FIELDS, Kind};

pub const TEXT: f64 = 4.5;
pub const HIGH: f64 = 7.0;
pub const QUIET: f64 = 3.0;
const CLOSE: f64 = 1e-9;
const STEPS: u8 = 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub ratio: f64,
    pub on: &'static str,
    pub needs: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub key: &'static str,
    pub text: String,
    pub fix: Option<String>,
}

pub fn needs(theme: &Theme) -> f64 {
    if theme.value("contrast") == Some("high") {
        HIGH
    } else {
        TEXT
    }
}

fn under(key: &str) -> &'static [&'static str] {
    match key {
        "fg" | "fg-2" => &["bg", "raise"],
        "accent" => &["bg"],
        "color0" => &[],
        _ if key.starts_with("color") => &["bg"],
        _ => &[],
    }
}

fn reads(theme: &Theme, key: &str, colour: Colour) -> Option<Reading> {
    let on = under(key)
        .iter()
        .map(|on| (colour.contrast(theme.colour(on)), *on));
    let (ratio, on) = on.min_by(|one, two| one.0.total_cmp(&two.0))?;
    let needs = match needs(theme) {
        TEXT if key == "color8" => QUIET,
        needs => needs,
    };
    Some(Reading { ratio, on, needs })
}

pub fn reading(theme: &Theme, key: &str) -> Option<Reading> {
    reads(theme, key, theme.colour(key))
}

impl Reading {
    pub fn fine(&self) -> bool {
        self.ratio + CLOSE >= self.needs
    }

    pub fn shown(&self) -> String {
        format!("{:.1}:1", (self.ratio * 10.0 + 1e-6).floor() / 10.0)
    }
}

fn readable(theme: &Theme, key: &str) -> Option<Colour> {
    let toward = if theme.colour("bg").dark() {
        Colour::WHITE
    } else {
        Colour::BLACK
    };
    let colour = theme.colour(key);
    (1..=STEPS)
        .map(|step| colour.mix(toward, step * (100 / STEPS)))
        .find(|moved| reads(theme, key, *moved).is_some_and(|reading| reading.fine()))
}

fn faint(theme: &Theme, key: &'static str) -> Option<Fault> {
    let reading = reading(theme, key).filter(|reading| !reading.fine())?;
    let on = fields::find(reading.on).map_or("", |field| field.label);
    let on = t(on, &[]).to_lowercase();
    let needs = format!("{}:1", reading.needs);
    let fix = readable(theme, key);
    let shown = reading.shown();
    let text = match key {
        "accent" => t(
            "Text on the row you're on is hard to read: %s, and it needs %s",
            &[&shown, &needs],
        ),
        _ => t(
            "Hard to read on the %s: %s, and text needs %s",
            &[&on, &shown, &needs],
        ),
    };
    let text = match fix {
        Some(_) => text,
        None => format!("{text}. {}", t("No colour reaches that here", &[])),
    };
    Some(Fault {
        key,
        text,
        fix: fix.map(|colour| colour.to_string()),
    })
}

fn mode(theme: &Theme) -> Option<Fault> {
    let (fits, text) = if theme.colour("bg").dark() {
        (
            "dark",
            "The background is dark, but apps would wear their light look",
        )
    } else {
        (
            "light",
            "The background is light, but apps would wear their dark look",
        )
    };
    (theme.value("mode") != Some(fits)).then(|| Fault {
        key: "mode",
        text: t(text, &[]),
        fix: Some(fits.to_string()),
    })
}

pub fn fault(theme: &Theme, key: &str) -> Option<Fault> {
    let field = fields::find(key)?;
    match field.kind {
        Kind::Mode => mode(theme),
        Kind::Colour => faint(theme, field.key),
        _ => None,
    }
}

pub fn faults(theme: &Theme) -> Vec<Fault> {
    FIELDS
        .iter()
        .filter_map(|field| fault(theme, field.key))
        .collect()
}
