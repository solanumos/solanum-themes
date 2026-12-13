use std::path::PathBuf;

use solanum_common::theme::{Colour, Theme};
use solanum_common::{fs as atomic, paths};
use solanum_drawn::{Colours, NAMES, Rgb};

pub const DEFAULT: &str = "solanum-dark";

pub fn valid(name: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    name.bytes().next().is_some_and(plain)
        && name
            .bytes()
            .all(|byte| plain(byte) || matches!(byte, b'-' | b'_'))
}

pub fn name() -> String {
    atomic::read_text(&paths::state().join("theme/themes/name"), 256)
        .map(|text| text.trim().to_string())
        .ok()
        .filter(|name| valid(name))
        .unwrap_or_else(|| DEFAULT.to_string())
}

pub fn roots() -> [PathBuf; 2] {
    [paths::yours("themes"), paths::package("themes")]
}

pub fn folder_of(name: &str) -> Option<PathBuf> {
    if !valid(name) {
        return None;
    }
    roots()
        .into_iter()
        .map(|root| root.join(name))
        .find(|folder| folder.join("theme.toml").is_file() || folder.join("colors.toml").is_file())
}

pub fn colours(theme: &Theme) -> Colours {
    let mut colours = Colours::new(theme.value("mode") == Some("light"));
    for name in NAMES {
        let Colour { r, g, b } = theme.colour(name);
        colours.set(name, [r, g, b]);
    }
    colours
}

pub fn shade(theme: &Theme, word: &str) -> Option<Colour> {
    Colour::parse(word).or_else(|| theme.value(word).and_then(Colour::parse))
}

pub fn hex(colour: Colour) -> String {
    format!("#{:02X}{:02X}{:02X}", colour.r, colour.g, colour.b)
}

pub fn rgb(colour: Colour) -> Rgb {
    Rgb::from_bytes([colour.r, colour.g, colour.b])
}
