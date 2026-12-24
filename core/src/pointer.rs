use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::theme::Theme;
use solanum_common::{fs as atomic, paths};

use crate::installed;
use crate::toolkits::{INTERFACE, gsettings};

const KEY: &str = "cursor-theme";
const MOST: u64 = 1 << 20;
const TELL: &str =
    "exec_always dbus-update-activation-environment --systemd XCURSOR_THEME XCURSOR_SIZE";

fn file(folder: &Path) -> PathBuf {
    folder.join("desktop/pointer.conf")
}

fn named(theme: &Theme) -> Option<&str> {
    theme
        .value("cursor")
        .filter(|name| installed::pointer(name))
}

fn yours() -> bool {
    let picks = |line: &str| {
        let mut words = line.split_whitespace();
        words.next() == Some("seat") && words.nth(1) == Some("xcursor_theme")
    };
    let files = fs::read_dir(paths::yours("sway")).into_iter().flatten();
    files
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "conf")
        })
        .filter_map(|path| atomic::read_text(&path, MOST).ok())
        .any(|text| text.lines().any(picks))
}

pub fn into(folder: &Path, theme: &Theme) -> io::Result<()> {
    let Some(name) = named(theme) else {
        return Ok(());
    };
    let file = file(folder);
    fs::create_dir_all(file.parent().unwrap_or(folder))?;
    fs::write(file, format!("seat * xcursor_theme \"{name}\"\n{TELL}\n"))
}

pub fn had(folder: &Path) -> bool {
    file(folder).is_file()
}

pub fn follow(theme: &Theme, had: bool) -> Option<String> {
    match named(theme) {
        _ if yours() => None,
        Some(name) => gsettings(&["set", INTERFACE, KEY, name]),
        None if had => gsettings(&["reset", INTERFACE, KEY]),
        None => None,
    }
}
