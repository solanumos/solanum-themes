use std::fs;
use std::path::{Path, PathBuf};

use solanum_common::paths;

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
