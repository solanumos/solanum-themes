use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::run::Limit;
use solanum_common::theme::Theme;
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::{apps, ini, kde, switch};

const INTERFACE: &str = "org.gnome.desktop.interface";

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
    match atomic::read(path, 1 << 20) {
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

fn gsettings(args: &[&str]) -> Option<String> {
    match Limit::secs(3).capture("gsettings", args) {
        Ok(output) if output.ok() => None,
        Ok(output) => Some(t(
            "gsettings %s didn't change: %s",
            &[&args.join(" "), &output.errors().trim()],
        )),
        Err(error) => Some(t("gsettings can't run: %s", &[&error])),
    }
}

fn icons(theme: &Theme) -> Option<&str> {
    let name = theme.value("icons")?;
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'+'));
    let folders = [
        data().join("icons"),
        paths::home().join(".icons"),
        PathBuf::from("/usr/share/icons"),
    ];
    let found = folders
        .iter()
        .any(|folder| folder.join(name).join("index.theme").is_file());
    (plain && found).then_some(name)
}

fn gtk(theme: &Theme) -> Vec<String> {
    let dark = theme.value("mode") == Some("dark");
    let mut problems = Vec::new();
    problems.extend(linked("gtk3.css", &config().join("gtk-3.0/gtk.css")));
    problems.extend(linked("gtk4.css", &config().join("gtk-4.0/gtk.css")));
    let scheme = if dark { "prefer-dark" } else { "prefer-light" };
    let base = if dark { "Adwaita-dark" } else { "Adwaita" };
    problems.extend(gsettings(&["set", INTERFACE, "color-scheme", scheme]));
    if adwaita() {
        problems.extend(gsettings(&["set", INTERFACE, "gtk-theme", base]));
    }
    if let Some(name) = icons(theme) {
        problems.extend(gsettings(&["set", INTERFACE, "icon-theme", name]));
    }
    problems
}

fn adwaita() -> bool {
    Limit::secs(3)
        .capture("gsettings", &["get", INTERFACE, "gtk-theme"])
        .is_ok_and(|output| {
            output.ok() && matches!(output.text().trim(), "'Adwaita'" | "'Adwaita-dark'" | "''")
        })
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
