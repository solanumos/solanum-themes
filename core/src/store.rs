use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use solanum_common::paths;
use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;

use crate::legacy;
use crate::palette::KEYS;

pub const SIZES: RangeInclusive<f64> = 6.0..=96.0;
const LARGEST: u64 = 64 << 10;
const MANY: usize = 512;

pub fn folders() -> [PathBuf; 2] {
    [paths::yours("themes"), paths::package("themes")]
}

pub fn valid(name: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    name.bytes().next().is_some_and(plain)
        && name
            .bytes()
            .all(|byte| plain(byte) || matches!(byte, b'-' | b'_'))
}

pub fn pretty(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut start = true;
    for character in name.chars() {
        if character == '-' {
            out.push(' ');
            start = true;
        } else if start {
            out.extend(character.to_uppercase());
            start = false;
        } else {
            out.push(character);
        }
    }
    out
}

pub fn slug(word: &str) -> String {
    word.trim().to_lowercase().replace(' ', "-")
}

fn readable(folder: &Path) -> bool {
    folder.join("theme.toml").is_file() || folder.join("colors.toml").is_file()
}

pub fn names() -> Vec<String> {
    let mut names = Vec::new();
    for folder in folders() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if valid(&name) && readable(&entry.path()) && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names.sort();
    names
}

pub fn folder(name: &str) -> Option<PathBuf> {
    if !valid(name) {
        return None;
    }
    folders()
        .into_iter()
        .map(|folder| folder.join(name))
        .find(|folder| readable(folder))
}

pub fn read(name: &str) -> Result<Theme, String> {
    let Some(folder) = folder(name) else {
        return Err(t(
            "there's no theme %s; solanum-theme list names them",
            &[&pretty(name)],
        ));
    };
    let [new, old] = ["theme.toml", "colors.toml"].map(|file| folder.join(file));
    let file = if new.is_file() { &new } else { &old };
    if fs::metadata(file).is_ok_and(|info| info.len() > LARGEST) {
        let most = LARGEST >> 10;
        return Err(t("%s is bigger than %d KB", &[&file.display(), &most]));
    }
    if *file == old {
        return legacy::read(&folder);
    }
    Theme::load(file).map_err(|error| error.to_string())
}

pub fn written(theme: &Theme, others: &[&str]) -> String {
    let mut text = String::new();
    for key in ["mode"].iter().chain(&KEYS).chain(others) {
        if let Some(value) = theme.value(key) {
            let value = value.replace('\\', "\\\\").replace('"', "\\\"");
            text.push_str(&format!("{key} = \"{value}\"\n"));
        }
    }
    text
}

fn size(value: &str) -> bool {
    let (whole, part) = value.split_once('.').unwrap_or((value, "0"));
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits(whole) && digits(part)
}

fn sized(value: &str) -> bool {
    value.parse().is_ok_and(|size| SIZES.contains(&size))
}

fn plain(value: &str) -> bool {
    value.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'.' | b'_' | b'+' | b'-')
    })
}

pub fn wrong(standard: &Theme, key: &str, value: &str) -> Option<String> {
    let shown = format!("{value:?}");
    let colour = Colour::parse(value).is_some();
    match standard.value(key) {
        Some(before) if Colour::parse(before).is_some() => (!colour).then(|| {
            t(
                "%s is %s, which isn't a colour like #RRGGBB",
                &[&key, &shown],
            )
        }),
        Some(before) if size(before) && !size(value) => Some(t(
            "%s is %s, which isn't a size like 14 or 10.5",
            &[&key, &shown],
        )),
        Some(before) if size(before) => (!sized(value)).then(|| {
            t(
                "%s is %s, which isn't a size from %d to %d",
                &[&key, &shown, SIZES.start(), SIZES.end()],
            )
        }),
        _ => (!colour && !size(value) && !plain(value)).then(|| {
            t(
                "%s is %s; a value is a colour, a size or a plain name of letters, digits, spaces and . _ + -",
                &[&key, &shown],
            )
        }),
    }
}

pub fn merged(file: &Theme) -> Result<Theme, String> {
    let keys = file.keys();
    if keys.len() > MANY {
        return Err(t("theme.toml holds more than %d values", &[&MANY]));
    }
    let mut theme = Theme::default();
    for key in keys {
        if let Some(value) = file.value(key) {
            theme.set(key, value).map_err(|error| error.to_string())?;
        }
    }
    let standard = Theme::default();
    for key in theme.keys() {
        if let Some(problem) = theme
            .value(key)
            .and_then(|value| wrong(&standard, key, value))
        {
            return Err(problem);
        }
    }
    let mode = theme.value("mode").unwrap_or("");
    if mode != "dark" && mode != "light" {
        return Err(t("mode is %s, which isn't dark or light", &[&mode]));
    }
    Ok(theme)
}

pub fn load(name: &str) -> Result<Theme, String> {
    merged(&read(name)?).map_err(|error| t("%s can't be used: %s", &[&pretty(name), &error]))
}
