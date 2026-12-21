use std::path::Path;

use solanum_common::fs as atomic;
use solanum_common::theme::{Colour, Theme, palette};

use crate::palette::KEYS;
use crate::store;

const NAMES: [(&str, &str); 22] = [
    ("background", "bg"),
    ("foreground", "fg"),
    ("subtext", "fg-2"),
    ("surface", "raise"),
    ("border", "line"),
    ("raised", "dim"),
    ("background", "color0"),
    ("red", "color1"),
    ("green", "color2"),
    ("yellow", "color3"),
    ("blue", "color4"),
    ("magenta", "color5"),
    ("cyan", "color6"),
    ("foreground", "color7"),
    ("muted", "color8"),
    ("bright_red", "color9"),
    ("bright_green", "color10"),
    ("bright_yellow", "color11"),
    ("bright_blue", "color12"),
    ("bright_magenta", "color13"),
    ("bright_cyan", "color14"),
    ("bright_foreground", "color15"),
];

fn same(one: &str, two: &str) -> bool {
    match (Colour::parse(one), Colour::parse(two)) {
        (Some(one), Some(two)) => one == two,
        _ => one == two,
    }
}

fn readable(theme: &Theme) -> Colour {
    let (background, raise, foreground) = (
        theme.colour("bg"),
        theme.colour("raise"),
        theme.colour("fg"),
    );
    let start = theme.colour("fg-2");
    let mut moved = start;
    let mut step = 0;
    while step < 100 && moved.contrast(background).min(moved.contrast(raise)) < 4.5 {
        step += 1;
        moved = start.blend(foreground, f64::from(step) / 100.0);
    }
    moved
}

pub fn read(folder: &Path) -> Result<Theme, String> {
    let text = atomic::read_text(&folder.join("colors.toml"), 1 << 20)
        .map_err(|error| error.to_string())?;
    let old = Theme::parse(&text).map_err(|error| error.to_string())?;
    let given = |key: &str| old.value(key).and_then(Colour::parse);
    let standard = Theme::default();
    let background = given("background")
        .or_else(|| given("bg"))
        .unwrap_or(standard.colour("bg"));
    let foreground = given("foreground")
        .or_else(|| given("fg"))
        .unwrap_or(standard.colour("fg"));
    let accent = given("accent")
        .or_else(|| given("blue"))
        .unwrap_or(foreground);
    let mut changes = Vec::new();
    for key in old.keys().into_iter().filter(|key| KEYS.contains(key)) {
        changes.extend(given(key).map(|colour| (key, colour)));
    }
    for (name, token) in NAMES {
        changes.extend(given(name).map(|colour| (token, colour)));
    }
    let mut theme = palette(background, foreground, accent);
    let mut set = |key: &str, value: &str| theme.set(key, value).map_err(|error| error.to_string());
    set("raise", &background.mix(foreground, 6).to_string())?;
    set("dim", &background.mix(foreground, 14).to_string())?;
    set("fg-2", &foreground.mix(background, 30).to_string())?;
    for (key, colour) in changes {
        set(key, &colour.to_string())?;
    }
    if let Some(mode @ ("dark" | "light")) = old.value("mode").or(old.value("theme_type")) {
        set("mode", mode)?;
    }
    let faint = readable(&theme);
    theme
        .set("fg-2", &faint.to_string())
        .map_err(|error| error.to_string())?;
    let mut others = Vec::new();
    for key in old.keys() {
        let Some(value) = old.value(key) else {
            continue;
        };
        let value = Colour::parse(value).map_or(value.to_string(), |colour| colour.to_string());
        let known = standard.value(key).is_some() && store::wrong(&standard, key, &value).is_none();
        let kept = KEYS.contains(&key) || key == "mode";
        if known && !kept && !theme.value(key).is_some_and(|now| same(now, &value)) {
            theme.set(key, &value).map_err(|error| error.to_string())?;
            others.push(key);
        }
    }
    let icons = atomic::read_text(&folder.join("icons.theme"), 4096).unwrap_or_default();
    if let Some(name) = icons
        .lines()
        .next()
        .map(str::trim)
        .filter(|name| !name.is_empty() && store::wrong(&standard, "icons", name).is_none())
    {
        theme
            .set("icons", name)
            .map_err(|error| error.to_string())?;
        others.push("icons");
    }
    Theme::parse(&store::written(&theme, &others)).map_err(|error| error.to_string())
}
