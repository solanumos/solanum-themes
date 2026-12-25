use std::collections::HashMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::run::Limit;
use solanum_common::theme::Theme;
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::{apps, ini, installed, kde, reload, switch};

pub const INTERFACE: &str = "org.gnome.desktop.interface";
pub const MADE: &str = "as-made";
const MOST: u64 = 1 << 20;
const PATIENCE: u64 = 3;

fn xdg(name: &str, fallback: &str) -> PathBuf {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| paths::home().join(fallback))
}

pub fn config() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

pub fn data() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share")
}

pub fn yours(path: &Path) -> Result<String, String> {
    match atomic::read(path, MOST) {
        Ok(data) => String::from_utf8(data)
            .map_err(|_| t("%s isn't UTF-8, so it's left as it is", &[&path.display()])),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(t(
            "%s can't be read, so it's left as it is: %s",
            &[&path.display(), &error],
        )),
    }
}

pub fn filled(file: &str) -> PathBuf {
    switch::link().join("themes").join(file)
}

pub fn ours(link: &Path) -> bool {
    fs::read_link(link).is_ok_and(|target| target.starts_with(switch::link()))
}

fn typed() -> [(&'static str, PathBuf); 8] {
    [
        ("alacritty.toml", config().join("alacritty/alacritty.toml")),
        ("btop.theme", config().join("btop/themes/solanum.theme")),
        ("fastfetch.jsonc", config().join("fastfetch/config.jsonc")),
        ("foot.ini", config().join("foot/foot.ini")),
        ("gtk3.css", config().join("gtk-3.0/gtk.css")),
        ("gtk4.css", config().join("gtk-4.0/gtk.css")),
        ("neovim.lua", config().join("nvim/lua/plugins/solanum.lua")),
        ("nvim.lua", data().join("nvim/site/colors/solanum.lua")),
    ]
}

fn own_now(link: &Path, data: &[u8]) -> String {
    match atomic::install(link, data, 0o644) {
        Ok(()) => t(
            "%s has your changes, so it no longer follows the theme; delete it to follow again",
            &[&link.display()],
        ),
        Err(error) => t("%s can't be written: %s", &[&link.display(), &error]),
    }
}

fn set_aside(link: &Path, data: &[u8]) -> String {
    let mut name = link.as_os_str().to_owned();
    name.push(".before-update");
    let copy = PathBuf::from(name);
    match atomic::install(&copy, data, 0o644) {
        Ok(()) => t(
            "%s was changed before the update; what it held is kept in %s",
            &[&link.display(), &copy.display()],
        ),
        Err(error) => t("%s can't be written: %s", &[&copy.display(), &error]),
    }
}

pub fn keep_typed() -> Vec<String> {
    let mut problems = Vec::new();
    for (file, link) in typed() {
        let target = filled(file);
        if !fs::read_link(&link).is_ok_and(|now| now == target) {
            continue;
        }
        let Ok(now) = atomic::read(&target, MOST) else {
            continue;
        };
        match atomic::read(&switch::link().join(MADE).join(file), MOST) {
            Ok(before) if now != before => problems.push(own_now(&link, &now)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if switch::as_filled(file).is_some_and(|before| now != before) {
                    problems.push(set_aside(&link, &now));
                }
            }
            _ => {}
        }
    }
    problems
}

fn link_as(file: &str, link: &Path, poke: bool) -> Option<String> {
    let target = filled(file);
    if link.symlink_metadata().is_ok() && !ours(link) {
        return None;
    }
    if !poke && fs::read_link(link).is_ok_and(|now| now == target) {
        return None;
    }
    let made = match link.parent() {
        Some(folder) => fs::create_dir_all(folder).and_then(|()| atomic::link(&target, link)),
        None => atomic::link(&target, link),
    };
    made.err()
        .map(|error| t("%s can't be linked: %s", &[&link.display(), &error]))
}

pub fn linked(file: &str, link: &Path) -> Option<String> {
    link_as(file, link, false)
}

pub fn relinked(file: &str, link: &Path) -> Option<String> {
    link_as(file, link, true)
}

pub fn gsettings(args: &[&str]) -> Option<String> {
    match Limit::secs(PATIENCE).capture("gsettings", args) {
        Ok(output) if output.ok() => None,
        Ok(output) => Some(t(
            "gsettings %s didn't change: %s",
            &[&args.join(" "), &reload::reason(&output, PATIENCE)],
        )),
        Err(error) => Some(t("gsettings can't run: %s", &[&error])),
    }
}

fn icons(theme: &Theme) -> Option<&str> {
    theme.value("icons").filter(|name| installed::icons(name))
}

fn interface() -> HashMap<String, String> {
    let listed = Limit::secs(PATIENCE).capture("gsettings", &["list-recursively", INTERFACE]);
    let listed = listed.ok().filter(|output| output.ok());
    let text = listed.map(|output| output.text()).unwrap_or_default();
    let pair = |line: &str| {
        let (_, rest) = line.split_once(' ')?;
        let (key, value) = rest.split_once(' ')?;
        Some((key.to_string(), value.trim().to_string()))
    };
    text.lines().filter_map(pair).collect()
}

fn gtk(theme: &Theme) -> Vec<String> {
    let dark = theme.value("mode") == Some("dark");
    let mut problems = Vec::new();
    problems.extend(linked("gtk3.css", &config().join("gtk-3.0/gtk.css")));
    problems.extend(linked("gtk4.css", &config().join("gtk-4.0/gtk.css")));
    let now = interface();
    let mut set = |key: &str, value: &str| {
        if now.get(key).is_none_or(|now| *now != format!("'{value}'")) {
            problems.extend(gsettings(&["set", INTERFACE, key, value]));
        }
    };
    let scheme = if dark { "prefer-dark" } else { "prefer-light" };
    let base = if dark { "Adwaita-dark" } else { "Adwaita" };
    set("color-scheme", scheme);
    if adwaita(&now) {
        set("gtk-theme", base);
    }
    if let Some(name) = icons(theme) {
        set("icon-theme", name);
    }
    problems
}

fn adwaita(now: &HashMap<String, String>) -> bool {
    now.get("gtk-theme")
        .is_some_and(|name| matches!(name.as_str(), "'Adwaita'" | "'Adwaita-dark'" | "''"))
}

fn qt(theme: &Theme) -> Vec<String> {
    let scheme = filled("qt-colors.conf").to_string_lossy().into_owned();
    let icons = icons(theme).unwrap_or("Adwaita");
    let mut problems = Vec::new();
    for (folder, file) in [("qt5ct", "qt5ct.conf"), ("qt6ct", "qt6ct.conf")] {
        let path = config().join(folder).join(file);
        let text = match yours(&path) {
            Ok(text) => text,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        let fresh = text.trim().is_empty();
        if !fresh && ini::value(&text, "Appearance", "color_scheme_path") != Some(scheme.as_str()) {
            continue;
        }
        let mut text = ini::set(&text, "Appearance", "color_scheme_path", &scheme);
        text = ini::set(&text, "Appearance", "custom_palette", "true");
        text = ini::set(&text, "Appearance", "icon_theme", icons);
        if fresh {
            text = ini::set(&text, "Appearance", "style", "Fusion");
            text = ini::set(&text, "Appearance", "standard_dialogs", "default");
        }
        let written = fs::create_dir_all(config().join(folder))
            .and_then(|()| atomic::write(&path, text.as_bytes()));
        if let Err(error) = written {
            problems.push(t("%s can't be written: %s", &[&path.display(), &error]));
        }
    }
    problems
}

pub fn all(theme: &Theme) -> Vec<String> {
    let mut problems = gtk(theme);
    problems.extend(qt(theme));
    problems.extend(kde::follow());
    problems.extend(apps::follow());
    problems
}
